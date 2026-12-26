"""Collects the licence texts of everything built into Ongaku.exe and its setup.

Run after changing dependencies:  python tools/notices.py
"""
import json, pathlib, subprocess

root = pathlib.Path(__file__).resolve().parent.parent
meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", "x86_64-pc-windows-msvc"], cwd=root))
packages = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
todo = [i for i, p in packages.items() if p["name"] in ("ongaku-app", "ongaku-setup")]
used = set()
while todo:
    at = todo.pop()
    if at not in used:
        used.add(at)
        todo += [d["pkg"] for d in nodes[at]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]

texts, missing = {}, []
for package in sorted((packages[i] for i in used if packages[i]["source"] or "vendor" in pathlib.Path(packages[i]["manifest_path"]).parts), key=lambda p: p["name"]):
    folder = pathlib.Path(package["manifest_path"]).parent
    label = f'{package["name"]} {package["version"]} ({package["license"]})'
    files = [f for f in sorted(folder.rglob("*")) if f.is_file() and len(f.relative_to(folder).parts) <= 2
             and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT"))]
    if not files:
        missing.append(label)
    for f in files:
        text = "\n".join(line.rstrip() for line in f.read_text("utf-8", "replace").strip().splitlines())
        texts.setdefault(text, []).append(label)

out = "Ongaku is built with the work of many people. Thank you.\n"
for text, labels in sorted(texts.items(), key=lambda t: t[1][0].lower()):
    out += "\n" + "=" * 80 + "\n" + "\n".join(dict.fromkeys(labels)) + "\n" + "-" * 80 + "\n" + text + "\n"
if missing:
    out += "\n" + "=" * 80 + "\nAlso used, under the licence named beside each:\n" + "\n".join(missing) + "\n"
(root / "crates" / "ongaku-app" / "assets" / "rust-libraries.txt").write_text(out, "utf-8", newline="\n")
print(f"{len(used)} packages, {len(texts)} texts, {len(missing)} without a licence file")
