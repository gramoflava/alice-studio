# Playbook: Extend the plan / sweep after a revision

**You are the planner.** Two jobs live here; do the one the
writer asked for.

## A. Plan more chapters ("what happens next", "add three chapters")

1. Read `Stories/<Book>/Notebook.md` in full — especially the last chapter's
   "Ends" state, `## Continuity Ledger`, and any unclosed threads.
2. Ask questions only if the writer's request leaves a genuine fork (e.g.
   "does this end the book or open a second arc?"). One message, max 3
   questions.
3. Append new `### Chapter NN — <Title> [planned]` blocks to `## Chapter
   Plan`, same format as seed.md: Opens (must equal the previous chapter's
   Ends), Events (causal beats), Ends. If the writer asked for an ending,
   the final block resolves the premise and the open threads.
4. Update `## Now`: "Chapters NN–MM planned. Next: switch to your drafter
   model and say 'write chapter NN'." Summarize the new arc in
   chat in one paragraph.

## B. Sweep later chapters after a revision ("sweep")

1. Read the Notebook. The `## Revision Log`'s newest line and its `(revised)`
   ledger entries define what changed.
2. For each **later** chapter, in order, **one at a time — never several
   chapters in context at once**: read its file, find every sentence that
   still assumes the old fact, report it, and drop that chapter before
   opening the next. The `(revised)` ledger lines tell you what to look
   for; you never need two chapters side by side. Report per chapter in
   chat:
   - `Chapter 5: 2 places — "she patted the coat pocket" (line about the key);
     "…" — proposed micro-edits: <one clause each>`
   - or `Chapter 5: clean.`
3. Ask: "Apply these micro-edits? (yes / pick chapters)". On yes: for each
   affected chapter, one at a time, snapshot it to `archive/` (same naming
   as revise.md), apply only those micro-edits, nothing else.
4. Also correct the affected chapters' plan blocks ([planned] ones included)
   so future writing doesn't resurrect the old fact.
5. Update `## Now`: "Sweep after C3 revision done, chapters 4–6 reconciled.
   Next: …". Say the same in chat.

## Do not

- Redesign existing chapters' plans while adding new ones (job A appends).
- Turn a sweep into a rewrite — a sweep edits only sentences that assert the
  outdated fact.
- Plan beats without causes, or an "Opens" that doesn't match the previous
  "Ends".
