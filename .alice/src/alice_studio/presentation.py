"""Render machine outcomes as plain sentences a writer can act on.

The controller speaks alice.outcome/v1 JSON with run ids, gate codes, and word
counts. Writers should never see any of that. Every outcome maps to one friendly
line and, when a decision is genuinely needed, a few named choices in plain
words. The choice phrases here are the same ones intent.map_choice understands,
so a writer can answer with exactly what they were offered.
"""

from __future__ import annotations

import re
from typing import Dict, Optional


def _cap(text: str) -> str:
    return text[:1].upper() + text[1:] if text else text


def _round_words(value) -> str:
    try:
        number = int(value)
    except (TypeError, ValueError):
        return ""
    return f"{round(number, -2):,}"


def _voice_label(name: str) -> str:
    return " ".join(word.capitalize() for word in name.removeprefix("voice-").split("-"))


def _title_from_message(message: str) -> str:
    match = re.search(r"/\d+ - (.+?)\.md", message)
    return match.group(1) if match else ""


def _book_and_chapter(outcome: dict, book: Optional[str], chapter: Optional[int]):
    book = book or outcome.get("book")
    match = re.search(r"work/(.+?)/Chapter 0*(\d+)", str(outcome.get("transaction", "")))
    if match:
        book = book or match.group(1)
        chapter = chapter or int(match.group(2))
    return book, chapter


def _chapter_label(chapter: Optional[int], title: str) -> str:
    if chapter and title:
        return f'chapter {chapter}, "{title}"'
    if chapter:
        return f"chapter {chapter}"
    return "the chapter"


def _humanize_review(code: str, label: str, measurements: dict) -> Dict[str, object]:
    if code == "LENGTH_GATE":
        words = _round_words(measurements.get("words"))
        short = f" — about {words} words" if words else ""
        return {
            "say": f"{_cap(label)} came out a little short{short}. I can expand it, "
            "accept it at this length, rewrite the chapter, or scrap this draft.",
            "choices": ["expand it", "accept this length", "rewrite it", "scrap it"],
        }
    if code == "STYLE_GATE":
        return {
            "say": f"{_cap(label)}'s prose has some rough patches I couldn't fully "
            "smooth. I can polish it again, rewrite the chapter, accept it as is, "
            "or scrap it.",
            "choices": ["polish it again", "rewrite it", "accept as is", "scrap it"],
        }
    if code == "CONTINUITY_CONTRADICTION":
        return {
            "say": f"{_cap(label)} might contradict something established earlier. "
            "I can rewrite it, or scrap this draft.",
            "choices": ["rewrite it", "scrap it"],
        }
    if code == "PIPELINE_ERROR":
        return {
            "say": f"Something went wrong while writing {label}. I can try again, "
            "rewrite the chapter, or scrap it.",
            "choices": ["try again", "rewrite it", "scrap it"],
        }
    return {
        "say": f"{_cap(label)} needs a decision before I can continue.",
        "choices": ["try again", "rewrite it", "scrap it"],
    }


def _humanize_blocker(message: str) -> str:
    low = message.lower()
    if "missing story bible" in low:
        return "I don't have a plan for that story yet — want to start it?"
    if "candidate" in low or "approve-voice" in low or "review-voice" in low:
        return "That writing voice still needs to be approved before I can use it."
    if "voice pack" in low or "voice" in low and "available" in low:
        return "You'll need to pick a writing voice first."
    if "already exists" in low:
        return "There's already a story by that name."
    return message


def _resolved_copy(code: str, chapter: Optional[int]) -> str:
    where = f"chapter {chapter}" if chapter else "the chapter"
    return {
        "RETRY_HARE": f"Alright — I'll take another pass at {where}.",
        "RESTART_BRIEF": f"Alright — I'll rewrite {where} from scratch.",
        "STYLE_EXCEPTION_ACCEPTED": f"Okay — keeping {where} as written.",
        "MINIMUM_LOWERED": f"Okay — I'll accept {where} at its current length.",
    }.get(code, "Okay — ready to continue.")


def humanize(outcome: dict, book: Optional[str] = None, chapter: Optional[int] = None) -> Dict[str, object]:
    kind = outcome.get("outcome")
    operation = outcome.get("operation")
    code = outcome.get("code", "")
    book, chapter = _book_and_chapter(outcome, book, chapter)
    message = str(outcome.get("message", ""))
    measurements = outcome.get("measurements", {}) or {}

    if operation == "new_story_intake" or kind == "needs_input":
        voices = outcome.get("available_voices", [])
        friendly = " or ".join(_voice_label(name) for name in voices) or "one of the available voices"
        return {
            "say": f'What writing voice should "{book}" have — {friendly}?',
            "choices": [_voice_label(name) for name in voices],
        }

    if operation == "new_story_plan" and kind == "ready":
        chapters = outcome.get("chapters", [])
        titles = ", ".join(item["title"] for item in chapters)
        count = len(chapters)
        plural = "s" if count != 1 else ""
        say = (
            f'"{book}" is planned — {count} chapter{plural}: {titles}. '
            "Want me to start writing chapter 1?"
        )
        questions = outcome.get("open_questions") or []
        if questions:
            asked = " ".join(questions)
            say += (
                f" While planning I wondered: {asked} Answer whichever you care "
                "about as direction, or just tell me to start."
            )
        return {
            "say": say,
            "choices": ["start writing", "add direction", "change the plan"],
        }

    if operation == "extend_story" and kind == "ready":
        chapters = outcome.get("chapters", [])
        titles = ", ".join(f'{item["number"]}: {item["title"]}' for item in chapters)
        plural = "s" if len(chapters) != 1 else ""
        first = chapters[0]["number"] if chapters else None
        return {
            "say": f'I\'ve planned the new chapter{plural} for "{book}" — {titles}. '
            f"Want me to write chapter {first} now?",
            "choices": ["write it", "add direction", "change the plan"],
        }

    if kind == "rippled" or operation == "ripple":
        checked = int(measurements.get("checked", 0))
        edited = int(measurements.get("edited", 0))
        origin = f"chapter {chapter}" if chapter else "the revised chapter"
        if checked == 0:
            return {
                "say": f"There are no written chapters after {origin}, so nothing needed syncing.",
                "choices": ["keep going"],
            }
        results = outcome.get("results", [])
        edited_list = ", ".join(
            f'chapter {item["chapter"]}' for item in results if item.get("status") == "edited"
        )
        if edited == 0:
            say = (
                f"I checked the {checked} chapter{'s' if checked != 1 else ''} after "
                f"{origin} — everything already lines up with the revision."
            )
        else:
            say = (
                f"I checked the {checked} chapter{'s' if checked != 1 else ''} after "
                f"{origin} and brought {edited_list} in line with the revision. "
                "The previous versions are saved in case you want them back."
            )
        return {"say": say, "choices": ["read them", "keep going"]}

    if operation == "add_direction" and kind == "ready":
        target = f"chapter {chapter}" if chapter else "the story"
        return {
            "say": f"Got it — I've noted that for {target}. Want me to write it now?",
            "choices": ["write it", "add more direction"],
        }

    if kind == "published":
        title = _title_from_message(message)
        words = _round_words(measurements.get("word_count"))
        length = f" — about {words} words" if words else ""
        return {
            "say": f"{_cap(_chapter_label(chapter, title))} is done{length}, saved to "
            "your story. Want me to keep going?",
            "choices": ["keep going", "read it", "revise it"],
        }

    if kind == "revised" or operation == "revise":
        title = outcome.get("title")
        words = _round_words(measurements.get("word_count"))
        length = f" (now about {words} words)" if words else ""
        return {
            "say": f"Done — I revised {_chapter_label(chapter, title)}{length}. The "
            "previous version is saved in case you want it back. If later chapters "
            "build on this one, I can sync them with the change too.",
            "choices": ["sync the later chapters", "read it", "revise it again", "keep going"],
        }

    if kind == "already_published":
        title = _title_from_message(message)
        return {
            "say": f"{_cap(_chapter_label(chapter, title))} is already written. I can move "
            "on to the next one, or rewrite it if you want changes.",
            "choices": ["next chapter", "rewrite it"],
        }

    if kind == "review_required":
        return _humanize_review(code, _chapter_label(chapter, ""), measurements)

    if kind == "discarded":
        return {"say": f"Okay — I've scrapped that draft of {_chapter_label(chapter, '')}.", "choices": []}

    if kind == "ready":
        return {"say": _resolved_copy(code, chapter), "choices": ["go ahead"]}

    if kind == "blocked":
        return {"say": _humanize_blocker(message), "choices": []}

    return {"say": message or "Something came up I don't have wording for yet.", "choices": []}


def render(outcome: dict, book: Optional[str] = None, chapter: Optional[int] = None) -> str:
    human = humanize(outcome, book, chapter)
    say = str(human["say"])
    choices = human.get("choices") or []
    if choices:
        say += "\n\n(You can say: " + ", ".join(choices) + ".)"
    return say
