"use client";
// Doc comments on the doc page (lib/doc-comments.ts for the shapes and the
// anchoring helpers; the server keeps them, crates/axe-core/src/doc_comment.rs):
// - CommentRail: Open / Resolved / All, each comment with where it is, its
//   quote, body and thread, and Reply, Resolve and Reopen.
// - MarkdownComments: over a rendered markdown doc, a speech bubble on
//   hover beside each block and heading, a bubble at a text selection, an
//   inline box to write the comment, highlighted quotes and a count beside
//   each commented block. A table cell's bubble and count sit in a gutter
//   right of the table at its row; the comment is still the cell's, and
//   the cell it is for is highlighted. (An HTML doc does the same inside
//   its frame: lib/doc-comment-frame.ts.)
// - GeneralComment: the box at the end of the doc.
// - AskBot: "Ask bot to handle (N)" in the doc header, a wake for a bot.
// Writes are portal writes (the owner's, from this server's pages).
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  COMMENT_TABS,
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
  keyContext,
  keyIndex,
  keySpan,
  lineAnchor,
  tableGutter,
  textPos,
  whereOf,
  type CommentAnchor,
  type CommentList,
  type CommentTab,
  type DocComment,
  type Draft,
} from "../../lib/doc-comments";
import { errorText, portalWrite } from "../../lib/portal-write";
import { getJson } from "../../lib/store";
import { scrollBehavior } from "../../lib/motion";
import { Alert, Button, cx, Select, Tabs } from "../ui";
import { fullDate } from "./store-viewer";
import styles from "./doc-comments.module.css";

// The speech bubble (no text label; its button names it).
export function BubbleIcon() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden className={styles.icon}>
      <path d="M4 5h16v11H9l-5 4z" />
    </svg>
  );
}

export type Comments = {
  canAsk: boolean;
  list: DocComment[] | null;
  error: string;
  // The version the list is placed in.
  version: string | null;
  reload: () => void;
  create: (draft: Draft, body: string) => Promise<void>;
  act: (id: number, verb: "reply" | "resolve" | "reopen", text: string) => Promise<void>;
};

// A doc's comments, placed in `version` (the shown one; default current),
// reloaded after each write.
export function useComments(base: string, path: string, version: string | null, select: (ids: number[]) => void): Comments {
  const [data, setData] = useState<CommentList | null>(null);
  const [error, setError] = useState("");
  const [tick, setTick] = useState(0);
  const reload = useCallback(() => setTick((t) => t + 1), []);
  useEffect(() => {
    if (!version) return;
    let live = true;
    const q = new URLSearchParams({ path, state: "all", version });
    getJson<CommentList>(`${base}/api/docs/comments?${q}`)
      .then((d) => {
        if (!live) return;
        setData(d);
        setError("");
      })
      .catch((e) => live && setError(errorText(e)));
    return () => {
      live = false;
    };
  }, [base, path, version, tick]);
  const create = useCallback(
    async (draft: Draft, body: string) => {
      const made = await portalWrite<DocComment>(base, "POST", "/api/docs/comments", {
        path,
        version,
        kind: draft.kind,
        anchor: draft.anchor,
        body,
      });
      const local = made.placement?.version === version ? made : { ...made, placement: undefined, latest: made.placement };
      setData((prev) => ({ path, version, can_ask: prev?.can_ask, comments: [...(prev?.comments ?? []), local] }));
      select([made.id]);
      reload();
    },
    [base, path, version, reload, select],
  );
  const act = useCallback(
    async (id: number, verb: "reply" | "resolve" | "reopen", text: string) => {
      await portalWrite(
        base,
        "POST",
        `/api/docs/comments/${id}/${verb}`,
        verb === "reply" ? { body: text } : { note: text },
      );
      reload();
    },
    [base, reload],
  );
  const canAsk = !error && data?.path === path && data.version === version && data.can_ask === true;
  return { canAsk, list: data?.comments ?? null, error, version: data?.version ?? null, reload, create, act };
}

// The rail beside the doc.
export function CommentRail({
  comments,
  selected: selection,
  onSelect,
  onHover,
  versionHref,
}: {
  comments: Comments;
  // The selected comments (a count in the doc selects all of its own); the
  // first is the one brought into view.
  selected: number[];
  // Show a comment's place in the doc.
  onSelect: (c: DocComment) => void;
  // The comment under the pointer (its cell is highlighted in the doc).
  onHover?: (id: number | null) => void;
  // The page for a version (null: the latest), scrolled to comment
  // `comment` when given.
  versionHref: VersionHref;
}) {
  const [tab, setTab] = useState<CommentTab>("Open");
  const list = comments.list;
  const counts = useMemo(
    () => Object.fromEntries(COMMENT_TABS.map((t) => [t, (list || []).filter((c) => inTab(c, t)).length])),
    [list],
  );
  const label = (t: CommentTab) => `${t} ${counts[t] ?? 0}`;
  const shown = (list || []).filter((c) => inTab(c, tab));
  const rail = useRef<HTMLDivElement>(null);
  const selected = selection[0] ?? null;
  // A comment picked in the doc comes into view in the rail, on a tab
  // that shows it.
  const [picked, setPicked] = useState(selected);
  if (picked !== selected) {
    setPicked(selected);
    const c = list?.find((x) => x.id === selected);
    if (c && !inTab(c, tab)) setTab(c.state === "resolved" ? "Resolved" : "Open");
  }
  useEffect(() => {
    if (selected === null) return;
    requestAnimationFrame(() =>
      rail.current
        ?.querySelector(`[data-comment-id="${selected}"]`)
        ?.scrollIntoView({ block: "nearest", behavior: scrollBehavior() }),
    );
  }, [selected]);
  return (
    <section className={styles.rail} aria-label="Comments" ref={rail}>
      <h2 className={styles.railLabel}>Comments</h2>
      <Tabs
        tabs={COMMENT_TABS.map(label)}
        value={label(tab)}
        onChange={(t) => setTab(t.split(" ")[0] as CommentTab)}
        aria-label="Comment states"
        className={styles.tabs}
      />
      {comments.error && list === null ? (
        <p className={styles.empty}>Comments are not available: {comments.error}</p>
      ) : list === null ? (
        <p className={styles.empty}>Loading comments…</p>
      ) : shown.length === 0 ? (
        <p className={styles.empty}>
          {tab === "Open"
            ? "No open comments. Hover a line or heading, or select text, to add one."
            : tab === "Resolved"
              ? "No resolved comments."
              : "No comments yet."}
        </p>
      ) : (
        <ol className={styles.cards}>
          {shown.map((c) => (
            <CommentCard
              key={c.id}
              c={c}
              selected={selection.includes(c.id)}
              onSelect={() => onSelect(c)}
              onHover={onHover}
              act={comments.act}
              versionHref={versionHref}
            />
          ))}
        </ol>
      )}
    </section>
  );
}

export type VersionHref = (version: string | null, comment?: number) => string;

// A comment whose place is gone from the shown version is "outdated" here.
const STATE_LABEL = { open: "Open", resolved: "Resolved", stale: "Outdated" } as const;

function CommentCard({
  c,
  selected,
  onSelect,
  onHover,
  act,
  versionHref,
}: {
  c: DocComment;
  selected: boolean;
  onSelect: () => void;
  onHover?: (id: number | null) => void;
  act: Comments["act"];
  versionHref: VersionHref;
}) {
  const where = whereOf(c);
  const [replying, setReplying] = useState(false);
  const state = where.stale && c.state === "open" ? "stale" : c.state;
  const place = `${where.label}${where.section ? ` · ${where.section}` : ""}`;
  // The version it was written on, scrolled to it.
  const own = versionHref(c.version, c.id);
  return (
    <li
      className={cx(styles.card, selected && styles.selected)}
      data-comment-id={c.id}
      onMouseEnter={onHover && (() => onHover(c.id))}
      onMouseLeave={onHover && (() => onHover(null))}
    >
      <div className={styles.where}>
        {where.stale ? (
          // Its place is gone here: it opens the version it was left on.
          <a href={own} className={styles.whereLink} title="Open the version it was written on">
            {place}
          </a>
        ) : c.kind === "general" ? (
          <span>{place}</span>
        ) : (
          <button type="button" className={styles.whereLink} onClick={onSelect} title="Show in the doc">
            {place}
          </button>
        )}
        <span className={cx(styles.state, styles[state])}>{STATE_LABEL[state]}</span>
      </div>
      {where.changed && (
        <p className={styles.changed}>
          Original text changed ·{" "}
          <a href={own}>version {c.version.slice(0, 8)}</a>
        </p>
      )}
      {where.stale && (
        <p className={styles.changed}>
          Outdated: not in this version · written on{" "}
          <a href={own}>version {c.version.slice(0, 8)}</a>
        </p>
      )}
      {where.latest && (
        // An older version's page: the comment in the latest version.
        <p className={styles.changed}>
          {where.latest === "outdated" ? (
            "Outdated in the latest version"
          ) : (
            <a href={versionHref(null, c.id)}>
              {where.latest === "changed" ? "Latest version (text changed)" : "Show in the latest version"}
            </a>
          )}
        </p>
      )}
      {c.anchor.quote && <blockquote className={styles.quote}>{c.anchor.quote}</blockquote>}
      <p className={styles.body}>{c.body}</p>
      <p className={styles.who}>
        {c.author} · <time dateTime={c.created_at}>{fullDate(c.created_at)}</time>
      </p>
      {c.replies.length > 0 && (
        <ol className={styles.thread} aria-label="Thread">
          {c.replies.map((r) => (
            <li key={r.id} className={cx(styles.reply, r.kind !== "reply" && styles.event)}>
              <span className={styles.who}>
                {r.author}
                {r.kind === "resolve"
                  ? " resolved"
                  : r.kind === "reopen"
                    ? " reopened"
                    : r.kind === "stale"
                      ? " · marked stale"
                      : r.kind === "unstale"
                        ? " · found again"
                        : ""}{" "}
                · <time dateTime={r.created_at}>{fullDate(r.created_at)}</time>
              </span>
              {r.body && <span className={styles.replyBody}>{r.body}</span>}
            </li>
          ))}
        </ol>
      )}
      {replying ? (
        <Composer
          label={`Reply to comment ${c.id}`}
          placeholder="Reply…"
          submit="Reply"
          onCancel={() => setReplying(false)}
          onSubmit={async (body) => {
            await act(c.id, "reply", body);
            setReplying(false);
          }}
        />
      ) : (
        <div className={styles.actions}>
          <Button variant="ghost" onClick={() => setReplying(true)}>
            Reply
          </Button>
          {c.state === "resolved" ? (
            <ActButton onClick={() => act(c.id, "reopen", "")}>Reopen</ActButton>
          ) : (
            <ActButton onClick={() => act(c.id, "resolve", "")}>Resolve</ActButton>
          )}
        </div>
      )}
    </li>
  );
}

// A button for a write: busy while it runs, its error beside it.
function ActButton({ onClick, children }: { onClick: () => Promise<void>; children: ReactNode }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  return (
    <>
      <Button
        variant="ghost"
        disabled={busy}
        onClick={async () => {
          setBusy(true);
          setError("");
          try {
            await onClick();
          } catch (e) {
            setError(errorText(e));
          } finally {
            setBusy(false);
          }
        }}
      >
        {children}
      </Button>
      {error && <span className={styles.error}>{error}</span>}
    </>
  );
}

// A text box and send: no categories (owner feedback).
export function Composer({
  label,
  quote,
  placeholder,
  submit = "Comment",
  autoFocus = true,
  onSubmit,
  onCancel,
  className,
}: {
  label: string;
  quote?: string;
  placeholder: string;
  submit?: string;
  autoFocus?: boolean;
  onSubmit: (body: string) => Promise<void>;
  onCancel?: () => void;
  className?: string;
}) {
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const area = useRef<HTMLTextAreaElement>(null);
  // A box opened from the doc takes the keyboard at once, where it opened:
  // not with autoFocus, which focuses (and scrolls to) the box before the
  // overlay has placed it (at the top of the doc until then), but after
  // the commit, without scrolling.
  useEffect(() => {
    if (autoFocus) area.current?.focus({ preventScroll: true });
  }, [autoFocus]);
  const send = async () => {
    if (!text.trim() || busy) return;
    setBusy(true);
    setError("");
    try {
      await onSubmit(text.trim());
      setText("");
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <form
      className={cx(styles.composer, className)}
      aria-label={label}
      data-comment-ui
      onSubmit={(e) => {
        e.preventDefault();
        void send();
      }}
    >
      {quote && <blockquote className={styles.quote}>{quote}</blockquote>}
      <textarea
        className={styles.textarea}
        aria-label={label}
        placeholder={placeholder}
        value={text}
        ref={area}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) void send();
          if (e.key === "Escape" && onCancel) onCancel();
        }}
      />
      {error && <Alert>{error}</Alert>}
      <div className={styles.composerActions}>
        {onCancel && (
          <Button variant="ghost" onClick={onCancel}>
            Cancel
          </Button>
        )}
        <Button variant="primary" type="submit" disabled={busy || !text.trim()}>
          {submit}
        </Button>
      </div>
    </form>
  );
}

// The box at the end of the doc: a comment on the whole doc.
export function GeneralComment({ comments }: { comments: Comments }) {
  return (
    <section className={styles.general} aria-label="Comment on this doc">
      <h2 className={styles.generalTitle}>Comment on this doc</h2>
      <Composer
        label="Comment on this doc"
        placeholder="A question or note about the whole doc…"
        autoFocus={false}
        onSubmit={(body) => comments.create({ kind: "general", anchor: {} }, body)}
      />
    </section>
  );
}

// "Ask bot to handle (N)": wakes a bot with the doc path and the open
// comment ids. The bot that last wrote the doc by default, else a pick.
export function AskBot({
  base,
  path,
  comments,
  lastAuthor,
}: {
  base: string;
  path: string;
  comments: Comments;
  lastAuthor?: string;
}) {
  // What waits for a bot (needsBot): a new comment, or a person's reply
  // or reopen on an open thread, the bot's own answers aside.
  const n = botCount(comments.list || []);
  const fallback = defaultBot(lastAuthor);
  const [picking, setPicking] = useState(false);
  const [bots, setBots] = useState<string[] | null>(null);
  const [bot, setBot] = useState("");
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState("");
  // The hand-off the bot was sent: each comment with its thread, what is
  // new since the bot last answered marked.
  const [sent, setSent] = useState("");
  const [error, setError] = useState("");
  useEffect(() => {
    if (!picking || bots) return;
    getJson<{ name: string; archived?: boolean }[]>(`${base}/api/bots`)
      .then((bs) => {
        const names = bs.filter((b) => !b.archived).map((b) => b.name);
        setBots(names);
        setBot((cur) => cur || names[0] || "");
      })
      .catch((e) => setError(errorText(e)));
  }, [picking, bots, base]);
  const ask = async (name: string | null) => {
    setBusy(true);
    setError("");
    setDone("");
    setSent("");
    try {
      const r = await portalWrite<{ bot: string; comments: number[]; note?: string }>(
        base,
        "POST",
        "/api/docs/comments/ask",
        name ? { path, bot: name } : { path },
      );
      setDone(`Asked ${r.bot} to handle ${r.comments.length}.`);
      setSent(r.note || "");
      setPicking(false);
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className={styles.ask}>
      <Button
        variant="primary"
        disabled={n === 0 || busy}
        title={
          n === 0
            ? "Nothing waits for a bot: a new comment or reply does"
            : fallback
              ? `Wake ${fallback}, which last wrote this doc`
              : "Pick a bot to wake"
        }
        onClick={() => (fallback ? ask(null) : setPicking((p) => !p))}
      >
        Ask bot to handle ({n})
      </Button>
      {fallback && n > 0 && (
        <Button variant="link" onClick={() => setPicking((p) => !p)} className={styles.other}>
          {picking ? "Cancel" : "Another bot"}
        </Button>
      )}
      {picking && (
        <div className={styles.picker}>
          {bots === null ? (
            <span className={styles.empty}>Loading bots…</span>
          ) : bots.length === 0 ? (
            <span className={styles.empty}>No bots.</span>
          ) : (
            <>
              <Select
                ariaLabel="Bot to ask"
                value={bot}
                onChange={setBot}
                options={bots.map((b) => ({ value: b, label: b }))}
              />
              <Button variant="primary" disabled={!bot || busy || n === 0} onClick={() => ask(bot)}>
                Ask
              </Button>
            </>
          )}
        </div>
      )}
      {done && (
        <span className={styles.done} role="status">
          {done}
        </span>
      )}
      {sent && (
        <details className={styles.sent}>
          <summary>What the bot was sent</summary>
          <pre>{sent}</pre>
        </details>
      )}
      {error && <span className={styles.error}>{error}</span>}
    </div>
  );
}

// ---------------------------------------------------------------------------
// The markdown overlay

// The blocks a line comment attaches to, and the headings a section one does.
const BLOCKS = "p, li, pre, blockquote, td, th, h1, h2, h3, h4, h5, h6, dt, dd, figcaption";
const SECTIONS = "h1[id], h2[id], h3[id], h4[id], h5[id], h6[id]";

type Heading = { id: string; text: string; el: HTMLElement };

function headingsOf(root: HTMLElement): Heading[] {
  return Array.from(root.querySelectorAll<HTMLElement>(SECTIONS)).map((el) => ({
    id: el.id,
    text: (el.textContent || "").replace(/\s+/g, " ").trim(),
    el,
  }));
}

function blockOf(node: Node | null, root: HTMLElement): HTMLElement | null {
  const el = node && (node.nodeType === 1 ? (node as Element) : node.parentElement);
  const b = el?.closest<HTMLElement>(BLOCKS);
  return b && root.contains(b) ? b : null;
}

// The section a block is in: the last heading at or before it.
function sectionOf(block: HTMLElement, headings: Heading[]) {
  let found: Heading | undefined;
  for (const h of headings) {
    if (h.el === block || h.el.compareDocumentPosition(block) & Node.DOCUMENT_POSITION_FOLLOWING)
      found = h;
  }
  return found ? { id: found.id, text: found.text } : undefined;
}

// The text nodes of `root` and the key index over them.
function textIndex(root: HTMLElement) {
  const nodes: Text[] = [];
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
    acceptNode: (n) =>
      n.parentElement?.closest("[data-comment-ui], style, script, svg")
        ? NodeFilter.FILTER_REJECT
        : NodeFilter.FILTER_ACCEPT,
  });
  for (let n = walker.nextNode(); n; n = walker.nextNode()) nodes.push(n as Text);
  let last: HTMLElement | null = null;
  const breaks = nodes.map((n) => {
    const b = blockOf(n, root);
    const brk = b !== last;
    last = b;
    return brk;
  });
  return { nodes, ...keyIndex(nodes.map((n) => n.data), breaks) };
}

// Where a comment's quote is looked for first (findQuote's `prefer`): its
// own block, in the version it was left on (block indexes move in another
// version), then its section.
function preferSpans(root: HTMLElement, c: DocComment, idx: ReturnType<typeof textIndex>, heads: Heading[]) {
  const span = (from: [number, number], to: [number, number]) => keySpan(idx.map, from[0], to[0] - (to[1] ? 0 : 1));
  const spans: ([number, number] | null)[] = [];
  const same = (c.placement?.version ?? c.version) === c.version;
  const b = same && typeof c.anchor.block === "number" ? root.querySelectorAll(BLOCKS)[c.anchor.block] : null;
  spans.push(b ? span(textPos(idx.nodes, b, 0), textPos(idx.nodes, b, b.childNodes.length)) : null);
  const h = findSection(heads, c.anchor.section);
  const next = h && heads[heads.indexOf(h) + 1];
  spans.push(h ? span(textPos(idx.nodes, h.el, 0), next ? textPos(idx.nodes, next.el, 0) : [idx.nodes.length, 0]) : null);
  return spans;
}

// The DOM range of a comment's quote in `root`, if it is there.
function quoteRange(
  root: HTMLElement,
  c: DocComment,
  idx: ReturnType<typeof textIndex>,
  heads: Heading[],
) {
  const q = commentKey(c.anchor.quote || "");
  const at = findQuote(
    idx.key,
    q,
    commentKey(c.anchor.prefix || ""),
    commentKey(c.anchor.suffix || ""),
    preferSpans(root, c, idx, heads),
  );
  if (at < 0 || !q) return null;
  const [sp, so] = idx.map[at];
  const [ep, eo] = idx.map[at + q.length - 1];
  const r = document.createRange();
  r.setStart(idx.nodes[sp], so);
  r.setEnd(idx.nodes[ep], Math.min(eo + 1, idx.nodes[ep].length));
  return root.contains(r.commonAncestorContainer) ? r : null;
}

// Where each comment is on screen: its quote's range and block, or its
// heading. Stale and general comments have no place. Resolved ones are
// placed too (a link to one, or a pick in the rail, scrolls to it) but get
// no count or mark.
type Spot = { ids: number[]; el: HTMLElement };
function placeAll(root: HTMLElement, list: DocComment[]) {
  const idx = textIndex(root);
  const heads = headingsOf(root);
  const ranges = new Map<number, Range>();
  const els = new Map<number, HTMLElement>();
  for (const c of list) {
    if (c.kind === "general") continue;
    const status = c.placement?.status ?? "anchored";
    if (status === "stale") continue;
    if (c.kind === "line" && status === "anchored") {
      const r = quoteRange(root, c, idx, heads);
      const b = r && blockOf(r.startContainer, root);
      if (r && b) {
        ranges.set(c.id, r);
        els.set(c.id, b);
        continue;
      }
    }
    const h = findSection(heads, c.placement?.section ?? c.anchor.section);
    if (h) els.set(c.id, h.el);
  }
  return { ranges, els };
}

// Registers the comment highlights (CSS Custom Highlight API, where the
// browser has it): every unresolved quote, and the selected one.
function highlight(ranges: Range[], focus: Range | null) {
  const reg = (globalThis as { CSS?: { highlights?: Map<string, unknown> } }).CSS?.highlights;
  const H = (globalThis as { Highlight?: new (...r: Range[]) => unknown }).Highlight;
  if (!reg || !H) return;
  reg.set("axe-comment", new H(...ranges));
  if (focus) reg.set("axe-comment-focus", new H(focus));
  else reg.delete("axe-comment-focus");
}

type Open = { draft: Draft; quote?: string; el: HTMLElement; label: string };

// A line anchor's context from the whole doc around the quote (from DOM
// point `start` to `end`), not just its block: a whole cell or paragraph
// has none in its own block, and a value repeated in several cells needs
// its neighbours to be told apart.
function withContext(root: HTMLElement, anchor: CommentAnchor, start: [Node, number], end: [Node, number]) {
  const idx = textIndex(root);
  const ctx = keyContext(idx.key, idx.map, textPos(idx.nodes, ...start), textPos(idx.nodes, ...end));
  return { ...anchor, ...ctx };
}

// The hover bubble's (and its box's) name: what it comments on.
function labelFor(block: HTMLElement) {
  if (block.matches(SECTIONS)) return "Comment on this section";
  return bubbleCell(block) ? "Comment on this cell" : "Comment on this line";
}

// Sets an overlay element's position (CSS variables; no inline styles).
function at(el: HTMLElement | null, host: HTMLElement | null, target: HTMLElement | DOMRect | null, below = false) {
  if (!el || !host || !target) return;
  const h = host.getBoundingClientRect();
  const r = target instanceof DOMRect ? target : target.getBoundingClientRect();
  el.style.setProperty("--y", (below ? r.bottom : r.top) - h.top + "px");
  el.style.setProperty("--x", r.right - h.left + "px");
}

// Sets a bubble's (or a count's) position beside the block (or table row,
// bubbleRow) it lines up with: right of the block, or in the gutter right
// of the table for a row (bubbleAt). The CSS keeps it inside the host.
function atBubble(el: HTMLElement | null, host: HTMLElement | null, root: HTMLElement | null, target: Element) {
  if (!el || !host || !root) return;
  const h = host.getBoundingClientRect();
  const g = tableGutter(target, root);
  const p = bubbleAt(target.getBoundingClientRect(), g ? g.getBoundingClientRect().right : null);
  el.style.setProperty("--y", p.y - h.top + "px");
  el.style.setProperty("--x", p.x - h.left + "px");
}

// How long the hover bubble stays on a cell while the pointer heads right
// across the row to its gutter bubble (hoverStep): resting longer on
// another cell moves it there.
const HOLD_MS = 200;

// Marks the table cells a comment is about (CSS: [data-comment-cell]):
// the hovered one and the one being commented on, the selected comments'
// and the one hovered in the rail. Returns the undo.
function markCells(cells: Iterable<Element | null | undefined>, attr: string) {
  const on = new Set<Element>();
  for (const c of cells) if (c) on.add(c);
  on.forEach((c) => c.setAttribute(attr, ""));
  return () => on.forEach((c) => c.removeAttribute(attr));
}

export function MarkdownComments({
  comments,
  selected,
  hovered = null,
  onSelect,
  focus,
  children,
}: {
  comments: Comments;
  // The selected comments; the first is the one brought into view.
  selected: number[];
  // The comment hovered in the rail.
  hovered?: number | null;
  onSelect: (ids: number[]) => void;
  // Bumped to bring the selected comment into view in the doc.
  focus: number;
  children: ReactNode;
}) {
  const host = useRef<HTMLDivElement>(null);
  const root = useRef<HTMLDivElement>(null);
  const [hover, setHover] = useState<HTMLElement | null>(null);
  const [pick, setPick] = useState<{ rect: DOMRect; open: Open } | null>(null);
  const [open, setOpen] = useState<Open | null>(null);
  const [layout, setLayout] = useState(0);
  const [spots, setSpots] = useState<{ spots: Spot[]; els: Map<number, HTMLElement>; ranges: Map<number, Range> }>(
    { spots: [], els: new Map(), ranges: new Map() },
  );
  const list = comments.list;
  // Place the comments after each render of the doc or the list, and again
  // when the doc's size changes (images, diagrams, the window).
  useLayoutEffect(() => {
    const r = root.current;
    if (!r || !list) return;
    const { ranges, els } = placeAll(r, list);
    const done = new Set(list.filter((c) => c.state === "resolved").map((c) => c.id));
    // One count per block, and per table row.
    const byEl = new Map<HTMLElement, number[]>();
    els.forEach((block, id) => {
      if (done.has(id)) return;
      const el = bubbleRow(block) as HTMLElement;
      byEl.set(el, [...(byEl.get(el) || []), id]);
    });
    setSpots({ spots: Array.from(byEl, ([el, ids]) => ({ el, ids })), els, ranges });
  }, [list, layout]);
  useEffect(() => {
    const r = root.current;
    if (!r) return;
    const o = new ResizeObserver(() => setLayout((n) => n + 1));
    o.observe(r);
    return () => o.disconnect();
  }, []);
  const first = selected[0] ?? null;
  useEffect(() => {
    const open = Array.from(spots.ranges).filter(([id]) => !list?.some((c) => c.id === id && c.state === "resolved"));
    highlight(
      open.map(([, r]) => r),
      (first !== null && spots.ranges.get(first)) || null,
    );
  }, [spots, first, list]);
  // The cells the bubble, the box, the selected comments and the rail's
  // hovered comment are for.
  useEffect(() => {
    const of = (id: number | null) => {
      const el = id === null ? undefined : spots.els.get(id);
      return el && bubbleCell(el);
    };
    const now = open ? open.el : hover;
    return markCells([now && bubbleCell(now), ...selected.map(of), of(hovered)], "data-comment-cell");
  }, [spots, selected, hovered, hover, open]);
  // The pointer: the block under it, held a moment on a cell (hoverStep).
  const hold = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const lastX = useRef(0);
  useEffect(() => () => clearTimeout(hold.current), []);
  useEffect(() => () => highlight([], null), []);
  // A comment picked in the rail (or linked to) scrolls into view in the
  // doc: once per pick, as soon as it is placed (a link's comment is picked
  // before the doc has placed the list).
  const scrolled = useRef(0);
  useEffect(() => {
    if (first === null || !focus || scrolled.current === focus) return;
    const el = spots.els.get(first);
    if (!el) return;
    scrolled.current = focus;
    el.scrollIntoView({ block: "center", behavior: scrollBehavior() });
  }, [focus, first, spots]);

  const draftFor = (block: HTMLElement): Open => {
    const r = root.current!;
    const heads = headingsOf(r);
    if (block.matches(SECTIONS)) {
      const text = (block.textContent || "").replace(/\s+/g, " ").trim();
      return {
        draft: { kind: "section", anchor: { section: { id: block.id, text } } },
        el: block,
        label: labelFor(block),
      };
    }
    const text = block.textContent || "";
    const blocks = Array.from(r.querySelectorAll(BLOCKS));
    const anchor = withContext(
      r,
      lineAnchor(text, 0, text.length, blocks.indexOf(block), sectionOf(block, heads)),
      [block, 0],
      [block, block.childNodes.length],
    );
    return { draft: { kind: "line", anchor }, quote: anchor.quote, el: block, label: labelFor(block) };
  };
  // A text selection in one block: its quote with context.
  const onSelectText = () => {
    const r = root.current;
    const sel = getSelection();
    if (!r || !sel || sel.isCollapsed || !sel.rangeCount) return setPick(null);
    const range = sel.getRangeAt(0);
    const block = blockOf(range.startContainer, r);
    if (!block || !r.contains(range.endContainer)) return setPick(null);
    const pre = document.createRange();
    pre.selectNodeContents(block);
    pre.setEnd(range.startContainer, range.startOffset);
    const start = pre.toString().length;
    const text = block.textContent || "";
    const end = Math.min(text.length, start + range.toString().length);
    if (!text.slice(start, end).trim()) return setPick(null);
    const blocks = Array.from(r.querySelectorAll(BLOCKS));
    const anchor = withContext(
      r,
      lineAnchor(text, start, end, blocks.indexOf(block), sectionOf(block, headingsOf(r))),
      [range.startContainer, range.startOffset],
      [range.endContainer, range.endOffset],
    );
    setPick({
      rect: range.getBoundingClientRect(),
      open: { draft: { kind: "line", anchor }, quote: anchor.quote, el: block, label: "Comment on this line" },
    });
  };
  const count = (ids: number[]) => `${ids.length} comment${ids.length === 1 ? "" : "s"}`;
  return (
    <div
      ref={host}
      className={styles.host}
      onMouseMove={(e) => {
        const r = root.current;
        const t = e.target as HTMLElement;
        const dx = e.clientX - lastX.current;
        lastX.current = e.clientX;
        if (!r) return;
        clearTimeout(hold.current);
        if (t.closest("[data-comment-ui]")) return;
        const next = blockOf(t, r);
        const step = hoverStep(hover, next, dx);
        if (step === "set") setHover(next);
        else if (step === "hold") hold.current = setTimeout(() => setHover(next), HOLD_MS);
      }}
      onMouseLeave={() => {
        clearTimeout(hold.current);
        setHover(null);
      }}
      onMouseUp={() => requestAnimationFrame(onSelectText)}
      onKeyUp={(e) => e.shiftKey && onSelectText()}
    >
      <div ref={root} className={styles.doc}>
        {children}
      </div>
      {spots.spots.map((s) => (
        <button
          key={s.ids.join(",")}
          type="button"
          data-comment-ui
          className={cx(styles.marker, s.ids.some((id) => selected.includes(id)) && styles.markerOn)}
          ref={(el) => atBubble(el, host.current, root.current, s.el)}
          aria-label={count(s.ids)}
          title={count(s.ids)}
          onClick={() => onSelect(s.ids)}
        >
          <BubbleIcon />
          <span>{s.ids.length}</span>
        </button>
      ))}
      {hover && !open && (
        <button
          type="button"
          data-comment-ui
          className={cx(styles.add, spots.spots.some((s) => s.el === bubbleRow(hover)) && styles.addShifted)}
          ref={(el) => atBubble(el, host.current, root.current, bubbleRow(hover))}
          aria-label={labelFor(hover)}
          title={labelFor(hover)}
          onClick={() => {
            setOpen(draftFor(hover));
            setPick(null);
          }}
        >
          <BubbleIcon />
        </button>
      )}
      {pick && !open && (
        <button
          type="button"
          data-comment-ui
          className={styles.pick}
          ref={(el) => at(el, host.current, pick.rect, true)}
          aria-label="Comment on the selection"
          title="Comment on the selection"
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => {
            setOpen(pick.open);
            setPick(null);
          }}
        >
          <BubbleIcon />
        </button>
      )}
      {open && (
        <div
          data-comment-ui
          className={styles.inline}
          ref={(el) => at(el, host.current, open.el, true)}
        >
          <Composer
            label={open.label}
            quote={open.quote}
            placeholder="Your comment…"
            onCancel={() => setOpen(null)}
            onSubmit={async (body) => {
              await comments.create(open.draft, body);
              setOpen(null);
              getSelection()?.removeAllRanges();
            }}
          />
        </div>
      )}
    </div>
  );
}
