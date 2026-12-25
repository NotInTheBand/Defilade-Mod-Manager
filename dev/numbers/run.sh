#!/bin/sh
# Lets the helper that reads the game's numbers run in a stand-in game with made-up ones,
# exported and started with a release build as Defilade is:
#   dev/numbers/run.sh <Godot 4.7.1 editor> <its Linux release template> [<where to keep the lists>]
# It doesn't need DefiladeSE: scripts/core/game.gd does the little that the helper asks of it.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
export HOME="$dir/home" DMM_NUMBERS_TEST="$dir/mod"
mkdir -p "$HOME" "$dir/mod"
cp -r "$here/project" "$dir/project"
cp "$here"/../../crates/dmm-core/numbers/*.gd "$dir/mod/"
"$1" --headless --path "$dir/project" --import >/dev/null 2>&1
"$1" --headless --path "$dir/project" --export-pack Linux "$dir/game.pck" >/dev/null 2>&1
cp "$2" "$dir/game"
chmod +x "$dir/game"
timeout 60 "$dir/game" --headless > "$dir/log" 2>&1 || true
python3 "$here/check.py" "$dir/mod" "$dir/log"
[ -z "${3:-}" ] || cp "$dir"/mod/m*.json "$3/"
