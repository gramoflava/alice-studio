import _bootstrap  # noqa: F401 — example-registry env, before any alice_studio import
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from alice_studio import new_story, pipeline, reset_story


class ResetStoryTests(unittest.TestCase):
    def test_dry_run_reports_all_book_artifacts_without_deleting(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            paths = [
                root / "Stories/Bee/01 - Start.md",
                root / "Bibles/Bee.md",
                root / ".alice/work/Bee/Chapter 01/Brief.md",
                root / ".alice/archive/Revisions/Bee/r1/old.md",
                root / "working/Bee/legacy.md",
                root / "Archive/Bee/old.md",
            ]
            for path in paths:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text("x", encoding="utf-8")
            intake = root / ".alice/work/Intakes/bee-123.json"
            intake.parent.mkdir(parents=True, exist_ok=True)
            intake.write_text(json.dumps({"book": "Bee"}), encoding="utf-8")
            with _patched_root(root):
                outcome = reset_story.reset_story("Bee")
            self.assertEqual(outcome["outcome"], "dry_run")
            self.assertIn("Stories/Bee", outcome["removed"])
            self.assertIn("Bibles/Bee.md", outcome["removed"])
            self.assertIn(".alice/work/Bee", outcome["removed"])
            self.assertIn(".alice/work/Intakes/bee-123.json", outcome["removed"])
            for path in paths + [intake]:
                self.assertTrue(path.exists())

    def test_confirmed_reset_deletes_only_the_named_book(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            bee = root / "Stories/Bee/01 - Start.md"
            other = root / "Stories/Other/01 - Start.md"
            bible = root / "Bibles/Bee.md"
            work = root / ".alice/work/Bee/Chapter 01/Brief.md"
            for path in (bee, other, bible, work):
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text("x", encoding="utf-8")
            with _patched_root(root):
                outcome = reset_story.reset_story("Bee", yes=True)
            self.assertEqual(outcome["outcome"], "reset")
            self.assertFalse((root / "Stories/Bee").exists())
            self.assertFalse(bible.exists())
            self.assertFalse((root / ".alice/work/Bee").exists())
            self.assertTrue(other.exists())


class _patched_root:
    def __init__(self, root: Path):
        self.root = root
        self.patches = [
            mock.patch.object(pipeline, "ROOT", root),
            mock.patch.object(pipeline, "STORIES", root / "Stories"),
            mock.patch.object(pipeline, "BIBLES", root / "Bibles"),
            mock.patch.object(pipeline, "WORKING", root / ".alice/work"),
            mock.patch.object(pipeline, "ARCHIVE", root / ".alice/archive"),
            mock.patch.object(pipeline, "LEGACY_WORKING", root / "working"),
            mock.patch.object(new_story, "ROOT", root),
            mock.patch.object(new_story, "WORKING", root / ".alice/work"),
            mock.patch.object(reset_story, "ROOT", root),
            mock.patch.object(reset_story, "STORIES", root / "Stories"),
            mock.patch.object(reset_story, "BIBLES", root / "Bibles"),
            mock.patch.object(reset_story, "WORKING", root / ".alice/work"),
            mock.patch.object(reset_story, "ARCHIVE", root / ".alice/archive"),
            mock.patch.object(reset_story, "LEGACY_WORKING", root / "working"),
        ]

    def __enter__(self):
        for patch in self.patches:
            patch.start()
        return self

    def __exit__(self, exc_type, exc, tb):
        for patch in reversed(self.patches):
            patch.stop()
        return False


if __name__ == "__main__":
    unittest.main()
