"""Tries battle snapshots in a separate copy of Defilade, without anyone at the keyboard.

python trial.py <copy> <new results folder> [--only NAME...]

<copy> holds `game` (with Defilade.exe and DefiladeSE) and `data` (what the game gets as APPDATA).
Never the real install. It refuses to start while any Defilade is running, and stops only the game
it started. Takes about 20 minutes. report.txt in the results folder says what came out."""
import argparse, hashlib, json, os, shutil, subprocess, sys, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
RUNS = [  # name, requests, extra. "*x" is the snapshot that run x took.
    ("skirmish", [{"do": "take", "name": "Skirmish", "men": 15}], {"skirmish": True}),
    ("skirmish-load", [{"do": "load", "id": "*skirmish", "seconds": 20}], {}),
    ("made100", [{"do": "make", "name": "Hundred", "men": 100}], {}),
    ("load100", [{"do": "load", "id": "*made100", "seconds": 30}], {}),
    ("load100-twice", [{"do": "load", "id": "*made100", "seconds": 30}, {"do": "load", "id": "*made100", "seconds": 30}], {}),
    ("made300", [{"do": "make", "name": "Three hundred", "men": 300}], {}),
    ("load300", [{"do": "load", "id": "*made300", "seconds": 20}], {}),
    # The battle in a process of its own, as the game does without DefiladeSE.
    ("split", [{"do": "take", "name": "Split", "men": 15}], {"skirmish": True, "split": True}),
    ("split-load", [{"do": "load", "id": "*split", "seconds": 20}], {"split": True}),
    ("split-made", [{"do": "make", "name": "Split hundred", "men": 100}], {"split": True}),
]

def running():
    said = subprocess.run(["tasklist", "/FI", "IMAGENAME eq Defilade.exe", "/FO", "CSV", "/NH"], capture_output=True, text=True).stdout
    return "defilade.exe" in said.lower()

def saves(user):
    """What a test must leave alone: everything but logs and caches."""
    skip = {"logs", "play_logs", "shader_cache", "vulkan", "sentry", "sentry.dat", "solo_split", "defiladese_config.json", "defiladese_runtime.log"}
    files = [p for p in user.rglob("*") if p.is_file() and p.relative_to(user).parts[0] not in skip]
    return {p.relative_to(user).as_posix(): hashlib.sha256(p.read_bytes()).hexdigest() for p in files}

def read(path):
    try: return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError): return {}

def alike(a, b):
    """How two moments differ: men that differ in each value, and how far apart they stand."""
    if not a or not b: return "nothing to compare"
    by_name = [{m[0]: m for m in side["men"]} for side in (a, b)]
    if by_name[0].keys() == by_name[1].keys() and len(by_name[0]) == len(a["men"]):
        # The same men, perhaps in another order.
        a, b = ({**side, "men": [men[n] for n in sorted(men)]} for side, men in zip((a, b), by_name))
    names = ["name", "team", "dead", "downed", "x", "y", "z", "hp", "ammo", "grenades", "posture", "suppression", "state", "goal"]
    differ = {n: sum(p[i] != q[i] for p, q in zip(a["men"], b["men"])) for i, n in enumerate(names)}
    apart = sorted(sum((p[i] - q[i]) ** 2 for i in (4, 5, 6)) ** .5 for p, q in zip(a["men"], b["men"]))
    half, most = (apart[len(apart) // 2], apart[-1]) if apart else (0, 0)
    return (f"men {len(a['men'])}/{len(b['men'])}, vehicles {len(a['hulls'])}/{len(b['hulls'])}, squads {a['squads']}/{b['squads']}, "
            f"time {a['time']:.2f}/{b['time']:.2f}, apart {half:.2f} m (half of them) {most:.2f} m (most), differing: "
            + (", ".join(f"{n} {c}" for n, c in differ.items() if c) or "nothing"))

def main():
    a = argparse.ArgumentParser(); a.add_argument("copy", type=Path); a.add_argument("out", type=Path); a.add_argument("--only", nargs="*")
    a = a.parse_args()
    game, data = a.copy.resolve() / "game", a.copy.resolve() / "data"
    exe = game / "Defilade.exe"
    if "steamapps" in str(game).lower(): sys.exit("Not in the real game")
    if not exe.is_file() or not data.is_dir() or not (game / "mods/DefiladeSE").is_dir(): sys.exit("That isn't the copy")
    if running(): sys.exit("A Defilade is running, not starting")
    out = a.out.resolve(); out.mkdir(parents=True)
    user = data / "Godot/app_userdata/Defilade"
    mods, aside, config = game / "mods", out / "mods-aside", user / "defiladese_config.json"
    had = config.read_bytes() if config.exists() else None
    aside.mkdir()
    for m in list(mods.iterdir()):
        if m.name != "DefiladeSE": shutil.move(str(m), aside / m.name)
    helper, own = mods / "dmm_snapshots", mods / "snapshot_trial"
    report = open(out / "report.txt", "w", encoding="utf-8")
    def say(*words):
        print(*words, flush=True); print(*words, file=report, flush=True)
    env = dict(os.environ, APPDATA=str(data), LOCALAPPDATA=str(a.copy.resolve() / "local"))
    ids = {}
    try:
        user.mkdir(parents=True, exist_ok=True)
        helper.mkdir()
        shutil.copy(next(p for p in (HERE / "helper.gd", HERE / "../../../crates/dmm-core/snapshots/main.gd") if p.exists()), helper / "main.gd")
        (helper / "mod.json").write_text('{"id": "dmm_snapshots", "name": "Battle snapshots", "version": "1", "author": ""}')
        shutil.copytree(HERE / "snapshot_trial", own)
        for name, requests, extra in RUNS:
            if a.only and name not in a.only: continue
            place = out / name; place.mkdir()
            requests = [dict(r) for r in requests]
            for r in requests:
                if r.get("id"): r["id"] = ids.get(r["id"][1:], "missing")
            say(f"\n== {name}")
            if any(r.get("id") == "missing" for r in requests):
                say("skipped, there is no snapshot for it"); continue
            (own / "trial.json").write_text(json.dumps({"out": str(place).replace("\\", "/"), **extra}))
            config.write_text(json.dumps({"single_process_sp": not extra.get("split", False), "battle_process": "two" if extra.get("split") else "one"}))
            (helper / "state.json").unlink(missing_ok=True)
            before, begun, n = saves(user), time.time(), 1
            def ask(): (helper / "request.json").write_text(json.dumps({"n": n, "close": n == len(requests), **requests[n - 1]}))
            ask()
            process = subprocess.Popen([str(exe)], cwd=game, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            stages, state = [], {}
            while process.poll() is None:
                state = read(helper / "state.json") or state
                now = [state.get("n"), state.get("stage")]
                if state and (not stages or stages[-1][1:] != now): stages.append([round(time.time() - begun, 1), *now])
                if state.get("n") == n and state.get("stage") in ("done", "failed") and n < len(requests):
                    say("   ", json.dumps(state)); n += 1; ask()
                if time.time() - begun > 360:
                    say("FAIL it took too long and was stopped"); process.kill(); break
                time.sleep(.3)
            process.wait()
            for _ in range(60):  # The battle's own process ends a little later.
                if not running(): break
                time.sleep(.5)
            else: say("FAIL a Defilade is still running after 30 s")
            state = read(helper / "state.json") or state
            say("ok  " if state.get("stage") == "done" else "FAIL", json.dumps(state))
            say(f"exit {process.returncode}, {time.time() - begun:.0f} s, stages {stages}")
            if state.get("stage") == "done" and requests[-1]["do"] in ("take", "make"): ids[name] = state["id"]
            after = saves(user)
            changed = sorted(k for k in before.keys() | after.keys() if before.get(k) != after.get(k))
            say("player's files that changed:", ", ".join(changed) or "none")
            for i, p in enumerate(sorted((user / "logs").glob("*.log"), key=lambda p: p.stat().st_mtime)):
                if p.stat().st_mtime > begun: shutil.copy(p, place / f"game-{i}.log")
            if (mods / "DefiladeSE/defiladese_runtime.log").exists(): shutil.copy(mods / "DefiladeSE/defiladese_runtime.log", place)
        shots = game / "battle_snapshots"
        say("\n== The files")
        for p in sorted(shots.rglob("*")):
            if p.is_file(): say(f"{p.stat().st_size:>12,} {p.relative_to(shots)}")
        say("\n== Taken, against just after loading")
        for made, load in (("skirmish", "skirmish-load"), ("made100", "load100"), ("made300", "load300"), ("split", "split-load")):
            say(load, alike(read(out / made / "taken.json"), read(out / load / "load1-00.json")))
        say("\n== Two loads of one snapshot, every 4 seconds")
        for other, first in (("a new start", ("load100-twice", 1)), ("loaded again in the same game", ("load100-twice", 2))):
            for step in range(0, 14, 2):
                say(other, step * 2, "s:", alike(read(out / "load100" / f"load1-{step:02}.json"), read(out / first[0] / f"load{first[1]}-{step:02}.json")))
        if shots.exists(): shutil.move(str(shots), out / "battle_snapshots")
    finally:
        for m in (helper, own): shutil.rmtree(m, ignore_errors=True)
        for m in aside.iterdir(): shutil.move(str(m), mods / m.name)
        config.unlink(missing_ok=True)
        if had is not None: config.write_bytes(had)
        report.close()

main()
