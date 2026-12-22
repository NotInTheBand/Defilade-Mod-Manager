#!/bin/sh
# Runs mods in a stand-in for the game, in a release build of Godot like the game's own,
# and shows what the watched run finds in them:
#   dev/ai/test/run.sh <Godot 4.7.1 editor> <release template> <unpacked DefiladeSE folder> [mod folder]...
# Set PLAIN=1 to run without the checks, and EDITOR=1 to run in the editor build.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
editor=$1 template=$2 se=$3
shift 3
[ $# -gt 0 ] || set -- "$here/mods/buggy"
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
mkdir -p "$dir/mods" "$dir/home" "$dir/project"
cp -r "$here/project/." "$dir/project"
cp -r "$se" "$dir/mods/DefiladeSE"
for mod in "$@"; do cp -r "$mod" "$dir/mods/"; done
HOME="$dir/home" "$editor" --headless --path "$dir/project" --export-pack Linux "$dir/game.pck" >"$dir/export.log" 2>&1 || cat "$dir/export.log"
if [ -n "${EDITOR:-}" ]; then cp "$editor" "$dir/game"; else cp "$template" "$dir/game"; fi
chmod +x "$dir/game"
if [ -z "${PLAIN:-}" ]; then
  cp -r "$here/../watch" "$dir/mods/dmm_watch"
  node "$here/../watch/weave.mjs" "$@" > "$dir/mods/dmm_watch/woven.json"
fi
if [ -n "${EDITOR:-}" ]; then set -- --path "$dir/project"; else set --; fi
HOME="$dir/home" "$dir/game" --headless "$@" >"$dir/out.log" 2>&1 || echo "Exit code $?"
cat "$dir/out.log"
echo "---- watch.jsonl"
cat "$dir/mods/dmm_watch/watch.jsonl" 2>/dev/null || true
[ -z "${KEEP:-}" ] || cp -r "$dir/." "$KEEP"
