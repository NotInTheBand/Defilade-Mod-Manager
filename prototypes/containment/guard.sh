#!/bin/bash
# guard.sh <output.dll>: builds the other experiment's script guard for the trial.
# guard.patch only sets the game's save folder and where the log goes.
set -e
commit=ae5dd6cee3c5b353f8c0cd29ee47e5c6f688bd46
dir=$(mktemp -d)
git fetch -q --depth 1 origin $commit
git show $commit:prototypes/script-guard/guard.cpp > "$dir/guard.cpp"
patch -s "$dir/guard.cpp" guard.patch
${CXX:-g++} -std=c++17 -O2 -Wno-cast-function-type -shared -static -o "$1" "$dir/guard.cpp" -lws2_32 -lshell32
