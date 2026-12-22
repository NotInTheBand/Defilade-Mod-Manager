"""Asks Godot's own language server for completions in a mod, with and without the types a
modder can't write themselves. Usage: try.py <port> <project folder>. See run.sh."""
import json, pathlib, socket, sys, time

port, project = int(sys.argv[1]), pathlib.Path(sys.argv[2]).resolve()
for _ in range(60):
    try:
        link = socket.create_connection(("127.0.0.1", port), timeout=20)
        break
    except OSError:
        time.sleep(0.5)
else:
    sys.exit("Godot's language server didn't answer")
replies = link.makefile("rb")
count = 0


def send(method, params, number=None):
    message = {"jsonrpc": "2.0", "method": method, "params": params}
    if number is not None:
        message["id"] = number
    body = json.dumps(message).encode()
    link.sendall(b"Content-Length: %d\r\n\r\n" % len(body) + body)


def ask(method, params):
    global count
    count += 1
    send(method, params, count)
    while True:
        size = 0
        while line := replies.readline().strip():
            if line.lower().startswith(b"content-length"):
                size = int(line.split(b":")[1])
        reply = json.loads(replies.read(size))
        if reply.get("id") == count and "method" not in reply:
            return reply.get("result")


# What a bridge between the editor and Godot would do: same lines, but with the type of `_api`.
# The file on disk stays as it is, because the game doesn't know the name DefiladeAPI.
def bridge(text):
    return text.replace("var _api = null", "var _api: DefiladeAPI")


MOD = """extends Node
var _api = null
func _mod_init(api) -> void:
	_api = api
	_api.
func _go(game: Game) -> void:
	game.
func _hit(who: Soldier) -> void:
	who.
"""
KNOWN = {"get_soldiers", "register_setting", "log_info", "set_cam_pitch", "soldiers", "hurt", "hp"}
ask("initialize", {"processId": None, "rootUri": project.as_uri(), "rootPath": str(project), "capabilities": {}})
send("initialized", {})
for name, text in [("as written", MOD), ("through a bridge", bridge(MOD))]:
    path = project / "mod" / (name.replace(" ", "_") + ".gd")
    path.parent.mkdir(exist_ok=True)
    path.write_text(text)
    uri = path.as_uri()
    send("textDocument/didOpen", {"textDocument": {"uri": uri, "languageId": "gdscript", "version": 1, "text": text}})
    for line, what in [(4, "_api."), (6, "game."), (8, "who.")]:
        at = {"line": line, "character": len(text.split("\n")[line])}
        found = [i["label"] for i in ask("textDocument/completion", {"textDocument": {"uri": uri}, "position": at}) or []]
        ours = sorted({f.split("(")[0] for f in found} & KNOWN)
        print(f"{name:17} {what:6} {len(found):4} suggestions, such as {', '.join(ours) or 'none of ours'}")
