# alice-studio

An agentic fiction workshop built around **discovery co-writing**, **living
continuity**, and a **tight crew of specialist subagents** — driven by any
coding agent harness that reads `AGENTS.md` (Claude Code, Codex, OpenCode,
Antigravity, Cursor, pi, etc.).

No custom orchestration engine. No model-switching ceremony. No drafts folder
clutter. Just plain markdown files, a tiny zero-dependency Python linter, and
clear role boundaries.

## How it works

You talk to **Alice** — your ghostwriter and creative partner.

1. **Spark** — Tell Alice a rough premise and what you're imagining for
   Chapter 1. She helps you find the voice (with short taster passages if you
   want), sketches the opening cast, and sets up the book without forcing you
   to outline all 20 chapters upfront.
2. **Workshop** — Riff on the next chapter together. Alice reads the book's
   `State.md` (current clock, locations, broken gear, injuries, loose threads),
   pitches directions, writes short samples on request, and asks sharp
   questions until the chapter feels alive.
3. **Write** — Say *"write it."* Alice drafts the full chapter to
   `Books/<Book>/NN - <Title>.md`, runs `studio/lint.py` to catch mechanical
   prose tics, and dispatches her crew:
   - **Cheshire** reads the chapter *cold* — with zero knowledge of the Bible,
     beat sheet, or chat history — for an unbiased editorial read.
   - **Caterpillar** checks timeline/date math, logs hard facts into
     `Timeline.md`, and rewrites `State.md` so the next chapter inherits every
     consequence automatically.
   - **White Rabbit** (on demand) verifies narrow real-world facts so physical
     and technical constraints feel real.
4. **Read or keep rolling** — Go read the chapter on disk, ask for targeted
   revisions, or jump straight into workshopping the next chapter while Alice
   keeps the whole book cohesive.

## Structure

```text
alice-studio/
├── AGENTS.md                  # Universal contract (Alice + crew routing)
├── studio/                    # The "mind" — usable by any external harness
│   ├── craft.md               # Permanent fiction craft bedrock
│   ├── lint.py                # Deterministic prose linter & book compiler (stdlib only)
│   ├── crew/
│   │   ├── cheshire.md        # Unbiased cold-reader / editor (unpoisoned context)
│   │   ├── caterpillar.md     # Continuity keeper & State/Timeline updater
│   │   └── white-rabbit.md    # Narrow real-world fact scout
│   ├── playbooks/
│   │   ├── spark.md           # Start a new book (lightweight, voice-first)
│   │   ├── workshop.md        # Co-discover Chapter N with living-state hooks
│   │   ├── write.md           # Draft to disk + lint + crew passes
│   │   └── revise.md          # Targeted edits + state/ripple reconciliation
│   └── voices/                # Optional reusable voice starting points
└── Books/                     # Ready-written and in-progress books
    └── <Book>/
        ├── Bible.md           # Premise, Voice, Characters, World Rules, Horizon
        ├── State.md           # Living World State (rewritten each chapter, ~1 page)
        ├── Timeline.md        # Append-only chronological Event Log
        └── 01 - <Title>.md    # Chapters (git is version history; no drafts/)
```

## Tools

```sh
# Run deterministic prose checks on a chapter (word count, repetition, rhythm, meta-leakage)
python3 studio/lint.py check "Books/<Book>/01 - Title.md"

# Compile all chapters of a book into a single readable markdown manuscript
python3 studio/lint.py compile "Books/<Book>" -o "/tmp/Book.md"
```

## Books included

- ***The Quiet Helm*** — 4-chapter space-opera allegory (7,298 words) written
  through the redesigned workshop with `Bible.md`, `State.md`, `Timeline.md`,
  Cheshire cold-reads, and Caterpillar continuity audits preserved alongside
  the chapters.
- **Earlier finished books** from previous studio runs: *A Sky Made of Nerves*,
  *An Atlas of Absences*, *Bee*, and *The Winter Relay*.

## Branches

- `main` — Current workshop (discovery co-writing, living state, tight crew).
- `less-is-more` — Frozen snapshot of the manual local-model playbook variant.
- `archive/local-director` — Frozen snapshot of the earlier OpenCode + Python
  local-director experiment.

> Personal, non-commercial experiment. Generated prose can still drift or
> repeat — read your book.
