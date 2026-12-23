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
  advice: Advice | null;
};
export type Advice = { what: string; program: string; risk: "review" | "keep"; consequence: string; confidence: "low" | "medium" | "high" };
export type Advised = { id: number; path: string; size: number; synced: boolean; advice: Advice };
export type AiProvider = {
  id: string; base_url: string; fixed_url: boolean; model: string; models: string[]; server: string | null; has_key: boolean; accepted: boolean;
};
export type AiSettings = { current: string | null; providers: AiProvider[] };
export type AiChange = { provider: string; base_url: string; model: string; key: string | null; accept: string | null };
export type Usage = { input: number; output: number };
export type AiOffer = {
  server: string; model: string; local: boolean; folders: number; size: number; cached: number; estimate: { usage: Usage; cost: number | null };
};
export type AiResult = {
  explained: number; from_cache: number; unanswered: number; usage: Usage; cost: number | null; cancelled: boolean; error: ApiError | null;
};
export type ChatStatus = { server: string; model: string; local: boolean; accepted: boolean };
export type Proposed = { id: number; path: string; size: number; verdict: Verdict; rule: string; synced: boolean };
export type ChatAnswer = {
  text: string; looked: number; proposed: Proposed[]; usage: Usage; cost: number | null; cancelled: boolean; error: ApiError | null;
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
export type History = { past: { id: number; at: number; fast: boolean }[]; error: string | null };
export type ChangeKind = "grown" | "new" | "shrunk" | "gone";
export type Changes = {
  before: number; after: number; hidden: number;
  rows: { id: number | null; path: string; kind: ChangeKind; before: number | null; after: number }[];
};
export type CopyGroup = { freed: number; count: number; files: { id: number; path: string; size: number; modified: number; synced: boolean }[] };
export type Duplicates = { total: number; freed: number; unread: number; rows: CopyGroup[] };
export type Reason = string | Record<string, string>;
export type PlanView = {
  token: number;
  items: { path: string; verdict: Verdict; size: number; synced: boolean; effect: Text; ai: boolean; copy: string | null }[];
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
export type UpdateStatus = { version: string; auto: boolean };
export type ApiError = { code: string; detail?: string | number };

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
  history: (scan: number) => invoke<History>("history", { scan }),
  changes: (scan: number, past: number) => invoke<Changes>("changes", { scan, past }),
  clearHistory: () => invoke<void>("clear_history"),
  findDuplicates: (scan: number) => invoke<void>("find_duplicates", { scan }),
  duplicatesProgress: () => invoke<[number, number]>("duplicates_progress"),
  cancelDuplicates: () => invoke<void>("cancel_duplicates"),
  duplicates: (scan: number, offset: number, limit: number) => invoke<Duplicates | null>("duplicates", { scan, offset, limit }),
  updateStatus: () => invoke<UpdateStatus>("update_status"),
  updateAuto: (on: boolean) => invoke<void>("update_auto", { on }),
  updateCheck: () => invoke<string | null>("update_check"),
  updateProgress: () => invoke<[number, number]>("update_progress"),
  updateInstall: (version: string) => invoke<void>("update_install", { version }),
  aiSettings: () => invoke<AiSettings>("ai_settings"),
  /** Without a key, Rust uses the one saved for that server. */
  aiModels: (provider: string, baseUrl: string, key: string | null) => invoke<string[]>("ai_models", { provider, baseUrl, key }),
  aiSave: (change: AiChange) => invoke<AiSettings>("ai_save", { change }),
  aiEstimate: (scan: number, lang: "es" | "en") => invoke<AiOffer>("ai_estimate", { scan, lang }),
  aiAnalyze: (scan: number, lang: "es" | "en", server: string, model: string) => invoke<AiResult>("ai_analyze", { scan, lang, server, model }),
  aiProgress: () => invoke<number>("ai_progress"),
  aiCancel: () => invoke<void>("ai_cancel"),
  aiAdvice: (scan: number) => invoke<Advised[]>("ai_advice", { scan }),
  chatStatus: () => invoke<ChatStatus>("chat_status"),
  chatAccept: (server: string) => invoke<ChatStatus>("chat_accept", { server }),
  chatAsk: (scan: number, lang: "es" | "en", server: string, model: string, question: string, fresh: boolean) =>
    invoke<ChatAnswer>("chat_ask", { scan, lang, server, model, question, fresh }),
};
