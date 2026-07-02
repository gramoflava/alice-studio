import { tool } from "@opencode-ai/plugin"
import { runController } from "../lib/controller.js"

export default tool({
  description: "Explicitly approve one reviewed voice candidate. You MUST call this when the user approves a candidate voice; never merely claim that its status changed.",
  args: {
    voice: tool.schema.string().min(1).describe("Voice pack name, with or without voice- prefix"),
  },
  async execute(args, context) {
    return runController(context.directory, ["approve-voice", args.voice])
  },
})
