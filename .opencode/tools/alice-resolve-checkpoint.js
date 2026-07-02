import { tool } from "@opencode-ai/plugin"
import { runController } from "../lib/controller.js"

export default tool({
  description: "Resolve one Alice review checkpoint. Call this only with the checkpoint id and an action listed by the controller; never claim a retry, exception, or discard occurred without this tool.",
  args: {
    book: tool.schema.string().min(1),
    chapter: tool.schema.number().int().positive(),
    checkpoint_id: tool.schema.string().min(1),
    action: tool.schema.enum(["lower_minimum", "retry_hare", "restart_from_brief", "accept_style_exception", "discard"]),
    value: tool.schema.string().optional().describe("Required integer only for lower_minimum"),
  },
  async execute(args, context) {
    const values = ["resolve", args.book, String(args.chapter), args.checkpoint_id, args.action]
    if (args.value) values.push(args.value)
    return runController(context.directory, values)
  },
})
