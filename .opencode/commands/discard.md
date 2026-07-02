---
description: Discard one failed or unwanted uncommitted chapter transaction
agent: alice
---

Discard only through the current `review_required` checkpoint. Read its exact
checkpoint id and call `alice-resolve-checkpoint` with action `discard`. Never
delete a transaction directly. Transactions live under `.alice/work/`; published
chapters, `Bibles/`, and `.alice/archive/` are untouched.
