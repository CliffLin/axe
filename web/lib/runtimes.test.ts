import { describe, expect, it } from "vitest";
import { display, meterText, money, runtimeRows, stateText, type RuntimeReport } from "./runtimes";

const at = (t: number) => `t${t}`;
const rt = (r: Partial<RuntimeReport>): RuntimeReport => ({ name: "claude-1", harness: "claude-code", state: "ok", ...r });

describe("runtimes view", () => {
  it("names runtimes as people read them", () => {
    expect(display("claude-1")).toBe("Claude 1");
    expect(display("opencode-12")).toBe("Opencode 12");
    expect(display("my_box")).toBe("my_box");
    expect(money(1.837)).toBe("$1.84");
    expect(money(0.001)).toBe("$0");
  });

  it("shows one meter per runtime: week, spend or none", () => {
    const week = { window: "seven_day", utilization: 0.2 };
    // A Claude subscription: its week, as before (also from an older node).
    expect(meterText(rt({ meter: "window", quota: week }))).toBe("20% of week");
    expect(meterText(rt({ quota: week }))).toBe("20% of week");
    // A key runtime: the week's spend, never the window.
    expect(meterText(rt({ meter: "spend", spend_7d: 1.837, quota: week }))).toBe("$1.84 this week");
    expect(meterText(rt({ meter: "spend" }))).toBe("$0 this week");
    // Codex: nothing.
    expect(meterText(rt({ name: "codex-1", harness: "codex", meter: "none" }))).toBe("–");
    expect(meterText(rt({ harness: "codex" }))).toBe("–");
    // A five-hour window or a down runtime shows no week.
    expect(meterText(rt({ meter: "window", quota: { window: "five_hour", utilization: 0.9 } }))).toBe("–");
    expect(meterText(rt({ meter: "window", state: "limited", healthy: false, quota: week }))).toBe("–");
  });

  it("says out of credit with no end time", () => {
    expect(stateText(rt({ state: "limited", until: 5, out_of_credit: false }), at)).toBe("out until t5");
    expect(stateText(rt({ state: "limited", until: null, out_of_credit: true }), at)).toBe("out of credit");
    expect(stateText(rt({ state: "needs_login", never_logged_in: true }), at)).toBe("not logged in");
    expect(
      stateText(rt({ providers: [{ id: "deepseek", state: "out_of_credit" }, { id: "openrouter", state: "ok" }] }), at),
    ).toBe("working · deepseek out of credit");
    expect(stateText(rt({ providers: [{ id: "deepseek", state: "out_of_credit" }] }), at)).toBe("out of credit");
  });

  it("lists runtimes but not one still waiting for its first login", () => {
    const rows = runtimeRows(
      {
        runtimes: [
          rt({ in_use: 2, meter: "window", quota: { window: "seven_day", utilization: 0.2 } }),
          rt({ name: "claude-2", meter: "spend", state: "limited", out_of_credit: true, healthy: false, spend_7d: 12 }),
          rt({ name: "claude-3", pending: true, state: "needs_login" }),
        ],
      },
      at,
    );
    expect(rows).toEqual([
      { name: "Claude 1", tool: "Claude", state: "working", meter: "20% of week", running: 2, attention: false },
      { name: "Claude 2", tool: "Claude", state: "out of credit", meter: "$12.00 this week", running: 0, attention: true },
    ]);
  });
});
