import { tool } from "@opencode-ai/plugin"
import { runController } from "../lib/controller.js"

export default tool({
  description: "Dry-run or execute a bounded reset for one named story: Stories/<Book>, Bibles/<Book>.md, working transactions, archives, and matching intakes. Use only when the author explicitly asks to clean/reset/delete a story.",
  args: {
    book: tool.schema.string().min(1).describe("Exact book title to reset"),
    yes: tool.schema.boolean().optional().describe("Set true only when the author explicitly confirms destructive deletion"),
  },
  async execute(args, context) {
    const command = ["reset-story", args.book]
    if (args.yes) command.push("--yes")
    return runController(context.directory, command)
  },
})
