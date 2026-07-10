"""One humanized front door over the controller, shared by any shell.

Every verb returns a single writer-facing line (via presentation.render).
Controller progress (model timings, stage lines) is redirected to stderr so a
calling shell — OpenCode, Claude Code, or a future app — captures only the human text on
stdout. This is the stable seam: a frontend is a thin adapter that sends the
writer's intent here and shows what comes back.
"""

from __future__ import annotations

import contextlib
import json
import sys
from typing import List, Optional

from . import doctor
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


def _run_chapter_outcome(book: str, chapter: Optional[int]) -> dict:
    """Run one chapter, or — with chapter None — every remaining chapter."""
    problem = doctor.preflight()
    if problem:
        return _blocked(problem)
    with _quiet():
        try:
            pipeline.run_pipeline(book, chapter)
            return pipeline._last_outcome or _blocked("nothing to do")
        except ReviewRequired as error:
            return json.loads((error.transaction / "Outcome.json").read_text(encoding="utf-8"))
        except PipelineError as error:
            return _blocked(str(error))


# --- whole-book goal loop -----------------------------------------------
# A BookRun marker under .alice/work/<Book>/ makes the writer's "write the
# whole book" durable: any later "keep going" — including one that resolves a
# mid-book checkpoint — resumes the remaining chapters instead of writing just
# one. Chat is not canonical memory; this file is.
#   stage "pilot": the first chapter of a brand-new book is written alone, so
#     the writer can approve the voice before hours of local inference.
#   stage "book": run every remaining chapter, stopping only at a checkpoint.


def _marker_path(book: str):
    return pipeline.WORKING / book / "BookRun.json"


def _read_marker(book: str) -> Optional[dict]:
    path = _marker_path(book)
    if not path.is_file():
        return None
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None


def _write_marker(book: str, stage: str) -> None:
    path = _marker_path(book)
    path.parent.mkdir(parents=True, exist_ok=True)
    pipeline.atomic_write(
        path,
        json.dumps({"schema": "alice.bookrun/v1", "stage": stage}, indent=2) + "\n",
    )


def _clear_marker(book: str) -> None:
    _marker_path(book).unlink(missing_ok=True)


def _advance_book(book: str) -> str:
    marker = _read_marker(book) or {}
    if marker.get("stage") == "pilot":
        if intent.last_written_chapter(book) is None:
            chapter = intent.next_incomplete_chapter(book)
            outcome = _run_chapter_outcome(book, chapter)
            if outcome.get("outcome") not in {"published", "already_published"}:
                return render(outcome, book=book, chapter=chapter)
            return (
                f'The first chapter of "{book}" is on the shelf — read it, and '
                "when you're happy say “keep going” and I'll write the "
                "rest of the book. (You can also ask for changes first.)"
            )
        # The pilot chapter is published and the writer said to keep going —
        # that is the approval; write the rest without pausing.
        _write_marker(book, "book")
    outcome = _run_chapter_outcome(book, None)
    if outcome.get("outcome") in {"published", "already_published"} and \
            intent.next_incomplete_chapter(book) is None:
        _clear_marker(book)
        return (
            f'That’s the whole book — "{book}" is finished, every planned '
            "chapter written. Want to read it, or start something new?"
        )
    return render(outcome, book=book)


def write_book_human(book: Optional[str] = None, skip_pilot: bool = False) -> str:
    book = book or intent.active_book()
    if not book:
        return "I don't have a story going yet. Tell me what you'd like to write."
    if intent.next_incomplete_chapter(book) is None:
        _clear_marker(book)
        return f'"{book}" is finished — every planned chapter is written. Want to start something new, or extend it?'
    virgin = intent.last_written_chapter(book) is None
    _write_marker(book, "pilot" if virgin and not skip_pilot else "book")
    return _advance_book(book)


def continue_human(book: Optional[str] = None) -> str:
    book = book or intent.active_book()
    if not book:
        return "I don't have a story going yet. Tell me what you'd like to write."
    chapter = intent.next_incomplete_chapter(book)
    if chapter is None:
        _clear_marker(book)
        return f'"{book}" is finished — every planned chapter is written. Want to start something new, or extend it?'
    if _read_marker(book):
        return _advance_book(book)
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
        if _read_marker(book):
            # The checkpoint interrupted a whole-book run; resolving it
            # resumes the book, not just the one chapter.
            return _advance_book(book)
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
    problem = doctor.preflight()
    if problem:
        return problem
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
    problem = doctor.preflight()
    if problem:
        return problem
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
    problem = doctor.preflight()
    if problem:
        return problem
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
    problem = doctor.preflight()
    if problem:
        return problem
    with _quiet():
        try:
            outcome = pipeline.ripple_chapters(book, chapter)
        except PipelineError as error:
            return render(_blocked(str(error)), book=book, chapter=chapter)
    return render(outcome, book=book, chapter=chapter)


def status_human(book: Optional[str] = None) -> str:
    book = book or intent.active_book()
    if not book:
        return doctor.preflight() or "No story in progress yet. Tell me what you'd like to write."
    pending = intent.pending_checkpoint(book)
    if pending:
        # A pending decision stays answerable even when oMLX is asleep, so the
        # question outranks any preflight complaint.
        _, chapter = intent.parse_book_chapter(pending.get("transaction", ""))
        return render(pending, book=book, chapter=chapter)
    problem = doctor.preflight()
    if problem:
        return problem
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
        if verb == "write-book":
            # `all` anywhere skips the pilot pause ("write it all, don't stop").
            skip_pilot = any(item.casefold() == "all" for item in rest)
            names = [item for item in rest if item.casefold() != "all"]
            return write_book_human(names[0] if names else None, skip_pilot=skip_pilot)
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
