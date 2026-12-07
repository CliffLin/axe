import { test, expect, type Page } from "@playwright/test";
import { choose, mockDesk } from "./fixtures";

const tally = (
  interactions: number,
  kinds: Record<string, number>,
  asks: number,
  ratings: Record<string, number>,
) => ({ interactions, kinds, asks, ratings });
const stats = {
  since: 1793404800,
  until: 1794009600,
  total: tally(
    40,
    { message: 30, voice: 4, press: 5, approval: 1 },
    10,
    { needed: 3, avoidable: 1, unrated: 6 },
  ),
  bots: {
    "axe-os": tally(25, { message: 20, press: 5 }, 6, { needed: 2, unrated: 4 }),
    "tn-cos": tally(15, { message: 10, voice: 4, approval: 1 }, 3, { needed: 1, avoidable: 1, unrated: 1 }),
    "no bot": tally(0, {}, 1, { unrated: 1 }),
  },
  needed_share: 0.75,
  series: {
    step_days: 1,
    buckets: Array.from({ length: 7 }, (_, i) => {
      const start = 1793404800 + i * 86400;
      return {
        start,
        end: start + 86400,
        ...(i === 3
          ? tally(0, {}, 0, {})
          : tally(i < 4 ? 6 : 8, { message: 5, press: 1 }, 1, { unrated: 1 })),
        bots: i === 3 ? {} : { "axe-os": 4, "tn-cos": 2 },
      };
    }),
  },
  goals: [{ name: "rake-funbet", project: "rake", spent: 6, week: 10 }],
  bot_options: ["axe-os", "no bot", "tn-cos"],
};

async function mockAttention(page: Page, body: object = stats) {
  const requests: string[] = [];
  await mockDesk(page);
  await page.route("http://axe.test/api/stats/attention*", async (route) => {
    requests.push(route.request().url());
    await route.fulfill({ json: body });
  });
  return requests;
}

test("shows owner attention from one request, with no actions or commands", async ({ page }) => {
  const requests = await mockAttention(page);
  await page.goto("/?server=http://axe.test&view=attention");
  await expect(page).toHaveURL(/\/attention\?/);
  await expect(page.getByRole("heading", { name: "Attention", exact: true })).toBeVisible();
  const figures = page.getByRole("region", { name: "Key figures" });
  await expect(figures).toContainText("40");
  await expect(figures).toContainText("Asks raised");
  await expect(figures).toContainText("75%");
  await expect(figures).toContainText("4 of 10 asks rated");
  await expect(figures).toContainText("4.0");
  const over = page.getByRole("region", { name: "Over time" });
  for (const name of ["Your interactions by bot", "Your interactions by kind", "Asks by rating"])
    await expect(over.getByRole("figure", { name, exact: true })).toBeVisible();
  // Kinds that never happened stay out of the legend.
  const kinds = over.getByRole("figure", { name: "Your interactions by kind", exact: true });
  await expect(kinds.getByLabel("Legend")).toContainText("Approvals");
  await expect(kinds.getByLabel("Legend")).not.toContainText("Reactions");
  const byBot = page.getByRole("region", { name: "By bot" });
  await expect(byBot.locator("tbody tr").first()).toContainText("axe-os");
  await expect(byBot).toContainText("63%");
  await expect(page.getByRole("region", { name: "Goal attention budgets" })).toContainText(
    "rake-funbet",
  );
  expect(requests).toHaveLength(1);
  const q = new URL(requests[0]).searchParams;
  expect(q.get("step_days")).toBe("1");
  expect(q.get("tz")).toBeTruthy();
  // Read-only: no action buttons and no CLI hints in the view.
  const view = page.locator("#list-pane");
  await expect(view.getByText(/\baxe (task|ask|bot|goal)\b/)).toHaveCount(0);
  const buttons = await view.getByRole("button").allTextContents();
  for (const b of buttons) expect(b).not.toMatch(/approve|rate|merge|deploy|resume/i);
});

test("the nav and g a open Attention; bot filter and period are one request each", async ({
  page,
}) => {
  const requests = await mockAttention(page);
  await page.goto("/?server=http://axe.test&view=tasks");
  await page.getByRole("button", { name: "Attention", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Attention", exact: true })).toBeVisible();
  await expect.poll(() => requests.length).toBe(1);
  await expect(page.getByText("Asks raised")).toBeVisible();
  await choose(page.getByLabel("Filter by bot"), "tn-cos");
  await expect.poll(() => requests.length).toBe(2);
  expect(new URL(page.url()).searchParams.get("abot")).toBe("tn-cos");
  expect(new URL(requests[1]).searchParams.get("bot")).toBe("tn-cos");
  await choose(page.getByLabel("Date range"), "90");
  await expect.poll(() => requests.length).toBe(3);
  expect(new URL(requests[2]).searchParams.get("step_days")).toBe("7");
  await page.getByRole("button", { name: "Tasks", exact: true }).click();
  await page.locator("body").press("g");
  await page.locator("body").press("a");
  await expect(page.getByRole("heading", { name: "Attention", exact: true })).toBeVisible();
});

test("says so when the period has no attention", async ({ page }) => {
  const empty = {
    ...stats,
    total: tally(0, {}, 0, {}),
    bots: {},
    needed_share: null,
    goals: [],
    bot_options: [],
  };
  await mockAttention(page, empty);
  await page.goto("/?server=http://axe.test&view=attention");
  await expect(page.getByText("No interactions or asks in this period.")).toBeVisible();
});
