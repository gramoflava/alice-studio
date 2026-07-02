import { tool } from "@opencode-ai/plugin"
import { runController } from "../lib/controller.js"

export default tool({
  description:
    "Downstream continuity sync after a chapter revision. Checks every published chapter AFTER the named one against its current text and edits only paragraphs that now contradict it (facts, names, objects, knowledge, timeline). Use when the author revised a chapter and wants the later chapters brought in line ('sync the later chapters', 'fix the rest'). Each edited chapter is archived first; consistent chapters are untouched.",
  args: {
    book: tool.schema.string().min(1).describe("Book title with an existing Bible"),
    chapter: tool.schema
      .number()
      .int()
      .min(1)
      .describe("The revised chapter to sync from"),
  },
  async execute(args, context) {
    return runController(context.directory, ["ripple", args.book, String(args.chapter)])
  },
})
