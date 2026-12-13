import { afterEach, describe, expect, it, vi } from "vitest";
import {
  bubbleAt,
  bubbleCell,
  botCount,
  bubbleRow,
  commentKey,
  defaultBot,
  findQuote,
  findSection,
  hoverStep,
  inTab,
  keyIndex,
  lineAnchor,
  needsBot,
  openCount,
  sectionAt,
  tableGutter,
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
    expect(whereOf(moved)).toEqual({ label: "Line", section: "Risks", changed: false, stale: false, latest: null });
    const changed = comment({ placement: { status: "changed", version: "v2", section: { id: "plan", text: "Plan" } } });
    expect(whereOf(changed)).toMatchObject({ section: "Plan", changed: true, stale: false });
    const stale = comment({ kind: "section", state: "stale", placement: { status: "stale", version: "v3" } });
    expect(whereOf(stale)).toMatchObject({ label: "Section", section: "Plan", stale: true });
    const general = comment({ kind: "general", anchor: {}, placement: { status: "anchored", version: "v3" } });
    expect(whereOf(general)).toEqual({ label: "General", section: undefined, changed: false, stale: false, latest: null });
  });

  it("says where a comment on an older version's page is in the latest", () => {
    const at = (status: "anchored" | "changed" | "stale") => ({ status, version: "v9" });
    expect(whereOf(comment({ latest: at("anchored") })).latest).toBe("anchored");
    expect(whereOf(comment({ latest: at("changed") })).latest).toBe("changed");
    expect(whereOf(comment({ latest: at("stale") })).latest).toBe("outdated");
    expect(whereOf(comment({ kind: "general", anchor: {}, latest: at("anchored") })).latest).toBe("anchored");
    // Outdated in the shown version, found in the latest.
    expect(whereOf(comment({ placement: { status: "stale", version: "v1" }, latest: at("anchored") }))).toMatchObject({
      stale: true,
      latest: "anchored",
    });
  });

  it("counts what waits for a bot: a person spoke last on an open thread", () => {
    const r = (kind: string, author: string, id = 1) => ({ id, kind, author, body: "", created_at: "2026-12-13T00:00:00Z" });
    // A new comment.
    expect(needsBot(comment({}))).toBe(true);
    // The bot answered (or resolved it).
    expect(needsBot(comment({ replies: [r("reply", "bot:ops")] }))).toBe(false);
    expect(needsBot(comment({ state: "resolved", replies: [r("reply", "bot:ops"), r("resolve", "bot:ops")] }))).toBe(false);
    // A person's reply after the bot's answer: new again.
    expect(needsBot(comment({ replies: [r("reply", "bot:ops"), r("reply", "owner")] }))).toBe(true);
    // A thread the bot resolved, reopened by a reply (the server reopens).
    expect(
      needsBot(comment({ replies: [r("reply", "bot:ops"), r("resolve", "bot:ops"), r("reopen", "owner"), r("reply", "owner")] })),
    ).toBe(true);
    // Reopened without a word.
    expect(needsBot(comment({ replies: [r("resolve", "bot:ops"), r("reopen", "owner")] }))).toBe(true);
    // Resolved by a person: nothing to do.
    expect(needsBot(comment({ state: "resolved", replies: [r("resolve", "owner")] }))).toBe(false);
    // The server's own notes change nothing.
    expect(needsBot(comment({ state: "stale", replies: [r("reply", "bot:ops"), r("stale", "axe")] }))).toBe(false);
    expect(needsBot(comment({ state: "stale", replies: [r("stale", "axe")] }))).toBe(true);
    const cs = [
      comment({}),
      comment({ id: 2, replies: [r("reply", "bot:ops")] }),
      comment({ id: 3, replies: [r("reply", "bot:ops"), r("reply", "owner")] }),
      comment({ id: 4, state: "resolved" }),
    ];
    expect(botCount(cs)).toBe(2);
    expect(openCount(cs)).toBe(3);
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
        "\nreturn { commentKey, findQuote, keyIndex, lineAnchor, bubbleAt, bubbleRow, bubbleCell, hoverStep, tableGutter };",
    )();
    expect(helpers.commentKey(" a *b* ")).toBe("a b");
    expect(helpers.findQuote("a b c", "b", "a", "c")).toBe(2);
    expect(helpers.keyIndex(["x y"]).key).toBe("x y");
    expect(helpers.lineAnchor("abc", 1, 2, 0).quote).toBe("b");
    expect(helpers.bubbleAt({ top: 1, right: 10 }, 50, 100, 4)).toEqual({ x: 54, y: 1 });
    expect(typeof helpers.bubbleRow).toBe("function");
    expect(typeof helpers.bubbleCell).toBe("function");
    expect(typeof helpers.hoverStep).toBe("function");
    expect(typeof helpers.tableGutter).toBe("function");
  });
});

// A minimal element tree for the placement helpers (no DOM in unit tests):
// a tag, a parent, `closest` by tag name and `contains`.
type Fake = {
  tag: string;
  parentElement: Fake | null;
  overflowX: string;
  closest: (sel: string) => Fake | null;
  contains: (o: Fake) => boolean;
  querySelectorAll: (sel: string) => Fake[];
};
const registry: Fake[] = [];
function fake(tag: string, parent: Fake | null = null, overflowX = "visible"): Fake {
  const f: Fake = {
    tag,
    parentElement: parent,
    overflowX,
    closest: (sel) => {
      const tags = sel.split(",").map((t) => t.trim());
      for (let e: Fake | null = f; e; e = e.parentElement) if (tags.includes(e.tag)) return e;
      return null;
    },
    contains: (o) => {
      for (let e: Fake | null = o; e; e = e.parentElement) if (e === f) return true;
      return false;
    },
    querySelectorAll: (sel) => registry.filter((e) => e !== f && f.contains(e) && e.tag === sel),
  };
  registry.push(f);
  return f;
}
const el = (f: Fake) => f as unknown as Element;

describe("bubble placement", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    registry.length = 0;
  });

  it("puts a block's bubble just right of it", () => {
    const p = { top: 120, right: 400 };
    expect(bubbleAt(p, null, 1000, 4)).toEqual({ x: 404, y: 120 });
    // Kept inside the window.
    expect(bubbleAt(p, null, 380, 4)).toEqual({ x: 380, y: 120 });
  });

  it("puts a table cell's bubble right of the whole table, at the row, not on the next cell", () => {
    // A cell from 100 to 300 in a table whose gutter starts at 700: the
    // next cell starts at 300, so just right of the cell is on its text.
    const cell = { top: 240, right: 300 };
    const p = bubbleAt(cell, 700, 1000, 4);
    expect(p).toEqual({ x: 704, y: 240 });
    expect(p.x).toBeGreaterThanOrEqual(700);
    expect(bubbleAt(cell, 700, 1000, 4).x).not.toBe(bubbleAt(cell, null, 1000, 4).x);
  });

  it("lines a cell's bubble up with its row, but it is for (and highlights) the cell", () => {
    const root = fake("div");
    const table = fake("table", root);
    const tr = fake("tr", fake("tbody", table));
    const td = fake("td", tr);
    const p = fake("p", td);
    const para = fake("p", root);
    // The place: the row for a cell or a block in it, else the block.
    expect(bubbleRow(el(td))).toBe(tr);
    expect(bubbleRow(el(p))).toBe(tr);
    expect(bubbleRow(el(para))).toBe(para);
    // The cell it is for: the cell itself, or the one the block is in; not
    // the row, and none outside a table.
    expect(bubbleCell(el(td))).toBe(td);
    expect(bubbleCell(el(p))).toBe(td);
    expect(bubbleCell(el(tr))).toBeNull();
    expect(bubbleCell(el(para))).toBeNull();
  });

  it("keeps the bubble on its cell while the pointer heads right to the gutter", () => {
    const root = fake("div");
    const table = fake("table", root);
    const [r1, r2] = [fake("tr", table), fake("tr", table)];
    const [a, b, c] = [fake("td", r1), fake("td", r1), fake("td", r1)];
    const inB = fake("p", b);
    const below = fake("td", r2);
    const para = fake("p", root);
    const step = (x: Fake | null, y: Fake | null, dx: number) => hoverStep(x && el(x), y && el(y), dx);
    // Rightwards across the row (or off its right end): held a moment.
    expect(step(b, c, 3)).toBe("hold");
    expect(step(a, c, 8)).toBe("hold");
    expect(step(b, null, 3)).toBe("hold");
    // Leftwards, still, to another row or out of the table: at once.
    expect(step(b, a, -3)).toBe("set");
    expect(step(b, c, 0)).toBe("set");
    expect(step(b, below, 3)).toBe("set");
    expect(step(b, para, 3)).toBe("set");
    expect(step(para, null, 3)).toBe("set");
    expect(step(null, b, 3)).toBe("set");
    // Within one cell (the cell, or a block in it): it stays.
    expect(step(b, inB, 3)).toBe("keep");
    expect(step(inB, b, -3)).toBe("keep");
    expect(step(b, b, 3)).toBe("keep");
  });

  it("finds the gutter: the table's own scroll box, else the table, none outside a table", () => {
    vi.stubGlobal("getComputedStyle", (e: Fake) => ({ overflowX: e.overflowX }));
    const root = fake("div");
    const scroll = fake("div", root, "auto");
    const table = fake("table", scroll);
    const tr = fake("tr", table);
    const td = fake("td", tr);
    expect(tableGutter(el(td), el(root))).toBe(scroll);
    expect(tableGutter(el(tr), el(root))).toBe(scroll);
    expect(tableGutter(el(fake("p", root)), el(root))).toBeNull();
    // A scroll box with two tables is a layout box, not this table's: the
    // gutter is the table.
    fake("table", scroll);
    expect(tableGutter(el(td), el(root))).toBe(table);
    // A table straight in the doc.
    const bare = fake("table", root);
    const cell = fake("th", fake("tr", bare));
    expect(tableGutter(el(cell), el(root))).toBe(bare);
  });
});
