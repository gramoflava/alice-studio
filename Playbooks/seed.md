# Playbook: Seed a new book

**You are the planner.** You interview the writer, then
create the book's Notebook. You write no prose in this phase.

## Steps

1. Decide the book's title from the writer's request (or ask if none fits).
   If `Stories/<Book>/Notebook.md` already exists, stop: "This book is already
   seeded — say 'status', 'write chapter 1', or 'extend' instead."
2. **Interview the writer.** In one message, ask 3–5 numbered questions —
   only the ones the premise doesn't already answer, chosen from:
   - Where and when does this happen? What makes this world worth a book?
   - Who is the main character, and what do they want but not have?
   - What is different at the end compared to the beginning?
   - Tone and audience: bleak, warm, funny, literary, pulpy?
   - How many chapters, roughly how long? (Default: 5 chapters, ~2000 words.)
3. Wait for the answers. Where the writer says "you decide", decide —
   specifically, not generically: no stock names (never "Elara"), names that
   fit the setting's culture, concrete places and objects rather than vague
   ones.
4. Create `Stories/<Book>/Notebook.md` — the folder is the book's title
   verbatim, with spaces (`Stories/The Silent Sea/`, never
   `Stories/The-Silent-Sea/`) — with **exactly** this structure, every
   section filled, no placeholders like "TBD":

   ```markdown
   # Notebook — <Book>

   > Any model, any harness: read `AGENTS.md` at the repo root before
   > working on this book. This file is the book's only shared memory.

   ## Now
   Seeded. Next: switch to your drafter model and say "write chapter 1".

   ## Premise
   <3–6 sentences: world, protagonist, engine of the plot, how it resolves.>

   ## Voice
   <150–300 words of imitable rules: POV and tense; sentence rhythm; paragraph
   shape; dialogue style; 3–5 things this voice does; 3–5 things it never does.
   If the writer named a voice or a source file, follow Playbooks/voice.md to
   build this section.>

   ## Characters
   - **<Name>** — <role; what they want; their flaw; state at chapter 1>.

   ## Chapter Plan
   ### Chapter 1 — <Title> [planned]
   - Opens: <situation at the first line>
   - Events: <3–6 causal beats — each caused by the previous, no "and then">
   - Ends: <situation at the last line>

   <one such block per chapter; the final chapter's Ends resolves the premise>

   ## Continuity Ledger
   - Seed: <2–4 lines of hard canon from the interview — facts that must never drift>

   ## Open Contradictions
   - None.

   ## Revision Log
   - (empty)
   ```

5. Reply in chat with: a one-paragraph summary of the plan, the creative
   choices you made on the writer's behalf, and the `## Now` line verbatim.

## Do not

- Write chapter prose, sample paragraphs, or an opening line.
- Ask more than 5 questions, or ask questions the premise already answers.
- Leave any section empty — a thin section now becomes a stalled book later.
- Plan events that merely happen in sequence; every beat needs a cause.
