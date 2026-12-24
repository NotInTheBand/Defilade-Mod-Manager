extends RefCounted
# dmm-lobby-mods-not-for-release
#
# The only file here that touches the game's lobby. It reads who is there, and reads and writes
# short texts that Steam keeps beside each player. It never searches, opens, joins or leaves, never
# writes the lobby's own data and opens no connection. Who gets in stays the game's business.

const LOBBY := "res://scripts/core/net_lobby.gd"
const DOOR := "res://scripts/core/lobby_door.gd"
const QUICK := "res://scripts/core/quick_match.gd"
const DEFEND := "res://scripts/modes/front_defend.gd"
const HOSTING := "res://scripts/core/lobby_host.gd"
const NEEDS := ["link", "lobby", "owner_id", "host_id", "members", "state", "lines"]
const LINK_NEEDS := ["my_id"]
const LINK_CALLS := ["member_data", "set_member_data", "lobby_data"]
const SIGN := "[Mods] "              # what the companion's lines in chat begin with

const AGAIN_MS := 5000               # Steam may take that long to give back what was written

signal heard(id: int, text: String)

var problem := ""                    # what an update of the game took away. Then nothing here does anything

var _lb: Node
var _link: Node
var _door: Script
var _quick: Script
var _defend: Script
var _hosting: Script
var _hiding := false
var _written := {}                   # key -> [lobby, text, when]


## Finds the game's lobby. Call it before anything else in a frame, because it can come and go.
func find() -> bool:
	if problem != "":
		return false
	if is_instance_valid(_lb) and is_instance_valid(_link):
		return true
	_lb = null
	var script = load(LOBBY) if ResourceLoader.exists(LOBBY) else null
	var lb = script.get("i") if script is Script else null
	if not is_instance_valid(lb) or not is_instance_valid(lb.get("link")):
		return false                 # not there yet, or no Steam
	_door = load(DOOR) if ResourceLoader.exists(DOOR) else null
	_quick = load(QUICK) if ResourceLoader.exists(QUICK) else null
	# Only to know whether the page shows the chat. Without it, it's taken to be there.
	_defend = load(DEFEND) if lb.has_method("front_game") and ResourceLoader.exists(DEFEND) else null
	if _defend != null and not _defend.get_script_method_list().any(func(m): return m.name == "of_lobby" and m.args.size() == 1):
		_defend = null
	# Only for telling people beforehand, so nothing stops without it.
	_hosting = load(HOSTING) if ResourceLoader.exists(HOSTING) else null
	if _hosting != null and not ["chosen", "offered"].all(func(f): return _hosting.get_script_method_list().any(func(m): return m.name == f)):
		_hosting = null
	for name in NEEDS:
		if not name in lb:
			problem = "net_lobby.gd: " + name
	for name in LINK_NEEDS:
		if not name in lb.link:
			problem = "steam_link.gd: " + name
	for name in LINK_CALLS:
		if not lb.link.has_method(name):
			problem = "steam_link.gd: " + name
	if not lb.has_method("name_of") or not lb.has_method("say") or not lb.has_signal("changed") or not lb.link.has_signal("lobby_message"):
		problem = "net_lobby.gd: name_of, say, changed or lobby_message"
	if _door == null or not _door.get_script_method_list().any(func(m): return m.name == "lets_sit"):
		problem = "lobby_door.gd: lets_sit"
	if _quick != null and not _quick.get_script_method_list().any(func(m): return m.name == "is_room"):
		problem = "quick_match.gd: is_room"
	if problem != "":
		return false
	_lb = lb
	_link = lb.link
	_link.lobby_message.connect(_on_message)
	return true


func let_go() -> void:
	if is_instance_valid(_link) and _link.lobby_message.is_connected(_on_message):
		_link.lobby_message.disconnect(_on_message)
	if is_instance_valid(_lb) and int(_lb.lobby) != 0:
		for key in ["dmm", "dmm_mods", "dmm_said", "dmm_chat", "dmm_back", "dmm_use", "dmm_host", "dmm_se", "dmm_set"]:
			set_mark(key, "")
	_lb = null
	_link = null


## 0 outside of a normal lobby. The Scenario Box compares mods in its own lobbies, a quick match
## brings strangers together who should just play, and whoever is still at the password door isn't in.
func lobby() -> int:
	if not find() or int(_lb.lobby) == 0 or _link.lobby_data(_lb.lobby, "game") != "defilade" or _is_quick() or not _is_in(me()):
		_written = {}                # Steam forgets it when somebody leaves
		return 0
	return int(_lb.lobby)


## The same as far as the game itself goes. When Steam loses its connection, the list of players can be
## empty for a moment although nobody has left.
func number() -> int:
	return int(_lb.lobby) if is_instance_valid(_lb) else 0


func me() -> int:
	return int(_link.my_id) if is_instance_valid(_link) else 0


func owner() -> int:
	return int(_lb.owner_id) if is_instance_valid(_lb) else 0


## On whose PC the match runs, or ran last. The owner opened the lobby and presses START, but the
## game may run the match on another player's PC: the one the owner chose with "Runs on", or by
## itself a clearly faster one.
func host() -> int:
	if not is_instance_valid(_lb):
		return 0
	return int(_lb.host_id) if int(_lb.host_id) != 0 else owner()


## The same for the next match, as the lobby is set now.
func next_host() -> int:
	if _hosting == null or lobby() == 0:
		return owner()
	var said = _hosting.chosen(_lb)
	return said if said is int and said != 0 else owner()


## Whether this kind of lobby has "Runs on". If it hasn't, the match runs on the owner's PC.
func can_choose() -> bool:
	return _hosting != null and lobby() != 0 and _hosting.offered(_lb) == true


func people() -> Array:
	var out := []
	for id in _lb.members:
		if _is_in(int(id)):
			out.append({"id": int(id), "name": str(_lb.name_of(id))})
	return out


## "open", "starting", "ready" or "playing". If the game of whoever ran the match is gone, the lobby
## can go on saying that it runs. It is over then.
func phase() -> String:
	if not is_instance_valid(_lb) or str(_lb.state) in ["ready", "playing"] and not _lb.members.has(host()):
		return "open"
	return str(_lb.state)


func mark_of(id: int, key: String) -> String:
	return str(_link.member_data(_lb.lobby, id, key))


func set_mark(key: String, value: String) -> void:
	# Everybody in the lobby hears of each change, so only real ones are written. Reading gives the
	# old text until Steam has answered, so what was written last counts more than that.
	var last: Array = _written.get(key, [0, "", 0])
	var here := int(_lb.lobby)
	var now := Time.get_ticks_msec()
	if last[0] == here and last[1] == value and now - last[2] < AGAIN_MS:
		return
	if mark_of(me(), key) != value or (last[0] == here and last[1] != value):
		_written[key] = [here, value, now]
		_link.set_member_data(here, key, value)


func say(text: String) -> void:
	if lobby() != 0:
		_lb.say(text)


## The game's page for a front that is defended has something else in the place of the chat.
func shows_chat() -> bool:
	return _defend == null or not is_instance_valid(_lb) or not (_lb.front_game() and _defend.of_lobby(_lb))


## Takes the companion's own lines by `asker` out of the chat box on this PC, for a player who gets
## the pop-up. The game shows names there, not numbers, so two people with one name look the same.
func hide_lines(asker: int) -> void:
	if _hiding or lobby() == 0 or asker == 0:
		return
	var name := str(_lb.name_of(asker))
	var kept: Array = _lb.lines.filter(func(l): return not (l is Array and l.size() == 2 and str(l[0]) == name and str(l[1]).begins_with(SIGN)))
	if kept.size() == _lb.lines.size():
		return
	_lb.lines.assign(kept)
	# The page draws itself again when the game says that something changed.
	_hiding = true
	_lb.changed.emit()
	_hiding = false


func _is_quick() -> bool:
	return _quick != null and _quick.is_room(_lb) == true


func _is_in(id: int) -> bool:
	return _lb.members.has(id) and _door.lets_sit(_lb, id) == true


func _on_message(id: int, from: int, text: String, _kind: int) -> void:
	if id == lobby() and id != 0 and _is_in(from):
		heard.emit(from, text)
