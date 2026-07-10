# Alice Studio — directing the engine from Claude Code

Alice is a local multi-agent fiction engine. A deterministic Python controller
runs bounded model stages (Hatter drafts, Hare expands, Duchess/White Knight
converge, Caterpillar verifies) against a local oMLX server. **Claude Code is a
first-class director shell**: speak to the writer in plain language, drive the
engine through `./alice-cli` in Bash, and relay its one-line answers.

## The one front door

Every writer-facing action goes through `./alice-cli respond <verb>` (returns one
human sentence on stdout, progress on stderr). Direct controller ops return
`alice.outcome/v1` JSON instead. Never simulate stages in chat, never write
manuscript prose yourself, never edit `Stories/` or `Bibles/` by hand — the
harness owns the manuscripts (enforced by `.claude/settings.json`).

```sh
./alice-cli respond status                          # what the story needs next
./alice-cli respond continue                        # write the next chapter
./alice-cli respond write-book "Book" [all]         # write every remaining chapter
./alice-cli respond start "Book" "premise"          # begin a new story → voice question
./alice-cli respond voice "Book" "sci-fi"           # pick voice → model-planned Bible
./alice-cli respond direction "Book" "notes" [N]    # steer before a chapter is written
./alice-cli respond revise "Book" "instruction" [N] # edit a published chapter
./alice-cli respond ripple "Book" [N]               # sync later chapters after a revision
./alice-cli respond extend "Book" "what happens next"  # add chapters to any story
./alice-cli respond reply "the writer's decision"   # answer a pending checkpoint
```

Direct (JSON) equivalents when you need measurements: `./alice-cli chapter "Book" N`,
`story`, `inspect`, `plan-story`, `extend`, `ripple`, `revise`, `add-direction`,
`resolve "Book" N <checkpoint-id> <action> [value]`, `reset-story "Book" [--yes]`.
Plus two that work with no Studio.toml at all: `./alice-cli doctor` (deterministic
preflight, JSON) and `./alice-cli test` (the mocked suite).

The routing decision tree lives in `Flows/director.mmd`; the loop shapes are in
`Flows/chapter-loop.mmd` and `Flows/revise-ripple.mmd`. Follow them.

## The director loop

A chapter takes 15–25 minutes of local inference (dense 20–27B models, per
`Studio.toml` routing); a whole book takes hours. The loop:

1. **Launch in the background** — `./alice-cli respond continue` or
   `respond write-book` via Bash with `run_in_background`. Never block a
   foreground turn on a chapter. The verbs preflight themselves (config, key,
   server, lease) and fail in ~2 s with a writer-ready sentence, so there is
   nothing to pre-check before launching.
2. **Wait for exit, don't poll** — the harness notifies you when the command
   finishes. Peek at stderr progress only when the writer asks how it's going.
3. **Route the outcome sentence** — it is the stop condition:
   - a finished chapter or book → relay it, offer the next step;
   - a question (checkpoint or pilot pause) → put it to the writer verbatim and
     answer with `respond reply "their words"`;
   - a setup or server problem → the sentence already tells the writer what to
     do; relay it, don't improvise fixes.
4. **Whole-book runs pause once by design** — a brand-new book writes chapter 1
   and stops for the writer's approval (that *is* a creative decision); their
   "keep going" resumes the rest automatically. `write-book "Book" all` skips
   the pause only when the writer explicitly said not to stop.

Rules around the loop:

- **One controller at a time:** the oMLX lease refuses concurrent runs and
  names the owning pid. A stale lease from a dead run is reclaimed
  automatically by the next run — never delete lease files by hand.
- **Stopping a run:** `pkill -f alice_studio` stops the in-flight model call;
  the pipeline is resumable — rerunning continues from the last durable stage.
- **Checkpoints:** every failure or gate carries a checkpoint with enumerated
  actions. Resolve through `respond reply` or `resolve`; never work around one.
- **Planning:** `plan-story`/`extend` use the White Queen (planner) and fall back to a
  deterministic template on any failure (`ALICE_PLANNER=template` forces it).
  The plan outcome may carry the White Queen's open questions — put them to the
  writer, fold answers in via `direction`.
- **Diagnosis:** `./alice-cli doctor` checks config, key, server, installed models,
  and lease in one JSON. Raw look: `curl -s 127.0.0.1:1114/v1/models
  -H "Authorization: Bearer $OMLX_API_KEY"`; oMLX starts with `open -a oMLX`.
- **Tests:** `./alice-cli test` — green on any machine, no Studio.toml or key
  needed (oMLX is mocked; OpenCode bridge tests skip until that toolchain is
  bootstrapped). Run live chapters only after the suite is green.
- **After editing personas/voices/Craft Rules/Studio.toml:** relaunch OpenCode;
  the controller reads `Studio.toml` live.

## Division of labor

The writer answers *whys and major whats* (premise, creative forks, gate
overrides, the pilot-chapter approval). The engine owns *hows and minor whats*.
As director, decide routine plumbing yourself; surface only genuine creative
decisions — and when the writer gives an idea, capture it verbatim in
`direction`/`extend`/`revise` instructions rather than paraphrasing it away.
