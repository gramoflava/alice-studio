# alice-studio

> **Project parked — July 2026.** This experiment is paused. The deterministic
> sub-agents could operate, but the local director could not coordinate them
> reliably: the available director model was not consistently sophisticated
> enough, while stronger models plus their context and compaction exceeded this
> small machine's stable memory budget. Running several capable local models in
> one box proved impractical. The repository remains as an experiment and a
> reference, not an actively supported writing workflow.

A writing studio that runs entirely on your own machine. You tell Alice what
story you want, in plain language — "a space traveller wakes from stasis",
"write the next chapter", "make the storm arrive at night" — and her studio of
local models plans the book, writes it chapter by chapter, checks continuity,
and asks you only when a real creative decision comes up. Everything it
produces is a file you can open and diff: finished chapters in `Stories/`, each
book's plan in `Bibles/`. No cloud, no API bill; a MacBook with 36 GB of
unified memory is enough.

Three finished stories written this way live in [`Stories/`](Stories/):
*A Sky Made of Nerves*, *Bee*, and *The Winter Relay*. No summaries here —
they are short reads, and how each one came to be is in [Trivia](#trivia).

> **Disclaimer:** This is a personal, non-commercial experiment, not a hosted
> product or a production writing service. Alice and the other Carroll-inspired
> role names refer only to public-domain literary material; this project is not
> affiliated with Disney or any modern adaptation. Generated text can be wrong,
> repetitive, or incomplete—review every chapter before relying on it.

## Start

You need [oMLX](https://omlx.dev) (or any OpenAI-compatible local server) with a
few 20–27B models installed and Python 3.12+. Install OpenCode when you want the
conversational shell.

All configuration lives in two files you create once:

```sh
cp Studio.toml.example Studio.toml   # server URL + which model plays which role
cp .env.example .env                 # your local API key (OMLX_API_KEY)
```

`Studio.toml` is the whole control panel: the endpoint under `[provider]`, your
installed models under `[models.*]`, and who does what under `[roles.*]` —
swap any role to any model you have with a one-line edit. `.env` holds only the
key and is never compiled into anything.

## Entry points

There are two supported entry points:

```sh
./alice-opencode    # conversational: "write the next chapter"
./alice-cli doctor  # deterministic CLI: controller operations and diagnostics
```

`./alice-opencode` loads `.env`, validates `Studio.toml`, compiles the hidden
OpenCode adapters, and starts OpenCode. `./alice-cli` reaches the same controller
directly for scripts, Claude Code, tests, diagnostics, and explicit operations.
Both use `Studio.toml`; `[frontends.opencode]` sets the persistent director's
context/output and compaction policy, while `[roles.*]` sets controller budgets.
There is no second shell-specific model registry.

Do not edit `.opencode/` directly. After changing a persona, voice,
`Craft Rules.md`, or `Studio.toml`, quit your shell and relaunch it (OpenCode
recompiles adapters on launch; the controller reads `Studio.toml` live).

## What you edit

- `Studio.toml` — your local copy of `Studio.toml.example`: oMLX endpoint,
  installed models, role routing, and budgets.
- `.env` — your private `OMLX_API_KEY` only.
- `Alice.md`, `Hatter.md`, `Hare.md`, `Caterpillar.md`, `White Rabbit.md`
  — cast behavior.
- `Craft Rules.md` — permanent craft layer for Hatter and Hare.
- `Voice - *.md` — reusable writing voices.
- `Bibles/<Book>.md` — each book's canon and detailed chapter plan.

Published prose is in `Stories/<Book>/`. Runtime state, diagnostics, manifests,
and archival revisions live under `.alice/`.

## Everyday commands

In a chat shell, just say it in plain language — “write the next chapter”,
“keep going”, “write the whole book”, “what's next for my story?” The
plain-language layer (`./alice-cli respond <verb>`) maps that to the controller and
replies with one human sentence, no JSON or IDs. Inside OpenCode you can also
use `/chapter "Book" 3`.

Asking for the whole book writes every remaining chapter in one run — with one
deliberate pause: a brand-new book stops after chapter 1 so you can read it and
approve the voice before hours of writing. Say “keep going” and the rest of the
book follows without further hand-holding (or say “write it all, don't stop” up
front to skip the pause). If a chapter needs a decision mid-run, the studio
asks, and your answer resumes the book.

In a terminal, the direct controller commands are:

```sh
./alice-cli chapter "Book" 3
./alice-cli story "Book"
./alice-cli inspect "Book" 3
./alice-cli revise "Book" 2 "make the storm arrive at night"
./alice-cli ripple "Book" 2      # sync every later chapter with that revision
./alice-cli extend "Book" "add a chapter where the traveller wakes"
```

Claude Code is a first-class director shell too — see `CLAUDE.md`. The routing
and loop flowcharts every shell follows live in `Flows/`.

For a new story, either describe its title and premise to Alice or run:

```sh
./alice-cli start-story "Book" "initial premise"
```

This creates only a hidden intake and asks you to select an approved voice. It
does not write prose. After choosing a voice, Alice should create the canonical
ready Bible with:

```sh
./alice-cli plan-story "Book" voice-sci-fi-action "three chapters; final chapter ends the story"
```

If OpenCode asks you to provide a Bible for a fresh original story, restart it
through `./alice-opencode` so generated tools and instructions refresh.

To reset one test story back to zero ground:

```sh
./alice-cli reset-story "Book"        # dry-run
./alice-cli reset-story "Book" --yes  # delete that book's story, Bible, work, archive, and intake artifacts
```

Every writing command returns one JSON outcome: `published`,
`already_published`, `review_required`, or `blocked`.

When review is required, use its exact checkpoint ID:

```sh
./alice-cli resolve "Book" 3 <checkpoint-id> retry_hare
./alice-cli resolve "Book" 3 <checkpoint-id> restart_from_brief
./alice-cli resolve "Book" 3 <checkpoint-id> lower_minimum 1700
./alice-cli resolve "Book" 3 <checkpoint-id> accept_style_exception
./alice-cli resolve "Book" 3 <checkpoint-id> discard
```

## Voices and reconstruction

```sh
./alice-cli extract-voice SourceFolder "measured suspense"
./alice-cli review-voice SourceFolder voice-measured-suspense
./alice-cli approve-voice voice-measured-suspense
./alice-cli deconstruct SourceFolder "New Book" voice-measured-suspense
```

Voice extraction creates a root candidate file. Approval recompiles the hidden
skill adapter; restart OpenCode only to refresh its active catalog.

## Verification

```sh
./alice-cli test      # the whole suite; green on a fresh clone, no setup needed
./alice-cli doctor    # deterministic preflight: config, key, server, models, lease
```

The automated suite uses mocked oMLX responses and runs against
`Studio.toml.example`, so it needs no `Studio.toml`, no key, and no running
server (OpenCode bridge tests skip until that toolchain is bootstrapped).
`doctor` answers "why won't it write?" in one JSON — the chat shells run the
same checks before every writing command and answer in plain words. Run live
chapters only after the suite passes and the selected voice is approved.

## How the studio loops

The studio is built around one idea from agent design: *a loop is an agent
repeating cycles of work until a stop condition is met* — and the loop, not the
prompt, is what you engineer. Here that engineering is deliberately boring:

- **One chapter** is a bounded turn: brief → draft → expand → critique/revise
  (≤ 2 passes) → continuity, at most twelve model calls and thirty minutes,
  ending in one machine-readable outcome (`published`, `review_required`,
  `blocked`).
- **A whole book** is a goal loop over chapters: run until every planned
  chapter is published or a decision is genuinely the writer's. The request is
  recorded on disk, so "keep going" — even days later, even after answering a
  checkpoint — resumes the book, not just one chapter. New books pause once,
  after chapter 1, so you approve the voice before the studio commits hours
  ("pilot before scaling").
- **Verification is layered**: deterministic gates inside the pipeline, a
  second-model critique (Duchess judging, White Knight repairing), a mocked
  test suite (`./alice-cli test`), and a preflight (`./alice-cli doctor`) that turns
  every environment failure into one plain sentence.
- **Scheduling is intentionally absent.** Everything runs on your machine at
  your request; nothing waits on external triggers, so there are no cron jobs,
  no cloud runners, and the writer never learns a command.

## Technical details

Tested with:

| Component | Version |
|-----------|---------|
| [oMLX](https://omlx.dev) | 0.4.4 |
| [OpenCode](https://opencode.ai) | 1.17.11 |
| Python | 3.12+ |

### oMLX model notes

oMLX swaps model weights on demand via the OpenAI-compatible `/v1/chat/completions`
endpoint — no app restart needed. Supply the exact model id as registered in oMLX
(`Studio.toml → [models.*].id`). Swap cost is pure load time (~14 s for 20 B, ~33 s
for 24–27 B); minimise distinct model families per chapter to keep runs fast.

**Cydonia-24B-v4.3-oQ4** (`FurAbyss/Cydonia-24B-v4.3-oQ4`)  
Ships a `chat_template.jinja` file that oMLX reads natively — works out of the
box, no fix needed. The stories in `Stories/` were drafted with it as Hatter;
`Studio.toml.example` wires Hatter to Gemma instead, and any role can be routed
to any installed model with a one-line edit in your `Studio.toml`.

**Mistral-family models and `enable_thinking`**  
Qwen 3 supports a `chat_template_kwargs: {enable_thinking: false}` payload field
that suppresses chain-of-thought tokens. Mistral-based models (all Cydonia
variants) do not — sending it returns a 400. Set `thinking = false` in
`Studio.toml` under `[models.<id>]`; the controller then omits the kwarg for that
model. Default is `true` (kwarg sent).

### Planner design

`plan-story` and `extend` ask the White Queen — the planner role (Studio.toml
`[roles.white-queen]`) —
for a real, premise-specific chapter plan — titles, opening states, five-to-seven
active beats, exact ending states — validated deterministically before it enters
the Bible. On any model, transport, or validation failure the old premise-agnostic
template scaffold is used instead (`ALICE_PLANNER=template` forces it), so
planning can never dead-end a story. The White Queen may also return up to three open
questions for the author; answer them with `add-direction` or ignore them. Never
add story-specific `if "keyword" in premise` branches to the template fallback.

### Chapter quality loop

Between the style gate and continuity, each chapter now runs a bounded
draft→critique→revise loop: the Duchess (`[roles.duchess]`) judges the candidate
against its brief and voice, and the White Knight applies targeted
numbered-paragraph edits for her named issues (at most two passes,
guarded so a revision can never shrink or corrupt the candidate). The loop is
advisory — it improves the candidate or leaves it alone; the deterministic
gates still decide publishability.

### Revise → ripple

`revise` edits a published chapter through targeted paragraph edits; `ripple`
then checks every later published chapter against the revised text and
reconciles only what now contradicts it, archiving each prior version. This is
the downstream-corrections loop: change chapter 2, and chapters 3-N follow.

## Trivia

The idea was to build specifically on local inference and let the model generate
story content on demand. Three stories came out of it, one per era of the
engine — all in `Stories/`, none summarized here, so you can read them cold.

**A Sky Made of Nerves** is the oldest. I used Codex to plan the architecture,
then asked it to seed the first story with an idea of its own: "The theme:
anything you'd like to live through." That seed became the book. The early loop
needed a hand on its back the whole way — I prompted every continuation and
approved every step manually.

**Bee** came second. The loop kept stalling, so I switched to Claude, ran an
architectural review, and after some more hardening the engine could carry a
full chapter without supervision. This time I supplied only the synopsis myself.

**The Winter Relay** is the newest, written after the loop revamp. The engine
planned the book from a two-sentence premise, asked a few questions about the
world before writing a word, and produced all of its chapters through the
draft–critique–revise loop. When a detail in the first chapter was later
revised, the studio swept the rest of the book and corrected only the sentences
that no longer agreed.

This platform is not a finished product, and won't be finished by me, but it
was an interesting experiment in using loops and local inference.
