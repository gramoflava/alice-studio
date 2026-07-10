---
description: Record author direction onto a chapter before it is written
agent: alice
---

The deterministic controller ran directly inside this OpenCode command:

!`./alice-cli add-direction "$1" "$2" "$3" 2>&1`

Arguments are `BOOK CHAPTER NOTES` — the chapter the direction belongs to and the
author's intent for it. Use only the controller output above. Do not call any
tool and never rerun it. If it returns `ready`, confirm the direction was
recorded onto the named chapter and offer to write it. If it says `BLOCKED` or
`blocked`, explain the exact diagnostic. Do not answer with another terminal
command and never write prose here.
