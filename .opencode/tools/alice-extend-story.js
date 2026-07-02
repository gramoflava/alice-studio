import { tool } from "@opencode-ai/plugin"
import { runController } from "../lib/controller.js"

export default tool({
  description:
    "Append one or more NEW planned chapters to an existing story's Bible — including a story whose planned chapters are all written. Use when the author wants the story to continue past its plan (e.g. 'add a chapter where they wake up', 'give it two more chapters'). The planner model turns the instruction into real chapter plans continuing from the published ending state; this never writes prose.",
  args: {
    book: tool.schema.string().min(1).describe("Book title with an existing Bible"),
    instruction: tool.schema
      .string()
      .min(1)
      .describe("What should happen in the new chapter(s), captured verbatim"),
  },
  async execute(args, context) {
    return runController(context.directory, ["extend", args.book, args.instruction])
  },
})
