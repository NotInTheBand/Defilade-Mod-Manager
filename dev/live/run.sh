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
cp -r "$here/mods/plain" "$here/mods/switched" "$here/mods/paged" "$here/mods/needy" "$here/../../docs/example_page_mod" "$dir/mods"
cp -r "$here/mods/late" "$here/mods/child" "$here/mods/broken" "$here/mods/looks" "$here/mods/rules" "$here/mods/messy" "$here/mods/half" "$here/mods/parts" "$here/mods/share_a" "$here/mods/share_b" "$here/mods/share_c" "$here/mods/share_d" "$dir/mods_disabled"
cp -r "$here/mods/late" "$dir/mods_disabled/lobbied"
sed -i 's/late/lobbied/g' "$dir/mods_disabled/lobbied/"*
cp -r "$here/mods/late" "$dir/mods_disabled/percent"
sed -i 's/late/percent/g' "$dir/mods_disabled/percent/"*
cp "$here/../../crates/dmm-core/live/"*.gd "$dir/mods/dmm_live"
echo '{"id": "dmm_live", "priority": -1500000}' > "$dir/mods/dmm_live/mod.json"
cp -r "$dir/mods" "$dir/mods_first"
unset XDG_DATA_HOME
cp "$2" "$dir/game"
chmod +x "$dir/game"
screen=
[ -n "${DISPLAY:-}" ] || screen="xvfb-run -a"
code=0
try() {
  HOME="$dir/home" "$1" --headless --path "$dir/project" --export-pack Linux "$dir/game.pck" >"$dir/export.log" 2>&1 || cat "$dir/export.log"
  now=0
  HOME="$dir/home" $screen timeout 60 "$dir/game" --rendering-driver opengl3 --audio-driver Dummy >"$dir/out.log" 2>&1 || now=$?
  grep -E '^(ok|FAILED|All good|[0-9]+ failed|DefiladeSE)' "$dir/out.log" || true
  [ "$now" = 0 ] || { code=$now; echo "Exit code $now"; grep -iE 'error' "$dir/out.log" | head -20; }
}
try "$1"
echo "And after an update of the game that renamed something:"
[ -d "$dir/mods_disabled/late" ] || mv "$dir/mods/late" "$dir/mods_disabled"
rm -rf "$dir/mods"
mv "$dir/mods_first" "$dir/mods"
sed -i 's/^var state/var phase/' "$dir/project/scripts/core/net_lobby.gd"
try "$1"
exit "$code"
