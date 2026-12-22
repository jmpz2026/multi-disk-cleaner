"""Installs the built installer for this user, opens the program, scans C: (read only) and uninstalls twice:
once keeping the data and once deleting it. The real data of this user is set aside first and put back at the end.

Needs Python with Playwright and the installer in target/release/bundle/nsis.
"""
import os, pathlib, subprocess, sys, time, winreg
from playwright.sync_api import sync_playwright

repo = pathlib.Path(__file__).resolve().parent.parent
local = pathlib.Path(os.environ["LOCALAPPDATA"])
app = local / "Multi Disk Cleaner"
data, web = local / "MultiDiskCleaner", local / "io.github.jmpz2026.multidiskcleaner"
setup = next((repo / "target/release/bundle/nsis").glob("*-setup.exe"))
KEY = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Multi Disk Cleaner"
ok = True


def check(name, cond, extra=""):
    global ok
    ok &= bool(cond)
    print("ok  " if cond else "FAIL", name, extra)


def registered():
    try:
        winreg.OpenKey(winreg.HKEY_CURRENT_USER, KEY).Close()
        return True
    except FileNotFoundError:
        return False


def install():
    subprocess.run([str(setup), "/S"], check=True, timeout=120)


def uninstall(*args):
    # It copies itself elsewhere and returns at once.
    subprocess.run([str(app / "uninstall.exe"), "/S", *args], check=True, timeout=60)
    end = time.time() + 40
    while time.time() < end and (app.exists() or registered()):
        time.sleep(.3)
    time.sleep(1)


def use():
    env = dict(os.environ, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-port=9348")
    proc = subprocess.Popen([str(app / "multi-disk-cleaner.exe")], env=env)
    try:
        with sync_playwright() as p:
            for _ in range(60):
                try:
                    b = p.chromium.connect_over_cdp("http://127.0.0.1:9348")
                    break
                except Exception:
                    time.sleep(.25)
            pg = b.contexts[0].pages[0]
            pg.wait_for_selector(".over h2", timeout=15000)
            check("the window opens", True)
            t = time.time()
            groups = pg.evaluate("""async () => {
                const call = window.__TAURI_INTERNALS__.invoke;
                await call('scan', {letter: 'C', fast: false});
                for (let n = 0; n < 20; n++) { try { return await call('groups', {scan: n}); } catch (e) {} }
                return null;
            }""")
            print("scan of C: s", round(time.time() - t, 1), "groups", len(groups or []))
            extra = [g for g in groups or [] if g["rule"].startswith("winapp2:")]
            check("the Winapp2 rules are used", extra, len(extra))
    finally:
        proc.terminate()
        proc.wait(10)
        time.sleep(1)


if app.exists() or registered():
    sys.exit("Multi Disk Cleaner is already installed: uninstall it first.")
aside = [(d, d.with_name(d.name + ".aside")) for d in (data, web)]
if any(a.exists() for _, a in aside):
    sys.exit("An earlier run left data aside: put it back first.")
moved = []
try:
    for d, a in aside:
        if d.exists():
            d.rename(a)
            moved.append((d, a))
    install()
    files = sorted(str(f.relative_to(app)) for f in app.rglob("*") if f.is_file())
    print(files)
    for f in ("LICENSE", "THIRD-PARTY-NOTICES.txt", r"rules\winapp2\Winapp2.ini", r"rules\winapp2\License.md", r"rules\winapp2\ATTRIBUTION.md"):
        check("installed " + f, f in files)
    check("listed in installed apps", registered())
    use()
    check("the history was saved", (data / "data.sqlite").exists())
    uninstall()
    check("the program is gone", not app.exists() and not registered())
    check("the data stays", (data / "data.sqlite").exists())
    install()
    uninstall("/DELETEAPPDATA")
    check("the program is gone again", not app.exists() and not registered())
    check("the data is gone when asked", not data.exists() and not web.exists())
finally:
    for d, a in moved:
        # What is here now was made by this test.
        if d.exists():
            for f in sorted(d.rglob("*"), key=lambda f: -len(f.parts)):
                f.rmdir() if f.is_dir() else f.unlink()
            d.rmdir()
        a.rename(d)
sys.exit(not ok)
