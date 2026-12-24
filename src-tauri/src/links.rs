//! `[[wiki-links]]` in scenes and notes.
//!
//! A link is `[[target]]`, optionally with a heading and the text to show:
//! `[[target#heading|text]]`. What a target refers to is decided by the
//! frontend (`src/lib/links.ts`); this module only finds links and rewrites
//! the targets it is told to.

use crate::search::{self, ReplaceResult, Replaced, SceneMatches};
use crate::snapshot::SnapshotKind;
use crate::watch::SceneWatch;
use crate::{CmdResult, content_path, count_words, load_manifest, notes, read_scene_text};
use regex::{Captures, Regex};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::LazyLock;

/// Must match `LINK` in `src/lib/links.ts`.
pub static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\[\[([^\[\]|#\r\n]+)(#[^\[\]|\r\n]*)?(\|[^\[\]\r\n]*)?\]\]").expect("valid regex")
});

/// Rewrites links whose target is exactly `from` (ignoring spaces around it).
#[derive(Deserialize, Debug)]
pub struct LinkChange {
    from: String,
    to: String,
}

/// All links by file, scenes in manuscript order, then notes.
fn list(root: &Path) -> CmdResult<Vec<SceneMatches>> {
    let manifest = load_manifest(root)?;
    let scenes = manifest.chapters.into_iter().flat_map(|c| c.scenes);
    let notes = notes::list(root)?.notes.into_iter().map(|n| n.file);
    let mut found = Vec::new();
    for file in scenes.map(|s| s.file).chain(notes) {
        let text = match fs::read_to_string(content_path(root, &file)?) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("{file}: {e}")),
        };
        let (count, matches) = search::find(&LINK, &text, usize::MAX);
        if count > 0 {
            found.push(SceneMatches {
                file,
                count,
                matches,
            });
        }
    }
    Ok(found)
}

/// Rewrites link targets, returning the new text and the number changed. With
/// `keep_text`, a link without its own text gets its old target as text, so
/// the prose reads as before.
fn rewrite(text: &str, changes: &HashMap<&str, &str>, keep_text: bool) -> (String, usize) {
    let mut count = 0;
    let new = LINK.replace_all(text, |c: &Captures| {
        let target = c[1].trim();
        let Some(&to) = changes.get(target) else {
            return c[0].to_owned();
        };
        count += 1;
        let heading = c.get(2).map_or("", |m| m.as_str());
        let shown = match c.get(3) {
            Some(m) => m.as_str().to_owned(),
            None if keep_text => format!("|{target}{heading}"),
            None => String::new(),
        };
        if shown.strip_prefix('|') == Some(&format!("{to}{heading}")) {
            return format!("[[{to}{heading}]]");
        }
        format!("[[{to}{heading}{shown}]]")
    });
    (new.into_owned(), count)
}

fn rewrite_file(
    watch: &SceneWatch,
    root: &Path,
    changes: &HashMap<&str, &str>,
    file: &str,
) -> CmdResult<Option<Replaced>> {
    let text = read_scene_text(watch, root, file)?;
    let is_note = notes::is_note(file);
    let (new, count) = rewrite(&text, changes, !is_note);
    if new == text {
        return Ok(None);
    }
    let snapshot = if is_note {
        String::new() // notes have no snapshots
    } else {
        search::snapshot_before(root, file, &text, SnapshotKind::Links)?
    };
    watch.write(root, file, new.as_bytes(), false)?;
    Ok(Some(Replaced {
        file: file.to_owned(),
        count,
        words: count_words(&new),
        snapshot,
    }))
}

fn rewrite_all(
    watch: &SceneWatch,
    root: &Path,
    changes: &[LinkChange],
    files: &[String],
) -> ReplaceResult {
    let changes = changes
        .iter()
        .map(|c| (c.from.as_str(), c.to.as_str()))
        .collect();
    let mut result = ReplaceResult::default();
    for file in files {
        match rewrite_file(watch, root, &changes, file) {
            Ok(replaced) => result.replaced.extend(replaced),
            Err(e) => result.failed.push((file.clone(), e)),
        }
    }
    result
}

/// Finds every link in the project's scenes and notes.
#[tauri::command(async)]
pub fn list_links(root: String) -> CmdResult<Vec<SceneMatches>> {
    list(Path::new(&root))
}

/// Points links at new targets in `files`, e.g. after a note is renamed.
/// Scenes are snapshotted first.
#[tauri::command(async)]
pub fn rewrite_links(
    watch: tauri::State<SceneWatch>,
    root: String,
    changes: Vec<LinkChange>,
    files: Vec<String>,
) -> CmdResult<ReplaceResult> {
    Ok(rewrite_all(&watch, Path::new(&root), &changes, &files))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot;

    #[test]
    fn rewrites_targets_only() {
        let changes = HashMap::from([("Mara", "Mara Berg")]);
        let text = "[[Mara]] [[ Mara |her]] [[Mara#Past]] ![[Mara]] [[Marae]] [[mara]] Mara [Mara]";
        let (plain, n) = rewrite(text, &changes, false);
        assert_eq!(n, 4);
        assert_eq!(
            plain,
            "[[Mara Berg]] [[Mara Berg|her]] [[Mara Berg#Past]] ![[Mara Berg]] [[Marae]] [[mara]] Mara [Mara]"
        );
        let (kept, _) = rewrite("[[Mara]] [[Mara#Past]]", &changes, true);
        assert_eq!(kept, "[[Mara Berg|Mara]] [[Mara Berg#Past|Mara#Past]]");
        // Renaming back restores the original.
        let back = HashMap::from([("Mara Berg", "Mara")]);
        assert_eq!(rewrite(&kept, &back, true).0, "[[Mara]] [[Mara#Past]]");
        assert_eq!(rewrite("[[a\nb]] [[]] [[Mara", &changes, true).1, 0);
    }

    #[test]
    fn lists_and_rewrites_scenes_and_notes() {
        let root = std::env::temp_dir().join(format!("talcum-links-test-{}", crate::new_id()));
        let r = root.to_string_lossy().into_owned();
        let project = crate::open_project(r.clone()).unwrap();
        let scene = project.manifest.chapters[0].scenes[0].file.clone();
        let note = "notes/Places/Quay.md".to_owned();
        let watch = SceneWatch::default();
        let text = "One.\r\n\r\nThen [[Mara]] ran.\r\n";
        watch.write(&root, &scene, text.as_bytes(), false).unwrap();
        watch
            .write(&root, &note, b"Where [[Mara]] works", false)
            .unwrap();
        watch
            .write(&root, "notes/Mara.md", b"No links", false)
            .unwrap();

        let links = list(&root).unwrap();
        let files: Vec<_> = links.iter().map(|l| l.file.as_str()).collect();
        assert_eq!(files, [scene.as_str(), &note]);
        let found = &links[0].matches[0];
        assert_eq!(
            (found.line, found.column, found.text.as_str()),
            (3, 5, "[[Mara]]")
        );

        let changes = [LinkChange {
            from: "Mara".into(),
            to: "Mara Berg".into(),
        }];
        let files = [scene.clone(), note.clone(), "../x.md".into()];
        let result = rewrite_all(&watch, &root, &changes, &files);
        assert_eq!((result.replaced.len(), result.failed.len()), (2, 1));
        let read = |file: &str| read_scene_text(&watch, &root, file).unwrap();
        assert_eq!(read(&scene), "One.\r\n\r\nThen [[Mara Berg|Mara]] ran.\r\n");
        assert_eq!(read(&note), "Where [[Mara Berg]] works");
        let id = result.replaced[0].snapshot.clone();
        assert_eq!(snapshot::read_snapshot(r, scene, id).unwrap(), text);
        fs::remove_dir_all(root).unwrap();
    }
}
