"""Hash-verified migration to the visible Stories/ + Bibles/ layout."""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import shutil
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Sequence

from .pipeline import BIBLES, ROOT, PipelineError, atomic_write


@dataclass(frozen=True)
class BibleMove:
    book: str
    source: Path
    destination: Path
    sha256: str


def planned_moves() -> list[BibleMove]:
    moves: list[BibleMove] = []
    for source in sorted((ROOT / "Stories").glob("*/Story Bible.md")):
        book = source.parent.name
        destination = BIBLES / f"{book}.md"
        if destination.exists():
            raise PipelineError(f"Bible destination already exists: {destination}")
        moves.append(BibleMove(book, source, destination, hashlib.sha256(source.read_bytes()).hexdigest()))
    return moves


def explicit_chapter_links(text: str, book: str) -> str:
    return re.sub(
        r"\[\[(\d{2}\s+-\s+[^\]|]+)(\|[^\]]+)?\]\]",
        lambda match: f"[[Stories/{book}/{match.group(1)}{match.group(2) or ''}]]",
        text,
    )


def migrate(apply: bool) -> list[dict]:
    moves = planned_moves()
    report = [
        {"book": item.book, "from": str(item.source.relative_to(ROOT)), "to": str(item.destination.relative_to(ROOT)), "sha256": item.sha256}
        for item in moves
    ]
    if not apply:
        return report
    BIBLES.mkdir(parents=True, exist_ok=True)
    for item in moves:
        if hashlib.sha256(item.source.read_bytes()).hexdigest() != item.sha256:
            raise PipelineError(f"Bible changed during migration: {item.source}")
        rewritten = explicit_chapter_links(item.source.read_text(encoding="utf-8"), item.book)
        atomic_write(item.destination, rewritten)
        if hashlib.sha256(item.source.read_bytes()).hexdigest() != item.sha256:
            item.destination.unlink(missing_ok=True)
            raise PipelineError(f"Bible changed before move: {item.source}")
        item.source.unlink()
    atomic_write(
        ROOT / ".alice" / "layout.json",
        json.dumps({"version": 2, "bibles": report}, indent=2) + "\n",
    )
    return report


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--dry-run", action="store_true")
    mode.add_argument("--apply", action="store_true")
    args = parser.parse_args(argv)
    try:
        report = migrate(args.apply)
    except PipelineError as error:
        print(json.dumps({"schema": "alice.outcome/v1", "outcome": "blocked", "code": "LAYOUT_MIGRATION", "message": str(error)}))
        return 2
    print(json.dumps({"schema": "alice.layout/v1", "apply": args.apply, "moves": report}, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
