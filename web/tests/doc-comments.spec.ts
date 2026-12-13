// Doc comments on the doc page (components/dashboard/doc-comments.tsx):
// the rail and its tabs, the bubbles beside blocks and headings, a comment
// from a selection, the general box, Resolve, Ask bot, the narrow layout and
// an HTML doc's frame. A synthetic server in the test keeps the comments.
import { expect, test, type Frame, type FrameLocator, type Page, type Route } from "@playwright/test";

const cors = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Headers": "authorization, content-type",
  "Access-Control-Allow-Methods": "GET, POST",
};
const V1 = "1".repeat(40);
const V2 = "2".repeat(40);
const MD = [
  "# Rollout",
  "",
  "## Plan",
  "",
  "Then we test it twice before the release.",
  "",
  "## Risks",
  "",
  "The `db_path` may move. We ship the first cut on Monday.",
  "",
  "A second paragraph to select from, with some words.",
  "",
].join("\n");
const HTML =
  "<!doctype html><html><body><h1>Report</h1><h2 id='goals'>Goals</h2><p>Ship the catalog by Q3.</p>" +
  "<h2>Questions</h2><p>Who owns the imports?</p></body></html>";

// Docs with tables: a cell's bubble must not sit on the next cell's text.
const MD_TABLE = [
  "# Books",
  "",
  "## Sources",
  "",
  "| Field | Source | Notes |",
  "| --- | --- | --- |",
  "| book_id | catalog.py:12 | primary key from the reader |",
  "| owner | owners.py:12 | joined on the team table |",
  "",
  "A paragraph after the table.",
  "",
].join("\n");
// Like a report's tables: one in its own scroll box in a padded column, one
// straight in the page; both the full width, so no free space right of them.
const HTML_TABLE =
  "<!doctype html><html><head><style>" +
  "body{margin:0;font:16px/1.7 system-ui}.wrap{max-width:1080px;margin:0 auto;padding:32px 16px}" +
  ".tablewrap{overflow-x:auto;border:1px solid #ccc;border-radius:8px}" +
  "table{width:100%;border-collapse:collapse}th,td{text-align:left;padding:8px 16px;border-top:1px solid #ddd}" +
  "td.num{text-align:right}" +
  "</style></head><body><div class='wrap'><h1>Book List</h1><h2 id='sources'>Sources</h2>" +
  "<div class='tablewrap'><table><thead><tr><th>Field</th><th>Source</th><th>Rows</th></tr></thead><tbody>" +
  "<tr><td>book_id</td><td>catalog.py:12</td><td class='num'>10,500</td></tr>" +
  "<tr><td>owner</td><td>owners.py:12</td><td class='num'>310</td></tr>" +
  "</tbody></table></div>" +
  "<h2 id='plain'>Plain</h2><table><tr><th>Key</th><th>Value</th></tr>" +
  "<tr><td>reader</td><td class='num'>reader.py:7</td></tr></table>" +
  "<p>A paragraph after the tables.</p></div></body></html>";
const DOCS: Record<string, string> = { "notes/table.md": MD_TABLE, "research/table.html": HTML_TABLE };

type Comment = Record<string, unknown> & { id: number; state: string; replies: unknown[] };

const base = (over: Partial<Comment>): Comment => ({
  id: 0,
  path: "notes/plan.md",
  version: V1,
  kind: "line",
  anchor: {},
  body: "",
  author: "owner",
  created_at: "2026-12-11T10:00:00Z",
  state: "open",
  updated_at: "2026-12-11T10:00:00Z",
  replies: [],
  ...over,
});

function fixtures(): Comment[] {
  return [
    base({
      id: 1,
      anchor: { quote: "first cut on Monday", prefix: "We ship the ", section: { id: "plan", text: "Plan" } },
      body: "Why Monday?",
      placement: { status: "anchored", version: V2, section: { id: "risks", text: "Risks" } },
    }),
    base({
      id: 2,
      anchor: { quote: "Then we test it.", section: { id: "plan", text: "Plan" } },
      body: "Test what?",
      placement: { status: "changed", version: V2, section: { id: "plan", text: "Plan" } },
    }),
    base({
      id: 3,
      kind: "section",
      state: "stale",
      anchor: { section: { id: "old", text: "Old section" } },
      body: "Gone now",
      placement: { status: "stale", version: V2 },
    }),
    base({ id: 4, kind: "general", body: "Add a diagram.", placement: { status: "anchored", version: V2 } }),
    base({
      id: 5,
      kind: "section",
      state: "resolved",
      anchor: { section: { id: "risks", text: "Risks" } },
      body: "More risks?",
      replies: [
        { id: 1, kind: "reply", author: "bot:ops", body: "Added two.", created_at: "2026-12-11T11:00:00Z" },
        { id: 2, kind: "resolve", author: "bot:ops", body: "", created_at: "2026-12-11T11:01:00Z" },
      ],
      placement: { status: "anchored", version: V2, section: { id: "risks", text: "Risks" } },
    }),
  ];
}

type Server = { comments: Comment[]; posts: { path: string; body: Record<string, unknown> }[] };

async function mock(page: Page, lastAuthor = "bot:ops", canAsk = true): Promise<Server> {
  const srv: Server = { comments: fixtures(), posts: [] };
  await page.route("http://axe.test/**", async (route: Route) => {
    const req = route.request();
    const url = new URL(req.url());
    if (req.method() === "OPTIONS") return route.fulfill({ status: 204, headers: cors });
    const json = (body: unknown, status = 200) => route.fulfill({ status, json: body, headers: cors });
    const p = url.pathname;
    const path = url.searchParams.get("path") || "";
    if (p === "/api/session") return json({ read: true, expires_at: "2099-01-01T00:00:00Z" });
    if (p === "/api/docs/file") {
      const html = path.endsWith(".html");
      return json({ path, version: V2, kind: "doc", content: DOCS[path] ?? (html ? HTML : MD) });
    }
    if (p === "/api/docs/log")
      return json([
        { version: V2, at: "2026-12-11T09:00:00Z", author: lastAuthor, message: "second" },
        { version: V1, at: "2026-12-10T09:00:00Z", author: "owner", message: "first" },
      ]);
    if (p === "/api/docs") return json([{ path, size: MD.length, version: V2, updated_at: "2026-12-11T09:00:00Z" }]);
    if (p === "/api/docs/attachments") return json([]);
    if (p === "/api/bots") return json([{ name: "ops" }, { name: "writer" }]);
    if (p === "/api/docs/comments" && req.method() === "GET")
      return json({ path, version: V2, can_ask: canAsk, comments: srv.comments.filter((c) => c.path === path) });
    if (req.method() === "POST" && p.startsWith("/api/docs/comments")) {
      const body = req.postDataJSON() as Record<string, unknown>;
      srv.posts.push({ path: p, body });
      if (p === "/api/docs/comments") {
        const c = base({
          id: srv.comments.length + 10,
          path: body.path as string,
          version: V2,
          kind: body.kind as string,
          anchor: body.anchor as object,
          body: body.body as string,
          placement: { status: "anchored", version: V2, section: (body.anchor as { section?: unknown }).section },
        });
        srv.comments.push(c);
        return json(c, 201);
      }
      if (p === "/api/docs/comments/ask") {
        // Like the server: the threads a person spoke last on, each with
        // its thread, what the bot has not answered marked NEW.
        const waiting = srv.comments.filter((c) => {
          if (c.state === "resolved") return false;
          const rs = c.replies as { author: string }[];
          const last = rs.map((r) => r.author.startsWith("bot:")).lastIndexOf(true);
          return last < 0 || rs.slice(last + 1).length > 0;
        });
        const note = waiting
          .map((c) => {
            const rs = c.replies as { kind: string; author: string; body: string }[];
            const last = rs.map((r) => r.author.startsWith("bot:")).lastIndexOf(true);
            return [`#${c.id}: ${c.body}`, ...rs.map((r, i) => `  ${i > last ? "NEW " : ""}${r.author} ${r.kind}: ${r.body}`)].join("\n");
          })
          .join("\n\n");
        return json({ bot: (body.bot as string) || "ops", wake: 9, comments: [1, 2, 3, 4], note }, 201);
      }
      const m = p.match(/^\/api\/docs\/comments\/(\d+)\/(reply|resolve|reopen)$/);
      const c = m && srv.comments.find((x) => x.id === Number(m[1]));
      if (c && m) {
        // A person's reply to a resolved comment reopens it.
        if (m[2] === "reply" && c.state === "resolved") {
          c.state = "open";
          c.replies = [...c.replies, { id: 98, kind: "reopen", author: "owner", body: "", created_at: "2026-12-12T00:00:00Z" }];
        }
        if (m[2] === "resolve") c.state = "resolved";
        if (m[2] === "reopen") c.state = "open";
        c.replies = [...c.replies, { id: 99, kind: m[2], author: "owner", body: body.body || body.note || "", created_at: "2026-12-12T00:00:00Z" }];
        return json(c);
      }
    }
    return json({ error: "not found" }, 404);
  });
  return srv;
}

const open = (page: Page, path = "notes/plan.md") => page.goto(`/d/${path}?server=http://axe.test`);

test("a non-owner can read threads without a hand-off control", async ({ page }) => {
  await mock(page, "bot:ops", false);
  await open(page);
  await expect(page.getByRole("tab", { name: "Open 4" })).toBeVisible();
  await expect(page.getByRole("button", { name: /^Ask bot to handle/ })).toHaveCount(0);
});

test("the rail lists comments by state, with where each is in this version", async ({ page }) => {
  await mock(page);
  await page.setViewportSize({ width: 1440, height: 900 });
  await open(page);
  const rail = page.getByRole("region", { name: "Comments" });
  const tabs = rail.getByRole("tablist", { name: "Comment states" });
  await expect(tabs.getByRole("tab")).toHaveText(["Open 4", "Resolved 1", "All 5"]);
  const cards = rail.locator("[data-comment-id]");
  await expect(cards).toHaveCount(4);
  // A moved quote shows where it is now.
  await expect(cards.nth(0)).toContainText("Line · Risks");
  await expect(cards.nth(0)).toContainText("first cut on Monday");
  await expect(cards.nth(0)).toContainText("Why Monday?");
  // An edited quote sits on its section, with the old version linked.
  await expect(cards.nth(1)).toContainText("Original text changed");
  await expect(cards.nth(1).getByRole("link", { name: "version 11111111" })).toHaveAttribute(
    "href",
    `/d/notes/plan.md?server=http%3A%2F%2Faxe.test&version=${V1}&comment=2`,
  );
  // A stale comment opens the version it was left on.
  await expect(cards.nth(2)).toContainText("Outdated");
  await expect(cards.nth(2).getByRole("link", { name: "Section · Old section" })).toHaveAttribute(
    "href",
    new RegExp(`version=${V1}&comment=3$`),
  );
  await expect(cards.nth(3)).toContainText("General");
  await tabs.getByRole("tab", { name: "Resolved 1" }).click();
  await expect(cards).toHaveCount(1);
  await expect(cards.first()).toContainText("bot:ops resolved");
  await expect(cards.first()).toContainText("Added two.");
  await expect(cards.first().getByRole("button", { name: "Reopen" })).toBeVisible();
  // Beside the doc, in the right rail.
  const article = (await page.locator("article").boundingBox())!;
  expect((await rail.boundingBox())!.x).toBeGreaterThan(article.x + article.width);
});

test("a quote is marked in the doc and a count sits beside its block", async ({ page }) => {
  await mock(page);
  await page.setViewportSize({ width: 1440, height: 900 });
  await open(page);
  const para = page.locator("article p", { hasText: "We ship the first cut" });
  await expect(para).toBeVisible();
  // One count beside the quote's block, one beside the Plan heading (the
  // changed comment); none for the stale or general ones.
  const markers = page.getByRole("button", { name: /^\d+ comments?$/ });
  await expect(markers).toHaveCount(2);
  const m = page.getByRole("button", { name: "1 comment" }).first();
  const [pb, mb] = [(await para.boundingBox())!, (await m.boundingBox())!];
  expect(Math.abs(mb.y - pb.y)).toBeLessThan(4);
  expect(mb.x).toBeGreaterThanOrEqual(pb.x + pb.width - 1);
  // The quote is highlighted (CSS highlight over the text).
  const highlighted = await page.evaluate(() => {
    const h = (CSS as unknown as { highlights?: Map<string, Set<Range>> }).highlights?.get("axe-comment");
    return h ? Array.from(h).map((r) => r.toString()) : null;
  });
  expect(highlighted).toEqual(["first cut on Monday"]);
  // Pressing the count selects the comment in the rail.
  await m.click();
  await expect(page.locator("[data-comment-id='1']")).toHaveClass(/selected/);
  await page.screenshot({ path: test.info().outputPath("doc-comments.png") });
});

test("hover a line or heading, or select text, to comment; the box is just a text box", async ({ page }) => {
  const srv = await mock(page);
  await page.setViewportSize({ width: 1440, height: 900 });
  await open(page);
  const para = page.locator("article p", { hasText: "Then we test it twice" });
  await para.hover();
  const add = page.getByRole("button", { name: "Comment on this line" });
  await expect(add).toBeVisible();
  await add.click();
  const box = page.getByRole("form", { name: "Comment on this line" });
  await expect(box).toContainText("Then we test it twice before the release.");
  // No categories: a text box and send.
  await expect(box.getByRole("button")).toHaveText(["Cancel", "Comment"]);
  await box.getByRole("textbox").fill("Twice is a lot.");
  await box.getByRole("button", { name: "Comment" }).click();
  await expect(box).toHaveCount(0);
  const line = srv.posts.find((p) => p.path === "/api/docs/comments")!.body;
  expect(line).toMatchObject({
    path: "notes/plan.md",
    version: V2,
    kind: "line",
    body: "Twice is a lot.",
    anchor: { quote: "Then we test it twice before the release.", section: { id: "plan", text: "Plan" } },
  });
  await expect(page.locator("[data-comment-id]")).toHaveCount(5);

  // A heading takes a section comment.
  await page.getByRole("heading", { name: "Risks" }).hover();
  await page.getByRole("button", { name: "Comment on this section" }).click();
  const sec = page.getByRole("form", { name: "Comment on this section" });
  await sec.getByRole("textbox").fill("Order by impact.");
  await sec.getByRole("textbox").press("Control+Enter");
  await expect(sec).toHaveCount(0);
  expect(srv.posts.at(-1)!.body).toMatchObject({ kind: "section", anchor: { section: { id: "risks", text: "Risks" } } });

  // A selection takes its quote with context.
  const target = page.locator("article p", { hasText: "A second paragraph" });
  const tb = (await target.boundingBox())!;
  await target.evaluate((p) => {
    const t = p.firstChild as Text;
    const r = document.createRange();
    r.setStart(t, t.data.indexOf("select from"));
    r.setEnd(t, t.data.indexOf("select from") + "select from".length);
    getSelection()!.removeAllRanges();
    getSelection()!.addRange(r);
  });
  await page.mouse.move(tb.x + 20, tb.y + 5);
  await page.mouse.up();
  await page.getByRole("button", { name: "Comment on the selection" }).click();
  const sel = page.getByRole("form", { name: "Comment on this line" });
  await expect(sel.locator("blockquote")).toHaveText("select from");
  await sel.getByRole("textbox").fill("Which words?");
  await sel.getByRole("button", { name: "Comment" }).click();
  expect(srv.posts.at(-1)!.body).toMatchObject({
    kind: "line",
    anchor: { quote: "select from", prefix: " the first cut on Monday. A second paragraph to ", suffix: ", with some words." },
  });

  // The general box at the end of the doc.
  const general = page.getByRole("region", { name: "Comment on this doc" });
  await general.getByRole("textbox").fill("Looks good overall.");
  await general.getByRole("button", { name: "Comment" }).click();
  expect(srv.posts.at(-1)!.body).toMatchObject({ kind: "general", body: "Looks good overall." });
});

test("Resolve, reply and ask the bot that last wrote the doc", async ({ page }) => {
  const srv = await mock(page);
  await page.setViewportSize({ width: 1440, height: 900 });
  await open(page);
  const card = page.locator("[data-comment-id='1']");
  await card.getByRole("button", { name: "Reply" }).click();
  await card.getByRole("textbox").fill("Because of the train.");
  await card.getByRole("button", { name: "Reply" }).click();
  await expect(card).toContainText("Because of the train.");
  await card.getByRole("button", { name: "Resolve" }).click();
  await expect(page.locator("[data-comment-id='1']")).toHaveCount(0);
  expect(srv.posts.map((p) => p.path)).toEqual(["/api/docs/comments/1/reply", "/api/docs/comments/1/resolve"]);
  const ask = page.getByRole("button", { name: "Ask bot to handle (3)" });
  await expect(ask).toBeVisible();
  await ask.click();
  await expect(page.getByRole("status")).toHaveText("Asked ops to handle 4.");
  expect(srv.posts.at(-1)).toEqual({ path: "/api/docs/comments/ask", body: { path: "notes/plan.md" } });
});

test("a doc a person wrote last asks which bot", async ({ page }) => {
  const srv = await mock(page, "owner");
  await page.setViewportSize({ width: 1440, height: 900 });
  await open(page);
  await page.getByRole("button", { name: "Ask bot to handle (4)" }).click();
  await page.getByRole("combobox", { name: "Bot to ask" }).click();
  await page.getByRole("option", { name: "writer" }).click();
  await page.getByRole("button", { name: "Ask", exact: true }).click();
  await expect(page.getByRole("status")).toHaveText("Asked writer to handle 4.");
  expect(srv.posts.at(-1)!.body).toEqual({ path: "notes/plan.md", bot: "writer" });
});

test("on a phone the rail stacks below the doc, in both themes", async ({ page }) => {
  await mock(page);
  await page.setViewportSize({ width: 390, height: 844 });
  await open(page);
  const rail = page.getByRole("region", { name: "Comments" });
  await expect(rail.locator("[data-comment-id]")).toHaveCount(4);
  const general = (await page.getByRole("region", { name: "Comment on this doc" }).boundingBox())!;
  const last = (await page.locator("article p", { hasText: "A second paragraph" }).boundingBox())!;
  const r = (await rail.boundingBox())!;
  expect(r.y).toBeGreaterThan(last.y + last.height);
  expect(r.y).toBeGreaterThan(general.y);
  const sizes = await page.evaluate(() => ({ sw: document.scrollingElement!.scrollWidth, w: innerWidth }));
  expect(sizes.sw).toBeLessThanOrEqual(sizes.w);
  await page.screenshot({ path: test.info().outputPath("doc-comments-phone-dark.png"), fullPage: true });
  await page.getByRole("button", { name: "Light theme" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  await page.screenshot({ path: test.info().outputPath("doc-comments-phone-light.png"), fullPage: true });
});

test("an HTML doc takes comments inside its sandboxed frame", async ({ page }) => {
  const srv = await mock(page);
  srv.comments = [
    base({
      id: 7,
      path: "research/r.html",
      anchor: { quote: "catalog by Q3", section: { id: "goals", text: "Goals" } },
      body: "Q3 is tight",
      placement: { status: "anchored", version: V2, section: { id: "goals", text: "Goals" } },
    }),
  ];
  await page.setViewportSize({ width: 1440, height: 900 });
  await open(page, "research/r.html");
  const frameEl = page.locator("iframe[title='Rendered research/r.html']");
  await expect(frameEl).toBeVisible();
  expect(await frameEl.getAttribute("sandbox")).not.toContain("allow-same-origin");
  const frame = page.frameLocator("iframe[title='Rendered research/r.html']");
  // The existing comment's count sits beside its paragraph in the frame.
  const marker = frame.getByRole("button", { name: "1 comment" });
  await expect(marker).toBeVisible();
  await marker.click();
  await expect(page.locator("[data-comment-id='7']")).toHaveClass(/selected/);
  // Hover a line in the frame, write the comment in its box.
  await frame.getByText("Who owns the imports?").hover();
  await frame.getByRole("button", { name: "Comment on this line" }).click();
  const box = frame.getByRole("group", { name: "Comment on this line" });
  await box.getByRole("textbox").fill("Ask platform.");
  await box.getByRole("button", { name: "Comment" }).click();
  await expect(box).toHaveCount(0);
  expect(srv.posts.at(-1)!.body).toMatchObject({
    path: "research/r.html",
    kind: "line",
    body: "Ask platform.",
    anchor: { quote: "Who owns the imports?", section: { id: "questions", text: "Questions" } },
  });
  await expect(page.locator("[data-comment-id]")).toHaveCount(2);
  // A heading in the frame takes a section comment.
  await frame.getByRole("heading", { name: "Goals" }).hover();
  await expect(frame.getByRole("button", { name: "Comment on this section" })).toBeVisible();
});

// The text of every table cell that a visible control (by its label) sits
// on, in the page or a frame: none, when the control is beside the table.
// Text a table's scroll box hides (scrolled out of it) does not count.
async function cellsUnder(ctx: Page | Frame, label: string): Promise<string[]> {
  return ctx.evaluate((name) => {
    const btns = Array.from(document.querySelectorAll("button")).filter(
      (b) => b.getAttribute("aria-label") === name && !b.hidden && b.getClientRects().length,
    );
    if (!btns.length) throw new Error(`no visible ${name}`);
    const hits: string[] = [];
    for (const btn of btns) {
      const b = btn.getBoundingClientRect();
      for (const cell of Array.from(document.querySelectorAll("td, th"))) {
        const r = document.createRange();
        r.selectNodeContents(cell);
        // What shows of the text: clipped by a scroll box it overflows.
        let clipL = -Infinity;
        let clipR = Infinity;
        for (let e = cell.parentElement; e; e = e.parentElement) {
          if (getComputedStyle(e).overflowX === "visible") continue;
          const c = e.getBoundingClientRect();
          clipL = Math.max(clipL, c.left);
          clipR = Math.min(clipR, c.right);
        }
        for (const t of Array.from(r.getClientRects())) {
          const left = Math.max(t.left, clipL);
          const right = Math.min(t.right, clipR);
          if (right <= left || !t.height) continue;
          if (left < b.right && b.left < right && t.top < b.bottom && b.top < t.bottom)
            hits.push((cell.textContent || "").trim());
        }
      }
    }
    return hits;
  }, label);
}

const tableComment = (path: string, quote: string) =>
  base({
    id: 8,
    path,
    anchor: { quote, section: { id: "sources", text: "Sources" } },
    body: "Which line?",
    placement: { status: "anchored", version: V2, section: { id: "sources", text: "Sources" } },
  });

for (const width of [1440, 390]) {
  test(`a table cell's bubble sits beside the table, not on the next cell (markdown, ${width}px)`, async ({ page }) => {
    const srv = await mock(page);
    srv.comments = [tableComment("notes/table.md", "catalog.py:12")];
    await page.setViewportSize({ width, height: 900 });
    await open(page, "notes/table.md");
    const cell = page.locator("article td", { hasText: "book_id" });
    await expect(cell).toBeVisible();
    // The count for the commented cell, beside the table at its row.
    const marker = page.getByRole("button", { name: "1 comment" });
    await expect(marker).toBeVisible();
    expect(await cellsUnder(page, "1 comment")).toEqual([]);
    const row = (await cell.locator("xpath=..").boundingBox())!;
    // The table's scroll box: its visible right edge.
    const scroll = (await page.locator("article table").locator("xpath=..").boundingBox())!;
    const mb = (await marker.boundingBox())!;
    expect(Math.abs(mb.y - row.y)).toBeLessThan(4);
    expect(mb.x).toBeGreaterThanOrEqual(scroll.x + scroll.width - 1);
    // Hovering a cell: its bubble is on no cell's text.
    for (const text of ["book_id", "catalog.py:12", "primary key from the reader", "Field"]) {
      await page.locator("article :is(td, th)", { hasText: text }).hover();
      await expect(page.getByRole("button", { name: "Comment on this cell" })).toBeVisible();
      expect(await cellsUnder(page, "Comment on this cell")).toEqual([]);
    }
    await page.screenshot({ path: test.info().outputPath(`table-md-${width}.png`) });
    // The bubble and the box still comment on the cell.
    await cell.hover();
    await page.getByRole("button", { name: "Comment on this cell" }).click();
    const box = page.getByRole("form", { name: "Comment on this cell" });
    await expect(box).toContainText("book_id");
    await box.getByRole("textbox").fill("Rename?");
    await box.getByRole("button", { name: "Comment" }).click();
    await expect(box).toHaveCount(0);
    expect(srv.posts.at(-1)!.body).toMatchObject({ kind: "line", anchor: { quote: "book_id" } });
    // So does a selection in a cell.
    await page.locator("article td", { hasText: "joined on" }).evaluate((td) => {
      const t = td.firstChild as Text;
      const r = document.createRange();
      r.setStart(t, t.data.indexOf("team"));
      r.setEnd(t, t.data.indexOf("team") + 4);
      getSelection()!.removeAllRanges();
      getSelection()!.addRange(r);
    });
    await page.locator("article td", { hasText: "joined on" }).hover();
    await page.mouse.up();
    await page.getByRole("button", { name: "Comment on the selection" }).click();
    await expect(page.getByRole("form", { name: "Comment on this line" }).locator("blockquote")).toHaveText("team");
  });

  test(`a table cell's bubble sits beside the table, not on the next cell (HTML frame, ${width}px)`, async ({ page }) => {
    const srv = await mock(page);
    srv.comments = [tableComment("research/table.html", "catalog.py:12")];
    await page.setViewportSize({ width, height: 900 });
    await open(page, "research/table.html");
    const frameEl = page.locator("iframe[title='Rendered research/table.html']");
    await expect(frameEl).toBeVisible();
    const frame = page.frameLocator("iframe[title='Rendered research/table.html']");
    const ctx = (await (await frameEl.elementHandle())!.contentFrame())!;
    await expect(frame.getByRole("button", { name: "1 comment" })).toBeVisible();
    expect(await cellsUnder(ctx, "1 comment")).toEqual([]);
    for (const text of ["book_id", "catalog.py:12", "10,500", "Field", "reader", "reader.py:7"]) {
      await frame.locator("td, th").filter({ hasText: new RegExp(`^${text.replace(/[.]/g, "\\.")}$`) }).hover();
      await expect(frame.getByRole("button", { name: "Comment on this cell" })).toBeVisible();
      expect(await cellsUnder(ctx, "Comment on this cell")).toEqual([]);
    }
    // The bubble and the box still comment on a cell; the box stays in the frame.
    await frame.locator("td", { hasText: "10,500" }).hover();
    await frame.getByRole("button", { name: "Comment on this cell" }).click();
    const box = frame.getByRole("group", { name: "Comment on this cell" });
    await expect(box).toBeVisible();
    const fb = (await frameEl.boundingBox())!;
    const bb = (await box.boundingBox())!;
    expect(bb.x + bb.width).toBeLessThanOrEqual(fb.x + fb.width);
    await box.getByRole("textbox").fill("Source?");
    await box.getByRole("button", { name: "Comment" }).click();
    await expect(box).toHaveCount(0);
    expect(srv.posts.at(-1)!.body).toMatchObject({ kind: "line", anchor: { quote: "10,500" } });
    await frame.locator("td", { hasText: "owners.py:12" }).hover();
    await page.screenshot({ path: test.info().outputPath(`table-html-${width}.png`) });
  });
}

// A markdown doc's table in the page, or an HTML doc's in its frame: where
// to find its controls, evaluate in it, its comment box and the attribute
// that marks a highlighted cell.
async function tableDoc(page: Page, path: string) {
  if (!path.endsWith(".html"))
    return {
      doc: page as Page | FrameLocator,
      ctx: page as Page | Frame,
      rows: "article tr",
      box: (name: string) => page.getByRole("form", { name }),
      mark: "data-comment-cell",
    };
  const frameEl = page.locator(`iframe[title='Rendered ${path}']`);
  await expect(frameEl).toBeVisible();
  const frame = page.frameLocator(`iframe[title='Rendered ${path}']`);
  return {
    doc: frame as Page | FrameLocator,
    ctx: (await (await frameEl.elementHandle())!.contentFrame())! as Page | Frame,
    rows: "tr",
    box: (name: string) => frame.getByRole("group", { name }),
    mark: "data-axe-cell",
  };
}

const cellComment = (id: number, path: string, quote: string) => ({ ...tableComment(path, quote), id, body: `On ${quote}` });

for (const path of ["notes/repeated.md", "research/repeated.html"]) {
  DOCS[path] = path.endsWith("html")
    ? HTML_TABLE.replace("book_id", "book_code").replace("reader</td>", "book_code</td>")
    : MD_TABLE.replace("book_id", "book_code") + "\n## Plain\n\n| Key | Value |\n| --- | --- |\n| book_code | reader.py:7 |\n";
  test(`a repeated value stays in the second table after posting and reload (${path})`, async ({ page }) => {
    const server = await mock(page);
    server.comments = [];
    await open(page, path);
    const table = await tableDoc(page, path);
    const cells = table.doc.locator("td", { hasText: "book_code" });
    await cells.nth(1).hover();
    await table.doc.getByRole("button", { name: "Comment on this cell" }).click();
    const box = table.box("Comment on this cell");
    await box.getByRole("textbox").fill("Keep this key");
    await box.getByRole("button", { name: "Comment" }).click();
    await expect(page.locator("[data-comment-id='10']")).toBeInViewport();
    await page.mouse.move(0, 0);
    await expect(cells.nth(1)).toHaveAttribute(table.mark, "");
    await expect(cells.first()).not.toHaveAttribute(table.mark, "");
    expect(server.posts[0].body.anchor).toMatchObject({ quote: "book_code", prefix: expect.stringContaining("Plain"), suffix: expect.stringContaining("reader.py:7") });
    await page.reload();
    await table.doc.getByRole("button", { name: "1 comment", exact: true }).click();
    await expect(cells.nth(1)).toHaveAttribute(table.mark, "");
    await expect(cells.first()).not.toHaveAttribute(table.mark, "");
  });
}

for (const width of [1440, 390]) {
  for (const path of ["notes/table.md", "research/table.html"]) {
    test(`the gutter bubble comments on the hovered cell, not its row (${path}, ${width}px)`, async ({ page }) => {
      const srv = await mock(page);
      srv.comments = [];
      await page.setViewportSize({ width, height: 900 });
      await open(page, path);
      const t = await tableDoc(page, path);
      const row = t.doc.locator(t.rows, { hasText: "book_id" });
      const [first, second, third] = [0, 1, 2].map((i) => row.locator("td").nth(i));
      const lit = t.doc.locator(`[${t.mark}]`);
      // Hovering the row's second cell highlights it (an outline, in both
      // themes) and the gutter bubble is for it.
      await second.hover();
      const add = t.doc.getByRole("button", { name: "Comment on this cell" });
      await expect(add).toBeVisible();
      await expect(second).toHaveAttribute(t.mark, "");
      await expect(lit).toHaveCount(1);
      expect(await second.evaluate((e) => getComputedStyle(e).outlineStyle)).toBe("solid");
      expect(await cellsUnder(t.ctx, "Comment on this cell")).toEqual([]);
      if (width === 1440) await page.screenshot({ path: test.info().outputPath(`cell-hover-${path.split(".")[1]}.png`) });
      // Another cell of the row takes the bubble.
      await first.hover();
      await expect(first).toHaveAttribute(t.mark, "");
      await expect(lit).toHaveCount(1);
      // Heading right to the bubble crosses the third cell: the bubble stays
      // on the second.
      await second.hover();
      await expect(second).toHaveAttribute(t.mark, "");
      const ab = (await add.boundingBox())!;
      await page.mouse.move(ab.x + ab.width / 2, ab.y + ab.height / 2, { steps: 12 });
      await expect(second).toHaveAttribute(t.mark, "");
      await expect(third).not.toHaveAttribute(t.mark, "");
      await add.click();
      // The box is the cell's, and the cell stays highlighted while it is open.
      const box = t.box("Comment on this cell");
      await expect(box.locator("blockquote")).toHaveText("catalog.py:12");
      await expect(second).toHaveAttribute(t.mark, "");
      await box.getByRole("textbox").fill("Which reader?");
      await box.getByRole("button", { name: "Comment" }).click();
      await expect(box).toHaveCount(0);
      // Stored on the cell's own text, not the row's.
      const posted = srv.posts.at(-1)!.body as { kind: string; anchor: { quote: string } };
      expect(posted).toMatchObject({ kind: "line", anchor: { quote: "catalog.py:12" } });
      expect(posted.anchor.quote).not.toContain("book_id");
      // Its count sits in the gutter at the row, on no cell's text.
      await expect(t.doc.getByRole("button", { name: "1 comment" })).toBeVisible();
      expect(await cellsUnder(t.ctx, "1 comment")).toEqual([]);
    });

    test(`a row's count adds up its cells' comments and highlights each (${path}, ${width}px)`, async ({ page }) => {
      const srv = await mock(page);
      srv.comments = [
        cellComment(8, path, "book_id"),
        cellComment(9, path, "catalog.py:12"),
        cellComment(10, path, "owners.py:12"),
      ];
      await page.setViewportSize({ width, height: 900 });
      await open(page, path);
      const t = await tableDoc(page, path);
      const row = t.doc.locator(t.rows, { hasText: "book_id" });
      const cell = (text: string) => t.doc.locator(t.rows).locator("td", { hasText: text });
      const lit = t.doc.locator(`[${t.mark}]`);
      // One count per row: 2 for the first, 1 for the second.
      const marker = t.doc.getByRole("button", { name: "2 comments" });
      await expect(marker).toBeVisible();
      await expect(t.doc.getByRole("button", { name: /^\d+ comments?$/ })).toHaveCount(2);
      expect(await cellsUnder(t.ctx, "2 comments")).toEqual([]);
      expect(await cellsUnder(t.ctx, "1 comment")).toEqual([]);
      const rb = (await row.boundingBox())!;
      expect(Math.abs((await marker.boundingBox())!.y - rb.y)).toBeLessThan(4);
      // Pressing it selects both in the rail, each with its own quote, and
      // highlights both cells.
      await marker.click();
      const card = (id: number) => page.locator(`[data-comment-id='${id}']`);
      await expect(card(8)).toHaveClass(/selected/);
      await expect(card(9)).toHaveClass(/selected/);
      await expect(card(10)).not.toHaveClass(/selected/);
      await expect(card(8).locator("blockquote")).toHaveText("book_id");
      await expect(card(9).locator("blockquote")).toHaveText("catalog.py:12");
      await expect(cell("book_id")).toHaveAttribute(t.mark, "");
      await expect(cell("catalog.py:12")).toHaveAttribute(t.mark, "");
      await expect(lit).toHaveCount(2);
      if (width === 1440) await page.screenshot({ path: test.info().outputPath(`row-count-${path.split(".")[1]}.png`) });
      // Hovering a comment in the rail highlights its cell.
      await card(10).hover();
      await expect(cell("owners.py:12")).toHaveAttribute(t.mark, "");
      await expect(lit).toHaveCount(3);
      await page.getByRole("heading", { name: "Comments", exact: true }).hover();
      await expect(cell("owners.py:12")).not.toHaveAttribute(t.mark, "");
      await expect(lit).toHaveCount(2);
    });
  }
}

// Long docs: a comment box opened deep in the doc opens in place; the page
// (and an HTML doc's frame) keeps its scroll position.
const filler = (i: number) =>
  `Paragraph ${i} of the long doc, with enough words to wrap onto a second line at phone width.`;
const MD_LONG = [
  "# Long",
  "",
  ...Array.from({ length: 40 }, (_, i) => [i % 10 === 0 ? `## Part ${i / 10 + 1}` : "", filler(i), ""]).flat(),
  "| Field | Source |",
  "| --- | --- |",
  "| deep_id | deep.py:1 |",
  "",
  "The deep paragraph to comment on, far below the top.",
  "",
  ...Array.from({ length: 20 }, (_, i) => [filler(40 + i), ""]).flat(),
].join("\n");
const HTML_LONG =
  "<!doctype html><html><body><h1>Long</h1>" +
  Array.from({ length: 40 }, (_, i) => `${i % 10 === 0 ? `<h2>Part ${i / 10 + 1}</h2>` : ""}<p>${filler(i)}</p>`).join("") +
  "<table><tr><th>Field</th><th>Source</th></tr><tr><td>deep_id</td><td>deep.py:1</td></tr></table>" +
  "<p>The deep paragraph to comment on, far below the top.</p>" +
  Array.from({ length: 20 }, (_, i) => `<p>${filler(40 + i)}</p>`).join("") +
  "</body></html>";
DOCS["notes/long.md"] = MD_LONG;
DOCS["research/long.html"] = HTML_LONG;

for (const width of [1440, 390]) {
  for (const path of ["notes/long.md", "research/long.html"]) {
    test(`opening a comment box keeps the scroll position (${path}, ${width}px)`, async ({ page }) => {
      const srv = await mock(page);
      srv.comments = [
        base({
          id: 30,
          path,
          anchor: { quote: "The deep paragraph to comment on", section: { id: "part-4", text: "Part 4" } },
          body: "Deep thought",
          placement: { status: "anchored", version: V2 },
        }),
      ];
      await page.setViewportSize({ width, height: 800 });
      await open(page, path);
      const html = path.endsWith(".html");
      const t = await tableDoc(page, path);
      const deep = t.doc.locator(html ? "p" : "article p", { hasText: "The deep paragraph to comment on" });
      await expect(deep).toBeVisible();
      await expect(t.doc.getByRole("button", { name: "1 comment" })).toBeVisible();
      // Bring the deep paragraph to the middle of the window (and of the
      // frame for an HTML doc: the frame scrolls itself).
      if (html) {
        await page.locator(`iframe[title='Rendered ${path}']`).evaluate((f) => f.scrollIntoView({ block: "start" }));
        await deep.evaluate((p) => p.scrollIntoView({ block: "center" }));
      } else await deep.evaluate((p) => p.scrollIntoView({ block: "center" }));
      const scroll = async () => ({
        page: await page.evaluate(() => Math.round(scrollY)),
        frame: html ? await t.ctx.evaluate(() => Math.round(scrollY)) : 0,
      });
      const before = await scroll();
      expect(before.page + before.frame).toBeGreaterThan(400);
      const expectInPlace = async (box: ReturnType<typeof t.box>) => {
        await expect(box.getByRole("textbox")).toBeFocused();
        // Give a late scroll (a focus, a resize) its chance.
        await page.waitForTimeout(250);
        expect(await scroll()).toEqual(before);
        await expect(box).toBeInViewport();
      };
      const cancel = async (box: ReturnType<typeof t.box>) => {
        await box.getByRole("button", { name: "Cancel" }).click();
        await expect(box).toHaveCount(0);
      };

      // The block bubble.
      await deep.hover();
      await t.doc.getByRole("button", { name: "Comment on this line" }).click();
      await expectInPlace(t.box("Comment on this line"));
      await cancel(t.box("Comment on this line"));

      // The table cell's gutter bubble.
      const cell = t.doc.locator(t.rows).locator("td", { hasText: "deep.py:1" });
      await cell.hover();
      await t.doc.getByRole("button", { name: "Comment on this cell" }).click();
      await expectInPlace(t.box("Comment on this cell"));
      await cancel(t.box("Comment on this cell"));

      // A selection.
      await deep.evaluate((p) => {
        const node = p.firstChild as Text;
        const r = document.createRange();
        r.setStart(node, node.data.indexOf("comment on"));
        r.setEnd(node, node.data.indexOf("comment on") + "comment on".length);
        getSelection()!.removeAllRanges();
        getSelection()!.addRange(r);
      });
      const db = (await deep.boundingBox())!;
      await page.mouse.move(db.x + 10, db.y + 4);
      await page.mouse.up();
      await t.doc.getByRole("button", { name: "Comment on the selection" }).click();
      await expectInPlace(t.box("Comment on this line"));
      await cancel(t.box("Comment on this line"));

      // A reply in the rail, its card brought into view first.
      const card = page.locator("[data-comment-id='30']");
      await card.evaluate((el) => el.scrollIntoView({ block: "center" }));
      const railBefore = await scroll();
      await card.getByRole("button", { name: "Reply" }).click();
      const reply = card.getByRole("form", { name: "Reply to comment 30" });
      await expect(reply.getByRole("textbox")).toBeFocused();
      await page.waitForTimeout(250);
      expect(await scroll()).toEqual(railBefore);
      await expect(reply).toBeInViewport();
    });
  }
}

// Comments across versions: a synthetic server with a doc's versions that
// places each comment like the real one (its quote found: anchored, else
// outdated), in the version asked for and, for an older one, in the latest.
const VA = "a".repeat(40);
const VB = "b".repeat(40);
const KEPT = "The paragraph the comment is on, kept or removed in the next version.";
const verDoc = (keep: boolean, extra: string) =>
  [
    "# Versions",
    "",
    "## Intro",
    "",
    extra,
    "",
    ...Array.from({ length: 30 }, (_, i) => [filler(i), ""]).flat(),
    "## Detail",
    "",
    keep ? KEPT : "Something else entirely now.",
    "",
    ...Array.from({ length: 10 }, (_, i) => [filler(30 + i), ""]).flat(),
  ].join("\n");

async function versionedMock(page: Page, keep: boolean) {
  const v1 = verDoc(true, "The first version.");
  const versions: { version: string; content: string }[] = [{ version: VA, content: v1 }];
  const comments: Comment[] = [];
  const posts: { path: string; body: Record<string, unknown> }[] = [];
  const contentOf = (v: string) => versions.find((x) => x.version === v)!.content;
  const latest = () => versions[0].version;
  const placeIn = (c: Comment, v: string) => {
    const q = (c.anchor as { quote?: string }).quote || "";
    return { status: contentOf(v).includes(q) ? "anchored" : "stale", version: v };
  };
  await page.route("http://axe.test/**", async (route: Route) => {
    const req = route.request();
    const url = new URL(req.url());
    if (req.method() === "OPTIONS") return route.fulfill({ status: 204, headers: cors });
    const json = (body: unknown, status = 200) => route.fulfill({ status, json: body, headers: cors });
    const p = url.pathname;
    const path = url.searchParams.get("path") || "";
    const asked = url.searchParams.get("version") || latest();
    if (p === "/api/session") return json({ read: true, expires_at: "2099-01-01T00:00:00Z" });
    if (p === "/api/docs/file") return json({ path, version: asked, kind: "doc", content: contentOf(asked) });
    if (p === "/api/docs/log")
      return json(
        versions.map((v, i) => ({ version: v.version, at: `2026-12-1${3 - i}T09:00:00Z`, author: "bot:ops", message: "v" })),
      );
    if (p === "/api/docs") return json([{ path, size: 1, version: latest(), updated_at: "2026-12-13T09:00:00Z" }]);
    if (p === "/api/docs/attachments") return json([]);
    if (p === "/api/docs/comments" && req.method() === "GET") {
      const old = asked !== latest();
      return json({
        path,
        version: asked,
        latest: old ? latest() : null,
        can_ask: true,
        comments: comments.map((c) => ({
          ...c,
          placement: placeIn(c, asked),
          ...(old ? { latest: placeIn(c, latest()) } : {}),
        })),
      });
    }
    if (p === "/api/docs/comments" && req.method() === "POST") {
      const body = req.postDataJSON() as Record<string, unknown>;
      posts.push({ path: p, body });
      const c = base({
        id: 40 + comments.length,
        path,
        version: body.version as string,
        kind: body.kind as string,
        anchor: body.anchor as object,
        body: body.body as string,
      });
      c.path = body.path as string;
      comments.push(c);
      return json(c, 201);
    }
    return json({ error: "not found" }, 404);
  });
  return {
    comments,
    posts,
    publish: () => versions.unshift({ version: VB, content: verDoc(keep, "A new first paragraph moves everything down.") }),
  };
}

const at = (page: Page, version?: string, comment?: number) => {
  const q = new URLSearchParams({ server: "http://axe.test" });
  if (version) q.set("version", version);
  if (comment) q.set("comment", String(comment));
  return page.goto(`/d/notes/ver.md?${q}`);
};

for (const keep of [true, false]) {
  test(`a comment on v1 follows the doc to v2 (paragraph ${keep ? "kept" : "removed"})`, async ({ page }) => {
    const srv = await versionedMock(page, keep);
    await page.setViewportSize({ width: 1440, height: 800 });
    // Comment on v1, the only version.
    await at(page);
    const para = page.locator("article p", { hasText: KEPT });
    await para.scrollIntoViewIfNeeded();
    await para.hover();
    await page.getByRole("button", { name: "Comment on this line" }).click();
    const box = page.getByRole("form", { name: "Comment on this line" });
    await box.getByRole("textbox").fill("Is this still true?");
    await box.getByRole("button", { name: "Comment" }).click();
    await expect(box).toHaveCount(0);
    expect(srv.posts[0].body).toMatchObject({ version: VA, anchor: { quote: KEPT } });
    const id = srv.comments[0].id;

    // v2 is published; the latest page shows the v1 comment.
    srv.publish();
    await at(page);
    await expect(page.locator("article p", { hasText: "A new first paragraph" })).toBeVisible();
    const card = page.locator(`[data-comment-id='${id}']`);
    await expect(card).toContainText("Is this still true?");
    await expect(card.locator("blockquote")).toHaveText(KEPT);
    if (keep) {
      // Anchored on v2: its count beside the paragraph, its quote marked.
      await expect(card).not.toContainText("Outdated");
      await expect(page.getByRole("button", { name: "1 comment" })).toBeVisible();
      const marker = (await page.getByRole("button", { name: "1 comment" }).boundingBox())!;
      expect(Math.abs(marker.y - (await para.boundingBox())!.y)).toBeLessThan(4);
    } else {
      // Outdated on v2: no count, and a link to v1 scrolled to it.
      await expect(card).toContainText("Outdated");
      await expect(card).toContainText("not in this version");
      await expect(page.getByRole("button", { name: /^\d+ comments?$/ })).toHaveCount(0);
      const link = card.getByRole("link", { name: `version ${VA.slice(0, 8)}` });
      await expect(link).toHaveAttribute("href", new RegExp(`version=${VA}&comment=${id}$`));
      await link.click();
      await expect(page).toHaveURL(new RegExp(`version=${VA}&comment=${id}$`));
      await expect(page.getByRole("note", { name: "Older version" })).toBeVisible();
      await expect(para).toBeInViewport();
      await expect(page.locator(`[data-comment-id='${id}']`)).toHaveClass(/selected/);
    }

    // From the v1 page, the comment links to the latest version (or says
    // it is outdated there).
    await at(page, VA);
    await expect(page.getByRole("note", { name: "Older version" })).toBeVisible();
    const old = page.locator(`[data-comment-id='${id}']`);
    if (keep) {
      const latest = old.getByRole("link", { name: "Show in the latest version" });
      await expect(latest).toHaveAttribute("href", `/d/notes/ver.md?server=http%3A%2F%2Faxe.test&comment=${id}`);
      await latest.click();
      await expect(page).toHaveURL(new RegExp(`comment=${id}$`));
      await expect(page.getByRole("note", { name: "Older version" })).toHaveCount(0);
      await expect(page.locator("article p", { hasText: "A new first paragraph" })).toBeAttached();
      await expect(para).toBeInViewport();
      await expect(page.locator(`[data-comment-id='${id}']`)).toHaveClass(/selected/);
    } else {
      await expect(old).toContainText("Outdated in the latest version");
      await expect(old.getByRole("link", { name: /latest/ })).toHaveCount(0);
    }
  });
}

test("a reply on a thread the bot handled enables Ask bot, and the hand-off carries it", async ({ page }) => {
  const srv = await mock(page);
  // Comment 5: the bot answered and resolved it. Comment 6: the bot
  // answered, still open.
  srv.comments = [
    srv.comments[4],
    base({
      id: 6,
      kind: "section",
      anchor: { section: { id: "plan", text: "Plan" } },
      body: "Who tests?",
      replies: [{ id: 3, kind: "reply", author: "bot:ops", body: "QA does.", created_at: "2026-12-11T11:00:00Z" }],
      placement: { status: "anchored", version: V2, section: { id: "plan", text: "Plan" } },
    }),
  ];
  await page.setViewportSize({ width: 1440, height: 900 });
  await open(page);
  // Nothing waits for the bot: both have its answer.
  const ask = page.getByRole("button", { name: /^Ask bot to handle/ });
  await expect(ask).toHaveText("Ask bot to handle (0)");
  await expect(ask).toBeDisabled();
  // A reply on the open thread the bot answered.
  const open6 = page.locator("[data-comment-id='6']");
  await open6.getByRole("button", { name: "Reply" }).click();
  await open6.getByRole("textbox").fill("Which QA team?");
  await open6.getByRole("button", { name: "Reply" }).click();
  await expect(open6).toContainText("Which QA team?");
  await expect(ask).toHaveText("Ask bot to handle (1)");
  await expect(ask).toBeEnabled();
  // A reply on the thread the bot resolved reopens it.
  const rail = page.getByRole("region", { name: "Comments" });
  await rail.getByRole("tab", { name: "Resolved 1" }).click();
  const done5 = page.locator("[data-comment-id='5']");
  await done5.getByRole("button", { name: "Reply" }).click();
  await done5.getByRole("textbox").fill("Two is not enough.");
  await done5.getByRole("button", { name: "Reply" }).click();
  await expect(ask).toHaveText("Ask bot to handle (2)");
  await rail.getByRole("tab", { name: "Open 2" }).click();
  await expect(page.locator("[data-comment-id='5']")).toContainText("owner reopened");
  await expect(page.locator("[data-comment-id='5']").getByRole("button", { name: "Resolve" })).toBeVisible();
  // The hand-off names both, with the new replies in their threads.
  await ask.click();
  await expect(page.getByRole("status")).toHaveText(/^Asked ops/);
  expect(srv.posts.map((p) => p.path)).toEqual([
    "/api/docs/comments/6/reply",
    "/api/docs/comments/5/reply",
    "/api/docs/comments/ask",
  ]);
  await page.getByText("What the bot was sent").click();
  const sent = page.locator("details pre");
  await expect(sent).toContainText("#6: Who tests?");
  await expect(sent).toContainText("bot:ops reply: QA does.");
  await expect(sent).toContainText("NEW owner reply: Which QA team?");
  await expect(sent).toContainText("NEW owner reply: Two is not enough.");
});
