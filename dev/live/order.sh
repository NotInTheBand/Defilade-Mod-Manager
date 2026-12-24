#!/bin/sh
# Loads mods that clash into a running stand-in for the game and takes them out, at random, with the real
# code of the manager. Each time, what they change has to come to the same as after a restart, whatever came
# first, or the manager has to advise one. Two players at once:
#   dev/live/order.sh <Godot 4.7.1 editor> <release template> <unpacked DefiladeSE folder> [seconds] [seed] [f9]
# With f9, mods are also switched off and on in the game's own menu. Linux only, needs xvfb-run.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$here/../..
secs=${4:-40}
first=${5:-1}
cargo build -q --manifest-path "$root/Cargo.toml" -p dmm-core --example live_order
try=${CARGO_TARGET_DIR:-$root/target}/debug/examples/live_order
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cp -r "$here/project" "$dir/project"
HOME="$dir/home" "$1" --headless --path "$dir/project" --export-pack Linux "$dir/game.pck" >"$dir/export.log" 2>&1 || cat "$dir/export.log"
play() {
  player=$dir/$1
  user="$player/home/.local/share/godot/app_userdata/Load now test"
  mkdir -p "$player/mods/dmm_live" "$user"
  cp -r "$3" "$player/mods/DefiladeSE"
  cp -r "$here/mods/plain" "$player/mods"
  cp "$root"/crates/dmm-core/live/*.gd "$player/mods/dmm_live"
  echo '{"id": "dmm_live", "name": "Load now", "version": "1", "author": "Defilade Mod Management", "description": "Lets Defilade Mod Management load a mod while Defilade runs. Only here while you play.", "priority": -1500000, "entry": "main.gd"}' > "$player/mods/dmm_live/mod.json"
  # Only one of the two has a mod that can't be taken out.
  "$try" "$player" make "$([ $(($1 % 2)) = 0 ] || echo held)"
  cp "$2" "$player/Defilade.exe"
  cp "$dir/game.pck" "$player/Defilade.pck"
  HOME="$player/home" XDG_DATA_HOME= xvfb-run -a "$player/Defilade.exe" --rendering-driver opengl3 --audio-driver Dummy -- random "$5" "$1" >"$player/out.log" 2>&1 &
  sleep 4
  code=0
  "$try" "$player" "$user/defiladese_config.json" "$1" "$4" || code=$?
  pkill -f "$player/Defilade.exe" || true
  return $code
}
play "$first" "$2" "$3" "$secs" "${6:-}" &
one=$!
play $((first + 1)) "$2" "$3" "$secs" "${6:-}" &
two=$!
code=0
wait $one || code=1
wait $two || code=1
exit $code
