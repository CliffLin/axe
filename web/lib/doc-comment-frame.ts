// Comments inside an HTML doc's sandboxed frame (components/dashboard/
// doc-file.tsx). The frame has an opaque origin, so the page cannot reach
// into it: this script runs inside (pinned by the frame's CSP nonce, like
// the contents' scroll spy) and talks to the page only by postMessage.
//
// Page -> frame: {axeDoc: "comments", items, selected, colors} places the
// comments (highlights the quotes, a count beside each commented block or
// heading; `selected` is the selected ids); {axeDoc: "hover", id} the
// comment hovered in the rail (null: none); {axeDoc: "focus", id} scrolls
// one into view; {axeDoc: "created"} / {axeDoc: "error", message} answer a
// create.
// Frame -> page: {axeDoc: "create", draft, body} for a new comment (from
// the bubble beside a block or heading, or a text selection, and the inline
// box); {axeDoc: "select", ids} when a count is pressed (its comments).
//
// A table cell's bubble and count sit in a gutter right of the whole table,
// at the cell's row (bubbleAt in lib/doc-comments.ts): just right of the
// cell would be on the next cell's text. A table with no free space to its
// right gets some: its own scroll container is narrowed by the bubble's
// width, or, without one, the last cell of each row gets that much more
// right padding and the bubble sits there. The bubble still comments on the
// hovered cell (or the block in it), not the row: that cell is highlighted
// (data-axe-cell) while the bubble or its box is for it, as are the cells
// of the selected comments and of the one hovered in the rail.
//
// The anchoring helpers are the page's own (lib/doc-comments.ts), sent in
// as source text, so the frame finds quotes exactly as the page does.
import {
  bubbleAt,
  bubbleCell,
  bubbleRow,
  commentKey,
  findQuote,
  hoverStep,
  keyContext,
  keyIndex,
  keySpan,
  lineAnchor,
  tableGutter,
  textPos,
} from "./doc-comments";

export type FrameColors = {
  mark: string;
  line: string;
  focus: string;
  accent: string;
  surface: string;
  text: string;
  border: string;
};

// The comment colours, read from the page's tokens (app-tokens.css) so the
// frame follows the theme.
export function frameColors(): FrameColors {
  const css = getComputedStyle(document.documentElement);
  const v = (name: string) => css.getPropertyValue(name).trim();
  return {
    mark: v("--comment-mark-bg"),
    line: v("--comment-mark-line"),
    focus: v("--comment-focus-bg"),
    accent: v("--comment-accent"),
    surface: v("--surface-overlay"),
    text: v("--text-primary"),
    border: v("--border-color"),
  };
}

const BODY = String.raw`
  const BLOCKS = "p, li, pre, blockquote, td, th, h1, h2, h3, h4, h5, h6, dt, dd, figcaption";
  const HEADS = "h1, h2, h3, h4, h5, h6";
  let items = [], selected = [], hovered = null, hover = null, box = null, boxEl = null, pickRange = null;
  // Each placed comment's block, and each count's row or block and its ids.
  const placed = new Map();
  const spotOf = new Map();
  const ui = document.createElement("div");
  ui.setAttribute("data-axe-ui", "");
  document.documentElement.append(ui);
  const style = document.createElement("style");
  document.head.append(style);
  const isUi = (n) => {
    const el = n && (n.nodeType === 1 ? n : n.parentElement);
    return !!(el && el.closest("[data-axe-ui]"));
  };
  const blockOf = (n) => {
    const el = n && (n.nodeType === 1 ? n : n.parentElement);
    const b = el && el.closest(BLOCKS);
    return b && !isUi(b) && document.body.contains(b) ? b : null;
  };
  const heads = () => Array.from(document.body.querySelectorAll(HEADS))
    .filter((el) => !isUi(el))
    .map((el) => ({ el, id: el.id || "", text: (el.textContent || "").replace(/\s+/g, " ").trim() }));
  const sectionOf = (block) => {
    let found = null;
    for (const h of heads())
      if (h.el === block || h.el.compareDocumentPosition(block) & Node.DOCUMENT_POSITION_FOLLOWING) found = h;
    return found ? { id: found.id, text: found.text } : undefined;
  };
  const findSection = (hs, s) => {
    if (!s) return null;
    const k = commentKey(s.text || "");
    return hs.find((heading) => s.id && heading.id === s.id && commentKey(heading.text) === k) ||
      hs.find((h) => k && commentKey(h.text) === k) || hs.find((h) => s.id && h.id === s.id) || null;
  };
  const textIndex = () => {
    const nodes = [];
    const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT, {
      acceptNode: (n) => n.parentElement && n.parentElement.closest("[data-axe-ui], style, script, svg, title")
        ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT,
    });
    for (let n = w.nextNode(); n; n = w.nextNode()) nodes.push(n);
    let last = null;
    const breaks = nodes.map((n) => { const b = blockOf(n); const k = b !== last; last = b; return k; });
    return Object.assign({ nodes }, keyIndex(nodes.map((n) => n.data), breaks));
  };
  const blocks = () => Array.from(document.body.querySelectorAll(BLOCKS)).filter((b) => !isUi(b));
  // A line anchor's context from the whole doc around the quote (DOM point
  // s0 to s1), as the page's withContext: a cell keeps its neighbours.
  const withContext = (a, s0, s1) => {
    const idx = textIndex();
    const ctx = keyContext(idx.key, idx.map, textPos(idx.nodes, s0[0], s0[1]), textPos(idx.nodes, s1[0], s1[1]));
    return Object.assign({}, a, ctx);
  };
  // Where a comment's quote is looked for first: its block in the version
  // it was left on, then its section (the page's preferSpans).
  const preferSpans = (c, idx, hs) => {
    const span = (from, to) => keySpan(idx.map, from[0], to[0] - (to[1] ? 0 : 1));
    const same = ((c.placement && c.placement.version) || c.version) === c.version;
    const b = same && typeof c.anchor.block === "number" ? blocks()[c.anchor.block] : null;
    const h = findSection(hs, c.anchor.section);
    const next = h && hs[hs.indexOf(h) + 1];
    return [
      b ? span(textPos(idx.nodes, b, 0), textPos(idx.nodes, b, b.childNodes.length)) : null,
      h ? span(textPos(idx.nodes, h.el, 0), next ? textPos(idx.nodes, next.el, 0) : [idx.nodes.length, 0]) : null,
    ];
  };
  const el = (tag, attrs, text) => {
    const e = document.createElement(tag);
    for (const k in attrs || {}) e.setAttribute(k, attrs[k]);
    if (text) e.textContent = text;
    return e;
  };
  const bubble = () => {
    const s = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    s.setAttribute("viewBox", "0 0 24 24");
    s.setAttribute("aria-hidden", "true");
    const p = document.createElementNS("http://www.w3.org/2000/svg", "path");
    p.setAttribute("d", "M4 5h16v11H9l-5 4z");
    s.append(p);
    return s;
  };
  // A bubble is 26px wide with 4px each side.
  const SIZE = 26, GAP = 4, ROOM = SIZE + 2 * GAP;
  const width = () => document.documentElement.clientWidth;
  // Free space right of every table for its rows' bubbles (see the top of
  // lib/doc-comment-frame.ts); each table is changed at most once.
  const reserve = () => {
    for (const table of document.body.querySelectorAll("table")) {
      if (isUi(table) || !table.rows.length || table.hasAttribute("data-axe-room")) continue;
      const g = tableGutter(table.rows[0], document.body);
      if (!g || width() - g.getBoundingClientRect().right >= ROOM) continue;
      table.setAttribute("data-axe-room", "");
      if (g !== table) {
        const before = g.getBoundingClientRect().right, old = g.style.marginRight;
        g.style.marginRight = ((parseFloat(getComputedStyle(g).marginRight) || 0) + ROOM) + "px";
        if (before - g.getBoundingClientRect().right >= ROOM - 1) continue;
        g.style.marginRight = old;
      }
      table.setAttribute("data-axe-room", "cells");
      for (const tr of table.rows) {
        const c = tr.cells[tr.cells.length - 1];
        if (c) c.style.paddingRight = ((parseFloat(getComputedStyle(c).paddingRight) || 0) + ROOM) + "px";
      }
    }
  };
  // The left edge of a table row's gutter (null outside a table): right of
  // the table's scroll container or the table, or inside the padding its
  // last cells were given.
  const gutterOf = (a) => {
    const g = tableGutter(a, document.body);
    if (!g) return null;
    const table = a.closest("table");
    const right = g.getBoundingClientRect().right;
    return table.getAttribute("data-axe-room") === "cells"
      ? Math.min(right, table.getBoundingClientRect().right) - ROOM
      : right;
  };
  // A block's bubble (or count) beside it, kept inside the window.
  const atRight = (node, a, dy) => {
    const r = a.getBoundingClientRect();
    const p = bubbleAt(r, gutterOf(a), width() - SIZE - GAP, GAP);
    node.style.top = (p.y + scrollY + (dy || 0)) + "px";
    node.style.left = (p.x + scrollX) + "px";
  };
  const add = el("button", { type: "button", class: "axe-c-btn", hidden: "" });
  add.append(bubble());
  const pick = el("button", { type: "button", class: "axe-c-btn axe-c-pick", hidden: "", "aria-label": "Comment on the selection", title: "Comment on the selection" });
  pick.append(bubble());
  const markers = el("div");
  ui.append(markers, add, pick);

  // The cells the bubble or the box is for, the selected comments' and the
  // rail's hovered one's, marked.
  let lit = [];
  const paint = () => {
    for (const c of lit) c.removeAttribute("data-axe-cell");
    const of = (id) => placed.has(id) ? bubbleCell(placed.get(id)) : null;
    const now = box ? boxEl : hover;
    lit = [now && bubbleCell(now), ...selected.map(of), of(hovered)].filter(Boolean);
    for (const c of lit) c.setAttribute("data-axe-cell", "");
  };
  const render = () => {
    markers.textContent = "";
    spotOf.clear();
    placed.clear();
    reserve();
    const idx = textIndex(), hs = heads(), ranges = [];
    let focus = null;
    for (const c of items) {
      // A resolved comment has no count or mark, but is placed: a link to
      // it (or a pick in the rail) still scrolls to it and marks it.
      const done = c.state === "resolved";
      if (c.kind === "general") continue;
      const st = (c.placement && c.placement.status) || "anchored";
      if (st === "stale") continue;
      let at = null;
      if (c.kind === "line" && st === "anchored") {
        const q = commentKey(c.anchor.quote || "");
        const i = q ? findQuote(idx.key, q, commentKey(c.anchor.prefix || ""), commentKey(c.anchor.suffix || ""), preferSpans(c, idx, hs)) : -1;
        if (i >= 0) {
          const [sp, so] = idx.map[i], [ep, eo] = idx.map[i + q.length - 1];
          const r = document.createRange();
          r.setStart(idx.nodes[sp], so);
          r.setEnd(idx.nodes[ep], Math.min(eo + 1, idx.nodes[ep].length));
          if (!done) ranges.push(r);
          if (c.id === selected[0]) focus = r;
          at = blockOf(r.startContainer);
        }
      }
      if (!at) {
        const h = findSection(hs, (c.placement && c.placement.section) || c.anchor.section);
        if (h) at = h.el;
      }
      if (at) {
        placed.set(c.id, at);
        if (done) continue;
        at = bubbleRow(at);
        if (!spotOf.has(at)) spotOf.set(at, []);
        spotOf.get(at).push(c.id);
      }
    }
    if (window.CSS && CSS.highlights && window.Highlight) {
      CSS.highlights.set("axe-comment", new Highlight(...ranges));
      if (focus) CSS.highlights.set("axe-comment-focus", new Highlight(focus));
      else CSS.highlights.delete("axe-comment-focus");
    }
    spotOf.forEach((ids, at) => {
      const n = ids.length + (ids.length === 1 ? " comment" : " comments");
      const on = ids.some((id) => selected.includes(id));
      const m = el("button", { type: "button", class: "axe-c-btn axe-c-marker" + (on ? " axe-c-on" : ""), "aria-label": n, title: n });
      m.append(bubble(), el("span", {}, String(ids.length)));
      m.addEventListener("click", () => parent.postMessage({ axeDoc: "select", ids }, "*"));
      atRight(m, at, 0);
      markers.append(m);
    });
    if (hover) showAdd(hover);
    else paint();
  };

  // What the hover bubble (and its box) comments on.
  const labelFor = (b) => b.matches(HEADS) ? "Comment on this section"
    : bubbleCell(b) ? "Comment on this cell" : "Comment on this line";
  const showAdd = (b) => {
    hover = b;
    paint();
    if (!b || box) { add.hidden = true; return; }
    const label = labelFor(b);
    add.setAttribute("aria-label", label);
    add.title = label;
    const a = bubbleRow(b);
    atRight(add, a, spotOf.has(a) ? 28 : 0);
    add.hidden = false;
  };
  const draftFor = (b) => {
    if (b.matches(HEADS)) {
      const text = (b.textContent || "").replace(/\s+/g, " ").trim();
      return { draft: { kind: "section", anchor: { section: { id: b.id || "", text } } }, el: b, label: labelFor(b) };
    }
    const text = b.textContent || "";
    const a = withContext(lineAnchor(text, 0, text.length, blocks().indexOf(b), sectionOf(b)), [b, 0], [b, b.childNodes.length]);
    return { draft: { kind: "line", anchor: a }, quote: a.quote, el: b, label: labelFor(b) };
  };
  const close = () => {
    if (box) box.remove();
    box = null;
    boxEl = null;
    paint();
  };
  const openBox = (o) => {
    close();
    add.hidden = true;
    pick.hidden = true;
    const label = o.label;
    boxEl = o.el;
    box = el("div", { class: "axe-c-box", role: "group", "aria-label": label });
    if (o.quote) box.append(el("blockquote", {}, o.quote));
    const ta = el("textarea", { "aria-label": label, placeholder: "Your comment…" });
    const err = el("p", { class: "axe-c-err", hidden: "" });
    const row = el("div", { class: "axe-c-row" });
    const cancel = el("button", { type: "button" }, "Cancel");
    const send = el("button", { type: "button", class: "axe-c-send" }, "Comment");
    row.append(cancel, send);
    box.append(ta, err, row);
    const r = o.el.getBoundingClientRect();
    const w = Math.min(Math.max(240, r.width), width() - 16);
    box.style.top = (r.bottom + scrollY + 4) + "px";
    box.style.left = (Math.max(4, Math.min(r.left, width() - w - 8)) + scrollX) + "px";
    box.style.width = w + "px";
    ui.append(box);
    paint();
    // Focus where it opened: no scroll for the focus (the page's or the
    // frame's).
    ta.focus({ preventScroll: true });
    cancel.addEventListener("click", close);
    const submit = () => {
      const body = ta.value.trim();
      if (!body || send.disabled) return;
      send.disabled = true;
      err.hidden = true;
      parent.postMessage({ axeDoc: "create", draft: o.draft, body }, "*");
    };
    send.addEventListener("click", submit);
    ta.addEventListener("keydown", (e) => {
      if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) submit();
      if (e.key === "Escape") close();
    });
    box._error = (m) => { send.disabled = false; err.textContent = m; err.hidden = false; };
  };
  add.addEventListener("click", () => hover && openBox(draftFor(hover)));
  pick.addEventListener("mousedown", (e) => e.preventDefault());
  pick.addEventListener("click", () => {
    if (!pickRange) return;
    const { block, start, end, s0, s1 } = pickRange;
    const text = block.textContent || "";
    const a = withContext(lineAnchor(text, start, end, blocks().indexOf(block), sectionOf(block)), s0, s1);
    openBox({ draft: { kind: "line", anchor: a }, quote: a.quote, el: block, label: "Comment on this line" });
    getSelection().removeAllRanges();
  });
  // The pointer: the block under it, held a moment on a cell as the
  // pointer heads right across the row to its gutter bubble (hoverStep).
  let hold = 0, lastX = 0;
  addEventListener("mousemove", (e) => {
    const dx = e.clientX - lastX;
    lastX = e.clientX;
    clearTimeout(hold);
    if (isUi(e.target)) return;
    const b = blockOf(e.target);
    const step = hoverStep(hover, b, dx);
    if (step === "set") showAdd(b);
    else if (step === "hold") hold = setTimeout(() => showAdd(b), 200);
  });
  document.documentElement.addEventListener("mouseleave", () => { clearTimeout(hold); showAdd(null); });
  addEventListener("mouseup", () => setTimeout(() => {
    const sel = getSelection();
    pick.hidden = true;
    pickRange = null;
    if (!sel || sel.isCollapsed || !sel.rangeCount || box) return;
    const range = sel.getRangeAt(0);
    const block = blockOf(range.startContainer);
    if (!block) return;
    const pre = document.createRange();
    pre.selectNodeContents(block);
    pre.setEnd(range.startContainer, range.startOffset);
    const start = pre.toString().length;
    const text = block.textContent || "";
    const end = Math.min(text.length, start + range.toString().length);
    if (!text.slice(start, end).trim()) return;
    pickRange = { block, start, end, s0: [range.startContainer, range.startOffset], s1: [range.endContainer, range.endOffset] };
    const r = range.getBoundingClientRect();
    pick.style.top = (r.bottom + scrollY + 4) + "px";
    pick.style.left = Math.min(r.right + scrollX, scrollX + document.documentElement.clientWidth - 30) + "px";
    pick.hidden = false;
  }, 0));
  let frame = 0;
  const later = () => { if (!frame) frame = requestAnimationFrame(() => { frame = 0; render(); }); };
  addEventListener("resize", later);
  addEventListener("load", later);
  addEventListener("message", (e) => {
    const d = e.data;
    if (e.source !== parent || !d || typeof d.axeDoc !== "string") return;
    if (d.axeDoc === "comments") {
      items = Array.isArray(d.items) ? d.items : [];
      selected = Array.isArray(d.selected) ? d.selected.filter((id) => typeof id === "number") : [];
      const c = d.colors || {};
      style.textContent =
        "::highlight(axe-comment){background-color:" + c.mark + ";text-decoration:underline 2px " + c.line + "}" +
        "::highlight(axe-comment-focus){background-color:" + c.focus + "}" +
        "[data-axe-ui] .axe-c-btn{position:absolute;z-index:2147483646;display:inline-flex;align-items:center;gap:2px;" +
        "min-width:26px;height:26px;padding:0 4px;border:0;border-radius:6px;background:transparent;color:" + c.accent +
        ";font:12px/1 system-ui,sans-serif;cursor:pointer}" +
        "[data-axe-ui] .axe-c-btn:hover,[data-axe-ui] .axe-c-on{background:" + c.focus + "}" +
        "[data-axe-ui] .axe-c-pick{background:" + c.surface + ";border:1px solid " + c.border + "}" +
        "[data-axe-ui] svg{width:16px;height:16px;fill:none;stroke:currentColor;stroke-width:2;stroke-linejoin:round}" +
        "[data-axe-ui] [hidden]{display:none!important}" +
        "[data-axe-ui] .axe-c-box{position:absolute;z-index:2147483647;box-sizing:border-box;display:grid;gap:6px;padding:8px;" +
        "border:1px solid " + c.accent + ";border-radius:8px;background:" + c.surface + ";color:" + c.text +
        ";font:14px/1.5 system-ui,sans-serif;box-shadow:0 8px 32px #00000040}" +
        "[data-axe-ui] blockquote{margin:0;padding-left:8px;border-left:2px solid " + c.line + ";font-size:12px;max-height:80px;overflow:hidden}" +
        "[data-axe-ui] textarea{box-sizing:border-box;width:100%;min-height:72px;padding:8px;border:1px solid " + c.border +
        ";border-radius:8px;background:transparent;color:inherit;font:inherit;resize:vertical}" +
        "[data-axe-ui] .axe-c-row{display:flex;justify-content:flex-end;gap:6px}" +
        "[data-axe-ui] .axe-c-row button{padding:4px 10px;border:1px solid " + c.border + ";border-radius:6px;background:transparent;color:inherit;font:inherit;cursor:pointer}" +
        "[data-axe-ui] .axe-c-row .axe-c-send{background:" + c.accent + ";border-color:" + c.accent + ";color:" + c.surface + "}" +
        "[data-axe-ui] .axe-c-err{margin:0;font-size:12px}" +
        "[data-axe-cell]{outline:2px solid " + c.accent + "!important;outline-offset:-2px!important;" +
        "box-shadow:inset 0 0 0 100vmax color-mix(in srgb," + c.accent + " 14%,transparent)!important}";
      render();
    } else if (d.axeDoc === "hover") {
      hovered = typeof d.id === "number" ? d.id : null;
      paint();
    } else if (d.axeDoc === "created") close();
    else if (d.axeDoc === "error" && box) box._error(String(d.message || "Unable to comment"));
    else if (d.axeDoc === "focus") {
      const at = placed.get(d.id);
      if (at) at.scrollIntoView({ block: "center", behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "instant" : "smooth" });
    }
  });
  parent.postMessage({ axeDoc: "ready" }, "*");
`;

// The frame's comment script: the shared helpers, then the frame side.
export const FRAME_COMMENTS = `(() => {
  const commentKey = ${commentKey.toString()};
  const findQuote = ${findQuote.toString()};
  const keyIndex = ${keyIndex.toString()};
  const lineAnchor = ${lineAnchor.toString()};
  const bubbleAt = ${bubbleAt.toString()};
  const bubbleRow = ${bubbleRow.toString()};
  const bubbleCell = ${bubbleCell.toString()};
  const hoverStep = ${hoverStep.toString()};
  const tableGutter = ${tableGutter.toString()};
  const keySpan = ${keySpan.toString()};
  const keyContext = ${keyContext.toString()};
  const textPos = ${textPos.toString()};
${BODY}
})();`;
