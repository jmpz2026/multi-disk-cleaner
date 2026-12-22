import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, test } from "vitest";
import { App } from "./App";

const GIB = 2 ** 30;
const text = (s: string) => ({ title: { es: s, en: s }, effect: { es: "efecto", en: "effect" }, regen: null });
const group = (rule: string, verdict: string, count: number, command: object | null = null) => ({
  rule, verdict, text: text(rule), external: false, size: GIB * count, count, command,
});
const row = (id: number, name: string, folder: boolean, verdict: string | null = null) => ({ id, name, folder, size: GIB, verdict, cloud: false, unreadable: false });
const names: Record<number, [string, number | null]> = { 0: ["C:\\", null], 1: ["a", 0], 2: ["<img src=x onerror=alert(1)>", 0], 3: ["inner", 1] };

let calls: [string, Record<string, unknown>][] = [];
let answers: Record<string, (a: Record<string, unknown>) => unknown> = {};
const last = (cmd: string) => calls.filter((c) => c[0] === cmd).at(-1)?.[1];

beforeEach(() => {
  localStorage.setItem("lang", "es");
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) { this.open = true; };
  HTMLCanvasElement.prototype.getContext = (() => null) as never;
  calls = [];
  answers = {
    drives: () => [{ letter: "C", label: "Disco", total: 100 * GIB, free: 40 * GIB, ntfs: true }],
    scan: () => ({ scan: 7, root: "C:\\", fast: true, total: 100 * GIB, free: 40 * GIB, files: 10, size: 60 * GIB, mix: { safe: 2 * GIB, review: 2 * GIB, keep: GIB }, unreadable: 0, changed: false }),
    children: (a) => a.id === 0 ? { total: 2, rows: [row(1, "a", true), row(2, names[2]![0], false)] } : { total: 1, rows: [row(3, "inner", false, "safe")] },
    detail: (a) => {
      const steps = [];
      for (let i: number | null = a.id as number; i !== null; i = names[i]![1]) steps.unshift({ id: i, name: names[i]![0] });
      return { row: row(a.id as number, names[a.id as number]![0], a.id !== 2), path: steps.map((s) => s.name).join("\\"), files: 1, steps, mix: { safe: 0, review: 0, keep: 0 }, rule: null, idle_days: null };
    },
    treemap: () => [],
    groups: () => [group("npm", "safe", 2, { line: "npm cache clean --force", warning: { es: "Borra la caché", en: "x" } }), group("venv", "review", 2), group("docker", "keep", 1)],
    items: (a) => ({ total: 2, rows: [10, 11].map((id) => ({ id: a.rule === "npm" ? id : id + 10, path: `C:\\${String(a.rule)}${id}`, size: GIB, idle_days: null, synced: id === 11, cloud: false })) }),
    safe_ids: () => [[10, GIB], [11, GIB]],
    prepare: (a) => ({
      token: 5, size: GIB, refused: [{ path: "C:\\x", reason: { changed: "C:\\x\\y" } }],
      items: (a.marks as { id: number }[]).map((m) => ({ path: `C:\\item${m.id}`, verdict: "safe", size: GIB, synced: false, effect: { es: "efecto", en: "effect" } })),
      commands: (a.commands as string[]).map((c) => ({ line: c, warning: { es: "aviso", en: "warning" } })),
    }),
    clean: () => ({ done: [{ what: "C:\\item10", size: GIB, outcome: { recycled: { bin_path: "b" } } }, { what: "C:\\item11", size: GIB, outcome: { skipped: "bin-full" } }], error: null }),
    summary: () => ({ ...(answers.scan!({}) as object), changed: true }),
    scan_progress: () => ({ files: 1, bytes: 1 }),
    clean_progress: () => 0,
  };
  mockIPC((cmd, args) => {
    calls.push([cmd, (args ?? {}) as Record<string, unknown>]);
    return answers[cmd]?.((args ?? {}) as Record<string, unknown>);
  });
});
afterEach(() => {
  cleanup();
  clearMocks();
  localStorage.clear();
});

async function scanned() {
  render(<App />);
  const start = await screen.findByRole("button", { name: "Escaneo rápido" });
  await waitFor(() => expect((start as HTMLButtonElement).disabled).toBe(false));
  fireEvent.click(start);
  await screen.findByRole("checkbox", { name: "npm" });
  await waitFor(() => expect(screen.getAllByRole("treeitem").length).toBe(3));
}
const button = (name: string | RegExp) => screen.getByRole("button", { name }) as HTMLButtonElement;

test("nothing starts marked, and marking a safe group sends ids without confirmation", async () => {
  await scanned();
  expect(last("scan")).toEqual({ letter: "C", fast: true });
  expect(button("Marca algo para limpiar").disabled).toBe(true);
  fireEvent.click(screen.getByRole("checkbox", { name: "npm" }));
  fireEvent.click(await screen.findByRole("button", { name: "Revisar y limpiar 2,0 GiB" }));
  await screen.findByText("Confirma qué se va a limpiar");
  expect(last("prepare")).toEqual({ scan: 7, marks: [{ id: 10, ack: false }, { id: 11, ack: false }], commands: [] });
});

test("review has no group box, and its items are confirmed one by one", async () => {
  await scanned();
  expect(screen.queryByRole("checkbox", { name: "venv" })).toBeNull();
  fireEvent.click(await screen.findByRole("checkbox", { name: /venv10/ }));
  fireEvent.click(button(/Revisar y limpiar/));
  await screen.findByText("Confirma qué se va a limpiar");
  expect(last("prepare")?.marks).toEqual([{ id: 20, ack: true }]);
});

test("only the token of the shown list is sent, and only after confirming", async () => {
  await scanned();
  fireEvent.click(screen.getByRole("checkbox", { name: "npm" }));
  fireEvent.click(await screen.findByRole("button", { name: /Revisar y limpiar/ }));
  const dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByText(/Cambió después del escaneo/)).toBeTruthy();
  expect(document.activeElement?.textContent).toBe("Volver");
  expect(last("clean")).toBeUndefined();
  fireEvent.click(within(dialog).getByRole("button", { name: "Mover a la Papelera" }));
  await within(dialog).findByText("1,0 GiB en la Papelera");
  expect(last("clean")).toEqual({ scan: 7, token: 5 });
  expect(within(dialog).getByText(/No cabe en la Papelera/)).toBeTruthy();
  fireEvent.click(within(dialog).getByRole("button", { name: "Cerrar" }));
  await screen.findByText(/Limpiaste elementos después del escaneo/);
  await screen.findByRole("checkbox", { name: "npm" });
  expect(screen.getAllByRole("tree").length).toBe(1);
  expect(document.querySelectorAll("main > .pane").length).toBe(3);
  expect(button("Marca algo para limpiar").disabled).toBe(true);
});

test("a command warns that it cannot be undone and replaces the marked items", async () => {
  await scanned();
  fireEvent.click(screen.getByRole("checkbox", { name: "npm" }));
  await screen.findByRole("button", { name: /limpiar 2,0/ });
  fireEvent.click(screen.getByRole("checkbox", { name: /comando oficial/ }));
  fireEvent.click(button("Revisar y limpiar"));
  await screen.findByText(/no se puede deshacer/);
  expect(last("prepare")).toEqual({ scan: 7, marks: [], commands: ["npm"] });
  expect(button("Ejecutar comando")).toBeTruthy();
});

test("a declined permission keeps the start screen and explains what to do", async () => {
  answers.scan = () => { throw { code: "declined" }; };
  render(<App />);
  const start = await screen.findByRole("button", { name: "Escaneo rápido" });
  await waitFor(() => expect((start as HTMLButtonElement).disabled).toBe(false));
  fireEvent.click(start);
  expect((await screen.findByRole("alert")).textContent).toContain("escaneo normal");
  expect(button("Escaneo normal").disabled).toBe(false);
});

test("the folder tree works with the keyboard and shows names as plain text", async () => {
  await scanned();
  const tree = screen.getByRole("tree");
  const current = () => screen.getByRole("treeitem", { selected: true });
  await screen.findByText(names[2]![0]);
  expect(document.querySelector("img")).toBeNull();
  fireEvent.keyDown(tree, { key: "ArrowDown" });
  await waitFor(() => expect(current().textContent).toContain("a"));
  expect(tree.getAttribute("aria-activedescendant")).toBe("f1");
  fireEvent.keyDown(tree, { key: "ArrowRight" });
  await screen.findByText("inner");
  fireEvent.keyDown(tree, { key: "ArrowRight" });
  await waitFor(() => expect(current().textContent).toContain("inner"));
  // Closing the root with the mouse must not leave the selection hidden.
  fireEvent.click(document.querySelector("#f0 .tw")!);
  await waitFor(() => expect(tree.getAttribute("aria-activedescendant")).toBe("f0"));
});

test("English shows no Spanish text", async () => {
  await scanned();
  fireEvent.click(button("EN"));
  await screen.findByText("Recommendations");
  expect(document.body.textContent).not.toMatch(/Papelera|Escane|Carpetas|Seguro|Revisar/);
});
