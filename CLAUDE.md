# Alice Studio — directing the engine from Claude Code

Alice is a local multi-agent fiction engine. A deterministic Python controller
runs bounded model stages (Hatter drafts, Hare expands, Duchess/White Knight
converge, Caterpillar verifies) against a local oMLX server. **Claude Code is a
first-class director shell**: speak to the writer in plain language, drive the
engine through `./Alice` in Bash, and relay its one-line answers.

## The one front door

Every writer-facing action goes through `./Alice respond <verb>` (returns one
human sentence on stdout, progress on stderr). Direct controller ops return
`alice.outcome/v1` JSON instead. Never simulate stages in chat, never write
manuscript prose yourself, never edit `Stories/` or `Bibles/` by hand — the
harness owns the manuscripts.

```sh
./Alice respond status                          # what the story needs next
./Alice respond continue                        # write the next chapter
./Alice respond start "Book" "premise"          # begin a new story → voice question
./Alice respond voice "Book" "sci-fi"           # pick voice → model-planned Bible
./Alice respond direction "Book" "notes" [N]    # steer before a chapter is written
./Alice respond revise "Book" "instruction" [N] # edit a published chapter
./Alice respond ripple "Book" [N]               # sync later chapters after a revision
./Alice respond extend "Book" "what happens next"  # add chapters to any story
./Alice respond reply "the writer's decision"   # answer a pending checkpoint
```

Direct (JSON) equivalents when you need measurements: `./Alice chapter "Book" N`,
`story`, `inspect`, `plan-story`, `extend`, `ripple`, `revise`, `add-direction`,
`resolve "Book" N <checkpoint-id> <action> [value]`, `reset-story "Book" [--yes]`.

The routing decision tree lives in `Flows/director.mmd`; the loop shapes are in
`Flows/chapter-loop.mmd` and `Flows/revise-ripple.mmd`. Follow them.

## Rules of the road

- **Long-running:** a chapter takes 15–25 minutes of local inference (Cydonia
  is a dense 24B; the critique loop adds 2-4 Qwen calls). Run chapter/story
  commands in the background and poll.
- **One controller at a time:** the oMLX lease refuses concurrent runs. If a run
  was killed, remove the stale lease: `rm -f .alice/work/.omlx.lease`.
- **Stopping a run:** `pkill -f alice_studio` stops the in-flight model call;
  the pipeline is resumable — rerunning continues from the last durable stage.
- **Checkpoints:** every failure or gate carries a checkpoint with enumerated
  actions. Resolve through `respond reply` or `resolve`; never work around one.
- **Planning:** `plan-story`/`extend` use the White Queen (planner) and fall back to a
  deterministic template on any failure (`ALICE_PLANNER=template` forces it).
  The plan outcome may carry the White Queen's open questions — put them to the
  writer, fold answers in via `direction`.
- **oMLX:** must be running (`open -a oMLX`), serving the models in
  `Studio.toml`; the key lives in `.env`. Check: `curl -s 127.0.0.1:1114/v1/models
  -H "Authorization: Bearer $OMLX_API_KEY"`.
- **Tests:** `PYTHONPATH=.alice/src python3 -m unittest discover -s .alice/tests`.
  Mocked oMLX only; run live chapters only after the suite is green.
- **After editing personas/voices/Craft Rules/Studio.toml:** the OpenCode/Pi
  shells need a relaunch; the controller reads `Studio.toml` live.

## Division of labor

The writer answers *whys and major whats* (premise, creative forks, gate
overrides). The engine owns *hows and minor whats*. As director, decide routine
plumbing yourself; surface only genuine creative decisions — and when the writer
gives an idea, capture it verbatim in `direction`/`extend`/`revise` instructions
rather than paraphrasing it away.
