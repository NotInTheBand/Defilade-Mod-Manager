#!/bin/sh
# One way, on a screen of its own. For run.sh.
number=$(mktemp)
Xvfb -displayfd 3 -screen 0 1600x1000x24 -nolisten tcp 3>"$number" 2>/dev/null &
screen=$!
while [ ! -s "$number" ]; do sleep 0.1; done
export DISPLAY=:$(cat "$number")
rm "$number"
openbox >/dev/null 2>&1 &
code=0
timeout ${WAY_TIME:-150} node "$(dirname "$0")/play.mjs" || code=$?
[ $code != 124 ] || echo "FAILED  took too long"
kill $screen
wait $screen
exit $code
