#!/bin/sh
# Tries mods in agreed lobbies (crates/dmm-core/lobby, only in development builds) with three
# copies of a made-up game on this PC, in a release build of Godot like the game's own, with DefiladeSE:
# First a match by address, then one from a normal lobby whose battle runs in a process of its own.
#   dev/lobby/run.sh <Godot 4.7.1 editor> <release template> <unpacked DefiladeSE folder>
# DefiladeSE isn't in this repository. Everything happens in a temporary folder.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
mkdir -p "$dir/sync" "$dir/tmp"
cargo build -q --manifest-path "$here/../../Cargo.toml" -p dmm-core --features lobby-mods --example lobby_mods
put=${CARGO_TARGET_DIR:-$here/../../target}/debug/examples/lobby_mods
cp -r "$here/project" "$dir/project"
# A release build runs scripts that the editor's Godot refuses, and says nothing.
for script in "$here"/../../crates/dmm-core/lobby/*.gd; do
  HOME="$dir/home" "$1" --headless --check-only --script "$(realpath "$script")" >"$dir/check.log" 2>&1 || { cat "$dir/check.log"; exit 1; }
done
HOME="$dir/home" "$1" --headless --path "$dir/project" --export-pack Linux "$dir/game.pck" >"$dir/export.log" 2>&1 || cat "$dir/export.log"
for who in host friend stranger window pal; do
  mkdir -p "$dir/$who/home"
  cp "$2" "$dir/$who/game"
  chmod +x "$dir/$who/game"
  cp "$dir/game.pck" "$dir/$who/game.pck"
  cp -r "$here/mods" "$dir/$who/mods"
  cp -r "$3" "$dir/$who/mods/DefiladeSE"
  # What tells the manager that this is the game's folder.
  touch "$dir/$who/Defilade.exe" "$dir/$who/Defilade.pck"
  # What a Mac leaves in a zip.
  printf '\000\005' > "$dir/$who/mods/looks/._main.gd"
done
for who in friend pal; do echo '# newer' >> "$dir/$who/mods/differs/main.gd"; done
# Theirs come from GitHub, on Windows and by way of a Mac. They are still the same mods.
for who in friend pal; do
  for mod in "$dir/$who"/mods/*/main.gd; do
    sed -i "s/\$/$(printf '\r')/" "$mod"
    printf '\0\005\026\007' > "$(dirname "$mod")/._main.gd"
  done
done
for who in host friend window pal; do
  APPDATA="$dir/$who/appdata" "$put" "$dir/$who"
  # So that nobody waits long for the one who never answers.
  sed -i 's/^const PATIENCE_MS := .*/const PATIENCE_MS := 3000/' "$dir/$who/mods/dmm_lobby/main.gd"
done
unset XDG_DATA_HOME
# The battle's process is the same game with the same mods as its window.
go() {
  for who in "$@"; do
    (
      code=0
      place=$who
      [ $who = battle ] && place=window
      HOME="$dir/$place/home" TMPDIR="$dir/tmp" timeout 250 "$dir/$place/game" --headless -- --who=$who --sync="$dir/sync" >"$dir/$who.log" 2>&1 || code=$?
      echo $code >"$dir/$who.code"
    ) &
  done
  wait
  for who in "$@"; do
    grep -E "^(ok|FAILED|$who:)|SCRIPT ERROR|Parse Error" "$dir/$who.log" || true
    [ "$(cat "$dir/$who.code")" = 0 ] || { bad=1; echo "$who ended with $(cat "$dir/$who.code")"; tail -20 "$dir/$who.log"; }
  done
}
bad=0
# Both matches at once. They share nothing but the folder for temporary files.
go host friend stranger window battle pal
# Answers stay for somebody whose game crashed; the next match overwrites them.
[ -z "$(ls "$dir/tmp/dmm-lobby" 2>/dev/null | grep -v '\.answer$')" ] || { bad=1; echo "FAILED  files were left behind"; }
exit $bad
