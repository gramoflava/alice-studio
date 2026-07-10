---
description: Sync later chapters with an earlier chapter's revision
agent: alice
---

The deterministic controller ran directly inside this OpenCode command:

!`./alice-cli ripple "$1" "$2" 2>&1`

Arguments are `BOOK CHAPTER` — the already-revised chapter to sync from. The
controller checks every published chapter after it and edits only paragraphs
that now contradict the revision, archiving each edited chapter first. Use only
the controller output above. Do not call any tool and never rerun it. Report
which chapters were edited and which were already consistent. If it says
`BLOCKED` or `blocked`, explain the exact diagnostic. Never write prose here.
