"""Asks the running game a question through the helper mod, and prints the answer.

  python ask.py <mods/dmm_explorer folder> state
  python ask.py <folder> read game soldiers 0 hp
  python ask.py <folder> set game cam_pitch 50
  python ask.py <folder> changes game          what changed in the game within 5 seconds
  python ask.py <folder> battle [map]
  python ask.py <folder> reference
"""
import json
import os
import pathlib
import sys
import time


def ask(folder, question, wait=240):
    folder = pathlib.Path(folder)
    question["id"] = time.time_ns() % 2**50
    new = folder / "ask.json.new"
    new.write_text(json.dumps(question), encoding="utf-8")
    os.replace(new, folder / "ask.json")
    until = time.time() + wait
    while time.time() < until:
        try:
            answer = json.loads((folder / "answer.json").read_text(encoding="utf-8"))
            if answer.get("id") == question["id"]:
                return answer
        except (OSError, ValueError):
            pass
        time.sleep(0.1)
    return {"ok": False, "error": "No answer. Is the game running, with the helper on, and not online?"}


def value(text):
    try:
        return json.loads(text)
    except ValueError:
        return text


def main():
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    folder, do, *rest = sys.argv[1:]
    if do == "set":
        answer = ask(folder, {"do": "set", "path": [value(p) for p in rest[:-1]], "value": value(rest[-1])})
    elif do == "changes":
        path = [value(p) for p in rest]
        answer = ask(folder, {"do": "snapshot", "path": path})
        if answer["ok"]:
            time.sleep(5)
            answer = ask(folder, {"do": "changes", "path": path})
    elif do == "battle":
        answer = ask(folder, {"do": "battle", "map": rest[0] if rest else ""})
    else:
        answer = ask(folder, {"do": do, "path": [value(p) for p in rest]})
    print(json.dumps(answer.get("value", answer), indent=2, ensure_ascii=False))
    sys.exit(0 if answer["ok"] else 1)


if __name__ == "__main__":
    main()
