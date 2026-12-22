"""Gathers the licence texts of everything the app is built from, which most of them ask for.

licences.py          writes THIRD-PARTY-LICENSES.txt
licences.py --check  fails if that file no longer matches Cargo.lock
"""
import json
import os
import re
import subprocess
import sys

OUT = "THIRD-PARTY-LICENSES.txt"
TARGETS = [
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-gnu",
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
]
NAMES = re.compile(r"(licen[sc]e|copying|copyright|notice|unlicense)", re.I)
CODE = (".rs", ".py", ".js", ".html", ".toml", ".json", ".png")
LINE = "=" * 80


def packages():
    """What ends up in the program, on any system. Not what only builds or tests it."""
    found = {}
    for target in TARGETS:
        args = ["cargo", "metadata", "--locked", "--format-version=1", "--filter-platform", target]
        meta = json.loads(subprocess.run(args, check=True, stdout=subprocess.PIPE).stdout)
        nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
        todo, seen = list(meta["workspace_members"]), set()
        while todo:
            at = todo.pop()
            if at in seen:
                continue
            seen.add(at)
            for dep in nodes[at]["deps"]:
                if any(k["kind"] is None for k in dep["dep_kinds"]):
                    todo.append(dep["pkg"])
        found.update({p["id"]: p for p in meta["packages"] if p["id"] in seen and p["source"]})
    return sorted(found.values(), key=lambda p: (p["name"], p["version"]))


def texts(package):
    """Also looks deeper, because some packages carry other people's code in a folder."""
    top = os.path.dirname(package["manifest_path"])
    for folder, folders, files in os.walk(top):
        folders.sort()
        for name in sorted(files):
            if NAMES.search(name) and not name.lower().endswith(CODE):
                with open(os.path.join(folder, name), encoding="utf-8", errors="replace") as f:
                    text = f.read().replace("\r\n", "\n").strip("\n\ufeff")
                if text.strip():
                    yield "\n".join(line.rstrip() for line in text.split("\n"))


def render():
    all_packages, by_text, without = packages(), {}, []
    listed = []
    for p in all_packages:
        name = f'{p["name"]} {p["version"]}'
        listed.append(f'{name}: {p["license"] or "see its text"}, {p["repository"] or "https://crates.io/crates/" + p["name"]}')
        own = list(dict.fromkeys(texts(p)))
        for text in own:
            by_text.setdefault(text, []).append(name)
        if not own:
            without.append(f'{name}: {p["license"]}, by {", ".join(a.split(" <")[0] for a in p["authors"]) or "its contributors"}')
    parts = [
        "Defilade Mod Management is built from the software below. Each part has its own licence.\n"
        "Made by .github/licences.py.\n\n" + "\n".join(listed)
    ]
    if without:
        parts.append("These name their licence but come without its text. The same licences are printed below.\n\n" + "\n".join(without))
    for text, names in by_text.items():
        parts.append(f'{", ".join(names)}\n\n{text}')
    return f"\n\n{LINE}\n\n".join(parts) + "\n"


new = render()
if "--check" in sys.argv:
    with open(OUT, encoding="utf-8") as f:
        if f.read() != new:
            sys.exit(f"{OUT} is out of date. Run python .github/licences.py and commit it.")
else:
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(new)
