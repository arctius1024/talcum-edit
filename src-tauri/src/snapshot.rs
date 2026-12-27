//! Scene snapshots: point-in-time copies of a scene's text.
//!
//! Each scene has a folder `.talcum/snapshots/<scene-stem>/` holding one
//! markdown file per snapshot (the scene text, byte for byte) and an
//! `index.json` with their metadata. Automatic snapshots are deduplicated
//! against the newest one and pruned beyond a limit; pruned or deleted
//! snapshots move to `.trash/`.

use crate::{CmdResult, META_DIR, count_words, err, scene_path, trash_dir, write_atomic};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const SNAPSHOTS_DIR: &str = "snapshots";
const INDEX_FILE: &str = "index.json";
/// Automatic snapshots kept per scene; manual ones are never pruned.
const AUTO_LIMIT: usize = 30;

/// Serialises index read-modify-write cycles across command threads.
static SNAPSHOT_LOCK: Mutex<()> = Mutex::new(());

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum SnapshotKind {
    Manual,
    /// Before the first edit of a scene after opening the project.
    Session,
    /// Before an edit that removed a lot of text.
    Deletion,
    /// Before restoring a snapshot.
    Restore,
    /// Before loading a version changed outside Talcum.
    External,
    /// Before a project-wide replace.
    Replace,
    /// Before updating links to something that was renamed.
    Links,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// File stem: creation time in unix ms, `-n` suffixed on a clash.
    pub id: String,
    /// Creation time in unix ms.
    created: u64,
    kind: SnapshotKind,
    #[serde(default)]
    label: String,
    words: usize,
}

#[derive(Serialize, Deserialize)]
struct Index {
    version: u32,
    #[serde(default)]
    snapshots: Vec<Snapshot>,
}

impl Default for Index {
    fn default() -> Self {
        Index {
            version: 1,
            snapshots: Vec::new(),
        }
    }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// The snapshot folder for a scene, after validating its file name.
fn scene_dir(root: &Path, file: &str) -> CmdResult<PathBuf> {
    scene_path(root, file)?;
    let stem = file.strip_suffix(".md").unwrap_or(file);
    Ok(root.join(META_DIR).join(SNAPSHOTS_DIR).join(stem))
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.starts_with(|c: char| c.is_ascii_digit())
        && id.chars().all(|c| c.is_ascii_digit() || c == '-')
}

fn snapshot_path(dir: &Path, id: &str) -> CmdResult<PathBuf> {
    if !valid_id(id) {
        return Err(format!("invalid snapshot id: {id:?}"));
    }
    Ok(dir.join(format!("{id}.md")))
}

/// Loads the index, adding snapshot files it doesn't list (as manual, so they
/// are never pruned) and dropping entries whose file is gone. Newest first.
fn load(dir: &Path) -> CmdResult<Index> {
    let mut index: Index = match fs::read_to_string(dir.join(INDEX_FILE)) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{INDEX_FILE}: {e}"))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Index::default(),
        Err(e) => return Err(err(e)),
    };
    let mut on_disk = HashSet::new();
    match fs::read_dir(dir) {
        Ok(entries) => {
            for entry in entries {
                let name = entry.map_err(err)?.file_name();
                if let Some(id) = name.to_str().and_then(|n| n.strip_suffix(".md"))
                    && valid_id(id)
                {
                    on_disk.insert(id.to_owned());
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(err(e)),
    }
    index.snapshots.retain(|s| on_disk.contains(&s.id));
    let listed: HashSet<String> = index.snapshots.iter().map(|s| s.id.clone()).collect();
    for id in on_disk.difference(&listed) {
        let text = fs::read_to_string(dir.join(format!("{id}.md"))).unwrap_or_default();
        index.snapshots.push(Snapshot {
            id: id.clone(),
            created: id
                .split('-')
                .next()
                .and_then(|t| t.parse().ok())
                .unwrap_or(0),
            kind: SnapshotKind::Manual,
            label: String::new(),
            words: count_words(&text),
        });
    }
    index
        .snapshots
        .sort_by(|a, b| (b.created, &b.id).cmp(&(a.created, &a.id)));
    Ok(index)
}

fn save(dir: &Path, index: &Index) -> CmdResult<()> {
    let json = serde_json::to_string_pretty(index).map_err(err)?;
    write_atomic(&dir.join(INDEX_FILE), json.as_bytes())
}

/// Moves a snapshot file to `.trash/<stamp>-<scene-stem>.snapshot-<id>.md`.
fn trash_file(root: &Path, dir: &Path, id: &str) -> CmdResult<()> {
    let src = snapshot_path(dir, id)?;
    let stem = dir
        .file_name()
        .map(|n| n.to_string_lossy())
        .unwrap_or_default();
    let dest = trash_dir(root)?.join(format!("{}-{stem}.snapshot-{id}.md", crate::unix_stamp()));
    match crate::rename(&src, dest) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        r => r.map_err(err),
    }
}

pub fn take(
    root: &Path,
    file: &str,
    content: &str,
    kind: SnapshotKind,
    label: &str,
    created: u64,
) -> CmdResult<Option<Snapshot>> {
    let dir = scene_dir(root, file)?;
    let _guard = SNAPSHOT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut index = load(&dir)?;
    if kind != SnapshotKind::Manual
        && let Some(newest) = index.snapshots.first()
        && fs::read_to_string(snapshot_path(&dir, &newest.id)?)
            .ok()
            .as_deref()
            == Some(content)
    {
        return Ok(None);
    }
    fs::create_dir_all(&dir).map_err(err)?;
    let id = (0..)
        .map(|n| {
            if n == 0 {
                created.to_string()
            } else {
                format!("{created}-{n}")
            }
        })
        .find(|id| {
            !index.snapshots.iter().any(|s| &s.id == id) && !dir.join(format!("{id}.md")).exists()
        })
        .expect("unbounded range");
    write_atomic(&snapshot_path(&dir, &id)?, content.as_bytes())?;
    let snapshot = Snapshot {
        id,
        created,
        kind,
        label: label.trim().to_owned(),
        words: count_words(content),
    };
    index.snapshots.insert(0, snapshot.clone());

    let mut autos = 0;
    let mut pruned = Vec::new();
    index.snapshots.retain(|s| {
        if s.kind == SnapshotKind::Manual {
            return true;
        }
        autos += 1;
        if autos <= AUTO_LIMIT {
            return true;
        }
        pruned.push(s.id.clone());
        false
    });
    for id in &pruned {
        trash_file(root, &dir, id)?;
    }
    save(&dir, &index)?;
    Ok(Some(snapshot))
}

/// Saves `content` as a snapshot of the scene `file`. Returns `None` if an
/// automatic snapshot was skipped because it matches the newest one.
#[tauri::command]
pub fn take_snapshot(
    root: String,
    file: String,
    content: String,
    kind: SnapshotKind,
    label: String,
) -> CmdResult<Option<Snapshot>> {
    take(Path::new(&root), &file, &content, kind, &label, now_ms())
}

/// The scene's snapshots, newest first.
#[tauri::command]
pub fn list_snapshots(root: String, file: String) -> CmdResult<Vec<Snapshot>> {
    Ok(load(&scene_dir(Path::new(&root), &file)?)?.snapshots)
}

#[tauri::command]
pub fn read_snapshot(root: String, file: String, id: String) -> CmdResult<String> {
    let dir = scene_dir(Path::new(&root), &file)?;
    fs::read_to_string(snapshot_path(&dir, &id)?).map_err(err)
}

/// Moves a snapshot to `.trash/`.
#[tauri::command]
pub fn trash_snapshot(root: String, file: String, id: String) -> CmdResult<()> {
    let root = Path::new(&root);
    let dir = scene_dir(root, &file)?;
    let _guard = SNAPSHOT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    trash_file(root, &dir, &id)?;
    let index = load(&dir)?;
    save(&dir, &index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use SnapshotKind::*;

    fn temp_root() -> PathBuf {
        let root = std::env::temp_dir().join(format!("talcum-snapshot-test-{}", crate::new_id()));
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn ids(root: &Path) -> Vec<String> {
        load(&scene_dir(root, "a.md").unwrap())
            .unwrap()
            .snapshots
            .into_iter()
            .map(|s| s.id)
            .collect()
    }

    #[test]
    fn takes_lists_and_reads_snapshots() {
        let root = temp_root();
        let r = root.to_string_lossy().into_owned();
        let first = take(&root, "a.md", "one two", Manual, " draft ", 1000)
            .unwrap()
            .unwrap();
        assert_eq!((first.label.as_str(), first.words), ("draft", 2));
        take(&root, "a.md", "one two three", Session, "", 2000)
            .unwrap()
            .unwrap();
        // Same millisecond: a distinct id, never an overwrite.
        let clash = take(&root, "a.md", "four", Manual, "", 2000)
            .unwrap()
            .unwrap();
        assert_eq!(clash.id, "2000-1");

        let list = list_snapshots(r.clone(), "a.md".into()).unwrap();
        let listed: Vec<_> = list.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(listed, ["2000-1", "2000", "1000"]);
        assert_eq!(list[1].kind, Session);
        assert_eq!(
            read_snapshot(r.clone(), "a.md".into(), "1000".into()).unwrap(),
            "one two"
        );
        assert!(list_snapshots(r, "b.md".into()).unwrap().is_empty());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn skips_automatic_duplicates_of_the_newest() {
        let root = temp_root();
        assert!(
            take(&root, "a.md", "text", Session, "", 1)
                .unwrap()
                .is_some()
        );
        assert!(
            take(&root, "a.md", "text", Deletion, "", 2)
                .unwrap()
                .is_none()
        );
        assert!(
            take(&root, "a.md", "text", Manual, "", 3)
                .unwrap()
                .is_some()
        );
        assert!(
            take(&root, "a.md", "other", Deletion, "", 4)
                .unwrap()
                .is_some()
        );
        assert_eq!(ids(&root), ["4", "3", "1"]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn prunes_old_automatic_snapshots_to_trash() {
        let root = temp_root();
        take(&root, "a.md", "kept", Manual, "", 0).unwrap();
        for t in 1..=AUTO_LIMIT as u64 + 2 {
            take(&root, "a.md", &format!("v{t}"), Deletion, "", t).unwrap();
        }
        let ids = ids(&root);
        assert_eq!(ids.len(), AUTO_LIMIT + 1);
        assert!(ids.contains(&"0".into()), "manual snapshot spared");
        assert!(!ids.contains(&"1".into()) && !ids.contains(&"2".into()));
        let trashed: Vec<_> = fs::read_dir(root.join(crate::TRASH_DIR))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(trashed.len(), 2);
        assert!(
            trashed
                .iter()
                .all(|n| n.ends_with(".snapshot-1.md") || n.ends_with(".snapshot-2.md"))
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn lists_files_missing_from_the_index_and_trashes_on_request() {
        let root = temp_root();
        let r = root.to_string_lossy().into_owned();
        take(&root, "a.md", "indexed", Session, "", 5).unwrap();
        let dir = scene_dir(&root, "a.md").unwrap();
        fs::write(dir.join("9.md"), "copied in by hand").unwrap();
        fs::write(dir.join("notes.txt"), "ignored").unwrap();
        let list = list_snapshots(r.clone(), "a.md".into()).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(
            (list[0].id.as_str(), list[0].kind, list[0].words),
            ("9", Manual, 4)
        );

        trash_snapshot(r.clone(), "a.md".into(), "9".into()).unwrap();
        assert_eq!(ids(&root), ["5"]);
        assert!(!dir.join("9.md").exists());
        assert_eq!(
            fs::read_dir(root.join(crate::TRASH_DIR)).unwrap().count(),
            1
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_bad_ids_and_scene_files() {
        let root = temp_root();
        let r = root.to_string_lossy().into_owned();
        for id in ["", "../x", "1/2", "abc", "-1", "1.md"] {
            assert!(
                read_snapshot(r.clone(), "a.md".into(), id.into()).is_err(),
                "{id}"
            );
            assert!(
                trash_snapshot(r.clone(), "a.md".into(), id.into()).is_err(),
                "{id}"
            );
        }
        assert!(take(&root, "../a.md", "x", Manual, "", 1).is_err());
        assert!(list_snapshots(r, ".hidden".into()).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
