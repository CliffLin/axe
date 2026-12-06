import { expect, type Page } from "@playwright/test";

// Shared by select-layout.spec.ts and the views' own specs (cost).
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

export async function opensInPlace(page: Page) {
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
