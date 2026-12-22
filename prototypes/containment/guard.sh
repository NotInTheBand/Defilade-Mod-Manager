#!/bin/bash
# guard.sh <output.dll>: builds the other experiment's script guard for the trial.
set -e
commit=9ca2deffb202d43c39d5b0ce1695da0a73926064
dir=$(mktemp -d)
git fetch -q --depth 1 origin $commit
git show $commit:prototypes/script-guard/guard.cpp > "$dir/guard.cpp"
${CXX:-g++} -std=c++17 -O2 -Wno-cast-function-type -shared -static -o "$1" "$dir/guard.cpp" -lws2_32 -lshell32
