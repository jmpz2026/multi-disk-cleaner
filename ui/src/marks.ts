import type { Group, Mix, Verdict } from "./api";

export type Mark = { size: number; verdict: Verdict; rule: string; /** Marked by itself, not with its group. */ ack: boolean };

/** What the user has chosen. A rule is cleaned either by moving items or with its command, never both. */
export type Marks = { items: ReadonlyMap<number, Mark>; commands: ReadonlySet<string> };

/** Same name as in Rust: marked because of an AI answer, so no rule counts its size. */
export const AI_RULE = "ai";

/** Same name as in Rust: a file with an identical copy. No rule counts its size either. */
export const COPY_RULE = "duplicate";

export const noMarks: Marks = { items: new Map(), commands: new Set() };

export function markOne(m: Marks, id: number, mark: Omit<Mark, "ack">, on: boolean): Marks {
  if (mark.verdict === "keep") return m;
  const items = new Map(m.items);
  if (on) items.set(id, { ...mark, ack: true });
  else items.delete(id);
  return { items, commands: on ? without(m.commands, mark.rule) : m.commands };
}

/** Only "safe" groups can be marked at once. Items already marked by themselves stay so. */
export function markGroup(m: Marks, group: Pick<Group, "rule" | "verdict">, ids: [number, number][], on: boolean): Marks {
  if (group.verdict !== "safe") return m;
  const items = new Map(m.items);
  if (on) {
    for (const [id, size] of ids) if (!items.has(id)) items.set(id, { size, verdict: "safe", rule: group.rule, ack: false });
    return { items, commands: without(m.commands, group.rule) };
  }
  for (const [id, x] of m.items) if (x.rule === group.rule && x.verdict === "safe") items.delete(id);
  return { items, commands: m.commands };
}

export function markCommand(m: Marks, rule: string, on: boolean): Marks {
  if (!on) return { items: m.items, commands: without(m.commands, rule) };
  const items = new Map([...m.items].filter(([, x]) => x.rule !== rule));
  return { items, commands: new Set([...m.commands, rule]) };
}

function without(s: ReadonlySet<string>, x: string): ReadonlySet<string> {
  return s.has(x) ? new Set([...s].filter((y) => y !== x)) : s;
}

export function markedSize(m: Marks): number {
  let n = 0;
  for (const x of m.items.values()) n += x.size;
  return n;
}

export type Part = "unseen" | "none" | "keep" | "review" | "safe" | "cut" | "free";

/** The whole disk. `seen` is the size of the scanned tree, "unseen" the used space that is not in it. */
export function diskParts(total: number, free: number, seen: number, mix: Mix, m: Marks): [Part, number][] {
  const left = { ...mix };
  for (const x of m.items.values()) if (x.rule !== AI_RULE && x.rule !== COPY_RULE) left[x.verdict] = Math.max(0, left[x.verdict] - x.size);
  const cut = markedSize(m);
  const none = Math.max(0, seen - left.safe - left.review - left.keep - cut);
  return [["unseen", Math.max(0, total - free - seen)], ["none", none], ["keep", left.keep], ["review", left.review], ["safe", left.safe], ["cut", cut], ["free", free]];
}
