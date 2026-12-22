#!/bin/sh
# Lets the helper that lists the game's names run in a stand-in game, exported and started
# with a release build as Defilade is:
#   dev/names/run.sh <Godot 4.7.1 editor> <its Linux release template> <unpacked DefiladeSE folder>
# DefiladeSE isn't in this repository. Everything happens in a temporary folder.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
export HOME="$dir/home" DMM_NAMES_TEST=1
mkdir -p "$HOME" "$dir/game/mods/dmm_names"
cp -r "$here/project" "$dir/project"
# Starts DefiladeSE as its loader would.
sed -i 's|^func _ready() -> void:|&\n\tvar se := GDScript.new()\n\tse.source_code = FileAccess.get_file_as_string(OS.get_executable_path().get_base_dir() + "/mods/DefiladeSE/core/DefiladeSE.gd")\n\tse.reload()\n\tvar node = se.new()\n\tnode.name = "DefiladeSE"\n\tget_tree().root.add_child.call_deferred(node)|' "$dir/project/scripts/core/game.gd"
"$1" --headless --path "$dir/project" --import >/dev/null 2>&1
"$1" --headless --path "$dir/project" --export-pack Linux "$dir/game/game.pck" >/dev/null 2>&1
cp "$2" "$dir/game/game"
chmod +x "$dir/game/game"
cp -r "$3" "$dir/game/mods/DefiladeSE"
cp -r "$here"/mods/* "$dir/game/mods/"
cp "$here/../../crates/dmm-core/names/main.gd" "$dir/game/mods/dmm_names/"
echo '{"id":"dmm_names","name":"Update check","priority":-999999,"entry":"main.gd"}' > "$dir/game/mods/dmm_names/mod.json"
list="$dir/game/mods/dmm_names/names.json"
stdbuf -oL "$dir/game/game" --headless > "$dir/log" 2>&1 &
game=$!
for _ in $(seq 20); do
	[ -f "$list" ] && break
	sleep 1
done
kill "$game"
grep "^taker" "$dir/log" || true
[ -f "$list" ] || { cat "$dir/log"; exit 1; }
python3 "$here/check.py" "$list"
