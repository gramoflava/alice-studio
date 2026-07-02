---
name: extract-voice
description: Extract a reusable Hatter/Hare voice pack from story samples inside this project without reading an entire book or copying its phrases. Use when the user invokes /extract-voice or asks Alice to derive a new voice from existing prose.
---

# Extract voice

Create one compact root-level `Voice - <Human Name>.md` whose frontmatter names
`voice-<slug>`. Do not move, edit,
deconstruct, or quote from the source story.

Every extracted pack begins as `status: candidate`. It cannot enter the writing
pipeline until the user reviews and explicitly approves it.

## Bound the sample

1. Resolve the source inside this project and establish file order.
2. Sample 4–6 passages across the available material: opening, dialogue, action
   or movement, interior/reflective prose, description, and an ending when
   present. Prefer 800–1,500 words per passage; never load more than 8,000 source
   words total.
3. If the source is shorter than 8,000 words, read it once. If reliable order or
   a representative sample cannot be established, ask one precise question.

## Extract observable craft

Infer patterns, not subject matter:

- POV, tense, narrative distance, and access to thought;
- distribution and purpose of short, medium, and long sentences;
- clause shapes, sentence openings, paragraph length, fragments, punctuation,
  repetition, and transitions;
- diction, register, concreteness, figurative density, and recurring image logic;
- dialogue ratio, attribution, subtext, interruption, and character distinction;
- pacing, exposition delivery, scene entry/exit, description order, interiority,
  humor, restraint, and handling of emotion;
- how action is made legible and which moments receive expansion;
- source-specific weaknesses that the pack should not reproduce.

Separate strong recurring traits from accidental tics. Describe functions rather
than imposing numeric quotas. Do not include source names, character names,
settings, plot facts, recognizable phrases, or imitation examples in the pack.

Frequency is not proof of quality. Repeated fragments, uniform staccato, repeated
sentence openings, constant sensory saturation, automatic bodily reactions,
technical noun piles, and the same metaphorical conversion of every emotion may
be source weaknesses. Put them in `Avoid` unless the samples demonstrate clear,
selective contrast. "Punchy" must remain a change of rhythm, never the default
rhythm. Do not use `e.g.` examples or sample-derived phrases in directives.

Apply an abstraction test to every bullet: it must still make sense after all
characters, locations, professions, technologies, species, and plot objects are
replaced. Describe "analytical perception," not a particular machine; "active
environment," not a particular storm; "specialized terminology," not named
equipment. Genre tendency may be summarized, but source worldbuilding never
becomes a voice rule.

## Write the pack

Normalize the requested name to `voice-<slug>`. The folder and frontmatter name
must match. Ask before replacing an existing pack.

Use only this structure:

```markdown
---
name: voice-<slug>
status: candidate
description: Apply this extracted voice when a Story Bible selects voice-<slug> for Hatter or Hare.
---

# Human-readable name

## Voice fingerprint
## Shared contract
## Hatter — first-pass criteria
## Hare — co-author criteria
## Research triggers
## Avoid
```

Keep it reusable across stories and between 400 and 800 words. The fingerprint
summarizes the voice in 4–6 bullets. Hatter criteria govern scene construction,
syntax, pacing, dialogue, and restraint. Hare criteria identify what to deepen
and how without making every paragraph denser. `Avoid` records both generic
failure modes and source tics worth excluding.

`Research triggers` contains only externally checkable facts such as physiology,
technology, geography, history, species, materials, or real places. Stylistic
questions and character interpretation do not belong there.

The core fiction craft layer remains authoritative beneath the new pack. A pack
may deliberately prefer a cadence or device; it must not authorize plot changes,
copied language, or a caricature of the source.

## Verify and stop

Confirm folder/frontmatter agreement, candidate status, required sections, word range, no source
proper nouns or copied phrases, and actionable differences between Hatter and
Hare. Report the created path and a fingerprint of at most 100 words. Do not edit
a Story Bible or begin deconstruction.
