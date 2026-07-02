import { tool } from "@opencode-ai/plugin"
import { runController } from "../lib/controller.js"

export default tool({
  description: "Start a named story intake before any Bible or prose exists. You MUST call this first when the user introduces a new named story and premise; then ask only the returned next question.",
  args: {
    book: tool.schema.string().min(1).describe("New book title"),
    premise: tool.schema.string().min(12).describe("User's premise, preserved without inventing plot details"),
  },
  async execute(args, context) {
    return runController(context.directory, ["start-story", args.book, args.premise])
  },
})
