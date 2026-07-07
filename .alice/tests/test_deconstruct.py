import _bootstrap  # noqa: F401 — example-registry env, before any alice_studio import
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from alice_studio import deconstruct as alice_deconstruct
from alice_studio.deconstruct import ensure_bible_contract, ordered_chapters


class DeconstructionTests(unittest.TestCase):
    def test_contract_header_is_added_without_rewriting_plans(self):
        source = """# Book
Voice pack: voice-test
## Canon and World Rules
Facts.
### Chapter 01 — Start
"""
        result = ensure_bible_contract(source, "voice-test")
        self.assertIn("## Reconstruction Intent", result)
        self.assertIn("### Objective Source Traits", result)
        self.assertIn("### Chapter 01 — Start", result)

    def test_orders_numbered_chapters_and_excludes_bible(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve()
            (root / "02 - End.md").write_text("end", encoding="utf-8")
            (root / "01 - Start.md").write_text("start", encoding="utf-8")
            (root / "Story Bible.md").write_text("metadata", encoding="utf-8")
            chapters = ordered_chapters(root)
            self.assertEqual(
                [(chapter.number, chapter.title) for chapter in chapters],
                [(1, "Start"), (2, "End")],
            )

    def test_mocked_full_deconstruction_writes_one_bible_and_cleans_working(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve()
            source = root / "Source"
            source.mkdir()
            (source / "01 - Start.md").write_text("start event", encoding="utf-8")
            (source / "02 - End.md").write_text("end event", encoding="utf-8")
            stories = root / "Stories"
            working = root / "working"

            bible = """# Story Bible: New Book
Status: needs review
Voice pack: voice-test
## Reconstruction Intent
Rewrite.
## Voice
### Objective Source Traits
Traits.
### New Voice Directive
Directive.
## Canon and World Rules
Facts.
## Characters and Relationships
People.
## Timeline and Current State
State.
## Unresolved Threads
Threads.
## Detailed Chapter Plan
### Chapter 01 — Start
- Status: planned
### Chapter 02 — End
- Status: planned
## Chapters
"""

            def fake_agent(agent, prompt, log_path):
                if agent == "caterpillar":
                    return "<EXTRACTION_ARTIFACT>facts</EXTRACTION_ARTIFACT>"
                return f"<BIBLE_ARTIFACT>{bible}</BIBLE_ARTIFACT>"

            with mock.patch.object(alice_deconstruct, "ROOT", root), mock.patch.object(
                alice_deconstruct, "STORIES", stories
            ), mock.patch.object(
                alice_deconstruct, "BIBLES", root / "Bibles"
            ), mock.patch.object(alice_deconstruct, "WORKING", working), mock.patch.object(
                alice_deconstruct, "available_voice_packs", return_value=["voice-test"]
            ), mock.patch.object(alice_deconstruct, "run_agent", side_effect=fake_agent):
                result = alice_deconstruct.deconstruct(
                    "Source", "New Book", "voice-test"
                )

            self.assertTrue(result.is_file())
            self.assertFalse((working / "New Book" / "Deconstruction").exists())
            self.assertTrue(source.exists())


if __name__ == "__main__":
    unittest.main()
