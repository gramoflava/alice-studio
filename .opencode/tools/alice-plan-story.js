import { tool } from "@opencode-ai/plugin"
import { runController } from "../lib/controller.js"

export default tool({
  description: "Create the canonical ready Story Bible from a hidden new-story intake and selected voice. Use this after the author chooses a voice for a fresh story; do not ask the author to supply chapter titles or a Bible unless required facts are missing.",
  args: {
    book: tool.schema.string().min(1).describe("Book title from the existing new-story intake"),
    voice: tool.schema.string().min(1).describe("Selected voice pack, e.g. voice-sci-fi-action or sci-fi"),
    directions: tool.schema.string().optional().describe("All author constraints already stated: chapter count, ending requirements, title preferences, and premise refinements"),
  },
  async execute(args, context) {
    return runController(context.directory, ["plan-story", args.book, args.voice, args.directions || ""])
  },
})
