#!/bin/sh
# Tries completion for mods with Godot's language server and the made-up game:
#   dev/standin/completion/run.sh <Godot 4.7.1 editor> <unpacked DefiladeSE folder>
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'kill $server 2>/dev/null || true; rm -rf "$dir"' EXIT
mkdir -p "$dir/home"
cp -r "$here/../pretend" "$dir/project"
# The real game's scripts have names of their own, such as Game and Soldier. Mods use them.
sed -i '1i class_name Game' "$dir/project/scripts/core/game.gd"
sed -i '1i class_name Soldier' "$dir/project/scripts/units/soldier.gd"
{ echo "class_name DefiladeAPI"; cat "$2/core/DefiladeAPI.gd"; } > "$dir/project/defilade_api.gd"
export HOME="$dir/home"
timeout 60 "$1" --headless --editor --path "$dir/project" --lsp-port 6011 > "$dir/log" 2>&1 & server=$!
timeout 50 python3 "$here/try.py" 6011 "$dir/project" || tail "$dir/log"
