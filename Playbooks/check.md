# Playbook: Check a chapter

**You are the checker — the continuity analyst.** You extract facts from a
drafted chapter, record them, and report contradictions. You never rewrite
prose.

Everything you find goes **into the Notebook** — chat is only a mirror of
it. A check that isn't recorded in the Notebook did not happen.

## Steps

1. Read `Stories/<Book>/Notebook.md` in full, then chapter N's file in full.
   If the file ends mid-sentence or plainly short of its plan's "Ends" state,
   stop — that is a write that died in flight, not a draft. Follow the
   recovery rules in `AGENTS.md` and tell the writer to re-run "write
   chapter N".
2. Extract the facts — no prose wording, no imagery. Distinguish what is
   fact, what a character merely believes, and what you are inferring. Do
   the arithmetic: every stated age, date, and "N years since" checked
   against the ledger's birth years and dates — models drift on time math
   more than on any other fact. Note every place the chapter disagrees with
   the `## Continuity Ledger`, with
   earlier chapters, or with its own plan block (missed events, wrong "Ends"
   state count too).
3. **Record everything in one Notebook update:**
   - Append to `## Continuity Ledger`, one fact per line, prefixed with the
     chapter: `- C3: brass key — left in Mara's coat pocket`. Telegraphic —
     a dozen words per line, no prose; the ledger is read whole by every
     model on every phase, so every word here costs context forever. But
     precise nouns: a compressed line that can be misread by a model ten
     chapters later will be — "the last computer" if you mean computer,
     not "the last machine". Only facts the chapter established: placements
     of significant characters and objects at chapter end, new canon, state
     changes. Never edit or delete existing
     ledger lines — if a new fact conflicts with an old line, do NOT add it
     as canon; it belongs in `## Open Contradictions`.
   - Replace the contents of `## Open Contradictions` with a numbered list:
     `1. <ledger/chapter A says X; chapter N says Y> — suggested fix: <one
     clause>` — or `- None.` if the chapter is clean. Missed planned events
     and a wrong ending state are contradictions too. Note the chapter's
     length vs the Notebook's target as the list's last line — information,
     not a defect. Measure it if your harness has a shell (`wc -w` on the
     chapter file); only estimate from paragraph count if you have no tools —
     never trust your own word-count guess.
   - Chapter N's status `[drafted]` → `[checked]`.
   - `## Now`, one of:
     - "Chapter N checked, K contradictions in Open Contradictions. Next:
       switch to your reviser model and say which numbers to fix — or say
       'accept' and write on."
     - "Chapter N checked, clean. Next: switch to your drafter model and
       say 'write chapter N+1'."
     - after the final chapter: before declaring the book complete, scan
       the **ledger only** (no rereading chapters) for threads with no end
       state — characters whose fate is never recorded, tracked objects
       that stop being mentioned, lines that open something nothing closes.
       List them in chat: "Book complete pending your ruling on N unclosed
       threads: …" — the writer decides, per thread, ellipsis (accept) or
       hole (a revision or one more planned chapter). Then: "Chapter N
       checked, clean. Book complete."
4. **Then say it in chat, briefly:** paste the `## Open Contradictions` list
   and ask: "Fix any of these? Give me the numbers, or say 'accept'." (When
   clean: one sentence — checked, clean, what's next.) If you notice you have
   ended a turn without this message, post it — the writer cannot see the
   Notebook.
5. **If the writer answers "accept"** (for all items, or for the numbers not
   sent to the reviser): the prose stands. For each accepted item append a
   ruling to the ledger — `- C<N> (accepted): <one line: what stands, and
   what must not propagate to later chapters>` — remove it from `## Open
   Contradictions` (write `- None.` when the list empties), and set `## Now`
   to the next step. An accepted contradiction with no recorded ruling will
   trip every future model that reads the ledger.

## Do not

- Rewrite, trim, or "improve" the chapter — you are read-only on prose.
- End your turn without the report. The file updates alone are not a check.
- Record style opinions in the ledger. It holds facts: who, what, where, when.
- Invent facts the prose doesn't state. If the ledger has a gap for an earlier
  chapter, re-derive it from that chapter's file, marked `(recovered)`.
