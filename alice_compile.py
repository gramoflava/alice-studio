#!/usr/bin/env python3
"""Compile Alice Studio chapter files into one Markdown file and an EPUB 3 book."""

from __future__ import annotations

import argparse
import hashlib
import html
import re
import sys
import tempfile
import zipfile
from datetime import datetime, timezone
from pathlib import Path


CHAPTER_NAME = re.compile(r"^(\d+) - .+\.md$")
FIXED_ZIP_TIME = (1980, 1, 1, 0, 0, 0)


class CompileError(Exception):
    pass


def _inline(text: str) -> str:
    escaped = html.escape(text, quote=False)
    escaped = re.sub(r"`([^`]+)`", r"<code>\1</code>", escaped)
    escaped = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", escaped)
    escaped = re.sub(r"(?<!\*)\*([^*\n]+)\*(?!\*)", r"<em>\1</em>", escaped)
    return escaped


def _chapter_title(path: Path, source: str) -> str:
    for line in source.splitlines():
        if line.startswith("# "):
            return line[2:].strip()
        if line.strip():
            break
    return path.stem.split(" - ", 1)[-1]


def _markdown_body(source: str) -> str:
    """Render the small Markdown subset normally used by chapter prose."""
    lines = source.splitlines()
    if lines and lines[0].startswith("# "):
        lines = lines[1:]
    rendered: list[str] = []
    paragraph: list[str] = []
    list_items: list[str] = []

    def flush_paragraph() -> None:
        if paragraph:
            rendered.append(f"<p>{_inline(' '.join(paragraph))}</p>")
            paragraph.clear()

    def flush_list() -> None:
        if list_items:
            rendered.append("<ul>" + "".join(f"<li>{_inline(item)}</li>" for item in list_items) + "</ul>")
            list_items.clear()

    for raw in lines:
        line = raw.strip()
        if not line:
            flush_paragraph()
            flush_list()
        elif re.fullmatch(r"([-*_])\1{2,}", line):
            flush_paragraph()
            flush_list()
            rendered.append("<hr/>")
        elif line.startswith("##"):
            flush_paragraph()
            flush_list()
            level = min(len(line) - len(line.lstrip("#")), 6)
            rendered.append(f"<h{level}>{_inline(line[level:].strip())}</h{level}>")
        elif line.startswith("> "):
            flush_paragraph()
            flush_list()
            rendered.append(f"<blockquote><p>{_inline(line[2:].strip())}</p></blockquote>")
        elif re.match(r"^[-*+] ", line):
            flush_paragraph()
            list_items.append(line[2:].strip())
        else:
            flush_list()
            paragraph.append(line)
    flush_paragraph()
    flush_list()
    return "\n".join(rendered)


def _xhtml(title: str, body: str) -> str:
    return f'''<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="en">
<head><title>{html.escape(title)}</title><link rel="stylesheet" href="style.css" type="text/css"/></head>
<body><h1>{html.escape(title)}</h1>{body}</body>
</html>'''


def _zip_write(archive: zipfile.ZipFile, name: str, data: str, compress: int = zipfile.ZIP_DEFLATED) -> None:
    info = zipfile.ZipInfo(name, FIXED_ZIP_TIME)
    info.compress_type = compress
    info.external_attr = 0o644 << 16
    archive.writestr(info, data.encode("utf-8"))


def compile_book(root: Path, book: str, author: str = "Unknown") -> tuple[Path, Path]:
    stories = (root / "Stories").resolve()
    book_dir = (stories / book).resolve()
    if book_dir.parent != stories or not book_dir.is_dir():
        raise CompileError(f'book not found: Stories/{book}')
    chapters = sorted(
        (path for path in book_dir.iterdir() if path.is_file() and CHAPTER_NAME.match(path.name)),
        key=lambda path: (int(CHAPTER_NAME.match(path.name).group(1)), path.name),
    )
    if not chapters:
        raise CompileError(f'no chapter files found in Stories/{book}')

    sources = [path.read_text(encoding="utf-8") for path in chapters]
    export_dir = book_dir / "Exports"
    export_dir.mkdir(exist_ok=True)
    markdown_path = export_dir / f"{book}.md"
    epub_path = export_dir / f"{book}.epub"

    combined = f"# {book}\n\n" + "\n\n---\n\n".join(source.strip() for source in sources) + "\n"
    markdown_path.write_text(combined, encoding="utf-8")

    digest = hashlib.sha256(combined.encode("utf-8")).hexdigest()
    identifier = f"urn:sha256:{digest}"
    modified = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    entries: list[tuple[str, str]] = []
    nav_items: list[str] = []
    manifest: list[str] = []
    spine: list[str] = []
    for index, (path, source) in enumerate(zip(chapters, sources), 1):
        item_id = f"chapter-{index}"
        filename = f"chapter-{index}.xhtml"
        title = _chapter_title(path, source)
        entries.append((filename, _xhtml(title, _markdown_body(source))))
        nav_items.append(f'<li><a href="{filename}">{html.escape(title)}</a></li>')
        manifest.append(f'<item id="{item_id}" href="{filename}" media-type="application/xhtml+xml"/>')
        spine.append(f'<itemref idref="{item_id}"/>')

    nav = _xhtml("Contents", '<nav epub:type="toc" id="toc" xmlns:epub="http://www.idpf.org/2007/ops"><h1>Contents</h1><ol>' + "".join(nav_items) + "</ol></nav>")
    package = f'''<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="book-id">
<metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="book-id">{identifier}</dc:identifier><dc:title>{html.escape(book)}</dc:title><dc:creator>{html.escape(author)}</dc:creator><dc:language>en</dc:language><meta property="dcterms:modified">{modified}</meta></metadata>
<manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="css" href="style.css" media-type="text/css"/>{''.join(manifest)}</manifest>
<spine>{''.join(spine)}</spine>
</package>'''
    container = '''<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="EPUB/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>'''
    css = "body{font-family:serif;line-height:1.55;margin:5%;}h1{page-break-before:always;}p{text-indent:1.25em;margin:.25em 0;}blockquote{margin:1em 2em;}hr{border:0;text-align:center;}hr:after{content:'* * *';}"

    with tempfile.NamedTemporaryFile(dir=export_dir, suffix=".epub", delete=False) as temp:
        temp_path = Path(temp.name)
    try:
        with zipfile.ZipFile(temp_path, "w") as archive:
            _zip_write(archive, "mimetype", "application/epub+zip", zipfile.ZIP_STORED)
            _zip_write(archive, "META-INF/container.xml", container)
            _zip_write(archive, "EPUB/content.opf", package)
            _zip_write(archive, "EPUB/nav.xhtml", nav)
            _zip_write(archive, "EPUB/style.css", css)
            for filename, content in entries:
                _zip_write(archive, f"EPUB/{filename}", content)
        temp_path.replace(epub_path)
    finally:
        temp_path.unlink(missing_ok=True)
    return markdown_path, epub_path


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Compile Alice Studio chapters into Markdown and EPUB")
    parser.add_argument("book", help="book folder name under Stories/")
    parser.add_argument("--author", default="Unknown", help="author name stored in EPUB metadata")
    args = parser.parse_args(argv)
    try:
        markdown, epub = compile_book(Path(__file__).resolve().parent, args.book, args.author)
    except (CompileError, OSError) as error:
        print(f"Cannot compile book: {error}", file=sys.stderr)
        return 2
    print(markdown.relative_to(Path(__file__).resolve().parent))
    print(epub.relative_to(Path(__file__).resolve().parent))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
