import _bootstrap  # noqa: F401 — example-registry env, before any alice_studio import
import json
import os
import tempfile
import time
import unittest
import urllib.error
from pathlib import Path
from unittest import mock

from alice_studio import layout, pipeline, studio


class RuntimeSeamTests(unittest.TestCase):
    def test_root_studio_compiles_hidden_adapters_and_is_fresh(self):
        # Compile into a sandbox: the suite must never rewrite the repo's real
        # generated adapters (or the author's manifest) from the example config.
        with tempfile.TemporaryDirectory() as temp:
            opencode = Path(temp) / ".opencode"
            manifest = Path(temp) / "generated-manifest.json"
            with mock.patch.object(studio, "OPENCODE", opencode), \
                    mock.patch.object(studio, "MANIFEST", manifest):
                stale_agent = opencode / "agents" / "obsolete-helper.md"
                stale_agent.parent.mkdir(parents=True, exist_ok=True)
                stale_agent.write_text("stale", encoding="utf-8")
                stale_voice = opencode / "skills" / "voice-obsolete"
                stale_voice.mkdir(parents=True, exist_ok=True)
                (stale_voice / "SKILL.md").write_text("stale", encoding="utf-8")
                fingerprint = studio.compile_adapters()
                self.assertEqual(len(fingerprint), 64)
                self.assertTrue(studio.adapters_are_fresh())
                self.assertIn("model: omlx/", (opencode / "agents" / "hare.md").read_text())
                self.assertTrue((opencode / "skills" / "voice-sci-fi-action" / "SKILL.md").is_file())
                self.assertFalse(stale_agent.exists())
                self.assertFalse(stale_voice.exists())
                config = json.loads((opencode / "opencode.json").read_text())
                options = config["provider"]["omlx"]["options"]
                self.assertEqual(options["apiKey"], "{env:OMLX_API_KEY}")
                models = config["provider"]["omlx"]["models"]
                gemma = models["gemma-4-26b-a4b-it-4bit"]["limit"]
                qwen = models["Qwen3.6-27B-mxfp4"]["limit"]
                self.assertEqual(gemma, {"context": 13800, "output": 1800})
                self.assertEqual(qwen, {"context": 22096, "output": 4096})
                self.assertTrue(config["compaction"]["auto"])

    def test_stale_complete_manifest_is_marked_orphaned(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            stories = root / "Stories"
            working = root / ".alice/work"
            working.mkdir(parents=True)
            manifest = working / "Book/Manifest.json"
            manifest.parent.mkdir()
            manifest.write_text(json.dumps({"chapters": {"01": {"status": "complete"}}}))
            with mock.patch.object(pipeline, "ROOT", root), mock.patch.object(pipeline, "STORIES", stories):
                pipeline.reconcile_manifest("Book", [(1, "Missing")], working / "Book")
            data = json.loads(manifest.read_text())
            self.assertEqual(data["chapters"]["01"]["status"], "orphaned")

    def test_global_lease_rejects_live_owner_and_recovers_dead_owner(self):
        with tempfile.TemporaryDirectory() as temp:
            lease = Path(temp) / ".omlx.lease"
            lease.write_text(json.dumps({"pid": os.getpid()}))
            with self.assertRaisesRegex(pipeline.PipelineError, "owns oMLX"):
                pipeline.acquire_lease(lease, "test")
            lease.write_text(json.dumps({"pid": 999999}))
            acquired = pipeline.acquire_lease(lease, "test")
            self.assertEqual(acquired, lease)
            self.assertTrue(list(lease.parent.glob(".omlx.lease.stale-*")))

    def test_ninety_percent_length_exception_is_persisted(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            transaction = root / ".alice/work/Book/Chapter 01"
            transaction.mkdir(parents=True)
            (transaction / "Hare Candidate.md").write_text("word " * 1710)
            (transaction / "Hare Expansion Attempted.json").write_text("{}")
            with mock.patch.object(pipeline, "ROOT", root):
                effective = pipeline.expand_hare_once(transaction, 1800, 2200)
            self.assertEqual(effective, 1710)
            self.assertTrue((transaction / "Length Exception.json").is_file())

    def test_short_length_creates_structured_review_checkpoint(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            transaction = root / ".alice/work/Book/Chapter 01"
            transaction.mkdir(parents=True)
            (transaction / "Hare Candidate.md").write_text("word " * 1500)
            (transaction / "Hare Expansion Attempted.json").write_text("{}")
            with mock.patch.object(pipeline, "ROOT", root):
                with self.assertRaises(pipeline.ReviewRequired):
                    pipeline.expand_hare_once(transaction, 1800, 2200)
            outcome = json.loads((transaction / "Outcome.json").read_text())
            self.assertEqual(outcome["outcome"], "review_required")
            self.assertEqual(outcome["code"], "LENGTH_GATE")
            self.assertIn("retry_hare", outcome["actions"])

    def test_resolver_only_accepts_current_checkpoint_and_clears_candidate(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            transaction = root / ".alice/work/Book/Chapter 01"
            transaction.mkdir(parents=True)
            (transaction / "Hare Candidate.md").write_text("candidate")
            (transaction / "Outcome.json").write_text(json.dumps({
                "outcome": "review_required", "run_id": "check-1", "actions": ["retry_hare"],
            }))
            with mock.patch.object(pipeline, "ROOT", root), mock.patch.object(pipeline, "WORKING", root / ".alice/work"):
                outcome = pipeline.resolve_checkpoint("Book", 1, "check-1", "retry_hare")
            self.assertEqual(outcome["code"], "RETRY_HARE")
            self.assertFalse((transaction / "Hare Candidate.md").exists())

    def test_transport_failure_retries_once_with_same_role(self):
        class Response:
            def __enter__(self):
                return self

            def __exit__(self, *_args):
                return False

            def read(self):
                return json.dumps({"model": studio.load_studio().role("hare").model_id, "choices": [{"message": {"content": "ok"}, "finish_reason": "stop"}]}).encode()

        with tempfile.TemporaryDirectory() as temp:
            log = Path(temp) / "hare.log"
            pipeline._run_started = time.monotonic()
            pipeline._run_calls = 0
            with mock.patch.dict(os.environ, {"OMLX_API_KEY": "test-key"}), mock.patch.object(pipeline, "prepare_model"), mock.patch.object(pipeline, "restart_omlx"), mock.patch.object(
                pipeline.urllib.request, "urlopen", side_effect=[urllib.error.URLError("offline"), Response()]
            ) as urlopen:
                self.assertEqual(pipeline.run_agent("hare", "prompt", log), "ok")
            self.assertEqual(urlopen.call_count, 2)

    def test_layout_migration_moves_bible_and_qualifies_links(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            source = root / "Stories/Book/Story Bible.md"
            source.parent.mkdir(parents=True)
            source.write_text("# Book\n\n## Chapters\n[[01 - Start]]\n")
            bibles = root / "Bibles"
            with mock.patch.object(layout, "ROOT", root), mock.patch.object(layout, "BIBLES", bibles), mock.patch.object(pipeline, "ROOT", root):
                report = layout.migrate(True)
            self.assertEqual(report[0]["book"], "Book")
            self.assertFalse(source.exists())
            self.assertIn("[[Stories/Book/01 - Start]]", (bibles / "Book.md").read_text())


if __name__ == "__main__":
    unittest.main()
