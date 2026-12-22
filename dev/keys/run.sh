#!/bin/sh
# Presses keys that mods share, without and then with the helper mod the app writes:
#   dev/keys/run.sh <Godot 4.7.1 editor> <unpacked DefiladeSE folder>
# DefiladeSE isn't in this repository. Everything happens in a temporary folder.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
mkdir -p "$dir/mods" "$dir/home"
cp "$1" "$dir/godot"
chmod +x "$dir/godot"
cp -r "$2" "$dir/mods/DefiladeSE"
cp -r "$here"/mods/* "$dir/mods/"
cp -r "$here/project" "$dir/project"
# The names in `OFFERED` and `USED`, in keys.rs.
KEYS="F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12 Insert Home End PageUp PageDown"
export KEYS
# The stand-in for the game lacks things DefiladeSE looks for, so its errors are left out.
play() { HOME="$dir/home" "$dir/godot" --headless --path "$dir/project" 2>&1 | grep -E "^(F1|Page|first|second|Key)|WARN"; }
echo "Without the helper, only the first mod gets F10:"
play
mkdir "$dir/mods/dmm_keys"
cp "$here/../../crates/dmm-core/helper/main.gd" "$dir/mods/dmm_keys/"
echo '{"id":"dmm_keys","name":"Moved keys","entry":"main.gd"}' > "$dir/mods/dmm_keys/mod.json"
echo '{"moves":[{"mod_id":"second","action":"welcome","to":"F11"},{"mod_id":"second","action":"late","to":"PageUp"}]}' > "$dir/mods/dmm_keys/plan.json"
echo "With the helper, each action has its own key:"
play
