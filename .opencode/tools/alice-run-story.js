import { tool } from "@opencode-ai/plugin"
import { runRespond } from "../lib/controller.js"

export default tool({
  description: "Write every remaining chapter of one story, in order, stopping only at the first decision the writer must make. Use this when the user asks to write a whole story/book rather than a single chapter. For a brand-new story it writes chapter 1 first and pauses so the writer can approve the voice; calling it again after their approval writes the rest. The output is the authoritative writer-facing controller result: relay it verbatim. A question or checkpoint means writing paused; never call the book complete unless the output explicitly says it is finished.",
  args: {
    book: tool.schema.string().min(1).describe("Exact Book Name shared by Stories/ and Bibles/"),
    all: tool.schema.boolean().optional().describe("true only when the writer explicitly said to write everything without pausing"),
  },
  async execute(args, context) {
    const rest = ["write-book", args.book]
    if (args.all) rest.push("all")
    return {
      title: "Author-facing controller result — relay verbatim",
      output: await runRespond(context.directory, rest),
      metadata: { authoritative: true },
    }
  },
})
