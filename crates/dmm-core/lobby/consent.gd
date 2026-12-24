extends RefCounted
# dmm-lobby-mods-not-for-release
#
# "May these mods be on in this lobby's matches?" Who has to answer, what they answered, and whether it still
# counts. It knows neither Steam nor the game nor a window: `line` (lobby_line.gd) reads and writes
# the short texts that each player has in the lobby. Strangers write those, so all of them are
# checked here. Someone with a changed copy of this can lie: it helps honest people agree.

signal changed                       # anything here may be different now
signal keep(answers: Dictionary)      # what `take_up` wants back if the game goes and comes back. {}: nothing
signal asks_in_chat(code: String)    # on the asker: another question for people without the companion

const RULES := "2"
const HAS := "dmm"                   # whoever has this gets the pop-up
const MODS := "dmm_mods"
const SAID := "dmm_said"
const CHAT := "dmm_chat"
const HOST := "dmm_host"
const BACK := "dmm_back"              # "1" from whoever restarts the game and means to come back
const LOADER := "dmm_se"
const SET := "dmm_set"                # fingerprints of settings, never the settings
const ACCENTS := [[0x300, 0x36f], [0x483, 0x489], [0x591, 0x5bd], [0x610, 0x61a], [0x64b, 0x65f], [0xe34, 0xe3a], [0xe47, 0xe4e],
		[0x1ab0, 0x1aff], [0x1dc0, 0x1dff], [0x20d0, 0x20ff], [0xfe20, 0xfe2f]]
const KINDS := ["visual", "host", "everyone", "never", "reload", ""]

const LATE := 6.0                    # seconds after which somebody without the mark has no companion
const LATE_AGAIN := 20.0             # the same for whoever restarts, whose mods may still be loading
const CALM := 1.0                    # so long nothing may change before anybody is asked
const EVERY := 0.25
const MOST_BYTES := 3500             # Steam takes 8,192 for one player, and others need some of it
const MOST_MODS := 200
const MOST_KNOWN := 200
const MOST_SET := 100
const MOST_ANSWERS := 50
const NO_DOUBT := 60.0               # so long a no that the asker hasn't passed on yet counts on this PC
const JUST_NOW := 10.0               # a no this fresh may not have reached the asker before they left
const LOST := 30.0                    # so long the answers are kept while Steam has lost the lobby
const FILLING := 5.0                  # after somebody came in, others may be right behind them
const FILLING_MOST := 15.0
const MOST_KEPT := 10
const KEPT_FOR := 3.0                 # it takes a moment until a lobby is known after coming in
const ONE_BY_ONE := 4.0               # the same after somebody turned on a mod: they may turn on another
const AWAY := 300.0                   # so long the others are told that somebody is restarting

var line                             # lobby_line.gd
var off_here := {}                   # id -> print of the mods that are only switched off under F9 on this PC
var loader := ""                     # version of DefiladeSE on this PC, "" if unknown
var settings := {}                   # id -> 6 letters that change with a mod's settings on this PC. See `asking.gd`
var question := ""                   # code of what is asked now, "" if there is nothing to ask

var _mods := []                      # this PC's, those that fit into `_packed`
var _packed := "[]"                  # what the others get to read
var _lobby := 0
var _now := 0.0
var _next := 0.0
var _people := {}                    # id -> {name, since, has, raw, mods: Array or null}
var _away := {}                      # id -> {name, until} of those who left with BACK
var _leaving := false
var _asker := 0
var _host := 0                       # on whose PC the next match runs, as the lobby is set now
var _running := false
var _known := {}                     # code -> {mods: {key: id}}
var _names := {}                     # id -> name of every mod that was ever in a question here
var _mine := []                      # [{said: bool, code, asked, listed}], the newest last. See `_remember`
var _chat := {}                      # on the asker: id -> the same for somebody in chat
var _listed := {}                    # key -> since when a mod is in the list that the pop-up shows
var _worked_out := {}                # what `rows` and the like found, until people or mods change
var _last_look := []
var _filling_since := 0.0
var _came := 0.0                     # when somebody last came in
var _lost_since := -1.0              # since when Steam has lost the lobby, -1 while it hasn't
var _calm_since := 0.0
var _changing_since := 0.0           # when mods first changed after this player's last answer
var _unknown_since := -1.0           # since when somebody or other has been unknown, -1 for nobody
var _seen := ""                      # what the last `changed` was about
var _told_chat := ""
var _from_chat := {}                 # id -> {said: bool, code}: what the asker last wrote about people in chat
var _kept := {}                      # what this player answered before the game went, see `take_up`
var _handed := ""                    # what another asker wrote last about the answers from chat
var _asked_there := {}               # id -> the question they were asked in chat
var _doubt := {}                     # id -> [when, what the asker had passed on then], see `overheard_no`
var _nos := {}                       # id -> when somebody in chat said no while another player was the asker


# --- What others use ---------------------------------------------------------------------------

## [{id, name, version, print, kind, asks, page, hint}] of the mods that are on here, in load order.
func set_mods(list: Array) -> void:
	_mods = []
	var ids := {}
	for m in list:
		var kind := str(m.get("kind", ""))
		var mod := {"id": str(m.id), "name": plain(m.get("name", ""), 60), "version": plain(m.get("version", ""), 24), "print": str(m.get("print", "")).left(12),
			"kind": kind if kind in KINDS else "", "asks": clampi(int(m.get("asks", 2)), 0, 3), "page": maxi(int(m.get("page", 0)), 0), "hint": _hint(m.get("hint", ""))}
		if m.get("clashes") is Array:
			mod.clashes = m.clashes  # for `other_order`. The others aren't told
		if ids.has(mod.id):
			continue
		ids[mod.id] = true
		_mods.append(mod)
	# Players see the same list everywhere, so this PC goes by what fits as well.
	_packed = pack(_mods)
	var shown := {}
	for m in unpack(_packed) if _packed != "!" else []:
		shown[m.id] = true
	_mods = _mods.filter(func(m): return _packed == "!" or shown.has(m.id))
	_next = 0.0


## Every frame. `now`: seconds that only go up.
func tick(now: float) -> void:
	_now = now
	if line == null or (now < _next and line.lobby() == _lobby):
		return                       # an invitation can lead right into another lobby
	_next = now + EVERY
	look()


## "none": nothing to ask, "wait", "yes": everybody agreed, "no": somebody didn't.
func state() -> String:
	if question == "":
		return "none"
	var all := true
	for id in _people:
		var said = answer_of(id)
		if said == false:
			return "no"
		all = all and said == true
	return "yes" if all else "wait"


func mine() -> Variant:
	return answer_of(line.me()) if _lobby != 0 else null


## The mods that are on here, as they were given.
func my_mods() -> Array:
	return _mods.duplicate()


## Everybody else, for the decision. `agree` is null as long as they said nothing that counts.
func others() -> Array:
	var out := []
	for id in _people:
		if id != line.me():
			var theirs = _people[id].mods
			var mods = null
			if theirs != null and _people[id].has:
				mods = {}
				for m in theirs:
					mods[m.id] = m
			out.append({"number": id, "name": _people[id].name, "agree": answer_of(id), "mods": mods, "more": _more(id)})
	return out


## The answer of this PC's player to the question `code`, the one they were looking at. False if
## that is no longer what is asked.
func answer(yes: bool, code: String) -> bool:
	look()
	if question == "" or not _covers(code):
		if not yes and not _mine.is_empty():
			# The mods changed at that very moment. Whoever says no doesn't want their old yes to count.
			_mine = []
			look()
		return false
	# What was in the list for a moment counts too, so that nobody is asked again once everybody has it.
	var seen := {}
	for m in all_mods():
		if _waits(m) and _now - _listed.get(_key(m), _now) >= CALM:
			seen[_key(m)] = m.id
	_remember(_mine, yes, code, seen)
	_keep()
	look()
	return true


## This player's answers from before, as `keep` gave them away. If the game crashed in a match and they
## come back while one runs, they are still what this player said. In an open lobby they are asked.
func take_up(before: Dictionary) -> void:
	if ["lobby", "me"].all(func(k): return before.get(k) is String) and before.get("answers") is Array and before.answers.all(_is_answer):
		_kept = before.duplicate(true)


## Whether an answer decides anything about this mod. One that every PC needs can't be on while
## somebody plays without the companion.
func depends(m: Dictionary) -> bool:
	return _waits(m) and (m.kind in ["visual", "host"] or not somebody_without())


## Whether the others are told that this mod is on here. One that isn't can't be agreed on.
func shows(id: String) -> bool:
	return _mods.any(func(m): return m.id == id)


## Whether this row can't be on yet, although everybody could agree to it: somebody lacks it or has
## other files.
func lacks(row: Dictionary) -> bool:
	return depends(row) and row.kind in ["everyone", ""] and (row.versions.size() > 1 or not lacking(row).is_empty())


## Who is known not to have it at all.
func lacking(row: Dictionary) -> Array:
	return _people.keys().filter(func(id): return _people[id].mods != null and not row.versions.any(func(v): return id in v.who))


## The same, or the PC that runs the match lacks what runs there.
func is_stuck(row: Dictionary) -> bool:
	if row.kind == "host":
		return depends(row) and _people.has(_host) and _people[_host].mods != null and not row.versions.any(func(v): return _host in v.who)
	return lacks(row)


func somebody_without() -> bool:
	return _once("without", func(): return _people.keys().any(func(id): return _way(id) == "chat"))


## Whether an answer to that older question would still count now.
func still(code: String) -> bool:
	return _covers(code)


## Whether the pop-up should ask this player now.
func asks_me() -> bool:
	return question != "" and line.phase() == "open" and _people.has(line.owner()) and not _waits_for_unknown() and (mine() == null or no_was_for_more()) and is_calm() and can_agree()


## Whether this player said no when there were more mods than now. That no still counts, but it may
## have been about the one that is gone, so they get to see the question once more.
func no_was_for_more() -> bool:
	var last = _newest(_mine)
	return last != null and not last.said and last.asked.values().any(_is_gone)


func _is_gone(id: String) -> bool:
	return not rows().any(func(r): return r.id == id)


## What is new since the question `code`, or since this player's last answer: {mods: [names],
## changed: [names], gone: [names]}. `changed`: other files or another label. Empty if that
## question isn't known.
func news(code := "") -> Dictionary:
	var then := {}
	if question == "":
		return {}
	if code != "":
		if not _known.has(code):
			return {}
		then = _known[code].mods
	else:
		if _mine.is_empty():
			return {}
		then = _mine[-1].asked.merged(_mine[-1].listed)
	var out := {"mods": [], "changed": [], "gone": []}
	var now: Dictionary = _known[question].mods
	for key in now:
		var list: Array = out.changed if now[key] in then.values() else out.mods
		if not then.has(key) and not _names[now[key]] in list:
			list.append(_names[now[key]])
	for key in then:
		if _is_gone(then[key]) and not _names[then[key]] in out.gone:
			out.gone.append(_names[then[key]])
	return out


func is_calm() -> bool:
	return _now - _calm_since >= CALM


## Whether this player had answered already, and more people may be about to come in, or somebody is
## turning on one mod after the other. Then one question after the last of them is better than one for each.
func still_filling() -> bool:
	return not _mine.is_empty() and (_now - _came < FILLING and _now - _filling_since < FILLING_MOST
			or _now - _calm_since < ONE_BY_ONE and _now - _changing_since < FILLING_MOST)


func has_answered() -> bool:
	return not _mine.is_empty()


## What others have that is needed on every PC, as far as anybody knows, and that isn't here with
## the same files. The lobby's owner comes first. Not what can't be on in this lobby anyway.
func missing() -> Array:
	return _once("missing", _find_missing)


func _find_missing() -> Array:
	var here := {}
	for m in _mods:
		here[m.id] = m.print
	var out := {}
	for id in _owner_first():
		for m in _people[id].mods if _people[id].mods != null else []:
			# What runs at the host is only missing if this PC runs the match.
			var needed: bool = m.kind in ["everyone", ""] or m.kind == "host" and _host == line.me() and not here.has(m.id)
			if id != line.me() and needed and (m.asks == 0 or depends(m)) and here.get(m.id) != m.print and not out.has(m.id):
				out[m.id] = m
	return out.values().filter(func(m): return not _somebody_has_ours(m.id, here.get(m.id, "")))


## For the pop-up: [{id, name, kind, asks, versions: [{version, who: [ids]}], here}], one for each mod.
func rows() -> Array:
	return _once("rows", _find_rows)


func _find_rows() -> Array:
	var out := {}
	for id in _owner_first():
		for m in _people[id].mods if _people[id].mods != null else []:
			if not out.has(m.id):
				out[m.id] = {"id": m.id, "name": m.name if m.name != "" else m.id, "kind": m.kind, "asks": m.asks, "hint": m.hint, "versions": [], "here": false}
			var row: Dictionary = out[m.id]
			# Two people who say different things about one mod: the more careful one counts.
			if m.kind != row.kind:
				row.kind = more_careful(m.kind, row.kind)
			if row.name == row.id and m.name != "":
				row.name = m.name        # left out where a list was long
			if m.hint != row.hint:
				row.hint = ""
			row.here = row.here or id == line.me()
			var same: Array = row.versions.filter(func(v): return v.print == m.print)
			if same.is_empty():
				row.versions.append({"version": m.version, "print": m.print, "who": [id], "asks": m.asks})
			else:
				same[0].who.append(id)
				# Another version of the manager can see more in the same files.
				same[0].asks = maxi(same[0].asks, m.asks)
	for row in out.values():
		row.asks = row.versions[0].asks
		if row.versions.any(func(v): return v.asks != row.asks):
			row.asks = 2
	return out.values()


## Two people say different things about one mod. "reload" is one that has to be loaded again first,
## because its files changed.
static func more_careful(a: String, b: String) -> String:
	for kind in ["never", "reload"]:
		if kind in [a, b]:
			return kind
	return a if a == b else ""


## Mods that change the same thing, where the one that loads last wins, and that load the other way round
## at somebody else: [{who: id, mods: [id, id]}]. Players are compared with the PC that runs the match, so
## everybody else only hears about those two. Only mods that run on every PC, with the same files.
func other_order() -> Array:
	return _once("order", _find_other_order)


func _find_other_order() -> Array:
	var out := []
	var here := {}
	for n in _mods.size():
		if _mods[n].kind in ["", "everyone"]:
			here[_mods[n].id] = n
	for id in _people if line.me() == _host else [_host]:
		if id == line.me() or not _people.has(id) or _people[id].mods == null:
			continue
		var there := {}
		var theirs: Array = _people[id].mods
		for n in theirs.size():
			var m: Dictionary = theirs[n]
			if here.has(m.id) and m.kind in ["", "everyone"] and m.print == _mods[here[m.id]].print:
				there[m.id] = n
		for a in there:
			for b in _mods[here[a]].get("clashes", []):
				if there.has(b) and here[a] < here[b] and there[a] > there[b]:
					out.append({"who": id, "mods": [a, b]})
	return out


## Whoever has an older DefiladeSE than somebody else here: the newest version, or "". Mods can use
## what only the newer one has. Then the same files do less here, and the game says nothing about it.
func newer_loader() -> String:
	return _once("loader", _find_newer_loader)


func _find_newer_loader() -> String:
	var mine_is := _version(loader)
	var best := mine_is
	for id in _people:
		if _people[id].loader > best:
			best = _people[id].loader
	return ".".join(best) if not mine_is.is_empty() and best != mine_is else ""


## Who has other settings of this mod than this PC, as numbers. Only for a mod that runs on every PC with
## the same files. Which settings those are can't be told, because only fingerprints are passed on.
func other_settings(row: Dictionary) -> Array:
	return _once("settings", _find_other_settings).get(row.id, [])


func _find_other_settings() -> Dictionary:
	var out := {}
	if not _people.has(line.me()):
		return out
	var here := _unpack_settings(_people[line.me()].set)
	for m in _mods:
		if not here.has(m.print.left(6)):
			continue
		for id in _people:
			var there := _unpack_settings(_people[id].set)
			if id != line.me() and there.get(m.print.left(6), here[m.print.left(6)]) != here[m.print.left(6)] \
					and _people[id].mods != null and _people[id].mods.any(func(t): return t.id == m.id and t.print == m.print):
				out.get_or_add(m.id, []).append(id)
	return out


# 12 letters for each mod: the beginning of its `print`, and those of its settings.
func _pack_settings() -> String:
	var out := ""
	for m in _mods:
		var one := str(settings.get(m.id, ""))
		if m.kind in ["everyone", ""] and m.asks in [1, 2] and one.length() == 6 and m.print.length() == 12 and out.length() < 12 * MOST_SET:
			out += m.print.left(6) + one
	return out


static func _unpack_settings(text: String) -> Dictionary:
	var out := {}
	for at in range(0, text.length() - 11, 12):
		out[text.substr(at, 6)] = text.substr(at + 6, 6)
	return out


# "1.3.0" as [1, 3, 0], and [] for anything that isn't a version like that.
static func _version(text: String) -> Array:
	var parts := text.split(".")
	if parts.size() != 3 or text.length() > 12 or not Array(parts).all(func(p): return p.is_valid_int() and not p[0] in "+-"):
		return []
	return Array(parts).map(func(p): return int(p))


## For the pop-up: [{id, name, me, way, said}]. `way`: "popup", "chat", "unknown" (just came in),
## "unreadable", and then `why`: "many" mods, an "older" or "newer" version of these rules, or "broken".
func people() -> Array:
	var out := []
	for id in _owner_first():
		out.append({"id": id, "name": _people[id].name, "me": id == line.me(), "way": _way(id), "said": answer_of(id), "more": _more(id), "why": _why_unreadable(id)})
	return out


## Whether that mod is on this PC with the same files as somebody's in the lobby, only switched off.
func is_off_here(row: Dictionary) -> bool:
	return not row.here and off_here.has(row.id) and row.versions.any(func(v): return v.print == off_here[row.id])


## On whose PC the next match runs, as the lobby is set now: {id, name, me, can}. `can` is false if
## that player has no companion: then nobody's mods come on, whatever everybody said. Null if unknown.
func runs_on() -> Variant:
	if not _people.has(_host):
		return null
	return {"id": _host, "name": _people[_host].name, "me": _host == line.me(), "can": not _host_cannot()}


## Whether nobody is asked only because the match runs on the PC of somebody without the companion.
## Nothing can be on then, whatever people say, so they aren't bothered with it, in chat either.
func kept_off() -> bool:
	return question == "" and _host_cannot() and not _once("asked", _find_asked).is_empty()


func _host_cannot() -> bool:
	return _people.has(_host) and _way(_host) == "chat"


func can_choose_host() -> bool:
	return _lobby != 0 and line.can_choose()


## Whether this player opened the lobby, presses START and can change where the match runs.
func i_lead() -> bool:
	return _lobby != 0 and line.owner() == line.me()


## Who does.
func leader() -> String:
	return _people[line.owner()].name if _people.has(line.owner()) else ""


## [{id, name}] of those who are restarting the game to come back with other mods.
func away() -> Array:
	return _away.keys().map(func(id): return {"id": id, "name": _away[id].name})


## This player's game is about to close for that. The others need a moment to hear of it.
func going_to_restart() -> void:
	_leaving = true
	look()


# --- For the chat -------------------------------------------------------------------------------

## Also while Steam has lost it for a moment.
func is_in_lobby() -> bool:
	return _lobby != 0


func i_am_asker() -> bool:
	return _lobby != 0 and _asker == line.me()


func asker() -> int:
	return _asker


## Whom the asker has to ask in chat.
func chat_people() -> Array:
	return people().filter(func(p): return p.way == "chat").map(func(p): return {"id": p.id, "name": p.name})


## All mods in the question, each once for each version.
func all_mods() -> Array:
	return _once("all", _find_all)


func _find_all() -> Array:
	var out := {}
	for id in _owner_first():
		for m in _people[id].mods if _people[id].mods != null else []:
			out[_key(m)] = m
	return out.values()


## `said`: "yes", "no", or "" to take it back. `code`: the question it was an answer to.
func heard_in_chat(id: int, said: String, code: String) -> void:
	if said == "":
		_chat.erase(id)
	elif said in ["yes", "no"] and _known.has(code) and _people.has(id):
		_remember(_chat.get_or_add(id, []), said == "yes", code, {})
	look()


## They have the question in front of them, so the next asker needn't write it again.
func asked_in_chat(ids: Array, code: String) -> void:
	for id in ids:
		_asked_there[id] = code
	look()


## The question that somebody in chat was asked, if an answer to it would still count, or "".
func was_asked(id: int) -> String:
	var code: String = _asked_there.get(id, "")
	return code if code != "" and _covers(code) else ""


## On everybody but the asker: a clear no in chat, in case the asker leaves before passing it on.
func overheard_no(id: int) -> void:
	_nos[id] = _now
	_doubt[id] = [_now, line.mark_of(_asker, CHAT) if _asker != 0 else ""]


# Whether somebody said no after the asker had last passed anything on. Their game may stand still.
func _doubts(id: int, passed_on: String) -> bool:
	# Whoever has only just come in may hear the no before they see what was passed on.
	if _doubt.has(id) and _doubt[id][1] == "" and _now - _doubt[id][0] < JUST_NOW:
		_doubt[id][1] = passed_on
	return _doubt.has(id) and _doubt[id][1] == passed_on and _now - _doubt[id][0] < NO_DOUBT


# The asker has left or isn't it any more. What they passed on until then was said about the same
# question, so nobody has to say it twice.
func _take_over() -> void:
	var code := _handed.get_slice(";", 0)
	var list := _handed.get_slice(";", 1).split(",") if _handed.length() <= 2000 and ";" in _handed else PackedStringArray()
	var handed := _handed
	_handed = ""
	if not _known.has(code):
		return
	for id in _people:
		if _way(id) != "chat":
			continue
		if "%d=n" % id in list or _now - _nos.get(id, -JUST_NOW) < JUST_NOW or _doubts(id, handed):
			_remember(_chat.get_or_add(id, []), false, code, {})
		elif "%d=y" % id in list:
			_remember(_chat.get_or_add(id, []), true, code, {})
		if ["y", "n", "a"].any(func(what: String) -> bool: return "%d=%s" % [id, what] in list):
			_asked_there[id] = code


# --- Looking at the lobby -----------------------------------------------------------------------

func look() -> void:
	var lobby: int = line.lobby()
	if lobby == 0 and _lobby != 0 and line.number() == _lobby:
		_lost_since = _now if _lost_since < 0.0 else _lost_since
		if _now - _lost_since < LOST:
			question = ""            # nothing is agreed meanwhile
			_tell()
			return
	if _lost_since >= 0.0:
		# Somebody may have taken something back meanwhile. So only what they say now counts.
		for id in _people:
			_people[id].erase("said")
		for id in _nos:
			_nos[id] += _now - _lost_since
	_lost_since = -1.0
	if lobby != _lobby:
		_forget(lobby)
	if lobby == 0:
		_tell()
		return
	line.set_mark(HAS, RULES)
	line.set_mark(MODS, _packed)
	line.set_mark(BACK, "1" if _leaving else "")
	line.set_mark(LOADER, loader)
	line.set_mark(SET, _pack_settings())
	_look_at_people()
	# In a match it is settled, whatever would be chosen for the next one.
	_host = _next_host() if line.phase() == "open" else line.host()
	_notice_changes()
	_find_asker()
	_look_at_kept()
	if _asker != line.me():
		_chat = {}                   # whoever asks now hears the answers, also when somebody changes their mind
		_asked_there = {}
		_handed = line.mark_of(_asker, CHAT) if _asker != 0 else ""
	elif _handed != "":
		_take_over()
	_find_question()
	_look_at_chat()
	_write()
	_tell()


func _forget(lobby: int) -> void:
	if _lobby != 0:
		_kept = {}
		keep.emit({})
	_lobby = lobby
	question = ""
	_people = {}
	_away = {}
	_worked_out = {}
	_last_look = []
	_asker = 0
	_known = {}
	_listed = {}
	_mine = []
	_chat = {}
	_from_chat = {}
	_names = {}
	_handed = ""
	_asked_there = {}
	_nos = {}
	_doubt = {}
	_calm_since = _now
	_unknown_since = -1.0
	_filling_since = _now
	_came = _now


func _look_at_people() -> void:
	var there := {}
	for p in line.people():
		var id := int(p.id)
		there[id] = true
		if not _people.has(id):
			_people[id] = {"since": _now, "has": false, "raw": null, "mods": null, "loader": [], "set": ""}
			if _now - _came >= FILLING:
				_filling_since = _now
			_came = _now
		var one: Dictionary = _people[id]
		one.name = plain(p.name, 32)
		# Steam can be late with a name, and anybody can call themselves what we call this player.
		if one.name == "" or one.name.to_lower() == "you":
			one.name = "\"%s\"" % one.name if one.name != "" else "A player"
		if id == line.me():
			one.has = true
			one.raw = _packed
			one.mods = _mods if _packed != "!" else null
			one.loader = _version(loader)
			one.set = _pack_settings()
			continue
		var mark: String = line.mark_of(id, HAS)
		if mark == "" and one.has:
			one.since = _now         # their mods are being reloaded, so it's too early to ask them in chat
		one.has = mark == RULES
		one.back = line.mark_of(id, BACK) == "1"
		one.other = mark != "" and mark != RULES
		var raw: String = line.mark_of(id, MODS) if one.has else ""
		one.loader = _version(line.mark_of(id, LOADER)) if one.has else []
		one.set = line.mark_of(id, SET).left(12 * MOST_SET) if one.has else ""
		if raw != one.raw:
			one.raw = raw
			one.mods = unpack(raw)
	for id in _people.keys():
		if not there.has(id):
			if _people[id].get("back", false):
				_away[id] = {"name": _people[id].name, "until": _now + AWAY}
			_people.erase(id)
			_chat.erase(id)
			_from_chat.erase(id)
			_nos.erase(id)
			_doubt.erase(id)
	for id in _away.keys():
		if there.has(id):
			_people[id].had = true   # the companion, before they restarted
		if there.has(id) or _now > _away[id].until:
			_away.erase(id)
	for id in _people:
		_people[id].way = _find_way(id)
	if not _people.keys().any(func(id): return _way(id) == "unknown"):
		_unknown_since = -1.0
	elif _unknown_since < 0.0:
		_unknown_since = _now


# With 20 people and their mods, working all of it out takes some milliseconds. That would be felt
# in a match if it was done in every look.
func _notice_changes() -> void:
	var now := [line.owner(), _host, _away.keys(), _people.keys().map(func(id): return [id, _people[id].name, _people[id].way, _people[id].raw, _people[id].loader, _people[id].set])]
	if now != _last_look:
		_last_look = now
		_worked_out = {}


func _once(what: String, find: Callable) -> Variant:
	if not _worked_out.has(what):
		_worked_out[what] = find.call()
	return _worked_out[what]


# One player writes in chat. Everybody finds the same one without a word.
func _find_asker() -> void:
	var with := _people.keys().filter(func(id): return _people[id].has)
	with.sort()
	_asker = line.owner() if line.owner() in with else (with[0] if not with.is_empty() else 0)
	var running: bool = line.phase() in ["ready", "playing"]
	if running != _running:
		_running = running
		_keep()


func _keep() -> void:
	if not _kept.is_empty():
		return                       # not over what may still be needed
	keep.emit({"lobby": str(_lobby), "me": str(line.me()), "running": _running, "answers": _mine.slice(-MOST_KEPT).duplicate(true)})


func _look_at_kept() -> void:
	if _kept.is_empty():
		return
	var counts: bool = _kept.lobby == str(_lobby) and _kept.me == str(line.me()) and _kept.get("running") == true and _running
	if counts and _mine.is_empty():
		for a in _kept.answers:
			_mine.append({"said": a.said, "code": a.code, "asked": a.asked, "listed": a.listed})
			for id in a.asked.values() + a.listed.values():
				_names.get_or_add(id, id)
		_kept = {}
		_keep()
	elif not _mine.is_empty() or (not _running and _people.has(line.me()) and _now - _people[line.me()].since > KEPT_FOR):
		_kept = {}                   # that match is over, or they have answered anew
		_keep()


# Whether an answer can ever turn it on. A new one of the others is no reason to ask again.
static func _waits(m: Dictionary) -> bool:
	return m.asks in [1, 2] and not m.kind in ["never", "reload"]


# Which mods the question is about: those that would be on if everybody said yes. One that every PC
# needs is only among them if the owner has it, because nothing else brings it to everybody. So the
# others aren't asked again because of what a newcomer happens to have.
func _find_asked() -> Dictionary:
	var out := {}
	var kinds := {}
	for r in rows():
		if depends(r):
			kinds[r.id] = r.kind
	# For a moment it may not be known who the owner is. Then it could be anybody.
	var owned: bool = _people.has(line.owner())
	for id in _people:
		for m in _people[id].mods if _people[id].mods != null else []:
			if _waits(m) and kinds.has(m.id) and (kinds[m.id] in ["visual", "host"] or not owned or id == line.owner()):
				out[_key(m)] = m.id
	return out


func _find_keys() -> Dictionary:
	var out := {}
	for m in all_mods():
		out[_key(m)] = m
	return out


func _find_question() -> void:
	var was := question
	question = ""
	var now := {}
	var all: Dictionary = _once("keys", _find_keys)
	for key in all:
		now[key] = _listed.get(key, _now)
		_names[all[key].id] = all[key].name if all[key].name != "" else all[key].id
	_listed = now
	var ids: Dictionary = _once("asked", _find_asked)
	if _people.size() >= 2 and not ids.is_empty() and not _host_cannot():
		var mods := ids.keys()
		mods.sort()
		question = JSON.stringify([str(_lobby), mods]).sha256_text().left(12)
		if not _known.has(question) and _known.size() >= MOST_KNOWN:
			_known.erase(_known.keys()[0])
		_known[question] = {"mods": ids}
	if question != was:
		if _now - _calm_since >= ONE_BY_ONE:
			_changing_since = _now
		_calm_since = _now


# An answer to a larger question holds for a smaller one: a mod was turned off, or whoever had it left.
# Who is in the lobby doesn't matter (the user's choice, December 2026): everybody who is has to
# agree to these mods anyway, and nobody is asked again just because somebody else came in.
func _covers(code: String) -> bool:
	if question == "" or not _known.has(code):
		return false
	if code == question:
		return true
	var then: Dictionary = _known[code]
	var now: Dictionary = _known[question]
	return then.mods.has_all(now.mods.keys())


func _is_enough(answer: Dictionary) -> bool:
	return question != "" and _known[question].mods.keys().all(func(k): return answer.asked.has(k) or answer.listed.has(k))


# The newest answer that covers what is asked now, or null. The older ones are kept, because a yes
# to exactly these mods still is one when a mod was turned off and on again, or when somebody who has
# one has left and come back.
func _newest(answers: Array) -> Variant:
	for n in range(answers.size() - 1, -1, -1):
		if _is_enough(answers[n]):
			return answers[n]
	return null


func _said(answers: Array) -> Variant:
	var last = _newest(answers)
	return last.said if last != null else null


# A no takes back every yes before it. `asked`: what the question was about, `listed`: what the
# pop-up showed beside that. Both keep on counting, whatever is asked meanwhile.
func _remember(answers: Array, yes: bool, code: String, listed: Dictionary) -> void:
	answers.assign(answers.filter(func(a): return a.code != code and (yes or not a.said)).slice(1 - MOST_ANSWERS))
	answers.append({"said": yes, "code": code, "asked": _known[code].mods, "listed": listed})


## true, false, or null if there is no answer that counts.
func answer_of(id: int) -> Variant:
	if not _people.has(id) or question == "":
		return null
	if id == line.me():
		return _said(_mine)
	match _way(id):
		"popup":
			return _read_answer(id, line.mark_of(id, SAID))
		"chat":
			if _asker == line.me():
				return _said(_chat.get(id, []))
			var theirs: Dictionary = _from_chat.get(id, {})
			if not theirs.is_empty():
				# The asker's game may stand still while it loads. What others have heard counts until then.
				if theirs.said and _doubts(id, line.mark_of(_asker, CHAT)):
					return false
				return _heard(id, theirs.said, theirs.code)
			_people[id].erase("said")
	return null


# In the open lobby the asker's word is all there is, and the next one asks again. During a match
# nobody can be asked or take anything back, so if the asker's game goes, what they wrote still holds.
func _look_at_chat() -> void:
	var running: bool = line.phase() in ["ready", "playing"]
	if _asker == line.me():
		if running and _chat.is_empty():
			for id in _from_chat:
				if _people.has(id) and _known.has(_from_chat[id].code) and _way(id) == "chat":
					_remember(_chat.get_or_add(id, []), _from_chat[id].said, _from_chat[id].code, {})
		return
	var text: String = line.mark_of(_asker, CHAT) if _asker != 0 else ""
	if text != "" or not running:
		_from_chat = {}
	if text.length() > 2000 or not ";" in text:
		return
	for part in text.get_slice(";", 1).split(","):
		var id := part.get_slice("=", 0)
		if id.is_valid_int() and part.get_slice("=", 1) in ["y", "n"]:
			_from_chat[int(id)] = {"said": part.ends_with("=y"), "code": text.get_slice(";", 0)}


func _read_answer(id: int, text: String) -> Variant:
	if text.length() != 14 or not text.substr(0, 2) in ["y.", "n."]:
		_people[id].erase("said")
		return null
	return _heard(id, text[0] == "y", text.substr(2))


# Everybody puts their answer under the question they see, and not everybody sees a change in the same
# moment. So what somebody said before counts as well, as long as they go on saying the same without
# a break. Otherwise a mod that is turned off during a match would turn off everybody's for a moment.
func _heard(id: int, yes: bool, code: String) -> Variant:
	var said: Array = _people[id].get_or_add("said", [])
	if _known.has(code) and (said.is_empty() or said[-1].code != code or said[-1].said != yes):
		_remember(said, yes, code, {})
	return yes if _said(said) == yes else null


# Always under the newest code, so that people who never saw the older question can read it.
func _write() -> void:
	var mine_now = answer_of(line.me())
	if mine_now == null:
		# The answers are kept here: if whoever came in goes again, they hold again.
		line.set_mark(SAID, "")
	else:
		line.set_mark(SAID, ("y." if mine_now else "n.") + question)
	for id in _asked_there.keys():
		if not _people.has(id):
			_asked_there.erase(id)
	var parts := PackedStringArray()
	if _asker == line.me():
		var now := {}
		for p in people():
			if p.way == "chat" and p.said != null:
				parts.append("%d=%s" % [p.id, "y" if p.said else "n"])
				now[p.id] = {"said": p.said, "code": question}
			elif p.way == "chat" and _asked_there.get(p.id, "") == question and question != "":
				parts.append("%d=a" % p.id)
		_from_chat = now
	line.set_mark(CHAT, question + ";" + ",".join(parts) if not parts.is_empty() else "")


# The owner's game decides it at START, and after a START that failed it leaves out the PC that didn't
# answer. The other games don't hear of that.
func _next_host() -> int:
	var here: int = line.next_host()
	if line.owner() == line.me():
		line.set_mark(HOST, str(here))
		return here
	var said: String = line.mark_of(line.owner(), HOST)
	return int(said) if said.length() < 20 and said.is_valid_int() and _people.has(int(said)) else here


func _tell() -> void:
	var now := JSON.stringify([_lobby, question, _asker, _host, line.owner(), line.phase() if _lobby != 0 else "", _last_look, people()] if _lobby != 0 else [])
	if now != _seen:
		_seen = now
		changed.emit()
	var ask := question if i_am_asker() and line.phase() == "open" and can_agree() else ""
	if ask != "" and not _people.has(line.owner()):
		ask = _told_chat             # it's about to change once more
	if ask != _told_chat:
		_told_chat = ask
		asks_in_chat.emit(ask)


# --- Small things -------------------------------------------------------------------------------

func _way(id: int) -> String:
	return _people[id].way


func _find_way(id: int) -> String:
	var one: Dictionary = _people[id]
	if one.has:
		if one.mods != null:
			return "popup"
		return "unreadable" if id == line.me() or one.raw != "" else "unknown"
	if one.get("other", false):
		return "unreadable"
	return "chat" if _now - one.since >= (LATE_AGAIN if one.get("had", false) else LATE) or _from_chat.has(id) else "unknown"


# Not before it is known who has the companion and which mods they bring. But when one after the other
# comes in, those who are there don't wait for the last of them.
func _waits_for_unknown() -> bool:
	return _unknown_since >= 0.0 and _now - _unknown_since < FILLING_MOST


# How many mods are on there that the list had no room for. None of them waits for an answer.
func _more(id: int) -> int:
	return left_out(_people[id].raw) if _people[id].has and _people[id].mods != null else 0


func _why_unreadable(id: int) -> String:
	if _way(id) != "unreadable":
		return ""
	if _people[id].get("other", false):
		return "newer" if int(line.mark_of(id, HAS)) > int(RULES) else "older"
	return "many" if id == line.me() or _people[id].raw == "!" else "broken"


## As long as somebody's mods can't be read, nobody can say yes to them.
func can_agree() -> bool:
	return not _people.keys().any(func(id): return _way(id) == "unreadable")


func _owner_first() -> Array:
	var ids := _people.keys()
	ids.sort()
	if line.owner() in ids:
		ids.erase(line.owner())
		ids.push_front(line.owner())
	return ids


# Whether the owner runs the same files as we do. Then it is the others who have to catch up.
func _somebody_has_ours(id: String, print_here: String) -> bool:
	if print_here == "" or not _people.has(line.owner()):
		return false
	var theirs = _people[line.owner()].mods
	return theirs != null and theirs.any(func(m): return m.id == id and m.print == print_here)


static func _is_answer(a) -> bool:
	return a is Dictionary and a.get("said") is bool and a.get("code") is String and ["asked", "listed"].all(func(k):
		return a.get(k) is Dictionary and a[k].values().all(func(v): return v is String))


static func _key(m: Dictionary) -> String:
	return JSON.stringify([m.id, m.print, m.kind]).sha256_text().left(16)


## This PC's mods as the text for others. If it gets too long, names go first and then versions,
## each time from mods first that no answer changes. Then those mods go as well, the last ones first, and
## a number at the end says how many. "!" if what the answers are about doesn't fit.
static func pack(mods: Array) -> String:
	var good := mods.filter(can_show)
	for less in 5:
		var text := _packed_as(good, less, mods.size() - good.size())
		if good.size() <= MOST_MODS and text.to_utf8_buffer().size() <= MOST_BYTES:
			return text
	var counts := good.filter(_waits).size()
	# How many of the others fit: by halves, because a list can be very long.
	var fits := -1
	var too_many := good.size() - counts + 1
	while too_many - fits > 1:
		var middle := (fits + too_many) >> 1
		if middle < 0 or _packed_with(good, middle, mods.size()) != "!":
			fits = middle
		else:
			too_many = middle
	return _packed_with(good, fits, mods.size()) if fits >= 0 else "!"


static func _packed_with(good: Array, others: int, all: int) -> String:
	var left := [others]
	var some := good.filter(func(m):
		if _waits(m):
			return true
		left[0] -= 1
		return left[0] >= 0)
	var text := _packed_as(some, 4, all - some.size())
	return text if some.size() <= MOST_MODS and text.to_utf8_buffer().size() <= MOST_BYTES else "!"


static func _packed_as(mods: Array, less: int, left_out: int) -> String:
	var out := mods.map(func(m):
		var counts := _waits(m)
		return [m.id, m.name if less < (2 if counts else 1) else "", m.version if less < (4 if counts else 3) else "", m.print, m.kind, m.asks, m.page, m.hint])
	return JSON.stringify(out + [left_out] if left_out > 0 else out)


## Whether others can be told about this mod. An id can be anything, and one that would look like
## another one, or has no end, isn't shown. `main.gd` keeps such a mod off.
static func can_show(m: Dictionary) -> bool:
	return _is_good(m)


## A list from another player, or null if anything in it is wrong.
static func unpack(text: String) -> Variant:
	var json := JSON.new()
	if text.length() > 8192 or not text.begins_with("[") or json.parse(text) != OK or not json.data is Array or json.data.size() > MOST_MODS + 1:
		return null
	if not json.data.is_empty() and json.data.back() is float:
		json.data.pop_back()         # see `left_out`
	var out := []
	var ids := {}
	for x in json.data:
		if not x is Array or x.size() != 8 or not range(5).all(func(i): return x[i] is String) or not x[5] is float or not x[6] is float or not x[7] is String:
			return null
		var m := {"id": x[0], "name": plain(x[1], 60), "version": plain(x[2], 24), "print": x[3], "kind": x[4], "asks": int(clampf(x[5], 0, 3)), "page": int(clampf(x[6], 0, 1e7)), "hint": _hint(x[7])}
		if not _is_good(m) or ids.has(m.id):
			return null
		ids[m.id] = true
		out.append(m)
	return out


static func _is_good(m: Dictionary) -> bool:
	return m.id != "" and plain(m.id, 100) == m.id and m.print.length() == 12 and m.print.is_valid_hex_number() and m.kind in KINDS


## How many mods a list doesn't name, because it was too long or because of their ids.
static func left_out(text: String) -> int:
	var number := text.get_slice(",", text.get_slice_count(",") - 1).trim_prefix("[").trim_suffix("]")
	return clampi(int(number), 0, 9999) if text.ends_with("]") and number.is_valid_int() else 0


## One line without characters that are invisible or turn text around. It only ever goes into labels.
static func plain(text: Variant, most: int) -> String:
	var out := ""
	for c in str(text).left(most * 4):
		var u := c.unicode_at(0)
		if (u >= 0x2000 and u <= 0x200a) or u == 0x3000:
			out += " "               # wide and narrow spaces, or a name could look like nothing
		elif u in [0x115f, 0x1160, 0x17b4, 0x17b5, 0x180e, 0x2800, 0xffa0]:
			continue                 # letters that nobody can see
		elif u < 32 or (u >= 0x7f and u <= 0xa0) or u == 0xad or u == 0x61c or u == 0x3164 or (u >= 0x200b and u <= 0x200f) or (u >= 0x2028 and u <= 0x202e) \
				or (u >= 0x2060 and u <= 0x206f) or u == 0xfeff or (u >= 0xe0000 and u <= 0xe0fff):
			out += " " if u in [9, 10, 13, 0xa0] else ""
		elif _is_accent(u) and out.length() > 2 and _is_accent(out.unicode_at(out.length() - 1)) and _is_accent(out.unicode_at(out.length() - 2)):
			continue                 # piles of accents that would cover the lines above
		else:
			out += c
	return out.strip_edges().left(most)


# What the manager guesses about a mod that nobody has labelled. It is only shown, never counted.
static func _hint(text: Variant) -> String:
	return text if text is String and text in ["host", "everyone"] else ""


static func _is_accent(u: int) -> bool:
	return u >= 0x300 and ACCENTS.any(func(a): return u >= a[0] and u <= a[1])
