extends RefCounted
# dmm-lobby-mods-not-for-release
#
# A mod can hold back only one part of itself online, such as Gods Eye View in The Scenario Box.
# Then only that part is asked about, and only while the player whose PC runs the match wants it.
# So nobody is asked about something that isn't going to be used. For the question a part is like
# a mod of its own, `<mod>/<part>`. The mod itself hears the answer from DefiladeSE as always.
#
# The two talk through DefiladeSE's events, so the mod needs nothing from us:
#   lobby_part     {mod, part, on}                      from the mod, whenever its player decides
#   lobby_part_use {mod, part, on}                      from the mod, when its player begins to use it and ends
#   lobby_part_is  {mod, part, state, why, yes, all}    from here, whenever anything of it changes

const ASKS := "lobby_part"
const USES := "lobby_part_use"
const TELLS := "lobby_part_is"
const USE_MARK := "dmm_use"           # beside the host in the lobby: the part they are using now
const MOST := 4                      # parts of one mod

var line                             # lobby_line.gd, null in a process without a lobby
var _consent                         # consent.gd, which may know on whose PC a match runs
var _tell: Callable
var _wanted := {}                    # "<mod>/<part>" -> true
var _lobby := 0
var _told := {}
var _using := ""
var _marked := false


func setup(api, the_line, the_consent = null) -> void:
	line = the_line
	_consent = the_consent
	_tell = api.emit
	api.on(ASKS, _heard)
	api.on(USES, _heard_use)


# Any mod can send this, so nothing in it is taken for granted.
func _heard(wish) -> void:
	if not wish is Dictionary or not wish.get("mod") is String or not wish.get("part") is String:
		return
	_look_at_lobby()
	var id := key(wish.mod, wish.part)
	if wish.get("on") == true:
		_wanted[id] = true
	else:
		_wanted.erase(id)
	_told.erase(id)                  # whoever asks gets an answer, also if nothing is new


func _heard_use(use) -> void:
	if not use is Dictionary or not use.get("mod") is String or not use.get("part") is String:
		return
	var id := key(use.mod, use.part)
	if use.get("on") == true:
		_using = id
	elif _using == id:
		_using = ""


## On the host's PC: tells the others what is in use. On the others: what the host is using, "" for nothing.
func in_use(good: bool, on: Dictionary) -> String:
	if line == null or line.lobby() == 0:
		_marked = false
		return ""
	if runs_here():
		var use := _using if good and on.has(_using) else ""
		if use != "" or _marked:
			line.set_mark(USE_MARK, use)
			_marked = use != ""
		return ""
	return line.mark_of(_host(), USE_MARK) if good else ""


static func key(mod: String, part: String) -> String:
	return mod + "/" + part


## The mod that hears the answer about this entry.
static func owner_of(id: String) -> String:
	return id.get_slice("/", 0)


## `mods` as they are, with the parts that are asked about now. What is wanted counts for one lobby.
## During a match nothing changes, because nobody could be asked.
func with(mods: Dictionary, before: Dictionary) -> Dictionary:
	var out := mods.duplicate()
	_look_at_lobby()
	if _lobby == 0:
		return out
	var open: bool = line.phase() == "open"
	for mod in mods:
		for part in _parts(mods[mod]):
			var id := key(mod, part)
			if before.has(id) if not open else _wanted.has(id) and runs_here():
				var about: Dictionary = mods[mod]["parts"][part]
				out[id] = {"name": "%s (%s)" % [about.get("name", part), mods[mod].get("name", mod)], "version": mods[mod].get("version", ""), "print": mods[mod].get("print", ""),
					"kind": about.get("kind", ""), "hint": "", "asks": 1, "reached": mods[mod].get("reached") != false, "page": mods[mod].get("page", 0)}
	return out


func _look_at_lobby() -> void:
	var now: int = line.lobby() if line != null else 0
	if now != _lobby:
		_lobby = now
		_wanted = {}


## Whether the match of this lobby runs on this PC, as far as we know: the next one, or the one under way.
func runs_here() -> bool:
	return _host() != 0 and _host() == line.me()


# Where players can choose whose PC runs it, that can change for the next match while one is under way.
func _host() -> int:
	var known = _consent.runs_on() if _consent != null and _consent.has_method("runs_on") else null
	if known is Dictionary:
		return int(known.id)
	var way := "next_host" if line.phase() == "open" else "host"
	return line.call(way) if line.has_method(way) else line.owner()


## After every look at the lobby or match. `on` and `off` are what the match decided, `why` the reason.
func tell(mods: Dictionary, asked: Dictionary, consent, state: String, on: Dictionary, off: Dictionary, why: String) -> void:
	for mod in mods:
		for part in _parts(mods[mod]):
			var id := key(mod, part)
			var said := {"mod": mod, "part": part, "state": "none", "why": "", "yes": 0, "all": 0}
			if line == null or line.lobby() == 0:
				said.why = "Players can only be asked in a normal lobby."
			elif state in ["good", "bad"]:
				said.state = "on" if on.has(id) else "off"
				said.why = "" if on.has(id) else str(off.get(id, why if state == "bad" else "Nobody was asked about it before this match."))
			elif not runs_here():
				said.why = "The match runs on another player's PC."
			elif asked.has(id):
				var people: Array = consent.people()
				said.all = people.size()
				said.yes = people.filter(func(p): return p.said == true).size()
				said.state = {"yes": "yes", "no": "no"}.get(consent.state(), "wait")
				said.why = "You are alone in this lobby." if people.size() < 2 else ""
			if _told.get(id) != said:
				_told[id] = said
				_tell.call(TELLS, said.duplicate())


static func _parts(mod: Dictionary) -> Array:
	return mod.parts.keys().slice(0, MOST) if mod.get("parts") is Dictionary else []
