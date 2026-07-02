import { tool } from "@opencode-ai/plugin"
import { runController } from "../lib/controller.js"

export default tool({
  description: "Run planned incomplete chapters in order for one ready Bible. Use this when the user asks to write a whole story/book rather than a single chapter. The controller stops at the first review_required or blocked outcome.",
  args: {
    book: tool.schema.string().min(1).describe("Exact Book Name shared by Stories/ and Bibles/"),
  },
  async execute(args, context) {
    return runController(context.directory, ["story", args.book])
  },
})
