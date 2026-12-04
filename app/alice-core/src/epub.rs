use anyhow::{bail, Result};
use chrono::Utc;
use regex::Regex;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::lint::split_title_and_body;

pub struct EpubResult {
    pub bytes: Vec<u8>,
    pub chapters: usize,
    pub words: usize,
    pub images: usize,
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn inline_md_to_xhtml(line: &str) -> String {
    let escaped = xml_escape(line);
    let bold_re = Regex::new(r"\*\*(.+?)\*\*").unwrap();
    let s = bold_re.replace_all(&escaped, "<strong>$1</strong>");
    let ital_re = Regex::new(r"\*(.+?)\*").unwrap();
    let s = ital_re.replace_all(&s, "<em>$1</em>");
    let code_re = Regex::new(r"`([^`]+)`").unwrap();
    code_re.replace_all(&s, "<code>$1</code>").to_string()
}

fn markdown_body_to_xhtml(body: &str) -> String {
    let img_re = Regex::new(r"^!\[([^\]]*)\]\(([^)]+)\)$").unwrap();
    let mut out = String::new();
    let mut para: Vec<&str> = Vec::new();
    let flush = |para: &mut Vec<&str>, out: &mut String| {
        if !para.is_empty() {
            let joined = para.join(" ");
            out.push_str("<p>");
            out.push_str(&inline_md_to_xhtml(&joined));
            out.push_str("</p>\n");
            para.clear();
        }
    };

    for raw in body.lines() {
        let t = raw.trim();
        if t.is_empty() {
            flush(&mut para, &mut out);
            continue;
        }
        if t == "---" || t == "***" {
            flush(&mut para, &mut out);
            out.push_str("<hr/>\n");
            continue;
        }
        if let Some(caps) = img_re.captures(t) {
            flush(&mut para, &mut out);
            let alt = xml_escape(caps[1].trim());
            let src = xml_escape(caps[2].trim());
            out.push_str(&format!(
                "<figure><img src=\"{src}\" alt=\"{alt}\"/>{}</figure>\n",
                if alt.is_empty() {
                    String::new()
                } else {
                    format!("<figcaption>{alt}</figcaption>")
                }
            ));
            continue;
        }
        if let Some(h) = t.strip_prefix("## ") {
            flush(&mut para, &mut out);
            out.push_str(&format!("<h2>{}</h2>\n", inline_md_to_xhtml(h)));
            continue;
        }
        if let Some(h) = t.strip_prefix("### ") {
            flush(&mut para, &mut out);
            out.push_str(&format!("<h3>{}</h3>\n", inline_md_to_xhtml(h)));
            continue;
        }
        para.push(t);
    }
    flush(&mut para, &mut out);
    out
}

fn image_mime(path: &Path) -> Option<&'static str> {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        "svg" => Some("image/svg+xml"),
        _ => None,
    }
}

/// Compiles `Books/<Book>` into a standards-compliant EPUB 3.0 archive (including `images/*`).
pub fn compile_epub(book_dir: &Path) -> Result<EpubResult> {
    if !book_dir.is_dir() {
        bail!("book directory not found: {}", book_dir.display());
    }
    let ch_re = Regex::new(r"^(\d+)\s*-\s*(.+)\.md$")?;
    let mut chapters: Vec<(u32, PathBuf)> = Vec::new();
    for entry in fs::read_dir(book_dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.is_file() {
            if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                if let Some(caps) = ch_re.captures(name) {
                    let nn: u32 = caps[1].parse()?;
                    chapters.push((nn, p));
                }
            }
        }
    }
    chapters.sort_by_key(|(nn, _)| *nn);
    if chapters.is_empty() {
        bail!(
            "no chapter files (NN - Title.md) found in {}",
            book_dir.display()
        );
    }

    let book_title = book_dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "Untitled Book".into());
    let book_id = format!("urn:uuid:{}", Uuid::new_v4());
    let modified = Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();

    let mut cursor = Cursor::new(Vec::new());
    let mut zip = ZipWriter::new(&mut cursor);

    // 1. mimetype MUST be first and stored uncompressed per EPUB spec
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    zip.start_file("mimetype", stored)?;
    zip.write_all(b"application/epub+zip")?;

    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    // 2. META-INF/container.xml
    zip.start_file("META-INF/container.xml", deflated)?;
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>
"#,
    )?;

    // 3. OEBPS/style.css
    zip.start_file("OEBPS/style.css", deflated)?;
    zip.write_all(
        br#"body { font-family: Georgia, serif; line-height: 1.65; margin: 1.2em; }
h1 { font-size: 1.6em; margin: 1.4em 0 0.8em; page-break-after: avoid; }
h2, h3 { margin: 1.2em 0 0.5em; }
p { margin: 0 0 0.85em; text-indent: 0; }
hr { border: 0; border-top: 1px solid #ccc; margin: 1.5em auto; width: 40%; }
figure { margin: 1.2em 0; text-align: center; }
figure img { max-width: 100%; height: auto; }
figcaption { font-size: 0.85em; color: #666; margin-top: 0.4em; }
"#,
    )?;

    // 4. Chapters
    let mut manifest_items = vec![
        r#"    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>"#.to_string(),
        r#"    <item id="css" href="style.css" media-type="text/css"/>"#.to_string(),
    ];
    let mut spine_items = Vec::new();
    let mut nav_links = Vec::new();
    let mut total_words = 0usize;

    for (idx, (nn, p)) in chapters.iter().enumerate() {
        let raw = fs::read_to_string(p)?;
        let (title, body) = split_title_and_body(&raw);
        let ch_title = if title.is_empty() {
            format!("Chapter {nn}")
        } else {
            title
        };
        total_words += body.split_whitespace().count();
        let file_name = format!("ch{:02}.xhtml", idx + 1);
        let item_id = format!("ch{:02}", idx + 1);
        let body_xhtml = markdown_body_to_xhtml(&body);
        let page = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" lang="en">
<head>
  <meta charset="utf-8"/>
  <title>{}</title>
  <link rel="stylesheet" type="text/css" href="style.css"/>
</head>
<body>
  <h1>{}</h1>
  {}
</body>
</html>
"#,
            xml_escape(&ch_title),
            xml_escape(&ch_title),
            body_xhtml
        );
        zip.start_file(format!("OEBPS/{file_name}"), deflated)?;
        zip.write_all(page.as_bytes())?;

        manifest_items.push(format!(
            r#"    <item id="{item_id}" href="{file_name}" media-type="application/xhtml+xml"/>"#
        ));
        spine_items.push(format!(r#"    <itemref idref="{item_id}"/>"#));
        nav_links.push(format!(
            r#"      <li><a href="{file_name}">{}</a></li>"#,
            xml_escape(&ch_title)
        ));
    }

    // 5. Embed any images under Books/<Book>/images/
    let mut images_count = 0usize;
    let img_dir = book_dir.join("images");
    if img_dir.is_dir() {
        if let Ok(rd) = fs::read_dir(&img_dir) {
            for e in rd.flatten() {
                let p = e.path();
                if !p.is_file() {
                    continue;
                }
                let Some(mime) = image_mime(&p) else { continue };
                let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if let Ok(bytes) = fs::read(&p) {
                    images_count += 1;
                    let href = format!("images/{fname}");
                    zip.start_file(format!("OEBPS/{href}"), deflated)?;
                    zip.write_all(&bytes)?;
                    manifest_items.push(format!(
                        r#"    <item id="img{images_count}" href="{}" media-type="{mime}"/>"#,
                        xml_escape(&href)
                    ));
                }
            }
        }
    }

    // 6. OEBPS/nav.xhtml
    let nav = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" lang="en">
<head>
  <meta charset="utf-8"/>
  <title>{}</title>
</head>
<body>
  <nav epub:type="toc" id="toc">
    <h1>{}</h1>
    <ol>
{}
    </ol>
  </nav>
</body>
</html>
"#,
        xml_escape(&book_title),
        xml_escape(&book_title),
        nav_links.join("\n")
    );
    zip.start_file("OEBPS/nav.xhtml", deflated)?;
    zip.write_all(nav.as_bytes())?;

    // 7. OEBPS/content.opf
    let opf = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="pub-id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="pub-id">{book_id}</dc:identifier>
    <dc:title>{}</dc:title>
    <dc:language>en</dc:language>
    <meta property="dcterms:modified">{modified}</meta>
  </metadata>
  <manifest>
{}
  </manifest>
  <spine>
{}
  </spine>
</package>
"#,
        xml_escape(&book_title),
        manifest_items.join("\n"),
        spine_items.join("\n")
    );
    zip.start_file("OEBPS/content.opf", deflated)?;
    zip.write_all(opf.as_bytes())?;

    zip.finish()?;
    Ok(EpubResult {
        bytes: cursor.into_inner(),
        chapters: chapters.len(),
        words: total_words,
        images: images_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn builds_valid_epub_zip_with_mimetype_first() {
        let tmp = TempDir::new().unwrap();
        let book = tmp.path().join("Test Book");
        fs::create_dir_all(&book).unwrap();
        fs::write(
            book.join("01 - Dawn.md"),
            "# Dawn\n\nFirst paragraph with *italics* and **bold**.\n\nSecond paragraph.\n",
        )
        .unwrap();
        let res = compile_epub(&book).unwrap();
        assert_eq!(res.chapters, 1);
        assert!(res.words >= 8);
        // Valid ZIP magic bytes PK\x03\x04
        assert_eq!(&res.bytes[0..4], b"PK\x03\x04");
        // Verify mimetype is present inside archive
        let mut archive = zip::ZipArchive::new(Cursor::new(&res.bytes)).unwrap();
        let first = archive.by_index(0).unwrap();
        assert_eq!(first.name(), "mimetype");
    }
}
