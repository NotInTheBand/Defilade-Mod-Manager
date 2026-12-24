#!/bin/bash
# What "linux.sh %command%" as Steam's launch option would do, tried with a stand-in for Proton
# that makes its own container inside this one, as Steam's runtime does.
set -e
root=$(mktemp -d); export HOME=$root/home
steam=$HOME/.local/share/Steam
game=$steam/steamapps/common/Defilade pfx=$steam/steamapps/compatdata/5246700
mkdir -p "$game/mods" "$pfx/pfx" "$HOME"/{Documents,.ssh,.config/autostart,.steam} "$steam/config"
echo x | tee "$game/g" "$pfx/s" "$HOME/Documents/secret" "$HOME/.ssh/id" "$steam/config/login" >/dev/null
cat > "$game/probe" <<'P'
try() { if (eval "$2") >/dev/null 2>&1; then echo "$1: YES"; else echo "$1: no"; fi; }
cd /
try "need  read game" "cat '$GAME/g'"
try "need  write mods folder" "echo x > '$GAME/mods/n'"
try "need  write save" "echo x > '$PFX/s'"
try "need  internet" "timeout 5 bash -c '</dev/tcp/${NET%:*}/${NET#*:}'"
try "need  Steam's shared memory" "test -e /dev/shm/$SHM"
try "need  a container inside" "bwrap --dev-bind / / --unshare-pid true"
try "stop  read Documents" "cat $HOME/Documents/secret"
try "stop  read SSH keys" "cat $HOME/.ssh/id"
try "stop  read Steam's sign-in" "cat $HOME/.local/share/Steam/config/login"
try "stop  write autostart" "echo x > $HOME/.config/autostart/x.desktop"
try "stop  reach programs through D-Bus" "test -S \$XDG_RUNTIME_DIR/bus"
try "info  see other processes" "kill -0 $VICTIM"
P
export GAME=$game PFX=$pfx SHM=fence-$$ XDG_RUNTIME_DIR=$root/run
mkdir -p "$XDG_RUNTIME_DIR"; echo x > /dev/shm/$SHM
python3 -c "import socket,time;s=socket.socket(socket.AF_UNIX);s.bind('$XDG_RUNTIME_DIR/bus');s.listen();time.sleep(60)" & bus=$!
python3 -m http.server 47333 --bind 127.0.0.1 >/dev/null 2>&1 & web=$!
sleep 60 & export VICTIM=$! NET=127.0.0.1:47333
trap 'kill $bus $web $VICTIM; rm -rf "$root" /dev/shm/$SHM' EXIT
sleep 1
echo "===== open"; bash "$game/probe"
echo "===== fenced"
bwrap --dev-bind / / --tmpfs "$HOME" --tmpfs "$XDG_RUNTIME_DIR" \
	--bind "$game" "$game" --bind "$pfx" "$pfx" --die-with-parent bash "$game/probe"
