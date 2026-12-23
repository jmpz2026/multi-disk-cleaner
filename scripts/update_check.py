"""Updates a real installed copy from one version to the next, with a server and a signing key made here.

The copy has its own name, folder and data, so it does not touch an installed Multi Disk Cleaner.
Needs Python with Playwright, the packages of ui and target/THIRD-PARTY-NOTICES.txt (scripts/notices.py).
"""
import functools, http.server, json, os, pathlib, shutil, subprocess, sys, tempfile, threading, time, winreg
from playwright.sync_api import sync_playwright

repo = pathlib.Path(__file__).resolve().parent.parent
tauri = ["node", str(repo / "ui/node_modules/@tauri-apps/cli/tauri.js")]
NAME, OLD, NEW = "MDC Update Test", "0.2.0", "0.2.1"
app = pathlib.Path(os.environ["LOCALAPPDATA"]) / NAME
web = pathlib.Path(os.environ["LOCALAPPDATA"]) / "io.github.jmpz2026.mdcupdatetest"
work = pathlib.Path(tempfile.mkdtemp(prefix="mdc-update-"))
site = work / "site"
site.mkdir()
ok = True


def check(name, cond, extra=""):
    global ok
    ok &= bool(cond)
    print("ok  " if cond else "FAIL", name, extra, flush=True)


def run(*args, **more):
    r = subprocess.run([str(a) for a in args], capture_output=True, text=True, encoding="utf-8", errors="replace", cwd=repo, **more)
    if r.returncode:
        sys.exit(f"{args[:4]} failed\n{r.stdout[-1500:]}\n{r.stderr[-3000:]}")


def build(version):
    config = {"version": version, "productName": NAME, "mainBinaryName": "mdc-update-test", "identifier": web.name,
              # The debug program is big, and compressing it takes most of the time.
              "bundle": {"windows": {"nsis": {"compression": "none"}}}}
    run(*tauri, "build", "--debug", "--ci", "--config", "src-tauri/tauri.installer.conf.json", "--config", json.dumps(config))
    made = repo / f"target/debug/bundle/nsis/{NAME}_{version}_x64-setup.exe"
    return pathlib.Path(shutil.move(made, work / f"{version}.exe"))


def window(p):
    end = time.time() + 40
    while True:
        try:
            pg = p.chromium.connect_over_cdp("http://127.0.0.1:9349").contexts[0].pages[0]
            pg.wait_for_selector(".bar", timeout=5000)
            return pg
        except Exception:
            if time.time() > end:
                raise
            time.sleep(.3)


def installed():
    """The version that Windows lists, and whether the program is open."""
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, rf"Software\Microsoft\Windows\CurrentVersion\Uninstall\{NAME}") as k:
            version = winreg.QueryValueEx(k, "DisplayVersion")[0]
    except FileNotFoundError:
        version = None
    tasks = subprocess.run(["tasklist", "/FI", "IMAGENAME eq mdc-update-test.exe"], capture_output=True, text=True, errors="replace").stdout
    return version, "mdc-update-test" in tasks


def stop():
    subprocess.run(["taskkill", "/F", "/IM", "mdc-update-test.exe"], capture_output=True)


if app.exists():
    sys.exit(f"{app} is left from another run")
t = time.time()
first, second = build(OLD), build(NEW)
print("two installers s", round(time.time() - t))
key = work / "test.key"
run(*tauri, "signer", "generate", "--ci", "--password", "", "-w", key)
public = pathlib.Path(f"{key}.pub").read_text("utf-8").strip()
run(*tauri, "signer", "sign", "-f", key, "--password", "", "--app-version", NEW, second)
handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(site))
handler.func.log_message = lambda *a: None
server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
url = f"http://127.0.0.1:{server.server_port}"


def publish(data, announced=NEW):
    (site / "setup.exe").write_bytes(data)
    run(sys.executable, "-I", "scripts/latest_json.py", NEW, f"{url}/setup.exe", f"{second}.sig", site / "latest.json", public)
    body = json.loads((site / "latest.json").read_text("utf-8"))
    (site / "latest.json").write_text(json.dumps(dict(body, version=announced)), "utf-8")


good = second.read_bytes()
env = dict(os.environ, MDC_DATA_DIR=str(work / "data"), MDC_UPDATE_URL=f"{url}/latest.json", MDC_UPDATE_KEY=public,
           WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-port=9349")
(work / "data").mkdir()
CALL = "([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a).catch((e) => e)"
try:
    run(first, "/S", timeout=120)
    with sync_playwright() as p:
        publish(good[:-1] + bytes([good[-1] ^ 1]))
        subprocess.Popen([str(app / "mdc-update-test.exe")], env=env)
        pg = window(p)
        pg.get_by_text(NEW).wait_for(timeout=15000)
        check("the new version is announced", True)
        check("an altered installer is refused", pg.evaluate(CALL, ["update_install", {"version": NEW}]) == {"code": "update-signature"})
        publish(good, "0.9.0")
        check("an installer announced as another version is refused", pg.evaluate(CALL, ["update_check", {}]) == "0.9.0"
              and pg.evaluate(CALL, ["update_install", {"version": "0.9.0"}]) == {"code": "update-signature"})
        publish(good)
        pg.evaluate(CALL, ["update_check", {}])
        pg.evaluate(CALL, ["update_auto", {"on": False}])
        pg.locator(".notice .btn").first.click()
        pg.locator("dialog input[type=checkbox]").wait_for()
        (repo / "target/app-shots").mkdir(exist_ok=True)
        pg.screenshot(path=str(repo / "target/app-shots/update.png"))
        pg.locator("dialog .btn.main").click()
        end = time.time() + 60
        while time.time() < end and installed() != (NEW, True):
            time.sleep(.5)
        check("it installs and opens again", installed() == (NEW, True), installed())
        # Windows opens it without the settings of this test, so it is opened once more with them.
        stop()
        time.sleep(1)
        subprocess.Popen([str(app / "mdc-update-test.exe")], env=env)
        now = window(p).evaluate(CALL, ["update_status", {}])
        check("it is the new version and keeps the settings", now == {"version": NEW, "auto": False}, now)
finally:
    stop()
    time.sleep(1)
    if (app / "uninstall.exe").exists():
        subprocess.run([str(app / "uninstall.exe"), "/S"], timeout=60)
        end = time.time() + 40
        while time.time() < end and app.exists():
            time.sleep(.3)
    server.shutdown()
    check("the copy is uninstalled", not app.exists())
    for d in (work, web):
        shutil.rmtree(d, ignore_errors=True)
print("ALL OK" if ok else "SOMETHING FAILED")
sys.exit(not ok)
