//! Project backups: dated plain copies in a folder the user chooses.
//!
//! ```text
//! <backup folder>/
//!   my-novel backups/
//!     talcum-backups.json    { version, source }: which project these belong to
//!     2026-12-21_143005/     a complete project (manifest, scenes, notes, .talcum, .trash)
//! ```
//!
//! A backup is copied under a temporary name and renamed when complete, so a
//! dated folder is never half-written. Old backups are thinned out (see
//! `expired`). This is the only place Talcum deletes anything, and it only
//! deletes dated folders inside a folder carrying the marker file.

use crate::notes::NOTES_DIR;
use crate::snapshot::{self, SnapshotKind};
use crate::trash::{SKETCHES, SceneOrigin, trash_scene_file};
use crate::watch::SceneWatch;
use crate::{
    Chapter, CmdResult, MANIFEST_FILE, META_DIR, Manifest, SCENES_DIR, TRASH_DIR, count_words, err,
    load_manifest, scene_path, unix_stamp, write_atomic, write_manifest,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MARKER_FILE: &str = "talcum-backups.json";
/// Unfinished copies and backups being removed: `.tmp-<unix seconds>-<name>`.
const TMP_PREFIX: &str = ".tmp-";
/// Leftover temporary folders older than this are from a crash, not in use.
const TMP_MAX_AGE_SECS: u64 = 3600;

/// The newest backups, all kept.
const KEEP_RECENT: usize = 20;
/// Days (that have backups) for which the last backup is kept. The last one of
/// every month is kept forever.
const KEEP_DAYS: usize = 30;

/// Prefix of the error returned when asked to open a backup as a project.
const IS_BACKUP: &str = "backup:";

static BACKUP_LOCK: Mutex<()> = Mutex::new(());

/// Per-project backup configuration, stored in the manifest.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct BackupConfig {
    /// Folder to back up into; empty when backups are off.
    folder: String,
    /// Minutes between backups while the project is open; 0 for only when
    /// opening and closing it.
    interval_minutes: u32,
}

impl Default for BackupConfig {
    fn default() -> Self {
        BackupConfig {
            folder: String::new(),
            interval_minutes: 30,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Marker {
    version: u32,
    /// Canonical path of the project backed up here.
    source: String,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    /// Folder name: local time as `YYYY-MM-DD_HHMMSS`.
    name: String,
    path: String,
    /// Words in the manuscript.
    words: usize,
    bytes: u64,
}

/// Whether `name` has the form `YYYY-MM-DD_HHMMSS`.
fn is_backup_name(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 17
        && b[10] == b'_'
        && crate::is_date(&name[..10])
        && b[11..].iter().all(u8::is_ascii_digit)
}

/// Whether `path` is a dated backup folder.
fn is_backup(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(is_backup_name)
        && path.parent().is_some_and(|p| p.join(MARKER_FILE).exists())
}

/// Refuses to open a backup in place: edits there would alter the backup, and
/// be lost when it is thinned out.
pub fn refuse_backup(root: &Path) -> CmdResult<()> {
    // Resolved so that e.g. a symlink or trailing `..` can't hide a backup.
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    if is_backup(&root) {
        return Err(format!(
            "{IS_BACKUP} {} is a backup",
            crate::plain_path(&root).display()
        ));
    }
    if root.join(MARKER_FILE).exists() {
        return Err("This folder holds backups. Choose one of the dated folders inside it.".into());
    }
    Ok(())
}

/// Collects the files under `dir` as paths relative to `base`, skipping
/// temporary files and linked folders.
fn collect(base: &Path, dir: &Path, files: &mut Vec<PathBuf>) -> CmdResult<()> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{}: {e}", dir.display())),
    };
    for entry in entries {
        let entry = entry.map_err(err)?;
        let path = entry.path();
        if entry.file_type().map_err(err)?.is_dir() {
            collect(base, &path, files)?;
        } else if path.is_file() && path.extension().is_none_or(|e| e != "tmp") {
            files.push(path.strip_prefix(base).map_err(err)?.to_path_buf());
        }
    }
    Ok(())
}

/// Talcum's files in a project, relative to `root`, the manifest last.
fn project_files(root: &Path) -> CmdResult<Vec<PathBuf>> {
    if !root.join(MANIFEST_FILE).is_file() {
        return Err(format!("{} has no {MANIFEST_FILE}", root.display()));
    }
    let mut files = Vec::new();
    for dir in [SCENES_DIR, NOTES_DIR, META_DIR, TRASH_DIR] {
        collect(root, &root.join(dir), &mut files)?;
    }
    files.sort();
    files.push(MANIFEST_FILE.into());
    Ok(files)
}

/// Copies a project's files into `dest` and flushes them to the disk.
fn copy_project(root: &Path, dest: &Path) -> CmdResult<()> {
    let mut written = Vec::new();
    for file in project_files(root)? {
        let bytes = match fs::read(root.join(&file)) {
            Ok(bytes) => bytes,
            // Moved since it was listed, e.g. a snapshot being pruned.
            Err(e) if e.kind() == ErrorKind::NotFound && file != Path::new(MANIFEST_FILE) => {
                continue;
            }
            Err(e) => return Err(format!("{}: {e}", file.display())),
        };
        let to = dest.join(&file);
        fs::create_dir_all(to.parent().ok_or("bad path")?).map_err(err)?;
        fs::write(&to, bytes).map_err(|e| format!("{}: {e}", to.display()))?;
        written.push(to);
    }
    // A separate pass: much faster than flushing each file as it is written.
    for path in written {
        let file = fs::OpenOptions::new().append(true).open(path);
        file.and_then(|f| f.sync_all()).map_err(err)?;
    }
    Ok(())
}

/// Whether two projects have the same files with the same contents.
fn same_project(a: &Path, b: &Path) -> bool {
    let (Ok(files), Ok(others)) = (project_files(a), project_files(b)) else {
        return false;
    };
    files == others
        && files
            .iter()
            .all(|f| matches!((fs::read(a.join(f)), fs::read(b.join(f))), (Ok(x), Ok(y)) if x == y))
}

/// Finds the folder in `base` holding the backups of the project `source`.
fn find_dir(base: &Path, source: &str) -> CmdResult<Option<PathBuf>> {
    for entry in fs::read_dir(base).map_err(|e| format!("{}: {e}", base.display()))? {
        let dir = entry.map_err(err)?.path();
        let marker = fs::read_to_string(dir.join(MARKER_FILE))
            .ok()
            .and_then(|t| serde_json::from_str::<Marker>(&t).ok());
        if marker.is_some_and(|m| m.source == source) {
            return Ok(Some(dir));
        }
    }
    Ok(None)
}

/// Creates `<project> backups` in `base`, numbered if that name is taken.
fn create_dir(base: &Path, root: &Path, source: &str) -> CmdResult<PathBuf> {
    let project = root.file_name().unwrap_or_default().to_string_lossy();
    for n in 1.. {
        let name = if n == 1 {
            format!("{project} backups")
        } else {
            format!("{project} backups {n}")
        };
        let dir = base.join(name);
        match fs::create_dir(&dir) {
            Ok(()) => {
                let marker = Marker {
                    version: 1,
                    source: source.to_owned(),
                };
                let json = serde_json::to_string_pretty(&marker).map_err(err)?;
                write_atomic(&dir.join(MARKER_FILE), json.as_bytes())?;
                return Ok(dir);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("{}: {e}", dir.display())),
        }
    }
    unreachable!()
}

/// Names of the backups in `dir`, newest first.
fn backup_names(dir: &Path) -> CmdResult<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).map_err(err)? {
        let entry = entry.map_err(err)?;
        if entry.file_type().map_err(err)?.is_dir()
            && let Some(name) = entry.file_name().to_str()
            && is_backup_name(name)
        {
            names.push(name.to_owned());
        }
    }
    names.sort_by(|a, b| b.cmp(a));
    Ok(names)
}

/// Which of `names` (newest first) to remove: all but the `KEEP_RECENT`
/// newest, the last of each of the `KEEP_DAYS` latest days, and the last of
/// each month.
fn expired(names: &[String]) -> Vec<&String> {
    let (mut days, mut months) = (HashSet::new(), HashSet::new());
    names
        .iter()
        .enumerate()
        .filter(|(i, name)| {
            let last_of_day = days.insert(&name[..10]) && days.len() <= KEEP_DAYS;
            let last_of_month = months.insert(&name[..7]);
            !(*i < KEEP_RECENT || last_of_day || last_of_month)
        })
        .map(|(_, name)| name)
        .collect()
}

/// Removes expired backups, sparing `current` whatever the clock says.
fn prune(dir: &Path, current: &str) -> CmdResult<()> {
    let names = backup_names(dir)?;
    for name in expired(&names) {
        if name != current {
            // Renamed first, so an interrupted removal doesn't look like a backup.
            let doomed = dir.join(format!("{TMP_PREFIX}0-{name}"));
            crate::rename(dir.join(name), &doomed).map_err(err)?;
            fs::remove_dir_all(&doomed).map_err(err)?;
        }
    }
    Ok(())
}

/// Removes temporary folders left by a crash.
fn remove_leftovers(dir: &Path) -> CmdResult<()> {
    for entry in fs::read_dir(dir).map_err(err)? {
        let entry = entry.map_err(err)?;
        let name = entry.file_name();
        let stamp = name
            .to_str()
            .and_then(|n| n.strip_prefix(TMP_PREFIX)?.split_once('-'))
            .and_then(|(stamp, name)| stamp.parse::<u64>().ok().filter(|_| is_backup_name(name)));
        if stamp.is_some_and(|s| s + TMP_MAX_AGE_SECS < unix_stamp())
            && entry.file_type().map_err(err)?.is_dir()
        {
            fs::remove_dir_all(entry.path()).map_err(err)?;
        }
    }
    Ok(())
}

/// Resolves the project and backup folders. The backup folder must exist: if
/// it is on a drive that isn't mounted, creating it would back up to the wrong disk.
fn resolve(root: &str, folder: &str) -> CmdResult<(PathBuf, PathBuf)> {
    let root = fs::canonicalize(root).map_err(|e| format!("{root}: {e}"))?;
    let base = fs::canonicalize(folder)
        .ok()
        .filter(|p| p.is_dir())
        .ok_or_else(|| format!("The backup folder {folder} is not available."))?;
    if base.starts_with(&root) {
        return Err("The backup folder can't be inside the project.".into());
    }
    Ok((crate::plain_path(&root), crate::plain_path(&base)))
}

/// Backs up the project into `folder`, named `name` (the frontend's local
/// time, `YYYY-MM-DD_HHMMSS`). Returns false if nothing changed since the
/// newest backup.
#[tauri::command(async)]
pub fn back_up_project(root: String, folder: String, name: String) -> CmdResult<bool> {
    if !is_backup_name(&name) {
        return Err(format!("invalid backup name: {name:?}"));
    }
    let (root, base) = resolve(&root, &folder)?;
    let _guard = BACKUP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    back_up(&root, &base, &name)
}

/// Makes the backup; the caller holds `BACKUP_LOCK`.
fn back_up(root: &Path, base: &Path, name: &str) -> CmdResult<bool> {
    project_files(root)?; // fails before anything is created if the project is gone
    let source = root.to_string_lossy();
    let dir = match find_dir(base, &source)? {
        Some(dir) => dir,
        None => create_dir(base, root, &source)?,
    };
    if let Err(e) = remove_leftovers(&dir) {
        eprintln!("backup: could not clean up: {e}");
    }
    if let Some(newest) = backup_names(&dir)?.first()
        && same_project(root, &dir.join(newest))
    {
        return Ok(false);
    }
    let dest = dir.join(name);
    if dest.exists() {
        return Err(format!("{} already exists", dest.display()));
    }
    let tmp = dir.join(format!("{TMP_PREFIX}{}-{name}", unix_stamp()));
    let copied = fs::create_dir(&tmp)
        .map_err(err)
        .and_then(|()| copy_project(root, &tmp))
        .and_then(|()| crate::rename(&tmp, &dest).map_err(err));
    if let Err(e) = copied {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e);
    }
    // The backup itself succeeded; thinning is retried after the next one.
    if let Err(e) = prune(&dir, name) {
        eprintln!("backup: could not remove old backups: {e}");
    }
    Ok(true)
}

fn describe(dir: &Path, name: String) -> Backup {
    let path = dir.join(&name);
    let manifest = fs::read_to_string(path.join(MANIFEST_FILE))
        .ok()
        .and_then(|t| serde_json::from_str::<Manifest>(&t).ok());
    let words = manifest
        .iter()
        .flat_map(|m| &m.chapters)
        .flat_map(|c| &c.scenes)
        .filter_map(|s| fs::read_to_string(scene_path(&path, &s.file).ok()?).ok())
        .map(|text| count_words(&text))
        .sum();
    let bytes = project_files(&path)
        .unwrap_or_default()
        .iter()
        .filter_map(|f| Some(fs::metadata(path.join(f)).ok()?.len()))
        .sum();
    Backup {
        path: path.to_string_lossy().into_owned(),
        name,
        words,
        bytes,
    }
}

/// The project's backups in `folder`, newest first.
#[tauri::command(async)]
pub fn list_backups(root: String, folder: String) -> CmdResult<Vec<Backup>> {
    let (root, base) = resolve(&root, &folder)?;
    let Some(dir) = find_dir(&base, &root.to_string_lossy())? else {
        return Ok(Vec::new());
    };
    let names = backup_names(&dir)?;
    Ok(names.into_iter().map(|n| describe(&dir, n)).collect())
}

/// Copies the backup at `source` into `target` (new or empty) and returns the
/// new project root. The backup and the original project are left alone.
#[tauri::command(async)]
pub fn restore_backup(source: String, target: String) -> CmdResult<String> {
    let backup = fs::canonicalize(&source).map_err(|e| format!("{source}: {e}"))?;
    if !is_backup(&backup) {
        return Err(format!("{source} is not a Talcum backup"));
    }
    let _guard = BACKUP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dest = Path::new(&target);
    fs::create_dir_all(dest).map_err(err)?;
    let resolved = fs::canonicalize(dest).map_err(err)?;
    if backup.parent().is_some_and(|dir| resolved.starts_with(dir)) {
        return Err("Choose a folder outside the backups.".into());
    }
    if fs::read_dir(dest).map_err(err)?.next().is_some() {
        return Err("The folder is not empty. Choose a new or empty folder.".into());
    }
    copy_project(&backup, dest)?;
    Ok(target)
}

/// Puts the manuscript (title, chapters and scenes) back as it was in the
/// backup `backup`, first backing up the current state as `name`. Scenes that
/// change get a `restore` snapshot and scenes missing from the backup move to
/// `.trash/`. Notes, settings, goals, writing history, dictionary, snapshots and
/// trash are left as they are now.
#[tauri::command(async)]
pub fn restore_in_place(
    watch: tauri::State<SceneWatch>,
    root: String,
    folder: String,
    backup: String,
    name: String,
) -> CmdResult<()> {
    restore_manuscript(&watch, &root, &folder, &backup, &name)
}

fn restore_manuscript(
    watch: &SceneWatch,
    root: &str,
    folder: &str,
    backup: &str,
    name: &str,
) -> CmdResult<()> {
    for n in [backup, name] {
        if !is_backup_name(n) {
            return Err(format!("invalid backup name: {n:?}"));
        }
    }
    let (canonical, base) = resolve(root, folder)?;
    // As the frontend names it, which is how the watcher knows the project.
    let root = Path::new(root);
    let _guard = BACKUP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let source = find_dir(&base, &canonical.to_string_lossy())?
        .ok_or("This project has no backups in the backup folder.")?
        .join(backup);

    // Read in full before anything changes: an unreadable backup must fail
    // here, and the safety backup may thin out the one being restored.
    let old = load_manifest(&source)?;
    let mut scenes = Vec::new();
    for scene in old.all_scenes() {
        let text = match fs::read_to_string(scene_path(&source, &scene.file)?) {
            Ok(text) => text,
            // Already missing when it was backed up, which reads as empty.
            Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("{}: {e}", scene.title)),
        };
        scenes.push((scene.file.clone(), text));
    }
    let current = load_manifest(root)?;
    back_up(&canonical, &base, name)?;

    fs::create_dir_all(root.join(SCENES_DIR)).map_err(err)?;
    for (file, text) in &scenes {
        let now = match fs::read_to_string(scene_path(root, file)?) {
            Ok(now) if now == *text => continue,
            Ok(now) => now,
            Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("{file}: {e}")),
        };
        if !now.trim().is_empty() {
            let kind = SnapshotKind::Restore;
            snapshot::take(root, file, &now, kind, "", snapshot::now_ms())?;
        }
        watch.write(root, file, text.as_bytes(), true)?;
    }
    let restored: HashSet<_> = scenes.iter().map(|(file, _)| file.as_str()).collect();
    write_manifest(
        root,
        &Manifest {
            title: old.title,
            chapters: old.chapters,
            sketches: old.sketches,
            ..current.clone()
        },
    )?;
    let sketches = Chapter {
        id: SKETCHES.into(),
        title: "Sketches".into(),
        scenes: current.sketches,
    };
    let chapters = current.chapters.iter().enumerate();
    for (chapter_index, chapter) in chapters.chain([(0, &sketches)]) {
        for (scene_index, scene) in chapter.scenes.iter().enumerate() {
            if !restored.contains(scene.file.as_str()) {
                let origin = SceneOrigin {
                    scene: scene.clone(),
                    chapter_id: chapter.id.clone(),
                    chapter_title: chapter.title.clone(),
                    chapter_index,
                    scene_index,
                };
                trash_scene_file(watch, root, &scene.file, Some(&origin))?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A temp dir holding a project `novel` and an empty `backups` folder.
    fn setup() -> (PathBuf, String, String) {
        let base = std::env::temp_dir().join(format!("talcum-backup-test-{}", crate::new_id()));
        let (root, folder) = (base.join("novel"), base.join("backups"));
        fs::create_dir_all(&folder).unwrap();
        let root = root.to_string_lossy().into_owned();
        crate::open_project(root.clone()).unwrap();
        (base, root, folder.to_string_lossy().into_owned())
    }

    fn back_up(root: &str, folder: &str, name: &str) -> CmdResult<bool> {
        back_up_project(root.into(), folder.into(), name.into())
    }

    #[test]
    fn backs_up_notes_but_restoring_in_place_leaves_them() {
        let (base, root, folder) = setup();
        let note = Path::new(&root).join(NOTES_DIR).join("Places/Quay.md");
        fs::create_dir_all(note.parent().unwrap()).unwrap();
        fs::write(&note, "old").unwrap();
        assert!(back_up(&root, &folder, "2026-12-21_100000").unwrap());
        fs::write(&note, "new").unwrap();
        assert!(back_up(&root, &folder, "2026-12-21_110000").unwrap());
        let watch = SceneWatch::default();
        let (from, now) = ("2026-12-21_100000", "2026-12-21_120000");
        restore_manuscript(&watch, &root, &folder, from, now).unwrap();
        assert_eq!(fs::read_to_string(&note).unwrap(), "new");
        let copy = base.join("copy").to_string_lossy().into_owned();
        let backups = list_backups(root, folder).unwrap();
        let oldest = backups.last().unwrap().path.clone();
        restore_backup(oldest, copy.clone()).unwrap();
        let copied = Path::new(&copy).join(NOTES_DIR).join("Places/Quay.md");
        assert_eq!(fs::read_to_string(copied).unwrap(), "old");
        fs::remove_dir_all(base).unwrap();
    }

    fn write_first_scene(root: &str, text: &str) {
        let project = crate::open_project(root.into()).unwrap();
        let file = &project.manifest.chapters[0].scenes[0].file;
        fs::write(scene_path(Path::new(root), file).unwrap(), text).unwrap();
    }

    #[test]
    fn backs_up_only_changes_and_restores_a_copy() {
        let (base, root, folder) = setup();
        write_first_scene(&root, "one two three");
        fs::create_dir_all(Path::new(&root).join(".talcum/snapshots/x")).unwrap();
        fs::write(Path::new(&root).join(".talcum/snapshots/x/1.md"), "old").unwrap();
        fs::write(Path::new(&root).join("scenes/x.md.tmp"), "partial").unwrap();
        fs::write(Path::new(&root).join("unrelated.pdf"), "x").unwrap();

        assert!(back_up(&root, &folder, "2026-12-21_100000").unwrap());
        assert!(!back_up(&root, &folder, "2026-12-21_103000").unwrap());
        write_first_scene(&root, "one two three four");
        assert!(back_up(&root, &folder, "2026-12-21_110000").unwrap());

        let list = list_backups(root.clone(), folder.clone()).unwrap();
        let found: Vec<_> = list.iter().map(|b| (b.name.as_str(), b.words)).collect();
        assert_eq!(found, [("2026-12-21_110000", 4), ("2026-12-21_100000", 3)]);
        let first = Path::new(&list[1].path);
        assert!(first.join(".talcum/snapshots/x/1.md").exists());
        assert!(!first.join("scenes/x.md.tmp").exists());
        assert!(!first.join("unrelated.pdf").exists());

        // Backups can't be opened in place, only restored elsewhere.
        let opened = crate::open_project(list[1].path.clone()).err().unwrap();
        assert!(opened.starts_with(IS_BACKUP));
        let holder = first.parent().unwrap().to_string_lossy().into_owned();
        assert!(crate::open_project(holder.clone()).is_err());
        let source = list[1].path.clone();
        assert!(restore_backup(source.clone(), root.clone()).is_err());
        assert!(restore_backup(source.clone(), format!("{holder}/new")).is_err());
        assert!(restore_backup(root.clone(), format!("{folder}/x")).is_err());
        let target = base.join("restored").to_string_lossy().into_owned();
        restore_backup(source, target.clone()).unwrap();
        assert!(same_project(Path::new(&target), first));
        let restored = crate::open_project(target).unwrap();
        assert_eq!(restored.word_counts.values().sum::<usize>(), 3);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn restores_sketches_and_trashes_newer_ones() {
        let (base, root, folder) = setup();
        let path = Path::new(&root);
        let sketch = |title: &str, text: &str| {
            let scene = crate::create_scene_file(path, title).unwrap();
            fs::write(scene_path(path, &scene.file).unwrap(), text).unwrap();
            let mut manifest = load_manifest(path).unwrap();
            manifest.sketches.push(scene.clone());
            write_manifest(path, &manifest).unwrap();
            scene.file
        };
        let old = sketch("Old", "before");
        back_up(&root, &folder, "2026-12-21_100000").unwrap();
        fs::write(scene_path(path, &old).unwrap(), "after").unwrap();
        let new = sketch("New", "newer");

        let watch = SceneWatch::default();
        let (from, now) = ("2026-12-21_100000", "2026-12-21_120000");
        restore_manuscript(&watch, &root, &folder, from, now).unwrap();
        let sketches = load_manifest(path).unwrap().sketches;
        assert_eq!(sketches.len(), 1);
        assert_eq!(sketches[0].file, old);
        let read = |file: &str| fs::read_to_string(scene_path(path, file).unwrap());
        assert_eq!(read(&old).unwrap(), "before");
        assert!(read(&new).is_err());
        let trashed = fs::read_dir(path.join(TRASH_DIR)).unwrap();
        let sidecar = trashed
            .map(|e| e.unwrap().path())
            .find(|p| p.extension().is_some_and(|e| e == "json"))
            .unwrap();
        let origin: SceneOrigin =
            serde_json::from_str(&fs::read_to_string(sidecar).unwrap()).unwrap();
        assert_eq!(
            (origin.chapter_id.as_str(), origin.scene_index),
            (SKETCHES, 1)
        );
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn restores_in_place_without_losing_anything() {
        let (base, root, folder) = setup();
        let path = Path::new(&root);
        let watch = SceneWatch::default();
        write_first_scene(&root, "old text");
        back_up(&root, &folder, "2026-12-21_100000").unwrap();

        // Since then: the scene is rewritten, another is added, a goal is set.
        write_first_scene(&root, "new words here");
        let mut manifest = load_manifest(path).unwrap();
        let first = manifest.chapters[0].scenes[0].file.clone();
        let added = crate::create_scene_file(path, "Added").unwrap();
        fs::write(scene_path(path, &added.file).unwrap(), "added later").unwrap();
        manifest.chapters[0].scenes.push(added.clone());
        manifest.title = "Renamed".into();
        manifest.word_goal = Some(5);
        write_manifest(path, &manifest).unwrap();
        crate::record_words(root.clone(), "2026-12-21".into(), 7).unwrap();

        let restore =
            |backup: &str, name: &str| restore_manuscript(&watch, &root, &folder, backup, name);
        // Failures change nothing.
        assert!(restore("2026-12-21_999999", "2026-12-21_120000").is_err());
        assert!(restore("../x", "2026-12-21_120000").is_err());
        assert_eq!(list_backups(root.clone(), folder.clone()).unwrap().len(), 1);

        restore("2026-12-21_100000", "2026-12-21_120000").unwrap();
        let project = crate::open_project(root.clone()).unwrap();
        assert_eq!(project.manifest.title, "novel");
        assert_eq!(project.manifest.chapters[0].scenes.len(), 1);
        assert_eq!(project.manifest.word_goal, Some(5));
        let read = |file: &str| fs::read_to_string(scene_path(path, file).unwrap());
        assert_eq!(read(&first).unwrap(), "old text");
        assert!(read(&added.file).is_err());
        let history = crate::read_history(root.clone()).unwrap();
        assert_eq!(history.days["2026-12-21"].words, 7);

        // The replaced text is a snapshot, the added scene is in the trash.
        let snapshots = snapshot::list_snapshots(root.clone(), first.clone()).unwrap();
        assert_eq!(snapshots.len(), 1);
        let trashed = fs::read_dir(path.join(TRASH_DIR)).unwrap().count();
        assert_eq!(trashed, 2, "scene and its origin sidecar");

        // The safety backup undoes the restore.
        restore("2026-12-21_120000", "2026-12-21_130000").unwrap();
        assert_eq!(read(&first).unwrap(), "new words here");
        assert_eq!(read(&added.file).unwrap(), "added later");
        assert_eq!(load_manifest(path).unwrap().title, "Renamed");
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn keeps_projects_with_the_same_name_apart() {
        let (base, root, folder) = setup();
        let other = base.join("other/novel").to_string_lossy().into_owned();
        crate::open_project(other.clone()).unwrap();
        // An unrelated folder with the name Talcum would use is left alone.
        fs::create_dir(Path::new(&folder).join("novel backups")).unwrap();
        back_up(&root, &folder, "2026-12-21_100000").unwrap();
        back_up(&other, &folder, "2026-12-21_100000").unwrap();
        assert_eq!(list_backups(root, folder.clone()).unwrap().len(), 1);
        assert_eq!(list_backups(other, folder.clone()).unwrap().len(), 1);
        assert!(Path::new(&folder).join("novel backups 3").exists());
        let unrelated = fs::read_dir(Path::new(&folder).join("novel backups"));
        assert_eq!(unrelated.unwrap().count(), 0);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn refuses_bad_folders_and_missing_projects() {
        let (base, root, folder) = setup();
        let name = "2026-12-21_100000";
        assert!(back_up(&root, &format!("{folder}/unmounted"), name).is_err());
        assert!(!Path::new(&folder).join("unmounted").exists());
        assert!(back_up(&root, &format!("{root}/scenes"), name).is_err());
        assert!(back_up(&root, &folder, "../2026-12-21_1000").is_err());
        fs::remove_file(Path::new(&root).join(MANIFEST_FILE)).unwrap();
        assert!(back_up(&root, &folder, name).is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn thins_out_old_backups() {
        // Two a day for 28 days of each month of a year, newest first.
        let mut names = Vec::new();
        for month in (1..=12).rev() {
            for day in (1..=28).rev() {
                names.push(format!("2026-{month:02}-{day:02}_180000"));
                names.push(format!("2026-{month:02}-{day:02}_090000"));
            }
        }
        let gone: HashSet<_> = expired(&names).into_iter().collect();
        let kept: Vec<_> = names.iter().filter(|n| !gone.contains(n)).collect();
        // 20 recent (10 days), 20 more days, and the ends of January to October.
        assert_eq!(kept.len(), 20 + 20 + 10);
        assert_eq!(*kept[49], "2026-01-28_180000");
        assert!(!gone.contains(&"2026-11-27_180000".to_string()));
        assert!(gone.contains(&"2026-11-27_090000".to_string()));
        assert!(expired(&names[..KEEP_RECENT]).is_empty());
    }

    #[test]
    fn prunes_only_backups_and_cleans_leftovers() {
        let (base, root, folder) = setup();
        back_up(&root, &folder, "2026-12-21_000000").unwrap();
        let dir = Path::new(&folder).join("novel backups");
        for i in 1..=30 {
            fs::create_dir(dir.join(format!("2026-12-21_0100{i:02}"))).unwrap();
        }
        fs::create_dir(dir.join("my notes")).unwrap();
        fs::create_dir(dir.join(".tmp-5-2026-12-20_000000")).unwrap();
        let running = format!(".tmp-{}-2026-12-20_000000", unix_stamp());
        fs::create_dir(dir.join(&running)).unwrap();

        // Older than the rest (clock set back), but the one just made is kept.
        write_first_scene(&root, "changed");
        assert!(back_up(&root, &folder, "2026-12-21_000001").unwrap());
        let names = backup_names(&dir).unwrap();
        assert_eq!(names.len(), KEEP_RECENT + 1);
        assert!(names.contains(&"2026-12-21_000001".to_string()));
        assert!(!dir.join("2026-12-21_000000").exists());
        assert!(dir.join("my notes").exists());
        assert!(!dir.join(".tmp-5-2026-12-20_000000").exists());
        assert!(dir.join(running).exists());
        fs::remove_dir_all(base).unwrap();
    }
}
