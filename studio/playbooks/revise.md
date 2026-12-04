# Playbook: Revise a Chapter

**Goal:** Apply targeted edits to an existing chapter without rewriting
untouched passages, then keep `Timeline.md`, `State.md`, and any later chapters
in sync.

## Steps

1. **Confirm scope:** Read `Books/<Book>/Bible.md`, `State.md`, `Timeline.md`,
   and the target chapter `Books/<Book>/NN - <Title>.md`. Quote the writer's
   revision instruction back in one line so scope is unmistakable.
2. **Edit cleanly in place:**
   - Git is the version history — do not create `archive/` or duplicate files.
   - Change only the sentences and paragraphs the instruction requires, plus
     the minimum connective tissue needed for rhythm and causality to hold.
   - Match the surrounding voice, syntax pressure, and POV.
3. **Run the deterministic linter:**
   ```sh
   python3 studio/lint.py check "Books/<Book>/NN - <Title>.md"
   ```
   Fix any introduced duplication, repetition, or mechanical issues.
4. **Update memory & check downstream ripples:**
   - If the revision changed any hard fact (timing, injury, gear state,
     location, survival, who knows what), run **Caterpillar**
     (`studio/crew/caterpillar.md`) on the revised chapter:
     - Append a `### Revision (<YYYY-MM-DD>) — Chapter NN` superseding note to
       `Timeline.md` (never delete earlier history).
     - Update `State.md` if the changed fact still applies at the current tip
       of the book.
   - If later chapters (`N+1`, `N+2`, …) already exist on disk, check them **one
     at a time** for sentences that still assume the old fact. List affected
     chapters and proposed micro-edits in chat and ask before touching them.
5. **Report briefly:** What changed, lint status, whether `Timeline.md` /
   `State.md` were updated, and any downstream chapters that need a ripple pass.

## Do not

- Rewrite untouched sections of a chapter during a targeted revision.
- Silently edit later chapters without listing the proposed micro-edits first.
- Delete old `Timeline.md` lines — supersede them cleanly.
