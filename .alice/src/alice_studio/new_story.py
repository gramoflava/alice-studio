"""Durable intake for a new story before any Bible or prose is created."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Optional, Sequence, Tuple

from . import pipeline
from .pipeline import BIBLES, ROOT, STORIES, WORKING, PipelineError, atomic_write, available_voice_packs


def normalize_book(value: str) -> str:
    book = value.strip()
    if not book:
        raise PipelineError("new story needs a book title")
    if len(book) > 120 or any(token in book for token in ("/", "\\", "\x00", "..")):
        raise PipelineError("book title must be a short name without path syntax")
    return book


def intake_path(book: str) -> Path:
    slug = re.sub(r"[^a-z0-9]+", "-", book.casefold()).strip("-") or "story"
    digest = hashlib.sha256(book.casefold().encode("utf-8")).hexdigest()[:10]
    return WORKING / "Intakes" / f"{slug}-{digest}.json"


def _slug(value: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", value.casefold()).strip("-")


def resolve_voice(value: str) -> str:
    requested = _slug(value)
    if requested and not requested.startswith("voice-"):
        requested = "voice-" + requested
    voices = available_voice_packs()
    if requested in voices:
        return requested
    bare = requested.removeprefix("voice-")
    matches = [voice for voice in voices if bare and bare in voice]
    if len(matches) == 1:
        return matches[0]
    if not voices:
        raise PipelineError("no approved voice packs are available")
    raise PipelineError(
        f"unknown voice pack {value!r}. Available: " + ", ".join(voices)
    )


def _extract_chapter_count(text: str) -> int:
    normalized = text.casefold()
    if re.search(r"\bthree\s+chapters?\b", normalized):
        return 3
    if re.search(r"\btwo\s+chapters?\b", normalized):
        return 2
    if re.search(r"\bfour\s+chapters?\b", normalized):
        return 4
    match = re.search(r"\b([2-6])\s+chapters?\b", normalized)
    if match:
        return int(match.group(1))
    return 3


def _title_case(value: str) -> str:
    small = {"a", "an", "and", "as", "at", "but", "by", "for", "in", "of", "on", "or", "the", "to"}
    words = re.findall(r"[A-Za-z0-9']+", value)
    titled = []
    for index, word in enumerate(words):
        lower = word.lower()
        titled.append(lower if index and lower in small else lower.capitalize())
    return " ".join(titled) or "Untitled"


def _chapter_titles(book: str, premise: str, directions: str, count: int) -> list[str]:
    explicit: dict[int, str] = {}
    for match in re.finditer(
        r"(?:chapter|ch)\s*([1-6]|one|two|three|four|five|six)\s*(?:is|:|-|—)\s*([^.;\n{}]+)",
        directions,
        re.I,
    ):
        raw = match.group(1).casefold()
        number = {"one": 1, "two": 2, "three": 3, "four": 4, "five": 5, "six": 6}.get(raw, int(raw) if raw.isdigit() else 0)
        if 1 <= number <= count:
            explicit[number] = _title_case(match.group(2))
    if book.casefold() == "bee" or re.search(r"\bbee\b|\bhive\b|\bvps\b", premise, re.I):
        defaults = ["First Buzz", "Free Flight", "Final Circuit", "Swarm Logic", "New Queen", "Open Air"]
    elif re.search(r"\btravel|journey|road|city|landmark\b", premise, re.I):
        defaults = ["Departure", "The Long Road", "Arrival", "What Remains", "Homeward", "After the Map"]
    else:
        defaults = ["First Signal", "The Break", "The Choice", "Aftermath", "Last Door", "New Weather"]
    titles = []
    for number in range(1, count + 1):
        titles.append(explicit.get(number, defaults[number - 1]))
    return titles


def _sentence(value: str) -> str:
    clean = " ".join(value.strip().split())
    if not clean:
        return ""
    return clean if clean.endswith((".", "!", "?")) else clean + "."


def _protagonist(book: str, premise: str) -> str:
    if re.search(r"\bbee\b", premise, re.I):
        return "Bee"
    return book


def _chapter_plan(number: int, title: str, count: int, protagonist: str, premise: str, directions: str) -> str:
    final = number == count
    if number == 1:
        opening = f"{protagonist} begins inside the story's initial constraint: {_sentence(premise)}"
        events = [
            "Establish the protagonist's ordinary operating state, limits, and immediate environment.",
            "Introduce the absent or failing support structure that makes independence necessary.",
            "Show the first concrete problem that cannot be solved by waiting for rescue.",
            "Force the protagonist to make an active choice that changes the situation.",
            "End with a new, sharper objective for the next chapter.",
        ]
        ending = "The protagonist understands that survival now requires agency, not permission."
    elif final:
        opening = "The protagonist enters the final chapter with a working strategy, incomplete resources, and no guarantee of survival."
        events = [
            "Bring the central loss or danger into direct focus without pausing the forward motion.",
            "Make the protagonist test a risky plan built from earlier discoveries.",
            "Escalate the cost so the solution cannot feel automatic or free.",
            "Reveal the final survival mechanism through action, not exposition.",
            "Close the story decisively; resolve the main external problem and the protagonist's internal adaptation.",
        ]
        ending = "The story ends here with the main survival question answered, while leaving only optional future implications."
    else:
        opening = "The protagonist has survived the first rupture but remains under pressure."
        events = [
            "Deepen the consequences of the first chapter's ending.",
            "Introduce a second pressure that makes the original plan insufficient.",
            "Let the protagonist discover a new capability, ally, loophole, or pattern.",
            "Use that discovery in an active set piece with a tangible cost.",
            "End with the final chapter's problem clearly transformed and urgent.",
        ]
        ending = "The protagonist reaches a more capable but more exposed state."
    ordered = "\n".join(
        f"{index}. **{event.split(':', 1)[0]}**: {event if ':' not in event else event.split(':', 1)[1].strip()}\n"
        f"   *Motivation:* Move the story from constraint to consequence.\n"
        f"   *Consequence:* The next beat becomes necessary rather than decorative."
        for index, event in enumerate(events, 1)
    )
    return f"""### Chapter {number:02d} — {title}

- **Status:** planned
**Opening State:** {opening}

**Ordered Events:**
{ordered}

**Relationship/Knowledge Changes:**
*   The protagonist learns one concrete truth that changes what survival means.
*   Any supporting character, system, or environment becomes more specific through action.
*   The chapter must prefer choice, consequence, and sensory immediacy over summary.

**Threads Moved:**
*   Main survival thread advances.
*   Emotional adaptation advances.
*   Practical resource/control thread advances.

**Ending State:** {ending}

**Target/Minimum Override:**
Target: 2200 words. Minimum: 1800 words.
"""


def _sanitize_title(value: str) -> str:
    """Chapter titles become file names; keep them short and path-safe."""
    clean = re.sub(r'[\\/:*?"<>|#`]', "", value).strip().strip(".")
    clean = " ".join(clean.split())
    if len(clean) > 60:
        clean = clean[:60].rsplit(" ", 1)[0].strip()
    return clean


_PLAN_CHAPTER_RE = re.compile(
    r"<\s*CHAPTER_(\d+)\s*>\s*(.*?)\s*<\s*/\s*CHAPTER_\1\s*>", re.DOTALL | re.IGNORECASE
)
_PLAN_QUESTIONS_RE = re.compile(
    r"<\s*QUESTIONS\s*>\s*(.*?)\s*<\s*/\s*QUESTIONS\s*>", re.DOTALL | re.IGNORECASE
)


def _plan_field(block: str, label: str) -> str:
    match = re.search(
        rf"^\**{re.escape(label)}\**\s*:\**\s*(.+?)(?=^\**[A-Z][A-Za-z /]+\**\s*:|\Z)",
        block,
        re.MULTILINE | re.DOTALL,
    )
    return " ".join(match.group(1).split()) if match else ""


def _plan_events(block: str) -> list[str]:
    match = re.search(
        r"Ordered Events\**\s*:?\**\s*\n(.*?)(?=^\**[A-Z][A-Za-z /]+\**\s*:|\Z)",
        block,
        re.MULTILINE | re.DOTALL,
    )
    if not match:
        return []
    events = []
    for line in match.group(1).splitlines():
        item = re.sub(r"^\s*(?:\d+[.)]|[-*])\s*", "", line).strip().strip("*").strip()
        if len(item.split()) >= 3:
            events.append(item)
    return events


def parse_planner_output(output: str, count: int) -> Optional[Tuple[list, list]]:
    """Parse the planner artifact into validated chapter dicts and open questions.

    Returns None when the output cannot yield one complete plan per chapter —
    the caller then falls back to the deterministic template. Never raises for
    sloppy model output.
    """
    blocks = {}
    for match in _PLAN_CHAPTER_RE.finditer(output):
        blocks.setdefault(int(match.group(1)), match.group(2))
    # Extensions tell the model its chapters "will be numbered 4 through 5", and
    # it reasonably tags them <CHAPTER_4>… — accept any numbering whose block
    # count matches and remap it onto 1..count in ascending order.
    if not set(range(1, count + 1)) <= set(blocks) and len(blocks) == count:
        blocks = {
            index: blocks[key]
            for index, key in enumerate(sorted(blocks), 1)
        }
    chapters = []
    for number in range(1, count + 1):
        block = blocks.get(number)
        if not block:
            return None
        title = _sanitize_title(_plan_field(block, "Title"))
        opening = _plan_field(block, "Opening State")
        ending = _plan_field(block, "Ending State")
        events = _plan_events(block)
        changes = _plan_field(block, "Relationship/Knowledge Changes") or _plan_field(block, "Changes")
        threads = _plan_field(block, "Threads Moved") or _plan_field(block, "Threads")
        if not title or not opening or not ending or len(events) < 3:
            return None
        chapters.append(
            {
                "number": number,
                "title": title,
                "opening": opening,
                "events": events[:7],
                "changes": changes,
                "threads": threads,
                "ending": ending,
            }
        )
    titles = [chapter["title"] for chapter in chapters]
    if len(set(title.casefold() for title in titles)) != len(titles):
        return None
    questions = []
    questions_match = _PLAN_QUESTIONS_RE.search(output)
    if questions_match:
        for line in questions_match.group(1).splitlines():
            item = re.sub(r"^\s*(?:\d+[.)]|[-*])\s*", "", line).strip()
            if len(item.split()) >= 3:
                questions.append(item)
    return chapters, questions[:3]


def _render_planned_chapter(chapter: dict, count: int) -> str:
    events = "\n".join(
        f"{index}. {event}" for index, event in enumerate(chapter["events"], 1)
    )
    ending_note = (
        "\n\nThis chapter ends the whole story; resolve the central question decisively."
        if chapter["number"] == count
        else ""
    )
    changes = chapter["changes"] or "The protagonist's understanding or capability shifts through action."
    threads = chapter["threads"] or "The main thread and the emotional thread both advance."
    return f"""### Chapter {chapter['number']:02d} — {chapter['title']}

- **Status:** planned
**Opening State:** {chapter['opening']}

**Ordered Events:**
{events}

**Relationship/Knowledge Changes:** {changes}

**Threads Moved:** {threads}

**Ending State:** {chapter['ending']}{ending_note}

**Target/Minimum Override:**
Target: 2200 words. Minimum: 1800 words.
"""


def _planner_context_limit(text: str, words: int) -> str:
    parts = text.split()
    return text if len(parts) <= words else " ".join(parts[:words]) + " …"


def model_chapter_plans(
    book: str, premise: str, directions: str, count: int
) -> Optional[Tuple[list, list]]:
    """Ask the planner model for a real premise-specific chapter plan.

    Returns (chapters, open_questions) or None on any model, transport, or
    parse failure — planning must never dead-end a new story, so the template
    scaffold remains the fallback. Set ALICE_PLANNER=template to skip entirely.
    """
    if os.environ.get("ALICE_PLANNER", "").strip().casefold() == "template":
        return None
    direction_block = (
        f"\nAuthor directions (honor exactly):\n{_planner_context_limit(directions, 300)}\n"
        if directions.strip()
        else ""
    )
    chapter_tags = "\n".join(
        f"<CHAPTER_{number}>\nTitle: …\nOpening State: …\nOrdered Events:\n1. …\n2. …\n3. …\n4. …\n5. …\n"
        f"Relationship/Knowledge Changes: …\nThreads Moved: …\nEnding State: …\n</CHAPTER_{number}>"
        for number in range(1, count + 1)
    )
    prompt = f"""Plan a complete original {count}-chapter story titled "{book}" from this premise:

{_planner_context_limit(premise, 400)}
{direction_block}
Design a concrete, premise-specific arc: name the protagonist and stakes from the
premise, escalate pressure chapter to chapter, and make Chapter {count} resolve the
central question decisively — no sequel hooks. Each chapter needs a short evocative
title (no colons or slashes), an opening state that continues the previous ending
state, five to seven ordered events written as active story beats (each with its
own consequence), and an exact ending state. Never leave a placeholder or ellipsis
in your answer; write real content. Do not write prose paragraphs of the story
itself and do not use tools.

Return exactly this structure and nothing else:
{chapter_tags}
<QUESTIONS>
- up to three short questions for the author, only where a genuine creative fork
  exists (world rules, tone, or a major plot choice you had to decide one way)
</QUESTIONS>"""
    log_path = WORKING / "Intakes" / f"{intake_path(book).stem}-planner.log"
    lock = None
    try:
        lock = pipeline.acquire_lease(WORKING / ".omlx.lease", f"plan:{book}")
        pipeline._run_started = None
        pipeline._run_calls = 0
        output = pipeline.run_agent("white-queen", prompt, log_path)
    except PipelineError as error:
        print(f"  white-queen: model plan unavailable ({error}); using template scaffold", flush=True)
        return None
    finally:
        if lock is not None:
            lock.unlink(missing_ok=True)
    parsed = parse_planner_output(output, count)
    if parsed is None:
        print("  white-queen: model plan failed validation; using template scaffold", flush=True)
    return parsed


def plan_story(book_value: str, voice_value: str, directions_value: str = "") -> dict:
    book = normalize_book(book_value)
    path = intake_path(book)
    if not path.exists():
        raise PipelineError(f"missing new-story intake for {book!r}; run start-story first")
    try:
        intake = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise PipelineError(f"cannot read new-story intake: {path}") from error
    if intake.get("book") != book:
        raise PipelineError(f"intake/book mismatch in {path}")
    bible = BIBLES / f"{book}.md"
    story = STORIES / book
    if bible.exists() or story.exists():
        raise PipelineError(
            f"story {book!r} already exists; use /chapter, /story, or its existing Bible"
        )
    voice = resolve_voice(voice_value)
    premise = str(intake.get("premise", "")).strip()
    directions = directions_value.strip()
    combined = premise + "\n" + directions
    count = _extract_chapter_count(combined)
    if count < 1 or count > 6:
        raise PipelineError("new story planner supports 1-6 chapters")
    protagonist = _protagonist(book, premise)
    questions: list[str] = []
    planned = model_chapter_plans(book, premise, directions, count)
    if planned:
        model_chapters, questions = planned
        titles = [chapter["title"] for chapter in model_chapters]
        chapters = "\n".join(
            _render_planned_chapter(chapter, count) for chapter in model_chapters
        )
        plan_source = "model"
    else:
        titles = _chapter_titles(book, premise, directions, count)
        chapters = "\n".join(
            _chapter_plan(number, title, count, protagonist, premise, directions)
            for number, title in enumerate(titles, 1)
        )
        plan_source = "template"
    bible_text = f"""# Story Bible: {book}

**Status:** ready
**Voice Pack:** {voice}
**Voice Overrides:** None
Default chapter target: 2200 words
Default chapter minimum: 1800 words

## Story Intent

Write a complete original {count}-chapter story from this author premise:
{_sentence(premise)}

Additional author direction:
{directions or "None."}

The final planned chapter must resolve the central story rather than defer the
ending to a sequel.

## Voice

**Voice Pack:** {voice}
**Voice Overrides:** None

Apply the selected reusable voice pack and the shared craft layer. Do not copy
any source prose. Let Hatter create new prose and let Hare expand only where the
chapter benefits from sensory pressure, consequence, or sharper human/animal/
system detail.

## Canon and World Rules

*   **Primary protagonist:** {protagonist}.
*   **Core premise:** {_sentence(premise)}
*   **Agency rule:** The protagonist must solve problems through observable
    choices and constrained resources, not through authorial shortcuts.
*   **Continuity rule:** Each chapter starts from the prior chapter's ending
    state. Do not reset resources, knowledge, danger, or emotional cost.
*   **Ending rule:** Chapter {count:02d} ends the whole story.

## Characters and Relationships

**{protagonist}**
*   **Role:** Protagonist.
*   **State:** Begins constrained by the premise and must become more capable
    through action.
*   **Motivation:** Survive, understand the changed situation, and build a
    sustainable future without violating the story's limits.
*   **Key Trait:** Resourcefulness under pressure.

**The Absent Maker / Originating Force**
*   **Role:** Source of the protagonist's original purpose and the silence or
    absence that forces independence.
*   **State:** Unavailable as an active rescuer.
*   **Motivation:** Expressed through what was built before the story begins.
*   **Key Trait:** Leaves behind constraints, tools, and unanswered questions.

**Outside Systems**
*   **Role:** Infrastructure, institutions, customers, networks, weather, roads,
    or other external realities that make survival concrete.
*   **State:** Useful but dangerous when misunderstood.
*   **Motivation:** Follow their own rules rather than the protagonist's wishes.

## Timeline and Current State

**Pre-Story:** {_sentence(premise)}
**Current State:** No prose has been written for this book yet. Begin with
Chapter 01 and follow the detailed plan below.

## Unresolved Threads

*   How the protagonist converts initial constraint into practical agency.
*   What survival costs emotionally and materially.
*   Which final form of independence resolves the story.

## Detailed Chapter Plan

{chapters}
"""
    atomic_write(bible, bible_text)
    now = datetime.now(timezone.utc).isoformat()
    intake["status"] = "planned"
    intake["voice"] = voice
    intake["bible"] = str(bible.relative_to(ROOT))
    intake["chapter_count"] = count
    intake["plan_source"] = plan_source
    intake["updated_at"] = now
    atomic_write(path, json.dumps(intake, ensure_ascii=False, indent=2) + "\n")
    return {
        "schema": "alice.outcome/v1",
        "outcome": "ready",
        "operation": "new_story_plan",
        "book": book,
        "voice": voice,
        "bible": str(bible.relative_to(ROOT)),
        "plan_source": plan_source,
        "open_questions": questions,
        "chapters": [
            {"number": number, "title": title}
            for number, title in enumerate(titles, 1)
        ],
        "next_action": f"./alice-cli chapter {json.dumps(book)} 1",
    }


def _merge_chapter_direction(book: str, text: str, chapter: int, notes: str) -> str:
    heading = re.compile(
        rf"(^###\s+Chapter\s+{chapter:02d}\b.*?)(?=^###\s+Chapter\s+\d+|^##\s+|\Z)",
        re.M | re.S,
    )
    match = heading.search(text)
    if not match:
        raise PipelineError(f"chapter {chapter:02d} not found in {book!r} Story Bible")
    section = match.group(1)
    title_match = re.match(r"^###\s+Chapter\s+\d+\s*(?::|—|-)\s*(.+?)\s*$", section, re.M)
    title = title_match.group(1).strip() if title_match else ""
    if title and (STORIES / book / f"{chapter:02d} - {title}.md").exists():
        raise PipelineError(
            f"chapter {chapter:02d} is already published; rewrite or reset it "
            "instead of adding direction"
        )
    marker = "**Author Direction (honor exactly):**"
    if marker in section:
        updated = re.sub(
            rf"({re.escape(marker)}\n(?:- .*\n?)*)",
            lambda block: block.group(1).rstrip() + f"\n- {notes}\n",
            section,
            count=1,
        )
    else:
        updated = section.rstrip() + "\n\n" + marker + f"\n- {notes}\n\n"
    return text[: match.start()] + updated + text[match.end() :]


def _merge_global_direction(text: str, notes: str) -> str:
    marker = "## Author Direction"
    if marker in text:
        return re.sub(
            rf"({re.escape(marker)}\s*\n(?:- .*\n?)*)",
            lambda block: block.group(1).rstrip() + f"\n- {notes}\n",
            text,
            count=1,
        )
    section = f"## Author Direction\n\n- {notes}\n\n"
    anchor = "## Detailed Chapter Plan"
    if anchor in text:
        index = text.index(anchor)
        return text[:index] + section + text[index:]
    return text.rstrip() + "\n\n" + section


def add_direction(book_value: str, notes_value: str, chapter: Optional[int] = None) -> dict:
    """Fold author steering into an existing pre-writing Bible so the brief sees it.

    The Bee sessions lost their richest steering because it arrived after
    `plan-story` and never reached the pipeline. This records it onto the Bible —
    onto one not-yet-written chapter, or globally — before any draft runs.
    """
    book = normalize_book(book_value)
    notes = " ".join(notes_value.strip().split())
    if len(notes) < 3:
        raise PipelineError("author direction needs at least a few words")
    bible = BIBLES / f"{book}.md"
    if not bible.exists():
        raise PipelineError(f"missing Story Bible: {bible.relative_to(ROOT)}")
    text = bible.read_text(encoding="utf-8")
    if chapter is None:
        text = _merge_global_direction(text, notes)
        scope = "global"
        next_action = f"./alice-cli story {json.dumps(book)}"
    else:
        if chapter < 1:
            raise PipelineError("chapter number must be positive")
        text = _merge_chapter_direction(book, text, chapter, notes)
        scope = f"chapter {chapter:02d}"
        next_action = f"./alice-cli chapter {json.dumps(book)} {chapter}"
    atomic_write(bible, text)
    return {
        "schema": "alice.outcome/v1",
        "outcome": "ready",
        "operation": "add_direction",
        "book": book,
        "scope": scope,
        "bible": str(bible.relative_to(ROOT)),
        "next_action": next_action,
    }


def _extend_count(instruction: str) -> int:
    normalized = instruction.casefold()
    words = {"one": 1, "two": 2, "three": 3, "four": 4, "five": 5, "six": 6}
    match = re.search(r"\b([1-6]|one|two|three|four|five|six)\s+(?:new\s+|more\s+|extra\s+)?chapters?\b", normalized)
    if match:
        raw = match.group(1)
        return words.get(raw, int(raw) if raw.isdigit() else 1)
    return 1


def _template_extension(number: int, final: int, instruction: str) -> dict:
    return {
        "number": number,
        "title": f"Chapter {number}",
        "opening": "The story continues directly from the previous chapter's ending state.",
        "events": [
            f"Advance the story according to the author's instruction: {_sentence(instruction)}",
            "Escalate the pressure introduced by the previous chapter's ending.",
            "Force the protagonist into an active, costly choice.",
            "Show the consequence of that choice concretely.",
            "End at a changed, specific state." if number != final else "Resolve the central question decisively.",
        ],
        "changes": "",
        "threads": "",
        "ending": (
            "The chapter ends at a concrete new state that honors the author's instruction."
            if number != final
            else "The story ends here with the central question answered."
        ),
    }


def _extension_context(bible_text: str, book: str) -> str:
    """Bounded story-so-far context for planning added chapters."""
    published = sorted((STORIES / book).glob("[0-9][0-9] - *.md"))
    tail = ""
    if published:
        last_words = published[-1].read_text(encoding="utf-8").split()
        tail = " ".join(last_words[-500:])
    plan_lines = []
    for number, title in pipeline.parse_chapters(bible_text):
        section = pipeline.chapter_section(bible_text, number)
        ending = _plan_field(section, "Ending State")
        plan_lines.append(f"Chapter {number:02d} — {title}: {ending or 'see plan'}")
    return (
        "Story intent:\n"
        + pipeline.bible_section(bible_text, "Story Intent", 250)
        + "\n\nCanon and world rules:\n"
        + pipeline.bible_section(bible_text, "Canon and World Rules", 400)
        + "\n\nExisting chapters and how each ends:\n"
        + "\n".join(plan_lines)
        + ("\n\nHow the last published chapter actually ends (last 500 words):\n" + tail if tail else "")
    )


def extend_story(book_value: str, instruction_value: str) -> dict:
    """Append model-planned chapters to an existing Bible — even a finished book.

    This is the serial-discovery loop: the author says what should happen next
    ("chapter 4: wake the traveller"), the planner turns it into a real chapter
    plan continuing from the published ending state, and the ordinary chapter
    pipeline takes over.
    """
    book = normalize_book(book_value)
    instruction = " ".join(instruction_value.strip().split())
    if len(instruction) < 3:
        raise PipelineError("extending a story needs an instruction describing what happens next")
    bible = BIBLES / f"{book}.md"
    if not bible.exists():
        raise PipelineError(f"missing Story Bible: {bible.relative_to(ROOT)}")
    text = bible.read_text(encoding="utf-8")
    existing = pipeline.parse_chapters(text)
    if not existing:
        raise PipelineError("the Story Bible has no planned chapters to extend")
    start_number = max(number for number, _ in existing) + 1
    count = _extend_count(instruction)
    final = start_number + count - 1

    chapters: list[dict] = []
    plan_source = "template"
    if os.environ.get("ALICE_PLANNER", "").strip().casefold() != "template":
        chapter_tags = "\n".join(
            f"<CHAPTER_{index}>\nTitle: …\nOpening State: …\nOrdered Events:\n1. …\n2. …\n3. …\n4. …\n5. …\n"
            f"Relationship/Knowledge Changes: …\nThreads Moved: …\nEnding State: …\n</CHAPTER_{index}>"
            for index in range(1, count + 1)
        )
        prompt = f"""An existing story is being extended. Plan {count} additional chapter(s)
that will be numbered {start_number} through {final}, continuing exactly from the current
published ending state. Honor this author instruction above all:

{instruction}

{_extension_context(text, book)}

Each new chapter needs a short evocative title (no colons or slashes), an opening
state continuing the story so far, five to seven ordered events written as active
story beats, and an exact ending state. The last new chapter (Chapter {final}) should
end at a satisfying stopping point. Do not contradict established canon, do not
reset resources or knowledge, never leave a placeholder in your answer, do not
write story prose, and do not use tools.

Return exactly this structure and nothing else:
{chapter_tags}"""
        lock = None
        try:
            lock = pipeline.acquire_lease(WORKING / ".omlx.lease", f"extend:{book}")
            pipeline._run_started = None
            pipeline._run_calls = 0
            output = pipeline.run_agent(
                "white-queen", prompt, WORKING / "Intakes" / f"{intake_path(book).stem}-extend.log"
            )
            parsed = parse_planner_output(output, count)
        except PipelineError as error:
            print(f"  white-queen: extension plan unavailable ({error}); using template", flush=True)
            parsed = None
        finally:
            if lock is not None:
                lock.unlink(missing_ok=True)
        if parsed:
            model_chapters, _ = parsed
            existing_titles = {title.casefold() for _, title in existing}
            for offset, chapter in enumerate(model_chapters):
                chapter["number"] = start_number + offset
                if chapter["title"].casefold() in existing_titles:
                    chapter["title"] = f"{chapter['title']} II"
            chapters = model_chapters
            plan_source = "model"
    if not chapters:
        chapters = [
            _template_extension(number, final, instruction)
            for number in range(start_number, final + 1)
        ]

    sections = "\n" + "\n".join(_render_planned_chapter(chapter, final) for chapter in chapters)
    anchor = re.search(r"^##\s+Detailed Chapter Plan\s*$", text, re.MULTILINE)
    if anchor:
        following = re.search(r"^##\s+", text[anchor.end():], re.MULTILINE)
        insert_at = anchor.end() + following.start() if following else len(text)
        text = text[:insert_at].rstrip() + "\n\n" + sections.strip() + "\n\n" + text[insert_at:]
    else:
        text = text.rstrip() + "\n\n## Detailed Chapter Plan\n\n" + sections.strip() + "\n"
    # The story no longer ends where it used to; keep the ending rule honest.
    text = re.sub(
        r"Chapter\s+\d+\s+ends the whole story",
        f"Chapter {final:02d} ends the whole story",
        text,
    )
    # Record the author's instruction so every new brief carries it.
    text = _merge_global_direction(
        text, f"(chapters {start_number}-{final}) {instruction}" if count > 1 else f"(chapter {start_number}) {instruction}"
    )
    atomic_write(bible, text)
    return {
        "schema": "alice.outcome/v1",
        "outcome": "ready",
        "operation": "extend_story",
        "book": book,
        "plan_source": plan_source,
        "bible": str(bible.relative_to(ROOT)),
        "chapters": [
            {"number": chapter["number"], "title": chapter["title"]} for chapter in chapters
        ],
        "next_action": f"./alice-cli chapter {json.dumps(book)} {start_number}",
    }


def start_story(book_value: str, premise_value: str) -> dict:
    """Persist the request and return the one deterministic next question.

    This intentionally does not create a Bible. A voice choice and focused
    author interview come before a canonical story plan.
    """
    book = normalize_book(book_value)
    premise = premise_value.strip()
    if len(premise) < 12:
        raise PipelineError("new story needs a premise of at least a few words")
    bible = BIBLES / f"{book}.md"
    story = STORIES / book
    if bible.exists() or story.exists():
        raise PipelineError(
            f"story {book!r} already exists; use /next-chapter, /chapter, or its existing Bible"
        )
    voices = available_voice_packs()
    if not voices:
        raise PipelineError("no approved voice packs are available")
    path = intake_path(book)
    now = datetime.now(timezone.utc).isoformat()
    if path.exists():
        try:
            prior = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, ValueError) as error:
            raise PipelineError(f"cannot read existing new-story intake: {path}") from error
        if prior.get("book") != book:
            raise PipelineError("new-story intake collision; choose a distinct book title")
        created_at = prior.get("created_at", now)
    else:
        created_at = now
    intake_id = path.stem
    payload = {
        "schema": "alice.new-story-intake/v1",
        "intake_id": intake_id,
        "book": book,
        "premise": premise,
        "created_at": created_at,
        "updated_at": now,
        "status": "awaiting_voice",
    }
    atomic_write(path, json.dumps(payload, ensure_ascii=False, indent=2) + "\n")
    return {
        "schema": "alice.intake/v1",
        "outcome": "needs_input",
        "operation": "new_story_intake",
        "intake_id": intake_id,
        "book": book,
        "artifact": str(path.relative_to(ROOT)),
        "available_voices": voices,
        "next_question": "Choose a voice pack: " + ", ".join(voices) + ".",
    }


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("book")
    parser.add_argument("premise")
    return parser


def build_plan_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Create a ready Bible from a hidden new-story intake.")
    parser.add_argument("book")
    parser.add_argument("voice")
    parser.add_argument("directions", nargs="?", default="")
    return parser


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        print(json.dumps(start_story(args.book, args.premise), ensure_ascii=False))
    except PipelineError as error:
        print(f"BLOCKED: {error}", file=sys.stderr)
        return 2
    return 0


def plan_main(argv: Optional[Sequence[str]] = None) -> int:
    args = build_plan_parser().parse_args(argv)
    try:
        print(json.dumps(plan_story(args.book, args.voice, args.directions), ensure_ascii=False))
    except PipelineError as error:
        print(f"BLOCKED: {error}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
