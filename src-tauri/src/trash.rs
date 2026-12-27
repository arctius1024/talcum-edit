//! The project trash: browsing `.trash/` and restoring from it.
//!
//! Nothing in Talcum is deleted, only moved here: trashed scenes, versions
//! set aside when resolving a conflict, and pruned or deleted snapshots.
//! Trashed scenes get a `<name>.json` sidecar recording their manifest entry
//! and position, so they can be put back where they were; trashed notes
//! (`<stamp>-note.<Title>.md`) get one recording their path.

use crate::notes::{free_file, note_path};
use crate::watch::SceneWatch;
use crate::{
    CmdResult, Scene, SceneStatus, TRASH_DIR, count_words, err, new_id, scene_path, trash_dir,
    unix_stamp, write_atomic,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// The `chapter_id` of a trashed sketch; `SKETCHES` in `src/lib/binder.ts`.
pub const SKETCHES: &str = "sketches";

/// Where a trashed scene was in the manifest.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SceneOrigin {
    pub scene: Scene,
    pub chapter_id: String,
    pub chapter_title: String,
    pub chapter_index: usize,
    pub scene_index: usize,
}

/// The sidecar of a trashed note.
#[derive(Serialize, Deserialize)]
struct NoteOrigin {
    /// Its project path, e.g. `notes/Characters/Mara.md`.
    note: String,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum TrashKind {
    /// A deleted scene.
    Scene,
    /// A version set aside when resolving a conflict (`label` is `disk` or `mine`).
    Version,
    /// A pruned or deleted snapshot (`label` is its id).
    Snapshot,
    /// A deleted note, or a version of one from a conflict (`label` is its title).
    Note,
    Other,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TrashItem {
    /// File name inside `.trash/`.
    name: String,
    kind: TrashKind,
    /// When it was trashed, in unix seconds (0 if unknown).
    trashed: u64,
    /// The scene file it came from, if known.
    scene_file: Option<String>,
    label: String,
    words: usize,
    /// Start of the first non-blank line.
    excerpt: String,
    origin: Option<SceneOrigin>,
    /// For notes: the project path to restore to.
    note: Option<String>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Trash {
    /// Absolute path of `.trash/`.
    path: String,
    /// Total size of its files.
    bytes: u64,
    /// Newest first.
    items: Vec<TrashItem>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Restored {
    /// The manifest entry to insert (titled from its origin, or "Restored scene").
    scene: Scene,
    kind: TrashKind,
    scene_file: Option<String>,
    label: String,
    origin: Option<SceneOrigin>,
}

fn sidecar(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".json");
    path.with_file_name(name)
}

/// Moves a scene file into `.trash/`, recording `origin` beside it first.
pub fn trash_scene_file(
    watch: &SceneWatch,
    root: &Path,
    file: &str,
    origin: Option<&SceneOrigin>,
) -> CmdResult<()> {
    let src = scene_path(root, file)?;
    if !src.exists() {
        return Ok(());
    }
    let dest = trash_dir(root)?.join(format!("{}-{file}", unix_stamp()));
    if let Some(origin) = origin {
        let json = serde_json::to_string_pretty(origin).map_err(err)?;
        write_atomic(&sidecar(&dest), json.as_bytes())?;
    }
    // Recorded first so the watcher doesn't report our own removal.
    let previous = watch.note_removed(root, file);
    let result = crate::rename(&src, &dest).map_err(err);
    if result.is_err() {
        watch.restore(root, file, previous);
        let _ = fs::remove_file(sidecar(&dest));
    }
    result
}

/// Moves a scene file into `.trash/` rather than deleting it. `origin`
/// records where it was, for restoring.
#[tauri::command]
pub fn trash_scene(
    watch: tauri::State<SceneWatch>,
    root: String,
    file: String,
    origin: Option<SceneOrigin>,
) -> CmdResult<()> {
    trash_scene_file(&watch, Path::new(&root), &file, origin.as_ref())
}

/// Where to put a note in the trash: a free `<stamp>-note[-n].<Title>.md`, with
/// its sidecar already written.
fn note_dest(root: &Path, file: &str) -> CmdResult<PathBuf> {
    let path = note_path(root, file)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let trash = trash_dir(root)?;
    let stamp = unix_stamp();
    let dest = (1..)
        .map(|n| match n {
            1 => trash.join(format!("{stamp}-note.{name}")),
            _ => trash.join(format!("{stamp}-note-{n}.{name}")),
        })
        .find(|p| !p.exists())
        .expect("unbounded range");
    let origin = NoteOrigin {
        note: file.to_owned(),
    };
    let json = serde_json::to_string_pretty(&origin).map_err(err)?;
    write_atomic(&sidecar(&dest), json.as_bytes())?;
    Ok(dest)
}

fn trash_note_file(watch: &SceneWatch, root: &Path, file: &str) -> CmdResult<()> {
    let src = note_path(root, file)?;
    if !src.exists() {
        return Ok(());
    }
    let dest = note_dest(root, file)?;
    let previous = watch.note_removed(root, file);
    let result = crate::rename(&src, &dest).map_err(err);
    if result.is_err() {
        watch.restore(root, file, previous);
        let _ = fs::remove_file(sidecar(&dest));
    }
    result
}

/// Moves a note into `.trash/`.
#[tauri::command]
pub fn trash_note(watch: tauri::State<SceneWatch>, root: String, file: String) -> CmdResult<()> {
    trash_note_file(&watch, Path::new(&root), &file)
}

/// Saves `content` in `.trash/` as if it were a deleted note `file`, e.g. to
/// keep the version not chosen when resolving a conflict.
#[tauri::command]
pub fn stash_note(root: String, file: String, content: String) -> CmdResult<()> {
    write_atomic(&note_dest(Path::new(&root), &file)?, content.as_bytes())
}

fn restore_note_file(watch: &SceneWatch, root: &Path, name: &str) -> CmdResult<String> {
    let src = trash_path(root, name)?;
    let text = fs::read(&src).map_err(err)?;
    let (_, kind, _, title) = classify(name);
    if kind != TrashKind::Note {
        return Err(format!("not a note: {name:?}"));
    }
    let file = free_file(root, &note_origin(&src, &title))?;
    let dest = note_path(root, &file)?;
    fs::create_dir_all(dest.parent().ok_or("bad path")?).map_err(err)?;
    let previous = watch.note_read(root, &file, Some(&text));
    if let Err(e) = crate::rename(&src, &dest) {
        watch.restore(root, &file, previous);
        return Err(err(e));
    }
    let _ = fs::remove_file(sidecar(&src));
    Ok(file)
}

/// Moves a note from the trash back to its folder (numbered if its name is
/// taken) and returns its project path.
#[tauri::command]
pub fn restore_note(
    watch: tauri::State<SceneWatch>,
    root: String,
    name: String,
) -> CmdResult<String> {
    restore_note_file(&watch, Path::new(&root), &name)
}

/// Splits a trash file name into (stamp, kind, scene file, label).
fn classify(name: &str) -> (u64, TrashKind, Option<String>, String) {
    let base = name.strip_suffix(".md").unwrap_or(name);
    let Some((stamp, rest)) = base
        .split_once('-')
        .and_then(|(s, r)| Some((s.parse::<u64>().ok()?, r)))
    else {
        return (0, TrashKind::Other, None, String::new());
    };
    // Scene files are named by uuid, so none is called `note`.
    if let Some((stem, title)) = rest.split_once('.')
        && (stem == "note" || stem.starts_with("note-"))
        && !title.is_empty()
    {
        return (stamp, TrashKind::Note, None, title.to_owned());
    }
    let (kind, stem, label) = match rest.split_once('.') {
        None => (TrashKind::Scene, rest, ""),
        Some((stem, suffix)) => match suffix.strip_prefix("snapshot-") {
            Some(id) => (TrashKind::Snapshot, stem, id),
            None => {
                let label = suffix.split('-').next().unwrap_or_default();
                let known = !label.is_empty() && label.chars().all(|c| c.is_ascii_alphanumeric());
                let kind = if known {
                    TrashKind::Version
                } else {
                    TrashKind::Other
                };
                (kind, stem, label)
            }
        },
    };
    let scene_file = (!stem.is_empty()).then(|| format!("{stem}.md"));
    (stamp, kind, scene_file, label.to_owned())
}

/// Resolves a file name inside `.trash/`, rejecting anything that could escape it.
fn trash_path(root: &Path, name: &str) -> CmdResult<PathBuf> {
    if !name.ends_with(".md")
        || name.starts_with('.')
        || name.contains(['/', '\\'])
        || crate::names_drive(name)
    {
        return Err(format!("invalid trash item: {name:?}"));
    }
    Ok(root.join(TRASH_DIR).join(name))
}

fn excerpt(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    match line.char_indices().nth(120) {
        Some((i, _)) => format!("{}…", &line[..i]),
        None => line.to_owned(),
    }
}

fn read_origin(path: &Path) -> Option<SceneOrigin> {
    serde_json::from_str(&fs::read_to_string(sidecar(path)).ok()?).ok()
}

/// The path a trashed note came from; `notes/<Title>.md` if its sidecar is missing.
fn note_origin(path: &Path, title: &str) -> String {
    fs::read_to_string(sidecar(path))
        .ok()
        .and_then(|t| serde_json::from_str::<NoteOrigin>(&t).ok())
        .map_or_else(|| format!("notes/{title}.md"), |o| o.note)
}

fn list(root: &Path) -> CmdResult<Trash> {
    let dir = root.join(TRASH_DIR);
    let mut trash = Trash {
        path: dir.to_string_lossy().into_owned(),
        bytes: 0,
        items: Vec::new(),
    };
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(trash),
        Err(e) => return Err(err(e)),
    };
    for entry in entries {
        let entry = entry.map_err(err)?;
        let Some(meta) = entry.metadata().ok().filter(|m| m.is_file()) else {
            continue; // a folder, or moved since it was listed
        };
        trash.bytes += meta.len();
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !name.ends_with(".md") || name.starts_with('.') {
            continue; // sidecars, temp files
        }
        let path = entry.path();
        let text = fs::read_to_string(&path).unwrap_or_default();
        let (trashed, kind, scene_file, label) = classify(&name);
        let origin = if kind == TrashKind::Scene {
            read_origin(&path)
        } else {
            None
        };
        let note = (kind == TrashKind::Note).then(|| note_origin(&path, &label));
        trash.items.push(TrashItem {
            words: count_words(&text),
            excerpt: excerpt(&text),
            name,
            kind,
            trashed,
            scene_file,
            label,
            origin,
            note,
        });
    }
    trash
        .items
        .sort_by(|a, b| (b.trashed, &b.name).cmp(&(a.trashed, &a.name)));
    Ok(trash)
}

fn restore(watch: &SceneWatch, root: &Path, name: &str) -> CmdResult<Restored> {
    let src = trash_path(root, name)?;
    let text = fs::read_to_string(&src).map_err(err)?;
    let (_, kind, scene_file, label) = classify(name);
    if kind == TrashKind::Note {
        return Err(format!("not a scene: {name:?}"));
    }
    let origin = if kind == TrashKind::Scene {
        read_origin(&src)
    } else {
        None
    };

    // A trashed scene keeps its file name when free, so its snapshots reconnect.
    let original = scene_file.clone().filter(|_| kind == TrashKind::Scene);
    let file = match original {
        Some(f) if scene_path(root, &f).is_ok_and(|p| !p.exists()) => f,
        _ => format!("{}.md", new_id()),
    };
    let dest = scene_path(root, &file)?;
    fs::create_dir_all(dest.parent().ok_or("bad path")?).map_err(err)?;
    let previous = watch.note_read(root, &file, Some(text.as_bytes()));
    if let Err(e) = crate::rename(&src, &dest) {
        watch.restore(root, &file, previous);
        return Err(err(e));
    }
    let _ = fs::remove_file(sidecar(&src));

    let scene = match &origin {
        Some(o) => Scene {
            file: file.clone(),
            ..o.scene.clone()
        },
        None => Scene {
            id: new_id(),
            title: "Restored scene".into(),
            file: file.clone(),
            synopsis: String::new(),
            status: SceneStatus::default(),
            pov: String::new(),
            tags: Vec::new(),
        },
    };
    Ok(Restored {
        scene,
        kind,
        scene_file,
        label,
        origin,
    })
}

/// Lists the project's trash, newest first.
#[tauri::command(async)]
pub fn list_trash(root: String) -> CmdResult<Trash> {
    list(Path::new(&root))
}

#[tauri::command]
pub fn read_trash(root: String, name: String) -> CmdResult<String> {
    fs::read_to_string(trash_path(Path::new(&root), &name)?).map_err(err)
}

/// Moves a trash item back into `scenes/` and returns the manifest entry for
/// it. The caller inserts it into the manifest (using `origin` when known).
#[tauri::command]
pub fn restore_trash(
    watch: tauri::State<SceneWatch>,
    root: String,
    name: String,
) -> CmdResult<Restored> {
    restore(&watch, Path::new(&root), &name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SCENES_DIR;

    fn project() -> (PathBuf, SceneWatch) {
        let root = std::env::temp_dir().join(format!("talcum-trash-test-{}", new_id()));
        fs::create_dir_all(root.join(SCENES_DIR)).unwrap();
        (root, SceneWatch::default())
    }

    fn origin(file: &str) -> SceneOrigin {
        SceneOrigin {
            scene: Scene {
                id: "s1".into(),
                title: "The Storm".into(),
                file: file.into(),
                synopsis: "Rain".into(),
                status: SceneStatus::Revised,
                pov: "Ann".into(),
                tags: vec!["sea".into()],
            },
            chapter_id: "c1".into(),
            chapter_title: "One".into(),
            chapter_index: 2,
            scene_index: 1,
        }
    }

    #[test]
    fn classifies_trash_names() {
        assert_eq!(
            classify("1700000000-abc.md"),
            (
                1700000000,
                TrashKind::Scene,
                Some("abc.md".into()),
                "".into()
            )
        );
        assert_eq!(classify("17-abc.disk.md").1, TrashKind::Version);
        assert_eq!(classify("17-abc.mine-2.md").3, "mine");
        assert_eq!(
            classify("17-abc.snapshot-1700-1.md"),
            (
                17,
                TrashKind::Snapshot,
                Some("abc.md".into()),
                "1700-1".into()
            )
        );
        assert_eq!(classify("notes.md").1, TrashKind::Other);
        assert_eq!(classify("17-abc.we ird.md").1, TrashKind::Other);
    }

    #[test]
    fn trashes_with_origin_and_restores_in_place() {
        let (root, watch) = project();
        fs::write(root.join(SCENES_DIR).join("a.md"), "Rain on the sea.").unwrap();
        trash_scene_file(&watch, &root, "a.md", Some(&origin("a.md"))).unwrap();
        assert!(!root.join(SCENES_DIR).join("a.md").exists());

        let trash = list(&root).unwrap();
        assert_eq!(trash.items.len(), 1, "sidecar is not an item");
        let item = &trash.items[0];
        assert_eq!((item.kind, item.words), (TrashKind::Scene, 4));
        assert_eq!(item.excerpt, "Rain on the sea.");
        assert_eq!(item.origin.as_ref().unwrap().scene.title, "The Storm");

        let restored = restore(&watch, &root, &item.name).unwrap();
        assert_eq!(restored.scene.file, "a.md", "original name kept");
        assert_eq!(
            (restored.scene.id.as_str(), restored.scene.pov.as_str()),
            ("s1", "Ann")
        );
        assert_eq!(restored.origin.unwrap().chapter_index, 2);
        assert_eq!(
            fs::read_to_string(root.join(SCENES_DIR).join("a.md")).unwrap(),
            "Rain on the sea."
        );
        assert_eq!(fs::read_dir(root.join(TRASH_DIR)).unwrap().count(), 0);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn restores_under_a_new_name_on_a_clash_and_versions_as_new_scenes() {
        let (root, watch) = project();
        let scenes = root.join(SCENES_DIR);
        fs::write(scenes.join("a.md"), "old").unwrap();
        trash_scene_file(&watch, &root, "a.md", None).unwrap();
        fs::write(scenes.join("a.md"), "new scene, same name").unwrap();
        fs::write(root.join(TRASH_DIR).join("5-a.disk.md"), "their version").unwrap();

        let items = list(&root).unwrap().items;
        let old = items.iter().find(|i| i.kind == TrashKind::Scene).unwrap();
        assert!(old.origin.is_none());
        let restored = restore(&watch, &root, &old.name).unwrap();
        assert_ne!(restored.scene.file, "a.md");
        assert_eq!(restored.scene.title, "Restored scene");
        assert_eq!(
            fs::read_to_string(scenes.join("a.md")).unwrap(),
            "new scene, same name"
        );
        assert_eq!(
            fs::read_to_string(scenes.join(&restored.scene.file)).unwrap(),
            "old"
        );

        let version = restore(&watch, &root, "5-a.disk.md").unwrap();
        assert_eq!(version.kind, TrashKind::Version);
        assert_eq!(
            (version.scene_file.as_deref(), version.label.as_str()),
            (Some("a.md"), "disk")
        );
        assert_ne!(version.scene.file, "a.md");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn trashes_and_restores_notes() {
        let (root, watch) = project();
        for folder in ["Characters", "Places"] {
            let file = format!("notes/{folder}/St. Mara.md");
            watch.write(&root, &file, folder.as_bytes(), false).unwrap();
            trash_note_file(&watch, &root, &file).unwrap();
        }
        let r = root.to_string_lossy().into_owned();
        stash_note(
            r,
            "notes/Places/St. Mara (disk version).md".into(),
            "v".into(),
        )
        .unwrap();
        let items = list(&root).unwrap().items;
        assert_eq!(items.len(), 3, "same name, same second: none overwritten");
        assert!(items.iter().all(|i| i.kind == TrashKind::Note));

        let of = |note: &str| {
            items
                .iter()
                .find(|i| i.note.as_deref() == Some(note))
                .unwrap()
        };
        let mara = of("notes/Places/St. Mara.md");
        assert_eq!(mara.label, "St. Mara");
        assert!(restore(&watch, &root, &mara.name).is_err(), "not a scene");
        watch
            .write(&root, "notes/Places/St. Mara.md", b"new", false)
            .unwrap();
        let file = restore_note_file(&watch, &root, &mara.name).unwrap();
        assert_eq!(file, "notes/Places/St. Mara 2.md");
        assert_eq!(fs::read_to_string(root.join(&file)).unwrap(), "Places");

        // Without its sidecar a note goes straight into `notes/`.
        let other = &of("notes/Characters/St. Mara.md").name;
        fs::remove_file(sidecar(&root.join(TRASH_DIR).join(other))).unwrap();
        let file = restore_note_file(&watch, &root, other).unwrap();
        assert_eq!(file, "notes/St. Mara.md");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_names_outside_the_trash() {
        let (root, watch) = project();
        let r = root.to_string_lossy().into_owned();
        for name in [
            "../talcum.json",
            "../scenes/a.md",
            "a/b.md",
            ".hidden.md",
            "x.json",
            "",
        ] {
            assert!(read_trash(r.clone(), name.into()).is_err(), "{name}");
            assert!(restore(&watch, &root, name).is_err(), "{name}");
        }
        assert!(
            list(&root).unwrap().items.is_empty(),
            "missing trash is empty"
        );
        fs::remove_dir_all(root).unwrap();
    }
}
