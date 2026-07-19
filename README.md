# alice-studio

A **pure agentic toolset** for writing fiction with local models. No engine,
no pipeline, no CLI — just markdown instructions that whatever model you're
chatting with follows, and files that carry the book's memory between models.

You write a book by talking to local models in any chat harness that can read
and write files in a folder (hermes, pi, OpenCode, Claude Code…), **switching
models manually** between kinds of work: a planner model seeds the book, a
prose model writes chapters, an analyst model checks consistency. The models
never talk to each other — `Stories/<Book>/Notebook.md` is their shared
memory, and any freshly loaded model catches up by reading it.

## The loop

```
you:  "seed a book about a lighthouse keeper who hears the sea go silent"
      → the model interviews you, then creates Stories/<Book>/Notebook.md
      (switch model: Hatter — see Models.md)
you:  "write chapter 1"
      → full prose lands in Stories/<Book>/01 - <Title>.md
      (switch model: Caterpillar)
you:  "check chapter 1"
      → facts extracted into the Notebook's ledger; contradictions listed;
        "Fix any of these? Give me the numbers, or say 'accept'."
      (switch model: Hare, if fixing)
you:  "fix 1 and 3"   …then back to "write chapter 2"
```

At every step the model ends by telling you what's next and which model to
switch to. Lost? Ask any model "status".

## Setup

1. Run [oMLX](https://omlx.dev) (or any local server your chat app talks to)
   with a few 20–27B models. Suggested casting per phase is in `Models.md` —
   edit it to match what you have installed.
2. Open this folder in your chat harness. If it auto-loads `AGENTS.md`,
   you're done. If not, start every session with one line:
   **"Read AGENTS.md and follow it."**
3. Talk.

### Chat-only app (no file access)?

The loop still works by hand: paste the relevant playbook from `Playbooks/`
plus the book's `Notebook.md` (and the tail of the previous chapter when
writing) into the chat, then save the model's output where the playbook says
it belongs. Tedious but dependable — the files, not the chat, are the book.

## What's in the folder

| Path | What it is |
|---|---|
| `AGENTS.md` | The contract every model follows; routes requests to playbooks |
| `Playbooks/` | Per-phase instructions: seed, write, check, revise, voice, extend |
| `Models.md` | Which installed model to switch to for each phase (advice, editable) |
| `Stories/<Book>/Notebook.md` | The book's memory: premise, voice, characters, chapter plan, continuity ledger, open contradictions, `## Now` |
| `Stories/<Book>/NN - Title.md` | The chapters — plain prose files |
| `Stories/<Book>/archive/` | Snapshots taken before every revision |
| `CLAUDE.md` | Claude Code's role: librarian/mechanic, never writes prose |

## Principles

- **Files are the memory.** Anything not written to a file dies with the
  model switch. Every playbook ends by updating the Notebook's `## Now`.
- **One playbook per request.** Seeding never writes prose; checking never
  edits prose; revising never invents plot.
- **The ledger is law.** Continuity facts are append-only lines any model can
  extend and none may contradict — conflicts get flagged to you, the writer.
- **You are the orchestrator.** No model supervises another; you decide what
  happens next, one instruction at a time.

> Personal, non-commercial experiment. Carroll-inspired role names refer to
> public-domain literary material. Generated text can be wrong or repetitive —
> read your book.
