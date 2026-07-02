---
description: Change an already-published chapter through the revision engine
agent: alice
---

For chapter `$2` of `Stories/$1/`, capture the author's requested change
verbatim and call `alice-revise` with it. The engine edits only the paragraphs
the change touches, archives the prior version to `.alice/archive/$1/`, and
updates the manifest. Never move, rewrite, or delete published files yourself.

If the author wants the chapter redone from scratch rather than changed, say
plainly that scoped revision is the supported path and offer to apply their
notes as one revision instruction. After a revision lands, offer
`alice-ripple` when later chapters build on the changed content.
