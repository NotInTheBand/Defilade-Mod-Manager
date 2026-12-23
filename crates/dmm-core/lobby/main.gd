extends Node

# dmm-lobby-mods-not-for-release
#
# Put here by a DEVELOPMENT build of Defilade Mod Management while "Allow Multiplayer Mods" is on.
# It is in no release: .github/no-lobby-mods.py stops a build that holds the line above.
#
# Many mods ask DefiladeSE whether the match is online, and then hold themselves back. In a match
# where every player agreed, each of those mods gets the answer "no" from here,
# so it runs as in single player. In any other match it gets the truth. Only the answer to mods
# changes, one mod at a time: DefiladeSE's own is_online_mp(), the game's checks and Steam know
# nothing of this, and no file of a mod is touched.
#
# Until players can be asked in a real lobby, "every player" can only be two copies of the game on
# this one PC. Each writes a card into the PC's folder for temporary files and reads the others'.
# A player from elsewhere has no card there, so a match with them never counts as agreed.

const KEEP := "dmm_lobby"
const CONFIG := "lobby.json"
const FORMAT := 1
const HERE := "127.0.0.1"
const TICK_MS := 250
const WRITE_MS := 2000
const LIST_MS := 1000
## How long a player who came in may take to show a card. Their game may be loading the battle.
const PATIENCE_MS := 20000
## A card is bound to one connection of one match, so this only has to outlast a loading screen.
const OLD := 300
const MAX_CARD := 512 * 1024
const MAX_CARDS := 16
## The manager writes the list just before it starts the game. An older one was left behind.
const START_LIMIT := 900

const NET := "res://scripts/core/net.gd"
const LOBBY := "res://scripts/core/net_lobby.gd"
const MP_SPLIT := "res://scripts/core/mp_split.gd"
const SOLO_SPLIT := "res://scripts/core/solo_split.gd"
const NEEDS := {
	NET: ["session", "role"],
	LOBBY: ["i"],
	MP_SPLIT: ["i", "child", "owner_joining"],
	SOLO_SPLIT: ["i", "is_child"],
}
const SESSION_NEEDS := ["bind_ip", "clients", "stage", "_address", "_peer"]
const OFF := 0
const HOST := 1
const CLIENT := 2

const DIRECT := "it looks at the connection itself"
const NOT_BUILT := "Players can't be asked yet, so this only works between two copies of Defilade on one PC."

var _api
var _se: Node
var _plain: GDScript
var _swapped: GDScript
# id -> {name, version, print, kind, asks, reached, page}, from the manager. Every mod that is on.
var _mods := {}
var _agree := false
var _scripts := {}
var _broken := ""

var _state := "off"
var _why := ""
# id -> true, for the mods that hear "not online" now.
var _on := {}
# id -> why not.
var _left_out := {}
# What the match looked like when it was found good. Anything else ends it at once.
var _judged := ""
var _checked_frame := -1
var _good_now := false

var _match := ""
var _refused := false
var _seen_players := ""
var _waiting_since := 0
var _next_tick := 0
var _next_write := 0
var _next_list := 0
var _list_time := 0
var _last_card := ""
var _last_state := ""
var _told := ""

func _mod_init(api) -> void:
	_api = api
	_se = api.get_se()
	process_mode = Node.PROCESS_MODE_ALWAYS
	var config := _read(_api.resolve_path(CONFIG))
	# Kept through a reload of all mods, which may come much later.
	var fresh: bool = _se.has_meta(KEEP) or absf(Time.get_unix_time_from_system() - float(config.get("made", 0))) < START_LIMIT
	if int(config.get("format", 0)) != FORMAT or not fresh or not config.get("mods") is Dictionary:
		_say("Not in use: the manager didn't start this game with \"Allow Multiplayer Mods\" on.")
		set_process(false)
		return
	_se.set_meta(KEEP, true)
	_agree = config.get("agree") == true
	_mods = config["mods"]
	_list_time = FileAccess.get_modified_time(_api.resolve_path(CONFIG))
	_broken = _missing()
	if _broken == "" and not _redirect():
		_broken = "This version of DefiladeSE asks in another way."
	if _broken != "":
		_say("Not in use: %s Mods get the truth, as always." % _broken)
	_write_state()

func _exit_tree() -> void:
	_give_back()

# DefiladeSE calls this before a reload. It deletes us only once the next helper is there, which
# has to find everything as it was.
func _mod_unload() -> void:
	set_process(false)
	_give_back()

func _give_back() -> void:
	_on = {}
	_good_now = false
	if _swapped != null and _se.get("_api_script") == _swapped:
		_se.set("_api_script", _plain)
	if Engine.has_meta(&"dmm_lobby") and Engine.get_meta(&"dmm_lobby") == self:
		Engine.remove_meta(&"dmm_lobby")
	_drop_card()


# ---- What mods ask ----

# Every mod gets an object of its own from DefiladeSE to ask things. From here on that object asks
# us first. Mods hand it around and call it in many ways, and all of them end up there.
func _redirect() -> bool:
	_plain = _se.get("_api_script") as GDScript
	const ASKED := "func is_online_mp("
	if _plain == null or _plain.source_code.count(ASKED) != 1:
		return false
	_swapped = GDScript.new()
	_swapped.source_code = _plain.source_code.replace(ASKED, "func __is_online_mp(") + """

func is_online_mp() -> bool:
	var ours = Engine.get_meta(&"dmm_lobby") if Engine.has_meta(&"dmm_lobby") else null
	if is_instance_valid(ours) and ours.allows(mod_id):
		return false
	return bool(__is_online_mp())
"""
	if _swapped.reload(false) != OK:
		return false
	_se.set("_api_script", _swapped)
	Engine.set_meta(&"dmm_lobby", self)
	return _se.get("_api_script") == _swapped

## Whether this mod hears "not online" right now. Mods ask in every frame, so this is short.
func allows(id: String) -> bool:
	if _on.is_empty() or not _on.has(id):
		return false
	# Once a frame, look whether it is still the match everybody agreed to. Somebody may just
	# have come in.
	if OS.get_thread_caller_id() == OS.get_main_thread_id() and Engine.get_process_frames() != _checked_frame:
		_checked_frame = Engine.get_process_frames()
		_good_now = _judged != "" and _shape() == _judged
	return _good_now


# ---- The match, as the game sees it. Nothing here changes anything. ----

func _missing() -> String:
	for path in NEEDS:
		var script := _script(path)
		if script == null:
			return "The game has no %s any more." % path.get_file()
		var names := {}
		for p in script.get_script_property_list():
			names[p["name"]] = true
		for name_of in NEEDS[path]:
			# Shared variables are on the script itself.
			if not names.has(name_of) and not name_of in script:
				return "The game's %s has no \"%s\" any more." % [path.get_file(), name_of]
	return ""

func _script(path: String) -> Script:
	if not _scripts.has(path):
		_scripts[path] = load(path) if ResourceLoader.exists(path) else null
	return _scripts[path]

func _value(path: String, name_of: String) -> Variant:
	var script := _script(path)
	return script.get(name_of) if script != null else null

static func _alive(x) -> bool:
	return x is Object and is_instance_valid(x)

# "" with no match, "host" or "guest" in one between copies on this PC, "far" in any other.
func _where() -> String:
	var role = _value(NET, "role")
	var session = _value(NET, "session")
	if not role is int or role == OFF or not _alive(session):
		return ""
	if _value(SOLO_SPLIT, "is_child") == true or _value(MP_SPLIT, "child") == true:
		return "far"
	var solo = _value(SOLO_SPLIT, "i")
	if _alive(solo) and solo.has_method("joined") and solo.call("joined") == true:
		return ""
	# With a lobby the others come through Steam. A host's window also joins 127.0.0.1 then,
	# because its battle runs in a process of its own.
	var lobby = _value(LOBBY, "i")
	if not _alive(lobby) or not lobby.get("lobby") is int or lobby.get("lobby") != 0:
		return "far"
	var split = _value(MP_SPLIT, "i")
	if _value(MP_SPLIT, "owner_joining") == true or (_alive(split) and split.get("active") != false):
		return "far"
	for name_of in SESSION_NEEDS:
		if not name_of in session:
			return "far"
	if role == HOST:
		return "host" if session.get("bind_ip") == HERE and session.get("clients") is Dictionary else "far"
	return "guest" if role == CLIENT and session.get("_address") == HERE else "far"

func _players() -> Array:
	var out := []
	for id in _value(NET, "session").get("clients"):
		out.append(int(id))
	out.sort()
	return out

# Changes whenever a player comes or goes, or the match becomes another one.
func _shape() -> String:
	var where := _where()
	match where:
		"host":
			return "host %d %s" % [_value(NET, "session").get_instance_id(), _players()]
		"guest":
			return "guest %d" % _own_number()
	return where

func _own_number() -> int:
	var peer = _value(NET, "session").get("_peer")
	if not peer is MultiplayerPeer or peer.get_connection_status() != MultiplayerPeer.CONNECTION_CONNECTED:
		return 0
	return peer.get_unique_id()


# ---- Finding out whether everybody agreed ----

func _process(_delta: float) -> void:
	var now := Time.get_ticks_msec()
	if now < _next_tick or _broken != "":
		return
	_next_tick = now + TICK_MS
	if now >= _next_list:
		_next_list = now + LIST_MS
		_look_at_list()
	match _where():
		"":
			_forget()
			_set("off", "")
		"far":
			_drop_card()
			# Also true for the process that works out a battle for its own window.
			_set("bad" if _se.is_online_mp() else "off", NOT_BUILT)
		"host":
			_as_host(now)
		"guest":
			_as_guest(now)

# The manager can add a mod while the game runs. Then everybody has to agree again.
func _look_at_list() -> void:
	var time := FileAccess.get_modified_time(_api.resolve_path(CONFIG))
	if time == _list_time:
		return
	var config := _read(_api.resolve_path(CONFIG))
	if int(config.get("format", 0)) != FORMAT or not config.get("mods") is Dictionary:
		return # Being written right now.
	_list_time = time
	_agree = config.get("agree") == true
	_mods = config["mods"]
	_forget()
	_set("off", "")

func _forget() -> void:
	_drop_card()
	_match = ""
	_refused = false
	_seen_players = ""

func _as_host(now: int) -> void:
	if _match == "":
		_match = Crypto.new().generate_random_bytes(16).hex_encode()
	var players := _players()
	if str(players) != _seen_players:
		_seen_players = str(players)
		_waiting_since = now
	if players.is_empty():
		_set("off" if not _refused else "bad", "Nobody has joined yet." if not _refused else _why)
	elif not _refused:
		# In this order: whoever comes in while the cards are read changes the shape.
		var shape := _shape()
		var verdict := judge(_agree, _mods, answers(_match, players, _cards()))
		if verdict["said"] == "wait" and now - _waiting_since < PATIENCE_MS:
			_set("wait", verdict["why"])
		elif verdict["said"] == "good":
			_judged = shape
			_set("good", "", verdict["on"], verdict["off"])
		else:
			# For the rest of this match, so that mods don't come and go in a battle.
			_refused = true
			_set("bad", verdict["why"])
	_show_card(now)

func _as_guest(now: int) -> void:
	var number := _own_number()
	var host := {}
	for card in _cards():
		# The number is made anew for each connection, so this is the host we joined.
		if card["role"] == "host" and number != 0 and number in card["players"]:
			host = card
	_match = str(host.get("match", ""))
	if str(number) != _seen_players:
		_seen_players = str(number)
		_waiting_since = now
	if host.get("state") == "good" and _agree:
		_judged = _shape()
		var chosen := for_guest(_mods, host.get("on", {}))
		_set("good", "", chosen["on"], chosen["off"])
	elif host.get("state") == "bad":
		_set("bad", str(host.get("why", "")).left(300))
	elif now - _waiting_since < PATIENCE_MS or not host.is_empty() or _state == "good":
		if _state == "good":
			_waiting_since = now
		_set("wait", "Waiting for the host.")
	else:
		_set("bad", "The host doesn't have \"Allow Multiplayer Mods\" on.")
	_show_card(now)

## What each player said, from their cards: {number, agree, mods}. `agree` is null as long as
## nothing came. `mods` is null for a player who agreed but doesn't have this helper: that isn't
## possible with cards, but it will be once players can be asked in a real lobby.
static func answers(match_id: String, players: Array, cards: Array) -> Array:
	var out := []
	for number in players:
		var said := {"number": number, "agree": null, "mods": null}
		for card in cards:
			if card["role"] == "guest" and card["match"] == match_id and card["number"] == number:
				said["agree"] = card.get("agree") == true
				said["mods"] = card["mods"]
		out.append(said)
	return out

## What the host decides from everybody's answers. `said` is wait, good or bad. Wherever the
## answers come from, this is the only place that decides.
static func judge(agree: bool, mods: Dictionary, others: Array) -> Dictionary:
	if not agree:
		return {"said": "bad", "why": "You haven't agreed."}
	for other in others:
		if other["agree"] == false:
			return {"said": "bad", "why": "Another player hasn't agreed."}
	for other in others:
		if other["agree"] != true:
			return {"said": "wait", "why": "Another player hasn't answered."}
	var on := {}
	var off := {}
	for id in mods:
		var mine: Dictionary = mods[id]
		if not asks(mine):
			continue
		var why := ""
		if not mine.get("kind") in ["visual", "host"]:
			for other in others:
				var theirs = other["mods"].get(id) if other["mods"] is Dictionary else null
				if not theirs is Dictionary:
					why = "not everyone has it"
				elif theirs.get("print") != mine.get("print"):
					why = "not everyone has the same version"
		if mine.get("reached") == false:
			why = DIRECT
		if why == "":
			on[id] = str(mine.get("print"))
		else:
			off[id] = why
	return {"said": "good", "why": "", "on": on, "off": off}

## Which mods run at a player who joined. `agreed` is what the host found: id -> fingerprint.
static func for_guest(mods: Dictionary, agreed) -> Dictionary:
	var on := {}
	var off := {}
	for id in mods:
		if not asks(mods[id]):
			continue
		if mods[id].get("reached") == false:
			off[id] = DIRECT
			continue
		match mods[id].get("kind"):
			"visual":
				on[id] = str(mods[id].get("print"))
			"host":
				off[id] = "only runs at the host"
			_:
				if agreed is Dictionary and agreed.get(id) == mods[id].get("print"):
					on[id] = agreed[id]
				else:
					off[id] = "the host doesn't have the same version on"
	return {"on": on, "off": off}

## Only these wait for an answer. The others run in any match, and "never" is the author's no.
static func asks(about: Dictionary) -> bool:
	return float(about.get("asks", 0)) > 0 and about.get("kind") != "never"

func _set(state: String, why: String, on := {}, off := {}) -> void:
	_state = state
	_why = why
	_on = on
	_left_out = off
	_checked_frame = -1
	if state != "good":
		_judged = ""
	_write_state()
	if state in ["off", "wait"]:
		if state == "off":
			_told = ""
		return
	var text := ""
	if state == "bad":
		text = "Single player mods stay off in this match. " + why
	elif on.is_empty():
		text = "Everyone agreed, but no single player mod can run in this match."
	else:
		text = "Single player mods on in this match: %s." % _names(on)
	if state == "good":
		for id in off:
			text += " %s stays off: %s." % [_name_of(id), off[id]]
	if text != _told:
		_told = text
		_say(text)
		if DisplayServer.get_name() != "headless":
			_api.notify(text, "info", 8.0)

func _names(ids: Dictionary) -> String:
	return ", ".join(ids.keys().map(_name_of))

func _name_of(id: String) -> String:
	return str(_mods.get(id, {}).get("name", id))

func _say(text: String) -> void:
	_api.log_info(text)


# ---- Cards ----

static func folder() -> String:
	return OS.get_temp_dir().path_join("dmm-lobby")

func _own_file() -> String:
	return folder().path_join("%d.json" % OS.get_process_id())

func _own_card() -> Dictionary:
	var where := _where()
	return {
		"format": FORMAT,
		"role": where,
		"match": _match,
		"number": _own_number() if where == "guest" else 1,
		"agree": _agree,
		"mods": _mods,
		"state": _state,
		"why": _why,
		"players": _players() if where == "host" else [],
		"on": _on,
	}

func _show_card(now: int) -> void:
	var card := _own_card()
	var text := JSON.stringify(card)
	if text == _last_card and now < _next_write:
		return
	_last_card = text
	_next_write = now + WRITE_MS
	card["at"] = Time.get_unix_time_from_system()
	DirAccess.make_dir_recursive_absolute(folder())
	_put(_own_file(), JSON.stringify(card))

func _drop_card() -> void:
	if _last_card != "":
		_last_card = ""
		DirAccess.remove_absolute(_own_file())

# Everybody else's, with every field we use checked: any program can write there.
func _cards() -> Array:
	var out := []
	var own := _own_file().get_file()
	for file in DirAccess.get_files_at(folder()):
		if file == own or file.get_extension() != "json" or out.size() >= MAX_CARDS:
			continue
		var card := _read(folder().path_join(file))
		for name_of in ["format", "number", "at"]:
			card[name_of] = card[name_of] if card.get(name_of) is float else -1.0
		for name_of in ["role", "match", "state", "why"]:
			card[name_of] = card[name_of] if card.get(name_of) is String else ""
		for name_of in ["mods", "on"]:
			card[name_of] = card[name_of] if card.get(name_of) is Dictionary else {}
		if int(card["format"]) != FORMAT or card["match"] == "" and card["role"] == "host" or absf(Time.get_unix_time_from_system() - card["at"]) > OLD:
			continue
		card["number"] = int(card["number"])
		# JSON knows only one kind of number.
		card["players"] = Array(card["players"]).filter(func(n): return n is float).map(func(n): return int(n)) if card.get("players") is Array else []
		out.append(card)
	return out

func _read(file: String) -> Dictionary:
	var f := FileAccess.open(file, FileAccess.READ)
	if f == null or f.get_length() > MAX_CARD:
		return {}
	var json := JSON.new()
	if json.parse(f.get_as_text()) != OK or not json.data is Dictionary:
		return {}
	return json.data

# Put in place whole, because others can look at any moment.
func _put(file: String, text: String) -> void:
	var out := FileAccess.open(file + ".tmp", FileAccess.WRITE)
	if out == null:
		return
	out.store_string(text)
	out.close()
	DirAccess.rename_absolute(file + ".tmp", file)

# For whoever tries this: what was decided and why, one file for each copy of the game.
func _write_state() -> void:
	var text := JSON.stringify({"state": _state, "why": _why if _broken == "" else _broken, "on": _on.keys(), "off": _left_out, "asked": _swapped != null and _broken == ""})
	if text != _last_state:
		_last_state = text
		_put(_api.resolve_path("state-%d.json" % OS.get_process_id()), text)
