"""One humanized front door over the controller, shared by any shell.

Every verb returns a single writer-facing line (via presentation.render).
Controller progress (model timings, stage lines) is redirected to stderr so a
calling shell — OpenCode, Pi, or a future app — captures only the human text on
stdout. This is the stable seam: a frontend is a thin adapter that sends the
writer's intent here and shows what comes back.
"""

from __future__ import annotations

import contextlib
import json
import sys
from typing import List, Optional

from . import intent
from . import pipeline
from .new_story import add_direction, extend_story, plan_story, start_story
from .pipeline import PipelineError, ReviewRequired, resolve_checkpoint
from .presentation import render


def _blocked(message: str) -> dict:
    return {"schema": "alice.outcome/v1", "outcome": "blocked", "code": "PIPELINE_BLOCKED", "message": message}


@contextlib.contextmanager
def _quiet():
    """Send controller progress to stderr; the writer only sees the final line."""
    with contextlib.redirect_stdout(sys.stderr):
        yield


def _run_chapter_outcome(book: str, chapter: int) -> dict:
    with _quiet():
        try:
            pipeline.run_pipeline(book, chapter)
            return pipeline._last_outcome or _blocked("nothing to do")
        except ReviewRequired as error:
            return json.loads((error.transaction / "Outcome.json").read_text(encoding="utf-8"))
        except PipelineError as error:
            return _blocked(str(error))


def continue_human(book: Optional[str] = None) -> str:
    book = book or intent.active_book()
    if not book:
        return "I don't have a story going yet. Tell me what you'd like to write."
    chapter = intent.next_incomplete_chapter(book)
    if chapter is None:
        return f'"{book}" is finished — every planned chapter is written. Want to start something new, or extend it?'
    return render(_run_chapter_outcome(book, chapter), book=book, chapter=chapter)


def write_human(book: str, chapter: int) -> str:
    return render(_run_chapter_outcome(book, chapter), book=book, chapter=chapter)


def reply_human(book: Optional[str], text: str) -> str:
    book = book or intent.active_book()
    pending = intent.pending_checkpoint(book) if book else None
    if not pending:
        return "There's nothing waiting on a decision right now. Say “keep going” and I'll write the next chapter."
    _, chapter = intent.parse_book_chapter(pending.get("transaction", ""))
    mapped = intent.map_choice(text, pending.get("actions", []), pending.get("measurements"))
    if not mapped:
        return render(pending, book=book, chapter=chapter)
    action, value = mapped
    with _quiet():
        try:
            result = resolve_checkpoint(book, chapter, pending.get("run_id", ""), action, value)
        except PipelineError as error:
            return render(_blocked(str(error)), book=book, chapter=chapter)
    if result.get("outcome") == "ready" and "run_chapter" in result.get("actions", []):
        return render(_run_chapter_outcome(book, chapter), book=book, chapter=chapter)
    return render(result, book=book, chapter=chapter)


def start_human(book: str, premise: str) -> str:
    with _quiet():
        try:
            outcome = start_story(book, premise)
        except PipelineError as error:
            return render(_blocked(str(error)), book=book)
    return render(outcome, book=book)


def voice_human(book: str, voice: str) -> str:
    with _quiet():
        try:
            outcome = plan_story(book, voice, "")
        except PipelineError as error:
            return render(_blocked(str(error)), book=book)
    return render(outcome, book=book)


def direction_human(book: str, notes: str, chapter: Optional[int] = None) -> str:
    # Like continue/write/status, recover the current story when the director
    # omits or mangles the book argument — otherwise add_direction("") raises a
    # misleading "missing story bible" instead of acting on the active book.
    book = book or intent.active_book()
    if not book:
        return "No story in progress yet. Tell me what you'd like to write."
    with _quiet():
        try:
            outcome = add_direction(book, notes, chapter)
        except PipelineError as error:
            return render(_blocked(str(error)), book=book, chapter=chapter)
    return render(outcome, book=book, chapter=chapter)


def revise_human(book: str, instruction: str, chapter: Optional[int] = None) -> str:
    book = book or intent.active_book()
    if not book:
        return "No story in progress yet. Tell me what you'd like to write."
    if chapter is None:
        chapter = intent.last_written_chapter(book)
    if chapter is None:
        return f'"{book}" has no written chapters to revise yet.'
    with _quiet():
        try:
            outcome = pipeline.revise_chapter(book, chapter, instruction)
        except PipelineError as error:
            return render(_blocked(str(error)), book=book, chapter=chapter)
    return render(outcome, book=book, chapter=chapter)


def extend_human(book: Optional[str], instruction: str) -> str:
    book = book or intent.active_book()
    if not book:
        return "No story in progress yet. Tell me what you'd like to write."
    with _quiet():
        try:
            outcome = extend_story(book, instruction)
        except PipelineError as error:
            return render(_blocked(str(error)), book=book)
    return render(outcome, book=book)


def ripple_human(book: Optional[str] = None, chapter: Optional[int] = None) -> str:
    book = book or intent.active_book()
    if not book:
        return "No story in progress yet. Tell me what you'd like to write."
    if chapter is None:
        chapter = intent.last_revised_chapter(book)
    if chapter is None:
        return (
            "I don't see a recent revision to sync from. Revise a chapter first, "
            "then I can bring the later chapters in line with it."
        )
    with _quiet():
        try:
            outcome = pipeline.ripple_chapters(book, chapter)
        except PipelineError as error:
            return render(_blocked(str(error)), book=book, chapter=chapter)
    return render(outcome, book=book, chapter=chapter)


def status_human(book: Optional[str] = None) -> str:
    book = book or intent.active_book()
    if not book:
        return "No story in progress yet. Tell me what you'd like to write."
    pending = intent.pending_checkpoint(book)
    if pending:
        _, chapter = intent.parse_book_chapter(pending.get("transaction", ""))
        return render(pending, book=book, chapter=chapter)
    chapter = intent.next_incomplete_chapter(book)
    if chapter is None:
        return f'"{book}" is finished. Want to start something new?'
    return f'"{book}" — next up is chapter {chapter}. Say “keep going” and I\'ll write it.'


def dispatch(argv: List[str]) -> str:
    if not argv:
        return "Tell me what you'd like to write."
    verb, *rest = argv
    try:
        if verb == "continue":
            return continue_human(rest[0] if rest else None)
        if verb == "write":
            return write_human(rest[0], int(rest[1]))
        if verb == "reply":
            return reply_human(rest[0], rest[1]) if len(rest) >= 2 else reply_human(None, rest[0] if rest else "")
        if verb == "start":
            return start_human(rest[0], rest[1])
        if verb == "voice":
            return voice_human(rest[0], rest[1])
        if verb == "direction":
            chapter = int(rest[2]) if len(rest) > 2 and rest[2].isdigit() else None
            return direction_human(rest[0], rest[1], chapter)
        if verb == "revise":
            chapter = int(rest[2]) if len(rest) > 2 and rest[2].isdigit() else None
            return revise_human(rest[0], rest[1], chapter)
        if verb == "extend":
            return extend_human(rest[0] if len(rest) > 1 else None, rest[-1])
        if verb == "ripple":
            book = rest[0] if rest and rest[0] and not rest[0].isdigit() else None
            digits = [item for item in rest if item.isdigit()]
            return ripple_human(book, int(digits[0]) if digits else None)
        if verb == "status":
            return status_human(rest[0] if rest else None)
    except (IndexError, ValueError):
        return f"I didn't get enough detail for '{verb}'."
    return f"I don't know how to '{verb}' yet."
