//! Imports a markdown manuscript into a new project: either one file, split
//! into chapters at `---` breaks or at headings, or a folder of files.
//!
//! The source is only ever read. Splitting uses a CommonMark parser, so
//! `---` in fenced code or under a line of text (a setext heading) never
//! splits, and each scene is the exact source text between boundaries.

use crate::{
    Chapter, CmdResult, MANIFEST_FILE, MANIFEST_VERSION, META_DIR, Manifest, SCENES_DIR, Scene,
    SceneStatus, Settings, count_words, err, new_id, scene_path, unix_stamp, write_atomic,
    write_manifest,
};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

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

/// Where new scenes start within a chapter.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum SceneSplit {
    /// One scene per chapter.
    None,
    /// At thematic breaks (`***`, `---`) and lines holding only `#`.
    Breaks,
    /// At headings one level below the chapters', which become scene titles.
    Headings,
}

/// How a file is divided.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Split {
    /// Level of the headings that start chapters, or 0 to split at `---`.
    /// Not used for folders, where files make the chapters.
    chapters: usize,
    scenes: SceneSplit,
}

#[derive(Debug, PartialEq)]
struct ImportedScene {
    title: String,
    /// Scene text, ending in a newline unless empty.
    body: String,
}

#[derive(Debug, PartialEq)]
struct ImportedChapter {
    title: String,
    scenes: Vec<ImportedScene>,
}

impl ImportedChapter {
    fn words(&self) -> usize {
        self.scenes.iter().map(|s| count_words(&s.body)).sum()
    }

    /// Whether it holds only a heading (e.g. `## Arc 2`), kept as a marker.
    fn divider(&self) -> bool {
        self.scenes.iter().all(|s| s.body.is_empty())
    }
}

#[derive(Debug, Default)]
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
            .map(ImportedChapter::words)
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

/// If `s` starts with a heading of at most level `max`, returns its plain
/// text, its source, and the rest of `s`.
fn split_title(s: &str, max: usize) -> Option<(String, &str, &str)> {
    let mut events = Parser::new_ext(s, options()).into_offset_iter();
    let (Event::Start(Tag::Heading { level, .. }), range) = events.next()? else {
        return None;
    };
    if level as usize > max {
        return None;
    }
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

/// What a top-level block does to the text it is in.
#[derive(PartialEq)]
enum Boundary {
    /// Ends the section and belongs to neither side.
    Between,
    /// Starts the next section.
    Before,
}

/// Divides `text` at the top-level blocks for which `boundary` says so, given
/// the block's opening event and source.
fn sections(text: &str, boundary: impl Fn(&Event, &str) -> Option<Boundary>) -> Vec<&str> {
    let mut sections = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
        if depth == 0
            && let Some(boundary) = boundary(&event, &text[range.clone()])
        {
            sections.push(&text[start..range.start]);
            start = match boundary {
                Boundary::Between => range.end,
                Boundary::Before => range.start,
            };
        }
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            _ => {}
        }
    }
    sections.push(&text[start..]);
    sections
}

/// The level of the heading `event` starts, unless it is empty: a lone `#`
/// is a scene break in many manuscripts.
fn heading_level(event: &Event, source: &str) -> Option<usize> {
    match event {
        Event::Start(Tag::Heading { level, .. })
            if !source.trim_matches(['#', ' ', '\t', '\r', '\n']).is_empty() =>
        {
            Some(*level as usize)
        }
        _ => None,
    }
}

fn at_heading(max: usize) -> impl Fn(&Event, &str) -> Option<Boundary> {
    move |event, source| (heading_level(event, source)? <= max).then_some(Boundary::Before)
}

/// Chapter breaks: thematic breaks drawn with '-'.
fn at_dashes(event: &Event, source: &str) -> Option<Boundary> {
    (*event == Event::Rule && source.trim_start().starts_with('-')).then_some(Boundary::Between)
}

fn at_scene_break(event: &Event, source: &str) -> Option<Boundary> {
    let marker = matches!(event, Event::Start(Tag::Paragraph | Tag::Heading { .. }))
        && matches!(source.trim(), "#" | "\\#");
    (marker || *event == Event::Rule).then_some(Boundary::Between)
}

/// How many headings of each level (1 to 6) `body` has.
fn heading_counts(body: &str) -> [usize; 6] {
    let mut counts = [0; 6];
    for (event, range) in Parser::new_ext(body, options()).into_offset_iter() {
        if let Some(level) = heading_level(&event, &body[range]) {
            counts[level - 1] += 1;
        }
    }
    counts
}

/// The likeliest way to divide `body`: at `---`, unless that leaves chapter
/// headings inside sections or there are no such breaks.
fn detect_split(body: &str) -> Split {
    let at_breaks = Split {
        chapters: 0,
        scenes: SceneSplit::None,
    };
    let counts = heading_counts(body);
    // The top level may be used just once, for the book's title.
    let Some(level) = (1..=6)
        .find(|l| counts[l - 1] > 1)
        .or_else(|| (1..=6).find(|l| counts[l - 1] > 0))
    else {
        return at_breaks;
    };
    let by_breaks: Vec<_> = sections(body, at_dashes)
        .into_iter()
        .map(trim_blank_lines)
        .filter(|s| !s.is_empty())
        .collect();
    let headings_inside = by_breaks.iter().any(|s| {
        let parts = sections(s, at_heading(level));
        parts.iter().filter(|p| !p.trim().is_empty()).count() > 1
    });
    if by_breaks.len() > 1 && !headings_inside {
        return at_breaks;
    }
    Split {
        chapters: level,
        scenes: SceneSplit::Breaks,
    }
}

fn scene_body(text: &str) -> String {
    match trim_blank_lines(text) {
        "" => String::new(),
        text => format!("{text}\n"),
    }
}

/// Divides a chapter's text into scenes; there is always at least one. Adds
/// the words of headings that became titles to `set_aside`.
fn split_scenes(text: &str, split: Split, set_aside: &mut usize) -> Vec<ImportedScene> {
    let level = split.chapters + 1;
    let parts = match split.scenes {
        SceneSplit::None => vec![text],
        SceneSplit::Breaks => sections(text, at_scene_break),
        SceneSplit::Headings => sections(text, at_heading(level)),
    };
    let mut scenes = Vec::new();
    for part in parts {
        let part = trim_blank_lines(part);
        if part.is_empty() {
            continue;
        }
        let titled = match split.scenes {
            SceneSplit::Headings => split_title(part, level),
            _ => None,
        };
        let (title, body) = match titled {
            Some((title, heading, rest)) => {
                *set_aside += count_words(heading);
                (title, rest)
            }
            None => (format!("Scene {}", scenes.len() + 1), part),
        };
        scenes.push(ImportedScene {
            title,
            body: scene_body(body),
        });
    }
    if scenes.is_empty() {
        scenes.push(ImportedScene {
            title: "Scene 1".into(),
            body: String::new(),
        });
    }
    scenes
}

/// `text` without a byte order mark, as front matter (if any) and body.
fn split_front_matter(text: &str) -> (Option<&str>, &str) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    match front_matter_len(text) {
        Some(len) => (Some(&text[..len]), &text[len..]),
        None => (None, text),
    }
}

fn parse(text: &str, split: Split) -> Manuscript {
    let (front_matter, body) = split_front_matter(text);
    let mut manuscript = Manuscript {
        title: front_matter.and_then(front_matter_title),
        set_aside_words: front_matter.map_or(0, count_words),
        front_matter: front_matter.map(str::to_owned),
        ..Default::default()
    };
    let by_headings = split.chapters > 0;
    let (parts, title_level) = if by_headings {
        (sections(body, at_heading(split.chapters)), split.chapters)
    } else {
        (sections(body, at_dashes), 6)
    };
    let mut number = 0;
    for (i, section) in parts.into_iter().enumerate() {
        let section = trim_blank_lines(section);
        if section.is_empty() {
            // Nothing before the first heading is no section at all.
            manuscript.skipped_empty += usize::from(!(by_headings && i == 0));
            continue;
        }
        let (title, rest) = match split_title(section, title_level) {
            Some((title, heading, rest)) => {
                manuscript.set_aside_words += count_words(heading);
                (Some(title), rest)
            }
            None => (None, section),
        };
        let scenes = split_scenes(rest, split, &mut manuscript.set_aside_words);
        let mut chapter = ImportedChapter {
            title: String::new(),
            scenes,
        };
        if !chapter.divider() {
            number += 1;
        }
        chapter.title = title.unwrap_or_else(|| match by_headings {
            true => "Opening".into(), // the text before the first heading
            false => format!("Chapter {number}"),
        });
        manuscript.chapters.push(chapter);
    }
    manuscript
}

fn check_words(name: &str, expected: usize, found: usize) -> CmdResult<()> {
    if expected != found {
        return Err(format!(
            "import check failed: {name} has {expected} words but {found} were found; nothing was imported"
        ));
    }
    Ok(())
}

/// Everything read from a source, checked and ready to be written.
struct Source {
    manuscript: Manuscript,
    split: Split,
    /// The text of every file read, in order.
    texts: Vec<String>,
    /// Headings of each level; all 0 for a folder.
    headings: [usize; 6],
    folder: bool,
    /// Files in a folder that aren't markdown.
    other_files: usize,
}

fn read(path: &Path) -> CmdResult<String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Reads the source and refuses to go on unless every word in it is accounted
/// for (in a scene, a removed title or the front matter).
fn load(source: &Path, split: Option<Split>) -> CmdResult<Source> {
    if source.is_dir() {
        return load_folder(source, split);
    }
    let text = read(source)?;
    let (_, body) = split_front_matter(&text);
    let split = split.unwrap_or_else(|| detect_split(body));
    let manuscript = parse(&text, split);
    check_words("the file", count_words(&text), manuscript.imported_words())?;
    Ok(Source {
        manuscript,
        split,
        headings: heading_counts(body),
        texts: vec![text],
        folder: false,
        other_files: 0,
    })
}

// ---- Folders ----------------------------------------------------------------

/// Part of a file name, ordered so that "Chapter 10" follows "Chapter 9".
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum NamePart {
    Number(u64),
    Text(String),
}

fn name_order(name: &str) -> Vec<NamePart> {
    static PARTS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[0-9]+|[^0-9]+").expect("valid regex"));
    PARTS
        .find_iter(name)
        .map(|m| match m.as_str().parse() {
            Ok(number) => NamePart::Number(number),
            Err(_) => NamePart::Text(m.as_str().to_lowercase()),
        })
        .collect()
}

/// A title from a file or folder name, without a number that only sorts it
/// ("03 - The Inn", "3. The Inn", "03 The Inn"). "3 Days" is kept.
fn title_from_name(name: &str) -> String {
    static ORDER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:[0-9]+\s*[-_.)]+\s*|0[0-9]*\s+)([^0-9\s].*)$").expect("valid regex")
    });
    let title = ORDER
        .captures(name)
        .map_or(name, |c| c.get(1).expect("group").as_str());
    title.trim().to_owned()
}

fn is_markdown(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
}

/// Visible files and folders in `dir`, in natural order. Links are left out,
/// as they could lead anywhere.
fn entries(dir: &Path) -> CmdResult<Vec<(String, PathBuf, bool)>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(err)?;
        let kind = entry.file_type().map_err(err)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with('.') && !kind.is_symlink() {
            entries.push((name, entry.path(), kind.is_dir()));
        }
    }
    entries.sort_by_cached_key(|(name, ..)| (name_order(name), name.clone()));
    Ok(entries)
}

impl Source {
    /// Reads one file of a folder: its title and its scenes.
    fn add_file(&mut self, base: &Path, path: &Path) -> CmdResult<(String, Vec<ImportedScene>)> {
        let text = read(path)?;
        let (front_matter, body) = split_front_matter(&text);
        let mut set_aside = front_matter.map_or(0, count_words);
        if let Some(front_matter) = front_matter {
            let name = path.strip_prefix(base).unwrap_or(path).display();
            let all = self.manuscript.front_matter.get_or_insert_default();
            *all += &format!("# {name}\n{}\n", front_matter.trim_end());
        }
        let section = trim_blank_lines(body);
        let (title, rest) = match split_title(section, 6) {
            Some((title, heading, rest)) => {
                set_aside += count_words(heading);
                (title, rest)
            }
            None => {
                let name = path.file_stem().unwrap_or_default().to_string_lossy();
                let title = front_matter.and_then(front_matter_title);
                (title.unwrap_or_else(|| title_from_name(&name)), section)
            }
        };
        let scenes = split_scenes(rest, self.split, &mut set_aside);
        let found = scenes.iter().map(|s| count_words(&s.body)).sum::<usize>() + set_aside;
        check_words(&path.display().to_string(), count_words(&text), found)?;
        self.manuscript.set_aside_words += set_aside;
        self.texts.push(text);
        Ok((title, scenes))
    }

    /// Adds the chapters in `dir`: its own files make one, with a scene each,
    /// followed by the folders in it. A folder with only folders in it (a
    /// part) becomes a divider. Returns whether anything was found.
    fn add_folder(&mut self, base: &Path, dir: &Path, name: &str) -> CmdResult<bool> {
        let at = self.manuscript.chapters.len();
        let mut scenes = Vec::new();
        let mut found = false;
        for (name, path, is_dir) in entries(dir)? {
            if is_dir {
                found |= self.add_folder(base, &path, &name)?;
            } else if is_markdown(&path) {
                let (title, parts) = self.add_file(base, &path)?;
                for (i, part) in parts.into_iter().enumerate() {
                    scenes.push(ImportedScene {
                        title: match i {
                            0 => title.clone(),
                            _ => format!("{title} ({})", i + 1),
                        },
                        body: part.body,
                    });
                }
                found = true;
            } else {
                self.other_files += 1;
            }
        }
        if found {
            if scenes.is_empty() {
                scenes = split_scenes("", self.split, &mut 0);
            }
            let title = title_from_name(name);
            self.manuscript
                .chapters
                .insert(at, ImportedChapter { title, scenes });
        }
        Ok(found)
    }
}

/// Reads a folder: each markdown file directly in it is a chapter, and each
/// folder in it is a chapter whose files are the scenes.
fn load_folder(source: &Path, split: Option<Split>) -> CmdResult<Source> {
    if source.join(MANIFEST_FILE).exists() {
        return Err("This folder is already a Talcum project; open it instead.".into());
    }
    let mut loaded = Source {
        manuscript: Manuscript::default(),
        split: Split {
            chapters: 0,
            scenes: match split.map(|s| s.scenes) {
                Some(SceneSplit::Breaks) => SceneSplit::Breaks,
                _ => SceneSplit::None,
            },
        },
        texts: Vec::new(),
        headings: [0; 6],
        folder: true,
        other_files: 0,
    };
    for (name, path, is_dir) in entries(source)? {
        if is_dir {
            loaded.add_folder(source, &path, &name)?;
        } else if is_markdown(&path) {
            let (title, scenes) = loaded.add_file(source, &path)?;
            loaded
                .manuscript
                .chapters
                .push(ImportedChapter { title, scenes });
        } else {
            loaded.other_files += 1;
        }
    }
    if loaded.texts.is_empty() {
        return Err("There are no markdown files in this folder.".into());
    }
    let words = loaded.texts.iter().map(|t| count_words(t)).sum();
    check_words("the folder", words, loaded.manuscript.imported_words())?;
    Ok(loaded)
}

/// Whether `target`, which may not exist yet, is `folder` or inside it.
fn is_inside(target: &Path, folder: &Path) -> bool {
    let Ok(folder) = fs::canonicalize(folder) else {
        return false;
    };
    target
        .ancestors()
        .find_map(|a| fs::canonicalize(a).ok())
        .is_some_and(|a| a.starts_with(folder))
}

fn default_title(source: &Path, manuscript: &Manuscript) -> String {
    manuscript.title.clone().unwrap_or_else(|| {
        let name = match source.is_dir() {
            true => source.file_name(),
            false => source.file_stem(),
        };
        name.map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".into())
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterPreview {
    title: String,
    scenes: usize,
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
    /// How the source was divided: as asked for, or else as detected.
    split: Split,
    /// Headings of each level, 1 to 6; all 0 for a folder.
    headings: [usize; 6],
    folder: bool,
    /// Files in a folder that aren't markdown and are left out.
    other_files: usize,
    /// Words in the source; always equal to the words imported.
    source_words: usize,
    front_matter: bool,
    skipped_empty: usize,
    /// Obsidian `![[embeds]]`, whose attachments are not copied.
    embeds: usize,
}

/// Describes what importing `source`, a file or folder, would create, without
/// writing anything. Without `split`, picks the likeliest way to divide it.
#[tauri::command(async)]
pub fn preview_import(source: String, split: Option<Split>) -> CmdResult<ImportPreview> {
    let source = Path::new(&source);
    let loaded = load(source, split)?;
    let manuscript = &loaded.manuscript;
    Ok(ImportPreview {
        title: default_title(source, manuscript),
        chapters: manuscript
            .chapters
            .iter()
            .map(|c| ChapterPreview {
                title: c.title.clone(),
                scenes: c.scenes.len(),
                words: c.words(),
                excerpt: c
                    .scenes
                    .iter()
                    .find_map(|s| s.body.lines().next())
                    .unwrap_or("")
                    .chars()
                    .take(80)
                    .collect(),
                divider: c.divider(),
            })
            .collect(),
        split: loaded.split,
        headings: loaded.headings,
        folder: loaded.folder,
        other_files: loaded.other_files,
        source_words: loaded.texts.iter().map(|t| count_words(t)).sum(),
        front_matter: manuscript.front_matter.is_some(),
        skipped_empty: manuscript.skipped_empty,
        embeds: loaded.texts.iter().map(|t| t.matches("![[").count()).sum(),
    })
}

/// Creates a project in `target` (which must be new or empty) from `source`,
/// returning the project root. The source is re-read and re-checked here
/// rather than trusting a preview. `talcum.json` is written last, so an
/// interrupted import never looks like a valid project.
#[tauri::command(async)]
pub fn import_markdown(
    source: String,
    target: String,
    title: String,
    split: Option<Split>,
) -> CmdResult<String> {
    let source = Path::new(&source);
    let Source {
        manuscript, texts, ..
    } = load(source, split)?;
    let root = Path::new(&target);
    if source.is_dir() && is_inside(root, source) {
        return Err("Choose a folder outside the one being imported.".into());
    }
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
        let mut scenes = Vec::new();
        for scene in &imported.scenes {
            let id = new_id();
            let file = format!("{id}.md");
            write_atomic(&scene_path(root, &file)?, scene.body.as_bytes())?;
            scenes.push(Scene {
                id,
                title: scene.title.clone(),
                file,
                synopsis: String::new(),
                status: SceneStatus::default(),
                pov: String::new(),
                tags: Vec::new(),
            });
        }
        chapters.push(Chapter {
            id: new_id(),
            title: imported.title.clone(),
            scenes,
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
    for text in &texts {
        text.as_bytes().hash(&mut hasher);
    }
    let provenance = serde_json::json!({
        "path": dunce::canonicalize(source).unwrap_or_else(|_| source.to_path_buf()),
        "size": texts.iter().map(String::len).sum::<usize>(),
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
            version: MANIFEST_VERSION,
            title,
            word_goal: None,
            daily_goal: None,
            session_goal: None,
            settings: Settings::default(),
            backup: Default::default(),
            export: Default::default(),
            chapters,
            sketches: Vec::new(),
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
        let scenes = m.chapters.iter().flat_map(|c| &c.scenes);
        scenes.map(|s| s.body.as_str()).collect()
    }

    /// Splits at `---` only.
    fn parse(text: &str) -> Manuscript {
        super::parse(text, split(0, SceneSplit::None))
    }

    fn split(chapters: usize, scenes: SceneSplit) -> Split {
        Split { chapters, scenes }
    }

    fn scene_titles(c: &ImportedChapter) -> Vec<&str> {
        c.scenes.iter().map(|s| s.title.as_str()).collect()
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
            m.chapters[0].scenes[0].body,
            "Setext above.\n\n***\n\n```\n---\n```\n"
        );
        assert_eq!(m.chapters[1].scenes[0].body, "Next\n");
    }

    #[test]
    fn titles_from_leading_headings_and_dividers() {
        let m = parse("# The *Storm*\n\nRain fell.\n\n---\n\n## Arc 2\n\n---\n\nNo heading.\n");
        assert_eq!(titles(&m), ["The Storm", "Arc 2", "Chapter 2"]);
        assert_eq!(bodies(&m), ["Rain fell.\n", "", "No heading.\n"]);
        assert!(m.chapters[1].divider() && !m.chapters[2].divider());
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

        let preview = preview_import(src.clone(), None).unwrap();
        assert_eq!(preview.title, "My Novel");
        assert_eq!(preview.chapters.len(), 2);
        assert!(preview.front_matter);

        let target = base.join("project");
        let root = import_markdown(
            src.clone(),
            target.to_string_lossy().into_owned(),
            " ".into(),
            None,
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
            import_markdown(src, root, "x".into(), None)
                .unwrap_err()
                .contains("not empty")
        );
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn splits_at_headings() {
        let text = "Before.\n\n# Part\n\n## One\n\nA.\n\n---\n\nB.\n\n#\n\nC.\n\n### Deep\n\nD.\n\n```\n## code\n```\n\nTwo\n---\n\n### S1\n\nE.\n\n### S2\nF.\n";
        let m = super::parse(text, split(2, SceneSplit::Breaks));
        assert_eq!(titles(&m), ["Opening", "Part", "One", "Two"]);
        assert!(m.chapters[1].divider());
        assert_eq!(
            scene_titles(&m.chapters[2]),
            ["Scene 1", "Scene 2", "Scene 3"]
        );
        assert_eq!(
            m.chapters[2].scenes[2].body,
            "C.\n\n### Deep\n\nD.\n\n```\n## code\n```\n"
        );
        assert_eq!(m.imported_words(), count_words(text));

        let m = super::parse(text, split(2, SceneSplit::Headings));
        assert_eq!(scene_titles(&m.chapters[2]), ["Scene 1", "Deep"]);
        assert_eq!(scene_titles(&m.chapters[3]), ["S1", "S2"]);
        assert_eq!(m.chapters[3].scenes[1].body, "F.\n");
        assert_eq!(m.imported_words(), count_words(text));
        assert_eq!(m.skipped_empty, 0);
    }

    #[test]
    fn detects_how_a_file_is_divided() {
        let by_breaks = split(0, SceneSplit::None);
        let by_level = |level| split(level, SceneSplit::Breaks);
        for (text, expected) in [
            ("Just text.", by_breaks),
            ("A\n\n---\n\nB", by_breaks),
            ("# One\n\nA\n\n---\n\n# Two\n\nB", by_breaks),
            ("# One\n\nA\n\n---\n\nB\n\n# Two\n\nC", by_level(1)),
            ("# Book\n\n## One\n\nA\n\n## Two\n\nB", by_level(2)),
            ("# Only\n\nA", by_level(1)),
        ] {
            assert_eq!(detect_split(text), expected, "{text:?}");
        }
    }

    #[test]
    fn orders_and_titles_files_by_name() {
        let mut names = vec!["Chapter 10", "chapter 9", "2 b", "10 a", "Chapter 1"];
        names.sort_by_cached_key(|n| name_order(n));
        assert_eq!(
            names,
            ["2 b", "10 a", "Chapter 1", "chapter 9", "Chapter 10"]
        );
        for (name, title) in [
            ("03 - The Inn", "The Inn"),
            ("3. The Inn", "The Inn"),
            ("03 The Inn", "The Inn"),
            ("3 Days", "3 Days"),
            ("1984", "1984"),
            ("2026-12-24", "2026-12-24"),
        ] {
            assert_eq!(title_from_name(name), title);
        }
    }

    #[test]
    fn imports_a_folder() {
        let base = std::env::temp_dir().join(format!("talcum-import-test-{}", new_id()));
        let source = base.join("Novel");
        for (file, text) in [
            ("10 - End.md", "The end."),
            (
                "01 - Start.md",
                "---\ntags: x\n---\n# The Start\n\nIt began.\n\n***\n\nThen.",
            ),
            ("Middle/2. Road.md", "Walking."),
            ("Middle/1. Inn.markdown", "Sleeping."),
            ("Middle/map.png", "png"),
            ("Part Two/Hills/a.md", "Up."),
            (".obsidian/x.md", "hidden"),
            ("Empty/pic.png", "png"),
        ] {
            let path = source.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let src = source.to_string_lossy().into_owned();
        let preview = preview_import(src.clone(), None).unwrap();
        assert_eq!(preview.title, "Novel");
        assert_eq!(preview.other_files, 2);
        assert!(preview.folder && preview.front_matter);

        let inside = source.join("new/project").to_string_lossy().into_owned();
        assert!(import_markdown(src.clone(), inside, String::new(), None).is_err());
        assert!(!source.join("new").exists());

        let target = base.join("project").to_string_lossy().into_owned();
        let by_breaks = Some(split(0, SceneSplit::Breaks));
        let root = import_markdown(src, target, String::new(), by_breaks).unwrap();
        let manifest = crate::load_manifest(Path::new(&root)).unwrap();
        let found: Vec<_> = manifest
            .chapters
            .iter()
            .map(|c| {
                let scenes: Vec<_> = c.scenes.iter().map(|s| s.title.as_str()).collect();
                (c.title.as_str(), scenes)
            })
            .collect();
        assert_eq!(
            found,
            [
                ("The Start", vec!["Scene 1", "Scene 2"]),
                ("End", vec!["Scene 1"]),
                ("Middle", vec!["Inn", "Road"]),
                ("Part Two", vec!["Scene 1"]),
                ("Hills", vec!["a"]),
            ]
        );
        // A project can't be imported, and a folder without text neither.
        assert!(
            preview_import(root, None)
                .err()
                .unwrap()
                .contains("open it")
        );
        let empty = source.join("Empty").to_string_lossy().into_owned();
        assert!(preview_import(empty, None).is_err());
        fs::remove_dir_all(base).unwrap();
    }

    /// Real import of a manuscript into a new folder (dev aid):
    /// `TALCUM_IMPORT_SAMPLE=file TALCUM_IMPORT_TARGET=dir cargo test import_sample -- --ignored`
    #[test]
    #[ignore]
    fn import_sample_manuscript() {
        let source = std::env::var("TALCUM_IMPORT_SAMPLE").expect("set TALCUM_IMPORT_SAMPLE");
        let target = std::env::var("TALCUM_IMPORT_TARGET").expect("set TALCUM_IMPORT_TARGET");
        println!(
            "{}",
            import_markdown(source, target, String::new(), None).unwrap()
        );
    }

    /// Dry run against a real manuscript, printing what would be imported:
    /// `TALCUM_IMPORT_SAMPLE=path cargo test sample -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn preview_sample_manuscript() {
        let path = std::env::var("TALCUM_IMPORT_SAMPLE").expect("set TALCUM_IMPORT_SAMPLE");
        let p = preview_import(path, None).unwrap();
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
