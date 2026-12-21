//! Talcum backend: project/manuscript storage on disk.
//!
//! A project is a plain folder:
//!
//! ```text
//! my-novel/
//!   talcum.json      manifest: title, chapter/scene order, metadata
//!   scenes/*.md      one markdown file per scene
//!   .trash/          deleted scenes are moved here, never removed
//!   .talcum/         growing per-project data (writing history)
//! ```

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Display;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MANIFEST_FILE: &str = "talcum.json";
const SCENES_DIR: &str = "scenes";
const TRASH_DIR: &str = ".trash";
const META_DIR: &str = ".talcum";
const HISTORY_FILE: &str = "history.json";

type CmdResult<T> = Result<T, String>;

fn err(e: impl Display) -> String {
    e.to_string()
}

#[derive(Serialize, Deserialize, Clone, Copy, Default, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
enum SceneStatus {
    #[default]
    Draft,
    Revised,
    Final,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Scene {
    id: String,
    title: String,
    file: String,
    #[serde(default)]
    synopsis: String,
    #[serde(default)]
    status: SceneStatus,
    /// Point-of-view character.
    #[serde(default)]
    pov: String,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Chapter {
    id: String,
    title: String,
    scenes: Vec<Scene>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    version: u32,
    title: String,
    #[serde(default)]
    word_goal: Option<u32>,
    /// Words to write per calendar day.
    #[serde(default)]
    daily_goal: Option<u32>,
    /// Words to write per app session.
    #[serde(default)]
    session_goal: Option<u32>,
    #[serde(default)]
    settings: Settings,
    chapters: Vec<Chapter>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Project {
    root: String,
    manifest: Manifest,
    /// Word count per scene file.
    word_counts: HashMap<String, usize>,
}

/// Per-project editor appearance. Values are free-form so a newer or
/// hand-edited manifest never fails to load; the frontend validates them.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
struct Settings {
    /// `system`, `light`, `dark` or `sepia`.
    theme: String,
    /// `serif`, `sans`, `mono`, or a font family name.
    font: String,
    /// Editor text size in px.
    font_size: u32,
    /// Maximum line width in em.
    line_width: u32,
    /// What focus mode keeps undimmed: `paragraph` or `sentence`.
    focus_unit: String,
    /// Hide markdown syntax away from the cursor line.
    live_preview: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "system".into(),
            font: "serif".into(),
            font_size: 19,
            line_width: 40,
            focus_unit: "paragraph".into(),
            live_preview: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
struct DayStats {
    /// Net words written that day (negative if more was cut than added).
    #[serde(default)]
    words: i64,
}

/// Writing history, stored in `.talcum/history.json`.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct History {
    version: u32,
    /// Keyed by local date, `YYYY-MM-DD`.
    #[serde(default)]
    days: BTreeMap<String, DayStats>,
}

impl Default for History {
    fn default() -> Self {
        History {
            version: 1,
            days: BTreeMap::new(),
        }
    }
}

/// Serialises read-modify-write cycles on history files across command threads.
static HISTORY_LOCK: Mutex<()> = Mutex::new(());

fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// Counts whitespace-separated tokens containing at least one letter or digit,
/// so bare markdown markers (`#`, `-`, `*`) are not counted. Must stay in sync
/// with `countWords` in `src/lib/wordcount.ts`.
fn count_words(text: &str) -> usize {
    text.split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .count()
}

/// Resolves a scene file name inside the project, rejecting anything that
/// could escape the scenes directory.
fn scene_path(root: &Path, file: &str) -> CmdResult<PathBuf> {
    if file.is_empty() || file.starts_with('.') || file.contains(['/', '\\']) {
        return Err(format!("invalid scene file name: {file:?}"));
    }
    Ok(root.join(SCENES_DIR).join(file))
}

/// Writes via a temp file + rename so a crash mid-write never truncates a scene.
fn write_atomic(path: &Path, contents: &[u8]) -> CmdResult<()> {
    let mut tmp_name = path.file_name().ok_or("bad path")?.to_os_string();
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    let mut f = File::create(&tmp).map_err(err)?;
    f.write_all(contents).map_err(err)?;
    f.sync_all().map_err(err)?;
    fs::rename(&tmp, path).map_err(err)
}

fn write_manifest(root: &Path, manifest: &Manifest) -> CmdResult<()> {
    let json = serde_json::to_string_pretty(manifest).map_err(err)?;
    write_atomic(&root.join(MANIFEST_FILE), json.as_bytes())
}

fn create_scene_file(root: &Path, title: &str) -> CmdResult<Scene> {
    let id = new_id();
    let file = format!("{id}.md");
    fs::write(scene_path(root, &file)?, "").map_err(err)?;
    Ok(Scene {
        id,
        title: title.to_string(),
        file,
        synopsis: String::new(),
        status: SceneStatus::default(),
        pov: String::new(),
        tags: Vec::new(),
    })
}

/// Opens the project at `root`, initialising a new one if no manifest exists.
#[tauri::command]
fn open_project(root: String) -> CmdResult<Project> {
    let root_path = Path::new(&root);
    fs::create_dir_all(root_path.join(SCENES_DIR)).map_err(err)?;

    let manifest_path = root_path.join(MANIFEST_FILE);
    let manifest = if manifest_path.exists() {
        let text = fs::read_to_string(&manifest_path).map_err(err)?;
        serde_json::from_str(&text).map_err(|e| format!("{MANIFEST_FILE}: {e}"))?
    } else {
        let title = root_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".into());
        let manifest = Manifest {
            version: 1,
            title,
            word_goal: None,
            daily_goal: None,
            session_goal: None,
            settings: Settings::default(),
            chapters: vec![Chapter {
                id: new_id(),
                title: "Chapter 1".into(),
                scenes: vec![create_scene_file(root_path, "Scene 1")?],
            }],
        };
        write_manifest(root_path, &manifest)?;
        manifest
    };

    let mut word_counts = HashMap::new();
    for scene in manifest.chapters.iter().flat_map(|c| &c.scenes) {
        // A missing scene file counts as empty; it is recreated on first save.
        let text = fs::read_to_string(scene_path(root_path, &scene.file)?).unwrap_or_default();
        word_counts.insert(scene.file.clone(), count_words(&text));
    }

    Ok(Project {
        root,
        manifest,
        word_counts,
    })
}

#[tauri::command]
fn save_manifest(root: String, manifest: Manifest) -> CmdResult<()> {
    write_manifest(Path::new(&root), &manifest)
}

#[tauri::command]
fn read_scene(root: String, file: String) -> CmdResult<String> {
    let path = scene_path(Path::new(&root), &file)?;
    match fs::read_to_string(&path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(err(e)),
    }
}

#[tauri::command]
fn write_scene(root: String, file: String, content: String) -> CmdResult<()> {
    write_atomic(&scene_path(Path::new(&root), &file)?, content.as_bytes())
}

/// Creates an empty scene file and returns its manifest entry. The caller is
/// responsible for inserting it into the manifest and saving.
#[tauri::command]
fn new_scene(root: String, title: String) -> CmdResult<Scene> {
    create_scene_file(Path::new(&root), &title)
}

#[tauri::command]
fn generate_id() -> String {
    new_id()
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// Loads the history file. A missing file is an empty history; an unreadable
/// one is an error, so it is never silently overwritten.
fn load_history(root: &Path) -> CmdResult<History> {
    let path = root.join(META_DIR).join(HISTORY_FILE);
    match fs::read_to_string(&path) {
        Ok(text) => {
            serde_json::from_str(&text).map_err(|e| format!("{META_DIR}/{HISTORY_FILE}: {e}"))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(History::default()),
        Err(e) => Err(err(e)),
    }
}

#[tauri::command]
fn read_history(root: String) -> CmdResult<History> {
    load_history(Path::new(&root))
}

/// Adds `words` (possibly negative) to the net count for `date` (`YYYY-MM-DD`,
/// the frontend's local date) and returns that day's updated stats.
#[tauri::command]
fn record_words(root: String, date: String, words: i64) -> CmdResult<DayStats> {
    if !is_date(&date) {
        return Err(format!("invalid date: {date:?}"));
    }
    let root_path = Path::new(&root);
    let _guard = HISTORY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut history = load_history(root_path)?;
    let day = history.days.entry(date).or_default();
    day.words += words;
    let result = day.clone();
    let dir = root_path.join(META_DIR);
    fs::create_dir_all(&dir).map_err(err)?;
    let json = serde_json::to_string_pretty(&history).map_err(err)?;
    write_atomic(&dir.join(HISTORY_FILE), json.as_bytes())?;
    Ok(result)
}

/// Moves a scene file into `.trash/` rather than deleting it.
#[tauri::command]
fn trash_scene(root: String, file: String) -> CmdResult<()> {
    let root_path = Path::new(&root);
    let src = scene_path(root_path, &file)?;
    if !src.exists() {
        return Ok(());
    }
    let trash = root_path.join(TRASH_DIR);
    fs::create_dir_all(&trash).map_err(err)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    fs::rename(&src, trash.join(format!("{stamp}-{file}"))).map_err(err)
}

/// The user's locale in the `language_COUNTRY` form WebKitGTK expects
/// (e.g. `en_US.UTF-8` -> `en_US`), falling back to `en_US`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn spellcheck_language() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|var| std::env::var(var).ok())
        .find(|v| !v.is_empty() && v != "C" && v != "POSIX" && !v.starts_with("C."))
        .and_then(|v| v.split(['.', '@']).next().map(str::to_owned))
        .unwrap_or_else(|| "en_US".into())
}

/// WebKitGTK ships with spellchecking disabled and wry never enables it.
#[cfg(target_os = "linux")]
fn enable_spellcheck(app: &tauri::App) {
    use tauri::Manager;
    use webkit2gtk::{WebContextExt, WebViewExt};

    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let language = spellcheck_language();
    let result = window.with_webview(move |webview| {
        if let Some(ctx) = webview.inner().context() {
            ctx.set_spell_checking_languages(&[&language]);
            ctx.set_spell_checking_enabled(true);
        }
    });
    if let Err(e) = result {
        eprintln!("could not enable spellcheck: {e}");
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|_app| {
            #[cfg(target_os = "linux")]
            enable_spellcheck(_app);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            open_project,
            save_manifest,
            read_scene,
            write_scene,
            new_scene,
            generate_id,
            trash_scene,
            read_history,
            record_words,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_words_ignoring_markdown_markers() {
        assert_eq!(count_words("# Chapter One\n\n- She *ran* — fast."), 5);
        assert_eq!(count_words(""), 0);
        assert_eq!(count_words("don't stop"), 2);
    }

    #[test]
    fn rejects_escaping_scene_paths() {
        let root = Path::new("/tmp/p");
        assert!(scene_path(root, "../x.md").is_err());
        assert!(scene_path(root, "a/b.md").is_err());
        assert!(scene_path(root, ".hidden").is_err());
        assert!(scene_path(root, "").is_err());
        assert!(scene_path(root, "abc.md").is_ok());
    }

    #[test]
    fn validates_dates() {
        assert!(is_date("2026-12-21"));
        assert!(!is_date("2026-1-21"));
        assert!(!is_date("2026/12/21"));
        assert!(!is_date("../../etc/x"));
    }

    #[test]
    fn records_words_per_day() {
        let dir = std::env::temp_dir().join(format!("talcum-test-{}", new_id()));
        fs::create_dir_all(&dir).unwrap();
        let root = dir.to_string_lossy().into_owned();
        assert!(read_history(root.clone()).unwrap().days.is_empty());
        record_words(root.clone(), "2026-12-21".into(), 120).unwrap();
        let day = record_words(root.clone(), "2026-12-21".into(), -20).unwrap();
        assert_eq!(day.words, 100);
        record_words(root.clone(), "2026-12-22".into(), 5).unwrap();
        let history = read_history(root.clone()).unwrap();
        assert_eq!(history.days.len(), 2);
        assert_eq!(history.days["2026-12-21"].words, 100);
        assert!(record_words(root.clone(), "bogus".into(), 1).is_err());

        // A corrupt history file must not be clobbered.
        let path = dir.join(META_DIR).join(HISTORY_FILE);
        fs::write(&path, "{ not json").unwrap();
        assert!(record_words(root, "2026-12-21".into(), 1).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ not json");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn loads_manifest_without_goal_fields() {
        let json = r#"{"version":1,"title":"T","chapters":[]}"#;
        let m: Manifest = serde_json::from_str(json).unwrap();
        assert_eq!(
            (m.word_goal, m.daily_goal, m.session_goal),
            (None, None, None)
        );
        assert_eq!(m.settings, Settings::default());
    }

    #[test]
    fn fills_in_missing_settings_fields() {
        let json =
            r#"{"version":1,"title":"T","chapters":[],"settings":{"theme":"sepia","fontSize":22}}"#;
        let m: Manifest = serde_json::from_str(json).unwrap();
        assert_eq!(m.settings.theme, "sepia");
        assert_eq!(m.settings.font_size, 22);
        assert_eq!(m.settings.font, "serif");
        assert_eq!(m.settings.line_width, 40);
        assert_eq!(m.settings.focus_unit, "paragraph");
        assert!(m.settings.live_preview);
    }

    #[test]
    fn loads_scene_without_metadata_and_round_trips_it() {
        let json = r#"{"id":"a","title":"S","file":"a.md"}"#;
        let scene: Scene = serde_json::from_str(json).unwrap();
        assert_eq!(scene.status, SceneStatus::Draft);
        assert!(scene.pov.is_empty() && scene.tags.is_empty() && scene.synopsis.is_empty());

        let json =
            r#"{"id":"a","title":"S","file":"a.md","status":"revised","pov":"Ann","tags":["x"]}"#;
        let scene: Scene = serde_json::from_str(json).unwrap();
        let out = serde_json::to_value(&scene).unwrap();
        assert_eq!(out["status"], "revised");
        assert_eq!(out["pov"], "Ann");
        assert_eq!(out["tags"][0], "x");
    }

    #[test]
    fn opens_new_project_and_round_trips_scene() {
        let dir = std::env::temp_dir().join(format!("talcum-test-{}", new_id()));
        let root = dir.to_string_lossy().into_owned();
        let project = open_project(root.clone()).unwrap();
        let file = project.manifest.chapters[0].scenes[0].file.clone();
        write_scene(root.clone(), file.clone(), "Hello there world".into()).unwrap();
        assert_eq!(
            read_scene(root.clone(), file.clone()).unwrap(),
            "Hello there world"
        );
        let reopened = open_project(root.clone()).unwrap();
        assert_eq!(reopened.word_counts[&file], 3);
        trash_scene(root, file.clone()).unwrap();
        assert!(!dir.join(SCENES_DIR).join(&file).exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
