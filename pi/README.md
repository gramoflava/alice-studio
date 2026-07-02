# Alice in Pi — proof of concept

A writer-facing front end for Alice Studio running on [Pi](https://pi.dev),
purely local against your oMLX provider. The goal: **just talk.** No commands, no
chapter numbers, no checkpoint IDs, no JSON.

## Launch

From the project root:

```sh
./alice-pi
```

That starts Pi with your `omlx` provider, the Alice extension
([alice-studio.mjs](alice-studio.mjs)), a writing-director system prompt
([alice-system.md](alice-system.md)), and Pi's built-in coding tools turned off
so the model only has Alice's writing tools.

## Try it

Type plain language — the model routes to a tool, the tool calls
`./Alice respond …`, and you see one human line back:

- *"Let's write a story called Bee about a small AI that outlives its creator."*
- *"sci-fi"* (when it asks for a voice)
- *"In chapter 2 it thinks it's abandoned, then learns its creator died."*
- *"write it"* → *"keep going"*
- when a chapter is flagged: *"expand it"* / *"keep it as is"* / *"scrap it"*
- on a finished chapter: *"trim the technical bit at the end"*, then *"sync the
  later chapters"*
- past the planned ending: *"add a chapter where they wake up"*

## How it works

```
you (plain words) → Pi model → one Alice tool → ./Alice respond <verb> …
                                                   → presentation.render() → one human line
```

The whole "brain" is shell-agnostic Python ([respond.py](../.alice/src/alice_studio/respond.py),
[presentation.py](../.alice/src/alice_studio/presentation.py),
[intent.py](../.alice/src/alice_studio/intent.py)). The Pi extension is a thin
adapter; an OpenCode adapter or a future web app would be the same shape.

You can also drive the front door directly, no shell at all:

```sh
./Alice respond status
./Alice respond continue
./Alice respond reply "expand it"
```

## Proof-of-concept limits

- Tool routing relies on the Pi model (Gemma 4 by default; override with
  `ALICE_PI_MODEL=<id> ./alice-pi`). The routing contract lives in
  `Flows/director.mmd`; a deterministic `input`-event router is the next
  robustness step.
- The repo's `AGENTS.md` (written for the controller) is still loaded by Pi as
  project context. Harmless here, but a Pi-specific context file is a later
  cleanup.
