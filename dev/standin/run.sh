#!/bin/sh
# Plays a pretend battle with mods and lists their mistakes and what they leave behind:
#   dev/standin/run.sh <Godot 4.7.1 editor> <unpacked DefiladeSE folder> [<dump.json> [<mod folder>...]]
# Without a dump, one is made from the small made-up game in `pretend`. DefiladeSE isn't in
# this repository. Everything happens in a temporary folder.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
mkdir -p "$dir/mods" "$dir/home"
cp "$1" "$dir/godot"; chmod +x "$dir/godot"
cp -r "$2" "$dir/mods/DefiladeSE"
cp -r "$here/pretend" "$here/project" "$dir/"
export HOME="$dir/home"
dump=${3:-}
[ "$#" -ge 3 ] && shift 3 || shift "$#"
if [ -z "$dump" ]; then
	"$dir/godot" --headless --path "$dir/pretend" > "$dir/dump.log" 2>&1
	dump=$dir/mods/DefiladeSE/dumps/defilade_api_dump.json
fi
"$dir/godot" --headless --path "$dir/project" --script make.gd -- "$dump" 2>&1 | tail -n 1
[ "$#" -gt 0 ] || set -- "$here"/mods/*
for mod in "$@"; do cp -r "$mod" "$dir/mods/"; done
timeout 90 "$dir/godot" --headless --path "$dir/project" > "$dir/out.log" 2>&1 || echo "Stopped with code $?"
sed -n '/^== Mods/,$p' "$dir/out.log"
[ -z "${KEEP:-}" ] || cp "$dir/out.log" "$KEEP"
