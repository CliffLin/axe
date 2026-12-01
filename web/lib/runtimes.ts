// The Node view's runtimes, read only, over `GET /api/runtimes` (the node's
// last report, `runtime::Registry::heartbeat`, plus `spend_7d` from the
// server): one row per runtime with its state and its one meter, as
// Telegram's /runtimes list shows them (`runtime_views.rs`). No actions:
// runtimes are changed from Telegram.
import { localDateTime } from "./local-time";

/** One runtime as the node reports it (the fields this view reads). */
export type RuntimeReport = {
  name: string;
  harness: string;
  state: string;
  healthy?: boolean;
  never_logged_in?: boolean;
  pending?: boolean;
  until?: number | null;
  in_use?: number;
  /** `window`, `spend` or `none`; absent from nodes older than the meter. */
  meter?: string;
  out_of_credit?: boolean;
  spend_7d?: number;
  quota?: { window?: string | null; utilization?: number | null } | null;
  providers?: { id: string; state: string }[];
};

export type RuntimesView = {
  managed?: boolean | null;
  stale?: boolean;
  report_age_seconds?: number | null;
  runtimes?: RuntimeReport[];
};

export type RuntimeRow = {
  name: string;
  tool: string;
  state: string;
  meter: string;
  running: number;
  /** Down or out of credit: the owner's attention. */
  attention: boolean;
};

/** The harnesses' display names (`harness.rs` rows); others as reported. */
const TOOLS: Record<string, string> = { "claude-code": "Claude", codex: "Codex" };
/** A harness's meter when the node does not report one (`Harness::meter`). */
const DEFAULT_METER: Record<string, string> = { "claude-code": "window", codex: "none" };

/** `claude-1` as people read it: `Claude 1` (`routing::display`). */
export function display(name: string): string {
  const m = /^([a-z]+)-(\d+)$/.exec(name);
  return m ? `${m[1][0].toUpperCase()}${m[1].slice(1)} ${m[2]}` : name;
}

/** Dollars for people: `$1.84`, `$0` (`runtime_views::money`). */
export const money = (usd: number) => (usd < 0.005 ? "$0" : `$${usd.toFixed(2)}`);

/** A runtime's state in a few words, as on Telegram. */
export function stateText(r: RuntimeReport, at: (unixSeconds: number) => string): string {
  const until = (w: string) => (r.until ? `${w} until ${at(r.until)}` : w);
  const providers = r.providers ?? [];
  switch (r.state) {
    case "needs_login":
      return r.never_logged_in ? "not logged in" : "needs login";
    case "limited":
      return r.out_of_credit ? "out of credit" : until("out");
    case "degraded":
      return until("failing");
    case "disabled":
      return "turned off";
  }
  if (providers.length > 0 && providers.every((p) => p.state === "out_of_credit")) return "out of credit";
  const out = providers.filter((p) => p.state === "out_of_credit").map((p) => p.id);
  if (out.length > 0) return `working · ${out.join(", ")} out of credit`;
  return "working";
}

/** The one meter of a working runtime: `20% of week`, `$1.84 this week`, else `–`. */
export function meterText(r: RuntimeReport): string {
  const meter = r.meter ?? DEFAULT_METER[r.harness] ?? "none";
  const healthy = r.healthy ?? r.state === "ok";
  if (meter === "spend") return `${money(r.spend_7d ?? 0)} this week`;
  const u = r.quota?.utilization;
  if (meter === "window" && healthy && r.quota?.window?.startsWith("seven_day") && typeof u === "number")
    return `${Math.round(u * 100)}% of week`;
  return "–";
}

/** The rows of the view: runtimes waiting for their first login are not runtimes yet. */
export function runtimeRows(v: RuntimesView, at = (t: number) => localDateTime(t * 1000)): RuntimeRow[] {
  return (v.runtimes ?? [])
    .filter((r) => !r.pending)
    .map((r) => {
      const state = stateText(r, at);
      return {
        name: display(r.name),
        tool: TOOLS[r.harness] ?? r.harness,
        state,
        meter: meterText(r),
        running: r.in_use ?? 0,
        attention: state !== "working",
      };
    });
}
