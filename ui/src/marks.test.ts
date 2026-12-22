import { expect, test } from "vitest";
import { AI_RULE, diskParts, markCommand, markedSize, markGroup, markOne, noMarks } from "./marks";

const safe = { rule: "npm", verdict: "safe" as const };
const one = { size: 5, rule: "npm", verdict: "safe" as const };

test("a group mark is not a personal confirmation, a single one is", () => {
  let m = markOne(noMarks, 1, one, true);
  m = markGroup(m, safe, [[1, 5], [2, 7]], true);
  expect(m.items.get(1)?.ack).toBe(true);
  expect(m.items.get(2)?.ack).toBe(false);
  expect(markedSize(m)).toBe(12);
  expect(markGroup(m, safe, [], false).items.size).toBe(0);
});

test("review cannot be marked as a group and keep cannot be marked at all", () => {
  expect(markGroup(noMarks, { rule: "x", verdict: "review" }, [[1, 5]], true)).toBe(noMarks);
  expect(markGroup(noMarks, { rule: "x", verdict: "keep" }, [[1, 5]], true)).toBe(noMarks);
  expect(markOne(noMarks, 1, { size: 1, rule: "x", verdict: "keep" }, true)).toBe(noMarks);
});

test("a rule is cleaned by its command or by moving items, never both", () => {
  const items = markGroup(noMarks, safe, [[1, 5]], true);
  const command = markCommand(items, "npm", true);
  expect([command.items.size, command.commands.has("npm")]).toEqual([0, true]);
  const back = markGroup(command, safe, [[1, 5]], true);
  expect([back.items.size, back.commands.size]).toEqual([1, 0]);
});

test("the parts of the disk always add up", () => {
  const m = markOne(noMarks, 1, { size: 10, rule: "r", verdict: "review" }, true);
  const parts = Object.fromEntries(diskParts(100, 30, 62, { safe: 5, review: 15, keep: 8 }, m));
  expect(parts).toEqual({ unseen: 8, none: 34, keep: 8, review: 5, safe: 5, cut: 10, free: 30 });
});

test("a folder marked because of the AI leaves the size of the rules alone", () => {
  const m = markOne(noMarks, 1, { size: 10, rule: AI_RULE, verdict: "review" }, true);
  const parts = Object.fromEntries(diskParts(100, 20, 80, { safe: 5, review: 15, keep: 0 }, m));
  expect(parts).toMatchObject({ review: 15, safe: 5, cut: 10, none: 50 });
});
