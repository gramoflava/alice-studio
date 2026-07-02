---
description: Plan the next chapter of an ongoing serial story
agent: alice
---

For the book named by the first argument in `$ARGUMENTS`, treat the remaining
text as what should happen next and call `alice-extend-story` with it verbatim.
The White Queen turns it into one detailed chapter plan continuing from the
published ending state; never author a plan or edit the Bible yourself.

If the author identifies this as the final chapter, include that in the
instruction so the plan resolves the story. After the plan lands, offer to
write the new chapter with `alice-run-chapter`.
