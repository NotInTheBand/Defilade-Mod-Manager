#!/bin/sh
# Runs mods in a very small stand-in for the game, in a release build of Godot like the
# game's own, and shows what the developer helper finds in them:
#   dev/watch/run.sh <Godot 4.7.1 editor> <release template> <unpacked DefiladeSE folder> [mod folder]...
# PLAIN=1 leaves the finding off, RELOAD=1 reloads the mods halfway, ONLINE=1 pretends to be
# in an online game, and FRAMES=600 also times the mods. DefiladeSE isn't in this repository.
# Needs a screen, or xvfb-run. Everything happens in a temporary folder.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
editor=$1 template=$2 se=$3
shift 3
[ $# -gt 0 ] || set -- "$here/mods/buggy"
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
helper="$dir/mods/dmm_developer"
mkdir -p "$helper" "$dir/home" "$dir/project"
cp -r "$here/project/." "$dir/project"
cp -r "$se" "$dir/mods/DefiladeSE"
ids=
for mod in "$@"; do
  cp -r "$mod" "$dir/mods/"
  ids="$ids,$(tr -d '\r\n' < "$mod/mod.json" | sed -E 's/.*"id" *: *("[^"]*").*/\1/')"
done
cp "$here"/../../crates/dmm-core/developer/watch.gd "$here"/../../crates/dmm-core/developer/builtins.json "$helper"
cp "$here"/../../crates/dmm-core/developer/helper.gd "$helper/main.gd"
echo '{"id":"dmm_developer","name":"Developer mode","priority":-1000000}' > "$helper/mod.json"
find=true
[ -z "${PLAIN:-}" ] || find=false
echo "{\"reload\":0,\"auto\":false,\"find_mistakes\":$find,\"watch\":[${ids#,}]}" > "$helper/request.json"
HOME="$dir/home" "$editor" --headless --path "$dir/project" --export-pack Linux "$dir/game.pck" >"$dir/export.log" 2>&1 || cat "$dir/export.log"
cp "$template" "$dir/game"
chmod +x "$dir/game"
screen=
[ -n "${DISPLAY:-}" ] || screen="xvfb-run -a"
HOME="$dir/home" $screen "$dir/game" --rendering-driver opengl3 --audio-driver Dummy >"$dir/out.log" 2>&1 || echo "Exit code $?"
grep -E 'TIME|END|Loaded mod|WARN' "$dir/out.log" || cat "$dir/out.log"
echo "---- The log"
cat "$helper"/log-*.jsonl
