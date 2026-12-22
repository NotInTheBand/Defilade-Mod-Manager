#!/bin/sh
# Runs two mods that replace the same script, without and then with the helper mod:
#   dev/layers/test/run.sh <Godot 4.7.1 editor> <unpacked DefiladeSE folder>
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
play() { HOME="$dir/home" "$dir/godot" --headless --path "$dir/project" 2>&1 | grep -E 'works:|ERROR|WARN|Stacked'; }
echo "Without the helper:"
play
cp -r "$here/../helper" "$dir/mods/dmm_layers"
echo '{"scripts":{"res://scripts/supply.gd":[]}}' > "$dir/mods/dmm_layers/plan.json"
echo "With the helper:"
play
