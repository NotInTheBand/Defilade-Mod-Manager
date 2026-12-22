#!/bin/bash
# guard.sh <output.dll>: builds the other experiment's script guard for the trial.
# guard.patch sets the game's save folder and where the log goes, and makes it open files with
# the C library the game itself uses.
set -e
commit=ba2dff94f467112a497628b2b7395d0f947a1685
dir=$(mktemp -d)
git fetch -q --depth 1 origin $commit
git show $commit:prototypes/script-guard/guard.cpp > "$dir/guard.cpp"
patch -s "$dir/guard.cpp" guard.patch
${CXX:-g++} -std=c++17 -O2 -Wno-cast-function-type -shared -static -o "$1" "$dir/guard.cpp" -lws2_32 -lshell32
