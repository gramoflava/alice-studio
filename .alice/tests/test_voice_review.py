import _bootstrap  # noqa: F401 — example-registry env, before any alice_studio import
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from alice_studio import voice_review as alice_voice_review
from alice_studio import pipeline as alice_pipeline


class VoiceReviewTests(unittest.TestCase):
    def test_review_packet_preserves_source_lines_and_embeds_candidate(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve()
            source = root / "source.md"
            source.write_text(
                "first rhyme line\nsecond measured line\nthird rhyme line\n",
                encoding="utf-8",
            )
            pack = root / "Voice - Test.md"
            pack.write_text(
                "---\nname: voice-test\nstatus: candidate\n---\n\n"
                "# Test Voice\n",
                encoding="utf-8",
            )

            with mock.patch.object(alice_voice_review, "ROOT", root), mock.patch.object(alice_pipeline, "ROOT", root):
                packet = alice_voice_review.build_review_packet(
                    "source.md", "voice-test"
                )

            self.assertIn("Status: candidate", packet)
            self.assertIn("Median words per non-empty line:", packet)
            self.assertIn(
                "first rhyme line\nsecond measured line\nthird rhyme line",
                packet,
            )
            self.assertIn("name: voice-test", packet)

    def test_explicit_approval_promotes_candidate_without_changing_its_body(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve()
            pack = root / "Voice - Test.md"
            sections = "\n".join(
                (
                    "## Voice fingerprint",
                    "## Shared contract",
                    "## Hatter — first-pass criteria",
                    "## Hare — co-author criteria",
                    "## Research triggers",
                    "## Avoid",
                )
            )
            body = " ".join(f"word{number}" for number in range(410))
            pack.write_text(
                "---\nname: voice-test\nstatus: candidate\n---\n\n"
                "# Preserve This Body\n"
                + sections
                + "\n"
                + body,
                encoding="utf-8",
            )

            with mock.patch.object(alice_voice_review, "ROOT", root), mock.patch.object(alice_pipeline, "ROOT", root):
                result = alice_voice_review.approve_voice("voice-test")

            self.assertEqual(result, pack)
            content = pack.read_text(encoding="utf-8")
            self.assertIn("status: approved", content)
            self.assertIn("# Preserve This Body", content)

    def test_approval_refuses_a_malformed_candidate(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp).resolve()
            pack = root / "Voice - Broken.md"
            pack.write_text(
                "---\nname: voice-broken\nstatus: candidate\n---\n\nToo short.\n",
                encoding="utf-8",
            )
            with mock.patch.object(alice_voice_review, "ROOT", root), mock.patch.object(alice_pipeline, "ROOT", root):
                with self.assertRaisesRegex(
                    alice_voice_review.PipelineError, "400"
                ):
                    alice_voice_review.approve_voice("voice-broken")


if __name__ == "__main__":
    unittest.main()
