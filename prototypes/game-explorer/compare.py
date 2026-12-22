"""Says what a game update changed for mods.

  python compare.py <old reference.json> <new reference.json> [mod folder]...

Without mods it lists every name that went away or works differently. With mods it lists only
those that a mod's scripts mention. That is a hint: a mod can mention a name for another
reason, or build names while it runs.
"""
import collections
import json
import pathlib
import re
import sys


GAME = "res://scripts/core/game.gd"
RARE = 2


def signature(method):
    args = []
    for arg in method["args"]:
        text = arg["name"] + (f": {arg['type']}" if arg["type"] else "")
        if "default" in arg:
            text += " = " + json.dumps(arg["default"])
        args.append(text)
    returns = f" -> {method['returns']}" if method.get("returns") else ""
    return f"{'static ' if method.get('static') else ''}{method['name']}({', '.join(args)}){returns}"


def members(script, at=""):
    """Every name in a script -> what it is, as text that differs when its use does."""
    found = {}
    for method in script["methods"]:
        found[at + method["name"]] = ("function", signature(method))
    for signal in script["signals"]:
        found[at + signal["name"]] = ("signal", signature(signal))
    for kind, key in (("variable", "vars"), ("shared variable", "statics")):
        for var in script[key]:
            found[at + var["name"]] = (kind, var["type"] or "any type")
    for name, value in script["constants"].items():
        found[at + name] = ("constant", json.dumps(value, ensure_ascii=False, sort_keys=True))
    for name, inner in script["classes"].items():
        found[at + name] = ("class", inner["extends"])
        found.update(members(inner, at + name + "."))
    return found


def compare(old, new):
    """[what, script, name, before, after], where what is gone, changed or new."""
    out = []
    for path, script in old["scripts"].items():
        if path not in new["scripts"]:
            if path not in new.get("not_loaded", []):
                out.append(("gone", path, "", "script", ""))
            continue
        before, after = members(script), members(new["scripts"][path])
        if script["extends"] != new["scripts"][path]["extends"]:
            out.append(("changed", path, "extends", script["extends"], new["scripts"][path]["extends"]))
        for name in before:
            if name not in after:
                out.append(("gone", path, name, " ".join(before[name]), ""))
            elif before[name] != after[name]:
                out.append(("changed", path, name, " ".join(before[name]), " ".join(after[name])))
        out += [("new", path, name, "", " ".join(after[name])) for name in after if name not in before]
    for path in new["scripts"]:
        if path not in old["scripts"] and path not in old.get("not_loaded", []):
            out.append(("new", path, "", "", "script"))
    return out


def words(mod):
    """Each word in a mod's scripts -> the first place it is used."""
    found = {}
    for file in sorted(pathlib.Path(mod).rglob("*.gd")):
        for number, line in enumerate(file.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
            code = line.split("#")[0] if '"' not in line and "'" not in line else line
            if code.lstrip().startswith("#"):
                continue
            for word in re.findall(r"res://[\w./ -]+\.gd|[A-Za-z_]\w*", code):
                found.setdefault(word, f"{file.relative_to(mod)}:{number}")
    return found


def own_names(mod):
    text = "\n".join(f.read_text(encoding="utf-8", errors="replace") for f in pathlib.Path(mod).rglob("*.gd"))
    return set(re.findall(r"^\s*(?:static\s+)?(?:func|var|const|signal|class|enum)\s+([A-Za-z_]\w*)", text, re.M))


def everywhere(reference):
    """Each name -> how many scripts have it."""
    found = collections.Counter()
    for script in reference["scripts"].values():
        found.update({name.split(".")[-1] for name in members(script)})
    return found


def affected(changes, count, mod):
    """The changes a mod may notice, with the place it uses the name."""
    used, own = words(mod), own_names(mod)
    # Mods get the game's main script from DefiladeSE without naming it.
    if "get_game" in used:
        used.setdefault(GAME, used["get_game"])
    out = []
    for what, path, name, before, after in changes:
        word = name.split(".")[-1] or path
        if what == "new" or word not in used or word in own:
            continue
        # A common name such as `pos` says little, unless the mod uses this very script.
        sure = path in used or count[word] <= RARE
        out.append((sure, what, path, name, before, after, used[word]))
    return sorted(out, key=lambda c: (not c[0], c[2], c[3]))


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    old, new = (json.loads(pathlib.Path(p).read_text(encoding="utf-8")) for p in sys.argv[1:3])
    changes = compare(old, new)
    count = {w: sum(c[0] == w for c in changes) for w in ("gone", "changed", "new")}
    print(f"{count['gone']} gone, {count['changed']} changed, {count['new']} new")
    if len(sys.argv) == 3:
        for what, path, name, before, after in changes:
            if what != "new":
                print(f"{what:8}{path} {name}\n        was {before[:160]}" + (f"\n        now {after[:160]}" if after else ""))
    names = everywhere(old)
    for mod in sys.argv[3:]:
        hits = affected(changes, names, mod)
        sure = [h for h in hits if h[0]]
        print(f"\n{pathlib.Path(mod).name}: {len(sure)} likely, {len(hits) - len(sure)} possible")
        for _, what, path, name, before, after, place in sure:
            print(f"  {place}  {name or path}: {what}" + (f", was {before[:120]}, now {after[:120]}" if after else f" from {path}" if name else ""))


if __name__ == "__main__":
    main()
