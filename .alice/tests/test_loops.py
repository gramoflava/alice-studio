import _bootstrap  # noqa: F401 — example-registry env, before any alice_studio import
"""Tests for the revamped looping structure: model planner, extend, critique, ripple."""

import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from alice_studio import intent, new_story, presentation
from alice_studio import pipeline as alice_pipeline


VOICE = """---
name: voice-test
description: test
status: approved
---
voice
"""

PLANNER_OUTPUT = """<CHAPTER_1>
Title: The Cold Ledger
Opening State: Mara wakes to a silent relay station and a frozen supply drone.
Ordered Events:
1. Mara inventories the failing station and finds the water recycler dying.
2. She discovers the resupply schedule was cancelled by a remote order.
3. A storm forces her to choose between the radio mast and the greenhouse.
4. She saves the greenhouse and loses long-range contact.
5. She finds a hand-written maintenance log hinting someone lived here off the books.
Relationship/Knowledge Changes: Mara learns the station was never fully abandoned.
Threads Moved: Survival thread and the hidden-occupant mystery both open.
Ending State: Mara has water for a month, no radio, and a stranger's log book.
</CHAPTER_1>
<CHAPTER_2>
Title: Signal Fires
Opening State: Mara follows the log book's coordinates into the ridge caves.
Ordered Events:
1. Mara rigs the drone battery into a portable heater and maps the caves.
2. She finds a cache of supplies arranged for a return that never happened.
3. A cave-in traps her with the cache and a dwindling heater.
4. She engineers an exit using the drone chassis as a jack.
5. Back at the station she lights the old signal fire grid as a message.
Relationship/Knowledge Changes: Mara realizes the occupant expected rescue too.
Threads Moved: The mystery converges with her own survival plan.
Ending State: The fires burn; something answers with a light on the horizon.
</CHAPTER_2>
<QUESTIONS>
- Should the answering light be human or automated?
- How harsh should the climate be by the finale?
</QUESTIONS>
"""


def _plan_env(root):
    return (
        mock.patch.object(new_story, "ROOT", root),
        mock.patch.object(new_story, "BIBLES", root / "Bibles"),
        mock.patch.object(new_story, "STORIES", root / "Stories"),
        mock.patch.object(new_story, "WORKING", root / ".alice/work"),
        mock.patch.object(alice_pipeline, "ROOT", root),
        mock.patch.object(alice_pipeline, "STORIES", root / "Stories"),
        mock.patch.object(alice_pipeline, "BIBLES", root / "Bibles"),
        mock.patch.object(alice_pipeline, "WORKING", root / ".alice/work"),
        mock.patch.object(alice_pipeline, "ARCHIVE", root / ".alice/archive"),
    )


class PlannerParseTests(unittest.TestCase):
    def test_parses_chapters_and_questions(self):
        parsed = new_story.parse_planner_output(PLANNER_OUTPUT, 2)
        self.assertIsNotNone(parsed)
        chapters, questions = parsed
        self.assertEqual(chapters[0]["title"], "The Cold Ledger")
        self.assertEqual(chapters[1]["number"], 2)
        self.assertEqual(len(chapters[0]["events"]), 5)
        self.assertIn("log book", chapters[0]["ending"])
        self.assertEqual(len(questions), 2)

    def test_accepts_extension_numbering_and_remaps(self):
        shifted = PLANNER_OUTPUT.replace("<CHAPTER_1>", "<CHAPTER_4>").replace(
            "</CHAPTER_1>", "</CHAPTER_4>"
        ).replace("<CHAPTER_2>", "<CHAPTER_5>").replace("</CHAPTER_2>", "</CHAPTER_5>")
        parsed = new_story.parse_planner_output(shifted, 2)
        self.assertIsNotNone(parsed)
        chapters, _ = parsed
        self.assertEqual(chapters[0]["title"], "The Cold Ledger")
        self.assertEqual([chapter["number"] for chapter in chapters], [1, 2])

    def test_rejects_missing_chapter_or_fields(self):
        self.assertIsNone(new_story.parse_planner_output(PLANNER_OUTPUT, 3))
        gutted = PLANNER_OUTPUT.replace("Ending State: Mara has water", "Nothing: x")
        self.assertIsNone(new_story.parse_planner_output(gutted, 2))

    def test_rejects_duplicate_titles(self):
        duplicated = PLANNER_OUTPUT.replace("Title: Signal Fires", "Title: The Cold Ledger")
        self.assertIsNone(new_story.parse_planner_output(duplicated, 2))

    def test_sanitizes_path_hostile_titles(self):
        hostile = PLANNER_OUTPUT.replace("Title: The Cold Ledger", 'Title: Cold/Ledger: "Zero"?')
        parsed = new_story.parse_planner_output(hostile, 2)
        chapters, _ = parsed
        self.assertNotIn("/", chapters[0]["title"])
        self.assertNotIn('"', chapters[0]["title"])


class PlanStoryTests(unittest.TestCase):
    def _start(self, root):
        (root / "Voice - Test.md").write_text(VOICE, encoding="utf-8")
        new_story.start_story("Ledger", "A technician wakes alone at an arctic relay station.")

    def test_model_plan_lands_in_bible_with_open_questions(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            patches = _plan_env(root)
            chapters, questions = new_story.parse_planner_output(PLANNER_OUTPUT, 2)
            with patches[0], patches[1], patches[2], patches[3], patches[4], patches[5], patches[6], patches[7], patches[8], \
                    mock.patch.object(new_story, "model_chapter_plans", return_value=(chapters, questions)):
                self._start(root)
                outcome = new_story.plan_story("Ledger", "test", "two chapters")
            self.assertEqual(outcome["plan_source"], "model")
            self.assertEqual(outcome["chapters"][0]["title"], "The Cold Ledger")
            self.assertEqual(len(outcome["open_questions"]), 2)
            text = (root / "Bibles/Ledger.md").read_text(encoding="utf-8")
            self.assertEqual(
                alice_pipeline.parse_chapters(text),
                [(1, "The Cold Ledger"), (2, "Signal Fires")],
            )
            self.assertIn("signal fire grid", text)
            say = presentation.render(outcome, book="Ledger")
            self.assertIn("While planning I wondered", say)

    def test_falls_back_to_template_when_model_unavailable(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            patches = _plan_env(root)
            with patches[0], patches[1], patches[2], patches[3], patches[4], patches[5], patches[6], patches[7], patches[8], \
                    mock.patch.object(new_story, "model_chapter_plans", return_value=None):
                self._start(root)
                outcome = new_story.plan_story("Ledger", "test", "two chapters")
            self.assertEqual(outcome["plan_source"], "template")
            self.assertEqual(len(outcome["chapters"]), 2)
            self.assertTrue((root / "Bibles/Ledger.md").is_file())

    def test_env_guard_short_circuits_model(self):
        with mock.patch.dict(os.environ, {"ALICE_PLANNER": "template"}):
            self.assertIsNone(new_story.model_chapter_plans("X", "premise", "", 2))


class ExtendStoryTests(unittest.TestCase):
    BIBLE = """# Story Bible: Ledger

**Status:** ready
**Voice Pack:** voice-test

## Canon and World Rules

*   **Ending rule:** Chapter 02 ends the whole story.

## Detailed Chapter Plan

### Chapter 01 — The Cold Ledger

- **Status:** complete
**Opening State:** Mara wakes alone.

**Ending State:** Mara has a stranger's log book.

### Chapter 02 — Signal Fires

- **Status:** complete
**Opening State:** Mara follows the log.

**Ending State:** Something answers with a light.

## Chapters
"""

    def _seed(self, root):
        (root / "Voice - Test.md").write_text(VOICE, encoding="utf-8")
        bible = root / "Bibles/Ledger.md"
        bible.parent.mkdir(parents=True)
        bible.write_text(self.BIBLE, encoding="utf-8")
        story = root / "Stories/Ledger"
        story.mkdir(parents=True)
        (story / "01 - The Cold Ledger.md").write_text("word " * 60, encoding="utf-8")
        (story / "02 - Signal Fires.md").write_text("word " * 60, encoding="utf-8")
        return bible

    def test_extend_appends_planned_chapter_and_updates_ending_rule(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            patches = _plan_env(root)
            with patches[0], patches[1], patches[2], patches[3], patches[4], patches[5], patches[6], patches[7], patches[8], \
                    mock.patch.dict(os.environ, {"ALICE_PLANNER": "template"}):
                bible = self._seed(root)
                outcome = new_story.extend_story("Ledger", "the light turns out to be a rescue convoy")
            self.assertEqual(outcome["outcome"], "ready")
            self.assertEqual(outcome["chapters"][0]["number"], 3)
            text = bible.read_text(encoding="utf-8")
            chapters = alice_pipeline.parse_chapters(text)
            self.assertEqual(len(chapters), 3)
            self.assertEqual(chapters[2][0], 3)
            self.assertIn("Chapter 03 ends the whole story", text)
            self.assertIn("rescue convoy", text)
            say = presentation.render(outcome, book="Ledger")
            self.assertIn("write chapter 3", say)

    def test_extend_count_parses_multi_chapter_instructions(self):
        self.assertEqual(new_story._extend_count("add two more chapters about the thaw"), 2)
        self.assertEqual(new_story._extend_count("wake the traveller up"), 1)
        self.assertEqual(new_story._extend_count("3 new chapters"), 3)


class CritiqueParseTests(unittest.TestCase):
    def test_parses_revise_verdict_with_issues(self):
        output = """<CRITIQUE>
VERDICT: revise
- paragraph 2: the storm arrives as summary, dramatize the mast choice
- paragraph 5: ending state omits the log book discovery
</CRITIQUE>"""
        verdict, issues = alice_pipeline.parse_critique(output)
        self.assertEqual(verdict, "revise")
        self.assertEqual([index for index, _ in issues], [2, 5])

    def test_publish_verdict_and_mangled_output_pass_through(self):
        self.assertEqual(alice_pipeline.parse_critique("<CRITIQUE>VERDICT: publish</CRITIQUE>")[0], "publish")
        self.assertEqual(alice_pipeline.parse_critique("no verdict at all")[0], "publish")
        # revise with no usable issues cannot drive an edit: treat as publish
        self.assertEqual(alice_pipeline.parse_critique("<CRITIQUE>VERDICT: revise</CRITIQUE>")[0], "publish")


class CritiqueLoopTests(unittest.TestCase):
    def _seed(self, root):
        (root / "Voice - Test.md").write_text(VOICE, encoding="utf-8")
        transaction = root / ".alice/work/Book/Chapter 01"
        (transaction / "Runs").mkdir(parents=True)
        (transaction / "Brief.md").write_text(
            "# Brief\n\nVoice Pack: voice-test\n\nPlan: dramatize the storm.\n",
            encoding="utf-8",
        )
        paragraphs = "\n\n".join(f"Paragraph {index} " + ("story " * 30) for index in range(1, 6))
        (transaction / "Hare Candidate.md").write_text(paragraphs + "\n", encoding="utf-8")
        return transaction

    def test_revise_verdict_applies_targeted_edits(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            transaction = self._seed(root)
            calls = []

            def fake_agent(agent, prompt, log_path, **_kwargs):
                calls.append(agent)
                if agent == "duchess":
                    if len([call for call in calls if call == "duchess"]) == 1:
                        return "<CRITIQUE>\nVERDICT: revise\n- paragraph 2: too abstract, ground it in objects\n</CRITIQUE>"
                    return "<CRITIQUE>VERDICT: publish</CRITIQUE>"
                return '<EDIT paragraph="2" op="replace">Grounded paragraph two ' + ("object " * 40) + "</EDIT>"

            with mock.patch.object(alice_pipeline, "ROOT", root), \
                    mock.patch.object(alice_pipeline, "run_agent", side_effect=fake_agent):
                alice_pipeline._run_calls = 0
                alice_pipeline.critique_and_revise(transaction, minimum=100)

            text = (transaction / "Hare Candidate.md").read_text(encoding="utf-8")
            self.assertIn("Grounded paragraph two", text)
            self.assertIn("Paragraph 1", text)
            self.assertEqual(calls, ["duchess", "white-knight", "duchess"])
            record = json.loads((transaction / "Critique Pass 1.json").read_text(encoding="utf-8"))
            self.assertEqual(record["verdict"], "revise")
            self.assertEqual(record["edits"], 1)

    def test_publish_verdict_stops_after_one_call(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            transaction = self._seed(root)
            with mock.patch.object(alice_pipeline, "ROOT", root), \
                    mock.patch.object(alice_pipeline, "run_agent", return_value="<CRITIQUE>VERDICT: publish</CRITIQUE>") as agent:
                alice_pipeline._run_calls = 0
                alice_pipeline.critique_and_revise(transaction, minimum=100)
            self.assertEqual(agent.call_count, 1)
            self.assertTrue((transaction / "Critique Pass 1.json").exists())

    def test_guards_reject_shrinking_revision(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            transaction = self._seed(root)
            # A candidate that exactly meets its minimum: losing a paragraph's
            # worth of story to a one-word replacement must trip the floor.
            paragraphs = "\n\n".join(
                f"Paragraph {index} " + ("story " * 58) for index in range(1, 6)
            )
            (transaction / "Hare Candidate.md").write_text(paragraphs + "\n", encoding="utf-8")
            before = (transaction / "Hare Candidate.md").read_text(encoding="utf-8")

            def fake_agent(agent, prompt, log_path, **_kwargs):
                if agent == "duchess":
                    return "<CRITIQUE>\nVERDICT: revise\n- paragraph 2: cut all of this entirely\n</CRITIQUE>"
                return '<EDIT paragraph="2" op="replace">Tiny.</EDIT>' + "".join(
                    f'<EDIT paragraph="{index}" op="delete"></EDIT>' for index in (1, 3, 4, 5)
                )

            with mock.patch.object(alice_pipeline, "ROOT", root), \
                    mock.patch.object(alice_pipeline, "run_agent", side_effect=fake_agent):
                alice_pipeline._run_calls = 0
                alice_pipeline.critique_and_revise(transaction, minimum=295)
            # Doctor tried to delete paragraphs the critic never named: only
            # paragraph 2 was eligible, and replacing it with "Tiny." trips the
            # word-count floor, so the candidate must be untouched.
            self.assertEqual((transaction / "Hare Candidate.md").read_text(encoding="utf-8"), before)


class PartialSalvageTests(unittest.TestCase):
    def test_partial_style_replacements_collects_what_returned(self):
        output = (
            "<STYLE_REPAIRS><REPLACEMENT_1>One.</REPLACEMENT_1>"
            "<REPLACEMENT_3>Three.</REPLACEMENT_3></STYLE_REPAIRS>"
        )
        self.assertEqual(
            alice_pipeline.partial_style_replacements(output, 3),
            {1: "One.", 3: "Three."},
        )
        self.assertEqual(alice_pipeline.partial_style_replacements("noise", 2), {})


class RepairedLengthFloorTests(unittest.TestCase):
    def test_meets_minimum_without_exception(self):
        with tempfile.TemporaryDirectory() as temp:
            transaction = Path(temp)
            self.assertTrue(
                alice_pipeline._accept_repaired_length(transaction, "word " * 200, 200)
            )
            self.assertFalse((transaction / "Length Exception.json").exists())

    def test_small_shortfall_records_exception(self):
        with tempfile.TemporaryDirectory() as temp:
            transaction = Path(temp)
            self.assertTrue(
                alice_pipeline._accept_repaired_length(transaction, "word " * 185, 200)
            )
            exception = json.loads((transaction / "Length Exception.json").read_text(encoding="utf-8"))
            self.assertEqual(exception["accepted_minimum"], 185)
            self.assertEqual(exception["cause"], "style repair")

    def test_large_shortfall_is_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            transaction = Path(temp)
            self.assertFalse(
                alice_pipeline._accept_repaired_length(transaction, "word " * 100, 200)
            )
            self.assertFalse((transaction / "Length Exception.json").exists())


class RippleTests(unittest.TestCase):
    BIBLE = """# Story Bible: Book

**Status:** ready
**Voice Pack:** voice-test

## Canon and World Rules

*   Canon fact.

## Detailed Chapter Plan

### Chapter 01 — One

**Ending State:** A.

### Chapter 02 — Two

**Ending State:** B.

### Chapter 03 — Three

**Ending State:** C.

## Chapters
"""

    def _seed(self, root):
        (root / "Voice - Test.md").write_text(VOICE, encoding="utf-8")
        bible = root / "Bibles/Book.md"
        bible.parent.mkdir(parents=True)
        bible.write_text(self.BIBLE, encoding="utf-8")
        story = root / "Stories/Book"
        story.mkdir(parents=True)
        for number, title in ((1, "One"), (2, "Two"), (3, "Three")):
            paragraphs = "\n\n".join(
                f"Chapter {number} paragraph {index} " + ("prose " * 25) for index in range(1, 5)
            )
            (story / f"{number:02d} - {title}.md").write_text(paragraphs + "\n", encoding="utf-8")

    def test_ripple_edits_contradicting_chapter_and_archives_original(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            self._seed(root)

            def fake_agent(agent, prompt, log_path, **_kwargs):
                log_path.parent.mkdir(parents=True, exist_ok=True)
                if agent == "duchess":
                    if "Chapter 02, one numbered paragraph" in prompt:
                        return "<CRITIQUE>VERDICT: publish</CRITIQUE>"
                    return (
                        "<CRITIQUE>\nVERDICT: revise\n- paragraph 1: the opening "
                        "still references the old key origin\n</CRITIQUE>"
                    )
                return '<EDIT paragraph="1" op="replace">Reconciled opening ' + ("fixed " * 30) + "</EDIT>"

            patches = _plan_env(root)
            with patches[4], patches[5], patches[6], patches[7], patches[8], \
                    mock.patch.object(alice_pipeline, "run_agent", side_effect=fake_agent):
                outcome = alice_pipeline.ripple_chapters("Book", 1)

            self.assertEqual(outcome["measurements"], {"checked": 2, "edited": 1})
            statuses = {item["chapter"]: item["status"] for item in outcome["results"]}
            self.assertEqual(statuses, {2: "consistent", 3: "edited"})
            chapter_three = (root / "Stories/Book/03 - Three.md").read_text(encoding="utf-8")
            self.assertIn("Reconciled opening", chapter_three)
            self.assertIn("Chapter 3 paragraph 2", chapter_three)
            archived = list((root / ".alice/archive/Book").glob("03 - Three (*).md"))
            self.assertEqual(len(archived), 1)
            self.assertIn("Chapter 3 paragraph 1", archived[0].read_text(encoding="utf-8"))
            chapter_two = (root / "Stories/Book/02 - Two.md").read_text(encoding="utf-8")
            self.assertNotIn("Reconciled", chapter_two)
            say = presentation.render(outcome, book="Book", chapter=1)
            self.assertIn("chapter 3", say)

    def test_second_sweep_skips_reconciled_chapters(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            self._seed(root)
            calls = []

            def fake_agent(agent, prompt, log_path, **_kwargs):
                calls.append(agent)
                log_path.parent.mkdir(parents=True, exist_ok=True)
                if agent == "duchess":
                    if "Chapter 02, one numbered paragraph" in prompt:
                        return "<CRITIQUE>VERDICT: publish</CRITIQUE>"
                    return (
                        "<CRITIQUE>\nVERDICT: revise\n- paragraph 1: references the "
                        "old key origin\n</CRITIQUE>"
                    )
                return '<EDIT paragraph="1" op="replace">Reconciled opening ' + ("fixed " * 30) + "</EDIT>"

            patches = _plan_env(root)
            with patches[4], patches[5], patches[6], patches[7], patches[8], \
                    mock.patch.object(alice_pipeline, "run_agent", side_effect=fake_agent):
                first = alice_pipeline.ripple_chapters("Book", 1)
                calls_after_first = len(calls)
                second = alice_pipeline.ripple_chapters("Book", 1)
            self.assertEqual(first["measurements"]["edited"], 1)
            # Second sweep: both chapters covered by the ledger, zero model calls.
            self.assertEqual(len(calls), calls_after_first)
            self.assertEqual(second["measurements"], {"checked": 2, "edited": 0})
            self.assertTrue(
                all(item["status"] == "consistent" for item in second["results"])
            )

    def test_ripple_with_no_downstream_chapters_is_a_clean_noop(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            self._seed(root)
            patches = _plan_env(root)
            with patches[4], patches[5], patches[6], patches[7], patches[8], \
                    mock.patch.object(alice_pipeline, "run_agent") as agent:
                outcome = alice_pipeline.ripple_chapters("Book", 3)
            self.assertEqual(outcome["code"], "RIPPLE_EMPTY")
            agent.assert_not_called()


class RevisionDeltaTests(unittest.TestCase):
    def test_delta_shows_changed_passages_only(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            archive = root / ".alice/archive/Book"
            archive.mkdir(parents=True)
            (archive / "01 - One (20260702T090000Z).md").write_text(
                "Same paragraph.\n\nThe father gave her the key when she was eight.\n\nAlso same.\n",
                encoding="utf-8",
            )
            current = "Same paragraph.\n\nElias gave her his key forty years ago.\n\nAlso same.\n"
            with mock.patch.object(alice_pipeline, "ARCHIVE", root / ".alice/archive"):
                delta = alice_pipeline._revision_delta("Book", 1, "One", current)
            self.assertIn("father gave her the key", delta)
            self.assertIn("Elias gave her his key", delta)
            self.assertNotIn("Also same", delta)

    def test_no_archive_or_no_change_returns_none(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            with mock.patch.object(alice_pipeline, "ARCHIVE", root / ".alice/archive"):
                self.assertIsNone(alice_pipeline._revision_delta("Book", 1, "One", "text"))
            archive = root / ".alice/archive/Book"
            archive.mkdir(parents=True)
            (archive / "01 - One (20260702T090000Z).md").write_text("Same.\n", encoding="utf-8")
            with mock.patch.object(alice_pipeline, "ARCHIVE", root / ".alice/archive"):
                self.assertIsNone(alice_pipeline._revision_delta("Book", 1, "One", "Same.\n"))


class LastRevisedChapterTests(unittest.TestCase):
    def test_newest_archive_stamp_wins(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            archive = root / ".alice/archive/Book"
            archive.mkdir(parents=True)
            (archive / "02 - Two (20260701T090000Z).md").write_text("old", encoding="utf-8")
            (archive / "01 - One (20260702T120000Z).md").write_text("new", encoding="utf-8")
            with mock.patch.object(intent, "ARCHIVE", root / ".alice/archive"):
                self.assertEqual(intent.last_revised_chapter("Book"), 1)
                self.assertIsNone(intent.last_revised_chapter("Other"))


if __name__ == "__main__":
    unittest.main()
