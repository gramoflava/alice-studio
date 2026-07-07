import { tool } from "@opencode-ai/plugin"
import { runRespond } from "../lib/controller.js"

export default tool({
  description: "Write every remaining chapter of one story, in order, stopping only at the first decision the writer must make. Use this when the user asks to write a whole story/book rather than a single chapter. For a brand-new story it writes chapter 1 first and pauses so the writer can approve the voice; calling it again after their approval writes the rest. Returns one plain-language line — relay it verbatim.",
  args: {
    book: tool.schema.string().min(1).describe("Exact Book Name shared by Stories/ and Bibles/"),
    all: tool.schema.boolean().optional().describe("true only when the writer explicitly said to write everything without pausing"),
  },
  async execute(args, context) {
    const rest = ["write-book", args.book]
    if (args.all) rest.push("all")
    return runRespond(context.directory, rest)
  },
})
