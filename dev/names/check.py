"""Checks the list that the helper wrote about the stand-in game."""
import json
import re
import sys

# Godot writes most control characters as they are, and one as \v, which isn't JSON.
text = open(sys.argv[1], encoding="utf-8").read()
text = re.sub(r"\\(.)", lambda m: r"\u000b" if m[1] == "v" else m[0], text)
found = json.loads(text, strict=False)
scripts = found["scripts"]
game = scripts["res://scripts/core/game.gd"]
menu = scripts["res://scripts/ui/tester_menu.gd"]
unit = scripts["res://scripts/units/unit.gd"]


def names(items):
    return [i["name"] for i in items]


price = next(m for m in game["methods"] if m["name"] == "price")
checks = {
    "a script the game didn't load is only named": found["not_loaded"] == ["res://scripts/ui/unused.gd"],
    "arguments, defaults and types": (names(price["args"]), price["args"][1]["default"], price["returns"], price["static"])
    == (["kind", "half"], False, "int", True),
    "variables": {"name": "vehicles", "type": "Array[Node]"} in game["vars"],
    "shared variables": names(game["statics"]) == ["on"],
    "signals": names(game["signals"]) == ["war_over"],
    "constants": game["constants"]["CAP"] == 90,
    "control characters": game["constants"]["MARK"] == "\x01mark\x0b\\v",
    "inner classes": names(game["classes"]["Site"]["methods"]) == ["finish"],
    "web addresses are left out": menu["constants"]["NOTE"] == {"site": "<text>", "plain": "Two words"},
    "class names": unit["class"] == "FakeUnit",
    "the game's own script, not the one a mod put there": names(unit["vars"]) == ["hp", "squad"]
    and unit["extends"] == "res://scripts/units/man.gd",
}
for what, ok in checks.items():
    print("ok  " if ok else "FAIL", what)
sys.exit(not all(checks.values()))
