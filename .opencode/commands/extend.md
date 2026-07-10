---
description: Add new planned chapters to an existing story (even a finished one)
agent: alice
---

The deterministic controller ran directly inside this OpenCode command:

!`./alice-cli extend "$1" "$2" 2>&1`

Arguments are `BOOK INSTRUCTION` — what should happen in the new chapter(s),
captured verbatim from the author. Use only the controller output above. Do not
call any tool and never rerun it. If it returns `ready`, name the new planned
chapter(s) and offer to write the first one. If it says `BLOCKED` or `blocked`,
explain the exact diagnostic. Never write prose here.
