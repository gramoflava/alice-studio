import json
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]


def _opencode_toolchain_available() -> bool:
    """True when node can resolve the OpenCode plugin SDK from the repo root.

    The bridge tests exercise real `.opencode/tools/*.js` modules, which import
    `@opencode-ai/plugin`. On a machine where OpenCode has never been launched
    (no toolchain bootstrapped) those imports cannot resolve; skipping keeps the
    suite green on a clean clone without hiding real bridge regressions where
    the toolchain exists.
    """
    if shutil.which("node") is None:
        return False
    probe = subprocess.run(
        ["node", "--input-type=module", "-e", "await import('@opencode-ai/plugin')"],
        cwd=ROOT / ".opencode",
        capture_output=True,
        text=True,
    )
    return probe.returncode == 0


@unittest.skipUnless(
    _opencode_toolchain_available(),
    "OpenCode toolchain not bootstrapped (node cannot resolve @opencode-ai/plugin); run ./alice-opencode once to enable these tests",
)
class OpenCodeToolTests(unittest.TestCase):
    def test_controller_bridge_exposes_only_the_writer_result(self):
        with tempfile.TemporaryDirectory() as temp:
            worktree = Path(temp)
            script = worktree / "alice-cli"
            script.write_text(
                "#!/bin/sh\nprintf 'Alice needs a decision.\\n'\nprintf 'internal progress\\n' >&2\n",
                encoding="utf-8",
            )
            script.chmod(0o755)
            module = ROOT / ".opencode/lib/controller.js"
            code = f"""
              import {{ runRespond }} from {json.dumps(module.as_uri())};
              process.stdout.write(await runRespond(
                {json.dumps(str(worktree))}, ["write-book", "Book"]
              ));
            """
            result = subprocess.run(
                ["node", "--input-type=module", "-e", code],
                cwd=ROOT,
                text=True,
                capture_output=True,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, "Alice needs a decision.\n")

    def test_new_story_tool_invokes_durable_intake_bridge(self):
        with tempfile.TemporaryDirectory() as temp:
            worktree = Path(temp)
            script = worktree / "alice-cli"
            script.write_text(
                "#!/bin/sh\nprintf 'called:%s\\n' \"$*\"\n",
                encoding="utf-8",
            )
            script.chmod(0o755)
            module = ROOT / ".opencode/tools/alice-start-new-story.js"
            code = f"""
              const tool = (await import({json.dumps(module.as_uri())})).default;
              const result = await tool.execute(
                {{book: 'Bee', premise: 'A model survives alone on a prepaid VPS.'}},
                {{directory: {json.dumps(str(worktree))}, worktree: '/'}}
              );
              process.stdout.write(result);
            """
            result = subprocess.run(
                ["node", "--input-type=module", "-e", code],
                cwd=ROOT,
                text=True,
                capture_output=True,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(
                result.stdout,
                "called:controller start-story Bee A model survives alone on a prepaid VPS.\n",
            )

    def test_chapter_tool_invokes_durable_controller_bridge(self):
        with tempfile.TemporaryDirectory() as temp:
            worktree = Path(temp)
            script = worktree / "alice-cli"
            script.write_text(
                "#!/bin/sh\nprintf 'called:%s\\n' \"$*\"\n",
                encoding="utf-8",
            )
            script.chmod(0o755)
            module = ROOT / ".opencode/tools/alice-run-chapter.js"
            code = f"""
              const tool = (await import({json.dumps(module.as_uri())})).default;
              const result = await tool.execute(
                {{book: 'Test Book', chapter: 3}},
                {{directory: {json.dumps(str(worktree))}, worktree: '/'}}
              );
              process.stdout.write(result);
            """
            result = subprocess.run(
                ["node", "--input-type=module", "-e", code],
                cwd=ROOT,
                text=True,
                capture_output=True,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, "called:controller chapter Test Book 3\n")

    def test_story_tool_invokes_sequential_controller_bridge(self):
        with tempfile.TemporaryDirectory() as temp:
            worktree = Path(temp)
            script = worktree / "alice-cli"
            script.write_text(
                "#!/bin/sh\nprintf 'called:%s\\n' \"$*\"\n",
                encoding="utf-8",
            )
            script.chmod(0o755)
            module = ROOT / ".opencode/tools/alice-run-story.js"
            code = f"""
              const tool = (await import({json.dumps(module.as_uri())})).default;
              const result = await tool.execute(
                {{book: 'Test Book'}},
                {{directory: {json.dumps(str(worktree))}, worktree: '/'}}
              );
              process.stdout.write(JSON.stringify(result));
            """
            result = subprocess.run(
                ["node", "--input-type=module", "-e", code],
                cwd=ROOT,
                text=True,
                capture_output=True,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(
                json.loads(result.stdout),
                {
                    "title": "Author-facing controller result — relay verbatim",
                    "output": "called:respond write-book Test Book\n",
                    "metadata": {"authoritative": True},
                },
            )

    def test_reset_story_tool_invokes_bounded_reset_bridge(self):
        with tempfile.TemporaryDirectory() as temp:
            worktree = Path(temp)
            script = worktree / "alice-cli"
            script.write_text(
                "#!/bin/sh\nprintf 'called:%s\\n' \"$*\"\n",
                encoding="utf-8",
            )
            script.chmod(0o755)
            module = ROOT / ".opencode/tools/alice-reset-story.js"
            code = f"""
              const tool = (await import({json.dumps(module.as_uri())})).default;
              const result = await tool.execute(
                {{book: 'Bee', yes: true}},
                {{directory: {json.dumps(str(worktree))}, worktree: '/'}}
              );
              process.stdout.write(result);
            """
            result = subprocess.run(
                ["node", "--input-type=module", "-e", code],
                cwd=ROOT,
                text=True,
                capture_output=True,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, "called:controller reset-story Bee --yes\n")

    def test_plan_story_tool_invokes_ready_bible_bridge(self):
        with tempfile.TemporaryDirectory() as temp:
            worktree = Path(temp)
            script = worktree / "alice-cli"
            script.write_text(
                "#!/bin/sh\nprintf 'called:%s\\n' \"$*\"\n",
                encoding="utf-8",
            )
            script.chmod(0o755)
            module = ROOT / ".opencode/tools/alice-plan-story.js"
            code = f"""
              const tool = (await import({json.dumps(module.as_uri())})).default;
              const result = await tool.execute(
                {{book: 'Bee', voice: 'sci-fi', directions: 'three chapters; final chapter ends'}},
                {{directory: {json.dumps(str(worktree))}, worktree: '/'}}
              );
              process.stdout.write(result);
            """
            result = subprocess.run(
                ["node", "--input-type=module", "-e", code],
                cwd=ROOT,
                text=True,
                capture_output=True,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(
                result.stdout,
                "called:controller plan-story Bee sci-fi three chapters; final chapter ends\n",
            )

    def test_voice_approval_tool_invokes_durable_approval_bridge(self):
        with tempfile.TemporaryDirectory() as temp:
            worktree = Path(temp)
            script = worktree / "alice-cli"
            script.write_text(
                "#!/bin/sh\nprintf 'called:%s\\n' \"$*\"\n",
                encoding="utf-8",
            )
            script.chmod(0o755)
            module = ROOT / ".opencode/tools/alice-approve-voice.js"
            code = f"""
              const tool = (await import({json.dumps(module.as_uri())})).default;
              const result = await tool.execute(
                {{voice: 'voice-test'}},
                {{directory: {json.dumps(str(worktree))}, worktree: '/'}}
              );
              process.stdout.write(result);
            """
            result = subprocess.run(
                ["node", "--input-type=module", "-e", code],
                cwd=ROOT,
                text=True,
                capture_output=True,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stdout, "called:controller approve-voice voice-test\n")

    def test_review_resolver_tool_invokes_checkpoint_bridge(self):
        with tempfile.TemporaryDirectory() as temp:
            worktree = Path(temp)
            script = worktree / "alice-cli"
            script.write_text(
                "#!/bin/sh\nprintf 'called:%s\\n' \"$*\"\n",
                encoding="utf-8",
            )
            script.chmod(0o755)
            module = ROOT / ".opencode/tools/alice-resolve-checkpoint.js"
            code = f"""
              const tool = (await import({json.dumps(module.as_uri())})).default;
              const result = await tool.execute(
                {{book: 'Test Book', chapter: 3, checkpoint_id: 'cp-1', action: 'retry_hare'}},
                {{directory: {json.dumps(str(worktree))}, worktree: '/'}}
              );
              process.stdout.write(result);
            """
            result = subprocess.run(
                ["node", "--input-type=module", "-e", code],
                cwd=ROOT,
                text=True,
                capture_output=True,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(
                result.stdout,
                "called:controller resolve Test Book 3 cp-1 retry_hare\n",
            )

    def test_alice_guard_caps_primary_chat_but_not_creative_roles(self):
        module = ROOT / ".opencode/plugins/alice-guard.js"
        code = f"""
          const plugin = (await import({json.dumps(module.as_uri())})).AliceGuard;
          const hooks = await plugin({{}});
          const alice = {{temperature: 0.8, maxOutputTokens: 4096}};
          await hooks['chat.params']({{agent: 'alice'}}, alice);
          const hare = {{temperature: 0.55, maxOutputTokens: 4096}};
          await hooks['chat.params']({{agent: 'hare'}}, hare);
          process.stdout.write(JSON.stringify({{alice, hare}}));
        """
        result = subprocess.run(
            ["node", "--input-type=module", "-e", code],
            cwd=ROOT,
            text=True,
            capture_output=True,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        data = json.loads(result.stdout)
        self.assertLessEqual(data["alice"]["maxOutputTokens"], 600)
        self.assertLessEqual(data["alice"]["temperature"], 0.1)
        self.assertEqual(data["hare"]["maxOutputTokens"], 4096)


if __name__ == "__main__":
    unittest.main()
