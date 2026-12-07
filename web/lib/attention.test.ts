import { describe, expect, it } from "vitest";
import { attentionPath, botBars, kindBars, ratingBars, type AttentionStats } from "./attention";

const t = (interactions: number) => ({ interactions, kinds: {}, asks: 0, ratings: {} });
const stats: AttentionStats = {
  since: 0,
  until: 172800,
  total: { interactions: 9, kinds: { message: 7, press: 2 }, asks: 2, ratings: { needed: 1, unrated: 1 } },
  bots: { a: t(4), b: t(1), c: t(1), d: t(1), e: t(1), f: t(1), idle: t(0) },
  needed_share: 1,
  series: {
    step_days: 1,
    buckets: [
      { start: 0, end: 86400, interactions: 6, kinds: { message: 5, press: 1 }, asks: 1, ratings: { needed: 1 }, bots: { a: 2, b: 1, c: 1, f: 1, e: 1 } },
      { start: 86400, end: 172800, interactions: 3, kinds: { message: 2, press: 1 }, asks: 1, ratings: { unrated: 1 }, bots: { a: 2, d: 1 } },
    ],
  },
  goals: [],
  bot_options: [],
};

describe("attention view helpers", () => {
  it("asks for the aggregate with the range, step, zone and bot", () => {
    expect(attentionPath({ start: 0, end: 86400000 }, 1, "Asia/Taipei", "a b")).toBe(
      "/api/stats/attention?since=1970-01-01T00%3A00%3A00Z&until=1970-01-02T00%3A00%3A00Z&step_days=1&tz=Asia%2FTaipei&bot=a%20b",
    );
  });
  it("stacks bots busiest first and folds the rest into other", () => {
    const bars = botBars(stats, 100000 * 1000);
    expect(bars.groups).toEqual(["a", "b", "c", "d", "other"]);
    expect(bars.buckets[0].counts).toEqual([2, 1, 1, 0, 2]);
    expect(bars.buckets[1].counts).toEqual([2, 0, 0, 1, 0]);
    // Totals per period match the series.
    bars.buckets.forEach((b, i) =>
      expect(b.counts.reduce((n, c) => n + c, 0)).toBe(stats.series!.buckets[i].interactions),
    );
    // The period holding now is shaded as in progress.
    expect(bars.buckets.map((b) => b.gap)).toEqual([null, "In progress"]);
  });
  it("shows only kinds that occurred, but every rating group", () => {
    expect(kindBars(stats, 0).groups).toEqual(["Messages", "Button presses"]);
    expect(ratingBars(stats, 0).groups).toEqual(["Needed", "Avoidable", "Unrated"]);
    expect(ratingBars(stats, 0).buckets[1].counts).toEqual([0, 0, 1]);
  });
});
