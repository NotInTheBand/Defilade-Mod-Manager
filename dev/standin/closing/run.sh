#!/bin/sh
# Closes the released engine while a mod still holds models, three times each: with nothing
# done, and with mods taken out first. Needs xvfb.
#   dev/standin/closing/run.sh <Godot 4.7.1 editor> <release template> <unpacked DefiladeSE folder>
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
mkdir -p "$dir/mods" "$dir/home"
export HOME="$dir/home"
cp "$2" "$dir/game"; chmod +x "$dir/game"
cp -r "$3" "$dir/mods/DefiladeSE"
cp -r "$here/watcher" "$dir/mods/dmm_closing"
cp "$here/../project/leftovers.gd" "$dir/mods/dmm_closing/"
cp -r "$here/keeps" "$dir/mods/keeps"
cp -r "$here/project" "$dir/project"
"$1" --headless --path "$dir/project" --script setup.gd -- "$dir/game.pck" "$dir/mods/keeps/m.glb" > "$dir/setup.log" 2>&1
for how in "nothing done" "mods taken out first"; do
	[ "$how" = "nothing done" ] || touch "$dir/mods/dmm_closing/tidy.txt"
	for i in 1 2 3; do
		code=0
		timeout 60 xvfb-run -a "$dir/game" --audio-driver Dummy > "$dir/out.log" 2>&1 || code=$?
		echo "$how, run $i: exit code $code. $(grep -ho 'Closing: .*' "$dir/mods/DefiladeSE/defiladese_runtime.log" | tr '\n' ' ')"
	done
done
[ -z "${KEEP:-}" ] || cp "$dir/out.log" "$KEEP"
