# Alice Studio

Alice Studio is a local, sequential book-writing system. The author talks to
Alice in plain language through OpenCode; Alice's studio creates the
prose through the deterministic controller. Files are its API; chat is not
canonical memory. The visible root is the author-facing control surface.
`.alice/` and `.opencode/` are implementation directories. Persona files carry
their procedural contracts as mermaid flowcharts and their craft as prose;
`Flows/` holds the shell-level routing and loop diagrams.

## Visible layout

```text
Stories/Book Name/01 - Title.md       # finished prose only
Bibles/Book Name.md                   # sole canonical Story Bible
Studio.toml                            # local provider, models, role routing, budgets
Studio.toml.example                    # shareable template for Studio.toml
.env                                   # local oMLX key (never commit)
.env.example                           # shareable key template
Alice.md, Hatter.md, Hare.md, Caterpillar.md, White Rabbit.md
Craft Rules.md
Voice - <Name>.md                     # reusable voice packs
alice-cli                             # deterministic controller entry point
alice-opencode                        # compile adapters and launch OpenCode
```

`Stories/` holds no Bible, workflow metadata, or temporary prose. Every Bible
links chapters with `[[Stories/Book Name/01 - Title]]`.

`.alice/work/` holds transactions and manifests. `.alice/archive/` holds
originals and revisions. `.opencode/` contains generated adapters, commands,
tools, and dependencies. Never edit generated adapter files directly.

## Studio controls

`Studio.toml` is the only runtime registry. Create it from
`Studio.toml.example`; it defines the oMLX endpoint, model IDs and families,
role-to-model routing, temperatures, input/output budgets, timeouts, the
twelve-call ceiling, the 30-minute chapter ceiling, and the 90% automatic
length-exception floor. `.env` contains the `OMLX_API_KEY` and is never copied
into generated adapters. `[frontends.opencode]` bounds the persistent director
chat; generated limits for the other listed models derive from their controller
roles. All model and memory settings remain in this one registry.

Root persona files define role behaviour. Root voice files define reusable craft
profiles. `Craft Rules.md` is shared by Hatter and Hare. `./alice-opencode`
delegates to `./alice-cli`, which validates these files and compiles hidden
OpenCode adapters before launch. If root controls change while OpenCode is
running, quit it and restart through `./alice-opencode`.

## Cast

| Role | Responsibility |
| --- | --- |
| Alice | Director, bookkeeper, transaction outcomes, publishing |
| Hatter | First-pass chapter prose |
| Hare | Selective creative expansion of Hatter's draft |
| Caterpillar | Deconstruction and continuity extraction |
| White Rabbit | Bounded cited factual research |
| White Queen (internal) | Premise-specific chapter plans for plan-story and extend |
| Duchess (internal) | In-pipeline critique of a candidate against its brief |
| White Knight (internal) | Targeted paragraph fixes for the Duchess's issues |
| Bill the Lizard (internal) | Post-publish revisions and ripple continuity edits |

Alice may organize project files but never writes manuscript prose in primary
chat. Hatter, Hare, and Caterpillar receive only their assigned bounded inputs;
they never perform bookkeeping or access the filesystem during a completion.

## Controller contract

All writing passes use `./alice-cli chapter "Book Name" NN` or the OpenCode
`alice-run-chapter` tool for one chapter, and `./alice-cli story "Book Name"` or
`alice-run-story` for a full sequential book run. Never simulate stages in chat
and never directly chain Hatter → Hare → Caterpillar.

The plain-language layer adds `./alice-cli respond write-book "Book Name" [all]`:
a whole-book request recorded durably as `.alice/work/<Book>/BookRun.json`.
A brand-new book writes chapter 1 alone and pauses for the author's approval
(pass `all` only on an explicit don't-stop request); while the marker exists,
any `respond continue` — including one that follows a resolved checkpoint —
resumes the remaining chapters instead of writing just one. The marker clears
when the book completes or the story is reset.

`./alice-cli doctor` runs the deterministic preflight (config, key, server,
installed models, lease, pending reviews) and needs no `Studio.toml` to answer;
the respond layer runs the same cheap checks before every writing verb.
`./alice-cli test` runs the mocked suite against `Studio.toml.example`.

For a new named story without a Bible, Alice first calls `alice-start-new-story`
(`./alice-cli start-story "Book Name" "premise"`). It writes only a hidden intake
under `.alice/work/Intakes/` and returns the approved voice choices. Alice asks
that exact next question. When the author selects a voice, Alice calls
`alice-plan-story` (`./alice-cli plan-story "Book Name" voice-name "directions"`).
That controller operation creates `Bibles/Book Name.md` with `Status: ready`.
For ordinary original stories, Alice must not ask the author to provide chapter
titles or a Bible when the premise already states enough shape, such as chapter
count and ending requirement.

Each request emits one `alice.outcome/v1` result: `published`,
`already_published`, `review_required`, or `blocked`. A review outcome is
stored in `.alice/work/Book Name/Chapter NN/Outcome.json` and includes a
checkpoint ID, diagnosis, artifacts, measurements, and allowed actions.

Normal chapter path:

```text
Brief → Hatter Draft → Hare Candidate → critique/revise loop (≤2 passes)
     → Continuity Report → published chapter
```

Post-publish editorial path: `./alice-cli revise BOOK N "instruction"` applies
targeted paragraph edits; `./alice-cli ripple BOOK N` then reconciles every later
published chapter with the revision. `./alice-cli extend BOOK "instruction"`
appends White Queen-planned chapters to any existing Bible, including a finished
one. Flow diagrams for all of these live in `Flows/`.

There are at most twelve model completions per chapter (the normal path uses
4-6; the critique loop may add up to four). No chapter may run longer than 30
minutes. The controller owns all retries,
model-family switching, atomic writes, and cleanup. It keeps one project-wide
oMLX lease; concurrent controller runs fail immediately rather than competing
for unified memory, and a stale lease left by a dead run is reclaimed
automatically by the next run.

The controller restarts and checks oMLX before a family switch. A timeout,
malformed artifact, or transport failure gets exactly one retry with unchanged
inputs. It then blocks or asks for review; there are no autonomous tool loops.

## Gates and review

- Hare gets one targeted expansion if the candidate is short.
- At 90% or more of a chapter minimum, the controller records a chapter-specific
  length exception. Below 90%, it creates a length review checkpoint.
- Hatter gets one targeted style repair. Small non-corrupt residual defects may
  pass. Severe residual style defects create a checkpoint.
- Duplicate prose, malformed output, missing voice packs, and unresolved
  continuity contradictions never publish automatically.

Only act on review through the exact checkpoint ID:

```text
./alice-cli resolve "Book Name" 3 <checkpoint-id> retry_hare
./alice-cli resolve "Book Name" 3 <checkpoint-id> restart_from_brief
./alice-cli resolve "Book Name" 3 <checkpoint-id> lower_minimum 1700
./alice-cli resolve "Book Name" 3 <checkpoint-id> accept_style_exception
./alice-cli resolve "Book Name" 3 <checkpoint-id> discard
```

Alice must call `alice-resolve-checkpoint` for a natural-language choice. It may
report only the current controller outcome, never claim a retry, publication, or
discard without the tool result.

## Story reset

Use `./alice-cli reset-story "Book Name"` for a dry-run and
`./alice-cli reset-story "Book Name" --yes` for confirmed deletion. The reset is
bounded to the named book: `Stories/<Book>/`, `Bibles/<Book>.md`,
`.alice/work/<Book>/`, matching `.alice/work/Intakes/*.json`, `.alice/archive/`
entries for that book, and legacy `working/`/`Archive/` entries. Never delete
with raw shell commands during normal operation.

## Voice packs

Voice packs are root `Voice - <Name>.md` files with OpenCode skill frontmatter.
The Bible selects exactly one with `Voice pack: voice-name`; `Voice overrides:`
contains book-specific exceptions. A voice changes craft, never events or canon.

`./alice-cli extract-voice SourceFolder "name"` samples at most 8,000 words and
creates a candidate root voice file. Review with `./alice-cli review-voice source
voice-name`, then explicitly approve it. Candidate packs cannot enter writing.
The hidden skill catalog is regenerated immediately; restart OpenCode only to
refresh its current autocomplete/session catalog.

## Bibles, deconstruction, and serial work

`./alice-cli deconstruct SourceFolder "New Book" voice-name` leaves the source
unchanged, stages overlapping Caterpillar extractions under `.alice/work/`, and
creates `Bibles/New Book.md` with `Status: needs review`. It writes no prose.

Approved Bibles use `Status: ready`. `./alice-cli story "Book Name"` processes
planned incomplete chapters in order and stops at the first review or block.
For serial discovery, Alice creates and updates the same single Bible; it asks
only for information needed by the current chapter plan.

## Context discipline

Filesystem access does not authorize indiscriminate context. The controller
passes only the selected voice, compact Brief, bounded relevant Bible content,
and the current role artifact. It limits every prompt before an oMLX request and
blocks oversized context rather than silently truncating canon.
