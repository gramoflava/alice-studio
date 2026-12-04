# alice-studio

An agentic fiction workshop built around **discovery co-writing**, **living
continuity**, and a **tight crew of specialist subagents** — driven either by
any coding agent harness that reads `AGENTS.md` (Claude Code, Codex, OpenCode,
Antigravity, Cursor, pi, etc.) or directly through the **standalone Rust
runner** in `app/`.

No custom workflow state machine. No model-switching ceremony. No drafts folder
clutter. Just plain markdown files, a deterministic prose linter, and clear
role boundaries.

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
   `Books/<Book>/NN - <Title>.md`, runs the deterministic linter to catch
   mechanical prose tics, and dispatches her crew:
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
├── app/                       # Standalone Rust runner (Cargo workspace)
│   ├── alice-core/            # Decoupled async engine (SSE, tools, crew firewall, sessions, compaction, lint)
│   └── alice-cli/             # v1 streaming REPL (`alice-studio --setup`, live crew visibility)
└── Books/                     # Ready-written and in-progress books
    └── <Book>/
        ├── Bible.md           # Premise, Voice, Characters, World Rules, Horizon
        ├── State.md           # Living World State (rewritten each chapter, ~1 page)
        ├── Timeline.md        # Append-only chronological Event Log
        └── 01 - <Title>.md    # Chapters (git is version history; no drafts/)
```

## Standalone Rust runner (`app/`)

Run Alice directly against any OpenAI-compatible endpoint (oMLX, Ollama,
llama.cpp, LM Studio, OpenRouter, etc.) with no external coding-agent harness
and zero Python runtime dependency:

```sh
# Build the release binary (once)
cd app && cargo build --release

# Configure endpoint, API key, fetch available models, and assign personas
./app/target/release/alice-studio --setup

# Start a workshop session with Alice (or --last / --resume <id>)
./app/target/release/alice-studio

# Single-turn / scripted prompt (combinable with --last)
./app/target/release/alice-studio --last -p "status"
```

What the runner provides:
- **Live orchestration visibility** — streams Alice's tokens alongside clear
  status badges for every tool call and crew dispatch (`Cheshire`,
  `Caterpillar`, `White Rabbit`).
- **Code-enforced Cheshire firewall** — blocks `Bible.md`, `State.md`,
  `Timeline.md`, and `studio/` from ever entering Cheshire's context window.
- **Sessions & context compaction** — JSONL sessions stored outside the repo,
  automatic pruning of old tool payloads, and automatic/manual (`/compact`)
  compaction.
- **Built-in linter & compiler** — `alice-studio lint <chapter.md>` and
  `alice-studio compile "Books/<Book>"`.
- **Native UI ready** — `alice-core` emits a clean async `EngineEvent` stream
  so a native desktop UI (e.g. Tauri v2) can plug directly into it later.

## External harness tools

When driving `studio/` from an external coding agent (Claude Code, Codex,
OpenCode, Antigravity, etc.), the zero-dependency Python linter/compiler works
standalone:

```sh
python3 studio/lint.py check "Books/<Book>/01 - Title.md"
python3 studio/lint.py compile "Books/<Book>" -o "/tmp/Book.md"
```

## Books included

- ***The Quiet Helm*** — 4-chapter space-opera allegory (7,298 words) written
  through the redesigned workshop with `Bible.md`, `State.md`, `Timeline.md`,
  Cheshire cold-reads, and Caterpillar continuity audits preserved alongside
  the chapters.
- ***The Salt Clock*** — 2-chapter miniature written end-to-end by the
  standalone Rust harness (`app/`) running against local oMLX
  (`gemma-4-26b-a4b` + `qwen3.8-flash-next`).
- **Earlier finished books** from previous studio runs: *A Sky Made of Nerves*,
  *An Atlas of Absences*, *Bee*, and *The Winter Relay*.

## Branches

- `main` — Current workshop (discovery co-writing, living state, tight crew,
  and standalone Rust runner).
- `less-is-more` — Frozen snapshot of the manual local-model playbook variant.
- `archive/local-director` — Frozen snapshot of the earlier OpenCode + Python
  local-director experiment.

> Personal, non-commercial experiment. Generated prose can still drift or
> repeat — read your book.
