# Voice Packs

Voice packs are editable root files used only by Hatter and Hare. Select one by
exact name in each book's `Bibles/<Book>.md`.

Every pack specializes the permanent core in
`Craft Rules.md`; it should not repeat those generic rules.

## Included packs

- `voice-sci-fi-action` — compressed action, hard reversals already authorized by
  the plan, and sensory time dilation at high-pressure moments.
- `voice-reflective-travel` — patient movement through place, interior change,
  and scientifically grounded landscape detail.

## Create a pack

Extract one from prose already inside this project:

```text
/extract-voice SourceFolder "pack-name"
```

Alice samples at most 8,000 words and produces a reusable pack without copying
source phrases or moving the story. It remains a candidate until reviewed:

```text
/review-voice SourceFolder voice-pack-name
/approve-voice voice-pack-name
```

You may also create a pack manually:

Create `Voice - Your Name.md` with this shape:

```markdown
---
name: voice-your-name
status: candidate
description: Apply this voice when a Story Bible selects voice-your-name for Hatter or Hare.
---

# Voice name

## Shared contract
- Point of view, diction, imagery, and tonal rules.

## Hatter — first-pass criteria
- Scene construction, pacing, turns, dialogue, and paragraph rhythm.

## Hare — co-author criteria
- What to expand, sensory strategy, emotional depth, and restraint.

## Research triggers
- Facts Hare should send to White Rabbit instead of guessing.

## Avoid
- Failure modes specific to this voice.
```

The root filename is human-readable; its frontmatter `name` must begin with
`voice-`. Keep the pack reusable. Put book-specific choices in `Voice overrides:` in the Bible.
Neither layer may contradict the detailed chapter plan. Manually created
candidates also require `/approve-voice` before writing.
