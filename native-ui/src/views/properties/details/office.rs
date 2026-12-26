//! Documents of Office and LibreOffice, which are ZIP archives with XML files.
use super::Rows;
use crate::{
    platform::process,
    views::{columns::show_time, facts::line, look::Column},
};
use roxmltree::{Document, Node};
use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::Path,
};
use zip::ZipArchive;

/// For everything read from the file. A list of millions of names would
/// otherwise fill the memory.
const MAX_READ: u64 = 8 * 1024 * 1024;
/// For one unpacked part, which has some hundred bytes. Declarations of
/// namespaces can take thousands of times more memory than text.
const MAX_PART: u64 = 64 * 1024;
/// The list of names reserves memory for as many as the file could have.
const MAX_FILE: u64 = 128 * 1024 * 1024;

struct Limited<'a> {
    file: &'a File,
    left: u64,
}

impl Read for Limited<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if process::load_canceled() || self.left == 0 {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        let read = self.file.take(self.left).read(buffer)?;
        self.left -= read as u64;
        Ok(read)
    }
}

impl Seek for Limited<'_> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.file.seek(to)
    }
}

type Archive<'a> = ZipArchive<BufReader<Limited<'a>>>;

/// The start of some documents only shows that they are ZIP archives.
pub(super) fn possible(path: &Path, mime: &str) -> bool {
    const NAMES: [&str; 19] = [
        "docx", "docm", "dotx", "dotm", "xlsx", "xlsm", "xltx", "xltm", "pptx", "pptm", "potx",
        "potm", "ppsx", "odt", "ods", "odp", "ott", "ots", "otp",
    ];
    let named = || {
        let extension = path.extension().and_then(|extension| extension.to_str());
        extension.is_some_and(|e| NAMES.iter().any(|name| name.eq_ignore_ascii_case(e)))
    };
    mime.starts_with("application/vnd.openxmlformats-officedocument.")
        || mime.starts_with("application/vnd.oasis.opendocument.")
        || mime == "application/zip" && named()
}

/// None if nothing is known, so that the file can show its other sides.
pub(super) fn read(file: &File, rows: &mut Rows) -> Option<()> {
    if file.metadata().ok()?.len() > MAX_FILE {
        return None;
    }
    let left = MAX_READ;
    let mut archive = ZipArchive::new(BufReader::new(Limited { file, left })).ok()?;
    let before = (rows.section, rows.rows.len());
    rows.section = "Document";
    if let Some(meta) = part(&mut archive, "meta.xml") {
        let kind = part(&mut archive, "mimetype").unwrap_or_default();
        open_document(&meta, &kind, rows);
    } else {
        let core = part(&mut archive, "docProps/core.xml");
        let app = part(&mut archive, "docProps/app.xml");
        office(core.as_deref(), app.as_deref(), rows);
        for (title, folder) in [("Sheets", "xl/worksheets/"), ("Slides", "ppt/slides/")] {
            let count = count(&archive, folder);
            rows.add(title, (count > 0).then(|| count.to_string()));
        }
    }
    if rows.rows.len() == before.1 {
        rows.section = before.0;
        return None;
    }
    Some(())
}

fn part(archive: &mut Archive, name: &str) -> Option<String> {
    let mut text = String::new();
    let part = archive.by_name(name).ok()?;
    part.take(MAX_PART + 1).read_to_string(&mut text).ok()?;
    (text.len() as u64 <= MAX_PART).then_some(text)
}

/// The XML files directly in a folder.
fn count(archive: &Archive, folder: &str) -> usize {
    let names = archive.file_names_raw();
    names
        .filter_map(|name| name.strip_prefix(folder.as_bytes()))
        .filter(|name| name.ends_with(b".xml") && !name.contains(&b'/'))
        .count()
}

/// Without definitions of entities, which could grow without end.
fn parse(xml: &str) -> Option<Document<'_>> {
    Document::parse(xml.trim_start_matches('\u{feff}')).ok()
}

fn elements<'a>(xml: &'a Document, name: &'a str) -> impl Iterator<Item = Node<'a, 'a>> {
    xml.descendants()
        .filter(move |node| node.is_element() && node.tag_name().name() == name)
}

fn text(xml: Option<&Document>, name: &str) -> Option<String> {
    line(elements(xml?, name).next()?.text()?)
}

fn number(text: &str) -> Option<String> {
    let number: u64 = text.trim().parse().ok()?;
    (number > 0).then(|| number.to_string())
}

/// With a zone, or on the clock of the author.
fn time(text: &str) -> Option<String> {
    if let Ok(time) = text.parse::<jiff::Timestamp>() {
        return Some(show_time(time.into()));
    }
    let time: jiff::civil::DateTime = text.parse().ok()?;
    Some(time.strftime("%Y-%m-%d %H:%M").to_string())
}

fn office(core: Option<&str>, app: Option<&str>, rows: &mut Rows) {
    let (core, app) = (core.and_then(parse), app.and_then(parse));
    let core = |name| text(core.as_ref(), name);
    let app = |name| text(app.as_ref(), name);
    rows.add(Column::Title.title(), core("title"));
    rows.add(Column::Author.title(), core("creator"));
    rows.add("Last modified by", core("lastModifiedBy"));
    rows.add("Subject", core("subject"));
    rows.add("Keywords", core("keywords"));
    rows.add("Description", core("description"));
    rows.add("Created with", app("Application"));
    let created = core("created").and_then(|text| time(&text));
    rows.add("Document created", created);
    let modified = core("modified").and_then(|text| time(&text));
    rows.add("Document modified", modified);
    let pages = app("Pages").and_then(|text| number(&text));
    rows.add(Column::PageCount.title(), pages);
    let words = app("Words").and_then(|text| number(&text));
    rows.add(Column::WordCount.title(), words);
}

fn open_document(meta: &str, kind: &str, rows: &mut Rows) {
    let Some(meta) = parse(meta) else {
        return;
    };
    let field = |name| text(Some(&meta), name);
    rows.add(Column::Title.title(), field("title"));
    rows.add(Column::Author.title(), field("initial-creator"));
    // The format gives this name to whoever saved the document last.
    rows.add("Last modified by", field("creator"));
    rows.add("Subject", field("subject"));
    let words: Vec<_> = elements(&meta, "keyword")
        .filter_map(|word| word.text())
        .take(100)
        .collect();
    rows.add("Keywords", line(&words.join(", ")));
    rows.add("Description", field("description"));
    rows.add("Created with", field("generator"));
    let created = field("creation-date").and_then(|text| time(&text));
    rows.add("Document created", created);
    let modified = field("date").and_then(|text| time(&text));
    rows.add("Document modified", modified);
    let counts = elements(&meta, "document-statistic").next();
    let count = |name| {
        let mut counts = counts?.attributes();
        number(counts.find(|count| count.name() == name)?.value())
    };
    rows.add(Column::PageCount.title(), count("page-count"));
    rows.add(Column::WordCount.title(), count("word-count"));
    // A text counts its tables here.
    let sheets = kind.contains("spreadsheet").then(|| count("table-count"));
    rows.add("Sheets", sheets.flatten());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, io::Write};
    use zip::{ZipWriter, write::SimpleFileOptions};

    const CORE: &str = r#"<?xml version="1.0"?>
<cp:coreProperties xmlns:cp="c" xmlns:dc="d" xmlns:dcterms="t">
<dc:title>A plan</dc:title><dc:creator>Ada</dc:creator><cp:lastModifiedBy>Eve</cp:lastModifiedBy>
<cp:keywords></cp:keywords><dcterms:created>2025-07-09T16:30:05Z</dcterms:created>
</cp:coreProperties>"#;

    fn shown(name: &str, parts: &[(&str, &str)]) -> Vec<(&'static str, String)> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        for (name, text) in parts {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let rows = super::super::read(&path);
        fs::remove_file(path).unwrap();
        let rows = rows.into_iter().filter(|row| row.section == "Document");
        rows.map(|row| (row.title, row.text)).collect()
    }

    #[test]
    fn documents_of_both_families_have_an_author_and_counts() {
        let app = "<Properties><Application>Writer</Application><Words>12</Words><Pages>0</Pages></Properties>";
        let rows = shown(
            "plan.xlsx",
            &[
                ("docProps/core.xml", CORE),
                ("docProps/app.xml", app),
                ("xl/worksheets/sheet1.xml", ""),
                ("xl/worksheets/sheet2.xml", ""),
                ("xl/worksheets/_rels/sheet1.xml.rels", ""),
            ],
        );
        let created: jiff::Timestamp = "2025-07-09T16:30:05Z".parse().unwrap();
        let expected = [
            ("Title", "A plan".to_owned()),
            ("Author", "Ada".to_owned()),
            ("Last modified by", "Eve".to_owned()),
            ("Created with", "Writer".to_owned()),
            ("Document created", show_time(created.into())),
            ("Word count", "12".to_owned()),
            ("Sheets", "2".to_owned()),
        ];
        assert_eq!(rows, expected);

        let meta = r#"<office:document-meta xmlns:office="o" xmlns:meta="m" xmlns:dc="d"><office:meta>
<meta:initial-creator>Ada</meta:initial-creator><dc:creator>Eve</dc:creator>
<meta:keyword>sea</meta:keyword><meta:keyword>hill</meta:keyword>
<dc:date>2025-07-09T18:30:05.123456789</dc:date>
<meta:document-statistic meta:table-count="3" meta:page-count="4"/></office:meta></office:document-meta>"#;
        let kind = "application/vnd.oasis.opendocument.spreadsheet";
        let rows = shown("plan.ods", &[("mimetype", kind), ("meta.xml", meta)]);
        let expected = [
            ("Author", "Ada"),
            ("Last modified by", "Eve"),
            ("Keywords", "sea, hill"),
            ("Document modified", "2025-07-09 18:30"),
            ("Page count", "4"),
            ("Sheets", "3"),
        ];
        assert_eq!(rows, expected.map(|(title, text)| (title, text.to_owned())));
    }

    #[test]
    fn hostile_documents_show_nothing() {
        let entities =
            r#"<!DOCTYPE x [<!ENTITY a "aaaa"><!ENTITY b "&a;&a;">]><x><title>&b;</title></x>"#;
        let large = format!("<x><title>A</title>{}</x>", " ".repeat(MAX_PART as usize));
        for text in [entities, &large, "<x><title>A", ""] {
            assert!(shown("plan.docx", &[("docProps/core.xml", text)]).is_empty());
        }
        let file = tempfile::tempfile().unwrap();
        file.set_len(MAX_FILE + 1).unwrap();
        assert!(read(&file, &mut Rows::new()).is_none());
        let mut limited = Limited {
            file: &file,
            left: 5000,
        };
        assert!(io::copy(&mut limited, &mut io::sink()).is_err());
        assert_eq!(limited.left, 0);
    }
}
