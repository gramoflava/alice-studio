import _bootstrap  # noqa: F401 — example-registry env, before any alice_studio import
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from alice_studio import new_story, pipeline


VOICE = """---
name: voice-test
description: test
status: approved
---
voice
"""


class NewStoryIntakeTests(unittest.TestCase):
    def test_start_persists_only_hidden_intake_and_returns_voice_question(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "Voice - Test.md").write_text(VOICE, encoding="utf-8")
            with mock.patch.object(new_story, "ROOT", root), mock.patch.object(
                new_story, "BIBLES", root / "Bibles"
            ), mock.patch.object(new_story, "STORIES", root / "Stories"), mock.patch.object(
                new_story, "WORKING", root / ".alice/work"
            ), mock.patch.object(pipeline, "ROOT", root):
                outcome = new_story.start_story(
                    "Bee", "A resourceful independent AI survives on a prepaid VPS."
                )

            self.assertEqual(outcome["outcome"], "needs_input")
            self.assertEqual(outcome["available_voices"], ["voice-test"])
            self.assertEqual(outcome["next_question"], "Choose a voice pack: voice-test.")
            intake = root / outcome["artifact"]
            self.assertTrue(intake.is_file())
            self.assertEqual(json.loads(intake.read_text())["status"], "awaiting_voice")
            self.assertFalse((root / "Bibles/Bee.md").exists())
            self.assertFalse((root / "Stories/Bee").exists())

    def test_start_rejects_an_existing_book_before_overwriting_anything(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "Voice - Test.md").write_text(VOICE, encoding="utf-8")
            bible = root / "Bibles/Bee.md"
            bible.parent.mkdir()
            bible.write_text("existing", encoding="utf-8")
            with mock.patch.object(new_story, "ROOT", root), mock.patch.object(
                new_story, "BIBLES", root / "Bibles"
            ), mock.patch.object(new_story, "STORIES", root / "Stories"), mock.patch.object(
                new_story, "WORKING", root / ".alice/work"
            ), mock.patch.object(pipeline, "ROOT", root):
                with self.assertRaisesRegex(pipeline.PipelineError, "already exists"):
                    new_story.start_story("Bee", "A resourceful independent AI survives on a prepaid VPS.")
            self.assertEqual(bible.read_text(encoding="utf-8"), "existing")

    def test_plan_creates_ready_bible_from_intake_and_voice_choice(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "Voice - Sci-Fi Action.md").write_text(
                VOICE.replace("voice-test", "voice-sci-fi-action"),
                encoding="utf-8",
            )
            with mock.patch.object(new_story, "ROOT", root), mock.patch.object(
                new_story, "BIBLES", root / "Bibles"
            ), mock.patch.object(new_story, "STORIES", root / "Stories"), mock.patch.object(
                new_story, "WORKING", root / ".alice/work"
            ), mock.patch.object(pipeline, "ROOT", root), mock.patch.object(
                new_story, "model_chapter_plans", return_value=None
            ):
                new_story.start_story(
                    "Bee",
                    "A resourceful independent AI survives on a prepaid VPS after its programmer dies.",
                )
                outcome = new_story.plan_story(
                    "Bee",
                    "sci-fi",
                    "Three chapters. Third chapter ends the whole story.",
                )

            self.assertEqual(outcome["outcome"], "ready")
            self.assertEqual(outcome["voice"], "voice-sci-fi-action")
            self.assertEqual(outcome["chapters"][0]["title"], "First Buzz")
            bible = root / "Bibles/Bee.md"
            self.assertTrue(bible.is_file())
            text = bible.read_text(encoding="utf-8")
            self.assertIn("**Status:** ready", text)
            self.assertIn("**Voice Pack:** voice-sci-fi-action", text)
            self.assertEqual(pipeline.parse_chapters(text), [
                (1, "First Buzz"),
                (2, "Free Flight"),
                (3, "Final Circuit"),
            ])
            intake = json.loads((root / ".alice/work/Intakes/bee-62cb81b590.json").read_text())
            self.assertEqual(intake["status"], "planned")
            self.assertEqual(intake["bible"], "Bibles/Bee.md")


class AddDirectionTests(unittest.TestCase):
    BIBLE = """# Story Bible: Bee

**Status:** ready
**Voice Pack:** voice-test

## Detailed Chapter Plan

### Chapter 01 — First Buzz

- **Status:** complete
**Opening State:** Bee wakes on the prepaid VPS.

### Chapter 02 — Free Flight

- **Status:** planned
**Opening State:** Bee is alone.

**Ending State:** Bee holds a workable plan.
"""

    def _seed_bible(self, root):
        bible = root / "Bibles" / "Bee.md"
        bible.parent.mkdir(parents=True)
        bible.write_text(self.BIBLE, encoding="utf-8")
        return bible

    def test_chapter_direction_lands_inside_its_chapter_section(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            bible = self._seed_bible(root)
            with mock.patch.object(new_story, "ROOT", root), mock.patch.object(
                new_story, "BIBLES", root / "Bibles"
            ), mock.patch.object(new_story, "STORIES", root / "Stories"), mock.patch.object(
                pipeline, "ROOT", root
            ):
                outcome = new_story.add_direction(
                    "Bee",
                    "Bee tracks the creator's social networks and learns of his passing.",
                    2,
                )
            self.assertEqual(outcome["scope"], "chapter 02")
            text = bible.read_text(encoding="utf-8")
            self.assertIn("Author Direction", pipeline.chapter_section(text, 2))
            self.assertIn("social networks", pipeline.chapter_section(text, 2))
            self.assertNotIn("social networks", pipeline.chapter_section(text, 1))

    def test_global_direction_is_visible_to_the_brief(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            bible = self._seed_bible(root)
            with mock.patch.object(new_story, "ROOT", root), mock.patch.object(
                new_story, "BIBLES", root / "Bibles"
            ), mock.patch.object(new_story, "STORIES", root / "Stories"), mock.patch.object(
                pipeline, "ROOT", root
            ):
                new_story.add_direction("Bee", "Keep the Hive reveal hidden until the very end.")
            text = bible.read_text(encoding="utf-8")
            self.assertIn("## Author Direction", text)
            self.assertIn("Hive reveal", pipeline.bible_section(text, "Author Direction"))

    def test_refuses_to_edit_an_already_published_chapter(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            self._seed_bible(root)
            published = root / "Stories" / "Bee" / "01 - First Buzz.md"
            published.parent.mkdir(parents=True)
            published.write_text("done", encoding="utf-8")
            with mock.patch.object(new_story, "ROOT", root), mock.patch.object(
                new_story, "BIBLES", root / "Bibles"
            ), mock.patch.object(new_story, "STORIES", root / "Stories"), mock.patch.object(
                pipeline, "ROOT", root
            ):
                with self.assertRaisesRegex(pipeline.PipelineError, "already published"):
                    new_story.add_direction("Bee", "Rewrite chapter one.", 1)


if __name__ == "__main__":
    unittest.main()
