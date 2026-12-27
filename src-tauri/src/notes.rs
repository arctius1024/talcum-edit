//! Notes: characters, places and research, kept apart from the manuscript.
//!
//! A note is a markdown file `notes/<folder>/<Title>.md`. There is no manifest
//! entry: the files on disk are the list, so notes can be added, renamed and
//! edited with other programs. Commands name a note by its path in the project
//! with forward slashes (`notes/Characters/Mara.md`); reading and saving go
//! through `read_scene` / `write_scene`, which accept these paths too.

use crate::watch::SceneWatch;
use crate::{CmdResult, err};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub const NOTES_DIR: &str = "notes";
/// Folders offered even before they exist.
const DEFAULT_FOLDERS: [&str; 3] = ["Characters", "Places", "Research"];
/// Longest title in bytes; leaves room for the prefixes and suffixes of trashed files.
const MAX_TITLE: usize = 180;

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    /// Path in the project, e.g. `notes/Characters/Mara.md`.
    pub file: String,
    /// Folder inside `notes/`; empty for notes directly in it.
    folder: String,
    title: String,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Notes {
    /// The default folders, then any others found, sorted.
    folders: Vec<String>,
    /// Sorted by title.
    pub notes: Vec<Note>,
}

impl Note {
    fn new(folder: &str, title: &str) -> Note {
        let dir = if folder.is_empty() {
            NOTES_DIR.to_owned()
        } else {
            format!("{NOTES_DIR}/{folder}")
        };
        Note {
            file: format!("{dir}/{title}.md"),
            folder: folder.to_owned(),
            title: title.to_owned(),
        }
    }

    /// Splits a note's path, after validating it.
    fn parse(root: &Path, file: &str) -> CmdResult<Note> {
        note_path(root, file)?;
        let inner = &file[NOTES_DIR.len() + 1..file.len() - ".md".len()];
        let (folder, title) = inner.rsplit_once('/').unwrap_or(("", inner));
        Ok(Note::new(folder, title))
    }
}

/// Whether `file` names a note rather than a scene.
pub fn is_note(file: &str) -> bool {
    file.strip_prefix(NOTES_DIR)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// Resolves a note's path, rejecting anything that could escape `notes/`.
pub fn note_path(root: &Path, file: &str) -> CmdResult<PathBuf> {
    let part_ok = |p: &str| {
        !(p.is_empty() || p.starts_with('.') || p.contains(['\\', '\0']) || crate::names_drive(p))
    };
    let valid = is_note(file) && file.ends_with(".md") && file.split('/').all(part_ok);
    if !valid {
        return Err(format!("invalid note: {file:?}"));
    }
    Ok(file.split('/').fold(root.to_path_buf(), |p, s| p.join(s)))
}

/// The project path of the note at `path`, or `None` if it isn't one.
pub fn note_file(root: &Path, path: &Path) -> Option<String> {
    let mut file = NOTES_DIR.to_owned();
    for part in path.strip_prefix(root.join(NOTES_DIR)).ok()?.components() {
        file.push('/');
        file.push_str(part.as_os_str().to_str()?);
    }
    note_path(root, &file).is_ok().then_some(file)
}

/// Checks a title typed by the user: it must work as a file name on every
/// system and inside `[[…]]`.
fn check_title(title: &str) -> CmdResult<&str> {
    let title = title.trim();
    if title.is_empty() {
        return Err("Enter a title for the note.".into());
    }
    if title.contains(|c: char| r#"/\:*?"<>|#^[]"#.contains(c) || c.is_control()) {
        return Err(r#"A note's title can't contain any of / \ : * ? " < > | # ^ [ ]"#.into());
    }
    if title.starts_with('.') || title.ends_with('.') {
        return Err("A note's title can't start or end with a dot.".into());
    }
    // Windows keeps these for devices, whatever the extension.
    let stem = title.split('.').next().unwrap_or(title).trim_end();
    let port = |prefix: &str| {
        let bytes = stem.as_bytes();
        bytes.len() == 4
            && bytes[..3].eq_ignore_ascii_case(prefix.as_bytes())
            && matches!(bytes[3], b'1'..=b'9')
    };
    if ["con", "prn", "aux", "nul"]
        .iter()
        .any(|d| stem.eq_ignore_ascii_case(d))
        || port("com")
        || port("lpt")
    {
        return Err(format!(
            "A note can't be called “{title}”: Windows reserves that name."
        ));
    }
    if title.len() > MAX_TITLE {
        return Err("That title is too long.".into());
    }
    Ok(title)
}

/// Whether the folder of `note` has a file of that name, ignoring case (as some
/// systems do), other than `except`.
fn taken(root: &Path, note: &Note, except: Option<&str>) -> CmdResult<bool> {
    let path = note_path(root, &note.file)?;
    let entries = match fs::read_dir(path.parent().ok_or("bad path")?) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(err(e)),
    };
    let name = format!("{}.md", note.title).to_lowercase();
    for entry in entries {
        let entry = entry.map_err(err)?;
        if entry.file_name().to_string_lossy().to_lowercase() == name
            && (except.is_none() || note_file(root, &entry.path()).as_deref() != except)
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The first free one of `title`, `title 2`, `title 3`, … in `folder`.
pub fn free_note(root: &Path, folder: &str, title: &str) -> CmdResult<String> {
    for n in 1.. {
        let note = if n == 1 {
            Note::new(folder, title)
        } else {
            Note::new(folder, &format!("{title} {n}"))
        };
        if !taken(root, &note, None)? {
            return Ok(note.file);
        }
    }
    unreachable!()
}

/// Like `free_note`, for a note's path.
pub fn free_file(root: &Path, file: &str) -> CmdResult<String> {
    let note = Note::parse(root, file)?;
    free_note(root, &note.folder, &note.title)
}

fn collect(
    root: &Path,
    dir: &Path,
    notes: &mut Notes,
    found: &mut BTreeSet<String>,
) -> CmdResult<()> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    for entry in entries {
        let entry = entry.map_err(err)?;
        let path = entry.path();
        if entry.file_type().map_err(err)?.is_dir() {
            // Checked as if it were a note: skips hidden folders such as `.obsidian`.
            if let Some(probe) = note_file(root, &path.join("x.md")) {
                found.insert(Note::parse(root, &probe)?.folder);
                collect(root, &path, notes, found)?;
            }
        } else if path.is_file()
            && let Some(file) = note_file(root, &path)
        {
            notes.notes.push(Note::parse(root, &file)?);
        }
    }
    Ok(())
}

pub fn list(root: &Path) -> CmdResult<Notes> {
    let mut notes = Notes {
        folders: DEFAULT_FOLDERS.map(str::to_owned).to_vec(),
        notes: Vec::new(),
    };
    let mut found = BTreeSet::new();
    collect(root, &root.join(NOTES_DIR), &mut notes, &mut found)?;
    found.retain(|f| !DEFAULT_FOLDERS.contains(&f.as_str()));
    notes.folders.extend(found);
    notes
        .notes
        .sort_by_cached_key(|n| (n.title.to_lowercase(), n.file.clone()));
    Ok(notes)
}

/// Creates an empty note: `title`, or "Untitled" (numbered if need be) if there is none.
fn create(watch: &SceneWatch, root: &Path, folder: &str, title: Option<&str>) -> CmdResult<Note> {
    let file = match title {
        Some(title) => {
            let title = check_title(title)?;
            let note = Note::new(folder, title);
            if taken(root, &note, None)? {
                return Err(format!(
                    "There is already a note called “{title}” in this folder."
                ));
            }
            note.file
        }
        None => free_note(root, folder, "Untitled")?,
    };
    let path = note_path(root, &file)?;
    fs::create_dir_all(path.parent().ok_or("bad path")?).map_err(err)?;
    fs::File::create_new(&path).map_err(err)?;
    watch.note_read(root, &file, Some(b""));
    Note::parse(root, &file)
}

fn rename(
    watch: &SceneWatch,
    root: &Path,
    file: &str,
    folder: &str,
    title: &str,
) -> CmdResult<Note> {
    let from = note_path(root, file)?;
    let old = Note::parse(root, file)?;
    // A name given in another program stays valid when only the folder changes.
    let title = if title == old.title {
        title
    } else {
        check_title(title)?
    };
    let note = Note::new(folder, title);
    if note.file == file {
        return Ok(note);
    }
    let to = note_path(root, &note.file)?;
    if taken(root, &note, Some(file))? {
        return Err(format!(
            "There is already a note called “{title}” in this folder."
        ));
    }
    fs::create_dir_all(to.parent().ok_or("bad path")?).map_err(err)?;
    // What Talcum last saw moves along, so an outside edit is still noticed.
    let previous = watch.note_removed(root, file);
    watch.restore(root, &note.file, previous);
    if let Err(e) = crate::rename(&from, &to) {
        watch.restore(root, file, previous);
        watch.restore(root, &note.file, None);
        return Err(err(e));
    }
    Ok(note)
}

/// Lists the project's notes and their folders.
#[tauri::command(async)]
pub fn list_notes(root: String) -> CmdResult<Notes> {
    list(Path::new(&root))
}

/// Creates an empty note in `folder`, called "Untitled" (numbered if need be) if no title is given.
#[tauri::command]
pub fn new_note(
    watch: tauri::State<SceneWatch>,
    root: String,
    folder: String,
    title: Option<String>,
) -> CmdResult<Note> {
    create(&watch, Path::new(&root), &folder, title.as_deref())
}

/// Renames a note and/or moves it to another folder; never replaces a note.
#[tauri::command]
pub fn rename_note(
    watch: tauri::State<SceneWatch>,
    root: String,
    file: String,
    folder: String,
    title: String,
) -> CmdResult<Note> {
    rename(&watch, Path::new(&root), &file, &folder, &title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read_scene_text;

    fn project() -> (PathBuf, SceneWatch) {
        let root = std::env::temp_dir().join(format!("talcum-notes-test-{}", crate::new_id()));
        fs::create_dir_all(&root).unwrap();
        let watch = SceneWatch::default();
        watch.reset(&root);
        (root, watch)
    }

    #[test]
    fn refuses_titles_windows_reserves() {
        for bad in ["CON", "nul", "Aux.old", "com1", "LPT9.x"] {
            assert!(check_title(bad).is_err(), "{bad}");
        }
        for good in ["Conrad", "Com", "com10", "COM0", "Lpté", "Nula", "é"] {
            assert!(check_title(good).is_ok(), "{good}");
        }
    }

    #[test]
    fn rejects_paths_outside_notes() {
        let root = Path::new("/tmp/p");
        for bad in [
            "notes/../talcum.md",
            "notes//a.md",
            "notes/.hidden.md",
            "notes/.obsidian/a.md",
            "notes/a.txt",
            "notes/a\\b.md",
            "notes.md",
            "scenes/a.md",
            "/etc/a.md",
            "",
        ] {
            assert!(note_path(root, bad).is_err(), "{bad}");
        }
        assert!(note_path(root, "notes/a.md").is_ok());
        assert!(note_path(root, "notes/Places/Old Town/Quay.md").is_ok());
    }

    #[test]
    fn lists_folders_and_notes_from_disk() {
        let (root, _) = project();
        assert_eq!(list(&root).unwrap().folders, DEFAULT_FOLDERS);
        for f in [
            "Characters/mara.md",
            "Characters/Jonas.md",
            "Magic/Rules/Cost.md",
            "loose.md",
            ".obsidian/x.md",
        ] {
            let path = root.join(NOTES_DIR).join(f);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }
        fs::write(root.join(NOTES_DIR).join("map.png"), "x").unwrap();
        let notes = list(&root).unwrap();
        assert_eq!(
            notes.folders,
            ["Characters", "Places", "Research", "Magic", "Magic/Rules"]
        );
        let files: Vec<_> = notes.notes.iter().map(|n| n.file.as_str()).collect();
        assert_eq!(
            files,
            [
                "notes/Magic/Rules/Cost.md",
                "notes/Characters/Jonas.md",
                "notes/loose.md",
                "notes/Characters/mara.md"
            ]
        );
        assert_eq!(notes.notes[2].folder, "");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn creates_renames_and_moves_without_replacing() {
        let (root, watch) = project();
        let a = create(&watch, &root, "Characters", None).unwrap();
        let b = create(&watch, &root, "Characters", None).unwrap();
        assert_eq!(
            (a.title.as_str(), b.title.as_str()),
            ("Untitled", "Untitled 2")
        );
        watch.write(&root, &a.file, b"Tall.", false).unwrap();

        let mara = rename(&watch, &root, &a.file, "Characters", " mara ").unwrap();
        assert_eq!(mara.file, "notes/Characters/mara.md");
        let mara = rename(&watch, &root, &mara.file, "Characters", "Mara").unwrap();
        assert!(rename(&watch, &root, &b.file, "Characters", "MARA").is_err());
        for bad in ["", "a/b", "a]]", "../x", ".x", "x."] {
            assert!(
                rename(&watch, &root, &b.file, "Characters", bad).is_err(),
                "{bad}"
            );
        }
        assert!(rename(&watch, &root, &b.file, "../scenes", "x").is_err());

        let moved = rename(&watch, &root, &mara.file, "Places", "Mara").unwrap();
        assert_eq!(
            read_scene_text(&watch, &root, &moved.file).unwrap(),
            "Tall."
        );
        assert_eq!(list(&root).unwrap().notes.len(), 2);
        assert!(create(&watch, &root, "Places", Some("MARA")).is_err());
        let quay = create(&watch, &root, "Places", Some("Quay")).unwrap();
        assert_eq!(quay.file, "notes/Places/Quay.md");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn renaming_keeps_track_of_outside_edits() {
        let (root, watch) = project();
        let note = create(&watch, &root, "", None).unwrap();
        fs::write(note_path(&root, &note.file).unwrap(), "theirs").unwrap();
        let note = rename(&watch, &root, &note.file, "", "Ideas").unwrap();
        let e = watch.write(&root, &note.file, b"mine", false).unwrap_err();
        assert!(e.starts_with(crate::watch::CONFLICT), "{e}");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn saving_recreates_a_deleted_folder() {
        let (root, watch) = project();
        let note = create(&watch, &root, "Places", None).unwrap();
        fs::remove_dir_all(root.join(NOTES_DIR)).unwrap();
        watch.write(&root, &note.file, b"kept", false).unwrap();
        assert_eq!(read_scene_text(&watch, &root, &note.file).unwrap(), "kept");
        fs::remove_dir_all(root).unwrap();
    }
}
