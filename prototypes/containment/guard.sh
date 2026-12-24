#!/bin/bash
# guard.sh <output.dll>: builds the guard in ../guard, with its doors, for the trial.
set -e
${CXX:-g++} -std=c++17 -O2 -Wno-cast-function-type -shared -static -o "$1" "$(dirname "$0")/../guard/guard.cpp" \
  -lws2_32 -lshell32 -lole32 -lgdi32 -liphlpapi
