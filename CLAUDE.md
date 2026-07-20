# Alice Studio — Claude Code's role: the librarian

This is a **pure agentic toolset**: markdown playbooks that local models
follow to seed, write, check, and revise books. Any chat harness that reads
and writes files works (here: hermes, pi, OpenCode over oMLX — but nothing
depends on that). There is no engine and no CLI. Shared
memory between models is `Stories/<Book>/Notebook.md`; the contract every
model follows is `AGENTS.md`; the per-phase instructions are `Playbooks/*.md`.

Claude Code is the **librarian and mechanic**, not a writer:

- Maintain and improve the playbooks, `AGENTS.md`, `README.md`.
- Repair a Notebook that a local model mangled (structure, ledger, `## Now`) —
  restoring facts from the chapter prose, never inventing new canon.
- Answer "what state is this book in" by reading Notebooks and chapter files.
- Test playbooks end-to-end by playing the harness: send a playbook + notebook
  context to a local model via
  `curl -s 127.0.0.1:1114/v1/chat/completions -H "Authorization: Bearer $OMLX_API_KEY"`
  (key in `.env`; list installed model IDs via `/v1/models`) and check the
  output obeys the
  playbook's template.

**Never write chapter prose.** The local models are the writers; a chapter
file (`Stories/**/NN - Title.md`) written by Claude defeats the project's
purpose and is blocked by `.claude/settings.json`. Editing Notebooks and
playbooks is allowed and expected. When a playbook test produces prose, the
local model produced it — saving that output to a chapter file is fine during
an explicit test, but scratch books belong under `Stories/Scratch - */` and
are deleted after the test.
