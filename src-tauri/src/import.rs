//! Imports a single markdown manuscript (e.g. an Obsidian file) into a new
//! project: one chapter per `---` thematic break, one scene per chapter.
//!
//! The source file is only ever read. Splitting uses a CommonMark parser, so
//! `---` in fenced code or under a line of text (a setext heading) never
//! splits, and each chapter is the exact source text between breaks.

use crate::{
    Chapter, CmdResult, META_DIR, Manifest, SCENES_DIR, Scene, SceneStatus, Settings, count_words,
    err, new_id, scene_path, unix_stamp, write_atomic, write_manifest,
};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use serde::Serialize;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

const IMPORT_DIR: &str = "import";

/// Obsidian-flavoured parsing. YAML metadata blocks are deliberately not
/// enabled: pulldown-cmark recognises them after any `---`, which would
/// swallow a chapter that starts right after a break. Front matter is
/// detected separately, and only at the top of the file.
fn options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
}

#[derive(Debug, PartialEq)]
struct ImportedChapter {
    title: String,
    /// Scene text, ending in a newline unless empty.
    body: String,
    /// A section holding only a heading (e.g. `## Arc 2`), kept as a marker.
    divider: bool,
}

#[derive(Debug)]
struct Manuscript {
    front_matter: Option<String>,
    /// `title:` from the front matter.
    title: Option<String>,
    chapters: Vec<ImportedChapter>,
    /// Sections with no text (e.g. from a leading or doubled `---`).
    skipped_empty: usize,
    /// Words not in any scene: removed title headings and front matter.
    set_aside_words: usize,
}

impl Manuscript {
    fn imported_words(&self) -> usize {
        self.chapters
            .iter()
            .map(|c| count_words(&c.body))
            .sum::<usize>()
            + self.set_aside_words
    }
}

/// `s` without leading blank lines and trailing whitespace.
fn trim_blank_lines(s: &str) -> &str {
    let start: usize = s
        .split_inclusive('\n')
        .take_while(|line| line.trim().is_empty())
        .map(str::len)
        .sum();
    s[start..].trim_end()
}

/// Whether a front matter line looks like YAML (`key: value`, `- item`,
/// an indented continuation, a comment or blank), as opposed to prose.
fn is_yaml_line(line: &str) -> bool {
    if line.trim().is_empty() || line.starts_with([' ', '\t', '#']) || line.starts_with("- ") {
        return true;
    }
    let Some((key, rest)) = line.split_once(':') else {
        return false;
    };
    // Sentence punctuation before the colon means prose, not a property name.
    !key.is_empty()
        && key.len() <= 40
        && key
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ' '))
        && (rest.is_empty() || rest.starts_with([' ', '\t']))
}

/// Length in bytes of YAML front matter at the very start of `text`: a `---`
/// line, YAML-looking lines (the first not blank), then `---` or `...`.
fn front_matter_len(text: &str) -> Option<usize> {
    let mut lines = text.split_inclusive('\n');
    let first = lines.next()?;
    if first.trim_end() != "---" {
        return None;
    }
    let mut len = first.len();
    for (i, line) in lines.enumerate() {
        len += line.len();
        let trimmed = line.trim_end();
        if trimmed == "---" || trimmed == "..." {
            return (i > 0).then_some(len);
        }
        if (i == 0 && trimmed.is_empty()) || !is_yaml_line(trimmed) {
            return None;
        }
    }
    None
}

/// The top-level `title:` value of front matter, without quotes.
fn front_matter_title(front_matter: &str) -> Option<String> {
    front_matter.lines().find_map(|line| {
        let value = line.strip_prefix("title:")?.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
            .unwrap_or(value)
            .trim();
        (!value.is_empty()).then(|| value.to_owned())
    })
}

/// If `s` starts with a heading, returns its plain text, its source, and the rest of `s`.
fn split_title(s: &str) -> Option<(String, &str, &str)> {
    let mut events = Parser::new_ext(s, options()).into_offset_iter();
    let (Event::Start(Tag::Heading { .. }), range) = events.next()? else {
        return None;
    };
    let mut title = String::new();
    for (event, _) in events {
        match event {
            Event::Text(t) | Event::Code(t) => title.push_str(&t),
            Event::SoftBreak | Event::HardBreak => title.push(' '),
            Event::End(TagEnd::Heading(_)) => break,
            _ => {}
        }
    }
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    (!title.is_empty()).then(|| (title, &s[..range.end], &s[range.end..]))
}

fn parse(text: &str) -> Manuscript {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let front_len = front_matter_len(text).unwrap_or(0);
    let front_matter = (front_len > 0).then(|| text[..front_len].to_owned());
    let body = &text[front_len..];

    // Chapter breaks: top-level thematic breaks drawn with '-'.
    let mut breaks = Vec::new();
    let mut depth = 0usize;
    for (event, range) in Parser::new_ext(body, options()).into_offset_iter() {
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            Event::Rule if depth == 0 && body[range.clone()].trim_start().starts_with('-') => {
                breaks.push(range)
            }
            _ => {}
        }
    }
    let mut sections = Vec::new();
    let mut start = 0;
    for range in breaks {
        sections.push(&body[start..range.start]);
        start = range.end;
    }
    sections.push(&body[start..]);

    let mut manuscript = Manuscript {
        title: front_matter.as_deref().and_then(front_matter_title),
        set_aside_words: front_matter.as_deref().map_or(0, count_words),
        front_matter,
        chapters: Vec::new(),
        skipped_empty: 0,
    };
    let mut number = 0;
    for section in sections {
        let section = trim_blank_lines(section);
        if section.is_empty() {
            manuscript.skipped_empty += 1;
            continue;
        }
        let (title, rest) = match split_title(section) {
            Some((title, heading, rest)) => {
                manuscript.set_aside_words += count_words(heading);
                (Some(title), trim_blank_lines(rest))
            }
            None => (None, section),
        };
        let divider = rest.is_empty();
        if !divider {
            number += 1;
        }
        manuscript.chapters.push(ImportedChapter {
            title: title.unwrap_or_else(|| format!("Chapter {number}")),
            body: if divider {
                String::new()
            } else {
                format!("{rest}\n")
            },
            divider,
        });
    }
    manuscript
}

/// Reads the source and refuses to go on unless every word in it is accounted
/// for (in a scene, a removed title or the front matter).
fn load(source: &Path) -> CmdResult<(String, Manuscript)> {
    let text = fs::read_to_string(source).map_err(|e| format!("{}: {e}", source.display()))?;
    let manuscript = parse(&text);
    let (expected, found) = (count_words(&text), manuscript.imported_words());
    if expected != found {
        return Err(format!(
            "import check failed: the file has {expected} words but {found} were found; nothing was imported"
        ));
    }
    Ok((text, manuscript))
}

fn default_title(source: &Path, manuscript: &Manuscript) -> String {
    manuscript.title.clone().unwrap_or_else(|| {
        source
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".into())
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterPreview {
    title: String,
    words: usize,
    /// Start of the first line of text, for recognising the chapter.
    excerpt: String,
    divider: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    title: String,
    chapters: Vec<ChapterPreview>,
    /// Words in the source file; always equal to the words imported.
    source_words: usize,
    front_matter: bool,
    skipped_empty: usize,
    /// Obsidian `![[embeds]]`, whose attachments are not copied.
    embeds: usize,
}

/// Describes what importing `source` would create, without writing anything.
#[tauri::command]
pub fn preview_import(source: String) -> CmdResult<ImportPreview> {
    let source = Path::new(&source);
    let (text, manuscript) = load(source)?;
    Ok(ImportPreview {
        title: default_title(source, &manuscript),
        chapters: manuscript
            .chapters
            .iter()
            .map(|c| ChapterPreview {
                title: c.title.clone(),
                words: count_words(&c.body),
                excerpt: c
                    .body
                    .lines()
                    .next()
                    .unwrap_or("")
                    .chars()
                    .take(80)
                    .collect(),
                divider: c.divider,
            })
            .collect(),
        source_words: count_words(&text),
        front_matter: manuscript.front_matter.is_some(),
        skipped_empty: manuscript.skipped_empty,
        embeds: text.matches("![[").count(),
    })
}

/// Creates a project in `target` (which must be new or empty) from `source`,
/// returning the project root. The source is re-read and re-checked here
/// rather than trusting a preview. `talcum.json` is written last, so an
/// interrupted import never looks like a valid project.
#[tauri::command]
pub fn import_markdown(source: String, target: String, title: String) -> CmdResult<String> {
    let source = Path::new(&source);
    let (text, manuscript) = load(source)?;
    let root = Path::new(&target);
    if root.exists() {
        let mut entries = fs::read_dir(root).map_err(err)?;
        if entries.next().is_some() {
            return Err(format!(
                "{} is not empty; choose a new or empty folder",
                root.display()
            ));
        }
    }
    fs::create_dir_all(root.join(SCENES_DIR)).map_err(err)?;

    let mut chapters = Vec::new();
    for imported in &manuscript.chapters {
        let id = new_id();
        let file = format!("{id}.md");
        write_atomic(&scene_path(root, &file)?, imported.body.as_bytes())?;
        chapters.push(Chapter {
            id: new_id(),
            title: imported.title.clone(),
            scenes: vec![Scene {
                id,
                title: "Scene 1".into(),
                file,
                synopsis: String::new(),
                status: SceneStatus::default(),
                pov: String::new(),
                tags: Vec::new(),
            }],
        });
    }

    let import_dir = root.join(META_DIR).join(IMPORT_DIR);
    fs::create_dir_all(&import_dir).map_err(err)?;
    if let Some(front_matter) = &manuscript.front_matter {
        write_atomic(
            &import_dir.join("front-matter.yml"),
            front_matter.as_bytes(),
        )?;
    }
    let mut hasher = DefaultHasher::new();
    text.as_bytes().hash(&mut hasher);
    let provenance = serde_json::json!({
        "path": fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf()),
        "size": text.len(),
        "contentHash": format!("{:016x}", hasher.finish()),
        "importedAt": unix_stamp(),
        "chapters": chapters.len(),
    });
    let json = serde_json::to_string_pretty(&provenance).map_err(err)?;
    write_atomic(&import_dir.join("source.json"), json.as_bytes())?;

    let title = match title.trim() {
        "" => default_title(source, &manuscript),
        t => t.to_owned(),
    };
    write_manifest(
        root,
        &Manifest {
            version: 1,
            title,
            word_goal: None,
            daily_goal: None,
            session_goal: None,
            settings: Settings::default(),
            backup: Default::default(),
            chapters,
        },
    )?;
    Ok(root.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(m: &Manuscript) -> Vec<&str> {
        m.chapters.iter().map(|c| c.title.as_str()).collect()
    }

    fn bodies(m: &Manuscript) -> Vec<&str> {
        m.chapters.iter().map(|c| c.body.as_str()).collect()
    }

    #[test]
    fn splits_on_dash_breaks_and_skips_empty_sections() {
        let m = parse("\n---\nOne text.\n\n---\n\n---\nTwo text.\n\n---\n");
        assert_eq!(titles(&m), ["Chapter 1", "Chapter 2"]);
        assert_eq!(bodies(&m), ["One text.\n", "Two text.\n"]);
        assert_eq!(m.skipped_empty, 3, "leading, doubled and trailing breaks");
        assert!(
            m.front_matter.is_none(),
            "a chapter right after a leading --- is not front matter"
        );
    }

    #[test]
    fn keeps_other_breaks_code_and_setext_headings_in_text() {
        let text = "Intro\n---\nSetext above.\n\n***\n\n```\n---\n```\n\n- - -\n\nNext";
        let m = parse(text);
        assert_eq!(m.chapters.len(), 2);
        assert_eq!(
            m.chapters[0].title, "Intro",
            "setext heading becomes the title"
        );
        assert_eq!(
            m.chapters[0].body,
            "Setext above.\n\n***\n\n```\n---\n```\n"
        );
        assert_eq!(m.chapters[1].body, "Next\n");
    }

    #[test]
    fn titles_from_leading_headings_and_dividers() {
        let m = parse("# The *Storm*\n\nRain fell.\n\n---\n\n## Arc 2\n\n---\n\nNo heading.\n");
        assert_eq!(titles(&m), ["The Storm", "Arc 2", "Chapter 2"]);
        assert_eq!(bodies(&m), ["Rain fell.\n", "", "No heading.\n"]);
        assert!(m.chapters[1].divider && !m.chapters[2].divider);
    }

    #[test]
    fn sets_front_matter_aside() {
        let m =
            parse("---\ntitle: \"Sentinel\"\ntags:\n  - draft\n---\n\nFirst.\n\n---\n\nSecond.\n");
        assert_eq!(
            m.front_matter.as_deref(),
            Some("---\ntitle: \"Sentinel\"\ntags:\n  - draft\n---\n")
        );
        assert_eq!(m.title.as_deref(), Some("Sentinel"));
        assert_eq!(bodies(&m), ["First.\n", "Second.\n"]);
        // Prose after a leading --- is a chapter, not front matter.
        let m = parse("---\nShe ran. Then: nothing.\n\n---\nMore.\n");
        assert!(m.front_matter.is_none());
        assert_eq!(m.chapters.len(), 2);
    }

    #[test]
    fn handles_crlf_bom_empty_and_unbroken_files() {
        let m = parse("\u{feff}One.\r\n\r\n---\r\n\r\nTwo.\r\n");
        assert_eq!(bodies(&m), ["One.\n", "Two.\n"]);
        assert!(parse("").chapters.is_empty());
        assert_eq!(parse("Just one chapter.").chapters.len(), 1);
    }

    #[test]
    fn accounts_for_every_word() {
        let text = "---\ntitle: T\n---\n# Heading words here\n\nBody *words*.\n\n---\n\n## Arc\n\n---\n\nMore body.\n";
        let m = parse(text);
        assert_eq!(m.imported_words(), count_words(text));
    }

    #[test]
    fn imports_into_empty_folder_without_touching_source() {
        let base = std::env::temp_dir().join(format!("talcum-import-test-{}", new_id()));
        fs::create_dir_all(&base).unwrap();
        let source = base.join("Novel.md");
        let original = "---\ntitle: My Novel\n---\n# Opening\n\nIt began.\n\n---\n\nIt went on.\n";
        fs::write(&source, original).unwrap();
        let src = source.to_string_lossy().into_owned();

        let preview = preview_import(src.clone()).unwrap();
        assert_eq!(preview.title, "My Novel");
        assert_eq!(preview.chapters.len(), 2);
        assert!(preview.front_matter);

        let target = base.join("project");
        let root = import_markdown(
            src.clone(),
            target.to_string_lossy().into_owned(),
            " ".into(),
        )
        .unwrap();
        let project = crate::open_project(root.clone()).unwrap();
        assert_eq!(project.manifest.title, "My Novel");
        let chapter_titles: Vec<_> = project
            .manifest
            .chapters
            .iter()
            .map(|c| c.title.as_str())
            .collect();
        assert_eq!(chapter_titles, ["Opening", "Chapter 2"]);
        let first = &project.manifest.chapters[0].scenes[0].file;
        assert_eq!(
            fs::read_to_string(target.join(SCENES_DIR).join(first)).unwrap(),
            "It began.\n"
        );
        let import_dir = target.join(META_DIR).join(IMPORT_DIR);
        assert_eq!(
            fs::read_to_string(import_dir.join("front-matter.yml")).unwrap(),
            "---\ntitle: My Novel\n---\n"
        );
        assert!(import_dir.join("source.json").exists());

        // The source is untouched, and a non-empty target is refused.
        assert_eq!(fs::read_to_string(&source).unwrap(), original);
        assert!(
            import_markdown(src, root, "x".into())
                .unwrap_err()
                .contains("not empty")
        );
        fs::remove_dir_all(base).unwrap();
    }

    /// Real import of a manuscript into a new folder (dev aid):
    /// `TALCUM_IMPORT_SAMPLE=file TALCUM_IMPORT_TARGET=dir cargo test import_sample -- --ignored`
    #[test]
    #[ignore]
    fn import_sample_manuscript() {
        let source = std::env::var("TALCUM_IMPORT_SAMPLE").expect("set TALCUM_IMPORT_SAMPLE");
        let target = std::env::var("TALCUM_IMPORT_TARGET").expect("set TALCUM_IMPORT_TARGET");
        println!("{}", import_markdown(source, target, String::new()).unwrap());
    }

    /// Dry run against a real manuscript, printing what would be imported:
    /// `TALCUM_IMPORT_SAMPLE=path cargo test sample -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn preview_sample_manuscript() {
        let path = std::env::var("TALCUM_IMPORT_SAMPLE").expect("set TALCUM_IMPORT_SAMPLE");
        let p = preview_import(path).unwrap();
        println!(
            "title={:?} words={} front_matter={} skipped_empty={} embeds={}",
            p.title, p.source_words, p.front_matter, p.skipped_empty, p.embeds
        );
        for c in &p.chapters {
            let excerpt: String = c.excerpt.chars().take(40).collect();
            println!(
                "{:>12} {:5} words{}  {excerpt:?}",
                c.title,
                c.words,
                if c.divider { " (divider)" } else { "" }
            );
        }
    }
}
