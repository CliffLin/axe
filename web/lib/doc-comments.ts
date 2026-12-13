// Doc comments on the doc page (components/dashboard/doc-comments.tsx): the
// server's shapes (crates/axe-core/src/doc_comment.rs), and the anchoring
// helpers that find a comment's quote or heading in the rendered doc. The
// server places each comment in the shown version (anchored, changed,
// stale); the page then finds where that is on screen.
//
// `commentKey`, `findQuote` and `keyIndex` are also sent into an HTML doc's
// sandboxed frame as source text (FRAME_COMMENTS in doc-file.tsx), so they
// must stay self-contained: no imports, no outer names.

export type CommentSection = { id: string; text: string };
export type CommentAnchor = {
  quote?: string;
  prefix?: string;
  suffix?: string;
  block?: number;
  section?: CommentSection;
};
export type CommentKind = "line" | "section" | "general";
export type CommentState = "open" | "resolved" | "stale";
export type CommentReply = {
  id: number;
  kind: "reply" | "resolve" | "reopen" | "stale" | "unstale" | string;
  author: string;
  body: string;
  created_at: string;
};
export type CommentPlacement = {
  status: "anchored" | "changed" | "stale";
  version: string;
  section?: CommentSection;
};
export type DocComment = {
  id: number;
  path: string;
  version: string;
  kind: CommentKind;
  anchor: CommentAnchor;
  body: string;
  author: string;
  created_at: string;
  state: CommentState;
  updated_at: string;
  replies: CommentReply[];
  placement?: CommentPlacement;
  // Its place in the doc's latest version, when the list is placed in an
  // older one.
  latest?: CommentPlacement;
};
// `latest`: the doc's latest version when the list is placed in an older one.
export type CommentList = {
  path: string;
  version: string | null;
  latest?: string | null;
  comments: DocComment[];
  can_ask?: boolean;
};

// A new comment's anchor, from the page or the frame.
export type Draft = { kind: CommentKind; anchor: CommentAnchor };

// The comparable form of text, as the server's `doc_comment::key`: inline
// markup characters dropped, whitespace runs one space, trimmed.
export function commentKey(s: string): string {
  let out = "";
  let space = false;
  for (const ch of s) {
    if ("*_`~|#>".includes(ch)) continue;
    if (/\s/.test(ch)) {
      space = out.length > 0;
      continue;
    }
    if (space) {
      out += " ";
      space = false;
    }
    out += ch;
  }
  return out;
}

// Where `quote` best sits in `text` (all in key form): of every exact
// occurrence, one inside the first of the `prefer` spans ([start, end) in
// `text`: the comment's own block, then its section) that has one, and of
// those the one whose surroundings share the most with `prefix` and
// `suffix`; -1 when it is not there. As the server's `find_quote`: a value
// repeated in several cells (or a short quote) stays where it was left.
export function findQuote(
  text: string,
  quote: string,
  prefix: string,
  suffix: string,
  prefer: ([number, number] | null | undefined)[] = [],
): number {
  if (!quote) return -1;
  const pre = prefix.trimEnd();
  const suf = suffix.trimStart();
  let best = -1;
  let bestScore = -1;
  for (let at = text.indexOf(quote); at >= 0; at = text.indexOf(quote, at + 1)) {
    // A preferred span outranks any context: 1e6 more per rank.
    let rank = 0;
    for (let i = 0; i < prefer.length; i++) {
      const span = prefer[i];
      if (span && at >= span[0] && at + quote.length <= span[1]) {
        rank = (prefer.length - i) * 1e6;
        break;
      }
    }
    const before = text.slice(0, at).trimEnd();
    const after = text.slice(at + quote.length).trimStart();
    let score = 0;
    while (
      score < before.length &&
      score < pre.length &&
      before[before.length - 1 - score] === pre[pre.length - 1 - score]
    )
      score++;
    let s2 = 0;
    while (s2 < after.length && s2 < suf.length && after[s2] === suf[s2]) s2++;
    if (rank + score + s2 > bestScore) {
      best = at;
      bestScore = rank + score + s2;
    }
  }
  return best;
}

// The key text of a run of text pieces (a doc's text nodes in order), and
// for each key character the piece and offset it came from, so a match in
// the key maps back to a DOM range. Pieces are separated like the server's
// (a space between blocks is added by the caller with `breaks`).
export function keyIndex(
  pieces: string[],
  breaks: boolean[] = [],
): { key: string; map: [number, number][] } {
  let key = "";
  const map: [number, number][] = [];
  let space: [number, number] | null = null;
  pieces.forEach((text, p) => {
    if (breaks[p] && key.length && !space) space = [p, 0];
    let i = 0;
    for (const ch of text) {
      const at = i;
      i += ch.length;
      if ("*_`~|#>".includes(ch)) continue;
      if (/\s/.test(ch)) {
        if (key.length && !space) space = [p, at];
        continue;
      }
      if (space) {
        key += " ";
        map.push(space);
        space = null;
      }
      key += ch;
      map.push([p, at]);
      // A surrogate pair: one map entry per UTF-16 unit.
      if (ch.length > 1) map.push([p, at + 1]);
    }
  });
  return { key, map };
}

// The span of `key` (keyIndex's) that pieces `from`..`to` (inclusive)
// cover, [start, end); null when none of them has a key character. For a
// comment's block or section among a doc's text nodes. Self-contained (the
// frame runs it too).
export function keySpan(map: [number, number][], from: number, to: number): [number, number] | null {
  let start = -1;
  let end = -1;
  for (let i = 0; i < map.length; i++) {
    const p = map[i][0];
    if (p < from) continue;
    if (p > to) break;
    if (start < 0) start = i;
    end = i + 1;
  }
  return start < 0 ? null : [start, end];
}

// The context either side of a quote in the whole doc's key text (`key`,
// keyIndex's), the quote being the key characters from piece/offset
// `start` to `end` (exclusive): up to `n` key characters before and after,
// across blocks, so a cell's comment keeps its neighbouring cells (a whole
// block's own text has none around it). Self-contained (the frame runs it
// too).
export function keyContext(
  key: string,
  map: [number, number][],
  start: [number, number],
  end: [number, number],
  n = 48,
): { prefix: string; suffix: string } {
  const after = (m: [number, number], at: [number, number]) => m[0] > at[0] || (m[0] === at[0] && m[1] >= at[1]);
  let a = map.length;
  for (let i = 0; i < map.length; i++)
    if (after(map[i], start)) {
      a = i;
      break;
    }
  let b = map.length;
  for (let i = a; i < map.length; i++)
    if (after(map[i], end)) {
      b = i;
      break;
    }
  return { prefix: key.slice(Math.max(0, a - n), a), suffix: key.slice(b, b + n) };
}

// A DOM boundary point (`container`, `offset`) as a position among a
// doc's text `nodes` (keyIndex's pieces): [piece, offset in it]; a point
// between elements is the start of the next text node. Self-contained (the
// frame runs it too).
export function textPos(nodes: Node[], container: Node, offset: number): [number, number] {
  if (container.nodeType === 3) {
    const i = nodes.indexOf(container);
    if (i >= 0) return [i, offset];
  }
  const r = document.createRange();
  r.setStart(container, offset);
  r.collapse(true);
  for (let i = 0; i < nodes.length; i++) if (r.comparePoint(nodes[i], 0) >= 0) return [i, 0];
  return [nodes.length, 0];
}

// The context kept around a quote (characters each side) and the longest
// quote kept.
export const CONTEXT_CHARS = 48;
export const MAX_QUOTE = 2000;

// A line comment's anchor from a selection inside a block: the quote (or
// the block's whole text when nothing is selected), its context in the
// block, the block's index and its section. Self-contained (the frame runs
// it too), so its limits are repeated here.
export function lineAnchor(
  blockText: string,
  start: number,
  end: number,
  block: number,
  section?: CommentSection,
): CommentAnchor {
  const context = 48;
  const most = 2000;
  const quote = blockText.slice(start, end).replace(/\s+/g, " ").trim().slice(0, most);
  const anchor: CommentAnchor = {
    quote,
    prefix: blockText.slice(Math.max(0, start - context), start).replace(/\s+/g, " "),
    suffix: blockText.slice(end, end + context).replace(/\s+/g, " "),
    block,
  };
  if (section) anchor.section = section;
  return anchor;
}

// Where a block's comment bubble (the hover button, or a block's count)
// goes: its left and top, in the coordinates of the boxes given. A block's
// bubble sits just right of the block. A table cell's right edge is the
// next cell, so a cell's bubble (and that of a block inside a cell) sits in
// a gutter right of its whole table instead, at the top of the cell's row:
// `gutter` is that gutter's left edge (see tableGutter), null for a block
// outside a table. `max` keeps the bubble inside the window. Self-contained
// (the frame runs it too).
export function bubbleAt(
  block: { top: number; right: number },
  gutter: number | null,
  max: number = Infinity,
  gap: number = 0,
): { x: number; y: number } {
  const x = (gutter === null ? block.right : gutter) + gap;
  return { x: Math.max(0, Math.min(x, max)), y: block.top };
}

// What a block's bubble and count line up with: its table row for a cell
// or a block inside a cell (one bubble and one count per row, in the
// table's gutter), else the block itself. Only the place: the comment is
// still the hovered block's: the cell, or the block in it, with its
// own quote, context and line index. Self-contained (the frame runs it too).
export function bubbleRow(block: Element): Element {
  const cell = block.closest("td, th");
  return (cell && cell.closest("tr")) || block;
}

// The table cell a block is or is in (null outside a table): the cell a
// row's gutter bubble is for, highlighted while it is. Self-contained (the
// frame runs it too).
export function bubbleCell(block: Element): Element | null {
  return block.closest("td, th");
}

// The pointer moved from block `prev` to block `next` (null: no block),
// `dx` to the right: what the hover bubble does. "keep" its block (the same
// block, or another block in the same cell); "hold" it a moment ("set" if
// the pointer rests there), as the pointer heading right from a cell to the
// row's bubble in the gutter crosses the cells right of it; else "set" it
// to `next` at once. Self-contained (the frame runs it too).
export function hoverStep(prev: Element | null, next: Element | null, dx: number): "keep" | "hold" | "set" {
  if (prev === next) return "keep";
  const from = prev && prev.closest("td, th");
  const to = next && next.closest("td, th");
  if (from && to === from) return "keep";
  if (from && dx > 0 && (!next || (to && to.parentElement === from.parentElement))) return "hold";
  return "set";
}

// The box a table row's bubble sits right of, for a row (or a cell, or a
// block in a cell) under `root`: the table's own scroll container when it
// has one holding just this table (its visible right edge, as a wide table
// scrolls inside it), else the table. null outside a table. Self-contained
// (the frame runs it too).
export function tableGutter(block: Element, root: Element): Element | null {
  const row = block.closest("tr");
  const table = row && row.closest("table");
  if (!table || !root.contains(table)) return null;
  for (let el = table.parentElement; el && el !== root && root.contains(el); el = el.parentElement) {
    const o = getComputedStyle(el).overflowX;
    if (o === "visible") continue;
    return el.querySelectorAll("table").length === 1 ? el : table;
  }
  return table;
}

// Tabs of the rail: which comments each shows. Open is everything not
// resolved (stale included); Resolved; All.
export const COMMENT_TABS = ["Open", "Resolved", "All"] as const;
export type CommentTab = (typeof COMMENT_TABS)[number];
export function inTab(c: DocComment, tab: CommentTab) {
  if (tab === "All") return true;
  return tab === "Resolved" ? c.state === "resolved" : c.state !== "resolved";
}
export const openCount = (cs: DocComment[]) => cs.filter((c) => c.state !== "resolved").length;

export const isBot = (author: string) => author.startsWith("bot:");

// Whether a comment waits for a bot, as the server's
// `doc_comment::needs_bot`: not resolved, and a person spoke last in its
// thread. A person's comment, reply or reopen is something to handle until
// a bot answers after it (a reply, a resolve); the server's own stale and
// "found again" notes count neither way. (A person's reply to a resolved
// comment reopens it, on the server.)
export function needsBot(c: DocComment): boolean {
  if (c.state === "resolved") return false;
  let person = !isBot(c.author);
  for (const r of c.replies) {
    if (isBot(r.author)) person = false;
    else if (r.author !== "axe" && (r.kind === "reply" || r.kind === "reopen")) person = true;
  }
  return person;
}
// What "Ask bot to handle (N)" counts.
export const botCount = (cs: DocComment[]) => cs.filter(needsBot).length;

// What the rail says about where a comment is in the shown version.
export type Where = {
  // "Line", "Section" or "General", and the section's heading when known.
  label: string;
  section?: string;
  // The quote is gone but its section survives.
  changed: boolean;
  // Neither is in the shown version ("outdated" here): it opens the
  // version it was left on.
  stale: boolean;
  // On an older version's page: where it is in the latest version, null
  // when the page is the latest. "outdated" when it is not there.
  latest: "anchored" | "changed" | "outdated" | null;
};
export function whereOf(c: DocComment): Where {
  const p = c.placement;
  const status = p?.status ?? "anchored";
  const section = (p?.section ?? c.anchor.section)?.text || undefined;
  const label = c.kind === "line" ? "Line" : c.kind === "section" ? "Section" : "General";
  return {
    label,
    section: c.kind === "general" ? undefined : section,
    changed: status === "changed",
    stale: c.kind !== "general" && (status === "stale" || (!p && c.state === "stale")),
    latest: !c.latest
      ? null
      : c.kind !== "general" && c.latest.status === "stale"
        ? "outdated"
        : c.latest.status === "changed"
          ? "changed"
          : "anchored",
  };
}

// The bot to ask by default: the doc's last writer when it is a bot.
export function defaultBot(lastAuthor: string | undefined): string | null {
  return lastAuthor?.startsWith("bot:") ? lastAuthor.slice(4) : null;
}

// The heading (of `headings`, in document order with their positions) a
// position sits under: the last one at or before it.
export function sectionAt<T extends { at: number }>(headings: T[], at: number): T | undefined {
  let found: T | undefined;
  for (const h of headings) {
    if (h.at <= at) found = h;
    else break;
  }
  return found;
}

// The heading a section anchor points at: same text first, else same id.
export function findSection<T extends CommentSection>(
  headings: T[],
  s: CommentSection | undefined,
): T | undefined {
  if (!s) return undefined;
  const k = commentKey(s.text);
  return (
    headings.find((heading) => s.id && heading.id === s.id && commentKey(heading.text) === k) ||
    headings.find((h) => k && commentKey(h.text) === k) ||
    headings.find((h) => s.id && h.id === s.id)
  );
}

// The doc page's rails breakpoint (bp-doc-rails in breakpoints.module.css):
// wide, the comment rail sits in the metadata rail beside the doc; narrow,
// it stacks below the doc.
export const DOC_RAILS_QUERY = "(min-width: 1280px)";
