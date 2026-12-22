import { invoke } from "@tauri-apps/api/core";

export type Verdict = "safe" | "review" | "keep";
export type Kind = "programs" | "media" | "code" | "other";
export type Text = { es: string; en: string };
export type Mix = Record<Verdict, number>;
export type Drive = { letter: string; label: string; total: number; free: number; ntfs: boolean };
export type Summary = {
  scan: number; root: string; fast: boolean; total: number; free: number; files: number; size: number; mix: Mix; unreadable: number; changed: boolean;
};
export type Row = { id: number; name: string; folder: boolean; size: number; verdict: Verdict | null; cloud: boolean; unreadable: boolean };
export type Page<T> = { total: number; rows: T[] };
export type RuleText = { title: Text; effect: Text; regen: Text | null };
export type Detail = {
  row: Row; path: string; files: number; steps: { id: number; name: string }[]; mix: Mix; rule: RuleText | null; idle_days: number | null;
};
export type Cell = {
  id: number | null; parent: number; name: string; size: number; x: number; y: number; w: number; h: number;
  open: boolean; verdict: Verdict | null; mix: Mix; kind: Kind;
};
export type CommandInfo = { line: string; warning: Text };
export type Group = {
  rule: string; verdict: Verdict; text: RuleText; external: boolean; size: number; count: number; command: CommandInfo | null;
};
export type Item = { id: number; path: string; size: number; idle_days: number | null; synced: boolean; cloud: boolean };
export type Reason = string | Record<string, string>;
export type PlanView = {
  token: number;
  items: { path: string; verdict: Verdict; size: number; synced: boolean; effect: Text }[];
  refused: { path: string; reason: Reason }[];
  commands: CommandInfo[];
  size: number;
};
export type Outcome =
  | { recycled: { bin_path: string } }
  | { skipped: Reason }
  | { failed: string }
  | { partial: string }
  | { "not-in-bin": string }
  | { "command-done": { code: number | null; freed: number; output: string } };
export type Done = { what: string; size: number; outcome: Outcome };
export type Cleaned = { done: Done[]; error: string | null };
export type ApiError = { code: string; detail?: string };

export function asError(e: unknown): ApiError {
  if (e && typeof e === "object" && "code" in e) return e as ApiError;
  return { code: "other", detail: String(e) };
}

export const api = {
  drives: () => invoke<Drive[]>("drives"),
  scan: (letter: string, fast: boolean) => invoke<Summary>("scan", { letter, fast }),
  scanProgress: () => invoke<{ files: number; bytes: number }>("scan_progress"),
  cancelScan: () => invoke<void>("cancel_scan"),
  summary: (scan: number) => invoke<Summary>("summary", { scan }),
  children: (scan: number, id: number, offset: number, limit: number) =>
    invoke<Page<Row>>("children", { scan, id, offset, limit }),
  detail: (scan: number, id: number) => invoke<Detail>("detail", { scan, id }),
  treemap: (scan: number, id: number, width: number, height: number) =>
    invoke<Cell[]>("treemap", { scan, id, width, height }),
  groups: (scan: number) => invoke<Group[]>("groups", { scan }),
  items: (scan: number, rule: string, verdict: Verdict, offset: number, limit: number) =>
    invoke<Page<Item>>("items", { scan, rule, verdict, offset, limit }),
  safeIds: (scan: number, rule: string) => invoke<[number, number][]>("safe_ids", { scan, rule }),
  prepare: (scan: number, marks: { id: number; ack: boolean }[], commands: string[]) =>
    invoke<PlanView>("prepare", { scan, marks, commands }),
  clean: (scan: number, token: number) => invoke<Cleaned>("clean", { scan, token }),
  cleanProgress: () => invoke<number>("clean_progress"),
  cancelClean: () => invoke<void>("cancel_clean"),
  openBin: () => invoke<boolean>("open_bin"),
  reveal: (scan: number, id: number) => invoke<boolean>("reveal", { scan, id }),
};
