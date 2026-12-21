//! Talcum backend: project/manuscript storage on disk.
//!
//! A project is a plain folder:
//!
//! ```text
//! my-novel/
//!   talcum.json      manifest: title, chapter/scene order, metadata
//!   scenes/*.md      one markdown file per scene
//!   .trash/          deleted scenes are moved here, never removed
//! ```

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Display;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

const MANIFEST_FILE: &str = "talcum.json";
const SCENES_DIR: &str = "scenes";
const TRASH_DIR: &str = ".trash";

type CmdResult<T> = Result<T, String>;

fn err(e: impl Display) -> String {
    e.to_string()
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Scene {
    id: String,
    title: String,
    file: String,
    #[serde(default)]
    synopsis: String,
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
    fn opens_new_project_and_round_trips_scene() {
        let dir = std::env::temp_dir().join(format!("talcum-test-{}", new_id()));
        let root = dir.to_string_lossy().into_owned();
        let project = open_project(root.clone()).unwrap();
        let file = project.manifest.chapters[0].scenes[0].file.clone();
        write_scene(root.clone(), file.clone(), "Hello there world".into()).unwrap();
        assert_eq!(read_scene(root.clone(), file.clone()).unwrap(), "Hello there world");
        let reopened = open_project(root.clone()).unwrap();
        assert_eq!(reopened.word_counts[&file], 3);
        trash_scene(root, file.clone()).unwrap();
        assert!(!dir.join(SCENES_DIR).join(&file).exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
