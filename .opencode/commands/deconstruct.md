---
description: Deconstruct an existing story directly inside OpenCode
agent: alice
---

Usage: `/deconstruct <source> "<new book>" <voice-pack>`.
The bounded controller ran directly inside this OpenCode command:

!`./alice-cli deconstruct "$1" "$2" "$3" 2>&1`

Use only the controller output above. Do not call any tool and never rerun it.
On success, report the new Story Bible path and tell the user to review it and
set `Status: ready`. On `BLOCKED`, explain the exact diagnostic and offer
concrete choices. Do not write prose or answer with a terminal command.
