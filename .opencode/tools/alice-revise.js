import { tool } from "@opencode-ai/plugin"
import { runController } from "../lib/controller.js"

export default tool({
  description:
    "Apply the author's change to an ALREADY-WRITTEN chapter — e.g. 'trim the technical bit at the end', 'cut that paragraph', 'rename X to Y'. The engine edits only the paragraphs the change touches and preserves everything else exactly; the prior version is archived first. Pass the author's instruction verbatim. Never rewrite prose in chat instead of calling this.",
  args: {
    book: tool.schema.string().min(1).describe("Book title with an existing Bible"),
    chapter: tool.schema.number().int().min(1).describe("The published chapter to revise"),
    instruction: tool.schema
      .string()
      .min(1)
      .describe("The change to make, captured verbatim from the author"),
  },
  async execute(args, context) {
    return runController(context.directory, ["revise", args.book, String(args.chapter), args.instruction])
  },
})
