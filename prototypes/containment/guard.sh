#!/bin/bash
# guard.sh <output.dll>: builds the other experiment's script guard for the trial.
# Only two things differ: the game's save folder and where the log goes.
set -e
commit=ba2dff94f467112a497628b2b7395d0f947a1685
git fetch -q --depth 1 origin $commit
git show $commit:prototypes/script-guard/guard.cpp > /tmp/guard.cpp
sed -i 's/app_userdata\\\\GuardTest/app_userdata\\\\Defilade/; s/g_logfile = g_game + L"\\\\dmm-guard.log";/GetEnvironmentVariableW(L"DMM_GUARD_LOG", b, 32768); g_logfile = b;/' /tmp/guard.cpp
grep -q 'app_userdata\\\\Defilade' /tmp/guard.cpp && grep -q DMM_GUARD_LOG /tmp/guard.cpp
${CXX:-g++} -std=c++17 -O2 -Wno-cast-function-type -shared -static -o "$1" /tmp/guard.cpp -lws2_32 -lshell32
