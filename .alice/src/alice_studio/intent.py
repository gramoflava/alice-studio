"""Resolve a writer's plain words into the controller's structured actions.

Writers should never type a chapter number, a checkpoint id, or a gate action.
These helpers infer the active story, the next chapter to write, and the pending
decision, and map natural phrases ("scrap it", "make it longer") onto the exact
action the controller expects.
"""

from __future__ import annotations

import json
import re
from typing import List, Optional, Tuple

from .pipeline import ARCHIVE, BIBLES, STORIES, WORKING, parse_chapters


def parse_book_chapter(transaction: str) -> Tuple[Optional[str], Optional[int]]:
    match = re.search(r"work/(.+?)/Chapter 0*(\d+)", transaction)
    if not match:
        return None, None
    return match.group(1), int(match.group(2))


def active_book() -> Optional[str]:
    """The story the writer is most likely talking about: the most recent Bible."""
    bibles = sorted(BIBLES.glob("*.md"), key=lambda path: path.stat().st_mtime, reverse=True)
    return bibles[0].stem if bibles else None


def next_incomplete_chapter(book: str) -> Optional[int]:
    bible = BIBLES / f"{book}.md"
    if not bible.is_file():
        return None
    for number, title in parse_chapters(bible.read_text(encoding="utf-8")):
        if not (STORIES / book / f"{number:02d} - {title}.md").exists():
            return number
    return None


def last_written_chapter(book: str) -> Optional[int]:
    """Highest-numbered already-published chapter — the default target to revise."""
    bible = BIBLES / f"{book}.md"
    if not bible.is_file():
        return None
    written = [
        number
        for number, title in parse_chapters(bible.read_text(encoding="utf-8"))
        if (STORIES / book / f"{number:02d} - {title}.md").exists()
    ]
    return max(written) if written else None


def last_revised_chapter(book: str) -> Optional[int]:
    """The chapter whose revision most recently landed in the archive.

    Revisions (and ripple corrections) always archive the prior version as
    "NN - Title (UTCstamp).md", so the newest stamped file names the chapter
    the writer most recently changed — the natural default to ripple from.
    """
    archive = ARCHIVE / book
    if not archive.is_dir():
        return None
    newest: Tuple[str, Optional[int]] = ("", None)
    for path in archive.glob("[0-9][0-9] - * (*).md"):
        match = re.match(r"^(\d{2}) - .+ \((\d{8}T\d{6}Z)\)\.md$", path.name)
        if match and match.group(2) > newest[0]:
            newest = (match.group(2), int(match.group(1)))
    return newest[1]


def pending_checkpoint(book: str) -> Optional[dict]:
    """The lowest-numbered chapter currently awaiting a writer's decision, if any."""
    base = WORKING / book
    if not base.is_dir():
        return None
    found = []
    for outcome_path in sorted(base.glob("Chapter */Outcome.json")):
        try:
            data = json.loads(outcome_path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
        if data.get("outcome") == "review_required":
            _, chapter = parse_book_chapter(data.get("transaction", str(outcome_path.parent)))
            found.append((chapter or 0, data))
    if not found:
        return None
    found.sort(key=lambda item: item[0])
    return found[0][1]


_PHRASE_INTENTS = (
    ("discard", ("scrap", "discard", "delete", "throw", "forget it", "trash", "ditch")),
    ("expand", ("expand", "longer", "stretch", "lengthen", "flesh", "more words")),
    ("accept", ("accept", "keep it", "leave it", "as is", "as-is", "it's fine", "its fine", "good enough", "keep as", "leave as")),
    ("rewrite", ("rewrite", "start over", "from scratch", "redo", "begin again", "do over")),
    ("revise", ("revise", "another pass", "polish", "try again", "improve", "once more", "have another go")),
)


def map_choice(
    phrase: str, allowed: List[str], measurements: Optional[dict] = None
) -> Optional[Tuple[str, Optional[str]]]:
    """Map a writer's reply to one allowed checkpoint action, or None if unclear."""
    text = phrase.casefold()
    measurements = measurements or {}
    intent = next(
        (name for name, keys in _PHRASE_INTENTS if any(key in text for key in keys)),
        None,
    )
    if intent is None:
        return None
    if intent == "discard" and "discard" in allowed:
        return ("discard", None)
    if intent in {"expand", "revise"} and "retry_hare" in allowed:
        return ("retry_hare", None)
    if intent == "rewrite" and "restart_from_brief" in allowed:
        return ("restart_from_brief", None)
    if intent == "accept":
        if "accept_style_exception" in allowed:
            return ("accept_style_exception", None)
        if "lower_minimum" in allowed:
            return ("lower_minimum", str(int(measurements.get("words", 0))))
    return None
