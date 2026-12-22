#!/bin/bash
# guard.sh <output.dll>: builds the other experiment's script guard for the trial.
set -e
commit=64694d07535ea83cb614b0bfff2ff2cffb8417ef
dir=$(mktemp -d)
git fetch -q --depth 1 origin $commit
git show $commit:prototypes/script-guard/guard.cpp > "$dir/guard.cpp"
${CXX:-g++} -std=c++17 -O2 -Wno-cast-function-type -shared -static -o "$1" "$dir/guard.cpp" -lws2_32 -lshell32
