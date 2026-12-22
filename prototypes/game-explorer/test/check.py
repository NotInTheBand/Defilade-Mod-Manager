"""Compares what the helper wrote with what the stand-in game holds."""
import json, pathlib, sys

at = pathlib.Path(sys.argv[1])
load = lambda name: json.loads((at / name).read_text())
answers = [a["answer"] for a in load("tour-answers.json") if "do" in a["step"]]
state, tree, cached, wrong_map, battle, faction, man, no_man, kept, changed, pitch, bad_pitch, watch, stop, all_ = answers
assert state["value"]["in_battle"] is False and state["value"]["mods"] == {"dmm_explorer": "loaded"}
assert tree["value"]["children"][0]["script"] == "res://scripts/ui/tester_menu.gd"
assert cached["value"] == {"scripts": 4, "not_loaded": 1}, cached
assert not wrong_map["ok"] and wrong_map["maps"] == {"FIELD": 0, "TOWN": 1}
assert battle["value"]["in_battle"] and battle["value"]["soldiers"] == 3
assert battle["value"]["map"] == "TOWN"
assert faction["value"] == 1
assert man["value"]["name"] == "man" and man["value"]["squad"] == {"id": 4}
assert not no_man["ok"]
assert list(changed["value"]) == ["hp"], changed
assert pitch["value"] == {"before": 35.0, "after": 50.0} and not bad_pitch["ok"]
assert len((at / "samples.csv").read_text().splitlines()) >= 4
assert load("reference-loaded.json")["not_loaded"] == ["res://scripts/ui/unused.gd"]
assert all_["value"] == {"scripts": 5, "not_loaded": 0}
scripts = load("reference.json")["scripts"]
game = scripts["res://scripts/core/game.gd"]
price = next(m for m in game["methods"] if m["name"] == "price")
assert price["static"] and price["returns"] == "int" and price["args"][1] == {"name": "half", "type": "bool", "default": False}
assert game["constants"]["CAP"] == 90 and game["constants"]["Kind"] == {"TANK": 0, "APC": 1}
assert game["constants"]["Unit"] == "res://scripts/units/unit.gd"
assert game["statics"] == [{"name": "on", "type": "bool"}]
assert {"name": "vehicles", "type": "Array[Node]"} in game["vars"]
assert game["classes"]["Site"]["methods"][0]["name"] == "finish"
assert game["signals"][0]["args"] == [{"name": "side", "type": "int"}]
menu = scripts["res://scripts/ui/tester_menu.gd"]
assert menu["constants"]["NOTE"] == {"site": "<text>", "plain": "Two words"}
unit = scripts["res://scripts/units/unit.gd"]
assert unit["extends"] == "res://scripts/units/man.gd"
assert [m["name"] for m in unit["methods"]] == ["hurt"] and [v["name"] for v in unit["vars"]] == ["hp", "squad"]
assert [s["name"] for s in unit["statics"]] == ["made"]
print("All checks passed.")
