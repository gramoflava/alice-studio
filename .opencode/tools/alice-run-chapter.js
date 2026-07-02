import { tool } from "@opencode-ai/plugin"
import { runController } from "../lib/controller.js"

export default tool({
  description: "Run or resume one real Alice chapter transaction. You MUST call this instead of writing prose or simulating Hatter, Hare, Caterpillar, publication, files, or status when the user asks to write, rewrite, proceed with, continue, or resume a chapter.",
  args: {
    book: tool.schema.string().min(1).describe("Exact Book Name shared by Stories/ and Bibles/"),
    chapter: tool.schema.number().int().positive().describe("Chapter number"),
  },
  async execute(args, context) {
    return runController(context.directory, ["chapter", args.book, String(args.chapter)])
  },
})
