#!/bin/sh
# Three copies of the made-up game whose players change their mods at random, in the lobby and during
# matches (project/random.gd). About a minute for each two seeds.
#   dev/lobby/random.sh <Godot 4.7.1 editor> <release template> <unpacked DefiladeSE folder> [seed...]
# MODS=<folder> takes other mods than the made-up ones, such as real ones.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
cargo build -q --manifest-path "$here/../../Cargo.toml" -p dmm-core --features lobby-mods --example lobby_mods
cp "${CARGO_TARGET_DIR:-$here/../../target}/debug/examples/lobby_mods" "$dir/put"
cp -r "$here/project" "$dir/project"
HOME="$dir/home" "$1" --headless --path "$dir/project" --export-pack Linux "$dir/game.pck" >"$dir/export.log" 2>&1 || cat "$dir/export.log"
template=$2
loader=$3
shift 3
[ $# -gt 0 ] || set -- 1 2
unset XDG_DATA_HOME
bad=0
one() {
  at="$dir/$1"
  mkdir -p "$at/sync" "$at/tmp"
  for me in 21 22 23; do
    mkdir -p "$at/$me/home/.local/share/godot/app_userdata"
    ln "$template" "$at/$me/game" 2>/dev/null || cp "$template" "$at/$me/game"
    chmod +x "$at/$me/game"
    ln "$dir/game.pck" "$at/$me/game.pck"
    cp -r "${MODS:-$here/mods}" "$at/$me/mods"
    cp -r "$loader" "$at/$me/mods/DefiladeSE"
    touch "$at/$me/Defilade.exe" "$at/$me/Defilade.pck"
    APPDATA="$at/$me/appdata" "$dir/put" "$at/$me"
    mkdir "$at/$me/ours" "$at/$me/tried"
    cp "$at/$me/mods/dmm_lobby/"*.gd "$at/$me/ours"
    sed -i 's/^const PATIENCE_MS := .*/const PATIENCE_MS := 3000/' "$at/$me/mods/dmm_lobby/main.gd"
    # The pop-up works without a screen as well, and is pressed here.
    sed -i 's/^\tif DisplayServer.get_name() != "headless":/\tif true:/' "$at/$me/mods/dmm_lobby/asking.gd"
    cp "$at/$me/mods/dmm_lobby/"*.gd "$at/$me/tried"
  done
  for me in 21 22 23; do
    HOME="$at/$me/home" APPDATA="$at/$me/appdata" TMPDIR="$at/tmp" timeout 100 "$at/$me/game" --headless -- --who=random --me=$me --seed=$1 --sync="$at/sync" --put="$dir/put" >"$at/$me.log" 2>&1 &
  done
  wait
  for me in 21 22 23; do
    if grep -q '^random: All good' "$at/$me.log"; then echo "ok      seed $1, player $me"; else
      echo "FAILED  seed $1, player $me"
      grep -E "FAILED|SCRIPT ERROR" "$at/$me.log" | head -8
      touch "$dir/bad"
    fi
    [ -z "${KEEP:-}" ] || cp "$at/$me.log" "$KEEP/$1-$me.log"
  done
}
while [ $# -gt 0 ]; do
  one "$1" & 
  [ $# -lt 2 ] || { shift; one "$1" & }
  shift
  wait
done
[ ! -e "$dir/bad" ]
