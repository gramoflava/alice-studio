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
   - **Seven** (on demand) turns a selected passage into a canon-accurate
     image-generation prompt plus a Markdown image placeholder ready to insert
     after the paragraph.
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
├── app/                       # Standalone Rust runner & Studio UI (Cargo workspace)
│   ├── alice-core/            # Decoupled async engine (SSE, tools, crew firewall, sessions, compaction, lint)
│   ├── alice-ui/              # Unified Reading + Writing Studio UI (chapters left, reader center, Alice & crew right)
│   └── alice-cli/             # CLI entry point (`ui`, `--setup`, REPL, `init-custom`, `doctor`, `lint`, `compile`)
├── custom/                    # User-owned overrides (gitignored; never overwritten on update!)
│   ├── studio.toml            # Schema-versioned static lint thresholds & Cheshire rules
│   ├── craft.md               # Extra craft rules appended beneath studio/craft.md
│   ├── crew/                  # Extra per-role instructions (e.g. cheshire.md, caterpillar.md)
│   └── voices/                # Your own reusable custom voice packs (*.md)
└── Books/                     # Ready-written and in-progress books
    └── <Book>/
        ├── Bible.md           # Premise, Voice, Characters, World Rules, Horizon
        ├── State.md           # Living World State (rewritten each chapter, ~1 page)
        ├── Timeline.md        # Append-only chronological Event Log
        └── 01 - <Title>.md    # Chapters (git is version history; no drafts/)
```

## Standalone Rust runner & Studio UI (`app/`)

Run Alice directly against any OpenAI-compatible endpoint (oMLX, Ollama,
llama.cpp, LM Studio, OpenRouter, etc.) with no external coding-agent harness,
no Node/npm, and no Python runtime dependency. We do not ship prebuilt
binaries — build once from source with Rust (`rustup`, stable toolchain):

### Build from source

**macOS / Linux:**
```sh
# Install Rust once (if not installed): https://rustup.rs
cargo build --release --manifest-path app/Cargo.toml && rm -f ./alice-studio && cp app/target/release/alice-studio ./alice-studio
```

**Windows (PowerShell):**
```powershell
# Install Rust once (if not installed): https://rustup.rs
cargo build --release --manifest-path app/Cargo.toml; Copy-Item app\target\release\alice-studio.exe .\alice-studio.exe
```

*(Uses pure-Rust `rustls` TLS and an embedded frontend — no OpenSSL, Node, or
OS WebView SDKs required on macOS, Linux, or Windows.)*

### Run the Reading + Writing Studio UI (default)

**macOS / Linux:**
```sh
./alice-studio
```

**Windows (PowerShell):**
```powershell
.\alice-studio.exe
```

This opens a single unified workspace in your browser on
`http://127.0.0.1:4173` (stops cleanly on `Ctrl-C`, no background service):
- **Left collapsible sidebar:** Book selector, chapter list with word counts,
  `Bible.md` / `State.md` / `Timeline.md` living memory, **Voices** (pull
  system or personal voices into the book, edit them with or without Alice,
  promote back to `custom/voices/`, and toggle them as `@voice:<slug>` chat
  skills for multi-voice passages or system-report inserts), book stats, and
  one-click `.md` export.
- **Center reading & editing view:** Editorial serif reader (paper/night theme
  toggle), Telegra.ph-style distraction-free **Edit** mode (`Cmd/Ctrl+S`),
  inline image rendering, clickable lint badge, text selection bar (**@ Quote
  to Alice** or **🎨 Image prompt (Seven)**), **🎛 Voice Builder** popup
  (edit rules, upload reference prose to extract a voice, regenerate 2–3 sample
  paragraphs), and previous/next chapter navigation.
- **Right collapsible sidebar:** Streaming chat with Alice, live active-persona
  & subagent activity (`Alice`, `Cheshire`, `Caterpillar`, `White Rabbit`,
  `Seven`), 1-click **Copy** buttons on prompt blocks, clipboard image paste
  (`Cmd/Ctrl+V`) / `📎` upload into `Books/<Book>/images/`, context token
  meter, `/compact`, and an in-UI **⚙ Setup** modal.

### Or use the terminal CLI (100% parity for agents & scripts)

```sh
# Start a terminal workshop session with Alice (or --last / --resume <id>)
./alice-studio cli

# Configure endpoint, API key, fetch available models, and assign personas
./alice-studio --setup

# Single-turn / scripted prompt (combinable with --last)
./alice-studio --last -p "status"

# CLI parity commands (every UI action is also scriptable by an agent)
./alice-studio epub "Books/The Quiet Helm" -o /tmp/TheQuietHelm.epub
./alice-studio image-prompt "The Quiet Helm" --text "selected passage..."
./alice-studio attach-image "The Quiet Helm" ./scene.png
./alice-studio voice-sample studio/voices/system-report.md --prompt "Airlock fault."
./alice-studio voice-extract ./reference.md --name my-voice --out custom/voices/my-voice.md
```

What the runner provides:
- **Live orchestration visibility** — streams Alice's tokens alongside clear
  status badges for every tool call and crew dispatch (`Cheshire`,
  `Caterpillar`, `White Rabbit`).
- **Code-enforced Cheshire firewall** — blocks `Bible.md`, `State.md`,
  `Timeline.md`, `studio/`, and `custom/` from ever entering Cheshire's context
  window.
- **Sessions & context compaction** — JSONL sessions stored in your OS local
  app-data directory (zero clutter in `Books/`), automatic pruning of old tool
  payloads, and automatic/manual (`/compact`) compaction.
- **Built-in linter & compiler** — `alice-studio lint <chapter.md>` and
  `alice-studio compile "Books/<Book>"`.

## Customizing Alice (update-safe `custom/` folder)

Never edit files inside `studio/` — put all personal voices, crew rules, and
static linter thresholds in `custom/` (gitignored, so `git pull` never causes
merge conflicts):

```sh
# Create starter templates in custom/ (safe to re-run; never overwrites existing files)
./alice-studio init-custom

# Verify custom/ schema compatibility and see guided upgrade hints after updating alice-studio
./alice-studio doctor
```

What you can customize in `custom/`:
- **`custom/studio.toml`** (`schema_version = 1`):
  - `[lint]` — tune `min_words`, `max_words`, `max_em_dashes`, `max_semicolons`,
    `max_watch_per_1k`, `min_repeat_count`, `check_title_echo`, `extra_stop_words`
    (e.g. character names), and `banned_phrases`. Read by both `alice-studio`
    and `studio/lint.py`.
  - `[cheshire]` — configure `prose_extensions` (what counts as prose),
    `extra_blocked_names`, and `extra_focus` (what Cheshire should look for).
- **`custom/craft.md`** — appended beneath `studio/craft.md` for Alice.
- **`custom/crew/cheshire.md`** (or `caterpillar.md`, `white-rabbit.md`) —
  appended to that crew member's instructions.
- **`custom/voices/*.md`** — reusable custom voice packs discovered alongside
  `studio/voices/`.

If a future `alice-studio` release changes keys or crew roles, unknown keys are
ignored safely instead of crashing, and `alice-studio doctor` (or `/doctor` in
chat) prints exact guidance on what to update.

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
