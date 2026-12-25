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
# In the game's normal lobbies, asking.gd asks everybody (docs/lobby-consent.md). The host's window
# decides and leaves the outcome beside its player for the others. The battle itself mostly runs in
# a process of its own without a lobby, so the window also hands the outcome to that one, in a file.
#
# Without a lobby, "every player" can only be two copies of the game on this one PC. Each writes a
# card into the PC's folder for temporary files and reads the others'. A player from elsewhere has no
# card there, so a match with them never counts as agreed.

const KEEP := "dmm_lobby"
## What goes from us to the next one when all mods are loaded again.
const HANDED := "dmm_lobby_handed"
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
const MOST_SCRIPTS := 2000
## The manager writes the list just before it starts the game. An older one was left behind.
const START_LIMIT := 900
## How old the window's word may get for the battle's process. A window that loads stands still.
const OLD_WORD := 60
const WORD_MS := 1000
## How often the window tries to pass its word on, such as on a full disk, before mods stay off for
## everybody. In the battle's process they would go off, and on the other PCs they would run.
const WORD_TRIES := 5
## Beside every player in the lobby during a match: what was decided there. The host's word leads,
## and a "bad" of anybody counts for all, or a mod would run at some players and not at others.
const OUTCOME := "dmm_match"

const NET := "res://scripts/core/net.gd"
const LOBBY := "res://scripts/core/net_lobby.gd"
const MP_SPLIT := "res://scripts/core/mp_split.gd"
const SOLO_SPLIT := "res://scripts/core/solo_split.gd"
const NEEDS := {
	NET: ["session", "role"],
	LOBBY: ["i"],
	MP_SPLIT: ["i", "child", "owner_joining", "nonce", "child_pid"],
	SOLO_SPLIT: ["i", "is_child", "nonce"],
}
const SESSION_NEEDS := ["bind_ip", "clients", "stage", "_address", "_peer"]
const OFF := 0
const HOST := 1
const CLIENT := 2

const DIRECTLY := 3
const DIRECT := "it looks at the connection itself"
const NO_HOST := "The match runs on the PC of a player who doesn't have \"Allow Multiplayer Mods\" on."
const NO_WAY := "Players can only be asked in a normal lobby, or between two copies of Defilade on one PC."
const FOR_HOST := "Waiting for the host."
const RELOAD := "a player has to choose Reload Mods in the F9 menu first"
const MISSING_HERE := "you don't have it, or it isn't running here"
# Two reasons that aren't "it stays off": the battle runs them, there or on another player's PC.
const ELSEWHERE := "it runs in the battle's own process"
const AT_HOST := "it runs on the host's PC"
## How long a pause has to last before anybody is told. Somebody whose game crashed is often back in a blink.
const PAUSE_MS := 1500
const STOOD_MS := 1000
## Seconds after which a file in the shared folder belongs to nobody any more.
const FORGOTTEN := 86400

var _api
var _se: Node
var _plain: GDScript
var _swapped: GDScript
# id -> {name, version, print, kind, asks, reached, page} of every mod that runs here now.
var _mods := {}
# The same from the manager, for everything that is in `mods`. `scripts` tells which files it is
# about, and `left` that the mod was taken out but left something behind.
var _listed := {}
# id -> {run, scripts, about, word, is_old, is_past}: what was found out about each mod when it was loaded.
var _looked := {}
# The same, with the parts of mods that are asked about now. See parts.gd.
var _asked := {}
var _parts
var _part_sign: CanvasLayer
var _agree := false
var _scripts := {}
# id -> print of what came in during this match and waits for the next one.
var _agreed := {}                   # our mods when everybody had last said yes
var _agreed_in := 0                 # the lobby that was in
var _was_open := false
var _held := {}
var _broken := ""
# asking.gd. Not in the battle's process, where there is nobody to ask.
var _asking: Node
# Its "Get missing mods".
var _catchup: Node
# In the battle's process: what its window said last.
var _word := {}
var _word_file := ""
var _next_word := 0
var _lost_words := 0

var _state := "off"
var _why := ""
# id -> true, for the mods that hear "not online" now.
var _on := {}
# The mods that hear it: a part answers for the mod it is in.
var _hear := {}
# id -> why not.
var _left_out := {}
# The names of those that only others have.
var _lacking := {}
# What the match looked like when it was found good. Anything else ends it at once.
var _judged := ""
var _checked_frame := -1
var _good_now := false

var _match := ""
var _refused := false
# In a match from a lobby: everybody had agreed to this one.
var _was_good := false
# How many were in the lobby then, who, and which mods. Only what was on then may be on later in the same match.
var _room := 0
var _around := {}                    # who was there when it was last found good
var _first = null
var _frozen := []
var _paused := ""
var _here := [0, 0]                 # whose PC runs the match, and the number of our connection to it
var _old_bad := {}                   # players whose "bad" is still from the match before
var _began := 0
var _role := OFF
var _seen_players := ""
var _waiting_since := 0
var _last_look := 0
var _word_at := 0.0                  # in the battle: when the newest word was written, and when it came
var _word_came := -1
var _next_tick := 0
var _next_write := 0
var _next_list := 0
var _list_time := 0
var _last_card := ""
var _last_state := ""
var _told := ""

func _mod_init(api) -> void:
	sweep()
	_api = api
	_se = api.get_se()
	process_mode = Node.PROCESS_MODE_ALWAYS
	var config := _read(_api.resolve_path(CONFIG))
	# Kept through a reload of all mods, which may come much later.
	# The battle's process starts whenever a match does, and does nothing without its window's word.
	var fresh: bool = _se.has_meta(KEEP) or _value(SOLO_SPLIT, "is_child") == true or absf(Time.get_unix_time_from_system() - float(config.get("made", 0))) < START_LIMIT
	if int(config.get("format", 0)) != FORMAT or not fresh or not config.get("mods") is Dictionary:
		_say("Not in use: the manager didn't start this game with \"Allow Multiplayer Mods\" on.")
		set_process(false)
		_take_over(false)
		return
	_se.set_meta(KEEP, true)
	# With the manager's list, which has a mod before the game loads it. Or it looks like other files for a moment.
	if _se.has_signal("mods_changed"):
		_se.connect("mods_changed", _look_at_list)
	_agree = config.get("agree") == true
	_listed = config["mods"]
	_list_time = FileAccess.get_modified_time(_api.resolve_path(CONFIG))
	_broken = _missing()
	if _broken == "" and not _redirect():
		_broken = "This version of DefiladeSE asks in another way."
	if _broken != "":
		_take_over(false)
		_say("Not in use: %s Mods get the truth, as always." % _broken)
		if _value(SOLO_SPLIT, "is_child") != true:
			_api.load_script("asking.gd").say_out_of_step(_api)
	elif _value(SOLO_SPLIT, "is_child") != true and not _take_over(true):
		_asking = _api.load_script("asking.gd").new()
		_asking.setup(_api)
		add_child(_asking)
		_catchup = _api.load_script("catchup.gd").new()
		_catchup.setup(_api, _asking)
		add_child(_catchup)
	if _asking != null:
		_parts = _api.load_script("parts.gd").new()
		_parts.setup(_api, _asking.line, _asking.consent)
		_part_sign = _api.load_script("part_sign.gd").new()
		add_child(_part_sign)
		_tell_mods()
	_write_state()

func _exit_tree() -> void:
	_give_back()

# DefiladeSE calls this when all mods are loaded again and when we are switched off under F9. It
# deletes us only once the next helper is there, which has to find everything as it was.
func _mod_unload() -> void:
	set_process(false)
	if _se.has_signal("mods_changed") and _se.is_connected("mods_changed", _look_at_list):
		_se.disconnect("mods_changed", _look_at_list)
	# While the game closes, we are out of the tree already, and what is below us goes with us.
	if _asking != null and is_inside_tree():
		var off = _se.config.get("disabled_mods") if _se.get("config") is Dictionary else null
		if off is Array and KEEP in off:
			# At once, or it would clear what the next one writes beside this player.
			_say_outcome("")
			_asking.take_back()
			for node in [_catchup, _asking]:
				remove_child(node)
				node.queue_free()
		else:
			_hand_on()
		_catchup = null
		_asking = null
	_give_back()

# Loading all mods again changes nothing for the others in the lobby, so nobody is asked again and
# a match goes on as it was. The next one gets the question with all answers, and what was decided.
func _hand_on() -> void:
	_asking.waits = true
	remove_child(_catchup)
	remove_child(_asking)
	_se.set_meta(HANDED, {"asking": _asking, "catchup": _catchup, "match": _match, "refused": _refused, "why": _why, "told": _told, "waiting_since": _waiting_since, "was_good": _was_good, "word_file": _word_file, "mods": _mods, "asked": _asked, "held": _held,
		"agreed": _agreed, "agreed_in": _agreed_in, "was_open": _was_open, "room": _room, "around": _around, "first": _first, "paused": _paused, "here": _here, "old_bad": _old_bad, "began": _began})
	_word_file = ""
	# If nobody comes, they go too, and the others in the lobby see it.
	get_tree().create_timer(1.0).timeout.connect(_asking.nobody_came.bind(_catchup))

func _take_over(wanted: bool) -> bool:
	var handed = _se.get_meta(HANDED) if _se.has_meta(HANDED) else null
	if not handed is Dictionary:
		return false
	_se.remove_meta(HANDED)
	if not is_instance_valid(handed["asking"]) or not is_instance_valid(handed["catchup"]):
		return false
	if not wanted:
		handed["asking"].nobody_came(handed["catchup"])
		return false
	_asking = handed["asking"]
	_catchup = handed["catchup"]
	add_child(_asking)
	add_child(_catchup)
	_match = handed["match"]
	_refused = handed["refused"]
	_told = handed["told"]
	_waiting_since = handed["waiting_since"]
	_was_good = handed["was_good"]
	_word_file = handed["word_file"]
	_mods = handed["mods"]
	_asked = handed["asked"]
	_held = handed["held"]
	_agreed = handed["agreed"]
	_agreed_in = handed["agreed_in"]
	_was_open = handed["was_open"]
	# Or what runs would be decided anew in the middle of a battle, and a mod could come on that had
	# been off, only because somebody has left since then.
	_room = handed["room"]
	_around = handed["around"]
	_first = handed["first"]
	_paused = handed["paused"]
	_here = handed["here"]
	_old_bad = handed["old_bad"]
	_began = handed["began"]
	if _refused:
		_settle("bad", handed["why"])
	return true

func _give_back() -> void:
	_on = {}
	_hear = {}
	_good_now = false
	if _swapped != null and _se.get("_api_script") == _swapped:
		_se.set("_api_script", _plain)
	if Engine.has_meta(&"dmm_lobby") and Engine.get_meta(&"dmm_lobby") == self:
		Engine.remove_meta(&"dmm_lobby")
	_drop_card()
	_drop_word()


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
	# Once a frame, look whether it is still the match everybody agreed to. Somebody may just
	# have come in.
	if OS.get_thread_caller_id() == OS.get_main_thread_id() and Engine.get_process_frames() != _checked_frame:
		_checked_frame = Engine.get_process_frames()
		# A match has just begun or ended. Without this, a mod would hear "online" for the first
		# moment of a match, and some ask only then.
		if _value(NET, "role") != _role and _broken == "":
			_look(Time.get_ticks_msec())
			_checked_frame = Engine.get_process_frames()
		_good_now = _judged != "" and _shape() == _judged
	return _good_now and _hear.has(id)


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
	# In this order: `is Object` with something that was deleted stops the function in the released game.
	return is_instance_valid(x) and x is Object

# "" with no match, also while the lobby is open again and the joined players are still connected
# to the host of the last one. Between copies on this PC "host" or "guest". From a lobby "window" (the host's,
# whether or not the battle runs in it) or "joined", and "battle" for the process of its own.
# "far" in any other match.
func _where() -> String:
	var role = _value(NET, "role")
	var session = _value(NET, "session")
	if not role is int or not _alive(session):
		return ""
	# Before anybody can connect, the map is built and the first units come. Mods are asked for that already.
	if _value(MP_SPLIT, "child") == true:
		return "battle" if role != CLIENT and session.get("clients") is Dictionary else "far"
	if role == OFF:
		return "window" if _builds() else ""
	if _value(SOLO_SPLIT, "is_child") == true:
		return "far"
	var solo = _value(SOLO_SPLIT, "i")
	if _alive(solo) and solo.has_method("joined") and solo.call("joined") == true:
		return ""
	var lobby = _value(LOBBY, "i")
	if not _alive(lobby) or not lobby.get("lobby") is int:
		return "far"
	# With a lobby the others come through Steam. A host's window also joins 127.0.0.1 then,
	# because its battle runs in a process of its own.
	if lobby.get("lobby") != 0:
		if _asking == null or _asking.line.lobby() == 0:
			return "far"
		if _asking.line.phase() == "open":
			return ""
		# Not the lobby's owner: the game may run the match on another player's PC.
		var leads: bool = _asking.line.host() == _asking.line.me()
		if role == HOST:
			return "window" if leads and session.get("clients") is Dictionary else "far"
		if role != CLIENT:
			return "far"
		if leads:
			return "window" if _runs_elsewhere() else "far"
		return "joined"
	if _runs_elsewhere():
		return "far"
	for name_of in SESSION_NEEDS:
		if not name_of in session:
			return "far"
	if role == HOST:
		return "host" if session.get("bind_ip") == HERE and session.get("clients") is Dictionary else "far"
	return "guest" if role == CLIENT and session.get("_address") == HERE else "far"

# Whether this PC is about to run the match of its lobby and has nobody connected yet.
func _builds() -> bool:
	var lobby = _value(LOBBY, "i")
	if not _alive(lobby) or not lobby.get("lobby") is int or lobby.get("lobby") == 0:
		return false
	if _asking == null or _asking.line.lobby() == 0 or _asking.line.host() != _asking.line.me():
		return false
	return _asking.line.phase() == "starting" or (_asking.line.phase() != "open" and _runs_elsewhere())

# Whether this window's online battle runs in a process of its own, or that one is just starting.
func _runs_elsewhere() -> bool:
	var split = _value(MP_SPLIT, "i")
	return _value(MP_SPLIT, "owner_joining") == true or (_alive(split) and (split.get("active") != false or (split.get("child_pid") is int and split.get("child_pid") > 0)))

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
		"window", "joined":
			# Whoever has a connection but isn't among those who were asked counts as somebody new.
			# The connection of somebody whose game crashed can outlast their place in the lobby.
			var asked: int = maxi(_asking.line.people().size(), _room)
			var extra: bool = _value(NET, "role") == HOST and _players().size() >= asked
			return "%s %d %s %s %s" % [where, _asking.line.lobby(), _asking.consent.state(), _newcomers().size(), extra]
		"battle":
			# The window is one of the players here.
			return "battle %s" % (_players().size() <= int(_word.get("people", 0)))
	return where

func _own_number() -> int:
	var session = _value(NET, "session")
	var peer = session.get("_peer") if _alive(session) else null
	if not peer is MultiplayerPeer or peer.get_connection_status() != MultiplayerPeer.CONNECTION_CONNECTED:
		return 0
	return peer.get_unique_id()


# ---- Finding out whether everybody agreed ----

func _process(_delta: float) -> void:
	var now := Time.get_ticks_msec()
	if now < _next_tick or _broken != "":
		return
	_look(now)

func _look(now: int) -> void:
	# While the window stood still (it loaded a map, or somebody held its frame) nobody was waited for.
	if _last_look > 0 and now - _last_look > STOOD_MS:
		_waiting_since += now - _last_look
	_last_look = now
	_next_tick = now + TICK_MS
	_role = _value(NET, "role") if _value(NET, "role") is int else OFF
	if now >= _next_list:
		_next_list = now + LIST_MS
		_look_at_list()
	match _where():
		"":
			_forget()
			_old_bad = {}
			if _asking != null and _asking.line.lobby() != 0:
				for p in _asking.line.people():
					if _asking.line.mark_of(p["id"], OUTCOME) == "bad":
						_old_bad[p["id"]] = true
			_settle("off", "")
		"far":
			_drop_card()
			# Also true for the process that works out a battle for its own window.
			_settle("bad" if _se.is_online_mp() else "off", NO_WAY)
		"window", "joined":
			_in_lobby(now)
		"battle":
			_as_battle()
		"host":
			_as_host(now)
		"guest":
			_as_guest(now)
	_look_at_parts()

# The manager writes what it knows about the mods, also while the game runs.
func _look_at_list() -> void:
	var time := FileAccess.get_modified_time(_api.resolve_path(CONFIG))
	# The time has whole seconds, and the manager can write it twice in one.
	if time != _list_time or absf(Time.get_unix_time_from_system() - time) < 3.0:
		var config := _read(_api.resolve_path(CONFIG))
		if int(config.get("format", 0)) == FORMAT and config.get("mods") is Dictionary: # Or it is being written right now.
			_list_time = time
			_agree = config.get("agree") == true
			_listed = config["mods"]
	_look_at_mods()

# What counts is what DefiladeSE really runs. Its F9 menu can switch a mod on or off at any time,
# and a mod can fail to load. If that changes anything, everybody has to agree again.
func _look_at_mods() -> void:
	_remember_agreed()
	# The manager is putting them in order. They are all back in a moment, and nobody has to agree again.
	var live = _se.mods.get("dmm_live") if _se.get("mods") is Dictionary else null
	if live is Dictionary and _alive(live.get("instance")):
		var until = live.instance.get("sorting_until")
		if until is int and Time.get_ticks_msec() < until and until < Time.get_ticks_msec() + 11000:
			return
	var now := _running()
	if not _has_begun():
		_held = {}
	else:
		# Nobody can be asked now. What came in since hears the truth until the match is over,
		# and what everybody agreed to goes on.
		var new := {}
		for id in now.keys():
			if not _mods.has(id) or _mods[id].get("print") != now[id].get("print"):
				new[id] = now[id]
				now.erase(id)
		_hold(new)
	_tell_off(now)
	if now == _mods and now.keys() == _mods.keys():
		return
	_mods = now
	_tell_mods()
	if _match != "" and _match != "lobby":
		_forget()
		_settle("off", "")

# The host can start just as somebody turns on one more mod. Nobody has answered about that one, but it
# doesn't take back what they said about the others. So whoever has it lets it wait for the next match,
# as if it had been turned on a moment later.
func _remember_agreed() -> void:
	var lobby: int = _asking.line.lobby() if _asking != null else 0
	if lobby != _agreed_in:
		_agreed_in = lobby
		_agreed = {}
	if lobby == 0:
		return
	var state: String = _asking.consent.state()
	if not _has_begun():
		_was_open = true
		if state in ["yes", "none"]:
			_agreed = _mods
	elif _was_open:
		_was_open = false
		if state != "wait" or _agreed.is_empty():
			return
		var kept := {}
		for id in _mods:
			if _agreed.has(id) and _agreed[id].get("print") == _mods[id].get("print"):
				kept[id] = _mods[id]
		if kept.size() < _mods.size():
			_mods = kept
			_tell_mods()

# F9 says that they are on, so without a word nobody would know why they do nothing.
func _hold(new: Dictionary) -> void:
	var names := []
	for id in new:
		if asks(new[id]) and _held.get(id) != new[id].get("print"):
			names.append(str(new[id].get("name", id)))
		_held[id] = new[id].get("print")
	if names.is_empty():
		return
	var who: String = names[0] if names.size() == 1 else ", ".join(names.slice(0, 3)) + (" and %d more" % (names.size() - 3) if names.size() > 3 else "")
	_show("%s %s for the next match. In this one only the mods run that everyone was asked about when it began." % [who, "waits" if names.size() == 1 else "wait"])

# From the moment the host starts it. The battle's own process gets its mods before that.
func _has_begun() -> bool:
	return _asking != null and _asking.line.lobby() != 0 and _asking.line.phase() != "open"

func _leads_lobby() -> bool:
	return _asking != null and _asking.line.lobby() != 0 and _asking.line.owner() == _asking.line.me()

func _running() -> Dictionary:
	var known = _se.get("mods")
	var order = _se.get("mod_order")
	if not known is Dictionary or not order is Array:
		return _listed
	var out := {}
	for id in order:
		var record = known.get(id)
		# Our other helpers aren't in the manager's list. Something else with such a name is.
		if record is Dictionary and record.get("status") == "loaded" and (_listed.has(id) or not str(id).begins_with("dmm_")):
			out[id] = _about(id, record)
	for id in _listed:
		if _listed[id].get("left") == true and not out.has(id):
			out[id] = _listed[id]
	for id in _looked.keys():
		if not out.has(id):
			_looked.erase(id)
	return out

# Its files can change while it runs, or before it is loaded again. So the manager's word only
# counts if it is about the scripts that were there when the mod was loaded. Until such a word
# comes, the mod is one that nobody knows anything about.
func _about(id: String, record: Dictionary) -> Dictionary:
	# DefiladeSE makes this anew each time it loads a mod.
	var run: int = record["api"].get_instance_id() if _alive(record.get("api")) else 0
	if not _looked.has(id) or _looked[id]["run"] != run:
		_looked[id] = {"run": run, "scripts": scripts_in(str(record.get("dir"))), "about": {}, "word": null, "is_old": false, "is_gone": false, "is_past": false}
	var found: Dictionary = _looked[id]
	if _listed.has(id) and found["word"] != _listed[id]:
		var word: Dictionary = _listed[id]
		found["word"] = word
		# Not what else is there: some mods write scripts of their own while they run.
		if word.get("files") is Array and word.get("scripts") == print_of(found["scripts"], word["files"]):
			found["about"] = word
		found["is_old"] = not found["about"].is_empty() and found["about"] != word
		if found["is_old"] and asks(found["about"]):
			# The battle's own process would load the new files, which nobody in the lobby knows of.
			_show("The files of %s changed while Defilade runs. Choose Reload Mods in the F9 menu. Until then it stays off in lobbies that you host." % found["about"].get("name", id))
	if found["about"].is_empty():
		var manifest: Dictionary = record["manifest"] if record.get("manifest") is Dictionary else {}
		var kind = _listed[id].get("kind") if _listed.has(id) else manifest.get("lobby_mods", "")
		found["about"] = {"name": str(manifest.get("name", id)), "version": str(manifest.get("version", "")), "print": print_of(found["scripts"], found["scripts"].keys()).left(12),
			"kind": kind if kind in ["", "visual", "host", "everyone"] else "never", "hint": "", "asks": 2, "reached": true, "page": 0}
	if not asks(found["about"]):
		return found["about"]
	var is_gone := not FileAccess.file_exists(str(record.get("dir")).path_join("mod.json"))
	if is_gone and not found["is_gone"]:
		_show("The folder of %s is gone, so it stays off in lobbies that you host. Put it back, or turn it off in the F9 menu." % found["about"].get("name", id))
	found["is_gone"] = is_gone
	if _plain == null or not _alive(record.get("api")) or record["api"].get_script() != _plain:
		# What everybody was asked about holds until the match is over, whatever happens to the files.
		if _has_begun() and _mods.has(id) and _mods[id].get("print") == found["about"].get("print"):
			return _mods[id]
		# The battle's own process wouldn't have it. So it would run at the others and not where the battle is.
		if (is_gone or found["is_old"]) and found["about"].get("kind") != "visual" and _leads_lobby():
			return found["about"].merged({"kind": "reload"}, true)
		return found["about"]
	# It was turned on while this was switched off under F9, so it asks past us. It would hold back
	# here and run at the others, so it has to stay off at everybody.
	if not found["is_past"]:
		found["is_past"] = true
		_show("%s was turned on while \"Mods in agreed lobbies\" was off, so it stays off in matches. Choose Reload Mods in the F9 menu." % found["about"].get("name", id))
	return found["about"].merged({"kind": "reload", "reached": false}, true)

## The same as `print_of` in lobby.rs: a fingerprint of these files, whatever else is there.
static func print_of(scripts: Dictionary, files: Array) -> String:
	return "\n".join(PackedStringArray(files.map(func(f): return "%s %s" % [scripts.get(f, ""), f]))).sha256_text()

## Every script in there: its name -> its fingerprint.
static func scripts_in(dir: String, inside := "", found := {}) -> Dictionary:
	var at := DirAccess.open(dir)
	if at == null:
		return found
	# Godot and Windows call other files hidden than the manager does, such as those from a Mac.
	at.include_hidden = true
	for file in at.get_files():
		if file.to_lower().ends_with(".gd") and not file.begins_with(".") and found.size() < MOST_SCRIPTS:
			found[inside + file] = FileAccess.get_sha256(dir.path_join(file))
	for folder_in in at.get_directories():
		if found.size() < MOST_SCRIPTS and not folder_in.begins_with(".") and not at.is_link(folder_in):
			scripts_in(dir.path_join(folder_in), inside + folder_in + "/", found)
	return found

# What is in the mods folder but switched off under F9: there it takes one click, and no download.
func _tell_off(running: Dictionary) -> void:
	if _asking == null:
		return
	var off := {}
	for id in _listed:
		if not running.has(id) and _se.get("mods") is Dictionary and _se.get("mods").get(id) is Dictionary and _se.get("mods")[id].get("status") == "disabled":
			off[id] = _listed[id].get("print", "")
	_asking.consent.off_here = off

func _tell_mods() -> void:
	_asked = _parts.with(_mods, _asked) if _parts != null else _mods
	if _asking != null:
		_asking.set_mods(_asked.keys().map(func(id): return _asked[id].merged({"id": id, "asks": asks_for_all(id, _asked[id], [])}, true)))

# The player can want a part of a mod or not at any time, and another PC can become the host.
func _look_at_parts() -> void:
	if _parts == null:
		return
	if _parts.with(_mods, _asked).keys() != _asked.keys():
		_tell_mods()
	_parts.tell(_mods, _asked, _asking.consent, _state, _on, _left_out, _why)
	_part_sign.show_use(_parts.in_use(_state == "good", _on))

func _forget() -> void:
	_drop_card()
	_drop_word()
	_say_outcome("")
	_word = {}
	_match = ""
	_refused = false
	_was_good = false
	_room = 0
	_around = {}
	_first = null
	_frozen = []
	_paused = ""
	_seen_players = ""

func _as_host(now: int) -> void:
	if _match == "":
		_match = Crypto.new().generate_random_bytes(16).hex_encode()
	var players := _players()
	if str(players) != _seen_players:
		_seen_players = str(players)
		_waiting_since = now
	if players.is_empty():
		_settle("off" if not _refused else "bad", "Nobody has joined yet." if not _refused else _why)
	elif not _refused:
		# In this order: whoever comes in while the cards are read changes the shape.
		var shape := _shape()
		var verdict := judge(_agree, _mods, answers(_match, players, _cards()))
		if verdict["said"] == "wait" and now - _waiting_since < PATIENCE_MS:
			_settle("wait", verdict["why"])
		elif verdict["said"] == "good":
			_judged = shape
			_settle("good", "", verdict["on"], verdict["off"])
		else:
			# For the rest of this match, so that mods don't come and go in a battle.
			_refused = true
			_settle("bad", verdict["why"])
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
		var chosen := for_guest(_mods, host.get("on", {}), host)
		_settle("good", "", chosen["on"], chosen["off"])
	elif host.get("state") == "bad":
		_settle("bad", str(host.get("why", "")).left(300))
	elif now - _waiting_since < PATIENCE_MS or not host.is_empty() or _state == "good":
		if _state == "good":
			_waiting_since = now
		_settle("wait", "Waiting for the host.")
	else:
		_settle("bad", "The host doesn't have \"Allow Multiplayer Mods\" on.")
	_show_card(now)

# A match from a normal lobby, in the window of somebody who plays. Everybody was asked there.
func _in_lobby(now: int) -> void:
	var consent = _asking.consent
	var leads: bool = _where() == "window"
	# A window that hung between two matches hasn't seen the lobby in between, and would go on with what
	# it knew about the last one.
	var here := [_asking.line.host(), _own_number() if not leads else 0]
	if _match != "" and (here[0] != _here[0] or (here[1] != _here[1] and 0 not in [here[1], _here[1]])):
		_forget()
	_here = here if here[1] != 0 or here[0] != _here[0] else _here
	if _match == "":
		_match = "lobby"
		_waiting_since = now
		_began = now
	if not _refused:
		var shape := _shape()
		var others: Array = consent.others()
		var verdict := _verdict(shape, others, leads)
		# The host decides within that time after it is in the match, which can be much later than here.
		if verdict["said"] != "wait" or verdict["why"] == FOR_HOST:
			_waiting_since = now
		match verdict["said"]:
			"good":
				if not _was_good:
					_first = verdict["on"].duplicate()
				_was_good = true
				_room = maxi(_room, _asking.line.people().size())
				# Only those the answers were about.
				_around[_asking.line.me()] = true
				for other in others:
					_around[other["number"]] = true
				_judged = _shape()
				_stay_off(verdict, leads)
				# Mods for the host run where the battle runs.
				if not leads:
					_keep_out(verdict, AT_HOST)
				elif _runs_elsewhere():
					_keep_out(verdict, ELSEWHERE)
				# What others have and this player doesn't. Or it would only be missing without a word.
				for m in consent.missing():
					if m.asks > 0 and not _mods.has(m.id):
						verdict["off"][m.id] = MISSING_HERE
						_lacking[m.id] = m.name
				_settle("good", "", verdict["on"], verdict["off"])
			"off":
				_settle("off", verdict["why"])
			"wait" when now - _waiting_since < PATIENCE_MS:
				_settle("wait", verdict["why"])
				if _was_good and _paused == "" and now - _waiting_since >= PAUSE_MS:
					_paused = verdict["why"]
					_tell("The mods that need everyone's yes are paused. %s They come back on if that player leaves soon." % _paused)
			_:
				# For the rest of this match, so that mods don't come and go in a battle.
				_refused = true
				_settle("bad", verdict["why"])
	_say_outcome(_state + (JSON.stringify(_frozen) if _state == "good" and not _frozen.is_empty() else ""))
	if leads and _runs_elsewhere():
		_hand_over(now)

func _verdict(shape: String, others: Array, leads: bool) -> Dictionary:
	var consent = _asking.consent
	if consent.kept_off():
		return {"said": "bad", "why": NO_HOST}
	var new := _newcomers()
	# `consent.gd` looks four times a second, so what it says can be from before somebody came in.
	if _asking.line.people().any(func(p): return p["id"] != _asking.line.me() and not others.any(func(o): return o["number"] == p["id"])):
		return {"said": "wait", "why": "%s came in and wasn't asked." % (", ".join(new) if not new.is_empty() else "Somebody")}
	if shape.ends_with("true"):
		return {"said": "wait", "why": "Somebody is in the match who wasn't asked."}
	var verdict := {}
	if consent.state() == "none":
		if not _was_good:
			return {"said": "off", "why": "There is nothing to ask."}
		if not new.is_empty():
			return {"said": "wait", "why": "%s came in and wasn't asked." % ", ".join(new)}
		# Only people who agreed are left, perhaps just this one.
		var still_there := {}
		for id in _first:
			if _mods.has(id):
				still_there[id] = str(_mods[id].get("print"))
		verdict = {"said": "good", "why": "", "on": still_there, "off": {}, "at_host": still_there.keys().filter(func(id): return kind_for_all(id, _mods[id], others) == "host")}
	elif consent.mine() == null and not _was_good and not consent.can_agree():
		return {"said": "bad", "why": "Not everybody's mods could be shown, so nobody could be asked."}
	elif consent.mine() == null:
		return {"said": "wait", "why": "You haven't answered, or the players or mods changed after you did."}
	else:
		verdict = _judge_shown(consent, others)
	if verdict["said"] == "wait" and not new.is_empty():
		verdict["why"] = "%s came in and wasn't asked." % ", ".join(new)
	if verdict["said"] == "good" and others.any(func(o): return o["number"] != _asking.line.host() and _says_bad(o["number"])):
		verdict = {"said": "bad", "why": "They stay off in another player's game."}
	if not leads and verdict["said"] == "good":
		verdict = _as_host_says(others, verdict)
	return verdict

# A window that hangs can't take back what it said about the match before, so that doesn't count at
# first. If it goes on saying so, its mods are off, and then they have to be off at everybody.
func _says_bad(id: int) -> bool:
	if _asking.line.mark_of(id, OUTCOME) != "bad":
		_old_bad.erase(id)
		return false
	return not _old_bad.has(id) or _last_look - _began > PATIENCE_MS

# Names of those who came into the lobby after it was found good.
func _newcomers() -> Array:
	if not _was_good:
		return []
	return _asking.line.people().filter(func(p): return not _around.has(int(p["id"]))).map(func(p): return _asking.consent.plain(p["name"], 32))

# Somebody who leaves can make a mod possible that wasn't until then. In the middle of a battle it
# stays off, and it has to do so for everybody, also for somebody who comes back and knows only
# what is so now. So the host names those beside its "good", also while they aren't possible yet:
# when somebody leaves, the others may notice before they hear from the host again.
func _stay_off(verdict: Dictionary, leads: bool) -> void:
	var off := {}
	for id in verdict["on"]:
		if not _first.has(id):
			off[id] = true
	if leads:
		_frozen = _mods.keys().filter(func(id): return not _first.has(id) and asks(_mods[id]))
	else:
		for id in _frozen_at_host():
			off[id] = true
	for id in off:
		if verdict["on"].erase(id):
			verdict["off"][id] = "it was off when the match began"

func _frozen_at_host() -> Array:
	var json := JSON.new()
	var text: String = _asking.line.mark_of(_asking.line.host(), OUTCOME).trim_prefix("good")
	return json.data if text.length() < 8000 and text.begins_with("[") and json.parse(text) == OK and json.data is Array else []

# Nobody can have agreed to what they weren't shown.
func _judge_shown(consent, others: Array) -> Dictionary:
	var shown := {}
	for id in _asked:
		if consent.shows(id):
			shown[id] = _asked[id]
	var verdict := judge(consent.mine(), shown, others)
	for id in _asked if verdict["said"] == "good" else {}:
		if not shown.has(id) and asks_for_all(id, _asked[id], []) in [1, 2] and not _asked[id].get("kind") in ["never", "reload"]:
			verdict["off"][id] = "its id can't be shown to the others"
	return verdict

func _keep_out(verdict: Dictionary, why: String) -> void:
	for id in verdict["on"].keys():
		if id in verdict["at_host"]:
			verdict["on"].erase(id)
			verdict["off"][id] = why

# The host's word counts too, so that a mod never runs at one player and not at the other.
func _as_host_says(others: Array, verdict: Dictionary) -> Dictionary:
	var host: int = _asking.line.host()
	if not others.any(func(o): return o["number"] == host):
		return {"said": "bad", "why": "The player whose PC ran the match has left."}
	if not others.any(func(o): return o["number"] == host and o["mods"] is Dictionary):
		return {"said": "bad", "why": NO_HOST}
	match _asking.line.mark_of(host, OUTCOME).get_slice("[", 0):
		"good":
			return verdict
		"bad":
			return {"said": "bad", "why": "The host's game found that not everybody agreed."}
	return {"said": "wait", "why": FOR_HOST}

func _say_outcome(state: String) -> void:
	if _asking != null and _asking.line.lobby() != 0:
		_asking.line.set_mark(OUTCOME, state)

# ---- From the host's window to its battle ----

static func word_file(nonce: String) -> String:
	return folder().path_join(nonce + ".battle") if nonce.is_valid_ascii_identifier() or nonce.is_valid_int() else ""

func _hand_over(now: int) -> void:
	var split = _value(MP_SPLIT, "i")
	var file := word_file(str(split.get("nonce"))) if _alive(split) else ""
	if file == "":
		return
	var word := {"format": FORMAT, "state": _state, "why": _why, "people": maxi(_asking.line.people().size(), _room), "on": _on.duplicate()}
	if _state == "good":
		for id in _left_out:
			if _left_out[id] == ELSEWHERE:
				word["on"][id] = str(_mods[id].get("print"))
	if file != _word_file:
		_drop_word()
	elif word == _word and now < _next_word:
		return
	_word = word.duplicate(true)
	_word_file = file
	_next_word = now + WORD_MS
	word["at"] = Time.get_unix_time_from_system()
	DirAccess.make_dir_recursive_absolute(folder())
	if _put(file, JSON.stringify(word)):
		_lost_words = 0
		return
	_lost_words += 1
	if _lost_words >= WORD_TRIES and _state == "good":
		_refused = true
		_settle("bad", "The game can't write to this PC's disk. It may be full.")
		# The last word there still says good.
		_drop_word()

func _drop_word() -> void:
	if _word_file != "":
		for file in [_word_file, _word_file + ".tmp"]:
			DirAccess.remove_absolute(file)
		_word_file = ""

func _as_battle() -> void:
	var solo = _value(SOLO_SPLIT, "i")
	var file := word_file(str(solo.get("nonce"))) if _alive(solo) else ""
	var word := _read(file) if file != "" else {}
	var at = word.get("at")
	# Once words come in, only that counts and not the clock, which can be set in the middle of a battle.
	if at is float and at != _word_at:
		if _word_at != 0.0 or absf(Time.get_unix_time_from_system() - at) <= OLD_WORD:
			_word_came = Time.get_ticks_msec()
		_word_at = at
	var fresh: bool = _word_came >= 0 and Time.get_ticks_msec() - _word_came <= OLD_WORD * 1000
	if word.get("format") != float(FORMAT) or not at is float or not fresh or not word.get("on") is Dictionary or not word.get("people") is float:
		_word = {}
		_settle("wait", "Waiting for this battle's window.")
		return
	_word = word
	if word.get("state") != "good":
		_settle("bad" if word.get("state") == "bad" else "wait", str(word.get("why", "")).left(300))
		return
	_judged = "battle true"
	var on := {}
	for id in word["on"]:
		# The same folder of mods, but a file can have changed since the window loaded it, and what may never run is looked at here once more.
		if id is String and _mods.has(id) and not _mods[id].get("kind") in ["never", "reload"] and _mods[id].get("reached") != false and _mods[id].get("print") == word["on"][id]:
			on[id] = word["on"][id]
	_settle("good", "", on)

## What each player said, from their cards: {number, agree, mods}. `agree` is null as long as
## nothing came. `mods` is null for a player without this helper, who
## can only agree in a lobby's chat.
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
	var at_host := []
	for id in mods:
		var mine: Dictionary = mods[id]
		var question := asks_for_all(id, mine, others)
		if question == 0 or mine.get("kind") in ["never", "reload"]:
			continue
		var why := ""
		var kind := kind_for_all(id, mine, others)
		if kind == "never":
			why = "another player's copy of it is not for online"
		elif kind == "reload":
			why = RELOAD
		elif kind == "host":
			at_host.append(id)
		elif kind != "visual":
			for other in others:
				var theirs = other["mods"].get(id) if other["mods"] is Dictionary else null
				if not theirs is Dictionary:
					why = "not everyone has it"
				elif theirs.get("print") != mine.get("print"):
					why = "not everyone has the same version"
		if question == DIRECTLY:
			why = DIRECT
		if why == "":
			on[id] = str(mine.get("print"))
		else:
			off[id] = why
	return {"said": "good", "why": "", "on": on, "off": off, "at_host": at_host}

## The label isn't one of the files that `print` covers, so the same mod can have another label at
## another player. Everybody has to come to the same end then, and the pop-up says it like this too:
## a no counts for all, and otherwise it is treated like one that nobody has labelled.
static func kind_for_all(id: String, mine: Dictionary, others: Array) -> String:
	var kind := str(mine.get("kind", ""))
	for other in others:
		var theirs = other["mods"].get(id) if other["mods"] is Dictionary else null
		if theirs is Dictionary and theirs.get("kind") != kind:
			var both := [kind, theirs.get("kind")]
			kind = "never" if "never" in both else "reload" if "reload" in both else ""
	return kind

## Whether a mod asks if it is online: 0 no, 1 yes, 2 can't be told, DIRECTLY if it looks at the
## connection itself, where our answer doesn't reach it. Players can have different versions of the
## manager, and a newer one may see more in the same files. Everybody goes by the one that saw most, or
## a mod would run at some and hold back at others.
static func asks_for_all(id: String, mine: Dictionary, others: Array) -> int:
	var most := DIRECTLY if mine.get("reached") == false else int(mine.get("asks", 0))
	for other in others:
		var theirs = other["mods"].get(id) if other["mods"] is Dictionary else null
		if theirs is Dictionary and theirs.get("print") == mine.get("print"):
			most = maxi(most, DIRECTLY if theirs.get("reached") == false else int(theirs.get("asks", 0)))
	return most

## Which mods run at a player who joined. `agreed` is what the host found: id -> fingerprint.
static func for_guest(mods: Dictionary, agreed, host: Dictionary) -> Dictionary:
	var on := {}
	var off := {}
	for id in mods:
		var question := asks_for_all(id, mods[id], [host])
		if question == 0 or mods[id].get("kind") in ["never", "reload"]:
			continue
		if question == DIRECTLY:
			off[id] = DIRECT
			continue
		match kind_for_all(id, mods[id], [host]):
			"never":
				off[id] = "another player's copy of it is not for online"
			"reload":
				off[id] = RELOAD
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

## Whether a mod would wait for an answer, going by what this PC knows. "never" is the author's no, and
## "reload" one whose files changed since it was loaded.
static func asks(about: Dictionary) -> bool:
	return float(about.get("asks", 0)) > 0 and not about.get("kind") in ["never", "reload"]

# Not `_set`: Godot calls a function of that name by itself.
func _settle(state: String, why: String, on := {}, off := {}) -> void:
	_state = state
	_why = why
	_on = on
	_hear = {}
	for id in on:
		_hear[str(id).get_slice("/", 0)] = true
	_left_out = off
	_checked_frame = -1
	if state != "good":
		_judged = ""
	_write_state()
	if state == "off":
		_told = ""
	if state in ["off", "wait"]:
		return
	var text := ""
	if state == "bad":
		text = "The mods that need everyone's yes stay off in this match. " + why
	else:
		# Those that run in the battle are on, too.
		var here := on.duplicate()
		for id in off:
			if off[id] == ELSEWHERE:
				here[id] = true
		if not here.is_empty():
			text = ("Mods are on again: %s." if _paused != "" else "On in this match, because everyone agreed: %s.") % _names(here)
		elif AT_HOST in off.values() or _host_runs():
			text = "Everyone agreed. The mods of this match run on the host's PC."
		else:
			text = "Everyone agreed, but none of the mods can run in this match."
		for id in off:
			if off[id] not in [ELSEWHERE, AT_HOST]:
				text += " %s stays off: %s." % [_name_of(id), off[id]]
		_paused = ""
	_tell(text)

# Whether the player who runs the battle has something on that runs only there.
func _host_runs() -> bool:
	if _asking == null or _where() != "joined":
		return false
	var others: Array = _asking.consent.others()
	for other in others:
		if other["number"] == _asking.line.host() and other["mods"] is Dictionary:
			return other["mods"].values().any(func(m): return asks_for_all(m["id"], m, others) in [1, 2] and kind_for_all(m["id"], m, others) == "host")
	return false

func _tell(text: String) -> void:
	if text != _told:
		_told = text
		_show(text)

func _show(text: String) -> void:
	_say(text)
	if DisplayServer.get_name() != "headless":
		_api.notify(text, "info", 8.0)

func _names(ids: Dictionary) -> String:
	return ", ".join(ids.keys().map(_name_of))

func _name_of(id: String) -> String:
	return str(_asked.get(id, _mods.get(id, {})).get("name", _lacking.get(id, id)))

# Names of players and of their mods come from others, and DefiladeSE's log view knows tags.
func _say(text: String) -> void:
	_api.log_info(text.replace("[", "(").replace("]", ")"))


# ---- Cards ----

static func folder() -> String:
	return OS.get_temp_dir().path_join("dmm-lobby")

# Without that folder, Godot would write an error into the game's log each time.
static func _files() -> PackedStringArray:
	return DirAccess.get_files_at(folder()) if DirAccess.dir_exists_absolute(folder()) else PackedStringArray()

# What a crash left there, once nobody can come back to it.
static func sweep() -> void:
	for file in _files():
		var whole := folder().path_join(file)
		if file.trim_suffix(".tmp").get_extension() in ["json", "battle", "answer"] and Time.get_unix_time_from_system() - FileAccess.get_modified_time(whole) > FORGOTTEN:
			DirAccess.remove_absolute(whole)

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
		for file in [_own_file(), _own_file() + ".tmp"]:
			DirAccess.remove_absolute(file)

# Everybody else's, with every field we use checked: any program can write there.
func _cards() -> Array:
	var out := []
	var own := _own_file().get_file()
	var seen := {}
	for found in _files():
		var file := found.trim_suffix(".tmp") # See `_read`.
		if file == own or file.get_extension() != "json" or seen.has(file) or out.size() >= MAX_CARDS:
			continue
		seen[file] = true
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
	if f == null:
		# On Windows, Godot deletes the old file before the new one takes its name. In that moment
		# the new one is there whole. Without it, mods would go off for a blink in the battle.
		f = FileAccess.open(file + ".tmp", FileAccess.READ)
	if f == null or f.get_length() > MAX_CARD:
		return {}
	var json := JSON.new()
	if json.parse(f.get_as_text()) != OK or not json.data is Dictionary:
		return {}
	return json.data

# Put in place whole, because others can look at any moment. What was there stays if that fails.
func _put(file: String, text: String) -> bool:
	var out := FileAccess.open(file + ".tmp", FileAccess.WRITE)
	if out == null:
		return false
	out.store_string(text)
	out.flush()
	var whole := out.get_error() == OK
	out.close()
	return whole and DirAccess.rename_absolute(file + ".tmp", file) == OK

# For whoever tries this: what was decided and why, one file for each copy of the game.
func _write_state() -> void:
	var text := JSON.stringify({"state": _state, "why": _why if _broken == "" else _broken, "on": _on.keys(), "off": _left_out, "asked": _swapped != null and _broken == ""})
	if text != _last_state:
		_last_state = text
		_put(_api.resolve_path("state-%d.json" % OS.get_process_id()), text)
