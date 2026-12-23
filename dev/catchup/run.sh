#!/bin/sh
# Tries the window for getting missing mods in a lobby (crates/dmm-core/lobby/catchup.gd):
#   dev/catchup/run.sh <Godot 4.7.1> [folder for pictures]
# Needs a screen, or xvfb-run. Everything else happens in a temporary folder.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cp -r "$here/project" "$dir/project"
mkdir "$dir/mod"
screen=
[ -n "${DISPLAY:-}" ] || screen="xvfb-run -a"
code=0
HOME="$dir" $screen timeout 60 "$1" --path "$dir/project" --rendering-driver opengl3 --audio-driver Dummy \
	-- "$dir/mod" "$here/../../crates/dmm-core/lobby/catchup.gd" "$here/list-example.txt" ${2:+"$2"} >"$dir/out.log" 2>&1 || code=$?
grep -E '^(ok|FAILED|All good|[0-9]+ failed|SCRIPT ERROR|   at)' "$dir/out.log" || true
grep -q 'closes when the manager asks' "$dir/out.log" || code=1
exit "$code"
