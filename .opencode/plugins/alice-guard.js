export const AliceGuard = async () => ({
  "chat.params": async (input, output) => {
    if (input.agent !== "alice") return
    output.temperature = Math.min(output.temperature ?? 0.1, 0.1)
    output.maxOutputTokens = Math.min(output.maxOutputTokens ?? 600, 600)
  },
})
