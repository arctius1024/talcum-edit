//! Compiles the manuscript into one file: markdown (written directly), DOCX
//! and EPUB (through Pandoc), or PDF (the DOCX converted by LibreOffice).
//!
//! Scenes are only ever read. Pandoc gets one temporary file per scene and
//! parses each on its own, so footnotes with the same label in different
//! scenes don't clash and an unclosed code block can't swallow the next scene.

use crate::links::LINK;
use crate::{
    CmdResult, MANIFEST_FILE, META_DIR, Manifest, SCENES_DIR, TRASH_DIR, count_words, docx, err,
    load_manifest, new_id, notes, scene_path, write_atomic,
};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, File};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// Longest a conversion may take before it is given up as stuck.
const TIMEOUT: Duration = Duration::from_secs(300);

/// What Talcum's markdown is to Pandoc. `raw_attribute` carries scene breaks
/// and the title page, which are written in the target format.
const PANDOC_FORMAT: &str = "commonmark+strikeout+pipe_tables+footnotes+raw_attribute";

/// Obsidian `%%comments%%` and HTML comments: the writer's own remarks.
static COMMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)%%.*?%%|<!--.*?-->").expect("valid regex"));
static EMBED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"!\[\[[^\[\]\r\n]*\]\]").expect("valid regex"));
static FOOTNOTE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[\^([^\[\]\s]+)\]").expect("valid regex"));

/// How to export, kept per project in the manifest. Values are free-form so
/// a newer or hand-edited manifest never fails to load.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ExportOptions {
    /// `docx`, `pdf`, `epub` or `markdown`.
    pub format: String,
    pub author: String,
    /// Address lines for the title page (DOCX and PDF).
    pub contact: String,
    pub title_page: bool,
    /// Markdown placed before the first chapter, e.g. a dedication.
    pub front_matter: String,
    /// Text shown between scenes; empty for a blank line.
    pub scene_break: String,
    /// Head scenes with their titles instead of separating them.
    pub scene_titles: bool,
    /// What a single line break in a paragraph becomes: `break`, `paragraph` or `join`.
    pub line_breaks: String,
    /// Curly quotes, dashes from `--` and `---`, and ellipses.
    pub smart_quotes: bool,
    /// `letter` or `a4` (DOCX and PDF).
    pub paper: String,
    /// Ids of the chapters and scenes to leave out.
    pub excluded: Vec<String>,
}

impl Default for ExportOptions {
    fn default() -> Self {
        ExportOptions {
            format: "docx".into(),
            author: String::new(),
            contact: String::new(),
            title_page: true,
            front_matter: String::new(),
            scene_break: "#".into(),
            scene_titles: false,
            line_breaks: "break".into(),
            smart_quotes: true,
            paper: "letter".into(),
            excluded: Vec::new(),
        }
    }
}

/// Which of the programs that exporting relies on are installed.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportTools {
    pandoc: bool,
    libreoffice: bool,
}

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    /// The file written.
    path: String,
    words: usize,
    /// Comments left out.
    comments: usize,
    /// Embedded files and web images left out.
    embeds: usize,
    /// What Pandoc warned about, e.g. missing images.
    warnings: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Format {
    Docx,
    Pdf,
    Epub,
    Markdown,
}

impl Format {
    fn parse(name: &str) -> CmdResult<Format> {
        Ok(match name {
            "docx" => Format::Docx,
            "pdf" => Format::Pdf,
            "epub" => Format::Epub,
            "markdown" => Format::Markdown,
            _ => return Err(format!("unknown export format: {name:?}")),
        })
    }

    fn extension(self) -> &'static str {
        match self {
            Format::Docx => "docx",
            Format::Pdf => "pdf",
            Format::Epub => "epub",
            Format::Markdown => "md",
        }
    }

    /// A block of `xml` (Word or HTML) for Pandoc to pass through.
    fn raw(self, xml: &str) -> String {
        let name = if self == Format::Epub {
            "html"
        } else {
            "openxml"
        };
        format!("```{{={name}}}\n{xml}\n```\n")
    }

    fn scene_break(self, text: &str) -> String {
        let text = text.lines().next().unwrap_or("").trim();
        match self {
            Format::Markdown if text.is_empty() => "&nbsp;\n".into(),
            // `* * *` is a break in markdown too; anything else is plain text.
            Format::Markdown if is_asterisks(text) => format!("{text}\n"),
            Format::Markdown => format!("{}\n", escape_markdown(text)),
            Format::Epub => {
                let text = if text.is_empty() { "\u{a0}" } else { text };
                self.raw(&format!(
                    r#"<p class="scene-break">{}</p>"#,
                    docx::escape(text)
                ))
            }
            Format::Docx | Format::Pdf => self.raw(&docx::paragraph("SceneBreak", text)),
        }
    }
}

fn is_asterisks(text: &str) -> bool {
    text.chars().all(|c| c == '*' || c == ' ') && text.matches('*').count() >= 3
}

/// Escapes a title so markdown shows it as it is.
fn escape_markdown(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let special = match c {
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '~' => true,
            // An entity, or the closing marks of a heading.
            '&' => chars.peek().is_some_and(|n| *n == '#' || n.is_alphabetic()),
            '#' => chars.peek().is_none(),
            _ => false,
        };
        if special {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn overlaps(range: &Range<usize>, others: &[Range<usize>]) -> bool {
    others
        .iter()
        .any(|o| range.start < o.end && o.start < range.end)
}

#[derive(Default)]
struct Scene {
    text: String,
    comments: usize,
    embeds: usize,
}

/// Turns a scene into what readers should see: links become their text;
/// comments and embedded files are dropped. `rule` replaces breaks typed in
/// the text (`***`), if given, so they look like the ones between scenes.
fn prepare(text: &str, line_breaks: &str, rule: Option<&str>) -> Scene {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut code = Vec::new();
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut scene = Scene::default();
    // Open blocks and inlines; a plain paragraph's own text is at depth 1.
    let mut depth = 0usize;
    let mut top_is_paragraph = false;
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_FOOTNOTES;
    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0 {
                    top_is_paragraph = matches!(tag, Tag::Paragraph);
                }
                depth += 1;
                match tag {
                    Tag::CodeBlock(_) => code.push(range),
                    // Exporting must not go online, so web images are left out.
                    Tag::Image { dest_url, .. } if rule.is_some() && dest_url.contains("://") => {
                        edits.push((range, String::new()));
                        scene.embeds += 1;
                    }
                    _ => {}
                }
            }
            Event::End(tag) => {
                debug_assert!(depth > 0, "unbalanced {tag:?}");
                depth -= 1;
                if depth == 0 && tag == TagEnd::Paragraph {
                    top_is_paragraph = false;
                }
            }
            Event::Code(_) => code.push(range),
            Event::Rule if depth == 0 => {
                if let Some(rule) = rule {
                    edits.push((range, format!("\n{rule}\n")));
                }
            }
            Event::SoftBreak if line_breaks == "paragraph" && depth == 1 && top_is_paragraph => {
                // Indentation would turn the new paragraph into code.
                let rest = &text[range.end..];
                let indent = rest.len() - rest.trim_start_matches([' ', '\t']).len();
                edits.push((range.start..range.end + indent, "\n\n".into()));
            }
            _ => {}
        }
    }
    let in_code = |r: &Range<usize>| code.iter().any(|c| c.contains(&r.start));
    let mut removed = Vec::new();
    for (regex, count) in [(&COMMENT, &mut scene.comments), (&EMBED, &mut scene.embeds)] {
        for m in regex.find_iter(text) {
            if !in_code(&m.range()) && !overlaps(&m.range(), &removed) {
                removed.push(m.range());
                *count += 1;
            }
        }
    }
    edits.retain(|(range, _)| !overlaps(range, &removed));
    for c in LINK.captures_iter(text) {
        let range = c.get(0).expect("whole match").range();
        if in_code(&range) || overlaps(&range, &removed) {
            continue;
        }
        let shown = match c.get(3) {
            Some(shown) => shown.as_str()[1..].to_owned(),
            None => format!("{}{}", &c[1], c.get(2).map_or("", |m| m.as_str())),
        };
        edits.push((range, shown));
    }
    edits.extend(removed.into_iter().map(|r| (r, String::new())));
    edits.sort_by_key(|(range, _)| range.start);

    let mut at = 0;
    for (range, new) in edits {
        if range.start < at {
            continue;
        }
        scene.text.push_str(&text[at..range.start]);
        scene.text.push_str(&new);
        at = range.end;
    }
    scene.text.push_str(&text[at..]);
    let start = scene.text.len() - scene.text.trim_start_matches(['\r', '\n']).len();
    scene.text = scene.text[start..].trim_end().to_owned();
    if !scene.text.is_empty() {
        scene.text.push('\n');
    }
    scene
}

/// Renames the footnotes of a scene whose labels earlier scenes have `used`.
fn unique_footnotes(text: &str, used: &mut HashSet<String>) -> String {
    let own: HashSet<String> = FOOTNOTE
        .captures_iter(text)
        .map(|c| c[1].to_lowercase())
        .collect();
    let mut taken: HashSet<String> = used.union(&own).cloned().collect();
    let mut renamed = std::collections::HashMap::new();
    let mut clashes: Vec<_> = own.intersection(used).cloned().collect();
    clashes.sort();
    for label in clashes {
        let new = (2..)
            .map(|n| format!("{label}-{n}"))
            .find(|l| !taken.contains(l))
            .expect("some number is free");
        taken.insert(new.clone());
        renamed.insert(label, new);
    }
    *used = taken;
    FOOTNOTE
        .replace_all(text, |c: &Captures| {
            match renamed.get(&c[1].to_lowercase()) {
                Some(new) => format!("[^{new}]"),
                None => c[0].to_owned(),
            }
        })
        .into_owned()
}

#[derive(Default)]
struct Compiled {
    /// Blocks of markdown in order, each to be parsed on its own.
    parts: Vec<String>,
    result: ExportResult,
}

/// Puts the chosen chapters and scenes together, without the title page.
fn compile(
    root: &Path,
    manifest: &Manifest,
    options: &ExportOptions,
    format: Format,
) -> CmdResult<Compiled> {
    let excluded: HashSet<&str> = options.excluded.iter().map(String::as_str).collect();
    let rule = format.scene_break(&options.scene_break);
    // Breaks typed in a scene are already markdown.
    let typed_rule = (format != Format::Markdown).then_some(rule.as_str());
    let mut compiled = Compiled::default();
    let mut footnotes = HashSet::new();
    let mut add = |text: &str, compiled: &mut Compiled| {
        // Counted without the breaks, which are markup.
        let words = count_words(&prepare(text, &options.line_breaks, None).text);
        let scene = prepare(text, &options.line_breaks, typed_rule);
        compiled.result.comments += scene.comments;
        compiled.result.embeds += scene.embeds;
        compiled.result.words += words;
        match format {
            Format::Markdown => unique_footnotes(&scene.text, &mut footnotes),
            _ => scene.text,
        }
    };

    let front = add(&options.front_matter, &mut compiled);
    if !front.is_empty() {
        compiled.result.words = 0; // not part of the manuscript's length
        compiled.parts.push(front);
    }
    let mut chapters = 0;
    for chapter in &manifest.chapters {
        let scenes: Vec<_> = chapter
            .scenes
            .iter()
            .filter(|s| !excluded.contains(s.id.as_str()))
            .collect();
        if excluded.contains(chapter.id.as_str())
            || (scenes.is_empty() && !chapter.scenes.is_empty())
        {
            continue;
        }
        chapters += 1;
        compiled
            .parts
            .push(format!("# {}\n", escape_markdown(&chapter.title)));
        let mut first = true;
        for scene in scenes {
            let text = fs::read_to_string(scene_path(root, &scene.file)?)
                .map_err(|e| format!("“{} / {}”: {e}", chapter.title, scene.title))?;
            let text = add(&text, &mut compiled);
            if text.is_empty() {
                continue;
            }
            if options.scene_titles {
                compiled
                    .parts
                    .push(format!("## {}\n", escape_markdown(&scene.title)));
            } else if !first {
                compiled.parts.push(rule.clone());
            }
            first = false;
            compiled.parts.push(text);
        }
    }
    if chapters == 0 {
        return Err("No chapters are selected, so there is nothing to export.".into());
    }
    Ok(compiled)
}

fn find_program(names: &[&str]) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
    // Apps started from the Finder or Dock don't get the shell's PATH.
    if cfg!(target_os = "macos") {
        dirs.extend(
            [
                "/opt/homebrew/bin",
                "/usr/local/bin",
                "/opt/local/bin",
                "/Applications/LibreOffice.app/Contents/MacOS",
            ]
            .map(PathBuf::from),
        );
    }
    // Their installers don't all add themselves to the PATH, and Talcum only sees it as
    // it was when Talcum started.
    if cfg!(windows) {
        for (var, dir) in [
            ("ProgramFiles", r"LibreOffice\program"),
            ("ProgramFiles", "Pandoc"),
            ("LOCALAPPDATA", "Pandoc"),
            ("LOCALAPPDATA", r"Microsoft\WinGet\Links"),
        ] {
            dirs.extend(std::env::var_os(var).map(|base| Path::new(&base).join(dir)));
        }
    }
    names.iter().find_map(|name| {
        dirs.iter()
            .map(|dir| dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX)))
            .find(|p| p.is_file())
    })
}

fn pandoc() -> Option<PathBuf> {
    find_program(&["pandoc"])
}

fn libreoffice() -> Option<PathBuf> {
    find_program(&["soffice", "libreoffice"])
}

/// A private temporary folder, removed when dropped.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> CmdResult<TempDir> {
        let path = std::env::temp_dir().join(format!("talcum-export-{}", new_id()));
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&path).map_err(err)?;
        Ok(TempDir(path))
    }

    fn write(&self, name: &str, contents: &[u8]) -> CmdResult<()> {
        fs::write(self.0.join(name), contents).map_err(err)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Runs a converter in `dir`, returning what it printed as warnings.
fn run(command: &mut Command, name: &str, dir: &TempDir) -> CmdResult<Vec<String>> {
    // A file rather than a pipe, which could fill up and block.
    let log = dir.0.join("log.txt");
    let mut child = crate::desktop::system_program(command)
        .current_dir(&dir.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(File::create(&log).map_err(err)?)
        .spawn()
        .map_err(|e| format!("Could not run {name}: {e}"))?;
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(err)? {
            break status;
        }
        if started.elapsed() > TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{name} took too long and was stopped."));
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let output = fs::read(&log).map_err(err)?;
    let output = String::from_utf8_lossy(&output);
    if !status.success() {
        return Err(format!("{name} failed: {}", output.trim()));
    }
    Ok(output
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect())
}

/// Converts the compiled parts with Pandoc, returning the file's contents.
fn convert(
    root: &Path,
    manifest: &Manifest,
    options: &ExportOptions,
    format: Format,
    compiled: &mut Compiled,
) -> CmdResult<Vec<u8>> {
    let pandoc = pandoc().ok_or("Pandoc is not installed; it is needed for this format.")?;
    let dir = TempDir::new()?;
    let title = manifest.title.trim();
    let author = options.author.trim();
    let mut from = PANDOC_FORMAT.to_owned();
    if options.smart_quotes {
        from += "+smart";
    }
    if options.line_breaks != "join" {
        from += "+hard_line_breaks";
    }

    let mut command = Command::new(pandoc);
    command.args(["--file-scope", "--from", &from]);
    // Pictures are found beside the scenes or from the project folder.
    if let Ok(paths) = std::env::join_paths([root.join(SCENES_DIR), root.to_path_buf()]) {
        let mut arg = OsString::from("--resource-path=");
        arg.push(paths);
        command.arg(arg);
    }
    let language = manifest.settings.language.replace('_', "-");
    if !language.is_empty() {
        command.arg(format!("--metadata=lang:{language}"));
    }
    let output = if format == Format::Epub {
        dir.write("epub.css", include_bytes!("../assets/epub.css"))?;
        command.args(["--to", "epub3", "--css", "epub.css"]);
        command.arg(format!("--metadata=title:{title}"));
        if !author.is_empty() {
            command.arg(format!("--metadata=author:{author}"));
        }
        if !options.title_page {
            command.arg("--epub-title-page=false");
        }
        "out.epub"
    } else {
        let a4 = options.paper == "a4";
        let reference = docx::reference(title, author, a4, options.title_page)?;
        dir.write("reference.docx", &reference)?;
        command.args(["--to", "docx", "--reference-doc", "reference.docx"]);
        if options.title_page {
            // Chapters start a new page themselves; other text doesn't.
            let front = compiled.parts.first().is_some_and(|p| !p.starts_with("# "));
            let page = docx::title_page(title, author, &options.contact, front);
            compiled.parts.insert(0, format.raw(&page));
        }
        "out.docx"
    };
    command.args(["--output", output]);
    for (i, part) in compiled.parts.iter().enumerate() {
        let name = format!("{i:05}.md");
        dir.write(&name, part.as_bytes())?;
        command.arg(name);
    }
    compiled.result.warnings = run(&mut command, "Pandoc", &dir)?;
    let contents = fs::read(dir.0.join(output)).map_err(err)?;
    if format == Format::Epub {
        return Ok(contents);
    }
    let contents = docx::set_properties(&contents, title, author)?;
    if format == Format::Docx {
        return Ok(contents);
    }

    let office = libreoffice().ok_or("LibreOffice is not installed; it is needed for PDF.")?;
    dir.write("out.docx", &contents)?;
    // Its own profile: with the usual one it would hand over to an open LibreOffice.
    let profile = tauri::Url::from_directory_path(dir.0.join("profile"))
        .map_err(|()| "The temporary folder can't be used.")?;
    run(
        Command::new(office)
            .arg(format!("-env:UserInstallation={profile}"))
            .args(["--headless", "--convert-to", "pdf", "out.docx"]),
        "LibreOffice",
        &dir,
    )?;
    // It reports success even when it could not convert.
    fs::read(dir.0.join("out.pdf")).map_err(|_| "LibreOffice did not produce a PDF.".into())
}

fn markdown(manifest: &Manifest, options: &ExportOptions, parts: &[String]) -> String {
    let body = parts.join("\n");
    if !options.title_page {
        return body;
    }
    // A JSON string is also a YAML one.
    let quote = |s: &str| serde_json::Value::from(s.trim()).to_string();
    let mut head = format!("---\ntitle: {}\n", quote(&manifest.title));
    if !options.author.trim().is_empty() {
        head += &format!("author: {}\n", quote(&options.author));
    }
    format!("{head}---\n\n{body}")
}

/// Checks where to write, adding the extension if it is missing.
fn target_path(root: &Path, target: &str, format: Format) -> CmdResult<PathBuf> {
    let mut target = PathBuf::from(target);
    let has_extension = target
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(format.extension()));
    if !has_extension {
        let mut name = target.file_name().ok_or("bad path")?.to_os_string();
        name.push(format!(".{}", format.extension()));
        target.set_file_name(name);
        // The file dialog only asked about the name without it.
        if target.exists() {
            return Err(format!("{} already exists.", target.display()));
        }
    }
    let parent = target.parent().ok_or("bad path")?;
    let parent = fs::canonicalize(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let root = fs::canonicalize(root).map_err(err)?;
    let managed = [SCENES_DIR, notes::NOTES_DIR, TRASH_DIR, META_DIR];
    if managed.iter().any(|dir| parent.starts_with(root.join(dir)))
        || (parent == root && target.file_name().is_some_and(|n| n == MANIFEST_FILE))
    {
        return Err("Choose a place outside the project's own folders.".into());
    }
    Ok(target)
}

fn export(root: &Path, options: &ExportOptions, target: &str) -> CmdResult<ExportResult> {
    let format = Format::parse(&options.format)?;
    let target = target_path(root, target, format)?;
    let manifest = load_manifest(root)?;
    let mut compiled = compile(root, &manifest, options, format)?;
    let contents = if format == Format::Markdown {
        markdown(&manifest, options, &compiled.parts).into_bytes()
    } else {
        convert(root, &manifest, options, format, &mut compiled)?
    };
    write_atomic(&target, &contents)?;
    compiled.result.path = target.to_string_lossy().into_owned();
    Ok(compiled.result)
}

/// Compiles the saved manuscript into the file `target`, replacing it.
#[tauri::command(async)]
pub fn export_project(
    root: String,
    options: ExportOptions,
    target: String,
) -> CmdResult<ExportResult> {
    export(Path::new(&root), &options, &target)
}

/// Looks for the programs needed by some export formats.
#[tauri::command(async)]
pub fn export_tools() -> ExportTools {
    ExportTools {
        pandoc: pandoc().is_some(),
        libreoffice: libreoffice().is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Chapter, create_scene_file, write_manifest};
    use std::io::Read;

    /// A project with the given chapters: title and scene texts.
    fn project(chapters: &[(&str, &[&str])]) -> (PathBuf, Manifest) {
        let base = std::env::temp_dir().join(format!("talcum-export-test-{}", new_id()));
        let root = base.join("The Störm & Co");
        crate::open_project(root.to_string_lossy().into_owned()).unwrap();
        let mut manifest = load_manifest(&root).unwrap();
        manifest.title = "The *Storm* & Co".into();
        manifest.chapters = chapters
            .iter()
            .map(|(title, scenes)| Chapter {
                id: new_id(),
                title: title.to_string(),
                scenes: scenes
                    .iter()
                    .enumerate()
                    .map(|(i, text)| {
                        let scene = create_scene_file(&root, &format!("Scene {}", i + 1)).unwrap();
                        fs::write(scene_path(&root, &scene.file).unwrap(), text).unwrap();
                        scene
                    })
                    .collect(),
            })
            .collect();
        write_manifest(&root, &manifest).unwrap();
        (root, manifest)
    }

    fn clean_up(root: &Path) {
        fs::remove_dir_all(root.parent().unwrap()).unwrap();
    }

    fn options(format: &str) -> ExportOptions {
        ExportOptions {
            format: format.into(),
            ..Default::default()
        }
    }

    fn export_to(root: &Path, options: &ExportOptions, name: &str) -> (Vec<u8>, ExportResult) {
        let target = root.parent().unwrap().join(name);
        let result = export(root, options, &target.to_string_lossy()).unwrap();
        (fs::read(target).unwrap(), result)
    }

    /// An entry of a zip file (DOCX, EPUB).
    fn unzip(bytes: &[u8], name: &str) -> String {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut text = String::new();
        zip.by_name(name)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        text
    }

    #[test]
    fn prepares_scenes_for_readers() {
        let p = |text| prepare(text, "break", Some("BREAK")).text;
        assert_eq!(
            p("[[Mara]] met [[Characters/Bo|him]] at [[Inn#Bar]].\n"),
            "Mara met him at Inn#Bar.\n"
        );
        assert_eq!(p("`[[Mara]]` %%`fix`%%x\n"), "`[[Mara]]` x\n");
        assert_eq!(p("A\n\n***\n\nB"), "A\n\n\nBREAK\n\nB\n");
        assert_eq!(p("```\n***\n%%a%%\n```"), "```\n***\n%%a%%\n```\n");
        assert_eq!(p("%%a\n\n***\n\n[[b]]%%\n\nC"), "C\n");
        assert_eq!(p("100%% sure"), "100%% sure\n", "an unpaired mark stays");

        let scene = prepare(
            "A <!-- x --> %%y%% ![[map.png]] ![m](https://example.com/m.png)",
            "break",
            Some(""),
        );
        assert_eq!((scene.comments, scene.embeds), (2, 2));
        assert_eq!(scene.text, "A\n");
    }

    #[test]
    fn single_line_breaks_can_become_paragraphs() {
        let text = "One\n    two\n*three\nfour*\n\n> a\n> b\n\n- c\n  d\n";
        assert_eq!(
            prepare(text, "paragraph", None).text,
            "One\n\ntwo\n\n*three\nfour*\n\n> a\n> b\n\n- c\n  d\n",
            "only between whole lines of plain paragraphs"
        );
        assert_eq!(prepare(text, "break", None).text, text);
    }

    #[test]
    fn compiles_markdown_with_chosen_scenes() {
        let (root, manifest) = project(&[
            (
                "One_1",
                &[
                    "First.[^a]\n\n[^a]: Note.\n",
                    "",
                    "Second.[^a]\n\n[^a]: Other.\n",
                ],
            ),
            ("Arc 2", &[""]),
            ("Left out", &["Hidden words."]),
            ("Two", &["Third.", "Unwanted."]),
        ]);
        let mut options = options("markdown");
        options.author = "Ann \"A\" Bee".into();
        options.front_matter = "For Bo.".into();
        options.excluded = vec![
            manifest.chapters[2].id.clone(),
            manifest.chapters[3].scenes[1].id.clone(),
        ];
        let (bytes, result) = export_to(&root, &options, "out.md");
        assert_eq!(
            String::from_utf8(bytes).unwrap(),
            "---\ntitle: \"The *Storm* & Co\"\nauthor: \"Ann \\\"A\\\" Bee\"\n---\n\nFor Bo.\n\n\
             # One\\_1\n\nFirst.[^a]\n\n[^a]: Note.\n\n\\#\n\nSecond.[^a-2]\n\n[^a-2]: Other.\n\n\
             # Arc 2\n\n# Two\n\nThird.\n"
        );
        assert_eq!(result.words, 7);

        options.scene_titles = true;
        options.title_page = false;
        options.front_matter.clear();
        let (bytes, _) = export_to(&root, &options, "out.md");
        assert!(bytes.starts_with(b"# One\\_1\n\n## Scene 1\n\nFirst."));

        options.excluded = manifest.chapters.iter().map(|c| c.id.clone()).collect();
        let target = root.parent().unwrap().join("none.md");
        assert!(export(&root, &options, &target.to_string_lossy()).is_err());
        assert!(!target.exists());
        clean_up(&root);
    }

    #[test]
    fn exported_markdown_can_be_imported_again() {
        let (root, _) = project(&[
            ("One", &["First.\n", "Second.\n"]),
            ("Arc_2", &[""]),
            ("Two", &["Third.\n"]),
        ]);
        export_to(&root, &options("markdown"), "out.md");
        let base = root.parent().unwrap();
        let path = |name: &str| base.join(name).to_string_lossy().into_owned();
        let copy =
            crate::import::import_markdown(path("out.md"), path("copy"), String::new(), None)
                .unwrap();
        let manifest = load_manifest(Path::new(&copy)).unwrap();
        assert_eq!(manifest.title, "The *Storm* & Co");
        let chapters: Vec<_> = manifest
            .chapters
            .iter()
            .map(|c| {
                let read = |s: &crate::Scene| {
                    fs::read_to_string(scene_path(Path::new(&copy), &s.file).unwrap()).unwrap()
                };
                (
                    c.title.as_str(),
                    c.scenes.iter().map(read).collect::<Vec<_>>().concat(),
                )
            })
            .collect();
        assert_eq!(
            chapters,
            [
                ("One", "First.\nSecond.\n".to_owned()),
                ("Arc_2", String::new()),
                ("Two", "Third.\n".to_owned()),
            ]
        );
        assert_eq!(manifest.chapters[0].scenes.len(), 2);
        clean_up(&root);
    }

    #[test]
    fn a_missing_scene_stops_the_export() {
        let (root, manifest) = project(&[("One", &["First."])]);
        fs::remove_file(
            root.join(SCENES_DIR)
                .join(&manifest.chapters[0].scenes[0].file),
        )
        .unwrap();
        let target = root.parent().unwrap().join("out.md");
        fs::write(&target, "previous export").unwrap();
        let error = export(&root, &options("markdown"), &target.to_string_lossy()).unwrap_err();
        assert!(error.contains("One / Scene 1"), "{error}");
        assert_eq!(fs::read_to_string(&target).unwrap(), "previous export");
        clean_up(&root);
    }

    #[test]
    fn never_writes_over_the_project() {
        let (root, manifest) = project(&[("One", &["First."])]);
        let file = root
            .join(SCENES_DIR)
            .join(&manifest.chapters[0].scenes[0].file);
        for target in [file.clone(), root.join(META_DIR).join("x.md")] {
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            assert!(export(&root, &options("markdown"), &target.to_string_lossy()).is_err());
        }
        assert_eq!(fs::read_to_string(file).unwrap(), "First.");

        // A missing extension is added, but not over an existing file.
        let bare = root.join("out").to_string_lossy().into_owned();
        let result = export(&root, &options("markdown"), &bare).unwrap();
        assert!(result.path.ends_with("out.md"));
        assert!(
            export(&root, &options("markdown"), &bare)
                .unwrap_err()
                .contains("already exists")
        );
        clean_up(&root);
    }

    #[test]
    fn sets_document_properties() {
        let bytes = docx::reference("T", "", false, true).unwrap();
        assert!(unzip(&bytes, "word/header1.xml").contains(">T / <"));
        // Other entries survive; a document without properties is left alone.
        let bytes = docx::set_properties(&bytes, "A & B", "Ann").unwrap();
        assert!(unzip(&bytes, "word/styles.xml").contains("Scene Break"));
    }

    /// Needs Pandoc, so passes without testing anything where it isn't installed.
    #[test]
    fn exports_docx_and_epub() {
        if pandoc().is_none() {
            eprintln!("skipped: Pandoc is not installed");
            return;
        }
        let (root, _) = project(&[
            (
                "One",
                &[
                    "\"Go,\" said [[Mara|she]].[^1]\n\n***\n\nIt.\n\n[^1]: N1.",
                    "Next.[^1]\n\n[^1]: N2.",
                ],
            ),
            ("Two", &["End."]),
        ]);
        let mut options = options("docx");
        options.author = "Ann Bee".into();
        options.contact = "1 Road\nTown".into();
        options.front_matter = "For Bo.".into();
        let (bytes, result) = export_to(&root, &options, "out.docx");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        let document = unzip(&bytes, "word/document.xml");
        for expected in [
            "1 Road",
            "The *Storm* &amp; Co",
            "by Ann Bee",
            "For Bo.",
            "“Go,”",
            "<w:titlePg",
            "w:headerReference",
        ] {
            assert!(document.contains(expected), "{expected} in {document}");
        }
        assert_eq!(document.matches(r#"w:val="SceneBreak""#).count(), 2);
        assert_eq!(document.matches(r#"w:val="Heading1""#).count(), 2);
        let notes = unzip(&bytes, "word/footnotes.xml");
        assert!(notes.contains("N1.") && notes.contains("N2."));
        let core = unzip(&bytes, "docProps/core.xml");
        assert_eq!(core.matches("<dc:title>").count(), 1);
        assert!(
            core.contains("<dc:title>The *Storm* &amp; Co</dc:title>"),
            "{core}"
        );
        assert!(core.contains("<dc:creator>Ann Bee</dc:creator>"));

        options.format = "epub".into();
        let (bytes, result) = export_to(&root, &options, "out.epub");
        assert!(result.warnings.is_empty(), "{:?}", result.warnings);
        let package = unzip(&bytes, "EPUB/content.opf");
        assert!(package.contains("The *Storm* &amp; Co") && package.contains("Ann Bee"));
        let nav = unzip(&bytes, "EPUB/nav.xhtml");
        assert!(
            nav.contains(">One</a>") && nav.contains(">Two</a>"),
            "{nav}"
        );
        clean_up(&root);
    }

    /// Needs Pandoc and LibreOffice, so passes without testing anything without them.
    #[test]
    fn exports_pdf() {
        if pandoc().is_none() || libreoffice().is_none() {
            eprintln!("skipped: Pandoc or LibreOffice is not installed");
            return;
        }
        let (root, _) = project(&[("One", &["Text."])]);
        let (bytes, _) = export_to(&root, &options("pdf"), "out.pdf");
        assert!(bytes.starts_with(b"%PDF"));
        clean_up(&root);
    }

    /// Dev aid: `TALCUM_EXPORT_PROJECT=dir TALCUM_EXPORT_TARGET=file.pdf cargo test export_sample -- --ignored`
    #[test]
    #[ignore]
    fn export_sample() {
        let root = std::env::var("TALCUM_EXPORT_PROJECT").expect("set TALCUM_EXPORT_PROJECT");
        let target = std::env::var("TALCUM_EXPORT_TARGET").expect("set TALCUM_EXPORT_TARGET");
        let mut options = load_manifest(Path::new(&root)).unwrap().export;
        options.format = target.rsplit('.').next().unwrap().replace("md", "markdown");
        println!("{:?}", export(Path::new(&root), &options, &target).unwrap());
    }
}
