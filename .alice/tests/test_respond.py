import _bootstrap  # noqa: F401 — example-registry env, before any alice_studio import
import contextlib
import io
import unittest
from unittest import mock

from alice_studio import cli, respond


class RespondExitCodeTests(unittest.TestCase):
    def test_internal_error_keeps_the_sentence_but_exits_nonzero(self):
        # A background or looping shell must see the failure in the exit code;
        # the writer still gets one friendly line, never a traceback.
        buffer = io.StringIO()
        with mock.patch.object(respond, "dispatch", side_effect=RuntimeError("boom")), \
                contextlib.redirect_stdout(buffer):
            status = cli.main(["respond", "status"])
        self.assertEqual(status, 1)
        self.assertIn("something went wrong", buffer.getvalue())
        self.assertNotIn("Traceback", buffer.getvalue())

    def test_healthy_respond_exits_zero(self):
        buffer = io.StringIO()
        with mock.patch.object(respond, "dispatch", return_value="All good."), \
                contextlib.redirect_stdout(buffer):
            status = cli.main(["respond", "status"])
        self.assertEqual(status, 0)
        self.assertIn("All good.", buffer.getvalue())


class DispatchTests(unittest.TestCase):
    def setUp(self):
        # A healthy studio by default; preflight behavior has its own tests in
        # test_doctor. Individual tests re-patch to simulate a sick studio.
        patcher = mock.patch.object(respond.doctor, "preflight", return_value=None)
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_status_with_no_story_is_friendly(self):
        with mock.patch.object(respond.intent, "active_book", return_value=None):
            self.assertIn("No story in progress", respond.dispatch(["status"]))

    def test_status_reports_the_next_chapter(self):
        with mock.patch.object(respond.intent, "active_book", return_value="Bee"), \
            mock.patch.object(respond.intent, "pending_checkpoint", return_value=None), \
            mock.patch.object(respond.intent, "next_incomplete_chapter", return_value=2):
            text = respond.dispatch(["status"])
            self.assertIn('"Bee"', text)
            self.assertIn("chapter 2", text)

    def test_start_renders_the_voice_question(self):
        outcome = {
            "outcome": "needs_input",
            "operation": "new_story_intake",
            "book": "Bee",
            "available_voices": ["voice-reflective-travel", "voice-sci-fi-action"],
        }
        with mock.patch.object(respond, "start_story", return_value=outcome):
            text = respond.dispatch(["start", "Bee", "A small AI outlives its maker."])
            self.assertIn("writing voice", text)
            self.assertNotIn("{", text)

    def test_direction_for_a_chapter_renders_confirmation(self):
        outcome = {
            "outcome": "ready",
            "operation": "add_direction",
            "book": "Bee",
            "scope": "chapter 02",
            "transaction": ".alice/work/Bee/Chapter 02",
        }
        with mock.patch.object(respond, "add_direction", return_value=outcome) as merge:
            text = respond.dispatch(["direction", "Bee", "It tracks his socials.", "2"])
            merge.assert_called_once_with("Bee", "It tracks his socials.", 2)
            self.assertIn("chapter 2", text)

    def test_direction_without_book_falls_back_to_active_story(self):
        # A confused director can omit the book; recover it like continue/write.
        outcome = {"outcome": "ready", "operation": "add_direction", "book": "Bee"}
        with mock.patch.object(respond.intent, "active_book", return_value="Bee"), \
                mock.patch.object(respond, "add_direction", return_value=outcome) as merge:
            respond.dispatch(["direction", "", "Make the ending darker.", "3"])
            merge.assert_called_once_with("Bee", "Make the ending darker.", 3)

    def test_direction_with_no_active_story_is_friendly(self):
        with mock.patch.object(respond.intent, "active_book", return_value=None):
            text = respond.dispatch(["direction", "", "anything"])
            self.assertIn("No story in progress", text)

    def test_revise_defaults_to_last_written_chapter(self):
        outcome = {
            "outcome": "revised", "operation": "revise", "book": "Bee",
            "title": "Final Circuit", "measurements": {"word_count": 1850, "edits": 2},
        }
        with mock.patch.object(respond.intent, "active_book", return_value="Bee"), \
                mock.patch.object(respond.intent, "last_written_chapter", return_value=3), \
                mock.patch.object(respond.pipeline, "revise_chapter", return_value=outcome) as revise:
            text = respond.dispatch(["revise", "", "cut the technical bit at the end"])
            revise.assert_called_once_with("Bee", 3, "cut the technical bit at the end")
            self.assertIn("revised", text.lower())

    def test_revise_with_no_written_chapters_is_friendly(self):
        with mock.patch.object(respond.intent, "active_book", return_value="Bee"), \
                mock.patch.object(respond.intent, "last_written_chapter", return_value=None):
            text = respond.dispatch(["revise", "Bee", "anything"])
            self.assertIn("no written chapters", text.lower())

    def test_reply_maps_natural_words_and_resolves_without_an_id(self):
        pending = {
            "outcome": "review_required",
            "code": "LENGTH_GATE",
            "run_id": "rid-123",
            "actions": ["lower_minimum", "retry_hare", "restart_from_brief", "discard"],
            "measurements": {"words": 1650, "minimum": 1800},
            "transaction": ".alice/work/Bee/Chapter 03",
        }
        resolved = {"outcome": "discarded", "transaction": ".alice/work/Bee/Chapter 03"}
        with mock.patch.object(respond.intent, "active_book", return_value="Bee"), \
            mock.patch.object(respond.intent, "pending_checkpoint", return_value=pending), \
            mock.patch.object(respond, "resolve_checkpoint", return_value=resolved) as resolver:
            text = respond.dispatch(["reply", "scrap it"])
            resolver.assert_called_once_with("Bee", 3, "rid-123", "discard", None)
            self.assertIn("scrapped", text)

    def test_reply_with_no_pending_decision_is_gentle(self):
        with mock.patch.object(respond.intent, "active_book", return_value="Bee"), \
            mock.patch.object(respond.intent, "pending_checkpoint", return_value=None):
            self.assertIn("nothing waiting", respond.dispatch(["reply", "expand it"]))


if __name__ == "__main__":
    unittest.main()
