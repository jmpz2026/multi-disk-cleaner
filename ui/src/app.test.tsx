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

const aiSettings = (current: string | null) => ({
  current,
  providers: [
    { id: "claude", base_url: "https://api.anthropic.com", fixed_url: true, model: "claude-opus-5-6", models: ["claude-opus-5-6"], server: "https://api.anthropic.com", has_key: current === "claude", accepted: current === "claude" },
    { id: "custom", base_url: "", fixed_url: false, model: "", models: [], server: null, has_key: false, accepted: false },
  ],
});
const advice = (what: string, risk: string) => ({ what, program: "", risk, consequence: "Se pierde", confidence: "low" });

let calls: [string, Record<string, unknown>][] = [];
let answers: Record<string, (a: Record<string, unknown>) => unknown> = {};
const last = (cmd: string) => calls.filter((c) => c[0] === cmd).at(-1)?.[1];

beforeEach(() => {
  localStorage.setItem("lang", "es");
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) { this.open = true; };
  // Like in WebView2.
  Element.prototype.scrollIntoView = (() => Promise.resolve()) as never;
  HTMLCanvasElement.prototype.getContext = (() => null) as never;
  calls = [];
  answers = {
    drives: () => [{ letter: "C", label: "Disco", total: 100 * GIB, free: 40 * GIB, ntfs: true }],
    scan: () => ({ scan: 7, root: "C:\\", fast: true, total: 100 * GIB, free: 40 * GIB, files: 10, size: 60 * GIB, mix: { safe: 2 * GIB, review: 2 * GIB, keep: GIB }, unreadable: 0, changed: false }),
    children: (a) => a.id === 0 ? { total: 2, rows: [row(1, "a", true), row(2, names[2]![0], false)] } : { total: 1, rows: [row(3, "inner", false, "safe")] },
    detail: (a) => {
      const steps = [];
      for (let i: number | null = a.id as number; i !== null; i = names[i]![1]) steps.unshift({ id: i, name: names[i]![0] });
      return { row: row(a.id as number, names[a.id as number]![0], a.id !== 2), path: steps.map((s) => s.name).join("\\"), files: 1, steps, mix: { safe: 0, review: 0, keep: 0 }, rule: null, idle_days: null, advice: null };
    },
    treemap: () => [],
    groups: () => [group("npm", "safe", 2, { line: "npm cache clean --force", warning: { es: "Borra la caché", en: "x" } }), group("venv", "review", 2), group("docker", "keep", 1)],
    items: (a) => ({ total: 2, rows: [10, 11].map((id) => ({ id: a.rule === "npm" ? id : id + 10, path: `C:\\${String(a.rule)}${id}`, size: GIB, idle_days: null, synced: id === 11, cloud: false })) }),
    safe_ids: () => [[10, GIB], [11, GIB]],
    prepare: (a) => ({
      token: 5, size: GIB, refused: [{ path: "C:\\x", reason: { changed: "C:\\x\\y" } }],
      items: (a.marks as { id: number }[]).map((m) => ({ path: `C:\\item${m.id}`, verdict: "safe", size: GIB, synced: false, effect: { es: "efecto", en: "effect" }, ai: false })),
      commands: (a.commands as string[]).map((c) => ({ line: c, warning: { es: "aviso", en: "warning" } })),
    }),
    ai_advice: () => [],
    history: () => ({ past: [{ id: 4, at: 1_790_000_000, fast: true }, { id: 3, at: 1_780_000_000, fast: false }], error: null }),
    changes: (a) => ({
      before: 50 * GIB, after: 60 * GIB, hidden: 0,
      rows: a.past === 3 ? [] : [
        { id: 3, path: "C:\\a\\inner", kind: "grown", before: GIB, after: 3 * GIB },
        { id: null, path: "C:\\<b>old</b>", kind: "gone", before: GIB, after: 0 },
      ],
    }),
    update_status: () => ({ version: "0.2.0", auto: true }),
    update_check: () => null,
    update_progress: () => [1, 2],
    ai_settings: () => aiSettings(null),
    ai_models: () => ["claude-opus-5-6", "claude-new"],
    ai_save: (a) => aiSettings((a.change as { provider: string }).provider),
    ai_estimate: () => ({ server: "https://api.anthropic.com", model: "claude-opus-5-6", local: false, folders: 3, size: 3 * GIB, cached: 1, estimate: { usage: { input: 900, output: 400 }, cost: 0.0116 } }),
    ai_analyze: () => ({ explained: 2, from_cache: 1, unanswered: 1, usage: { input: 800, output: 300 }, cost: 0.0092, cancelled: false, error: null }),
    ai_progress: () => 0,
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

test("nothing goes to an AI before accepting the notice and seeing the cost", async () => {
  await scanned();
  fireEvent.click(await screen.findByRole("button", { name: "Explicar carpetas sin clasificar" }));
  const dialog = await screen.findByRole("dialog");
  const save = (await within(dialog).findByRole("button", { name: "Guardar y ver el costo" })) as HTMLButtonElement;
  expect(within(dialog).getByText(/rutas reales/).textContent).toContain("https://api.anthropic.com");
  expect(within(dialog).getByText(/30 días/)).toBeTruthy();
  expect(save.disabled).toBe(true);
  fireEvent.change(within(dialog).getByLabelText("Clave de API"), { target: { value: "sk-1" } });
  fireEvent.click(within(dialog).getByRole("checkbox", { name: /Acepto/ }));
  fireEvent.click(save);
  await within(dialog).findByText(/Costo aproximado: 0,012 USD/);
  expect(last("ai_save")).toEqual({ change: { provider: "claude", base_url: "https://api.anthropic.com", model: "claude-opus-5-6", key: "sk-1", accept: "https://api.anthropic.com" } });
  expect(last("ai_analyze")).toBeUndefined();
  answers.ai_advice = () => [{ id: 2, path: "C:\\b", size: GIB, synced: false, advice: advice("<b>Juego</b>", "review") }, { id: 3, path: "C:\\c", size: GIB, synced: false, advice: advice("Fotos", "keep") }];
  fireEvent.click(within(dialog).getByRole("button", { name: "Analizar" }));
  await within(dialog).findByText("2 carpetas explicadas");
  expect(last("ai_analyze")).toEqual({ scan: 7, lang: "es", server: "https://api.anthropic.com", model: "claude-opus-5-6" });
  fireEvent.click(within(dialog).getByRole("button", { name: "Cerrar" }));
  // Shown as text, and only "review" can be marked.
  fireEvent.click(await screen.findByRole("checkbox", { name: /<b>Juego<\/b>/ }));
  expect(screen.queryByRole("checkbox", { name: /Fotos/ })).toBeNull();
  fireEvent.click(button(/Revisar y limpiar/));
  await screen.findByText("Confirma qué se va a limpiar");
  expect(last("prepare")?.marks).toEqual([{ id: 2, ack: true }]);
});

test("changing the server asks for permission again", async () => {
  await scanned();
  fireEvent.click(await screen.findByRole("button", { name: "Explicar carpetas sin clasificar" }));
  const dialog = await screen.findByRole("dialog");
  fireEvent.change(await within(dialog).findByLabelText("Proveedor"), { target: { value: "custom" } });
  const save = within(dialog).getByRole("button", { name: "Guardar y ver el costo" }) as HTMLButtonElement;
  const url = within(dialog).getByLabelText("Dirección del servidor");
  const go = async (server: string) => {
    fireEvent.change(url, { target: { value: server } });
    fireEvent.blur(url);
    await within(dialog).findByRole("option", { name: "m" });
  };
  answers.ai_models = () => ["m"];
  await go("http://localhost:11434/v1");
  expect(save.disabled).toBe(true);
  fireEvent.change(within(dialog).getByLabelText("Modelo"), { target: { value: "m" } });
  expect(save.disabled).toBe(false);
  fireEvent.change(within(dialog).getByLabelText(/^Clave de API/), { target: { value: "sk-1" } });
  await go("https://a.example/v1");
  expect(save.disabled).toBe(true);
  fireEvent.click(within(dialog).getByRole("checkbox", { name: /Acepto/ }));
  expect(save.disabled).toBe(false);
  await go("https://b.example/v1");
  expect(save.disabled).toBe(true);
  fireEvent.click(within(dialog).getByRole("checkbox", { name: /Acepto/ }));
  expect(save.disabled).toBe(false);
});

test("English shows no Spanish text", async () => {
  await scanned();
  fireEvent.click(button("EN"));
  await screen.findByText("Clean up");
  expect(document.body.textContent).not.toMatch(/Papelera|Escane|Carpetas|Seguro|Revisar/);
});

test("changes compare with the chosen scan and lead to the folder", async () => {
  await scanned();
  fireEvent.click(button("Cambios"));
  fireEvent.click(await screen.findByRole("button", { name: /inner/ }));
  expect(last("changes")).toEqual({ scan: 7, past: 4 });
  await waitFor(() => expect(last("detail")?.id).toBe(3));
  expect(screen.getByText("De 1,0 GiB a 3,0 GiB")).toBeTruthy();
  expect(screen.getByText("+10,0 GiB")).toBeTruthy();
  // What is gone cannot be opened, and its name is plain text.
  expect(document.querySelector("div.it.change")?.textContent).toBe("<b>old</b>C:\\−1,0 GiB");
  expect(screen.queryByText(/Un escaneo fue rápido/)).toBeNull();
  fireEvent.change(screen.getByLabelText("Desde el escaneo del"), { target: { value: "3" } });
  await screen.findByText(/Un escaneo fue rápido/);
  await screen.findByText(/Ninguna carpeta cambió/);
  expect(last("changes")).toEqual({ scan: 7, past: 3 });
});

test("the history is cleared only after a second click", async () => {
  await scanned();
  fireEvent.click(button("Cambios"));
  fireEvent.click(await screen.findByRole("button", { name: "Borrar historial" }));
  expect(screen.getByRole("alert").textContent).toContain("todas las unidades");
  expect(last("clear_history")).toBeUndefined();
  // The button under the pointer now is the harmless one.
  expect([...document.querySelectorAll(".foot .btn")].map((b) => b.textContent)).toEqual(["Cancelar", "Borrar historial"]);
  fireEvent.click(button("Borrar historial"));
  await screen.findByText(/No hay un escaneo anterior/);
  expect(last("clear_history")).toEqual({});
});

const copy = (id: number) => ({ id, path: `C:\\copia${id}.iso`, size: GIB, modified: 1_790_000_000, synced: false });

test("duplicates are searched on request and one copy can never be marked", async () => {
  let done: (v: null) => void = () => {};
  let found: object | null = null;
  answers.duplicates = () => found;
  answers.duplicates_progress = () => [GIB, 4 * GIB];
  answers.find_duplicates = () => new Promise((r) => (done = r));
  await scanned();
  fireEvent.click(button("Duplicados"));
  fireEvent.click(await screen.findByRole("button", { name: "Buscar duplicados" }));
  await screen.findByText("1,0 GiB de 4,0 GiB");
  expect(button("Escanear otra vez").disabled).toBe(true);
  // The search goes on behind another view.
  fireEvent.click(button("Cambios"));
  fireEvent.click(button("Duplicados"));
  fireEvent.click(button("Cancelar"));
  expect(last("cancel_duplicates")).toEqual({});
  found = { total: 1, freed: GIB, unread: 2, rows: [{ freed: GIB, count: 2, files: [copy(30), copy(31)] }] };
  done(null);

  const [first, second] = (await screen.findAllByRole("checkbox", { name: /copia3/ })) as HTMLInputElement[];
  expect(screen.getByText(/2 archivos no se pudieron comparar/)).toBeTruthy();
  fireEvent.click(first!);
  expect([first!.checked, first!.disabled, second!.disabled]).toEqual([true, false, true]);
  screen.getByText("Se queda: es la única sin marcar.");
  fireEvent.click(button(/Revisar y limpiar 1,0 GiB/));
  await screen.findByText("Confirma qué se va a limpiar");
  expect(last("prepare")).toEqual({ scan: 7, marks: [{ id: 30, ack: true }], commands: [] });
});

test("the list to confirm names the copy that stays", async () => {
  answers.prepare = () => ({
    token: 5, size: GIB, refused: [], commands: [],
    items: [{ path: "C:\\a.iso", verdict: "review", size: GIB, synced: false, effect: { es: "", en: "" }, ai: false, copy: "D:\\<b>b</b>.iso" }],
  });
  await scanned();
  fireEvent.click(screen.getByRole("checkbox", { name: "npm" }));
  fireEvent.click(await screen.findByRole("button", { name: /Revisar y limpiar/ }));
  const dialog = await screen.findByRole("dialog");
  expect(dialog.querySelector(".li small")?.textContent).toBe("Se queda esta copia idéntica: D:\\<b>b</b>.iso");
});

test("a scan that could not be saved says so", async () => {
  answers.history = () => ({ past: [], error: "disk full" });
  await scanned();
  fireEvent.click(button("Cambios"));
  await screen.findByText(/no se guardó en el historial. disk full/);
});

const chatStatus = (accepted: boolean, model = "m") => ({ server: "https://a.example", model, local: false, accepted });
const said = (text: string, more: object = {}) => ({ text, looked: 2, proposed: [], usage: { input: 900, output: 80 }, cost: 0.004, cancelled: false, error: null, ...more });
const box = () => screen.getByLabelText("Pregunta por este escaneo") as HTMLTextAreaElement;
function askAi(question: string) {
  fireEvent.change(box(), { target: { value: question } });
  fireEvent.keyDown(box(), { key: "Enter" });
}

test("the chat needs its own permission, and its proposals go through the same list", async () => {
  answers.chat_status = () => chatStatus(false);
  answers.chat_accept = () => chatStatus(true);
  answers.chat_ask = () => said("Hay <b>copias</b>", { proposed: [{ id: 40, path: "C:\\x\\node_modules", size: GIB, verdict: "safe", rule: "npm", synced: false }] });
  await scanned();
  fireEvent.click(button("Chat"));
  expect((await screen.findByText(/cualquier parte de esta unidad/)).textContent).toContain("https://a.example");
  expect(screen.queryByLabelText("Pregunta por este escaneo")).toBeNull();
  fireEvent.click(button("Acepto y quiero chatear"));
  await waitFor(box);
  expect(last("chat_accept")).toEqual({ server: "https://a.example" });
  expect(last("chat_ask")).toBeUndefined();
  askAi("¿Qué puedo borrar?");
  await screen.findByText(/Hay <b>copias<\/b>/);
  expect(last("chat_ask")).toEqual({ scan: 7, lang: "es", server: "https://a.example", model: "m", question: "¿Qué puedo borrar?", fresh: true });
  const proposed = screen.getByRole("checkbox", { name: /node_modules/ }) as HTMLInputElement;
  expect(proposed.checked).toBe(false);
  fireEvent.click(proposed);
  fireEvent.click(button(/Revisar y limpiar 1,0 GiB/));
  await screen.findByText("Confirma qué se va a limpiar");
  expect(last("prepare")).toEqual({ scan: 7, marks: [{ id: 40, ack: true }], commands: [] });
});

test("an answer arrives behind another view, and a failed question goes back to its box", async () => {
  let done: (v: object) => void = () => {};
  answers.chat_status = () => chatStatus(true);
  answers.chat_ask = () => new Promise((r) => (done = r));
  await scanned();
  fireEvent.click(button("Chat"));
  await waitFor(box);
  askAi("uno");
  await screen.findByText("La IA está mirando el escaneo");
  fireEvent.click(button("Cambios"));
  done(said("primera"));
  fireEvent.click(button("Chat"));
  await screen.findByText(/primera/);
  askAi("dos");
  await waitFor(() => expect(last("chat_ask")).toMatchObject({ question: "dos", fresh: false }));
  fireEvent.click(await screen.findByRole("button", { name: "Detener" }));
  expect(last("ai_cancel")).toEqual({});
  done(said("", { cancelled: true }));
  await waitFor(() => expect(box().value).toBe("dos"));
  fireEvent.click(button("Empezar de nuevo"));
  expect(screen.queryByText(/primera/)).toBeNull();
  askAi("tres");
  await waitFor(() => expect(last("chat_ask")).toMatchObject({ question: "tres", fresh: true }));
  done(said("", { error: { code: "no-tools" } }));
  expect((await screen.findByRole("alert")).textContent).toContain("no admite herramientas");
  expect(box().disabled).toBe(true);
});

test("an update is announced, and only installed when asked", async () => {
  answers.update_check = () => "0.3.0";
  answers.update_install = () => { throw { code: "update-signature" }; };
  render(<App />);
  await screen.findByText("Hay una versión nueva: 0.3.0");
  fireEvent.click(button("Ver"));
  const dialog = await screen.findByRole("dialog", { name: "Actualizaciones" });
  await within(dialog).findByText("Tienes la versión 0.2.0.");
  expect(last("update_install")).toBeUndefined();
  fireEvent.click(within(dialog).getByRole("button", { name: "Actualizar y reiniciar" }));
  await within(dialog).findByText(/firma de la actualización no es válida/);
  expect(last("update_install")).toEqual({ version: "0.3.0" });
});

test("with the automatic check off, it only looks when asked", async () => {
  answers.update_status = () => ({ version: "0.2.0", auto: false });
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Actualizaciones" }));
  const dialog = await screen.findByRole("dialog");
  const auto = (await within(dialog).findByRole("checkbox")) as HTMLInputElement;
  expect(auto.checked).toBe(false);
  expect(last("update_check")).toBeUndefined();
  fireEvent.click(within(dialog).getByRole("button", { name: "Buscar actualizaciones" }));
  await within(dialog).findByText("Ya tienes la última versión.");
  fireEvent.click(auto);
  await waitFor(() => expect(auto.checked).toBe(true));
  expect(last("update_auto")).toEqual({ on: true });
});

test("the model is chosen from the list of the provider", async () => {
  await scanned();
  fireEvent.click(await screen.findByRole("button", { name: "Explicar carpetas sin clasificar" }));
  const dialog = await screen.findByRole("dialog");
  const model = (await within(dialog).findByLabelText("Modelo")) as HTMLSelectElement;
  const names = () => [...model.options].map((o) => o.text);
  const key = within(dialog).getByLabelText("Clave de API");
  expect(model.tagName).toBe("SELECT");
  // Without a key nothing is asked, and the known models are there.
  expect(names()).toEqual(["claude-opus-5-6"]);
  fireEvent.change(key, { target: { value: "sk-1" } });
  expect(last("ai_models")).toBeUndefined();
  fireEvent.blur(key);
  await within(dialog).findByRole("option", { name: "claude-new" });
  expect(last("ai_models")).toEqual({ provider: "claude", baseUrl: "https://api.anthropic.com", key: "sk-1" });
  // The chosen model is no longer offered.
  answers.ai_models = () => ["claude-new"];
  fireEvent.change(key, { target: { value: "sk-2" } });
  fireEvent.blur(key);
  await within(dialog).findByText(/ya no ofrece claude-opus-5-6/);
  expect(model.value).toBe("");
  // A failure is told, and it can be tried again.
  answers.ai_models = () => { throw { code: "no-models" }; };
  fireEvent.change(within(dialog).getByLabelText("Proveedor"), { target: { value: "custom" } });
  expect(model.disabled).toBe(true);
  expect(names()).toEqual(["Escribe la dirección para ver los modelos"]);
  const url = within(dialog).getByLabelText("Dirección del servidor");
  fireEvent.change(url, { target: { value: "http://localhost:1/v1" } });
  fireEvent.keyDown(url, { key: "Enter" });
  await within(dialog).findByText("El servidor no dio una lista de modelos.");
  expect((within(dialog).getByRole("button", { name: "Guardar y ver el costo" }) as HTMLButtonElement).disabled).toBe(true);
  answers.ai_models = () => ["m"];
  fireEvent.click(within(dialog).getByRole("button", { name: "Reintentar" }));
  await within(dialog).findByRole("option", { name: "m" });
  expect(last("ai_models")).toEqual({ provider: "custom", baseUrl: "http://localhost:1/v1", key: null });
});

test("without a provider the chat asks for one, and another model starts another conversation", async () => {
  let status: () => object = () => { throw { code: "bad-url" }; };
  answers.chat_status = () => status();
  answers.chat_ask = () => said("primera");
  answers.ai_models = () => ["m", "otro"];
  await scanned();
  fireEvent.click(button("Chat"));
  fireEvent.click(await screen.findByRole("button", { name: "Elige el proveedor de IA" }));
  const setUp = async (model: string) => {
    const dialog = await screen.findByRole("dialog");
    fireEvent.change(await within(dialog).findByLabelText("Proveedor"), { target: { value: "custom" } });
    const url = within(dialog).getByLabelText("Dirección del servidor");
    fireEvent.change(url, { target: { value: "http://localhost:1/v1" } });
    fireEvent.blur(url);
    await within(dialog).findByRole("option", { name: model });
    fireEvent.change(within(dialog).getByLabelText("Modelo"), { target: { value: model } });
    status = () => chatStatus(true, model);
    fireEvent.click(within(dialog).getByRole("button", { name: "Guardar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  };
  await setUp("m");
  await waitFor(box);
  askAi("uno");
  await screen.findByText(/primera/);
  fireEvent.click(button("Cambiar"));
  await setUp("otro");
  await screen.findByText("otro");
  expect(screen.queryByText(/primera/)).toBeNull();
  expect(last("ai_estimate")).toBeUndefined();
});
