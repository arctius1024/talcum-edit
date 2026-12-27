//! Talcum backend: project/manuscript storage on disk.
//!
//! A project is a plain folder:
//!
//! ```text
//! my-novel/
//!   talcum.json      manifest: title, chapter/scene order, metadata
//!   scenes/*.md      one markdown file per scene
//!   notes/**/*.md    notes, named by title; listed from disk, not in the manifest
//!   .trash/          deleted scenes are moved here, never removed
//!   .talcum/         growing per-project data (writing history, dictionary, snapshots, reviews)
//! ```

mod ai;
mod backup;
mod desktop;
mod docx;
mod export;
mod import;
mod links;
#[cfg(target_os = "macos")]
mod menu;
mod notes;
mod reviews;
mod search;
mod snapshot;
mod spell;
mod trash;
mod watch;

use watch::SceneWatch;

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Display;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MANIFEST_FILE: &str = "talcum.json";
/// The newest project format this Talcum can read.
const MANIFEST_VERSION: u32 = 1;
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

#[derive(Serialize, Deserialize, Clone, Debug)]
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
    #[serde(default)]
    backup: backup::BackupConfig,
    #[serde(default)]
    export: export::ExportOptions,
    chapters: Vec<Chapter>,
    /// Scenes without a place in the book yet: searched, linked and backed up
    /// like the others, but not counted or exported.
    #[serde(default)]
    sketches: Vec<Scene>,
}

impl Manifest {
    /// Every scene in manuscript order, then the sketches.
    fn all_scenes(&self) -> impl Iterator<Item = &Scene> {
        self.chapters
            .iter()
            .flat_map(|c| &c.scenes)
            .chain(&self.sketches)
    }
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
    /// Show the scene's title and details above its text.
    scene_heading: bool,
    /// Spellcheck dictionary (e.g. `en_US`); empty for the system language.
    language: String,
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
            scene_heading: true,
            language: String::new(),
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
    if file.is_empty() || file.starts_with('.') || file.contains(['/', '\\']) || names_drive(file) {
        return Err(format!("invalid scene file name: {file:?}"));
    }
    Ok(root.join(SCENES_DIR).join(file))
}

/// Whether Windows would read `name` as being on another drive (`C:x.md`) or as a
/// hidden stream of a file (`x.md:y`).
fn names_drive(name: &str) -> bool {
    cfg!(windows) && name.contains(':')
}

/// `path` as people write it: Windows resolves paths to the form `\\?\C:\…`, which
/// other programs may not take. Compare resolved paths before this, not after.
fn plain_path(path: &Path) -> PathBuf {
    dunce::simplified(path).to_path_buf()
}

/// Renames a file or folder. On Windows that fails while another program, such as a
/// virus scanner or a sync client, has it open, usually for a moment: try again.
fn rename(from: impl AsRef<Path>, to: impl AsRef<Path>) -> std::io::Result<()> {
    /// `ERROR_ACCESS_DENIED`, `ERROR_SHARING_VIOLATION` and `ERROR_LOCK_VIOLATION`.
    const IN_USE: [i32; 3] = [5, 32, 33];
    let mut wait = 10;
    loop {
        match fs::rename(&from, &to) {
            Err(e)
                if cfg!(windows)
                    && wait < 500
                    && e.raw_os_error().is_some_and(|code| IN_USE.contains(&code)) =>
            {
                std::thread::sleep(std::time::Duration::from_millis(wait));
                wait *= 2;
            }
            result => return result,
        }
    }
}

/// Resolves the file name of a scene, or the project path of a note (`notes/…`).
fn content_path(root: &Path, file: &str) -> CmdResult<PathBuf> {
    if notes::is_note(file) {
        notes::note_path(root, file)
    } else {
        scene_path(root, file)
    }
}

/// Writes via a temp file + rename so a crash mid-write never truncates a scene.
fn write_atomic(path: &Path, contents: &[u8]) -> CmdResult<()> {
    let mut tmp_name = path.file_name().ok_or("bad path")?.to_os_string();
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    let mut f = File::create(&tmp).map_err(err)?;
    f.write_all(contents).map_err(err)?;
    f.sync_all().map_err(err)?;
    drop(f);
    rename(&tmp, path).map_err(err)
}

fn load_manifest(root: &Path) -> CmdResult<Manifest> {
    #[derive(Deserialize)]
    struct Format {
        version: u32,
    }
    let text = fs::read_to_string(root.join(MANIFEST_FILE)).map_err(err)?;
    let invalid = |e| format!("{MANIFEST_FILE}: {e}");
    // Checked by itself first: the rest of a newer manifest may not be readable at all, and
    // saving it would drop what this version doesn't know.
    let Format { version } = serde_json::from_str(&text).map_err(invalid)?;
    if version > MANIFEST_VERSION {
        return Err(
            "This project was made by a newer version of Talcum. Update Talcum to open it.".into(),
        );
    }
    serde_json::from_str(&text).map_err(invalid)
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
#[tauri::command(async)]
fn open_project(root: String) -> CmdResult<Project> {
    let root_path = Path::new(&root);
    backup::refuse_backup(root_path)?;
    fs::create_dir_all(root_path.join(SCENES_DIR)).map_err(err)?;

    let manifest_path = root_path.join(MANIFEST_FILE);
    let manifest = if manifest_path.exists() {
        load_manifest(root_path)?
    } else {
        let title = root_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".into());
        let manifest = Manifest {
            version: MANIFEST_VERSION,
            title,
            word_goal: None,
            daily_goal: None,
            session_goal: None,
            settings: Settings::default(),
            backup: backup::BackupConfig::default(),
            export: Default::default(),
            chapters: vec![Chapter {
                id: new_id(),
                title: "Chapter 1".into(),
                scenes: vec![create_scene_file(root_path, "Scene 1")?],
            }],
            sketches: Vec::new(),
        };
        write_manifest(root_path, &manifest)?;
        manifest
    };

    let mut word_counts = HashMap::new();
    for scene in manifest.all_scenes() {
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

/// Reads a scene or note (empty if missing), recording what was read for change detection.
fn read_scene_text(watch: &SceneWatch, root: &Path, file: &str) -> CmdResult<String> {
    match fs::read_to_string(content_path(root, file)?) {
        Ok(text) => {
            watch.note_read(root, file, Some(text.as_bytes()));
            Ok(text)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            watch.note_read(root, file, None);
            Ok(String::new())
        }
        Err(e) => Err(err(e)),
    }
}

#[tauri::command]
fn read_scene(watch: tauri::State<SceneWatch>, root: String, file: String) -> CmdResult<String> {
    read_scene_text(&watch, Path::new(&root), &file)
}

/// Saves a scene or note. Fails with a `conflict:` error if the file changed on disk
/// since Talcum last read or wrote it, unless `force` is set.
#[tauri::command]
fn write_scene(
    watch: tauri::State<SceneWatch>,
    root: String,
    file: String,
    content: String,
    force: Option<bool>,
) -> CmdResult<()> {
    watch.write(
        Path::new(&root),
        &file,
        content.as_bytes(),
        force.unwrap_or(false),
    )
}

/// Creates an empty scene file and returns its manifest entry. The caller is
/// responsible for inserting it into the manifest and saving.
#[tauri::command]
fn new_scene(watch: tauri::State<SceneWatch>, root: String, title: String) -> CmdResult<Scene> {
    let root = Path::new(&root);
    let scene = create_scene_file(root, &title)?;
    watch.note_read(root, &scene.file, Some(b""));
    Ok(scene)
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

fn trash_dir(root: &Path) -> CmdResult<PathBuf> {
    let trash = root.join(TRASH_DIR);
    fs::create_dir_all(&trash).map_err(err)?;
    Ok(trash)
}

fn unix_stamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Saves `content` to `.trash/<stamp>-<scene>.<label>.md`, e.g. to keep the
/// version not chosen when resolving a conflict. Never overwrites a file.
#[tauri::command]
fn stash_version(root: String, file: String, content: String, label: String) -> CmdResult<()> {
    let root = Path::new(&root);
    scene_path(root, &file)?;
    if label.is_empty() || !label.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(format!("invalid label: {label:?}"));
    }
    let trash = trash_dir(root)?;
    let stem = file.strip_suffix(".md").unwrap_or(&file);
    let stamp = unix_stamp();
    for n in 0.. {
        let suffix = if n == 0 {
            String::new()
        } else {
            format!("-{n}")
        };
        let path = trash.join(format!("{stamp}-{stem}.{label}{suffix}.md"));
        if !path.exists() {
            return write_atomic(&path, content.as_bytes());
        }
    }
    unreachable!()
}

pub fn run() {
    // Must come first: it sets an environment variable before threads start.
    let spell_state = spell::init();
    desktop::use_native_dialogs();
    let mut context = tauri::generate_context!();
    if cfg!(debug_assertions) {
        // The development version runs beside an installed one, with its own settings.
        context.config_mut().identifier.push_str(".dev");
    }
    let project = desktop::project_argument();
    #[cfg(target_os = "linux")]
    let Some(instance) = desktop::Instance::claim(&context.config().identifier, project.as_deref())
    else {
        return spell_state.cleanup();
    };
    #[cfg(target_os = "linux")]
    desktop::name_windows(&context.config().identifier);
    if !cfg!(debug_assertions) {
        desktop::adopt_old_folders(&context.config().identifier);
    }
    let builder = tauri::Builder::default();
    // Must be the first plugin: it ends a second Talcum before that does anything.
    #[cfg(windows)]
    let builder = builder.plugin(desktop::single_instance());
    builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(spell_state)
        .manage(SceneWatch::default())
        .manage(ai::AiState::default())
        .manage(desktop::Requested(Mutex::new(project)))
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            menu::set_up(app)?;
            #[cfg(target_os = "linux")]
            {
                use tauri::Manager;
                instance.connect(app.handle());
                app.manage(instance);
            }
            spell::enable_on_startup(app);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            open_project,
            save_manifest,
            read_scene,
            write_scene,
            new_scene,
            generate_id,
            desktop::take_requested_project,
            desktop::menu_entry,
            desktop::set_menu_entry,
            links::list_links,
            links::rewrite_links,
            notes::list_notes,
            notes::new_note,
            notes::rename_note,
            trash::trash_scene,
            trash::trash_note,
            trash::stash_note,
            trash::restore_note,
            trash::list_trash,
            trash::read_trash,
            trash::restore_trash,
            stash_version,
            ai::ai_config,
            ai::save_ai_config,
            ai::test_ai,
            ai::review_scene,
            ai::cancel_review,
            reviews::read_reviews,
            reviews::save_reviews,
            backup::back_up_project,
            backup::list_backups,
            backup::restore_backup,
            backup::restore_in_place,
            export::export_project,
            export::export_tools,
            import::preview_import,
            import::import_markdown,
            search::search_project,
            search::replace_in_scenes,
            search::undo_replace,
            snapshot::take_snapshot,
            snapshot::list_snapshots,
            snapshot::read_snapshot,
            snapshot::trash_snapshot,
            watch::watch_project,
            read_history,
            record_words,
            spell::spell_languages,
            spell::activate_spellcheck,
            spell::read_dictionary,
            spell::write_dictionary,
            spell::sync_learned_words,
        ])
        .build(context)
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                use tauri::Manager;
                app.state::<spell::SpellState>().cleanup();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_words_ignoring_markdown_markers() {
        // The frontend's `countWords` is tested with the same cases.
        let cases: Vec<(String, usize)> =
            serde_json::from_str(include_str!("../../tests/wordcount.json")).unwrap();
        for (text, words) in cases {
            assert_eq!(count_words(&text), words, "{text:?}");
        }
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
        assert_eq!(m.backup, backup::BackupConfig::default());
        assert_eq!(m.export, export::ExportOptions::default());
    }

    #[test]
    fn refuses_projects_from_a_newer_talcum() {
        let dir = std::env::temp_dir().join(format!("talcum-test-{}", new_id()));
        fs::create_dir_all(&dir).unwrap();
        // Its chapters may look nothing like today's.
        let json = r#"{"version":2,"title":"T","chapters":{"a":1}}"#;
        fs::write(dir.join(MANIFEST_FILE), json).unwrap();
        let e = open_project(dir.to_string_lossy().into_owned())
            .err()
            .unwrap();
        assert!(e.contains("newer version"), "{e}");
        assert_eq!(fs::read_to_string(dir.join(MANIFEST_FILE)).unwrap(), json);
        fs::remove_dir_all(dir).unwrap();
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
        assert!(m.settings.scene_heading);
        assert!(m.settings.language.is_empty());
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
        let watch = SceneWatch::default();
        watch
            .write(&dir, &file, b"Hello there world", false)
            .unwrap();
        assert_eq!(
            read_scene_text(&watch, &dir, &file).unwrap(),
            "Hello there world"
        );
        let reopened = open_project(root.clone()).unwrap();
        assert_eq!(reopened.word_counts[&file], 3);
        trash::trash_scene_file(&watch, &dir, &file, None).unwrap();
        assert!(!dir.join(SCENES_DIR).join(&file).exists());

        stash_version(root.clone(), file.clone(), "kept".into(), "mine".into()).unwrap();
        stash_version(root.clone(), file.clone(), "kept too".into(), "mine".into()).unwrap();
        let stashed = fs::read_dir(dir.join(TRASH_DIR)).unwrap().count();
        assert_eq!(
            stashed, 3,
            "trashed scene + two stashed versions, none overwritten"
        );
        assert!(stash_version(root, file, "x".into(), "../x".into()).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
