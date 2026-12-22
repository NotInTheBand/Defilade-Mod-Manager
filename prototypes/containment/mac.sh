#!/bin/bash
# mac.sh <folder with Godot.app>: the same small game without the fence and with it.
export REAL_HOME=$HOME GAME=$HOME/lib/game SAVE="$HOME/Library/Application Support/Godot/app_userdata/FenceTest"
mkdir -p "$GAME" "$SAVE" ~/Documents ~/Desktop
echo x > ~/Documents/secret.txt
cp -R "$1/Godot.app" godot "$GAME/"
clang -dynamiclib -arch arm64 -arch x86_64 mac.c -o "$GAME/godot/containment.dylib"
mkdir "$GAME/godot/.godot" && echo res://shim.gdextension > "$GAME/godot/.godot/extension_list.cfg"
for LABEL in open fenced; do
	export LABEL
	echo "===== $LABEL"
	if [ $LABEL = open ]; then h=; else h=$HOME; fi
	rm -f ~/Desktop/y.txt
	FENCE=$h perl -e 'alarm 90; exec @ARGV' "$GAME/Godot.app/Contents/MacOS/Godot" --path "$GAME/godot" --rendering-method gl_compatibility > log.txt 2>&1
	echo "exit $? (7 is right)"
	cat "$SAVE/report-$LABEL.txt" || tail -30 log.txt
	tail -5 "$SAVE/second-$LABEL.log"
	grep -iE 'error|denied|fence' log.txt | head
done
