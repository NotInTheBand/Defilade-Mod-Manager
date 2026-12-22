#!/bin/sh
# Tries the helper in a stand-in game, exported and run by a release build as Defilade is:
#   test/run.sh <Godot 4.7.1 editor> <Godot 4.7.1 Linux release template> <DefiladeSE folder>
# DefiladeSE isn't in this repository. Everything happens in a temporary folder.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
export HOME="$dir/home" DMM_EXPLORER_TEST=1
mkdir -p "$HOME" "$dir/game/mods"
cp -r "$here/project" "$dir/project"
# Starts DefiladeSE as its loader would. The tour is written for a game that has it.
sed -i 's|^func _ready() -> void:|&\n\tvar se := GDScript.new()\n\tse.source_code = FileAccess.get_file_as_string(OS.get_executable_path().get_base_dir() + "/mods/DefiladeSE/core/DefiladeSE.gd")\n\tse.reload()\n\tvar node = se.new()\n\tnode.name = "DefiladeSE"\n\tget_tree().root.add_child.call_deferred(node)|' "$dir/project/scripts/core/game.gd"
"$1" --headless --path "$dir/project" --import >/dev/null 2>&1
"$1" --headless --path "$dir/project" --export-pack Linux "$dir/game/game.pck" >/dev/null 2>&1
cp "$2" "$dir/game/game" && chmod +x "$dir/game/game"
cp -r "$3" "$dir/game/mods/DefiladeSE"
cp -r "$here/../helper" "$dir/game/mods/dmm_explorer"
cp "$here/tour.json" "$dir/game/mods/dmm_explorer/"
timeout 25 stdbuf -oL "$dir/game/game" --headless > "$dir/log" 2>&1 || { cat "$dir/log" "$dir/game/mods/DefiladeSE/"*.log; exit 1; }
[ -s "$dir/game/mods/dmm_explorer/reference.json" ] || { cat "$dir/log"; exit 1; }
python3 "$here/check.py" "$dir/game/mods/dmm_explorer"
# KEEP=<folder> saves what the helper wrote.
[ -z "${KEEP:-}" ] || cp -r "$dir/game/mods/dmm_explorer" "$KEEP"
