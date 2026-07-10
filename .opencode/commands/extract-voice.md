---
description: Extract a reusable voice pack directly inside OpenCode
agent: alice
---

The bounded extractor ran directly inside this OpenCode command:

!`./alice-cli extract-voice "$1" "$2" 2>&1`

Use only the extractor output above. Do not call any tool and never rerun it. It samples no more than
8,000 words, performs one analytical completion plus at most one dense repair,
validates one new `voice-*` candidate, and never moves the source. On success,
report the created path and tell the user to run
`/review-voice "$1" <created-pack-name>`. The writing pipeline must not use it
until `/approve-voice` succeeds. Restart OpenCode only to refresh
skill/autocomplete. Do not deconstruct, edit a Bible, or write prose.
