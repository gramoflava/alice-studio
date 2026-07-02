#!/usr/bin/env python3
"""Deterministically extract a reviewable Story Bible from prose chapters."""

from __future__ import annotations

import argparse
import re
import shutil
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import List, Optional, Sequence

from .extract_voice import source_files
from .pipeline import (
    ROOT,
    BIBLES,
    STORIES,
    WORKING,
    PipelineError,
    atomic_write,
    available_voice_packs,
    parse_chapters,
    run_agent,
    tagged_artifact,
)


CHAPTER_FILE_RE = re.compile(
    r"^(?:chapter\s*|ch\s*)?0*(\d+)\s*(?:[-—:._]\s*)?(.*?)$", re.IGNORECASE
)


@dataclass(frozen=True)
class SourceChapter:
    number: int
    title: str
    path: Path


def ordered_chapters(source: Path) -> List[SourceChapter]:
    chapters = []
    seen = set()
    for path in source_files(source):
        match = CHAPTER_FILE_RE.match(path.stem.strip())
        if not match:
            raise PipelineError(f"cannot derive chapter order from filename: {path.name}")
        number = int(match.group(1))
        if number in seen:
            raise PipelineError(f"duplicate chapter number {number:02d}")
        seen.add(number)
        title = match.group(2).strip(" -—:._") or f"Chapter {number:02d}"
        chapters.append(SourceChapter(number, title, path))
    chapters.sort(key=lambda chapter: chapter.number)
    expected = list(range(1, len(chapters) + 1))
    actual = [chapter.number for chapter in chapters]
    if actual != expected:
        raise PipelineError(f"chapter numbering must be contiguous from 1; got {actual}")
    return chapters


def read_words(path: Path, limit: int, current: bool = False) -> str:
    words = path.read_text(encoding="utf-8", errors="replace").split()
    if len(words) <= limit:
        return " ".join(words)
    if current:
        raise PipelineError(
            f"current chapter exceeds safe {limit}-word extraction limit: {path}"
        )
    half = limit // 2
    return " ".join(words[:half] + words[-(limit - half) :])


def extraction_prompt(chapters: List[SourceChapter], index: int) -> str:
    focal = chapters[index]
    previous = (
        read_words(chapters[index - 1].path, 1500) if index > 0 else "None"
    )
    following = (
        read_words(chapters[index + 1].path, 1500)
        if index + 1 < len(chapters)
        else "None"
    )
    current = read_words(focal.path, 8000, current=True)
    return f"""Extract only focal Chapter {focal.number:02d}: {focal.title} from
the embedded previous/current/next continuity window. Strip source wording,
dialogue wording, imagery, and scene choreography. Record opening state,
ordered events, event motivations/causes, consequences, character and
relationship changes, knowledge changes, world rules, threads moved, exact
ending state, and objective traits (POV, tense, distance, dialogue density).
Return only Markdown between <EXTRACTION_ARTIFACT> and
</EXTRACTION_ARTIFACT>. Do not create prose or add facts.

<previous-context>
{previous}
</previous-context>
<focal-chapter>
{current}
</focal-chapter>
<next-context>
{following}
</next-context>"""


def validate_bible(content: str, voice: str, chapter_count: int) -> None:
    normalized = content.replace("*", "").lower()
    if "status: needs review" not in normalized:
        raise PipelineError("extracted Bible must have Status: needs review")
    if voice.lower() not in normalized:
        raise PipelineError("extracted Bible omitted selected voice pack")
    parsed = parse_chapters(content)
    if len(parsed) != chapter_count:
        raise PipelineError(
            f"extracted Bible has {len(parsed)} chapter plans; expected {chapter_count}"
        )
    for heading in (
        "## Reconstruction Intent",
        "## Voice",
        "### Objective Source Traits",
        "### New Voice Directive",
        "## Canon and World Rules",
        "## Characters and Relationships",
        "## Timeline and Current State",
        "## Unresolved Threads",
        "## Detailed Chapter Plan",
        "## Chapters",
    ):
        if heading not in content:
            raise PipelineError(f"extracted Bible omitted required section: {heading}")


def normalize_bible(content: str) -> str:
    replacements = {
        "## Canon & World Rules": "## Canon and World Rules",
        "## Character Sheets & Relationships": "## Characters and Relationships",
        "## Character Sheets and Relationships": "## Characters and Relationships",
        "## Timeline & Current State": "## Timeline and Current State",
        "## Chapter Plans": "## Detailed Chapter Plan",
        "**Default Target:**": "Default chapter target:",
        "**Minimum Target:**": "Default chapter minimum:",
        "**Default Target Word Count:**": "Default chapter target:",
        "**Minimum Word Count:**": "Default chapter minimum:",
    }
    content = re.sub(r"^##\s+[IVX]+\.\s+", "## ", content, flags=re.MULTILINE)
    for old, new in replacements.items():
        content = content.replace(old, new)
    content = re.sub(
        r"^\*\*Status:\*\*\s*Planned\s*$",
        "- **Status:** planned",
        content,
        flags=re.MULTILINE | re.IGNORECASE,
    )
    return content.strip() + "\n"


def extracted_trait(content: str, labels: Sequence[str], default: str) -> str:
    alternatives = "|".join(re.escape(label) for label in labels)
    match = re.search(
        rf"^\s*[*-]*\s*\*\*(?:{alternatives}):\*\*\s*(.+?)\s*$",
        content,
        re.MULTILINE | re.IGNORECASE,
    )
    return match.group(1).strip() if match else default


def ensure_bible_contract(content: str, voice: str) -> str:
    if all(
        heading in content
        for heading in (
            "## Reconstruction Intent",
            "## Voice",
            "### Objective Source Traits",
            "### New Voice Directive",
        )
    ):
        return content
    viewpoint = extracted_trait(
        content, ("POV", "Viewpoint"), "Third person limited to the focal character."
    )
    tense = extracted_trait(content, ("Tense",), "Past tense.")
    distance = extracted_trait(
        content, ("Distance", "Narrative Distance"), "Close narrative distance."
    )
    dialogue = extracted_trait(
        content, ("Dialogue", "Dialogue Density"), "Moderate and scene-driven."
    )
    block = f"""## Reconstruction Intent

Rebuild the extracted narrative from its explicit facts and detailed event plan
while replacing all source prose. Preserve event order, causes, consequences,
state changes, and ending unless the user edits this Bible.

## Voice

**Voice Pack:** {voice}
**Voice Overrides:** None.

### Objective Source Traits

- **Viewpoint:** {viewpoint}
- **Tense:** {tense}
- **Narrative distance:** {distance}
- **Dialogue density:** {dialogue}

### New Voice Directive

Apply the selected reusable voice pack and permanent fiction-craft layer without
copying source wording. Favor purposeful rhythm, exact detail, and
character-specific perception over repeated model formulas.

"""
    first_section = re.search(r"^##\s+", content, re.MULTILINE)
    if not first_section:
        return content.rstrip() + "\n\n" + block
    return content[: first_section.start()] + block + content[first_section.start() :]


def deconstruct(source_value: str, new_book: str, voice: str) -> Path:
    source = (
        (ROOT / source_value).resolve()
        if not Path(source_value).is_absolute()
        else Path(source_value).resolve()
    )
    try:
        source.relative_to(ROOT)
    except ValueError as error:
        raise PipelineError("source must stay inside this project") from error
    if voice not in available_voice_packs():
        raise PipelineError(
            f"unknown voice pack {voice!r}; available: {', '.join(available_voice_packs())}"
        )
    destination = BIBLES / f"{new_book}.md"
    if destination.exists() or (STORIES / new_book).exists():
        raise PipelineError(f"destination book already exists: {new_book}")

    chapters = ordered_chapters(source)
    transaction = WORKING / new_book / "Deconstruction"
    extracts = []
    for index, chapter in enumerate(chapters):
        path = transaction / f"Chapter {chapter.number:02d} Extraction.md"
        if path.is_file() and path.stat().st_size > 0:
            print(f"Chapter {chapter.number:02d} extraction: reuse", flush=True)
            content = path.read_text(encoding="utf-8")
        else:
            print(f"Chapter {chapter.number:02d} extraction", flush=True)
            output = run_agent(
                "caterpillar",
                extraction_prompt(chapters, index),
                transaction / "Runs" / f"chapter-{chapter.number:02d}.log",
            )
            content = tagged_artifact(output, "EXTRACTION_ARTIFACT")
            atomic_write(path, content)
        extracts.append(
            f"## Extraction {chapter.number:02d}: {chapter.title}\n\n{content.strip()}"
        )

    prompt = f"""Build one Story Bible of no more than 2400 words for {new_book!r} from the embedded compact
extractions. Use `Status: needs review`, voice pack `{voice}`, voice overrides
`None`, default target 2200 words, and minimum 1800 words. Record objective source
traits but define the new voice through the selected pack, not imitation. Include
canon, world rules, character sheets/relationships, timeline/current state,
unresolved threads, and one detailed editable plan per chapter. Every chapter
plan must use `### Chapter NN — Title` and contain status planned, opening state,
ordered events with motivation and consequence, relationship/knowledge changes,
threads moved, ending state, and target/minimum override. Finish with an empty
`## Chapters` index. Do not create a second event ledger or source prose.
Return only the complete Markdown between <BIBLE_ARTIFACT> and
</BIBLE_ARTIFACT>.

<chapter-extractions>
{chr(10).join(extracts)}
</chapter-extractions>"""
    builder_log = transaction / "Runs" / "bible-builder.log"
    bible = ""
    if builder_log.is_file():
        try:
            bible = tagged_artifact(
                builder_log.read_text(encoding="utf-8"), "BIBLE_ARTIFACT"
            )
            print("Bible artifact: recovered from log", flush=True)
        except PipelineError:
            bible = ""
    if not bible:
        output = run_agent("bible-builder", prompt, builder_log)
        bible = tagged_artifact(output, "BIBLE_ARTIFACT")
    bible = ensure_bible_contract(normalize_bible(bible), voice)
    try:
        validate_bible(bible, voice, len(chapters))
    except PipelineError as first_error:
        repair_prompt = f"""Repair this Story Bible once without changing extracted
facts, chapter count, event order, motivations, consequences, or endings. Satisfy
the exact contract: Status needs review; Reconstruction Intent; Voice with the
selected pack and overrides; Objective Source Traits (POV, tense, narrative
distance, dialogue density); New Voice Directive; Canon and World Rules;
Characters and Relationships; Timeline and Current State; Unresolved Threads;
Detailed Chapter Plan; and Chapters. Every plan retains all required states and
changes. Return only the complete Markdown between <BIBLE_ARTIFACT> and
</BIBLE_ARTIFACT>.

<validation-failure>
{first_error}
</validation-failure>
<candidate-bible>
{bible}
</candidate-bible>"""
        repaired = run_agent(
            "bible-builder", repair_prompt, transaction / "Runs" / "bible-repair.log"
        )
        bible = ensure_bible_contract(
            normalize_bible(tagged_artifact(repaired, "BIBLE_ARTIFACT")), voice
        )
        validate_bible(bible, voice, len(chapters))
    atomic_write(destination, bible)
    shutil.rmtree(str(transaction))
    parent = transaction.parent
    if parent.exists() and not any(parent.iterdir()):
        parent.rmdir()
    return destination


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", help="folder or file containing numbered chapters")
    parser.add_argument("new_book", help="new folder name under Stories")
    parser.add_argument("--voice", required=True, help="existing voice-* pack")
    return parser


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        path = deconstruct(args.source, args.new_book, args.voice)
    except PipelineError as error:
        print(f"BLOCKED: {error}", file=sys.stderr)
        return 2
    print(f"created: {path.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
