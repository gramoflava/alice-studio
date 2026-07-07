import _bootstrap  # noqa: F401 — example-registry env, before any alice_studio import
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from alice_studio import pipeline, respond

PUBLISHED = {"schema": "alice.outcome/v1", "outcome": "published", "message": "Stories/Bee/01 - First Buzz.md", "measurements": {"word_count": 2100}}
REVIEW = {
    "schema": "alice.outcome/v1", "outcome": "review_required", "code": "LENGTH_GATE",
    "transaction": "work/Bee/Chapter 03", "run_id": "run-3", "actions": ["retry_hare", "lower_minimum", "discard"],
    "measurements": {"words": 1500},
}


class BookLoopTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.working = Path(temp.name)
        for target, attribute, value in ((pipeline, "WORKING", self.working),):
            patcher = mock.patch.object(target, attribute, value)
            patcher.start()
            self.addCleanup(patcher.stop)

    def _marker(self):
        path = self.working / "Bee" / "BookRun.json"
        return json.loads(path.read_text(encoding="utf-8")) if path.is_file() else None

    def test_write_book_on_new_story_writes_only_the_pilot_chapter(self):
        with mock.patch.object(respond, "_run_chapter_outcome", return_value=dict(PUBLISHED)) as run, \
                mock.patch.object(respond.intent, "last_written_chapter", return_value=None), \
                mock.patch.object(respond.intent, "next_incomplete_chapter", return_value=1):
            text = respond.write_book_human("Bee")
        run.assert_called_once_with("Bee", 1)
        self.assertIn("first chapter", text.lower())
        self.assertIn("keep going", text)
        self.assertEqual(self._marker()["stage"], "pilot")

    def test_keep_going_after_pilot_writes_the_rest_and_clears_the_marker(self):
        (self.working / "Bee").mkdir(parents=True)
        (self.working / "Bee" / "BookRun.json").write_text(
            json.dumps({"schema": "alice.bookrun/v1", "stage": "pilot"}), encoding="utf-8"
        )
        with mock.patch.object(respond, "_run_chapter_outcome", return_value=dict(PUBLISHED)) as run, \
                mock.patch.object(respond.intent, "last_written_chapter", return_value=1), \
                mock.patch.object(respond.intent, "next_incomplete_chapter", side_effect=[2, None]):
            text = respond.continue_human("Bee")
        run.assert_called_once_with("Bee", None)
        self.assertIn("whole book", text)
        self.assertIsNone(self._marker())

    def test_write_book_all_skips_the_pilot_pause(self):
        with mock.patch.object(respond, "_run_chapter_outcome", return_value=dict(PUBLISHED)) as run, \
                mock.patch.object(respond.intent, "active_book", return_value="Bee"), \
                mock.patch.object(respond.intent, "last_written_chapter", return_value=None), \
                mock.patch.object(respond.intent, "next_incomplete_chapter", side_effect=[1, None]):
            text = respond.dispatch(["write-book", "Bee", "all"])
        run.assert_called_once_with("Bee", None)
        self.assertIn("whole book", text)
        self.assertIsNone(self._marker())

    def test_mid_book_checkpoint_pauses_and_keeps_the_marker(self):
        (self.working / "Bee").mkdir(parents=True)
        (self.working / "Bee" / "BookRun.json").write_text(
            json.dumps({"schema": "alice.bookrun/v1", "stage": "book"}), encoding="utf-8"
        )
        with mock.patch.object(respond, "_run_chapter_outcome", return_value=dict(REVIEW)), \
                mock.patch.object(respond.intent, "last_written_chapter", return_value=2), \
                mock.patch.object(respond.intent, "next_incomplete_chapter", return_value=3):
            text = respond.continue_human("Bee")
        self.assertIn("short", text)
        self.assertEqual(self._marker()["stage"], "book")

    def test_resolving_a_checkpoint_resumes_the_book_run(self):
        (self.working / "Bee").mkdir(parents=True)
        (self.working / "Bee" / "BookRun.json").write_text(
            json.dumps({"schema": "alice.bookrun/v1", "stage": "book"}), encoding="utf-8"
        )
        pending = dict(REVIEW)
        with mock.patch.object(respond, "_run_chapter_outcome", return_value=dict(PUBLISHED)) as run, \
                mock.patch.object(respond, "resolve_checkpoint", return_value={"outcome": "ready", "actions": ["run_chapter"]}), \
                mock.patch.object(respond.intent, "pending_checkpoint", return_value=pending), \
                mock.patch.object(respond.intent, "next_incomplete_chapter", side_effect=[None]):
            text = respond.reply_human("Bee", "give it another pass")
        run.assert_called_once_with("Bee", None)
        self.assertIn("whole book", text)

    def test_continue_without_marker_writes_one_chapter(self):
        with mock.patch.object(respond, "_run_chapter_outcome", return_value=dict(PUBLISHED)) as run, \
                mock.patch.object(respond.intent, "last_written_chapter", return_value=1), \
                mock.patch.object(respond.intent, "next_incomplete_chapter", return_value=2):
            respond.continue_human("Bee")
        run.assert_called_once_with("Bee", 2)
