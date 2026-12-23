#!/bin/bash
# Tries the snapshot helper in a stand-in game, run by a release build as Defilade is:
#   dev/snapshots/run.sh <Godot 4.7.1 editor> <Linux release template> <unpacked DefiladeSE folder>
# DefiladeSE isn't in this repository. Everything happens in a temporary folder.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT
export HOME="$dir/home" DMM_SNAPSHOTS_TEST=1
mods=$dir/game/mods helper=$dir/game/mods/dmm_snapshots shots=$dir/game/battle_snapshots
war=$HOME/.local/share/godot/app_userdata/Fake/campaigns/front.json
config=$HOME/.local/share/godot/app_userdata/Fake/defiladese_config.json
mkdir -p "$(dirname "$war")" "$helper"
cp -r "$here/project" "$dir/project"
"$1" --headless --path "$dir/project" --import >/dev/null 2>&1
"$1" --headless --path "$dir/project" --export-pack Linux "$dir/game/game.pck" >/dev/null 2>&1
cp "$2" "$dir/game/game"; chmod +x "$dir/game/game"
cp -r "$3" "$mods/DefiladeSE"
cp "$here/../../crates/dmm-core/snapshots/main.gd" "$helper/"
echo '{"id": "dmm_snapshots", "name": "Battle snapshots", "version": "1", "author": ""}' > "$helper/mod.json"

# play <request> <options for the game>: runs until the helper closes it.
play() {
	rm -f "$helper/state.json"; echo "$1" > "$helper/request.json"; echo "the player's war" > "$war"
	timeout 40 stdbuf -oL "$dir/game/game" --headless -- ${2:-} > "$dir/log" 2>&1 || { echo "FAIL the game: $?"; cat "$dir/log" "$helper/state.json"; exit 1; }
}
ok() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; cat "$helper/state.json" "$dir/log"; exit 1; fi; }
state() { python3 -Ic 'import json,sys; s=json.load(open(sys.argv[1])); sys.exit(not eval(sys.argv[2], {"s": s}))' "$helper/state.json" "$1"; }

play '{"n": 1, "do": "take", "name": "Twenty", "men": 20, "close": true}' --battle
ok "a snapshot is taken once there are enough men" 'state "s[\"stage\"] == \"done\" and s[\"men\"] >= 20"'
info=$(ls "$shots"/*.json | grep -v campaign); id=$(basename "$info" .json)
ok "nothing in it belongs to a mod" 'state "s[\"modded\"] == 0"'
ok "it is kept apart from the player's saves" '[ -s "$shots/game/$id/g1.dsav" ] && [ ! -e "$HOME/.local/share/godot/app_userdata/Fake/saved_games" ]'
play '{"n": 1, "do": "take", "name": "Twenty", "men": 25, "close": true}' "--battle --reload"
ok "waiting for men goes on after the mods are reloaded" 'state "s[\"stage\"] == \"done\""'
sed -i 's/{/{"single_process_sp": false, /' "$config" 2>/dev/null || echo '{"single_process_sp": false}' > "$config"
play '{"n": 1, "do": "take", "name": "Split", "men": 20, "close": true}' "--battle --split"
ok "a battle in a process of its own is stopped and saved" 'state "s[\"stage\"] == \"done\" and s[\"men\"] >= 20"'
rm "$config"
play "{\"n\": 1, \"do\": \"load\", \"id\": \"$id\", \"seconds\": 3, \"close\": true}"
ok "it starts from the menu, runs and closes" 'state "s[\"stage\"] == \"done\" and s[\"men_first\"] == 20 and 0.8 < s[\"speed\"] < 1.2 and s[\"missing_men\"] == s[\"missing_squads\"] == 0"'
ok "the player's war is untouched" 'grep -q "player" "$war"'
play '{"n": 1, "do": "load", "id": "00000000000000ff", "close": true}'
ok "a snapshot that is gone gives an answer" 'state "s[\"stage\"] == \"failed\" and \"gone\" in s[\"text\"]"'
play "{\"n\": 1, \"do\": \"load\", \"id\": \"$id\", \"close\": true}" --battle
ok "a battle someone is in isn't thrown away" 'state "s[\"stage\"] == \"failed\" and \"main menu\" in s[\"text\"]"'
play '{"n": 1, "do": "make", "name": "Made", "men": 60, "close": true}'
ok "a battle can be made for it" 'state "s[\"stage\"] == \"done\" and s[\"men\"] == 60" && grep -q player "$war"'

made=$(python3 -Ic 'import json,sys; print(json.load(open(sys.argv[1]))["id"])' "$helper/state.json")
play "{\"n\": 1, \"do\": \"load\", \"id\": \"$made\", \"seconds\": 1, \"close\": true}"
ok "its generals still stand still after loading" 'state "s[\"holds\"] and s[\"men_first\"] == 60 and s[\"missing_squads\"] == 0"'
# The second request goes to the same game, which is in the battle that it just made.
rm -f "$helper/state.json"
( until grep -q '"stage":"done"' "$helper/state.json" 2>/dev/null; do sleep .3; done; echo "{\"n\": 2, \"do\": \"load\", \"id\": \"$made\", \"close\": true}" > "$helper/request.json" ) &
play '{"n": 1, "do": "make", "name": "Again", "men": 40}'
ok "one starts from inside a battle that was made" 'state "s[\"n\"] == 2 and s[\"stage\"] == \"done\" and s[\"men_first\"] == 60"'

# A mod that gives one squad a script of its own.
mkdir "$mods/squads"
echo '{"id": "squads", "name": "Squads", "version": "1", "author": ""}' > "$mods/squads/mod.json"
cat > "$mods/squads/main.gd" <<'EOF'
extends Node
var _api
func _mod_init(api) -> void: _api = api
func _process(_delta: float) -> void:
	var game = _api.get_game()
	if game == null or game.squads.is_empty() or has_meta("done"): return
	set_meta("done", true)
	var script := GDScript.new()
	script.source_code = "extends \"res://scripts/ai/squad.gd\"\n"
	script.reload()
	game.squads[0].set_script(script)
EOF
play '{"n": 1, "do": "take", "name": "Modded", "men": 20, "close": true}' --battle
ok "a squad with a mod's script is noticed" 'state "s[\"modded\"] == 1"'
rm -r "$mods/squads"; id=$(python3 -Ic 'import json,sys; print(json.load(open(sys.argv[1]))["id"])' "$helper/state.json")
play "{\"n\": 1, \"do\": \"load\", \"id\": \"$id\", \"close\": true}"
ok "and missed when it doesn't come back" 'state "s[\"missing_squads\"] == 1 and s[\"missing_men\"] == 0"'
