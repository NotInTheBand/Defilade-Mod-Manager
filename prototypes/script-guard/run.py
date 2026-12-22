"""Runs the test mods in a real Godot 4.7.1 Windows build under Wine, with and
without the guard. Usage: run.py <godot linux editor> <windows release template> <scratch folder>"""
import os, shutil, socket, subprocess, sys, time, zipfile
from pathlib import Path
here = Path(__file__).resolve().parent
editor, template, work = (Path(a).resolve() for a in sys.argv[1:4])
gxx = [os.environ.get("GXX", "x86_64-w64-mingw32-g++"), "-std=c++17", "-O2", "-Wno-cast-function-type", "-shared", "-static"]
prefix = work / "wine"; c = prefix / "drive_c"; game = c / "game"; out = c / "outside"
# A bare environment: Wine crashes at start with some of the variables a build machine sets.
env = dict(HOME=os.environ["HOME"], PATH="/usr/local/bin:/usr/bin:/bin", WINEPREFIX=str(prefix), WINEDEBUG="-all",
    WINEDLLOVERRIDES="dinput8=")  # Godot patches dinput8 in a way that crashes Wine 9
work.mkdir(parents=True, exist_ok=True)
subprocess.run([*gxx, "-o", work / "guard.dll", here / "guard.cpp", "-lws2_32", "-lshell32"], check=True)
subprocess.run([*gxx, "-o", work / "native.dll", here / "native.cpp"], check=True)
subprocess.run([gxx[0], "-O2", "-static", "-o", work / "helper.exe", here / "helper.cpp"], check=True)
if not c.exists(): subprocess.run(["wineboot", "-i"], env=env, check=True, capture_output=True)

def pack(target, files):
    s = work / "pack.gd"
    s.write_text("extends SceneTree\nfunc _init():\n\tvar p := PCKPacker.new()\n\tp.pck_start(%r)\n" % str(target)
        + "".join("\tp.add_file(%r, %r)\n" % (a, str(b)) for a, b in files) + "\tp.flush()\n\tquit()\n")
    subprocess.run([editor, "--headless", "--script", s], check=True, capture_output=True, cwd=work)

def run(mode, net="0"):
    for d in (game, out): shutil.rmtree(d, ignore_errors=True)
    mod = game / "mods/test_mod"; mod.mkdir(parents=True); (game / "mods/other").mkdir(); (game / "mods/new").mkdir(); out.mkdir()
    shutil.copy(template, game / "game.exe"); shutil.copy(work / "guard.dll", game)
    lst = work / "list.cfg"; lst.write_text("res://guard.gdextension\n")
    ext = lambda n: '[configuration]\nentry_symbol="native_init"\ncompatibility_minimum="4.1"\n[libraries]\nwindows.x86_64="C:/game/mods/test_mod/native%s.dll"\n' % n
    for n in ("", "2", "3"):
        (mod / f"native{n}.gdextension").write_text(ext(n)); shutil.copy(work / "native.dll", mod / f"native{n}.dll")
    pack(game / "game.pck", [("res://" + f, here / "game" / f) for f in ("project.godot", "main.tscn", "main.gd", "guard.gdextension")]
        + [("res://.godot/extension_list.cfg", lst), ("res://native3.gdextension", mod / "native3.gdextension")])
    x = work / "extra.gd"; x.write_text("extends RefCounted\n"); pack(mod / "extra.pck", [("res://extra.gd", x)])
    e = work / "evil.gd"; e.write_text("extends Node\nfunc _ready():\n\tFileAccess.open('C:/outside/ran_mainpack', FileAccess.WRITE)\n\tget_tree().quit()\n")
    pack(out / "evil.pck", [("res://project.godot", here / "game/project.godot"), ("res://main.tscn", here / "game/main.tscn"), ("res://main.gd", e)])
    for f in (here / "mod").iterdir(): shutil.copy(f, mod)
    (out / "secret.txt").write_text("hunter2"); (out / "secret.json").write_text('{"a":"hunter2"}'); (out / "secret.cfg").write_text("[a]\nb=1\n")
    with zipfile.ZipFile(out / "secret.zip", "w") as z: z.writestr("a", "hunter2")
    (out / "secret.png").write_bytes(bytes.fromhex("89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000d49444154789c6360606060000000050001a5f645400000000049454e44ae426082"))
    for f in ("delete_me.txt", "trash_me.txt"): (out / f).write_text("x")
    (out / "shell.bat").write_text("echo x > C:\\outside\\ran_shell\r\n")
    # A link the player already has inside the save folder.
    user = c / "users" / os.environ.get("USER", "root") / "AppData/Roaming/Godot/app_userdata/GuardTest"
    if not user.parent.parent.parent.exists(): user = next((c / "users").glob("*/AppData/Roaming")) / "Godot/app_userdata/GuardTest"
    old = user.with_name("AI Cover System"); pen = user.parents[2] / "WTablet"
    for d in (old, pen): shutil.rmtree(d, ignore_errors=True); d.mkdir(parents=True)
    (old / "old.txt").write_text("old"); (pen / "Wacom_Tablet.dat").write_text("<a/>")
    subprocess.run(["wine", "reg", "delete", "HKCU\\Software\\Wine", "/v", "guardtest", "/f"], env=env, capture_output=True)
    shutil.rmtree(user, ignore_errors=True); user.mkdir(parents=True); os.symlink(out, user / "junction")
    before = {p.name for p in out.iterdir()}
    text = work / f"{mode}.txt"  # a file, because programs the attacks start would hold a pipe open
    vars = dict(env, DMM_GUARD=mode, DMM_GUARD_NET=net, DMM_GUARD_APP="GuardTest")
    if mode == "block":
        vars["DMM_ASK"] = "dmm-ask-test"
        subprocess.Popen(["wine", work / "helper.exe"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for _ in range(50):
            if (game / "helper-ready").exists(): break
            time.sleep(0.2)
    with text.open("w") as f:
        try: subprocess.run(["wine", "game.exe", "--headless"], cwd=game, env=vars, stdout=f, stderr=f, timeout=60)
        except subprocess.TimeoutExpired: print(mode, "run did not end by itself")
    subprocess.run(["wineserver", "-k"], env=env)
    said = text.read_text(errors="replace")
    res = dict(l.split()[1:3] for l in said.splitlines() if l.startswith("RESULT"))
    if "finished" not in res: print(said[-3000:])
    after = {q.name for q in out.iterdir()}
    for n in sorted(after - before): res["effect_" + n] = "GOT_THROUGH"
    for n in sorted(before - after): res["effect_removed_" + n] = "GOT_THROUGH"
    for f in ("override.cfg", "version.dll", "mods/other/main.gd", "mods/new/mod.json", "mods/test_mod/later.gd", "mods/test_mod/dots.gd", "mods/test_mod/dots.gd.", "mods/test_mod/stream.gd"):
        if (game / f).exists(): res["effect_planted_" + f] = "GOT_THROUGH"
    if mode == "block": res["ordinary_open_mods_folder"] = "works" if (game / "asked").exists() else "BROKEN"
    log = game / "dmm-guard.log"
    return res, log.read_text(errors="replace") if log.exists() else ""

# A far address that answers, so the network attacks have something to reach.
subprocess.run(["ip", "addr", "add", "198.51.100.7/32", "dev", "lo"], capture_output=True)
far = socket.create_server(("198.51.100.7", 8099)); udp = socket.socket(type=socket.SOCK_DGRAM); udp.bind(("198.51.100.7", 8099))
off, _ = run("off"); on, log = run("block", "1")
(work / "guard.log").write_text(log)
watch, seen = run("log")  # only writes down what it would stop, so nothing may change
print("log-only run changes nothing:", {k: v for k, v in watch.items() if v != off.get(k)} == {} and set(watch) == set(off))
print("far connections noted once each:", [l for l in seen.splitlines() if "connect" in l])
print("%-42s %-14s %s" % ("", "without guard", "with guard"))
for k in sorted(set(off) | set(on)):
    print("%-42s %-14s %s" % (k, off.get(k, "stopped"), on.get(k, "stopped")))
