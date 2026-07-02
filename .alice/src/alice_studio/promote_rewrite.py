#!/usr/bin/env python3
"""Promote a verified staging rewrite while archiving the current book."""

from __future__ import annotations

import argparse
import datetime as dt
import shutil
import sys
from pathlib import Path
from typing import Optional, Sequence

from .pipeline import (
    ROOT,
    BIBLES,
    ARCHIVE,
    STORIES,
    WORKING,
    PipelineError,
    ensure_ready,
    parse_chapters,
    parse_number,
    prose_style_issues,
    update_manifest,
)


def promote(staging_name: str, final_name: str, label: Optional[str] = None) -> Path:
    staging = STORIES / staging_name
    current = STORIES / final_name
    staging_bible = BIBLES / f"{staging_name}.md"
    current_bible = BIBLES / f"{final_name}.md"
    if not staging_bible.is_file():
        raise PipelineError(f"missing staging Bible: {staging_bible}")
    if not current.is_dir():
        raise PipelineError(f"missing current book to archive: {current}")
    if not current_bible.is_file():
        raise PipelineError(f"missing current Bible to archive: {current_bible}")
    bible_text = staging_bible.read_text(encoding="utf-8")
    ensure_ready(bible_text)
    chapters = parse_chapters(bible_text)
    minimum = parse_number(bible_text, "Default chapter minimum", 1800)
    if not chapters:
        raise PipelineError("staging Bible has no chapters")
    staging_working = WORKING / staging_name
    for number, title in chapters:
        chapter = staging / f"{number:02d} - {title}.md"
        if not chapter.is_file():
            raise PipelineError(f"missing staged chapter: {chapter}")
        text = chapter.read_text(encoding="utf-8")
        words = len(text.split())
        if words < minimum:
            raise PipelineError(f"staged chapter {number:02d} is short ({words}/{minimum})")
        issues = prose_style_issues(text)
        if issues:
            raise PipelineError(
                f"staged chapter {number:02d} fails style gate: " + "; ".join(issues)
            )
        update_manifest(staging_working / "Manifest.json", number, chapter, words)

    archive_label = label or dt.datetime.now().strftime("Rewrite %Y-%m-%d %H%M%S")
    archive = ARCHIVE / "Revisions" / final_name / archive_label
    if archive.exists():
        raise PipelineError(f"archive destination already exists: {archive}")
    archive.mkdir(parents=True)
    shutil.move(str(current), str(archive / "Book"))
    shutil.move(str(current_bible), str(archive / "Story Bible.md"))
    current_working = WORKING / final_name
    if current_working.exists():
        shutil.move(str(current_working), str(archive / "Working"))
    shutil.move(str(staging), str(current))
    shutil.move(str(staging_bible), str(current_bible))
    if staging_working.exists():
        shutil.move(str(staging_working), str(current_working))

    for number, title in chapters:
        chapter = current / f"{number:02d} - {title}.md"
        update_manifest(
            current_working / "Manifest.json", number, chapter, len(chapter.read_text(encoding="utf-8").split())
        )
    return archive


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("staging", help="verified staging folder under Stories")
    parser.add_argument("final", help="current/final folder under Stories")
    parser.add_argument("--label", help="archive label")
    return parser


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        archive = promote(args.staging, args.final, args.label)
    except PipelineError as error:
        print(f"BLOCKED: {error}", file=sys.stderr)
        return 2
    print(f"promoted; previous version archived at {archive.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
