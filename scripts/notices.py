"""Writes the licence texts of everything the installer contains to target/THIRD-PARTY-NOTICES.txt.

Fails if a dependency has no licence text: add it to src-tauri/licenses/<name>.txt.
"""
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXTRA = ROOT / "src-tauri" / "licenses"
OUT = ROOT / "target" / "THIRD-PARTY-NOTICES.txt"
TARGET = "x86_64-pc-windows-msvc"
NAMES = re.compile(r"^(licen[cs]e|copying|copyright|notice|unlicense)", re.I)
# These crates share one repository and one licence.
SAME = {"webview2-com-macros": "webview2-com", "webview2-com-sys": "webview2-com"}


def cargo(*args):
    return subprocess.run(["cargo", *args, "--locked"], cwd=ROOT, check=True, capture_output=True, encoding="utf-8").stdout


def texts(folder, name):
    files = sorted(f for f in folder.iterdir() if f.is_file() and NAMES.match(f.name))
    files = files or [f for f in [EXTRA / f"{SAME.get(name, name)}.txt"] if f.exists()]
    return [f.read_text(encoding="utf-8", errors="replace").strip() for f in files]


def crates():
    tree = cargo("tree", "-p", "multi-disk-cleaner", "-e", "normal", "--target", TARGET, "--prefix", "none", "-f", "{p}")
    used = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
    for p in json.loads(cargo("metadata", "--format-version", "1"))["packages"]:
        # Packages without a source are ours.
        if p["source"] and (p["name"], "v" + p["version"]) in used:
            url = f"https://crates.io/crates/{p['name']}/{p['version']}"
            yield p["name"], p["version"], p["license"], url, texts(Path(p["manifest_path"]).parent, p["name"])


def packages():
    lock = json.loads((ROOT / "ui" / "package-lock.json").read_text(encoding="utf-8"))
    for path, p in lock["packages"].items():
        if path and not p.get("dev") and not p.get("optional"):
            name = path.split("node_modules/")[-1]
            url = f"https://www.npmjs.com/package/{name}/v/{p['version']}"
            yield name, p["version"], p.get("license"), url, texts(ROOT / "ui" / path, name)


def main():
    found = sorted(crates()) + sorted(packages())
    missing = [f"{name} {version}" for name, version, _, _, body in found if not body]
    if missing:
        sys.exit("No licence text for: " + ", ".join(missing))
    parts = ["Multi Disk Cleaner includes the software below. The source code of each one is at its address.\n"]
    for name, version, licence, url, body in found:
        parts.append("\n\n".join([f"{'=' * 80}\n{name} {version}\nLicense: {licence}\n{url}", *body]) + "\n")
    OUT.parent.mkdir(exist_ok=True)
    OUT.write_text("\n".join(parts), encoding="utf-8")
    print(f"{len(found)} packages, {OUT.stat().st_size // 1024} KiB: {OUT}")


main()
