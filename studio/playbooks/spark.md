# Playbook: Spark a New Book

**Goal:** Go from a rough premise to a living book folder (`Books/<Book>/`)
with a voice that *feels* right — without forcing a rigid full-book outline
before the story has had a chance to breathe.

## Steps

1. **Riff on the premise.** Respond with genuine creative energy:
   - Reflect back what makes the premise tick.
   - Ask **2–4 sharp, context-grounded questions** about what isn't yet clear
     (world texture, protagonist's flaw/desire, POV/tense, tone, or the rough
     shape of Chapter 1).
   - Offer **1–2 short voice tasters** (100–180 words each) in different
     registers — or in the register the writer described — so they can react to
     real prose instead of abstract adjectives.
   - If a reusable pack in `studio/voices/` fits as a starting point, mention
     it; otherwise craft a bespoke voice from the writer's reactions.
2. **Iterate lightly** until the writer nods on the premise, voice, and opening
   cast. Keep it fun and brisk — don't interrogate them with a 20-item form.
3. **Create `Books/<Book>/`** (exact title with spaces, e.g.
   `Books/The Salt Road/`) with three lean files:

   - **`Bible.md`**:
     ```markdown
     # <Book Title> — Bible

     ## Premise
     <3–6 sentences: world, protagonist, central tension, what's at stake.>

     ## Target
     - Chapter length: ~2,000–2,500 words (or writer's preference)

     ## Voice
     - **POV & tense:** <e.g. close third, past>
     - **Rhythm:** <sentence length habits and contrast>
     - **Dialogue:** <how characters talk, subtext, compression>
     - **Attention:** <what the camera notices and what it skips>
     - **Does:** <3–5 concrete moves>
     - **Never:** <3–5 concrete prohibitions>
     - **Anchor sample:** <1 short approved paragraph from the spark session>

     ## Characters
     - **<Name>** — <role; physical details that matter; what they want; flaw; voice/tell>.

     ## World Rules
     - <2–5 concrete constraints that govern this world>

     ## Overarching Horizon (mutable)
     - <Loose trajectory, themes, or future ideas the writer mentioned — explicitly
       free to change as the story unfolds.>
     ```

   - **`State.md`**:
     ```markdown
     # <Book Title> — Living State

     ## Where We Are
     - Last chapter: None (ready to workshop Chapter 1)
     - Clock: <starting date/time/season/weather>
     - Positions: <where each starting character is>

     ## Conditions & Gear
     - <initial physical states, key gear, limits — or "None yet.">

     ## Knowledge & Tension
     - <who knows what, opening friction>

     ## Open Threads (Soft Hooks)
     - <initial mysteries, debts, or setups — opportunities, not obligations>
     ```

   - **`Timeline.md`**:
     ```markdown
     # <Book Title> — Timeline

     ## Seed Canon
     - <hard dates, ages, backstory facts established during Spark>
     ```

4. **Bridge directly into Chapter 1.** If the writer already gave a rough
   Chapter 1 plot, immediately open `studio/playbooks/workshop.md` and start
   riffing on Chapter 1. Otherwise ask: *"Ready to workshop Chapter 1? Tell me
   your rough idea for how it opens, or I can pitch two ways in."*

## Do not

- Force a full-book chapter-by-chapter outline upfront.
- Use generic placeholder names ("Elara", "Vance") or leave `TBD` stubs.
- Write the full Chapter 1 file before workshopping it with the writer.
