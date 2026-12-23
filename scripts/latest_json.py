"""Writes the file that installed programs read to know if there is a newer version.

Usage: python -I scripts/latest_json.py <version> <url of the installer> <file.sig> <output> [public key]
Fails if the signature was not made for the public key of the program, or for another version.
"""
import base64, json, pathlib, sys

version, url, sig, out = sys.argv[1:5]
repo = pathlib.Path(__file__).resolve().parent.parent
public = sys.argv[5] if len(sys.argv) > 5 else json.loads((repo / "src-tauri/tauri.conf.json").read_text("utf-8"))["plugins"]["updater"]["pubkey"]
if not public:
    sys.exit("the program has no public key")
signature = pathlib.Path(sig).read_text("utf-8").strip()


def lines(text):
    return base64.b64decode(text).decode("utf-8").splitlines()


def key_id(line):
    # Two letters for the algorithm, then eight bytes for the key.
    return base64.b64decode(line)[2:10]


signed = lines(signature)
if key_id(lines(public)[1]) != key_id(signed[1]):
    sys.exit("the signature belongs to another key: installed programs would reject it")
if f"version:{version}" not in signed[2].split("trusted comment: ", 1)[1].split("\t"):
    sys.exit("the signature is not for this version")
body = {"version": version, "platforms": {"windows-x86_64": {"signature": signature, "url": url}}}
pathlib.Path(out).write_text(json.dumps(body, indent=2) + "\n", "utf-8")
print("written", out)
