import _bootstrap  # noqa: F401 — example-registry env, before any alice_studio import
import unittest

from alice_studio.presentation import humanize, render


LEAKS = ("run_id", "alice.outcome", "alice.intake", "{", "}", "_GATE", "PIPELINE_", "schema")


class HumanizeTests(unittest.TestCase):
    def _assert_no_leaks(self, text):
        for token in LEAKS:
            self.assertNotIn(token, text, f"writer-facing text leaked {token!r}: {text!r}")

    def test_published_reads_as_a_friendly_sentence(self):
        outcome = {
            "schema": "alice.outcome/v1",
            "outcome": "published",
            "run_id": "20260626T174630575753Z",
            "message": "published Stories/Bee/02 - Free Flight.md",
            "measurements": {"word_count": 2316},
            "transaction": ".alice/work/Bee/Chapter 02",
        }
        text = render(outcome)
        self.assertIn('Chapter 2, "Free Flight" is done', text)
        self.assertIn("2,300 words", text)
        self.assertIn("keep going", text)
        self._assert_no_leaks(text)

    def test_length_review_offers_plain_choices_without_ids(self):
        outcome = {
            "outcome": "review_required",
            "code": "LENGTH_GATE",
            "run_id": "abc",
            "message": "Hare Candidate.md remains short (1650/1800)",
            "measurements": {"words": 1650, "minimum": 1800},
            "transaction": ".alice/work/Bee/Chapter 02",
        }
        human = humanize(outcome)
        self.assertIn("short", human["say"])
        self.assertEqual(
            human["choices"], ["expand it", "accept this length", "rewrite it", "scrap it"]
        )
        self._assert_no_leaks(render(outcome))

    def test_style_review_is_friendly(self):
        outcome = {
            "outcome": "review_required",
            "code": "STYLE_GATE",
            "transaction": ".alice/work/Bee/Chapter 03",
        }
        text = render(outcome)
        self.assertIn("rough patches", text)
        self.assertIn("accept as is", text)
        self._assert_no_leaks(text)

    def test_plan_and_voice_questions_speak_plainly(self):
        plan = {
            "outcome": "ready",
            "operation": "new_story_plan",
            "book": "Bee",
            "chapters": [
                {"number": 1, "title": "First Buzz"},
                {"number": 2, "title": "Free Flight"},
                {"number": 3, "title": "Final Circuit"},
            ],
        }
        text = render(plan)
        self.assertIn('"Bee" is planned — 3 chapters', text)
        self.assertIn("First Buzz, Free Flight, Final Circuit", text)
        self._assert_no_leaks(text)

        intake = {
            "outcome": "needs_input",
            "operation": "new_story_intake",
            "book": "Bee",
            "available_voices": ["voice-reflective-travel", "voice-sci-fi-action"],
        }
        text = render(intake)
        self.assertIn("Reflective Travel or Sci Fi Action", text)
        self._assert_no_leaks(text)

    def test_blocked_missing_bible_is_humanized(self):
        outcome = {
            "outcome": "blocked",
            "code": "PIPELINE_BLOCKED",
            "message": "missing Story Bible: /x/Bibles/Bee.md",
        }
        text = render(outcome)
        self.assertIn("don't have a plan", text)
        self._assert_no_leaks(text)


if __name__ == "__main__":
    unittest.main()
