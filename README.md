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
      (switch to your drafter model)
you:  "write chapter 1"
      → full prose lands in Stories/<Book>/01 - <Title>.md
      (switch to your checker model)
you:  "check chapter 1"
      → facts extracted into the Notebook's ledger; contradictions listed;
        "Fix any of these? Give me the numbers, or say 'accept'."
      (switch to your reviser model, if fixing)
you:  "fix 1 and 3"   …then back to "write chapter 2"
you:  "compile the book"
      → a full manuscript and EPUB land in Stories/<Book>/Exports/
```

At every step the model ends by telling you what's next and which persona to
switch models to. Lost? Ask any model "status".

## Personas — who you cast, not what you must install

Each playbook is written for a persona — a job description, not a specific
model. You cast whatever you have installed; switching is always manual and
nothing is enforced. What each persona needs:

| Persona | Playbooks | What matters | Sampling | Miscast looks like |
|---|---|---|---|---|
| Planner | seed.md, extend.md | causal structure; specific invention (names, places); asks sharp questions | ~0.4 temp | "and then" beats, stock names, vague plans |
| Drafter | write.md, voice.md | your best prose model; sustains 2000+ words of output without stopping | ~0.8 temp | flat rhythm, chapters that end early |
| Checker | check.md | literal, patient reading; zero creativity is a feature here | ~0.1 temp | "facts" the prose never stated; missed contradictions |
| Reviser | revise.md | obeys the instruction's scope; edits without rewriting | ~0.5 temp | whole-chapter rewrites, voice drift |

Casting advice from experience:

- Prose-tuned models make the best drafters — Cydonia 4.3 and Gemma 4
  Gutenberg both work well; try both per book and keep what fits the voice.
- Reasoning-tuned models (e.g. Qwen 3.6) think well but write blandly —
  perfect checkers and planners, wrong drafters. A check doesn't need your
  biggest model; if a big one rambles or loops, a mid-size one does fine.
- Output length matters most for the drafter: a model or harness that cuts
  off near 2k tokens strands chapters mid-scene. Raise the output cap for
  writing sessions if your harness has one.
- Any model can run any playbook in a pinch. The book survives bad casting
  because everything lives in the Notebook and chapter files.

## Setup

1. Have some local models to talk to — any server, any harness. (One known
   setup: [oMLX](https://omlx.dev) serving a few 20–27B models to hermes, pi,
   or OpenCode.) Pick a model per persona using the table above — advice,
   not requirements.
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
| `Stories/<Book>/Notebook.md` | The book's memory: premise, voice, characters, chapter plan, continuity ledger, open contradictions, `## Now` |
| `Stories/<Book>/NN - Title.md` | The chapters — plain prose files |
| `Stories/<Book>/archive/` | Snapshots taken before every revision |
| `Stories/<Book>/Exports/` | Rebuildable full-book Markdown and EPUB files |
| `CLAUDE.md` | Claude Code's role: librarian/mechanic, never writes prose |

## Compile a finished book

Ask any model with shell access to “compile the book”, or run:

```sh
./alice-compile "Book Name" --author "Author Name"
```

This combines the numbered chapter files, in order, into
`Stories/Book Name/Exports/Book Name.md` and a reader-ready `.epub` beside it.
It uses only Python's standard library—no Pandoc, Calibre, Word, package install,
or model call. Re-run it after revisions; exports are derived files and the
chapter Markdown remains the source of truth. Omit `--author` when you do not
want to add a name yet.

## Principles

- **Files are the memory.** Anything not written to a file dies with the
  model switch. Every playbook ends by updating the Notebook's `## Now`.
- **The Notebook is the context.** No model ever reads the whole book. A
  chapter is written from its plan plus the tail of the previous chapter,
  checked one at a time, and everything durable is compressed into the
  Notebook. Small local context windows are a design constraint here, not a
  failure mode.
- **One playbook per request.** Seeding never writes prose; checking never
  edits prose; revising never invents plot.
- **The ledger is law.** Continuity facts are append-only lines any model can
  extend and none may contradict — conflicts get flagged to you, the writer.
- **You are the orchestrator.** No model supervises another; you decide what
  happens next, one instruction at a time.
- **Any harness, any models.** The contract is plain markdown. The personas
  table above says what each role needs; nothing enforces the casting.
- **A dead run costs nothing.** Every phase writes its state into the
  Notebook before ending; if a run crashes mid-phase, say "status" to any
  model — it reconciles the Notebook against the files on disk and names the
  next step (rules in `AGENTS.md`).

> Personal, non-commercial experiment. Generated text can be wrong or
> repetitive — read your book.
