import _bootstrap  # noqa: F401 — example-registry env, before any alice_studio import
import json
import os
import tempfile
import unittest
import urllib.error
from pathlib import Path
from unittest import mock

from alice_studio import doctor, pipeline

EXAMPLE_IDS = {"gemma-4-26b-a4b-it-4bit", "gpt-oss-20b-MXFP4-Q8", "Qwen3.6-27B-mxfp4"}


class DoctorChecksTests(unittest.TestCase):
    def test_missing_config_yields_setup_sentence(self):
        with mock.patch.dict(os.environ, {"ALICE_STUDIO_TOML": "/nonexistent/Studio.toml"}):
            checks = doctor.run_checks()
            self.assertFalse(checks[0]["ok"])
            self.assertEqual(checks[0]["say"], doctor.SETUP_SENTENCE)
            self.assertEqual(doctor.preflight(), doctor.SETUP_SENTENCE)

    def test_missing_key_yields_key_sentence(self):
        with mock.patch.dict(os.environ, {"OMLX_API_KEY": ""}):
            self.assertEqual(doctor.preflight(), doctor.KEY_SENTENCE)

    def test_unreachable_server_yields_server_sentence(self):
        with mock.patch.object(
            doctor, "_served_model_ids",
            side_effect=urllib.error.URLError("connection refused"),
        ):
            self.assertEqual(doctor.preflight(), doctor.SERVER_SENTENCE)

    def test_missing_model_names_the_roles_it_serves(self):
        served = EXAMPLE_IDS - {"Qwen3.6-27B-mxfp4"}
        with tempfile.TemporaryDirectory() as temp, \
                mock.patch.object(doctor, "_served_model_ids", return_value=served), \
                mock.patch.object(pipeline, "WORKING", Path(temp)):
            failing = [check for check in doctor.run_checks(deep=True) if not check["ok"]]
            self.assertEqual(len(failing), 1)
            self.assertEqual(failing[0]["check"], "models")
            self.assertIn("Qwen3.6-27B-mxfp4", failing[0]["say"])
            self.assertIn("hare", failing[0]["say"])

    def test_healthy_studio_is_ready(self):
        with tempfile.TemporaryDirectory() as temp, \
                mock.patch.object(doctor, "_served_model_ids", return_value=EXAMPLE_IDS), \
                mock.patch.object(pipeline, "WORKING", Path(temp)):
            outcome = doctor.outcome(deep=True)
            self.assertEqual(outcome["outcome"], "ready")
            self.assertIsNone(doctor.preflight())

    def test_live_lease_reports_busy(self):
        with tempfile.TemporaryDirectory() as temp, \
                mock.patch.object(doctor, "_served_model_ids", return_value=EXAMPLE_IDS), \
                mock.patch.object(pipeline, "WORKING", Path(temp)):
            lease = Path(temp) / ".omlx.lease"
            lease.write_text(json.dumps({"pid": os.getpid()}), encoding="utf-8")
            sentence = doctor.preflight()
            self.assertIsNotNone(sentence)
            self.assertIn("already writing", sentence)

    def test_stale_lease_is_not_a_blocker(self):
        with tempfile.TemporaryDirectory() as temp, \
                mock.patch.object(doctor, "_served_model_ids", return_value=EXAMPLE_IDS), \
                mock.patch.object(pipeline, "WORKING", Path(temp)), \
                mock.patch.object(pipeline, "_pid_is_alive", return_value=False):
            lease = Path(temp) / ".omlx.lease"
            lease.write_text(json.dumps({"pid": 12345}), encoding="utf-8")
            self.assertIsNone(doctor.preflight())
