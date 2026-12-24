//! Detects scene and note files changed outside Talcum.
//!
//! Scenes are keyed by file name, notes by project path (`notes/…`). Talcum
//! records a hash of each file as it last read or wrote it. A
//! filesystem event only counts as external if the file on disk no longer
//! matches that record, so Talcum's own saves are ignored. Saves are refused
//! with a `CONFLICT` error when the file changed underneath us, so an external
//! edit is never silently overwritten.

use crate::notes::{self, NOTES_DIR};
use crate::{CmdResult, SCENES_DIR, content_path, count_words, err, write_atomic};
use notify::event::{AccessKind, AccessMode};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::Emitter;

/// Prefix of the error returned when a save would overwrite an external change.
pub const CONFLICT: &str = "conflict:";

/// A file's content hash, or `None` if it doesn't exist.
type FileState = Option<u64>;

#[derive(Default, Clone)]
pub struct SceneWatch(Arc<Mutex<Inner>>);

#[derive(Default)]
struct Inner {
    root: Option<PathBuf>,
    /// Each scene file as Talcum last read or wrote it.
    known: HashMap<String, FileState>,
    watcher: Option<RecommendedWatcher>,
}

/// Sent to the frontend as the `scene-changed` event.
#[derive(Clone, Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SceneChanged {
    root: String,
    file: String,
    /// Word count of the new contents, or `None` if the file was deleted.
    words: Option<usize>,
}

fn hash(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

fn disk_state(path: &Path) -> CmdResult<FileState> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(hash(&bytes))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(err(e)),
    }
}

impl SceneWatch {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Makes `root` the watched project, forgetting everything known about the last one.
    pub fn reset(&self, root: &Path) {
        let old = {
            let mut w = self.lock();
            w.root = Some(root.to_path_buf());
            w.known.clear();
            w.watcher.take()
        };
        // Dropped outside the lock: stopping a watcher waits for its event
        // thread, which may be blocked on this lock.
        drop(old);
    }

    /// Records the contents Talcum just read (`None` if the file was missing),
    /// returning the previous record for `restore`.
    pub fn note_read(&self, root: &Path, file: &str, contents: Option<&[u8]>) -> Option<FileState> {
        self.note(root, file, contents.map(hash))
    }

    /// Records that Talcum removed `file`, returning the previous record for `restore`.
    pub fn note_removed(&self, root: &Path, file: &str) -> Option<FileState> {
        self.note(root, file, None)
    }

    pub fn restore(&self, root: &Path, file: &str, previous: Option<FileState>) {
        let mut w = self.lock();
        if w.root.as_deref() == Some(root) {
            match previous {
                Some(state) => w.known.insert(file.to_owned(), state),
                None => w.known.remove(file),
            };
        }
    }

    fn note(&self, root: &Path, file: &str, state: FileState) -> Option<FileState> {
        let mut w = self.lock();
        if w.root.as_deref() == Some(root) {
            w.known.insert(file.to_owned(), state)
        } else {
            None
        }
    }

    /// Writes a scene or note, refusing if it changed on disk since Talcum last read or
    /// wrote it, unless `force`. A file deleted externally is simply recreated.
    pub fn write(&self, root: &Path, file: &str, contents: &[u8], force: bool) -> CmdResult<()> {
        let path = content_path(root, file)?;
        if notes::is_note(file) {
            // Its folder may have been removed along with it.
            fs::create_dir_all(path.parent().ok_or("bad path")?).map_err(err)?;
        }
        // Held across the write so the watcher never compares against a stale record.
        let mut w = self.lock();
        let watched = w.root.as_deref() == Some(root);
        if watched
            && !force
            && let Some(known) = w.known.get(file)
        {
            let disk = disk_state(&path)?;
            if disk.is_some() && disk != *known {
                return Err(format!("{CONFLICT} {file} changed on disk"));
            }
        }
        let previous = watched.then(|| w.known.insert(file.to_owned(), Some(hash(contents))));
        let result = write_atomic(&path, contents);
        if result.is_err() {
            match previous {
                Some(Some(state)) => w.known.insert(file.to_owned(), state),
                Some(None) => w.known.remove(file),
                None => None,
            };
        }
        result
    }

    /// The event to report for a change at `path`, if it is a scene or note of the
    /// watched project whose contents differ from what Talcum last saw.
    fn external_change(&self, path: &Path) -> Option<SceneChanged> {
        let name = path.file_name()?.to_str()?;
        if !name.ends_with(".md") || name.starts_with('.') {
            return None; // temp files from atomic writes, editor swap files, ...
        }
        let text = match fs::read_to_string(path) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return None, // unreadable mid-write; a later event will follow
        };
        let w = self.lock();
        let root = w.root.as_deref()?;
        let file = if path.parent() == Some(&root.join(SCENES_DIR)) {
            name.to_owned()
        } else {
            notes::note_file(root, path)?
        };
        if w.known.get(&file) == Some(&text.as_deref().map(|t| hash(t.as_bytes()))) {
            return None; // Talcum's own write, or no real change
        }
        Some(SceneChanged {
            root: root.to_string_lossy().into_owned(),
            file,
            words: text.as_deref().map(count_words),
        })
    }
}

/// Events that may mean a scene's contents changed. An in-place save emits
/// several (truncate, writes, close), so listeners should act on the last one
/// for a file within a short window.
fn is_content_event(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::Create(_)
            | EventKind::Modify(_)
            | EventKind::Remove(_)
            | EventKind::Access(AccessKind::Close(AccessMode::Write))
    )
}

/// Starts watching `root`'s scenes and notes, replacing any previous watch.
/// External changes are emitted as `scene-changed` events; a single save may
/// emit several, the last reflecting the final contents.
#[tauri::command]
pub fn watch_project(
    app: tauri::AppHandle,
    watch: tauri::State<SceneWatch>,
    root: String,
) -> CmdResult<()> {
    let root = PathBuf::from(root);
    watch.reset(&root);
    let shared = watch.inner().clone();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(event) = res else { return };
        if !is_content_event(&event.kind) {
            return;
        }
        for path in &event.paths {
            if let Some(change) = shared.external_change(path) {
                let _ = app.emit("scene-changed", change);
            }
        }
    })
    .map_err(err)?;
    watcher
        .watch(&root.join(SCENES_DIR), RecursiveMode::NonRecursive)
        .map_err(err)?;
    let notes = root.join(NOTES_DIR);
    fs::create_dir_all(&notes).map_err(err)?;
    watcher
        .watch(&notes, RecursiveMode::Recursive)
        .map_err(err)?;
    let mut w = watch.lock();
    if w.root.as_deref() == Some(root.as_path()) {
        w.watcher = Some(watcher);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> (PathBuf, SceneWatch) {
        let root = std::env::temp_dir().join(format!("talcum-watch-test-{}", crate::new_id()));
        fs::create_dir_all(root.join(SCENES_DIR)).unwrap();
        let watch = SceneWatch::default();
        watch.reset(&root);
        (root, watch)
    }

    #[test]
    fn refuses_to_overwrite_external_changes() {
        let (root, watch) = project();
        let path = root.join(SCENES_DIR).join("a.md");
        watch.write(&root, "a.md", b"mine", false).unwrap();
        fs::write(&path, "theirs").unwrap();
        let e = watch
            .write(&root, "a.md", b"mine again", false)
            .unwrap_err();
        assert!(e.starts_with(CONFLICT), "{e}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "theirs");

        // Once read, the external version is known and saving works again.
        watch.note_read(&root, "a.md", Some(b"theirs"));
        watch.write(&root, "a.md", b"merged", false).unwrap();
        // Forcing always works; an externally deleted file is just recreated.
        fs::write(&path, "theirs").unwrap();
        watch.write(&root, "a.md", b"forced", true).unwrap();
        fs::remove_file(&path).unwrap();
        watch.write(&root, "a.md", b"recreated", false).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "recreated");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn real_watcher_ignores_own_writes_and_reports_external_ones() {
        use std::sync::mpsc;
        use std::time::Duration;
        let (root, watch) = project();
        let scenes = root.join(SCENES_DIR);
        let (tx, rx) = mpsc::channel();
        let shared = watch.clone();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            let Ok(event) = res else { return };
            if !is_content_event(&event.kind) {
                return;
            }
            for path in &event.paths {
                if let Some(change) = shared.external_change(path) {
                    let _ = tx.send(change);
                }
            }
        })
        .unwrap();
        watcher.watch(&scenes, RecursiveMode::NonRecursive).unwrap();

        // Talcum's own atomic write (temp file + rename) is silent.
        watch.write(&root, "a.md", b"one two", false).unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(500)).is_err());

        // An in-place save emits several events (one may see the truncated
        // file); the last one must reflect the final contents.
        fs::write(scenes.join("a.md"), "one two three").unwrap();
        let first = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("external change reported");
        let last = std::iter::once(first)
            .chain(std::iter::from_fn(|| {
                rx.recv_timeout(Duration::from_millis(300)).ok()
            }))
            .last()
            .unwrap();
        assert_eq!((last.file.as_str(), last.words), ("a.md", Some(3)));
        drop(watcher);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reports_only_external_changes_to_scenes() {
        let (root, watch) = project();
        let scenes = root.join(SCENES_DIR);
        watch.write(&root, "a.md", b"one two", false).unwrap();
        assert_eq!(
            watch.external_change(&scenes.join("a.md")),
            None,
            "own write"
        );

        fs::write(scenes.join("a.md"), "one two three").unwrap();
        let change = watch.external_change(&scenes.join("a.md")).unwrap();
        assert_eq!((change.file.as_str(), change.words), ("a.md", Some(3)));

        fs::remove_file(scenes.join("a.md")).unwrap();
        assert_eq!(
            watch.external_change(&scenes.join("a.md")).unwrap().words,
            None
        );
        // Talcum's own removal (trash) is not reported.
        watch.write(&root, "b.md", b"x", false).unwrap();
        watch.note_removed(&root, "b.md");
        fs::remove_file(scenes.join("b.md")).unwrap();
        assert_eq!(watch.external_change(&scenes.join("b.md")), None);

        let places = root.join(NOTES_DIR).join("Places");
        fs::create_dir_all(&places).unwrap();
        fs::write(places.join("Quay.md"), "cold water").unwrap();
        let change = watch.external_change(&places.join("Quay.md")).unwrap();
        assert_eq!(change.file, "notes/Places/Quay.md");
        watch
            .write(&root, "notes/Places/Quay.md", b"warm", false)
            .unwrap();
        assert_eq!(watch.external_change(&places.join("Quay.md")), None);

        fs::write(scenes.join("a.md.tmp"), "x").unwrap();
        assert_eq!(
            watch.external_change(&scenes.join("a.md.tmp")),
            None,
            "temp file"
        );
        fs::write(root.join("a.md"), "x").unwrap();
        assert_eq!(
            watch.external_change(&root.join("a.md")),
            None,
            "outside scenes/"
        );
        fs::remove_dir_all(root).unwrap();
    }
}
