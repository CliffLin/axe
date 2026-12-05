// axe bot inbox hooks for Pi, an extension written by the axe node for each
// bot run and loaded with `-e` (`bot::hook_plugin` in
// crates/axe-core/src/bot.rs). Each hook runs `axe bot inbox --take --hook
// <hook> --format text`, which prints what to deliver or nothing, and turns
// it into Pi's own action:
// - pre-tool: `tool_call` blocks the call, so it is not run and the model
//   gets the owner's message as the tool result;
// - post-tool: after each tool, a `steer` user message, delivered before the
//   next model call;
// - stop: `agent_before_settle` adds the message and asks for one more turn.
// A failing or slow axe call delivers nothing; it never breaks the run.
import { execFile } from "node:child_process"

const AXE = "{axe}"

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

export default function (pi) {
  pi.on("tool_call", async () => {
    const text = await take("pre-tool")
    if (text) return { block: true, reason: text }
  })
  pi.on("tool_result", async () => {
    const text = await take("post-tool")
    if (text) pi.sendUserMessage(text, { deliverAs: "steer" })
  })
  pi.on("agent_before_settle", async (event) => {
    const text = await take("stop")
    if (!text) return
    return {
      entries: [
        ...event.entries,
        { type: "custom_message", customType: "axe-inbox", content: text, display: true },
      ],
      continue: true,
    }
  })
}
