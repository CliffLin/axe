import { describe, expect, it } from "vitest";
import {
  commentKey,
  defaultBot,
  findQuote,
  findSection,
  inTab,
  keyIndex,
  lineAnchor,
  openCount,
  sectionAt,
  whereOf,
  type DocComment,
} from "./doc-comments";
import { FRAME_COMMENTS } from "./doc-comment-frame";

const comment = (over: Partial<DocComment>): DocComment => ({
  id: 1,
  path: "notes/a.md",
  version: "v1",
  kind: "line",
  anchor: { quote: "first cut", section: { id: "plan", text: "Plan" } },
  body: "why?",
  author: "owner",
  created_at: "2026-12-12T00:00:00Z",
  state: "open",
  updated_at: "2026-12-12T00:00:00Z",
  replies: [],
  ...over,
});

describe("doc comment anchoring", () => {
  it("keys text like the server: markup dropped, whitespace one space", () => {
    expect(commentKey("  a **b**\n\t `c_d` ")).toBe("a b cd");
    expect(commentKey("> # Title")).toBe("Title");
    expect(commentKey("")).toBe("");
  });

  it("finds a quote, moved or not, and picks the occurrence by its context", () => {
    const text = commentKey("fix it now. Later: please fix it today.");
    expect(findQuote(text, "fix it", "", "")).toBe(0);
    expect(findQuote(text, "fix it", "please ", " today")).toBe(text.lastIndexOf("fix it"));
    expect(findQuote(text, "gone", "", "")).toBe(-1);
    expect(findQuote(text, "", "", "")).toBe(-1);
  });

  it("maps key positions back to the text pieces they came from", () => {
    // Two blocks: "Hello **big**" rendered as text nodes, then "world".
    const { key, map } = keyIndex(["Hello ", "big", "world"], [true, false, true]);
    expect(key).toBe("Hello big world");
    const at = key.indexOf("big");
    expect(map[at]).toEqual([1, 0]);
    expect(map[key.indexOf("world")]).toEqual([2, 0]);
    // The space between blocks maps to the start of the next block.
    expect(map[key.indexOf("world") - 1]).toEqual([2, 0]);
    // Characters the key drops are skipped; surrogate pairs keep one entry
    // per UTF-16 unit.
    const k2 = keyIndex(["a_b 😀c"]);
    expect(k2.key).toBe("ab 😀c");
    expect(k2.map.length).toBe(k2.key.length);
    expect(k2.map[k2.key.indexOf("c")]).toEqual([0, 6]);
  });

  it("builds a line anchor with context and its section", () => {
    const text = "We ship the first cut\n on Monday.";
    const a = lineAnchor(text, 12, 21, 3, { id: "plan", text: "Plan" });
    expect(a).toEqual({
      quote: "first cut",
      prefix: "We ship the ",
      suffix: " on Monday.",
      block: 3,
      section: { id: "plan", text: "Plan" },
    });
    expect(lineAnchor("x".repeat(3000), 0, 3000, 0).quote).toHaveLength(2000);
    expect(lineAnchor("abc", 0, 3, 0)).not.toHaveProperty("section");
  });

  it("finds sections by text first, then id, and the heading a position is under", () => {
    const hs = [
      { id: "plan", text: "Plan", at: 0 },
      { id: "risks-1", text: "Risks **now**", at: 10 },
    ];
    expect(findSection(hs, { id: "x", text: "Risks now" })?.id).toBe("risks-1");
    expect(findSection(hs, { id: "plan", text: "Renamed" })?.id).toBe("plan");
    expect(findSection(hs, { id: "gone", text: "Gone" })).toBeUndefined();
    expect(findSection(hs, undefined)).toBeUndefined();
    const repeated = { id: "plan-1", text: "Plan", at: 20 };
    expect(findSection([...hs, repeated], repeated)).toBe(repeated);
    expect(sectionAt(hs, 5)?.id).toBe("plan");
    expect(sectionAt(hs, 10)?.id).toBe("risks-1");
    expect(sectionAt([{ at: 3 }], 1)).toBeUndefined();
  });

  it("says where a comment is: moved, changed, stale, general", () => {
    const moved = comment({ placement: { status: "anchored", version: "v2", section: { id: "risks", text: "Risks" } } });
    expect(whereOf(moved)).toEqual({ label: "Line", section: "Risks", changed: false, stale: false });
    const changed = comment({ placement: { status: "changed", version: "v2", section: { id: "plan", text: "Plan" } } });
    expect(whereOf(changed)).toMatchObject({ section: "Plan", changed: true, stale: false });
    const stale = comment({ kind: "section", state: "stale", placement: { status: "stale", version: "v3" } });
    expect(whereOf(stale)).toMatchObject({ label: "Section", section: "Plan", stale: true });
    const general = comment({ kind: "general", anchor: {}, placement: { status: "anchored", version: "v3" } });
    expect(whereOf(general)).toEqual({ label: "General", section: undefined, changed: false, stale: false });
  });

  it("sorts comments into the rail's tabs and counts the open ones", () => {
    const cs = [comment({ state: "open" }), comment({ id: 2, state: "stale" }), comment({ id: 3, state: "resolved" })];
    expect(cs.filter((c) => inTab(c, "Open")).map((c) => c.id)).toEqual([1, 2]);
    expect(cs.filter((c) => inTab(c, "Resolved")).map((c) => c.id)).toEqual([3]);
    expect(cs.filter((c) => inTab(c, "All"))).toHaveLength(3);
    expect(openCount(cs)).toBe(2);
  });

  it("asks the bot that last wrote the doc by default", () => {
    expect(defaultBot("bot:ops")).toBe("ops");
    expect(defaultBot("owner")).toBeNull();
    expect(defaultBot(undefined)).toBeNull();
  });

  it("sends the frame a script that parses on its own", () => {
    // Self-contained: it compiles with no outer names, and the helpers it
    // carries are the page's own.
    expect(() => new Function(FRAME_COMMENTS)).not.toThrow();
    expect(FRAME_COMMENTS).toContain("axeDoc");
    const helpers = new Function(
      FRAME_COMMENTS.replace(/^\(\(\) => \{/, "").replace(/\n\s*const BLOCKS[\s\S]*$/, "") +
        "\nreturn { commentKey, findQuote, keyIndex, lineAnchor };",
    )();
    expect(helpers.commentKey(" a *b* ")).toBe("a b");
    expect(helpers.findQuote("a b c", "b", "a", "c")).toBe(2);
    expect(helpers.keyIndex(["x y"]).key).toBe("x y");
    expect(helpers.lineAnchor("abc", 1, 2, 0).quote).toBe("b");
  });
});
