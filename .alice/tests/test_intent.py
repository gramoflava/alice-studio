import _bootstrap  # noqa: F401 — example-registry env, before any alice_studio import
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from alice_studio import intent


class MapChoiceTests(unittest.TestCase):
    LENGTH = ["lower_minimum", "retry_hare", "restart_from_brief", "discard"]
    STYLE = ["retry_hare", "restart_from_brief", "accept_style_exception", "discard"]

    def test_scrap_maps_to_discard(self):
        self.assertEqual(intent.map_choice("scrap it", self.LENGTH), ("discard", None))

    def test_make_it_longer_maps_to_retry_on_a_length_gate(self):
        self.assertEqual(intent.map_choice("can you make it longer", self.LENGTH), ("retry_hare", None))

    def test_rewrite_maps_to_restart_from_brief(self):
        self.assertEqual(
            intent.map_choice("just rewrite it from scratch", self.STYLE),
            ("restart_from_brief", None),
        )

    def test_accept_on_style_gate_keeps_as_written(self):
        self.assertEqual(
            intent.map_choice("it's fine, leave it", self.STYLE),
            ("accept_style_exception", None),
        )

    def test_accept_on_length_gate_lowers_minimum_to_current_words(self):
        self.assertEqual(
            intent.map_choice("keep it as is", self.LENGTH, {"words": 1650}),
            ("lower_minimum", "1650"),
        )

    def test_unrecognized_reply_returns_none(self):
        self.assertIsNone(intent.map_choice("hmm, not sure", self.LENGTH))


class ContextInferenceTests(unittest.TestCase):
    def test_next_incomplete_chapter_skips_published(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            bibles = root / "Bibles"
            stories = root / "Stories" / "Bee"
            bibles.mkdir(parents=True)
            stories.mkdir(parents=True)
            (bibles / "Bee.md").write_text(
                "### Chapter 01 — First Buzz\n### Chapter 02 — Free Flight\n",
                encoding="utf-8",
            )
            (stories / "01 - First Buzz.md").write_text("done", encoding="utf-8")
            with mock.patch.object(intent, "BIBLES", bibles), mock.patch.object(
                intent, "STORIES", root / "Stories"
            ):
                self.assertEqual(intent.next_incomplete_chapter("Bee"), 2)

    def test_pending_checkpoint_finds_the_lowest_awaiting_chapter(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            work = root / ".alice" / "work" / "Bee"
            (work / "Chapter 03").mkdir(parents=True)
            (work / "Chapter 03" / "Outcome.json").write_text(
                json.dumps(
                    {
                        "outcome": "review_required",
                        "code": "STYLE_GATE",
                        "transaction": ".alice/work/Bee/Chapter 03",
                    }
                ),
                encoding="utf-8",
            )
            with mock.patch.object(intent, "WORKING", root / ".alice" / "work"):
                pending = intent.pending_checkpoint("Bee")
            self.assertIsNotNone(pending)
            self.assertEqual(pending["code"], "STYLE_GATE")


if __name__ == "__main__":
    unittest.main()
