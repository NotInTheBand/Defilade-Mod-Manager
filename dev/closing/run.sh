#!/bin/sh
# Closes the released engine while a mod still holds models, without and with our helper:
#   dev/closing/run.sh <Godot 4.7.1 editor> <release template> <unpacked DefiladeSE folder> [<case>...]
# Needs xvfb. DefiladeSE isn't in this repository. Everything happens in a temporary folder.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
mkdir -p "$dir/mods" "$dir/home"
export HOME="$dir/home"
cp "$2" "$dir/game"; chmod +x "$dir/game"
cp -r "$3" "$dir/mods/DefiladeSE"
cp -r "$here/keeps" "$dir/mods/keeps"
cp -r "$here/project" "$dir/project"
"$1" --headless --path "$dir/project" --script setup.gd -- "$dir/game.pck" "$dir/mods/keeps/m.glb" > "$dir/setup.log" 2>&1
close() {
	codes=
	for _ in 1 2 3; do
		code=0
		HOW=$1 timeout 30 xvfb-run -a "$dir/game" --audio-driver Dummy > "$dir/out.log" 2>&1 || code=$?
		codes="$codes $code"
	done
	[ -z "${KEEP:-}" ] || cp "$dir/out.log" "$KEEP"
	echo "$1:$codes. $(grep -h ' WARN\|ERROR\|\[WARN' "$dir/mods/DefiladeSE/defiladese_runtime.log" | cut -d' ' -f3- | tr '\n' ' ')"
}
echo "Exit codes without the helper (0 is a normal close):"
[ "$#" -gt 3 ] || close "nothing done"
mkdir "$dir/mods/dmm_closing"
cp "$here/../../crates/dmm-core/closing/main.gd" "$dir/mods/dmm_closing/"
echo '{"id":"dmm_closing","priority":-2000000}' > "$dir/mods/dmm_closing/mod.json"
echo "With it:"
[ "$#" -eq 3 ] || { shift 3; for how in "$@"; do close "$how"; done; exit; }
for how in "nothing done" "in a helper object" "after a reload" "frees in _exit_tree" "frees when deleted" "the game's own model" "in a static variable"; do
	close "$how"
done
