"""Reset one story's visible and operational artifacts."""

from __future__ import annotations

import argparse
import json
import shutil
import sys
from pathlib import Path
from typing import Optional, Sequence

from .new_story import intake_path, normalize_book
from .pipeline import (
    ARCHIVE,
    BIBLES,
    LEGACY_WORKING,
    ROOT,
    STORIES,
    WORKING,
    PipelineError,
)


def _inside_root(path: Path) -> Path:
    resolved = path.resolve()
    root = ROOT.resolve()
    if resolved != root and root not in resolved.parents:
        raise PipelineError(f"refusing to reset path outside project: {path}")
    return resolved


def _candidate_paths(book: str) -> list[Path]:
    paths = [
        STORIES / book,
        BIBLES / f"{book}.md",
        WORKING / book,
        LEGACY_WORKING / book,
        ARCHIVE / book,
        ARCHIVE / "Revisions" / book,
        ROOT / "Archive" / book,
        ROOT / "Archive" / "Revisions" / book,
        intake_path(book),
    ]
    intakes = WORKING / "Intakes"
    if intakes.exists():
        for path in intakes.glob("*.json"):
            try:
                data = json.loads(path.read_text(encoding="utf-8"))
            except (OSError, ValueError):
                continue
            if data.get("book") == book:
                paths.append(path)
    unique: list[Path] = []
    seen: set[Path] = set()
    for path in paths:
        if path in seen:
            continue
        seen.add(path)
        unique.append(path)
    return unique


def reset_story(book_value: str, yes: bool = False) -> dict:
    book = normalize_book(book_value)
    existing = [path for path in _candidate_paths(book) if path.exists()]
    for path in existing:
        _inside_root(path)
    if yes:
        for path in sorted(existing, key=lambda item: len(item.parts), reverse=True):
            if path.is_dir():
                shutil.rmtree(path)
            else:
                path.unlink()
    return {
        "schema": "alice.reset-story/v1",
        "outcome": "reset" if yes else "dry_run",
        "book": book,
        "removed": [str(path.relative_to(ROOT)) for path in existing],
        "command": f'./alice-cli reset-story "{book}" --yes',
    }


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("book")
    parser.add_argument("--yes", action="store_true", help="actually delete matched story artifacts")
    return parser


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        print(json.dumps(reset_story(args.book, args.yes), ensure_ascii=False, indent=2))
    except PipelineError as error:
        print(f"BLOCKED: {error}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
