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
| "status", "where were we?" | Read the Notebook, report `## Now` and the chapter statuses. No playbook needed. |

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
   did, what comes next, and which model the writer should switch to for it
   (look up the phase in `Models.md`). One or two clean sentences — no
   reasoning, no self-correction; if you change your mind, write only the
   final version. Say the same thing in chat.
5. If you cannot do what was asked (missing file, empty plan, conflicting
   instruction), say exactly what is missing in one sentence. Never pretend a
   step happened.
