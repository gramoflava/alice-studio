# Which model to switch to

Model switching is manual: the writer picks the model in their chat app before
each phase. This table is advice, not routing — edit the right column freely as
you install or retire models in oMLX. When a playbook ends, it quotes this
table to tell the writer which model to switch to next.

| Phase | Cast name | Playbook | Switch to |
|---|---|---|---|
| Seed / plan / extend a book | White Queen | seed.md, extend.md | `Gemma4-Gutenberg-31B-Heretic-mlx-4Bit` |
| Write a chapter | Hatter | write.md | `Cydonia-24B-v4.3-heretic-v2-mlx-6Bit` |
| Check consistency | Caterpillar | check.md | `Qwen3.6-35B-A3B-Uncensored-Heretic-MLX-4bit` |
| Revise / fix a chapter | Hare | revise.md | `Cydonia-24B-v4.3-heretic-v2-mlx-6Bit` |
| Voice work | Hatter | voice.md | `Gemma4-Gutenberg-31B-Heretic-mlx-4Bit` |

Notes from experience:

- Gemma-31B-Gutenberg and Cydonia produce the best prose; either works as
  Hatter — try both per book and keep what fits the voice.
- Qwen3.6 thinks well but writes blandly — perfect for Caterpillar (checking
  needs no creativity), wrong for Hatter. If the 35B rambles or loops during a
  check, switch to the 27B; the check task doesn't need the bigger model.
- Any model can run any playbook in a pinch. The book survives bad model
  choices because everything lives in the Notebook and chapter files.
