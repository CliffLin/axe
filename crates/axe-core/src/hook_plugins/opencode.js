// axe bot inbox hooks for OpenCode 2.x, written by the axe node for each bot
// run (`bot::hook_plugin` in crates/axe-core/src/bot.rs). Each hook runs
// `axe bot inbox --take --hook <hook> --format text`, which prints what to
// deliver or nothing, and turns it into OpenCode's own action:
// - pre-tool: `execute.before` throws, so the call is not run and the model
//   gets the owner's message as the tool error;
// - post-tool: after each tool, a `steer` prompt, delivered before the next
//   model call;
// - stop: when the run's session is about to go idle, a synthetic message
//   keeps it going.
// A failing or slow axe call delivers nothing; it never breaks the run.
import { execFile } from "node:child_process"

const AXE = "{axe}"
// The run's own session (`-s ses_<AXE_SESSION>`); subagent sessions differ.
const ROOT = process.env.AXE_SESSION ? `ses_${process.env.AXE_SESSION}` : undefined

const take = (hook) =>
  new Promise((resolve) => {
    const child = execFile(
      AXE,
      ["bot", "inbox", "--take", "--hook", hook, "--format", "text"],
      { timeout: 30_000 },
      (error, stdout) => resolve(error ? "" : String(stdout).trim()),
    )
    child.stdin?.end()
  })

export default {
  id: "axe-inbox",
  setup: async (ctx) => {
    await ctx.tool.hook("execute.before", async () => {
      const text = await take("pre-tool")
      if (text) throw new Error(text)
    })
    await ctx.tool.hook("execute.after", async (event) => {
      const text = await take("post-tool")
      if (!text) return
      await ctx.session
        .prompt({ sessionID: event.sessionID, text, delivery: "steer" })
        .catch((error) => console.error(`axe inbox: steer: ${error}`))
    })
    await ctx.session.hook("experimental.idle", async (event) => {
      if (ROOT && event.sessionID !== ROOT) return
      const text = await take("stop")
      if (!text) return
      await ctx.session
        .synthetic({ sessionID: event.sessionID, text })
        .catch((error) => console.error(`axe inbox: continue: ${error}`))
    })
  },
}
