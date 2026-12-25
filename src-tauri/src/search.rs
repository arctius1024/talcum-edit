//! Project-wide search and replace over the scenes' text.
//!
//! A plain scan of every scene in the manifest: a novel is a few megabytes at
//! most, so there is no index to build or keep in sync. Replacing snapshots
//! each scene first, which is also what undoing a replace goes back to.

use crate::snapshot::{self, SnapshotKind};
use crate::watch::SceneWatch;
use crate::{CmdResult, count_words, err, load_manifest, read_scene_text, scene_path};
use regex::{NoExpand, Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

/// Matches returned per search; further ones are only counted.
const MAX_MATCHES: usize = 1000;
/// Characters of context around a match.
const CONTEXT_BEFORE: usize = 30;
const CONTEXT_AFTER: usize = 80;

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Query {
    text: String,
    match_case: bool,
    whole_word: bool,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Match {
    /// Line number, from 1.
    pub line: usize,
    /// Start within the line and length, in UTF-16 units as the editor counts.
    pub column: usize,
    pub length: usize,
    /// The match and the text around it on its line.
    pub before: String,
    pub text: String,
    pub after: String,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SceneMatches {
    pub file: String,
    /// All matches in the scene, including any left out of `matches`.
    pub count: usize,
    pub matches: Vec<Match>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Replaced {
    pub file: String,
    /// Replacements made.
    pub count: usize,
    /// Word count of the scene's new text.
    pub words: usize,
    /// Id of the snapshot holding the text from before.
    pub snapshot: String,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReplaceResult {
    pub replaced: Vec<Replaced>,
    /// Scenes left alone because of an error: (file, error).
    pub failed: Vec<(String, String)>,
}

/// A scene to put back when undoing a replace.
#[derive(Deserialize, Debug)]
pub struct UndoScene {
    file: String,
    snapshot: String,
}

impl Query {
    /// The query as a regex. Straight quotes also match curly ones, so typing
    /// `don't` finds `don’t` — unless the query is only punctuation, so that
    /// quote marks themselves can be replaced selectively.
    fn regex(&self) -> CmdResult<Regex> {
        if self.text.is_empty() || self.text.contains(['\n', '\r']) {
            return Err("Enter some text on a single line to search for.".into());
        }
        let mut pattern = regex::escape(&self.text);
        if self.text.contains(char::is_alphanumeric) {
            pattern = pattern.replace('\'', "['‘’]").replace('"', "[\"“”]");
        }
        if self.whole_word {
            // Only at ends that are word characters: `\b` next to punctuation
            // would demand a word character on the other side.
            let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
            let start = if word(self.text.chars().next()) {
                r"\b"
            } else {
                ""
            };
            let end = if word(self.text.chars().last()) {
                r"\b"
            } else {
                ""
            };
            pattern = format!("{start}{pattern}{end}");
        }
        RegexBuilder::new(&pattern)
            .case_insensitive(!self.match_case)
            .build()
            .map_err(err)
    }
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Byte index `n` characters before the end of `s`, or 0.
fn last_chars(s: &str, n: usize) -> usize {
    s.char_indices()
        .rev()
        .take(n)
        .last()
        .map_or(s.len(), |(i, _)| i)
}

/// Finds matches in `text`, describing at most `limit` of them.
pub fn find(regex: &Regex, text: &str, limit: usize) -> (usize, Vec<Match>) {
    let mut matches = Vec::new();
    let mut count = 0;
    // Lines are counted as the editor does: `\r\n`, `\n` and `\r` all end one.
    // Each match resumes from the last, so long scenes aren't rescanned.
    let (mut line, mut line_start) = (1, 0);
    for m in regex.find_iter(text) {
        count += 1;
        if matches.len() == limit {
            continue;
        }
        let bytes = text.as_bytes();
        let resume = line_start;
        for i in resume..m.start() {
            if bytes[i] == b'\n' || (bytes[i] == b'\r' && bytes.get(i + 1) != Some(&b'\n')) {
                line += 1;
                line_start = i + 1;
            }
        }
        let before = &text[line_start..m.start()];
        let rest = &text[m.end()..];
        let rest = &rest[..rest.find(['\n', '\r']).unwrap_or(rest.len())];
        let cut = last_chars(before, CONTEXT_BEFORE);
        let ellipsis = if cut > 0 { "…" } else { "" };
        matches.push(Match {
            line,
            column: utf16_len(before),
            length: utf16_len(m.as_str()),
            before: format!("{ellipsis}{}", &before[cut..]),
            text: m.as_str().to_owned(),
            after: rest.chars().take(CONTEXT_AFTER).collect(),
        });
    }
    (count, matches)
}

fn search(root: &Path, query: &Query) -> CmdResult<Vec<SceneMatches>> {
    let regex = query.regex()?;
    let manifest = load_manifest(root)?;
    let mut results = Vec::new();
    let mut left = MAX_MATCHES;
    for scene in manifest.all_scenes() {
        let text = match fs::read_to_string(scene_path(root, &scene.file)?) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("{}: {e}", scene.title)),
        };
        let (count, matches) = find(&regex, &text, left);
        left -= matches.len();
        if count > 0 {
            results.push(SceneMatches {
                file: scene.file.clone(),
                count,
                matches,
            });
        }
    }
    Ok(results)
}

/// Snapshots a scene about to be changed; returns the id of the snapshot holding `text`.
pub fn snapshot_before(
    root: &Path,
    file: &str,
    text: &str,
    kind: SnapshotKind,
) -> CmdResult<String> {
    if let Some(s) = snapshot::take(root, file, text, kind, "", snapshot::now_ms())? {
        return Ok(s.id);
    }
    // Skipped because the newest snapshot already holds this text.
    let all = snapshot::list_snapshots(root.to_string_lossy().into_owned(), file.to_owned())?;
    let newest = all.into_iter().next().ok_or("no snapshot was taken")?;
    Ok(newest.id)
}

/// Snapshots a scene and replaces its matches; `None` if there are none.
fn replace_scene(
    watch: &SceneWatch,
    root: &Path,
    regex: &Regex,
    replacement: &str,
    file: &str,
) -> CmdResult<Option<Replaced>> {
    let text = read_scene_text(watch, root, file)?;
    let count = regex.find_iter(&text).count();
    let new = regex.replace_all(&text, NoExpand(replacement));
    if new == text {
        return Ok(None);
    }
    let snapshot = snapshot_before(root, file, &text, SnapshotKind::Replace)?;
    watch.write(root, file, new.as_bytes(), false)?;
    Ok(Some(Replaced {
        file: file.to_owned(),
        count,
        words: count_words(&new),
        snapshot,
    }))
}

fn replace(
    watch: &SceneWatch,
    root: &Path,
    query: &Query,
    replacement: &str,
    files: &[String],
) -> CmdResult<ReplaceResult> {
    let regex = query.regex()?;
    let mut result = ReplaceResult::default();
    for file in files {
        match replace_scene(watch, root, &regex, replacement, file) {
            Ok(replaced) => result.replaced.extend(replaced),
            Err(e) => result.failed.push((file.clone(), e)),
        }
    }
    Ok(result)
}

fn undo_scene(
    watch: &SceneWatch,
    root: &Path,
    regex: &Regex,
    replacement: &str,
    scene: &UndoScene,
) -> CmdResult<Replaced> {
    let old = snapshot::read_snapshot(
        root.to_string_lossy().into_owned(),
        scene.file.clone(),
        scene.snapshot.clone(),
    )?;
    let current = read_scene_text(watch, root, &scene.file)?;
    if current != regex.replace_all(&old, NoExpand(replacement)) {
        return Err("edited since the replace; use its snapshots instead".into());
    }
    watch.write(root, &scene.file, old.as_bytes(), false)?;
    Ok(Replaced {
        file: scene.file.clone(),
        count: regex.find_iter(&old).count(),
        words: count_words(&old),
        snapshot: scene.snapshot.clone(),
    })
}

/// Finds `query` in every scene, in manuscript order.
#[tauri::command(async)]
pub fn search_project(root: String, query: Query) -> CmdResult<Vec<SceneMatches>> {
    search(Path::new(&root), &query)
}

/// Replaces every match of `query` in the scenes `files` with the literal
/// text `replacement`, snapshotting each scene first.
#[tauri::command(async)]
pub fn replace_in_scenes(
    watch: tauri::State<SceneWatch>,
    root: String,
    query: Query,
    replacement: String,
    files: Vec<String>,
) -> CmdResult<ReplaceResult> {
    replace(&watch, Path::new(&root), &query, &replacement, &files)
}

/// Undoes a `replace_in_scenes` made with the same query and replacement.
/// Scenes edited since are left alone and reported as failed.
#[tauri::command(async)]
pub fn undo_replace(
    watch: tauri::State<SceneWatch>,
    root: String,
    query: Query,
    replacement: String,
    scenes: Vec<UndoScene>,
) -> CmdResult<ReplaceResult> {
    let regex = query.regex()?;
    let mut result = ReplaceResult::default();
    for scene in &scenes {
        match undo_scene(&watch, Path::new(&root), &regex, &replacement, scene) {
            Ok(replaced) => result.replaced.push(replaced),
            Err(e) => result.failed.push((scene.file.clone(), e)),
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn query(text: &str, match_case: bool, whole_word: bool) -> Query {
        Query {
            text: text.into(),
            match_case,
            whole_word,
        }
    }

    fn hits(q: Query, text: &str) -> Vec<String> {
        let (_, found) = find(&q.regex().unwrap(), text, 100);
        found.into_iter().map(|m| m.text).collect()
    }

    /// A project with one scene per text; returns its root and scene files.
    fn project(texts: &[&str]) -> (PathBuf, Vec<String>) {
        let root = std::env::temp_dir().join(format!("talcum-search-test-{}", crate::new_id()));
        crate::open_project(root.to_string_lossy().into_owned()).unwrap();
        let mut manifest = load_manifest(&root).unwrap();
        manifest.chapters[0].scenes = texts
            .iter()
            .map(|text| {
                let scene = crate::create_scene_file(&root, "S").unwrap();
                fs::write(scene_path(&root, &scene.file).unwrap(), text).unwrap();
                scene
            })
            .collect();
        crate::write_manifest(&root, &manifest).unwrap();
        let scenes = &manifest.chapters[0].scenes;
        let files = scenes.iter().map(|s| s.file.clone()).collect();
        (root, files)
    }

    #[test]
    fn finds_and_links_sketches_after_the_scenes() {
        let (root, files) = project(&["the [[Quay]]", "a [[Quay]] sketch"]);
        let mut manifest = load_manifest(&root).unwrap();
        let sketch = manifest.chapters[0].scenes.remove(1);
        manifest.sketches.push(sketch);
        crate::write_manifest(&root, &manifest).unwrap();
        let found = search(&root, &query("quay", false, false)).unwrap();
        let found: Vec<_> = found.into_iter().map(|s| s.file).collect();
        assert_eq!(found, files);
        let r = root.to_string_lossy().into_owned();
        assert_eq!(crate::links::list_links(r.clone()).unwrap().len(), 2);
        let counts = crate::open_project(r).unwrap().word_counts;
        assert_eq!(counts[&files[1]], 3);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn matches_case_words_and_quotes() {
        let text = "Ann met ann. Annabel can’t, Élan élan (a.b) axb";
        assert_eq!(hits(query("ann", false, false), text).len(), 3);
        assert_eq!(hits(query("ann", true, false), text), ["ann"]);
        assert_eq!(hits(query("Ann", false, true), text), ["Ann", "ann"]);
        assert_eq!(hits(query("élan", false, true), text), ["Élan", "élan"]);
        assert_eq!(hits(query("a.b", false, false), text), ["a.b"]);
        assert_eq!(hits(query("(a.b)", false, true), text), ["(a.b)"]);
        assert_eq!(hits(query("can't", false, false), text), ["can’t"]);
        // Bare quote marks are exact, so each kind can be replaced on its own.
        assert_eq!(hits(query("\"", false, false), "“a” \"b\"").len(), 2);
        assert!(query("", false, false).regex().is_err());
        assert!(query("a\nb", false, false).regex().is_err());
    }

    #[test]
    fn locates_matches_as_the_editor_counts() {
        let text = "one\r\ntwo\n\nx 😀 cat, cat\rcat";
        let (count, found) = find(&query("cat", false, false).regex().unwrap(), text, 100);
        assert_eq!(count, 3);
        let at: Vec<_> = found.iter().map(|m| (m.line, m.column)).collect();
        assert_eq!(at, [(4, 5), (4, 10), (5, 0)]);
        assert_eq!(
            (found[0].before.as_str(), found[0].after.as_str()),
            ("x 😀 ", ", cat")
        );

        let long = format!("{}cat{}", "é".repeat(50), "z".repeat(200));
        let (_, found) = find(&query("cat", false, false).regex().unwrap(), &long, 1);
        assert_eq!(found[0].before, format!("…{}", "é".repeat(CONTEXT_BEFORE)));
        assert_eq!(found[0].after.len(), CONTEXT_AFTER);
        assert_eq!(found[0].column, 50);
    }

    #[test]
    fn searches_in_order_and_caps_the_list() {
        let many = "cat ".repeat(MAX_MATCHES + 5);
        let (root, files) = project(&["a cat", "none", &many, "cat"]);
        let found = search(&root, &query("cat", false, false)).unwrap();
        let counts: Vec<_> = found.iter().map(|s| (s.file.as_str(), s.count)).collect();
        assert_eq!(
            counts,
            [
                (files[0].as_str(), 1),
                (&files[2], MAX_MATCHES + 5),
                (&files[3], 1)
            ]
        );
        let listed: usize = found.iter().map(|s| s.matches.len()).sum();
        assert_eq!(listed, MAX_MATCHES);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn replaces_with_snapshots_and_undoes() {
        let (root, files) = project(&["Ann and Ann\r\n", "no match", "ann!"]);
        let r = root.to_string_lossy().into_owned();
        let watch = SceneWatch::default();
        let read = |i: usize| fs::read_to_string(scene_path(&root, &files[i]).unwrap()).unwrap();
        let q = query("ann", false, true);

        // `$1` is literal, and line endings are untouched.
        let result = replace(&watch, &root, &q, "$1 Beth", &files).unwrap();
        assert_eq!(read(0), "$1 Beth and $1 Beth\r\n");
        assert_eq!(read(2), "$1 Beth!");
        assert_eq!(result.replaced.len(), 2);
        assert_eq!((result.replaced[0].count, result.replaced[0].words), (2, 5));
        let old = |i: usize| {
            let s = &result.replaced[i];
            snapshot::read_snapshot(r.clone(), s.file.clone(), s.snapshot.clone()).unwrap()
        };
        assert_eq!(
            (old(0).as_str(), old(1).as_str()),
            ("Ann and Ann\r\n", "ann!")
        );

        // Undo goes back exactly, except where the scene was edited since.
        fs::write(scene_path(&root, &files[2]).unwrap(), "$1 Beth! More.").unwrap();
        let regex = q.regex().unwrap();
        let undo = |i: usize| {
            let scene = UndoScene {
                file: result.replaced[i].file.clone(),
                snapshot: result.replaced[i].snapshot.clone(),
            };
            undo_scene(&watch, &root, &regex, "$1 Beth", &scene)
        };
        undo(0).unwrap();
        assert!(undo(1).is_err());
        assert_eq!(
            (read(0).as_str(), read(2).as_str()),
            ("Ann and Ann\r\n", "$1 Beth! More.")
        );

        // Again, with the newest snapshot already holding the text.
        let again = replace(&watch, &root, &q, "Cy", &files[..1]).unwrap();
        assert_eq!(again.replaced[0].snapshot, result.replaced[0].snapshot);

        // A bad file is reported without stopping the rest.
        let bad = ["../x.md".to_string(), files[0].clone()];
        let result = replace(&watch, &root, &query("Cy", true, true), "Di", &bad).unwrap();
        assert_eq!((result.replaced.len(), result.failed.len()), (1, 1));
        assert_eq!(read(0), "Di and Di\r\n");
        fs::remove_dir_all(root).unwrap();
    }
}
