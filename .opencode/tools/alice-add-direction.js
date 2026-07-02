import { tool } from "@opencode-ai/plugin"
import { runController } from "../lib/controller.js"

export default tool({
  description:
    "Record author steering onto an existing Story Bible before its chapters are written. Use when the author adds plot or intent direction after the Bible exists (e.g. describing what should happen in a specific chapter). Pass a chapter number to attach the note to one not-yet-written chapter, or omit it to apply the note to the whole story. This never writes prose; it only updates the plan the writer will follow.",
  args: {
    book: tool.schema.string().min(1).describe("Book title with an existing Bible"),
    notes: tool.schema
      .string()
      .min(1)
      .describe("The author's direction, captured verbatim as the intent for this chapter or story"),
    chapter: tool.schema
      .number()
      .int()
      .min(1)
      .optional()
      .describe("Optional chapter number to attach the direction to; omit for whole-story direction"),
  },
  async execute(args, context) {
    const argv = ["add-direction", args.book]
    if (args.chapter != null) argv.push(String(args.chapter))
    argv.push(args.notes)
    return runController(context.directory, argv)
  },
})
