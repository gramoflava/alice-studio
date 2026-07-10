---
description: Start a new serial story intake and choose its voice
agent: alice
---

Use this syntax: `/new-story "Book Name" "initial premise"`.

The deterministic intake ran directly inside this command:

!`./alice-cli start-story "$1" "$2" 2>&1`

Use only that result. Do not create prose. Ask the returned `next_question`
verbatim. When the author chooses a voice, call `alice-plan-story` with the
book, selected voice, and all author constraints already stated. Do not ask the
author to supply chapter titles or a Bible when they asked Alice to invent an
original story.
