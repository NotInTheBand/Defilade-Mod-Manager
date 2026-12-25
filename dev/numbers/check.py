"""Looks at what the helper wrote in the stand-in game."""

import json
import pathlib
import sys

folder = pathlib.Path(sys.argv[1])
log = pathlib.Path(sys.argv[2]).read_text()
wrong = 0


def check(what, fine):
    global wrong
    wrong += not fine
    print("ok " if fine else "NO ", what)


if not (folder / "match.json").exists():
    sys.exit(f"Nothing was written.\n{log}")
menu, match = (json.loads((folder / f"{n}.json").read_text(), strict=False) for n in ("menu", "match"))
sheets = {s["id"]: s for s in menu["sheets"]}
curves = {c["id"]: c for c in menu["curves"]}


def cell(sheet, row, column):
    s = sheets[sheet]
    at = [c["name"] for c in s["columns"]].index(column)
    return next(r[at] for r in s["rows"] if r[0] == row)


check("a list with one entry for each kind becomes a column", cell("vehicles", "BARGE", "TURN_RATE") == 0.25)
check("also one that can change", cell("vehicles", "KITE", "TOP_SPEED") == 20)
check("a dictionary with some kinds becomes one for each part", cell("vehicles", "BARGE", "HORN.loud") == 9 and cell("vehicles", "SLED", "HORN.loud") is None)
check("functions are asked for each kind", cell("vehicles", "SLED", "hp_of") == 200)
check("a vehicle that is nowhere answers for its kind", cell("vehicles", "KITE", "plate") == 1)
check("soldiers come from the function that makes them", cell("soldiers", "MOLE", "damage") == 20)
check("rounds a minute are worked out", cell("soldiers", "ROOK", "rounds_per_minute") == 60)
check("explosions are found by their names", {r[0] for r in sheets["explosions"]["rows"]} == {"mortar_bomb", "vehicle SHELL"})
check("a curve has what the game's function says", dict(map(tuple, curves["sniper_time"]["lines"][0]["points"]))[1000] == 2)
check("a function with other arguments is left alone and named", "sniper_hold" not in curves and "weapons/sniper_ballistics.gd: hold_mils()" in menu["missing"])
check("what isn't there is named", "ui/command.gd" in menu["missing"])
check("no text that only the running game knows", "a player's name" not in json.dumps(menu))
check("constants and variables are there", menu["values"]["vehicles/vehicle.gd"]["constants"]["SHELL_BLAST"] == 5 and menu["values"]["units/soldier_class.gd"]["variables"]["reach_scale"] == 1)
check("each script has a mark", len(menu["prints"]) >= 8 and len(set(menu["prints"].values())) == len(menu["prints"]))
check("nothing is written in a match with others", "online: false" in log)
check("a battle is read anew", match["when"] == "match" and match["values"]["units/soldier_class.gd"]["variables"]["reach_scale"] == 1.5)
check("no script is loaded that the game didn't load", "unused.gd was loaded" not in log)
check("no errors", "ERROR" not in log)
if wrong:
    sys.exit(log)
