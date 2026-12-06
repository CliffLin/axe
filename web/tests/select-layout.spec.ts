import { test, expect, type Page } from "@playwright/test";
import { manyTasks, mockDesk } from "./fixtures";
import { mockNode } from "./node-fixture";
import { statsFixture } from "./stats-fixture";

// Opening a Select must not move the page (owner #7885): the menu floats
// over the pane, so the pane never scrolls sideways or grows a scrollbar.
// Classic (non-overlay) scrollbars, so a scrollbar that appears would show.
test.use({ launchOptions: { ignoreDefaultArgs: ["--hide-scrollbars"] } });

// Right edges of every select, heading, filter row and table, plus each
// scroll container's scroll offsets and client size.
const layout = (page: Page) =>
  page.evaluate(() => {
    const right = (el: Element) => el.getBoundingClientRect().right;
    const shown = [
      ...document.querySelectorAll("[data-select], h1, table"),
      ...[...document.querySelectorAll("[data-select]")].map((s) => s.parentElement!),
    ].filter((el) => !el.closest('[role="listbox"]'));
    const scrollers = [...document.querySelectorAll("*")].filter((el) =>
      /auto|scroll/.test(getComputedStyle(el).overflow),
    );
    return {
      rights: shown.map(right),
      scroll: scrollers
        .filter((el) => !el.matches('[role="listbox"]'))
        .map((el) => [el.scrollLeft, el.scrollTop, el.clientWidth, el.clientHeight]),
      page: [document.documentElement.scrollLeft, document.documentElement.clientWidth],
    };
  });

async function opensInPlace(page: Page) {
  const selects = page.getByRole("combobox");
  const count = await selects.count();
  expect(count).toBeGreaterThan(0);
  for (let i = 0; i < count; i++) {
    const select = selects.nth(i);
    if (!(await select.isVisible())) continue;
    const before = await layout(page);
    await select.click();
    await expect(page.getByRole("listbox")).toBeVisible();
    // Move through the options: the active one scrolls inside the menu only.
    await page.keyboard.press("End");
    await page.keyboard.press("Home");
    const menu = await page.getByRole("listbox").boundingBox();
    const view = page.viewportSize()!;
    expect(menu!.x).toBeGreaterThanOrEqual(0);
    expect(menu!.x + menu!.width).toBeLessThanOrEqual(view.width);
    expect(await layout(page), `select ${i} open`).toEqual(before);
    await page.keyboard.press("Escape");
    await expect(page.getByRole("listbox")).toHaveCount(0);
    expect(await layout(page), `select ${i} closed`).toEqual(before);
  }
}

for (const width of [1280, 1440]) {
  test(`task list selects keep the layout at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await mockDesk(page, manyTasks);
    await page.goto("/tasks?server=http://axe.test&state=all");
    await expect(page.locator("tbody tr").first()).toBeVisible();
    await opensInPlace(page);
  });

  test(`task list selects keep the layout beside a detail at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await mockDesk(page, manyTasks);
    await page.goto("/tasks/3?server=http://axe.test&state=all");
    await expect(page.getByRole("heading", { name: /Make dashboard Overview/ })).toBeVisible();
    await opensInPlace(page);
  });
}

test("stats selects keep the layout", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 700 });
  await statsFixture(page);
  await page.goto("/stats?server=http://axe.test");
  await expect(page.getByRole("region", { name: "Statistics scope" })).toBeVisible();
  await opensInPlace(page);
});

test("node selects keep the layout", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 700 });
  await mockNode(page);
  await page.goto("/node?server=http://axe.test");
  await expect(page.getByRole("heading", { name: "Node", level: 1 })).toBeVisible();
  await opensInPlace(page);
});

test("selects open above or shrink in a short pane", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 420 });
  await mockDesk(page, manyTasks.slice(0, 2));
  await page.goto("/tasks?server=http://axe.test&state=all");
  await expect(page.locator("tbody tr").first()).toBeVisible();
  await opensInPlace(page);
});
