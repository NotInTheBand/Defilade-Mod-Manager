#!/bin/sh
# Takes the place of xdg-open for play.mjs: starts the made-up game as Steam would, and writes down every
# other address instead of opening it.
echo "$1" >>"$DMM_STEAM/opened.txt"
case "$1" in
  steam://rungameid/*) set -- ;;
  steam://joinlobby/*) set -- -- +connect_lobby "$(echo "$1" | cut -d/ -f5)" ;;
  *) exit 0 ;;
esac
export XDG_DATA_HOME="$DMM_ROAMING"
cd "$DMM_GAME"
nohup ./Defilade.exe --rendering-driver opengl3 --audio-driver Dummy --position 0,0 "$@" >>"$DMM_STEAM/game.log" 2>&1 &
