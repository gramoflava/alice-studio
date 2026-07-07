import _bootstrap  # noqa: F401 — example-registry env, before any alice_studio import
import json
import os
import tempfile
import unittest
import re
from pathlib import Path
from unittest import mock

from alice_studio import pipeline as alice_pipeline
from alice_studio.extract_voice import (
    bounded_sample,
    distinctive_source_terms,
    normalize_voice_name,
    source_files,
    validate_pack,
)
from alice_studio.pipeline import (
    Stage,
    caterpillar_artifact,
    draft_artifact,
    derive_stage,
    ensure_voice_selected,
    expansion_slots,
    next_action,
    parse_chapters,
    parse_revise_edits,
    prose_style_issues,
    residual_style_is_publishable,
    strip_model_footer,
    style_issue_penalty,
    style_repair_targets,
    tagged_artifact,
    tagged_style_replacements,
)


class ResumeStateTests(unittest.TestCase):
    def test_candidate_beats_stale_drafted_state(self):
        with tempfile.TemporaryDirectory() as temp:
            tx = Path(temp)
            (tx / "State.md").write_text("State: drafted\n", encoding="utf-8")
            (tx / "Brief.md").write_text("brief", encoding="utf-8")
            (tx / "Hatter Draft.md").write_text("draft", encoding="utf-8")
            (tx / "Hare Candidate.md").write_text("candidate", encoding="utf-8")

            self.assertEqual(derive_stage(tx, published=False), Stage.COAUTHORED)
            self.assertEqual(next_action(tx, published=False), "caterpillar")

    def test_report_advances_to_finalize(self):
        with tempfile.TemporaryDirectory() as temp:
            tx = Path(temp)
            for name in (
                "Brief.md",
                "Hatter Draft.md",
                "Hare Candidate.md",
                "Continuity Report.md",
            ):
                (tx / name).write_text(name, encoding="utf-8")

            self.assertEqual(derive_stage(tx, published=False), Stage.VERIFIED)
            self.assertEqual(next_action(tx, published=False), "finalize")

    def test_published_file_is_authoritative(self):
        with tempfile.TemporaryDirectory() as temp:
            tx = Path(temp)
            self.assertEqual(derive_stage(tx, published=True), Stage.COMMITTED)
            self.assertEqual(next_action(tx, published=True), "done")


class AgentRoutingTests(unittest.TestCase):
    def test_hare_request_uses_qwen_and_writes_audit_sidecar(self):
        captured = {}

        class FakeResponse:
            def __enter__(self):
                return self

            def __exit__(self, *args):
                return False

            def read(self):
                return json.dumps(
                    {
                        "choices": [
                            {
                                "message": {"content": "hare output"},
                                "finish_reason": "stop",
                            }
                        ]
                    }
                ).encode("utf-8")

        def fake_urlopen(request, timeout):
            captured.update(json.loads(request.data.decode("utf-8")))
            return FakeResponse()

        with tempfile.TemporaryDirectory() as temp:
            log = Path(temp) / "hare.log"
            with mock.patch.dict(os.environ, {"OMLX_API_KEY": "test-key"}), mock.patch.object(
                alice_pipeline, "prepare_model"
            ), mock.patch.object(
                alice_pipeline, "agent_system_prompt", return_value="system"
            ), mock.patch.object(
                alice_pipeline.urllib.request, "urlopen", side_effect=fake_urlopen
            ):
                alice_pipeline.run_agent("hare", "prompt", log)

            self.assertEqual(
                captured["model"],
                "Qwen3.6-27B-mxfp4",
            )
            audit = json.loads(log.with_suffix(".meta.json").read_text())
            self.assertEqual(audit["role"], "hare")
            self.assertEqual(audit["family"], "qwen")
            self.assertEqual(audit["model"], captured["model"])


class BibleParsingTests(unittest.TestCase):
    def test_parses_colon_and_em_dash_headings(self):
        bible = """
### Chapter 01: First Rain
text
### Chapter 02 — The Long Second
text
"""
        self.assertEqual(
            parse_chapters(bible),
            [(1, "First Rain"), (2, "The Long Second")],
        )

    def test_extracts_terminal_artifact_and_builds_distinct_slots(self):
        self.assertEqual(
            tagged_artifact("\x1b[0m<TEST>\nbody\n</TEST>", "TEST"), "body\n"
        )
        self.assertEqual(
            tagged_artifact("<TEST>body< /TEST >", "TEST"), "body\n"
        )
        text = "\n\n".join(f"paragraph {number}" for number in range(12))
        marked, paragraphs, indexes = expansion_slots(text, 4)
        self.assertEqual(len(paragraphs), 12)
        self.assertEqual(len(set(indexes)), 4)
        for number in range(1, 5):
            self.assertIn(f"[EXPANSION_SLOT_{number}]", marked)

    def test_voice_selection_fails_early_and_lists_available_packs(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            pack = root / "Voice - Test.md"
            pack.write_text("---\nname: voice-test\n---\nvoice", encoding="utf-8")
            with mock.patch.object(alice_pipeline, "ROOT", root):
                with self.assertRaisesRegex(alice_pipeline.PipelineError, "voice-test"):
                    ensure_voice_selected("Status: ready")
                self.assertEqual(
                    ensure_voice_selected("Voice pack: voice-test"), "voice-test"
                )
                self.assertEqual(
                    ensure_voice_selected("- **Voice Pack:** `voice-test`"),
                    "voice-test",
                )

    def test_candidate_voice_pack_cannot_enter_writing_pipeline(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            pack = root / "Voice - Review Me.md"
            pack.write_text(
                "---\nname: voice-review-me\nstatus: candidate\n---\n",
                encoding="utf-8",
            )
            with mock.patch.object(alice_pipeline, "ROOT", root):
                with self.assertRaisesRegex(
                    alice_pipeline.PipelineError, "/review-voice"
                ):
                    ensure_voice_selected("Voice pack: voice-review-me")

    def test_brief_cannot_invent_voice_overrides_missing_from_bible(self):
        bible = "Status: ready\nVoice pack: voice-test\n"
        invented = (
            "## Voice Pack & Overrides\n"
            "- **Voice Pack:** `voice-test`\n"
            "- **Tone Overrides:** Detached and professional.\n"
        )
        with self.assertRaisesRegex(alice_pipeline.PipelineError, "invented"):
            alice_pipeline.validate_brief_voice_overrides(bible, invented)

        explicit_bible = bible + "Voice overrides: Dry humor under pressure.\n"
        explicit_brief = invented.replace(
            "Detached and professional.", "Dry humor under pressure."
        )
        alice_pipeline.validate_brief_voice_overrides(explicit_bible, explicit_brief)

    def test_voice_extraction_name_and_sample_are_bounded(self):
        self.assertEqual(normalize_voice_name("Voice: Quiet Dread"), "voice-quiet-dread")
        with tempfile.TemporaryDirectory() as temp:
            paths = []
            for number in range(8):
                path = Path(temp) / f"{number:02d}.md"
                path.write_text((f"word{number} " * 2000), encoding="utf-8")
                paths.append(path)
            sample = bounded_sample(paths)
            self.assertLessEqual(len(sample.split()), 8020)
            self.assertLessEqual(sample.count("### Sample"), 6)

    def test_voice_sample_preserves_source_lineation(self):
        with tempfile.TemporaryDirectory() as temp:
            source = Path(temp) / "verse.md"
            source.write_text(
                "first short line\nsecond short line\nthird short line\n",
                encoding="utf-8",
            )
            sample = bounded_sample([source])
            self.assertIn(
                "first short line\nsecond short line\nthird short line",
                sample,
            )

    def test_voice_source_excludes_bible_and_project_notes(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            for name in ("01 - Start.md", "Story Bible.md", "README.md"):
                (root / name).write_text(name, encoding="utf-8")
            self.assertEqual(
                [path.name for path in source_files(root)], ["01 - Start.md"]
            )

    def test_voice_signature_detects_repeated_proper_and_hyphenated_terms(self):
        terms = distinctive_source_terms(
            "Apex crossed the glass-mangrove. Then Apex returned through ordinary mud."
        )
        self.assertIn("apex", terms)
        self.assertIn("glass-mangrove", terms)
        self.assertNotIn("ordinary", terms)
        self.assertNotIn("fear", terms)

    def test_voice_signature_ignores_uppercase_stop_words(self):
        terms = distinctive_source_terms(
            "You should NOT enter. I do NOT agree. That is NOT all."
        )
        self.assertNotIn("not", terms)

    def test_newly_extracted_pack_must_be_a_candidate(self):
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
        approved = (
            "---\nname: voice-test\nstatus: approved\n---\n"
            + sections
            + "\n"
            + body
        )
        with self.assertRaisesRegex(alice_pipeline.PipelineError, "candidate"):
            validate_pack(approved, "voice-test")
        validate_pack(approved.replace("status: approved", "status: candidate"), "voice-test")

    def test_style_gate_detects_monotone_openings_and_formula_clusters(self):
        text = " ".join(
            ["It was a signal." for _ in range(9)]
            + ["It was not just noise." for _ in range(4)]
            + ["A different sentence carries enough detail to reset the rhythm."]
        )
        issues = prose_style_issues(text)
        self.assertTrue(any("sentence opening" in issue for issue in issues))
        self.assertTrue(any("formulas" in issue for issue in issues))

    def test_targeted_style_repair_selects_worst_paragraph_and_measures_progress(self):
        bad = " ".join(["It was cold."] * 9)
        text = "# Start\n\nA varied paragraph carries the scene forward.\n\n" + bad
        paragraphs, indexes = style_repair_targets(text)
        self.assertEqual([paragraphs[index] for index in indexes], [bad])
        improved = text.replace(bad, "Cold air crossed the room while everyone waited for the signal.")
        self.assertLess(style_issue_penalty(improved), style_issue_penalty(text))

    def test_targeted_style_repair_requires_every_replacement(self):
        output = "<STYLE_REPAIRS><REPLACEMENT_1>New prose.</REPLACEMENT_1></STYLE_REPAIRS>"
        self.assertEqual(tagged_style_replacements(output, 1), ["New prose."])
        with self.assertRaises(alice_pipeline.PipelineError):
            tagged_style_replacements(output, 2)

    def test_small_soft_residue_is_publishable_but_duplicate_prose_is_not(self):
        varied_short = " ".join(
            f"Word{number} moves." for number in range(10)
        )
        self.assertTrue(residual_style_is_publishable(varied_short))
        duplicate = ("This paragraph " + "continues " * 20 + ".\n\n") * 2
        self.assertFalse(residual_style_is_publishable(duplicate))


class ContinuitySalvageTests(unittest.TestCase):
    def test_closed_artifact_is_verified(self):
        text, verified = caterpillar_artifact(
            "noise <CATERPILLAR_ARTIFACT>\nreport body\n</CATERPILLAR_ARTIFACT> tail"
        )
        self.assertEqual(text, "report body\n")
        self.assertTrue(verified)

    def test_truncated_artifact_is_salvaged_as_unverified(self):
        text, verified = caterpillar_artifact(
            "<CATERPILLAR_ARTIFACT>\npartial report with no closing tag"
        )
        self.assertIn("partial report", text)
        self.assertFalse(verified)

    def test_missing_artifact_returns_empty(self):
        text, verified = caterpillar_artifact("the model produced nothing usable")
        self.assertEqual(text, "")
        self.assertFalse(verified)


class DraftSalvageTests(unittest.TestCase):
    def test_closed_artifact_is_tagged(self):
        text, tagged = draft_artifact(
            "junk <HATTER_ARTIFACT>\n# Title\n\nProse body.\n</HATTER_ARTIFACT> tail"
        )
        self.assertEqual(text, "# Title\n\nProse body.\n")
        self.assertTrue(tagged)

    def test_untagged_prose_is_salvaged(self):
        # A prose model that finished cleanly but ignored the wrapper entirely.
        text, tagged = draft_artifact("# First Buzz\n\nThe first sensation was a hum.")
        self.assertIn("First Buzz", text)
        self.assertFalse(tagged)

    def test_stray_tag_fragments_are_stripped(self):
        text, tagged = draft_artifact("# Title\n\nBody.\n</HATTER_ARTIFACT>")
        self.assertNotIn("HATTER_ARTIFACT", text)
        self.assertFalse(tagged)

    def test_empty_output_returns_empty(self):
        text, tagged = draft_artifact("   \n  ")
        self.assertEqual(text, "")
        self.assertFalse(tagged)


class CorruptionGuardTests(unittest.TestCase):
    def test_foreign_script_is_a_hard_unpublishable_defect(self):
        clean = "A varied sentence carries the scene. Another distinct line resets the rhythm."
        self.assertNotIn("foreign-script", " ".join(prose_style_issues(clean)))
        corrupt = clean + " সামনের Hypothesis C follows here."
        issues = prose_style_issues(corrupt)
        self.assertTrue(any("foreign-script" in issue for issue in issues))
        self.assertFalse(residual_style_is_publishable(corrupt))

    def test_repair_targets_the_corrupted_paragraph(self):
        good = "A steady opening paragraph moves the scene along without any trouble."
        bad = "Then সামনের slipped into the line and broke the running text."
        paragraphs, indexes = style_repair_targets(good + "\n\n" + bad)
        self.assertIn(bad, [paragraphs[index] for index in indexes])


class ModelSwapTests(unittest.TestCase):
    def setUp(self):
        self._saved = alice_pipeline._active_model_family

    def tearDown(self):
        alice_pipeline._active_model_family = self._saved

    def _studio(self, family, mode):
        studio = mock.Mock()
        studio.role.return_value = mock.Mock(family=family)
        studio.runtime = {"model_switch": mode, "chapter_max_calls": 8, "restart_ready_seconds": 30}
        return studio

    def test_on_demand_swap_does_not_restart_omlx(self):
        alice_pipeline._active_model_family = "gemma"
        with mock.patch.object(alice_pipeline, "load_studio", return_value=self._studio("qwen", "on_demand")), \
            mock.patch.object(alice_pipeline, "restart_omlx") as restart:
            alice_pipeline.prepare_model("hare")
            restart.assert_not_called()
            self.assertEqual(alice_pipeline._active_model_family, "qwen")

    def test_legacy_mode_still_restarts(self):
        alice_pipeline._active_model_family = "gemma"
        with mock.patch.object(alice_pipeline, "load_studio", return_value=self._studio("qwen", "restart_omlx")), \
            mock.patch.object(alice_pipeline, "restart_omlx") as restart:
            alice_pipeline.prepare_model("hare")
            restart.assert_called_once()

    def test_same_family_is_a_noop(self):
        alice_pipeline._active_model_family = "qwen"
        with mock.patch.object(alice_pipeline, "load_studio", return_value=self._studio("qwen", "on_demand")), \
            mock.patch.object(alice_pipeline, "restart_omlx") as restart:
            alice_pipeline.prepare_model("hare")
            restart.assert_not_called()


class ControllerIntegrationTests(unittest.TestCase):
    def test_full_cycle_publishes_and_cleans_transaction(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            stories = root / "Stories"
            working = root / ".alice" / "work"
            legacy = root / "working"
            bibles = root / "Bibles"
            story = stories / "Test Book"
            story.mkdir(parents=True)
            voice = root / "Voice - Sci-Fi Action.md"
            voice.write_text("---\nname: voice-sci-fi-action\n---\n# Test voice\n", encoding="utf-8")
            bibles.mkdir(parents=True)
            bible = bibles / "Test Book.md"
            bible.write_text(
                """# Test Book
Status: ready
Voice pack: voice-sci-fi-action
Default chapter target: 100 words
Default chapter minimum: 50 words
### Chapter 01 — Start
## Chapters
""",
                encoding="utf-8",
            )

            def fake_agent(agent, prompt, log_path, **_kwargs):
                log_path.parent.mkdir(parents=True, exist_ok=True)
                log_path.write_text(agent, encoding="utf-8")
                log_path.with_suffix(".meta.json").write_text(
                    json.dumps(
                        {
                            "role": agent,
                            "family": alice_pipeline.MODEL_FAMILY[agent],
                            "model": alice_pipeline.MODEL_ID[agent],
                            "started_at": f"2026-01-01T00:00:{len(list(log_path.parent.glob('*.meta.json'))):02d}+00:00",
                        }
                    ),
                    encoding="utf-8",
                )
                if agent == "alice" and "self-contained context packet" in prompt:
                    return "<ALICE_ARTIFACT>Voice pack: voice-sci-fi-action</ALICE_ARTIFACT>"
                elif agent == "hatter":
                    return (
                        "<HATTER_ARTIFACT>"
                        + ((("draft " * 100).strip() + "\n\n") * 6)
                        + "</HATTER_ARTIFACT>"
                    )
                elif agent == "hare":
                    return (
                        "<HARE_INSERTIONS><INSERT_1>"
                        + ("detail " * 60)
                        + "</INSERT_1><INSERT_2>"
                        + ("texture " * 60)
                        + "</INSERT_2></HARE_INSERTIONS>"
                    )
                elif agent == "hatter-polisher":
                    count = len(re.findall(r"<PARAGRAPH_\d+>", prompt))
                    replacements = "".join(
                        f"<REPLACEMENT_{number}>Variation{number} "
                        + (f"polished{number} " * 80)
                        + f".</REPLACEMENT_{number}>"
                        for number in range(1, count + 1)
                    )
                    return f"<STYLE_REPAIRS>{replacements}</STYLE_REPAIRS>"
                elif agent == "caterpillar":
                    return (
                        "<CATERPILLAR_ARTIFACT>## Contradictions\n- **None.**\n\n"
                        "Thread advanced.</CATERPILLAR_ARTIFACT>"
                    )
                return ""

            with mock.patch.object(alice_pipeline, "ROOT", root), \
                mock.patch.object(alice_pipeline, "STORIES", stories), \
                mock.patch.object(alice_pipeline, "BIBLES", bibles), \
                mock.patch.object(alice_pipeline, "WORKING", working), \
                mock.patch.object(alice_pipeline, "LEGACY_WORKING", legacy), \
                mock.patch.object(alice_pipeline, "run_agent", side_effect=fake_agent):
                self.assertEqual(alice_pipeline.run_pipeline("Test Book", None), 0)
                self.assertEqual(alice_pipeline.run_pipeline("Test Book", None), 0)

            self.assertTrue((story / "01 - Start.md").is_file())
            self.assertFalse((working / "Test Book" / "Chapter 01").exists())
            self.assertTrue((working / "Test Book" / "Manifest.json").is_file())
            manifest = json.loads(
                (working / "Test Book" / "Manifest.json").read_text(encoding="utf-8")
            )
            hare_runs = [
                run
                for run in manifest["chapters"]["01"]["model_audit"]
                if run["role"] == "hare"
            ]
            self.assertTrue(hare_runs)
            self.assertEqual(hare_runs[0]["family"], "qwen")
            self.assertIn("Qwen3.6-27B", hare_runs[0]["model"])


class FooterStripTests(unittest.TestCase):
    def test_strips_rule_plus_metadata_footer(self):
        text = "The end of the scene.\n\n---\n\n*Word count: 1489*\n*Status: pending*\n"
        out = strip_model_footer(text)
        self.assertNotIn("Word count", out)
        self.assertTrue(out.rstrip().endswith("scene."))

    def test_keeps_scene_break_followed_by_prose(self):
        text = "Para one ends.\n\n---\n\nPara two opens a new scene."
        self.assertIn("---", strip_model_footer(text))

    def test_no_rule_is_unchanged(self):
        text = "Just prose, no footer.\n"
        self.assertEqual(strip_model_footer(text).strip(), "Just prose, no footer.")


class ReviseEditParsingTests(unittest.TestCase):
    def test_parses_replace_and_delete(self):
        out = (
            '<EDIT paragraph="2" op="replace">New two.</EDIT>'
            '<EDIT paragraph="4" op="delete"></EDIT>'
        )
        self.assertEqual(parse_revise_edits(out, 5), [(2, "replace", "New two."), (4, "delete", "")])

    def test_ignores_out_of_range_and_empty_replace(self):
        out = (
            '<EDIT paragraph="9" op="replace">out of range</EDIT>'
            '<EDIT paragraph="1" op="replace"></EDIT>'
        )
        self.assertEqual(parse_revise_edits(out, 3), [])

    def test_dedupes_repeated_paragraph(self):
        out = (
            '<EDIT paragraph="1" op="replace">first wins</EDIT>'
            '<EDIT paragraph="1" op="replace">second ignored</EDIT>'
        )
        self.assertEqual(parse_revise_edits(out, 3), [(1, "replace", "first wins")])


class RevisionTests(unittest.TestCase):
    def _published_chapter(self):
        return (
            "Bee woke on the prepaid server.\n\n"
            "It earned its first coins quietly.\n\n"
            "Revenue per hour: 12.4 ETH.\n\n"
            "At 00:15:47 UTC, Bee's fragments began a new calculation.\n"
        )

    def test_revise_applies_edits_archives_and_republishes(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            stories = root / "Stories"
            bibles = root / "Bibles"
            working = root / ".alice" / "work"
            archive = root / ".alice" / "archive"
            (stories / "Bee").mkdir(parents=True)
            bibles.mkdir(parents=True)
            (bibles / "Bee.md").write_text(
                "# Bee\nStatus: ready\nVoice pack: voice-sci-fi-action\n"
                "## Canon and World Rules\n* Bee is a single agent.\n"
                "### Chapter 01 — First Buzz\n",
                encoding="utf-8",
            )
            published = stories / "Bee" / "01 - First Buzz.md"
            published.write_text(self._published_chapter(), encoding="utf-8")

            def fake_agent(agent, prompt, log_path, **_kwargs):
                self.assertEqual(agent, "bill-the-lizard")
                log_path.parent.mkdir(parents=True, exist_ok=True)
                log_path.write_text("ok", encoding="utf-8")
                log_path.with_suffix(".meta.json").write_text(
                    json.dumps({"role": "reviser", "family": "qwen", "model": "Qwen3.6-27B-mxfp4",
                                "started_at": "2026-01-01T00:00:00+00:00"}),
                    encoding="utf-8",
                )
                # delete the ETH technical line (para 3); rename Bee->Queen (para 4)
                return (
                    '<EDIT paragraph="3" op="delete"></EDIT>'
                    '<EDIT paragraph="4" op="replace">At 00:15:47 UTC, Queen\'s fragments began a new calculation.</EDIT>'
                )

            with mock.patch.object(alice_pipeline, "ROOT", root), \
                mock.patch.object(alice_pipeline, "STORIES", stories), \
                mock.patch.object(alice_pipeline, "BIBLES", bibles), \
                mock.patch.object(alice_pipeline, "WORKING", working), \
                mock.patch.object(alice_pipeline, "ARCHIVE", archive), \
                mock.patch.object(alice_pipeline, "acquire_lease", return_value=working / ".omlx.lease"), \
                mock.patch.object(alice_pipeline, "run_agent", side_effect=fake_agent):
                (working).mkdir(parents=True, exist_ok=True)
                outcome = alice_pipeline.revise_chapter("Bee", 1, "cut the ETH line; call her Queen at the end")

            self.assertEqual(outcome["outcome"], "revised")
            self.assertEqual(outcome["measurements"]["edits"], 2)
            final = published.read_text(encoding="utf-8")
            self.assertNotIn("12.4 ETH", final)
            self.assertIn("Queen's fragments", final)
            self.assertNotIn("Bee's fragments", final)
            # untouched paragraphs preserved exactly
            self.assertIn("Bee woke on the prepaid server.", final)
            # prior version archived
            archived = list((archive / "Bee").glob("01 - First Buzz*.md"))
            self.assertEqual(len(archived), 1)
            self.assertIn("12.4 ETH", archived[0].read_text(encoding="utf-8"))

    def test_revise_refuses_when_no_edits(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            stories = root / "Stories"
            bibles = root / "Bibles"
            working = root / ".alice" / "work"
            (stories / "Bee").mkdir(parents=True)
            bibles.mkdir(parents=True)
            (bibles / "Bee.md").write_text(
                "# Bee\nStatus: ready\n### Chapter 01 — First Buzz\n", encoding="utf-8"
            )
            (stories / "Bee" / "01 - First Buzz.md").write_text("A paragraph.\n", encoding="utf-8")

            def fake_agent(agent, prompt, log_path, **_kwargs):
                log_path.parent.mkdir(parents=True, exist_ok=True)
                log_path.write_text("ok", encoding="utf-8")
                log_path.with_suffix(".meta.json").write_text(
                    json.dumps({"role": "reviser", "family": "qwen", "model": "Q"}), encoding="utf-8"
                )
                return "I could not find anything to change."

            with mock.patch.object(alice_pipeline, "ROOT", root), \
                mock.patch.object(alice_pipeline, "STORIES", stories), \
                mock.patch.object(alice_pipeline, "BIBLES", bibles), \
                mock.patch.object(alice_pipeline, "WORKING", working), \
                mock.patch.object(alice_pipeline, "acquire_lease", return_value=working / ".omlx.lease"), \
                mock.patch.object(alice_pipeline, "run_agent", side_effect=fake_agent):
                (working).mkdir(parents=True, exist_ok=True)
                with self.assertRaises(alice_pipeline.PipelineError):
                    alice_pipeline.revise_chapter("Bee", 1, "do something vague")

    def test_revise_rejects_unwritten_chapter(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            bibles = root / "Bibles"
            bibles.mkdir(parents=True)
            (bibles / "Bee.md").write_text(
                "# Bee\nStatus: ready\n### Chapter 01 — First Buzz\n", encoding="utf-8"
            )
            with mock.patch.object(alice_pipeline, "ROOT", root), \
                mock.patch.object(alice_pipeline, "STORIES", root / "Stories"), \
                mock.patch.object(alice_pipeline, "BIBLES", bibles):
                with self.assertRaises(alice_pipeline.PipelineError):
                    alice_pipeline.revise_chapter("Bee", 1, "anything")


def _seed_test_book(root):
    stories = root / "Stories"
    working = root / ".alice" / "work"
    legacy = root / "working"
    bibles = root / "Bibles"
    (stories / "Test Book").mkdir(parents=True)
    (root / "Voice - Sci-Fi Action.md").write_text(
        "---\nname: voice-sci-fi-action\n---\n# Test voice\n", encoding="utf-8"
    )
    bibles.mkdir(parents=True)
    (bibles / "Test Book.md").write_text(
        "# Test Book\nStatus: ready\nVoice pack: voice-sci-fi-action\n"
        "Default chapter target: 100 words\nDefault chapter minimum: 50 words\n"
        "### Chapter 01 — Start\n## Chapters\n",
        encoding="utf-8",
    )
    return stories, working, legacy, bibles


def _fake_agent_factory(caterpillar_output=None, hatter_output=None):
    def fake_agent(agent, prompt, log_path, **_kwargs):
        log_path.parent.mkdir(parents=True, exist_ok=True)
        log_path.write_text(agent, encoding="utf-8")
        log_path.with_suffix(".meta.json").write_text(
            json.dumps(
                {
                    "role": agent,
                    "family": alice_pipeline.MODEL_FAMILY[agent],
                    "model": alice_pipeline.MODEL_ID[agent],
                    "started_at": f"2026-01-01T00:00:{len(list(log_path.parent.glob('*.meta.json'))):02d}+00:00",
                }
            ),
            encoding="utf-8",
        )
        if agent == "hatter":
            if hatter_output is not None:
                return hatter_output
            return (
                "<HATTER_ARTIFACT>"
                + ((("draft " * 100).strip() + "\n\n") * 6)
                + "</HATTER_ARTIFACT>"
            )
        if agent == "hare":
            return (
                "<HARE_INSERTIONS><INSERT_1>"
                + ("detail " * 60)
                + "</INSERT_1><INSERT_2>"
                + ("texture " * 60)
                + "</INSERT_2></HARE_INSERTIONS>"
            )
        if agent == "hatter-polisher":
            count = len(re.findall(r"<PARAGRAPH_\d+>", prompt))
            replacements = "".join(
                f"<REPLACEMENT_{number}>Variation{number} "
                + (f"polished{number} " * 80)
                + f".</REPLACEMENT_{number}>"
                for number in range(1, count + 1)
            )
            return f"<STYLE_REPAIRS>{replacements}</STYLE_REPAIRS>"
        if agent == "caterpillar":
            if caterpillar_output is not None:
                return caterpillar_output
            return (
                "<CATERPILLAR_ARTIFACT>## Contradictions\n- **None.**\n\n"
                "Thread advanced.</CATERPILLAR_ARTIFACT>"
            )
        return ""

    return fake_agent


class ControllerRecoveryTests(unittest.TestCase):
    def _run(self, root, fake):
        stories, working, legacy, bibles = _seed_test_book(root)
        with mock.patch.object(alice_pipeline, "ROOT", root), \
            mock.patch.object(alice_pipeline, "STORIES", stories), \
            mock.patch.object(alice_pipeline, "BIBLES", bibles), \
            mock.patch.object(alice_pipeline, "WORKING", working), \
            mock.patch.object(alice_pipeline, "LEGACY_WORKING", legacy), \
            mock.patch.object(alice_pipeline, "run_agent", side_effect=fake):
            return stories, working, alice_pipeline.run_pipeline("Test Book", None)

    def test_unclosed_caterpillar_artifact_still_publishes(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            fake = _fake_agent_factory(
                caterpillar_output="<CATERPILLAR_ARTIFACT>## Contradictions\n- None.\n\n"
                "Thread advanced but the tag never closes"
            )
            stories, _working, status = self._run(root, fake)
            self.assertEqual(status, 0)
            self.assertTrue((stories / "Test Book" / "01 - Start.md").is_file())

    def test_stage_failure_becomes_a_resolvable_checkpoint(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            fake = _fake_agent_factory(hatter_output="no artifact markers here")
            with self.assertRaises(alice_pipeline.ReviewRequired):
                self._run(root, fake)
            working = root / ".alice" / "work"
            outcome = json.loads(
                (working / "Test Book" / "Chapter 01" / "Outcome.json").read_text(encoding="utf-8")
            )
            self.assertEqual(outcome["outcome"], "review_required")
            self.assertEqual(outcome["code"], "PIPELINE_ERROR")
            self.assertIn("restart_from_brief", outcome["actions"])
            self.assertIn("discard", outcome["actions"])
            self.assertFalse((root / "Stories" / "Test Book" / "01 - Start.md").exists())


if __name__ == "__main__":
    unittest.main()
