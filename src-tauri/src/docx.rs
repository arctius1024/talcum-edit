//! Standard manuscript format for Word files: 12 pt Times, double spaced,
//! 1 inch margins, and a running header with the author, title and page.
//!
//! Pandoc takes styles, page setup and headers from a "reference" document,
//! which is generated here for each export as the header names the book.

use crate::{CmdResult, err};
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const DECLARATION: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const CORE: &str = "docProps/core.xml";

/// Page margin in twentieths of a point (1 inch).
const MARGIN: u32 = 1440;

/// Width and height in twentieths of a point.
fn page_size(a4: bool) -> (u32, u32) {
    if a4 { (11906, 16838) } else { (12240, 15840) }
}

/// Escapes text for XML or HTML, dropping control characters XML can't hold.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c if c.is_control() && c != '\t' && c != '\n' => {}
            c => out.push(c),
        }
    }
    out
}

fn run(text: &str) -> String {
    format!(
        r#"<w:r><w:t xml:space="preserve">{}</w:t></w:r>"#,
        escape(text)
    )
}

/// A paragraph in one of the styles of `manuscript-styles.xml`.
pub fn paragraph(style: &str, text: &str) -> String {
    format!(
        r#"<w:p><w:pPr><w:pStyle w:val="{style}"/></w:pPr>{}</w:p>"#,
        run(text)
    )
}

/// The title page: contact details top left, then the title and author
/// centred. `page_break` ends the page, for text that doesn't start a new one
/// itself.
pub fn title_page(title: &str, author: &str, contact: &str, page_break: bool) -> String {
    let mut xml = String::new();
    for line in contact.trim().lines() {
        xml += &paragraph("Contact", line.trim());
    }
    xml += &paragraph("Title", title);
    if !author.is_empty() {
        xml += &paragraph("Author", &format!("by {author}"));
    }
    if page_break {
        xml += r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#;
    }
    xml
}

/// Builds the reference document.
pub fn reference(title: &str, author: &str, a4: bool, title_page: bool) -> CmdResult<Vec<u8>> {
    let (width, height) = page_size(a4);
    let surname = author.split_whitespace().last().unwrap_or("");
    let running: String = [surname, &title.to_uppercase()]
        .iter()
        .filter(|s| !s.is_empty())
        .map(|s| format!("{s} / "))
        .collect();
    // A different (and missing, so empty) first header keeps the title page clean.
    let first = if title_page { "<w:titlePg/>" } else { "" };
    let office = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let package = "http://schemas.openxmlformats.org/package/2006";
    let word = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let files = [
        (
            "[Content_Types].xml",
            format!(
                r#"<Types xmlns="{package}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{word}.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="{word}.styles+xml"/><Override PartName="/word/header1.xml" ContentType="{word}.header+xml"/></Types>"#
            ),
        ),
        (
            "_rels/.rels",
            format!(
                r#"<Relationships xmlns="{package}/relationships"><Relationship Id="rId1" Type="{office}/officeDocument" Target="word/document.xml"/></Relationships>"#
            ),
        ),
        (
            "word/_rels/document.xml.rels",
            format!(
                r#"<Relationships xmlns="{package}/relationships"><Relationship Id="rId1" Type="{office}/styles" Target="styles.xml"/><Relationship Id="rId20" Type="{office}/header" Target="header1.xml"/></Relationships>"#
            ),
        ),
        (
            "word/document.xml",
            format!(
                r#"<w:document {NS}><w:body><w:p/><w:sectPr><w:headerReference w:type="default" r:id="rId20"/><w:pgSz w:w="{width}" w:h="{height}"/><w:pgMar w:top="{MARGIN}" w:right="{MARGIN}" w:bottom="{MARGIN}" w:left="{MARGIN}" w:header="720" w:footer="720" w:gutter="0"/>{first}</w:sectPr></w:body></w:document>"#
            ),
        ),
        (
            "word/header1.xml",
            format!(
                r#"<w:hdr {NS}><w:p><w:pPr><w:pStyle w:val="Header"/></w:pPr>{}<w:fldSimple w:instr=" PAGE "><w:r><w:t>1</w:t></w:r></w:fldSimple></w:p></w:hdr>"#,
                run(&running)
            ),
        ),
    ];
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    for (name, xml) in files {
        zip.start_file(name, options).map_err(err)?;
        zip.write_all(DECLARATION.as_bytes()).map_err(err)?;
        zip.write_all(xml.as_bytes()).map_err(err)?;
    }
    zip.start_file("word/styles.xml", options).map_err(err)?;
    zip.write_all(include_bytes!("../assets/manuscript-styles.xml"))
        .map_err(err)?;
    Ok(zip.finish().map_err(err)?.into_inner())
}

/// Sets the document properties. Pandoc would do so given the title as
/// metadata, but then also prints its own title above the text.
pub fn set_properties(docx: &[u8], title: &str, author: &str) -> CmdResult<Vec<u8>> {
    let mut archive = ZipArchive::new(Cursor::new(docx)).map_err(err)?;
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(err)?;
        if entry.name().map_err(err)? != CORE {
            zip.raw_copy_file(entry).map_err(err)?;
            continue;
        }
        let mut xml = String::new();
        entry.read_to_string(&mut xml).map_err(err)?;
        for (tag, value) in [("dc:title", title), ("dc:creator", author)] {
            let element = format!("<{tag}>{}</{tag}>", escape(value));
            for empty in [
                format!("<{tag}></{tag}>"),
                format!("<{tag} />"),
                format!("<{tag}/>"),
            ] {
                xml = xml.replace(&empty, "");
            }
            xml = xml.replace(
                "</cp:coreProperties>",
                &format!("{element}</cp:coreProperties>"),
            );
        }
        zip.start_file(CORE, SimpleFileOptions::default())
            .map_err(err)?;
        zip.write_all(xml.as_bytes()).map_err(err)?;
    }
    Ok(zip.finish().map_err(err)?.into_inner())
}
