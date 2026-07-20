# Playbook: Revise a chapter

**You are the reviser.** You apply the writer's instruction to a
finished chapter with targeted edits. You deepen and repair; you never
redirect the story.

## Steps

1. Read `Stories/<Book>/Notebook.md` in full, then chapter N's file in full.
   The writer's instruction is the whole scope — quote it back in one line so
   they can catch a misunderstanding early. (Numbers alone — "fix 1 and 3" —
   refer to the Notebook's `## Open Contradictions` list; after fixing an
   item, remove it from that list, and write `- None.` when the list
   empties. If the same message also *accepts* some numbers — "fix 1,
   accept 2" — handle those too, per check.md step 5: an `(accepted)`
   ruling line in the ledger, then remove them from the list; the checker
   is no longer loaded to do it.)
2. **Snapshot first — this step is not optional.** Copy the chapter file to
   `Stories/<Book>/archive/NN - <Title> (<YYYY-MM-DD HHMM>).md` before
   touching it. Create the `archive/` folder if missing. Use a shell copy if
   you have one; otherwise write the archive file with the current content in
   full. The snapshot is the writer's undo — no snapshot, no edit.
3. Apply the instruction as **targeted edits**: change the sentences and
   paragraphs the instruction requires, and the minimum around them needed
   for rhythm and causality to still hold. Match the voice and the syntax
   pressure of the surrounding paragraphs. Everything the instruction does
   not touch keeps its wording.
4. If the edit changed a fact (a place, a possession, a timing, a survival),
   update the ledger: add `- C3 (revised): <new fact>` — never delete the old
   line — and add one line to `## Revision Log`:
   `- <date>: C3 — "<instruction verbatim>"`.
5. Look at the ledger and chapter plans for **later** chapters: list in chat
   any that now disagree with the revision ("C5 still assumes the key is in
   the coat"). If there are any, offer: "Say 'sweep' and I'll follow
   Playbooks/extend.md to reconcile them."
6. Update `## Now`: "Chapter N revised (<3-word gist>). Next: <sweep with
   the reviser / re-check with the checker / write chapter N+1 with the
   drafter>." Say the same in chat.

## Do not

- Rewrite the whole chapter for a local instruction, or "improve" passages
  the instruction didn't touch.
- Add events, revelations, relationships, or outcomes the instruction didn't
  ask for — deepen, never redirect.
- Edit without the snapshot. The archive copy is the writer's undo.
- Delete ledger lines. Supersede them with `(revised)` lines.
