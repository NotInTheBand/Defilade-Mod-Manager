#!/bin/sh
# Tries the helper that loads a mod into the running game (crates/dmm-core/live) in a release
# build of Godot like the game's own, with DefiladeSE and a stand-in for the game:
#   dev/live/run.sh <Godot 4.7.1 editor> <release template> <unpacked DefiladeSE folder>
# DefiladeSE isn't in this repository. Needs a screen, or xvfb-run. Everything happens in a
# temporary folder.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
user="$dir/home/.local/share/godot/app_userdata/Load now test"
mkdir -p "$dir/mods/dmm_live" "$dir/mods_disabled" "$user"
echo '{"disabled_mods": ["switched"]}' > "$user/defiladese_config.json"
cp -r "$here/project" "$dir/project"
cp -r "$3" "$dir/mods/DefiladeSE"
cp -r "$here/mods/plain" "$here/mods/switched" "$here/mods/paged" "$here/../../docs/example_page_mod" "$dir/mods"
cp -r "$here/mods/late" "$here/mods/child" "$here/mods/broken" "$dir/mods_disabled"
cp "$here/../../crates/dmm-core/live/main.gd" "$dir/mods/dmm_live"
echo '{"id": "dmm_live", "priority": -1500000}' > "$dir/mods/dmm_live/mod.json"
unset XDG_DATA_HOME
HOME="$dir/home" "$1" --headless --path "$dir/project" --export-pack Linux "$dir/game.pck" >"$dir/export.log" 2>&1 || cat "$dir/export.log"
cp "$2" "$dir/game"
chmod +x "$dir/game"
screen=
[ -n "${DISPLAY:-}" ] || screen="xvfb-run -a"
code=0
HOME="$dir/home" $screen timeout 60 "$dir/game" --rendering-driver opengl3 --audio-driver Dummy >"$dir/out.log" 2>&1 || code=$?
grep -E '^(ok|FAILED|All good|[0-9]+ failed|DefiladeSE)' "$dir/out.log" || true
[ "$code" = 0 ] || { echo "Exit code $code"; grep -iE 'error' "$dir/out.log" | head -20; }
exit "$code"
