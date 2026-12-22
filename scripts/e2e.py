"""Real app on a folder made here. Cleans it, restores it from the bin and removes only its own files.

Needs Python with Playwright, and a test build:
  npm run build --prefix ui
  cargo build -p multi-disk-cleaner --features custom-protocol
"""
import http.server, json, os, pathlib, re, shutil, subprocess, sys, tempfile, threading, time
from playwright.sync_api import sync_playwright
repo = pathlib.Path(__file__).resolve().parent.parent
base = repo.parent / f"mdc-e2e-{os.getpid()}"
shots = repo / "target/app-shots"; shots.mkdir(exist_ok=True)
log = pathlib.Path(os.environ["LOCALAPPDATA"]) / "MultiDiskCleaner"
ok = True
def check(name, cond, extra=""):
    global ok; ok &= bool(cond); print("ok  " if cond else "FAIL", name, extra)
def put(rel, size):
    p = base / rel; p.parent.mkdir(parents=True, exist_ok=True); p.write_bytes(os.urandom(size)); return p
asked = []; chats = []
def chat(body):
    """Looks for what can be cleaned, proposes the first item and a folder that nobody recognizes, and answers."""
    chats.append(body); got = [m for m in body["messages"] if m["role"] == "tool"]
    call = lambda name, args: {"content": None, "tool_calls": [{"id": f"c{len(got)}", "type": "function", "function": {"name": name, "arguments": json.dumps(args)}}]}
    if body["messages"][-1]["role"] == "user" and len(got) == 0: return call("largest", {"kind": "cleanable"})
    if len(got) == 1: return call("propose_selection", {"ids": [json.loads(got[0]["content"])["items"][0]["id"], 0]})
    return {"content": "Puedes limpiar <b>node_modules</b>.\nSe descarga otra vez."}
class FakeAI(http.server.BaseHTTPRequestHandler):
    """Stands in for a provider on this computer."""
    def log_message(self, *a): pass
    def do_GET(self): self.send({"data": [{"id": "prueba"}, {"id": "otro"}, {"id": "text-embedding-x"}]} if self.path == "/v1/models" else {})
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["content-length"]))); 
        if "tools" in body: return self.reply(chat(body))
        asked.append(body); sent = json.loads(body["messages"][1]["content"])
        said = [{"id": f["id"], "what": "Un <b>video</b> de viaje", "program": "", "risk": "review", "consequence": "Pierdes el video", "confidence": "low"} for f in sent]
        said.append(dict(said[0], id=0))
        self.reply({"content": json.dumps({"folders": said})})
    def reply(self, message):
        self.send({"choices": [{"finish_reason": "stop", "message": message}], "usage": {"prompt_tokens": 70, "completion_tokens": 30}})
    def send(self, body):
        out = json.dumps(body).encode()
        self.send_response(200); self.send_header("content-type", "application/json"); self.send_header("content-length", str(len(out))); self.end_headers(); self.wfile.write(out)
ai = http.server.ThreadingHTTPServer(("127.0.0.1", 0), FakeAI); threading.Thread(target=ai.serve_forever, daemon=True).start()
data = pathlib.Path(tempfile.mkdtemp(prefix="mdc-e2e-data-"))
base.mkdir()
proc = None; bins = []
try:
    for a, n in (("web", 6_000_000), ("panel", 4_000_000)):
        put(f"{a}/package.json", 20); put(f"{a}/package-lock.json", 20); put(f"{a}/node_modules/lib/index.js", n); put(f"{a}/src/app.js", 300_000)
    put("model/.venv/pyvenv.cfg", 50); put("model/.venv/Lib/site-packages/x.py", 5_000_000); put("video/viaje.mp4", 9_000_000)
    (base / "<img src=x onerror=alert(1)>".replace("<","(").replace(">",")")).write_text("x")
    env = dict(os.environ, MDC_SCAN_ROOT=str(base), MDC_DATA_DIR=str(data), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-port=9347")
    logs_before = {p: p.stat().st_size for p in log.glob("*")} if log.exists() else {}
    proc = subprocess.Popen([str(repo / "target/debug/multi-disk-cleaner.exe")], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    with sync_playwright() as p:
        for _ in range(60):
            try: b = p.chromium.connect_over_cdp("http://127.0.0.1:9347"); break
            except Exception: time.sleep(.25)
        pg = b.contexts[0].pages[0]; pg.set_default_timeout(8000); errs = []
        pg.on("console", lambda m: errs.append(m.text) if m.type == "error" else None); pg.on("pageerror", lambda e: errs.append(str(e)))
        pg.wait_for_selector(".over h2"); pg.reload(); pg.wait_for_selector(".over h2")
        if pg.locator(".bar .tab", has_text="ES").get_attribute("aria-pressed") != "true": pg.locator(".bar .tab", has_text="ES").click()
        pg.wait_for_timeout(400); pg.screenshot(path=str(shots / "start.png"))
        t = time.time(); pg.get_by_role("button", name="Escaneo normal").click(); pg.wait_for_selector(".group"); print("scan+rules s", round(time.time() - t, 2))
        pg.wait_for_timeout(700); pg.screenshot(path=str(shots / "done.png"))
        check("csp blocks inline script", pg.evaluate("()=>{const s=document.createElement('script');s.textContent='window.__x=1';document.body.append(s);return window.__x===undefined}"))
        check("csp blocks network", pg.evaluate("()=>fetch('https://example.com').then(()=>false,()=>true)"))
        errs.clear()
        old = pg.evaluate("()=>window.__TAURI_INTERNALS__.invoke('children',{scan:0,id:0,offset:0,limit:5}).then(()=>'ok',e=>e.code)")
        check("old scan rejected over real IPC", old == "stale-scan", old)
        plug = pg.evaluate("()=>window.__TAURI_INTERNALS__.invoke('plugin:event|emit',{event:'x',payload:null}).then(()=>'allowed',e=>'denied')")
        check("built-in Tauri commands denied", plug == "denied", plug)
        px = pg.evaluate("()=>{const c=document.querySelector('canvas'),d=c.getContext('2d').getImageData(0,0,c.width,c.height).data;const s=new Set();for(let i=0;i<d.length;i+=400)s.add(d[i]+','+d[i+1]+','+d[i+2]);return s.size}")
        check("treemap drawn", px > 5, px)
        pg.get_by_role("button", name="Explicar carpetas sin clasificar").click(); pg.get_by_role("combobox", name="Proveedor").wait_for(); pg.wait_for_timeout(200); pg.screenshot(path=str(shots / "ai-setup.png"))
        check("claude needs consent", pg.get_by_role("button", name="Guardar y ver el costo").is_disabled())
        pg.get_by_role("combobox", name="Proveedor").select_option("custom"); pg.get_by_label("Dirección del servidor").fill(f"http://127.0.0.1:{ai.server_port}/v1"); pg.get_by_label("Dirección del servidor").press("Tab"); model = pg.get_by_role("combobox", name="Modelo"); model.locator("option", has_text="prueba").wait_for(state="attached")
        check("models come from the server", model.locator("option:not([disabled])").all_inner_texts() == ["otro", "prueba"]); model.select_option("prueba"); pg.screenshot(path=str(shots / "ai-models.png"))
        pg.get_by_role("button", name="Guardar y ver el costo").click(); pg.get_by_role("button", name="Analizar").wait_for(); pg.screenshot(path=str(shots / "ai-cost.png"))
        check("nothing sent before the button", not asked)
        pg.get_by_role("button", name="Analizar").click(); pg.get_by_text("1 carpeta explicada").wait_for(); pg.screenshot(path=str(shots / "ai-done.png"))
        sent = json.loads(asked[0]["messages"][1]["content"]) if asked else []
        check("one request with the unknown folder only", len(asked) == 1 and [f["path"] for f in sent] == [str(base / "video")], sent)
        pg.get_by_role("button", name="Cerrar", exact=True).click(); said = pg.locator(".it.said"); said.wait_for(); said.scroll_into_view_if_needed(); said.click(position={"x": 60, "y": 10}); pg.wait_for_timeout(400); pg.screenshot(path=str(shots / "ai-list.png"))
        check("the answer is plain text", "<b>video</b>" in said.inner_text() and said.locator("b", has_text=re.compile("^video$")).count() == 0)
        if said.locator("input").is_checked(): said.locator("input").uncheck()
        pg.get_by_role("button", name="Explicar más").click(); pg.get_by_text("No se envía nada").wait_for(); check("second time comes from the cache", len(asked) == 1)
        pg.get_by_role("button", name="Cerrar", exact=True).click()
        pg.get_by_role("button", name="Chat", exact=True).click(); q = pg.get_by_label("Pregunta por este escaneo"); q.wait_for(); pg.wait_for_timeout(200); pg.screenshot(path=str(shots / "chat-start.png"))
        q.fill("¿Qué puedo borrar?"); check("nothing sent to the chat before asking", not chats); q.press("Enter"); pg.get_by_text("Se descarga otra vez").wait_for()
        check("the chat looked twice and then answered", len(chats) == 3 and len(chats[0]["tools"]) == 5, len(chats))
        told = json.loads(chats[-1]["messages"][-1]["content"]); check("what nobody recognizes is not proposed", len(told["shown_to_the_person"]) == 1 and [x["id"] for x in told["not_accepted"]] == [0], told)
        item = pg.locator(".it.copy"); check("one proposal, not marked, and the answer is plain text", item.count() == 1 and "video" in item.inner_text() and not item.locator("input").is_checked() and pg.locator(".said-ai b", has_text="node_modules").count() == 0)
        item.locator("input").check(); pg.locator(".foot .btn", has_text="MiB").wait_for(); pg.wait_for_timeout(300); pg.screenshot(path=str(shots / "chat.png"))
        for lang in ("EN", "ES"):
            pg.locator(".bar .tab", has_text=lang).click(); pg.wait_for_timeout(150); pg.screenshot(path=str(shots / f"chat-{lang}.png"))
            tabs = pg.evaluate("()=>{const s=document.querySelectorAll('.ph .seg');const e=s[s.length-1];return [e.scrollWidth-e.clientWidth,new Set([...e.children].map(b=>b.offsetTop)).size]}")
            check(f"four tabs in one line, {lang}", tabs[0] <= 0 and tabs[1] == 1, tabs)
        pg.get_by_role("button", name="Quitar marcas").click(); pg.get_by_role("button", name="Limpiar", exact=True).click(); pg.locator(".group").first.wait_for()
        pg.locator(".tab", has_text="Tipo").click(); pg.wait_for_timeout(200); pg.screenshot(path=str(shots / "kind.png")); pg.locator(".tab", has_text="Veredicto").click()
        pg.get_by_role("checkbox", name="Dependencias de Node.js", exact=True).click(); pg.locator('.foot .btn', has_text='MiB').wait_for()
        pg.locator(".it", has_text=".venv").locator("input").check(); pg.wait_for_timeout(400); pg.screenshot(path=str(shots / "marked.png"))
        with open(base / "panel/node_modules/lib/index.js", "ab") as f: f.write(b"changed")
        pg.locator(".foot .btn").click(); pg.wait_for_selector("dialog .li"); pg.wait_for_timeout(200); pg.screenshot(path=str(shots / "confirm.png"))
        check("three items listed", pg.locator("dialog .li").count() == 3, pg.locator("dialog .li").count())
        check("nothing moved before confirming", (base / "web/node_modules").exists())
        pg.get_by_role("button", name="Mover a la Papelera").click(); pg.get_by_role("button", name="Cerrar", exact=True).wait_for(); pg.wait_for_timeout(200); pg.screenshot(path=str(shots / "result.png"))
        txt = pg.locator("dialog").inner_text()
        check("changed one is left alone and explained", (base / "panel/node_modules/lib/index.js").exists() and "Cambió después" in txt)
        check("the others moved", not (base / "web/node_modules").exists() and not (base / "model/.venv").exists())
        pg.get_by_role("button", name="Cerrar", exact=True).click(); pg.wait_for_timeout(700); pg.screenshot(path=str(shots / "after.png"))
        check("one of each panel", pg.locator("main > .pane").count() == 3 and pg.get_by_role("tree").count() == 1)
        check("view updated", pg.get_by_text("Limpiaste elementos").count() == 1 and pg.locator(".it", has_text=".venv").count() == 0)
        pg.locator(".bar .tab", has_text="EN").click(); [pg.get_by_role("button", name=re.compile("theme")).click() for _ in range(1) if pg.evaluate("document.documentElement.dataset.theme") != "dark"]; pg.wait_for_timeout(300); pg.screenshot(path=str(shots / "after-en-dark.png"))
        pg.locator(".bar .tab", has_text="ES").click(); pg.get_by_role("button", name="Cambios").click(); pg.get_by_text("No hay un escaneo anterior").wait_for()
        put("video/nuevo/otro.mp4", 70 * 2**20); put("video/viaje.mp4", 30 * 2**20)
        pg.get_by_role("button", name="Escanear otra vez").click(); pg.locator(".it.change").first.wait_for(); pg.wait_for_timeout(400); pg.screenshot(path=str(shots / "changes-new.png"))
        rows = pg.locator(".it.change").all_inner_texts()
        check("a folder that was too small to remember is new, once", len(rows) == 1 and rows[0].split()[-2:] == ["100", "MiB"], rows)
        put("video/nuevo/mas.mp4", 20 * 2**20)
        pg.get_by_role("button", name="Escanear otra vez").click(); pg.get_by_text("Crecieron").wait_for(); pg.wait_for_timeout(400); pg.screenshot(path=str(shots / "changes.png"))
        rows = pg.locator(".it.change").all_inner_texts()
        check("growth is shown only where it happened", len(rows) == 1 and "nuevo" in rows[0] and "+20" in rows[0], rows)
        pg.locator("button.it.change").first.click(); pg.wait_for_timeout(300); pg.screenshot(path=str(shots / "changes-selected.png"))
        pg.get_by_role("button", name="Borrar historial").click(); pg.wait_for_timeout(200); pg.screenshot(path=str(shots / "changes-clear.png")); pg.get_by_role("button", name="Borrar historial").click()
        pg.get_by_text("No hay un escaneo anterior").wait_for()
        same = os.urandom(3 * 2**20)
        for rel in ("copias/uno.iso", "copias/dos.iso", "video/tres.iso", "panel/node_modules/lib/cuatro.iso"):
            (base / rel).parent.mkdir(parents=True, exist_ok=True); (base / rel).write_bytes(same)
        (base / "copias/otro.iso").write_bytes(same[:2**20] + b"x" + same[2**20 + 1:])
        pg.get_by_role("button", name="Escanear otra vez").click(); pg.get_by_role("button", name="Duplicados").click()
        find = pg.get_by_role("button", name="Buscar duplicados"); find.wait_for(); pg.wait_for_timeout(200); pg.screenshot(path=str(shots / "copies-start.png")); find.click()
        pg.get_by_text("3 copias idénticas").wait_for(); boxes = pg.locator(".group .it input"); check("one group, without node_modules or the altered file", boxes.count() == 3, boxes.count())
        for lang in ("EN", "ES"):
            pg.locator(".bar .tab", has_text=lang).click(); pg.wait_for_timeout(150)
            fit = pg.evaluate("()=>[...document.querySelectorAll('.ph .seg')].map(s=>[s.scrollWidth-s.clientWidth,new Set([...s.children].map(b=>b.offsetTop)).size])")
            check(f"the tabs fit in one line, {lang}", all(over <= 0 and lines == 1 for over, lines in fit), fit)
        for name in ("uno.iso", "dos.iso"): pg.locator(".it", has_text=name).locator("input").check()
        check("the last copy cannot be marked", pg.locator(".it", has_text="tres.iso").locator("input").is_disabled())
        pg.wait_for_timeout(300); pg.screenshot(path=str(shots / "copies.png"))
        pg.locator(".foot .btn").click(); pg.wait_for_selector("dialog .li"); pg.wait_for_timeout(200); pg.screenshot(path=str(shots / "copies-confirm.png"))
        check("the copy that stays is named", pg.locator("dialog .li", has_text="Se queda esta copia").count() == 2)
        pg.get_by_role("button", name="Mover a la Papelera").click(); pg.get_by_role("button", name="Cerrar", exact=True).click(); pg.get_by_text("No se encontraron archivos duplicados").wait_for()
        check("only the marked copies moved", not (base / "copias/uno.iso").exists() and not (base / "copias/dos.iso").exists() and (base / "video/tres.iso").read_bytes() == same)
        pg.screenshot(path=str(shots / "copies-after.png"))
        check("no page errors", not errs, errs)
        pg.locator(".bar .tab", has_text="ES").click(); pg.evaluate("localStorage.clear()")
    lines = []
    for f in log.glob("*"):
        with open(f, "rb") as h: h.seek(logs_before.get(f, 0)); lines += [json.loads(x) for x in h.read().decode().splitlines() if x.strip()]
    for l in lines:
        o = l.get("outcome")
        if isinstance(o, dict) and "recycled" in o: bins.append(((l["run"], l["id"]), o["recycled"]["bin_path"]))
    starts = {(l["run"], l["id"]): l["path"] for l in lines if l.get("event") == "start"}
    check("log has start and end", len(bins) == 4 and len(starts) == 5, (len(bins), len(starts)))
    for i, bp in bins:
        bp = pathlib.Path(bp); dest = pathlib.Path(starts[i]); assert str(dest).lower().startswith(str(base).lower())
        os.rename(bp, dest); rec = bp.with_name(bp.name.replace("$R", "$I", 1)); rec.unlink()
    check("restored from the bin", (base / "web/node_modules/lib/index.js").stat().st_size == 6_000_000 and (base / "model/.venv/pyvenv.cfg").exists())
finally:
    if proc: proc.terminate(); proc.wait(10)
    shutil.rmtree(base); shutil.rmtree(data); ai.shutdown()
print("ALL OK" if ok else "SOME FAILED"); sys.exit(not ok)
