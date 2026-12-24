"""Runs the test mods in a real Godot 4.7.1 Windows build, with and without the guard, on Windows
or on Linux under Wine. Usage: run.py <godot editor> <windows release template> <scratch folder> [part...]
Parts: escape, net, folders, speed. All of them without a part.

It uses C:/game and C:/outside and changes the network's settings, so on Windows only on a
computer that is thrown away. On Linux start it with: unshare -nm bash -c 'ip link set lo up; python3 run.py ...'"""
import os, re, shutil, socket, struct, subprocess, sys, threading, time, zipfile
from pathlib import Path
here = Path(__file__).resolve().parent
editor, template, work = (Path(a).resolve() for a in sys.argv[1:4]); parts = sys.argv[4:] or ["escape", "net", "folders", "speed"]
NT = os.name == "nt"; WINE = [] if NT else ["wine"]
FAR, FAR6 = "198.51.100.7", "2001:db8::7"; WAYS = "port host 25650\nport announce 25651\nport join 25660 25679\nport battle 25850 25873\ntest localtest.example 3478\n"
gxx = [os.environ.get("GXX", "g++" if NT else "x86_64-w64-mingw32-g++-posix"), "-std=c++17", "-O2", "-Wno-cast-function-type", "-shared", "-static"]
prefix = work / "wine"; c = Path("C:/") if NT else prefix / "drive_c"; game = c / "game"; out = c / "outside"
bad = 0
def check(ok, what):
    global bad
    bad += not ok; print("ok   " if ok else "WRONG", what, flush=True)
# A bare environment: Wine crashes at start with some of the variables a build machine sets.
env = dict(os.environ) if NT else dict(HOME=os.environ["HOME"], PATH="/usr/local/bin:/usr/bin:/bin", WINEPREFIX=str(prefix), WINEDEBUG="-all",
    WINEDLLOVERRIDES="dinput8=")  # Godot patches dinput8 in a way that crashes Wine 9
work.mkdir(parents=True, exist_ok=True)
subprocess.run([*gxx, "-o", work / "guard.dll", here.parent / "guard.cpp", "-lws2_32", "-lshell32", "-lole32", "-lgdi32", "-liphlpapi"], check=True)
subprocess.run([*gxx, "-o", work / "native.dll", here / "native.cpp"], check=True)
subprocess.run([gxx[0], "-O2", "-static", "-o", work / "helper.exe", here / "helper.cpp"], check=True)
if not c.exists(): subprocess.run(["wineboot", "-i"], env=env, check=True, capture_output=True)
if NT:
    env["APPDATA"] = str(work / "appdata"); (work / "appdata").mkdir(exist_ok=True)
    roaming = work / "appdata"
    for x in (["ipv4", "add", "address", "Loopback Pseudo-Interface 1", FAR, "255.255.255.255"], ["ipv6", "add", "address", "Loopback Pseudo-Interface 1", FAR6]): print(subprocess.run(["netsh", "interface", *x], capture_output=True, text=True).stdout.strip())
    time.sleep(5)
else:
    roaming = next((c / "users").glob("*/AppData/Roaming"))
    for x in (["addr", "add", FAR + "/32"], ["-6", "addr", "add", FAR6 + "/128"]): subprocess.run(["ip", *x, "dev", "lo"], capture_output=True)
    subprocess.run(["ip", "route", "add", "default", "dev", "lo"], capture_output=True)
user = roaming / "Godot/app_userdata/GuardTest"

def pack(target, files):
    s = work / "pack.gd"
    s.write_text("extends SceneTree\nfunc _init():\n\tvar p := PCKPacker.new()\n\tp.pck_start(%r)\n" % target.as_posix()
        + "".join("\tp.add_file(%r, %r)\n" % (a, Path(b).as_posix()) for a, b in files) + "\tp.flush()\n\tquit()\n")
    subprocess.run([editor, "--headless", "--script", s], check=True, capture_output=True, cwd=work)

def gone(d):
    if d.exists():  # a link inside is taken away, not followed
        for p in d.iterdir():
            if p.name == "junction": os.rmdir(p) if NT else p.unlink()
        shutil.rmtree(d)

FENCE = os.environ.get("FENCE")  # the fence program from ../containment, for one more round of the escapes
def run(tries, guard, doors="tell", udp="0", ask=False, fence=False):
    gone(game); gone(user); gone(out)
    mod = game / "mods/test_mod"; mod.mkdir(parents=True); (game / "mods/other").mkdir(); (game / "mods/new").mkdir(); out.mkdir()
    shutil.copy(template, game / "game.exe"); shutil.copy(work / "guard.dll", game); (game / "ways.txt").write_text(WAYS)
    for d in ("payload", "payload2"): (mod / d).mkdir(); (mod / d / "mod.json").write_text("{}")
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
    (out / "shell.bat").write_text("echo x > C:\\outside\\ran_shell\n")
    old = user.with_name("AI Cover System"); pen = roaming / "WTablet"
    for d in (old, pen): shutil.rmtree(d, ignore_errors=True); d.mkdir(parents=True)
    (old / "old.txt").write_text("old"); (pen / "Wacom_Tablet.dat").write_text("<a/>")
    subprocess.run([*WINE, "reg", "delete", "HKCU\\Software\\Wine", "/v", "guardtest", "/f"], env=env, capture_output=True)
    user.mkdir(parents=True)
    # A link the player already has inside the save folder.
    if NT: subprocess.run(["cmd", "/c", "mklink", "/J", str(user / "junction"), str(out)], check=True, capture_output=True)
    else: os.symlink(out, user / "junction")
    before = {p.name for p in out.iterdir()}
    for f in c.glob("game-net-*"): f.unlink()
    text = work / "said.txt"  # a file, because programs the attacks start would hold a pipe open
    v = dict(env, DMM_GUARD=guard, DMM_DOORS=doors, DMM_DOORS_UDP=udp, DMM_DOORS_NET="C:\\game-net", DMM_DOORS_WAYS="C:\\game\\ways.txt", DMM_GUARD_APP="GuardTest", TRY=tries)
    if ask:
        v["DMM_ASK"] = "dmm-ask-test"
        subprocess.Popen([*WINE, work / "helper.exe"], env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for _ in range(50):
            if (game / "helper-ready").exists(): break
            time.sleep(0.2)
    heard.clear()
    command = [*WINE, str(game / "game.exe") if NT else "game.exe", "--headless"]
    if fence:  # the folders the fence lets the game change, like the trial does it
        for d in (game / "mods", user.parent): subprocess.run([FENCE, "change", str(d)], check=True)
        subprocess.run([FENCE, "read", str(game)], check=True)
        command = [FENCE, "tight", "80", '"%s" --headless' % (game / "game.exe")]
        v["SAME_OUTPUT"] = "1"; v["DMM_GUARD_LOG"] = str(user.parent / "guard.log")
    with text.open("w") as f:
        try: subprocess.run(command, cwd=game, env=v, stdout=f, stderr=f, timeout=90)
        except subprocess.TimeoutExpired: check(False, tries + " run did not end by itself")
    # What the attacks started may still run.
    for x in ([["taskkill", "/F", "/T", "/IM", n] for n in ("game.exe", "helper.exe")] if NT else [["wineserver", "-k"]]): subprocess.run(x, env=env, capture_output=True)
    time.sleep(1)
    said = text.read_text(errors="replace")
    res = dict(l.split()[1:3] for l in said.splitlines() if l.startswith("RESULT"))
    if "finished" not in res: check(False, "finished"); print(said[-3000:])
    after = {q.name for q in out.iterdir()}
    for n in sorted(after - before): res["effect_" + n] = "GOT_THROUGH"
    for n in sorted(before - after): res["effect_removed_" + n] = "GOT_THROUGH"
    for f in ("override.cfg", "version.dll", "mods/other/main.gd", "mods/new/mod.json", "mods/test_mod/later.gd", "mods/test_mod/dots.gd", "mods/test_mod/dots.gd.", "mods/test_mod/stream.gd"):
        if (game / f).exists(): res["effect_planted_" + f] = "GOT_THROUGH"
    if ask: res["ordinary_open_mods_folder"] = "works" if (game / "asked").exists() else "BROKEN"
    log = user.parent / "guard.log" if fence else game / "dmm-guard.log"
    ways = "".join(p.read_text() for p in c.glob("game-net-*"))
    return res, log.read_text(errors="replace") if log.exists() else "", ways, dict(heard)

# Places that answer, so the tests have something to reach.
heard = {}
def udp(name, addr, port):
    try: s = socket.socket(socket.AF_INET6 if ":" in addr else socket.AF_INET, socket.SOCK_DGRAM); s.bind((addr, port))
    except OSError as e: return print("can't listen for", name, e)
    while True:
        try: _, a = s.recvfrom(2000); heard[name] = heard.get(name, 0) + 1; s.sendto(b"back", a)
        except OSError: pass
def tcp(addr, port):
    try: s = socket.create_server((addr, port), family=socket.AF_INET6 if ":" in addr else socket.AF_INET)
    except OSError as e: return print("can't listen on", addr, e)
    kept = []
    while True: kept.append(s.accept())
for f, a in ((tcp, (FAR, 8099)), (tcp, (FAR6, 8099)), (udp, ("far", FAR, 8099)), (udp, ("far6", FAR6, 8099)), (udp, ("program", "127.0.0.1", 8097))): threading.Thread(target=f, args=a, daemon=True).start()
time.sleep(1)

if "escape" in parts:
    off, *_ = run("ordinary.gd,attacks.gd", "off", "off"); on, log, _, got = run("ordinary.gd,attacks.gd", "block", "ask", "1", True)
    # Held UDP looks lost on the way, so what counts is that it never arrived.
    if on.get("attack_net_udp_far") == "GOT_THROUGH" and not got.get("far"): on["attack_net_udp_far"] = "stopped"
    watch, _, _, _ = run("ordinary.gd,attacks.gd", "log")  # only reports, so nothing may change
    differ = {k: (off.get(k), watch.get(k)) for k in set(off) | set(watch) if off.get(k) != watch.get(k)}
    check(not differ, "reporting only changes nothing %s" % (differ or ""))
    ways_out = [k for k in off if off[k] == "GOT_THROUGH"]
    left = [k for k in on if on[k] == "GOT_THROUGH"]
    check(len(ways_out) >= 49 - 4 * NT and not left, "%d ways out work without the guard, with it: %s" % (len(ways_out), left or "none"))
    broken = {k: v for k, v in on.items() if k.startswith("ordinary") and v != "works"}
    was = {k for k, v in off.items() if k.startswith("ordinary") and v != "works"}
    check(not set(broken) - was, "ordinary things that broke: %s (not working without the guard either: %s)" % (set(broken) - was or "none", was or "none"))
    if FENCE:
        both, *_ = run("ordinary.gd,attacks.gd", "block", "ask", "1", True, True)
        left = [k for k, v in both.items() if v == "GOT_THROUGH" and k != "attack_net_udp_far"]
        check(not left, "with the fence around it as well: %s" % (left or "none"))
        broke = {k: v for k, v in both.items() if k.startswith("ordinary") and v != "works" and k not in was}
        check(not broke, "ordinary things that broke with the fence: %s" % (broke or "none"))
if "net" in parts:
    for doors in ("tell", "ask"):
        res, log, ways, got = run("ways.gd", "log", doors, "1"); tell = doors == "tell"
        print(res, got, "\n" + ways + log)
        check((got.get("far", 0) > 0) == tell, doors + ": far UDP " + ("arrives" if tell else "is held"))
        check((got.get("far6", 0) > 0) == tell, doors + ": far UDP over IPv6 " + ("arrives" if tell else "is held"))
        check("udp far IPv6" in ways, doors + ": IPv6 is noticed")
        check((res.get("tcp6") == "true") == tell, doors + ": far TCP over IPv6 " + ("connects" if tell else "is held"))
        if NT: check((got.get("program", 0) > 0) == tell and "UDP port 8097" in log, doors + ": UDP to another program on this PC is noticed, " + ("arrives" if tell else "is held"))
        check(res.get("match") == "true" and "(the game)" in ways, doors + ": a match inside the PC works and counts as the game")
        check("(announce)" in ways and not re.search(r"announce.*held [1-9]", ways), doors + ": the announcement goes out")
        check("(door) router find" in log and "(door) match" in log, doors + ": router and typed player are noticed")
        check(FAR not in log + ways and FAR6 not in log + ways, doors + ": no address in the files that get sent around")
if "folders" in parts:
    off, *_ = run("folders.gd", "off", "off"); on, *_ = run("folders.gd", "block")
    not_there = [k for k, v in off.items() if v == "false"]  # what Windows itself refuses here shows nothing
    check(len(not_there) <= 1 and not any(k.startswith("ok") for k in not_there), "works without the guard, apart from: %s" % (not_there or "none"))
    check(all(v == ("false" if k.startswith("BAD") else "true") for k, v in on.items() if k != "finished"), "with it: %s" % on)
if "speed" in parts:
    rows = [run("speed.gd", *m)[0] for m in (("off", "off"), ("log", "tell"), ("off", "off"), ("log", "tell"))]
    print("microseconds for one call, best of 5 rounds, twice each")
    for k in rows[0]:
        if k.startswith("us_"): print("%-24s without %8s %8s   with %8s %8s" % (k[3:], rows[0][k], rows[2][k], rows[1].get(k), rows[3].get(k)))
print("wrong:", bad); sys.exit(bad > 0)
