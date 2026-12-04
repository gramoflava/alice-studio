# Playbook: Write Chapter N

**Goal:** Turn the workshopped Chapter N beat sheet into a complete, vivid
chapter on disk, verify its mechanics and continuity with the crew, and update
the book's living memory so Chapter `N+1` starts clean.

## Steps

1. **Ground yourself before drafting:**
   - Read `studio/craft.md`.
   - Read `Books/<Book>/Bible.md` (especially `## Voice` and `## Characters`),
     `Books/<Book>/State.md`, and the **last ~10 paragraphs** of Chapter `N-1`
     (if `N > 1`).
   - If any new characters or world rules were invented during workshopping,
     add them to `Books/<Book>/Bible.md` now.
2. **Draft the complete chapter via **Writer** (`call_crew` with `role: "writer"`), then save to `Books/<Book>/NN - <Title>.md`:**
   - Pass `Books/<Book>/Bible.md`, `Books/<Book>/State.md`, any active voice file
     (`Books/<Book>/voices/<slug>.md`), and (if `N > 1`) the previous chapter
     tail, plus a clear beat sheet & target length in `instruction`.
   - Save Writer's returned prose directly to `Books/<Book>/NN - <Title>.md`
     with `write_file`.
   - Plain prose only: `# <Title>` on line 1, then the story. No beat labels,
     no notes, no word counts, no meta commentary.
   - Cover every agreed beat in causal order, opening at the agreed hinge and
     ending on the agreed changed condition.
   - Aim for the full target length from the first pass (default ~2,000–2,500
     words, or whatever `Bible.md` sets). Deepen sensory grounding, dialogue
     subtext, and physical causality rather than summarizing or padding.
3. **Run the deterministic mechanical linter:**
   ```sh
   python3 studio/lint.py check "Books/<Book>/NN - <Title>.md"
   ```
   - Fix any hard failures (meta leakage, duplicate/near-duplicate sentences,
     title echo) and address genuine warnings (heavy content-word repetition,
     watch-verb pileups, rhythm uniformity, em-dash/semicolon clusters) in one
     clean rewrite pass. Re-run `lint.py` to confirm clean.
4. **Run the tight crew:**
   - **Cheshire** (`studio/crew/cheshire.md`) — *Unbiased cold-read.* Pass
     **ONLY** `Books/<Book>/NN - <Title>.md` (never `Bible.md`, `State.md`,
     `Timeline.md`, or chat history).
   - **Caterpillar** (`studio/crew/caterpillar.md`) — *Continuity & state.*
     Pass `Bible.md`, `State.md`, `Timeline.md`, and `Books/<Book>/NN - <Title>.md`.
   *(If your harness supports parallel subagents, run Cheshire and Caterpillar
   in parallel.)*
5. **Reconcile crew findings:**
   - If Caterpillar flags a **canon or timeline contradiction**, fix it in the
     chapter if it's an obvious drafting slip — or surface it to the writer
     with 2–3 concrete options if it's a real creative fork.
   - If Cheshire flags a **clear prose or clarity flaw** that doesn't change
     agreed plot, you may either polish it silently before finishing or present
     Cheshire's top 2–3 notes to the writer to decide.
   - Apply Caterpillar's updates:
     - Append the new `## Chapter NN — <Title>` block to `Books/<Book>/Timeline.md`.
     - Rewrite `Books/<Book>/State.md` with the new Clock/Positions,
       Conditions & Gear, Knowledge & Tension, and Open Threads.
6. **Hand off cleanly in chat:**
   - Link the finished chapter file and state its word count.
   - Share a brief 2–3 bullet highlight of Cheshire's cold-read (what landed +
     any optional polish worth considering) and confirm `State.md` &
     `Timeline.md` are updated.
   - Invite the writer: go read it and tell you what to tweak, or jump straight
     into workshopping Chapter `N+1`.

## Do not

- Paste the whole chapter into chat — the file on disk is the chapter.
- Leak `Bible.md`, `State.md`, or beat sheets into Cheshire's context.
- Leave `State.md` or `Timeline.md` stale after writing a chapter.
- Create `drafts/` or `archive/` folders inside `Books/<Book>/`.
