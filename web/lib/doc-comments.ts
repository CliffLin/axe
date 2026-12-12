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
};
export type CommentList = { path: string; version: string | null; comments: DocComment[] };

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
// occurrence, the one whose surroundings share the most with `prefix` and
// `suffix`; -1 when it is not there.
export function findQuote(text: string, quote: string, prefix: string, suffix: string): number {
  if (!quote) return -1;
  const pre = prefix.trimEnd();
  const suf = suffix.trimStart();
  let best = -1;
  let bestScore = -1;
  for (let at = text.indexOf(quote); at >= 0; at = text.indexOf(quote, at + 1)) {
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
    if (score + s2 > bestScore) {
      best = at;
      bestScore = score + s2;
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

// Tabs of the rail: which comments each shows. Open is everything not
// resolved (stale included); Resolved; All.
export const COMMENT_TABS = ["Open", "Resolved", "All"] as const;
export type CommentTab = (typeof COMMENT_TABS)[number];
export function inTab(c: DocComment, tab: CommentTab) {
  if (tab === "All") return true;
  return tab === "Resolved" ? c.state === "resolved" : c.state !== "resolved";
}
export const openCount = (cs: DocComment[]) => cs.filter((c) => c.state !== "resolved").length;

// What the rail says about where a comment is in the shown version.
export type Where = {
  // "Line", "Section" or "General", and the section's heading when known.
  label: string;
  section?: string;
  // The quote is gone but its section survives.
  changed: boolean;
  // Neither is in the shown version: it opens the version it was left on.
  stale: boolean;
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
