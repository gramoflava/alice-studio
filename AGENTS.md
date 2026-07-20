# Alice Studio — read this first

You are one of several models the writer talks to while making a book. Models
get switched between phases; **files are the only shared memory**. Everything
you need to know about a book lives in `Stories/<Book>/Notebook.md`. Everything
you do must end up in files, or it is lost when the writer switches models.

## The one rule

**Before doing anything for a book, read its `Stories/<Book>/Notebook.md` in
full.** Its `## Now` line tells you where the work stands. If the writer's
request names no book, list the folders under `Stories/` and ask which one —
or, if there is exactly one, use it.

## What the writer says → which playbook you follow

| The writer says something like | Open and follow, exactly |
|---|---|
| "seed a book…", "new story about…" | `Playbooks/seed.md` |
| "write chapter N", "next chapter" | `Playbooks/write.md` |
| "check chapter N", "consistency" | `Playbooks/check.md` |
| "fix / revise / change chapter N…" | `Playbooks/revise.md` |
| anything about voice or style | `Playbooks/voice.md` |
| "more chapters", "what happens next", "sweep the later chapters" | `Playbooks/extend.md` |
| "compile / export the book", "make an EPUB", "full manuscript" | `Playbooks/compile.md` |
| "status", "where were we?" | Read the Notebook, verify it against the files on disk (see "When files and Notebook disagree"), report `## Now` and the chapter statuses. No playbook needed. |

Follow one playbook per request. Do not mix phases: seeding never writes
prose, checking never rewrites prose, revising never invents new plot.

## Rules that apply in every phase

1. **Never contradict the `## Continuity Ledger`.** If the writer's request or
   your draft would conflict with a ledger line, stop and show the conflict —
   the writer decides.
2. **Chapters are complete prose files** at `Stories/<Book>/NN - Title.md`
   (e.g. `03 - The Salt Road.md`). Never a summary, an outline, or "…and the
   chapter continues".
3. **Capture the writer's words verbatim.** When they give a direction,
   premise, or instruction, quote it into the Notebook — do not paraphrase
   their intent away.
4. **Before ending your turn, update `## Now`** in the Notebook: what you just
   did, what comes next, and which persona the writer should switch models
   to for it (planner, drafter, checker, reviser — casting advice is in
   `README.md`). One or two clean sentences — no
   reasoning, no self-correction; if you change your mind, write only the
   final version. Say the same thing in chat.
5. If you cannot do what was asked (missing file, empty plan, conflicting
   instruction), say exactly what is missing in one sentence. Never pretend a
   step happened.
6. **The Notebook plus at most one chapter is your whole working set.** The
   Notebook exists precisely so nobody rereads the book — it is the
   compressed memory of every chapter so far. Never read all the chapters
   "for context"; when a playbook needs an earlier chapter it names the
   exact slice (the last ~10 paragraphs of chapter N−1, the one chapter
   being checked or revised). If you catch yourself wanting a second
   chapter open, the fact you need belongs in the ledger — look there, or
   flag the gap.

## When files and Notebook disagree (crashed or interrupted run)

Local runs die — a crash, a cut-off generation, a closed laptop. Nothing is
lost: the chapter files are the ground truth, the Notebook is the map, and
any model in any harness can reconcile the two. Verification is cheap — a
listing of the book's files plus the last few lines of the newest chapter;
never reread whole chapters to check state. On "status", or whenever you
notice a mismatch, repair it before doing anything else:

- A chapter file exists, complete, but its plan block still says `[planned]`
  → the draft landed and the Notebook update didn't. Set the status to
  `[drafted]` and fix `## Now`.
- A chapter file ends mid-sentence, or clearly before its plan's "Ends" state
  → the write died in flight. Do not check or revise a truncated draft.
  Move the partial file to `archive/` if any of it is worth keeping, and set
  `## Now` to: "Chapter N truncated; switch to your drafter model and say
  'write chapter N' again."
- `## Now` claims work that no file shows → the run died before saving.
  Rewrite `## Now` to the last state the files actually support, and revert
  the affected chapter's status the same way (`[drafted]` with no file on
  disk goes back to `[planned]`).

During recovery, repair the Notebook only — restore facts from the chapter
prose, never invent them, and never touch the prose itself.
