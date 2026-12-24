extends Node
# dmm-lobby-mods-not-for-release
#
# Puts the parts together that ask everybody in a lobby whether mods may be on: the rules
# (consent.gd), the game's lobby (lobby_line.gd), the pop-up (consent_page.gd) and the chat
# (chat_consent.gd). `main.gd` adds it, gives it this PC's mods and reads the answers.

const COUNTDOWN := 10.0
const MOST_BYTES := 262144

signal changed
signal get_missing(list: Array)

var consent
var line
var waits := false                   # taken out of the game for a moment, for the next `main.gd`

var _api
var _page
var _chat
var _aside := false
var _told := ""
var _next_settings := 0.0
var _open_until := -COUNTDOWN        # when the lobby was last open and not about to start
const JUST_ENDED := 4.0              # this PC may see the end of a match so much later than others

var _runs_since := INF               # when this PC saw that the match runs
var _later := {}                     # who wrote "no mods" during a match, or "n" as it ended: [lobby, "n" at]
var _asked_before := false           # whether it was looked up what this player answered before a crash
var _clock := 0.0                    # seconds, without the time in which the game stood still
var _ticks := -1


## Before this is added to the tree.
func setup(api) -> void:
	_api = api
	process_mode = Node.PROCESS_MODE_ALWAYS
	consent = api.load_script("consent.gd").new()
	line = api.load_script("lobby_line.gd").new()
	consent.line = line
	var se = api.get_se()
	var script = se.get_script() if is_instance_valid(se) else null
	if script is Script:
		consent.loader = str(script.get_script_constant_map().get("SE_VERSION", ""))
	consent.changed.connect(_on_changed)
	consent.keep.connect(_keep)
	consent.asks_in_chat.connect(_on_asks_in_chat)
	line.heard.connect(func(id: int, text: String) -> void:
		if _chat == null:
			return
		if not line.phase() in ["open", "starting"]:
			if consent.i_am_asker():
				_chat.missed(id, text)
			# Once the match runs, a "no" alone is about something else, and what runs stays as it is.
			# Right before its end it may come from a PC on which the lobby is open already.
			var said: Dictionary = _chat.read(text)
			if said.says == "no" and (said.about or not _later.has(id) or _later[id][1] < INF):
				# And in its first seconds, or if this PC stood still meanwhile, it may be older than the match.
				_later[id] = [line.lobby(), INF if said.about or _clock - _runs_since < JUST_ENDED else _clock]
			return
		if consent.i_am_asker():
			_chat.heard(id, text)
			return
		if _chat.read(text).says == "no":
			consent.overheard_no(id))
	# Written by its own thread. Without it, people without the manager simply never answer.
	if FileAccess.file_exists(api.resolve_path("chat_consent.gd")):
		_chat = api.load_script("chat_consent.gd").new()
		_chat.still = func(code: String) -> bool: return consent.still(code)
		_chat.say.connect(func(text: String) -> void: line.say(text))
		_chat.answered.connect(func(id: int, said: String, code: String) -> void: consent.heard_in_chat(id, said, code))
		_chat.asked.connect(func(ids: Array, code: String) -> void: consent.asked_in_chat(ids, code))
	# Online battles of a host can run in a process without a window. There is nobody to ask.
	if DisplayServer.get_name() != "headless":
		_page = api.load_script("consent_page.gd").new()
		_page.consent = consent
		_page.answered.connect(func(yes: bool, code: String) -> void: consent.answer(yes, code))
		_page.is_covered = is_covered
		_page.wants_missing.connect(func() -> void: get_missing.emit(consent.missing()))
		add_child(_page)


## [{id, name, version, print, kind, asks, page}] of the mods that are on, whenever that changes.
func set_mods(list: Array) -> void:
	consent.set_mods(list)


## Keeps the pop-up away while another window of ours is open.
func aside(on: bool) -> void:
	_aside = on


func _process(_seconds: float) -> void:
	if not line.find():
		if line.problem != "" and _told == "":
			_told = line.problem
			_api.log_warn("Can't ask about mods in lobbies: this version of the game has no " + _told)
			say_out_of_step(_api)
		if _page != null:
			_page.look(false)
		return
	if not _asked_before and line.me() != 0:
		_asked_before = true
		consent.take_up(_kept())
	var now := _time()
	if now >= _next_settings and line.lobby() != 0:
		_next_settings = now + 1.0
		consent.settings = settings_of(_api.get_se())
	consent.tick(now)
	if line.phase() in ["open", "starting"]:
		_runs_since = INF
	elif _runs_since == INF:
		_runs_since = now
	if _chat != null:
		# Whoever isn't the asker misses answers, so nothing older may be left if that changes.
		_chat.people(consent.chat_people() if consent.i_am_asker() else [])
		_chat.hidden = not line.shows_chat()
		if line.phase() == "open" and not _later.is_empty():
			for id in _later:
				if _later[id][0] != line.lobby() or now - _later[id][1] > JUST_ENDED:
					continue
				if consent.i_am_asker():
					_chat.heard(id, "no mods")
				else:
					consent.overheard_no(id)
			_later = {}
		if consent.i_am_asker():
			_chat.outcome(consent.state())
			_chat.tick(now)
	if _page != null:
		_page.show_chat(line.shows_chat())
		_page.menu_key = menu_key()
		_page.can_get = not get_missing.get_connections().is_empty()
		_page.starting = line.lobby() != 0 and line.phase() == "starting"
		_page.look(not _aside and line.lobby() != 0 and _has_time(now) and not _api.is_in_match())
		if not consent.is_in_lobby() or line.phase() in ["ready", "playing"]:
			_page.later_is_over()
		line.hide_lines(consent.asker())


# id -> 6 letters for each mod that has settings under F9. The same settings give the same letters on
# every PC. Buttons aren't settings, and texts can be private and rarely change a battle.
static func settings_of(se) -> Dictionary:
	var out := {}
	var all = se.get("registered_settings") if is_instance_valid(se) else null
	var config = se.get("config") if is_instance_valid(se) else null
	var saved = config.get("mod_settings") if config is Dictionary else null
	for id in all if all is Dictionary else {}:
		var mine = saved.get(id) if saved is Dictionary else null
		var values := {}
		for s in all[id] if all[id] is Array else []:
			if s is Dictionary and s.get("type") in ["bool", "int", "float", "choice"]:
				var value = mine.get(s.get("key"), s.get("default")) if mine is Dictionary else s.get("default")
				# From the settings file every number comes back with a fraction.
				values[str(s.get("key"))] = "%.4f" % value if value is int or value is float else str(value)
		if not values.is_empty():
			var keys := values.keys()
			keys.sort()
			out[str(id)] = JSON.stringify(keys.map(func(k): return [k, values[k]])).sha256_text().left(6)
	return out


# What was sent while the game stood still, for loading or because the PC is slow, is only read afterwards. So
# that time mustn't count as time in which somebody said nothing.
func _time() -> float:
	var ticks := Time.get_ticks_msec()
	if _ticks >= 0:
		_clock += minf((ticks - _ticks) / 1000.0, 0.5)
	_ticks = ticks
	return _clock


func _enter_tree() -> void:
	waits = false


# While the game counts down, somebody who is still reading can answer and others can change their mind.
# The match goes by the answers it finds once it runs. Not for longer, because the game may be loading.
func _has_time(now: float) -> bool:
	if line.phase() == "open":
		_open_until = now
	return line.phase() == "open" or (line.phase() == "starting" and now - _open_until < COUNTDOWN)


# DefiladeSE's own menu lies over the pop-up, and people type in it.
func is_covered() -> bool:
	var se = _api.get_se()
	var menu = se.get("_mod_menu") if is_instance_valid(se) else null
	return is_instance_valid(menu) and menu.get("_is_open") == true


func menu_key() -> int:
	var se = _api.get_se()
	var config = se.get("config") if is_instance_valid(se) else null
	return int(config.get("menu_hotkey", KEY_F9)) if config is Dictionary else KEY_F9


## An update of the game or of DefiladeSE took away something that the question in lobbies needs. The
## others only see a player without the manager then, so this player has to hear why. Not at once,
## because the game is still showing its first pictures.
static func say_out_of_step(api, after := 6.0) -> void:
	if DisplayServer.get_name() != "headless":
		Engine.get_main_loop().create_timer(after).timeout.connect(func() -> void:
			api.notify("Your mods can't be agreed on in lobbies with this version of Defilade or DefiladeSE. Look for updates of DefiladeSE and the mod manager. Until then, mods hold back online as always.", "warn", 14.0))


func _exit_tree() -> void:
	if not waits:
		line.let_go()


## All mods were loaded again, but there was no `main.gd` that took this over.
func nobody_came(catchup) -> void:
	if waits:
		line.let_go()
		catchup.queue_free()
		queue_free()


# This player's own answers, in this PC's folder for temporary files, for when the game crashes in a
# match. The number is there because two copies of the game can run on one PC.
func _file() -> String:
	return OS.get_temp_dir().path_join("dmm-lobby").path_join("%d.answer" % line.me())


## The player switched all of this off, so they don't stand by what they said.
func take_back() -> void:
	_keep({})


func _keep(answers: Dictionary) -> void:
	if line.me() == 0:
		return
	if answers.is_empty():
		DirAccess.remove_absolute(_file())
		return
	DirAccess.make_dir_recursive_absolute(_file().get_base_dir())
	var out := FileAccess.open(_file(), FileAccess.WRITE)
	if out != null:
		out.store_string(JSON.stringify(answers))


func _kept() -> Dictionary:
	var file := FileAccess.open(_file(), FileAccess.READ)
	if file == null or file.get_length() > MOST_BYTES:
		return {}
	var json := JSON.new()
	return json.data if json.parse(file.get_as_text()) == OK and json.data is Dictionary else {}


func _on_changed() -> void:
	if _page != null:
		_page.update()
	changed.emit()


func _on_asks_in_chat(code: String) -> void:
	if _chat != null:
		_chat.people(consent.chat_people())
		_chat.question(code, consent.rows() if code != "" else [])
		for p in consent.people() if code != "" else []:
			if p.way == "chat" and p.said != null:
				_chat.knows(p.id, "yes" if p.said else "no", code)
			elif p.way == "chat" and consent.was_asked(p.id) != "":
				_chat.knows(p.id, "", consent.was_asked(p.id))
