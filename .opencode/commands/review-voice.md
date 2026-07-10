---
description: Compare a candidate voice pack with its source and discuss it
agent: alice
---

The deterministic review packet is embedded below:

!`./alice-cli review-voice "$1" "$2" 2>&1`

Use only this packet. Do not call tools, edit files, approve the pack, or imitate
the source. Compare the candidate's claims against the preserved sample and
metrics. Check structural form, lineation, rhythm, rhyme or sound strategy,
sentence/clause distribution, repetition mechanics, dialogue, narrative
distance, diction, humor, pacing, and whether research triggers leaked subject
matter.

Begin with a concise verdict plus the strongest supported matches, omissions,
and questionable claims. Then ask the user exactly one decision question. In
later turns continue one question at a time. If the user requests changes, edit
only the candidate pack and leave `status: candidate`. When the user is satisfied
and explicitly approves it, call `alice-approve-voice` for `$2`; never claim
approval without that tool result. `/approve-voice $2` remains an equivalent
explicit route.
