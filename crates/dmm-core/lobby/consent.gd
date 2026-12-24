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
const KINDS := ["visual", "host", "everyone", "never", ""]

const LATE := 6.0                    # seconds after which somebody without the mark has no companion
const CALM := 1.0                    # so long nothing may change before anybody is asked
const EVERY := 0.25
const MOST_BYTES := 3500             # Steam takes 8,192 for one player, and others need some of it
const MOST_MODS := 200
const MOST_KNOWN := 200
const MOST_ANSWERS := 50
const FILLING := 5.0                  # after somebody came in, others may be right behind them
const FILLING_MOST := 15.0
const MOST_KEPT := 10
const KEPT_FOR := 3.0                 # it takes a moment until a lobby is known after coming in

var line                             # lobby_line.gd
var question := ""                   # code of what is asked now, "" if there is nothing to ask

var _mods := []                      # this PC's
var _packed := "[]"                  # the same as the text for others
var _lobby := 0
var _now := 0.0
var _next := 0.0
var _people := {}                    # id -> {name, since, has, raw, mods: Array or null}
var _asker := 0
<<<<<<< HEAD
var _host := 0                       # on whose PC the next match runs, as the lobby is set now
var _round := ""
var _ran := false                    # a match really began in this round
var _known := {}                     # code -> {round, mods: {key: id}}
=======
var _known := {}                     # code -> {mods: {key: id}}
>>>>>>> origin/claude/project-thread-r7xm9s
var _names := {}                     # id -> name of every mod that was ever in a question here
var _mine := []                      # [{said: bool, code, asked, listed}], the newest last. See `_remember`
var _chat := {}                      # on the asker: id -> the same for somebody in chat
var _listed := {}                    # key -> since when a mod is in the list that the pop-up shows
var _worked_out := {}                # what `rows` and the like found, until people or mods change
var _last_look := []
var _filling_since := 0.0
var _came := 0.0                     # when somebody last came in
var _calm_since := 0.0
var _unknown_since := -1.0           # since when somebody or other has been unknown, -1 for nobody
var _seen := ""                      # what the last `changed` was about
var _told_chat := ""
var _from_chat := {}                 # id -> {said: bool, code}: what the asker last wrote about people in chat
var _kept := {}                      # what this player answered before the game went, see `take_up`


# --- What others use ---------------------------------------------------------------------------

## [{id, name, version, print, kind, asks, page, hint}] of the mods that are on here, in load order.
func set_mods(list: Array) -> void:
	_mods = []
	var ids := {}
	for m in list.slice(0, MOST_MODS + 1):
		var kind := str(m.get("kind", ""))
		var mod := {"id": str(m.id), "name": plain(m.get("name", ""), 60), "version": plain(m.get("version", ""), 24), "print": str(m.get("print", "")).left(12),
			"kind": kind if kind in KINDS else "", "asks": clampi(int(m.get("asks", 2)), 0, 2), "page": maxi(int(m.get("page", 0)), 0), "hint": _hint(m.get("hint", ""))}
		if ids.has(mod.id):
			continue
		ids[mod.id] = true
		_mods.append(mod)
	_packed = pack(_mods)
	_next = 0.0


## Every frame. `now`: seconds that only go up.
func tick(now: float) -> void:
	_now = now
	if now < _next or line == null:
		return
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
			out.append({"number": id, "name": _people[id].name, "agree": answer_of(id), "mods": mods})
	return out


## The answer of this PC's player to the question `code`, the one they were looking at. False if
## that is no longer what is asked.
func answer(yes: bool, code: String) -> bool:
	look()
	if question == "" or not _covers(code):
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
## come back to it, they are still what this player said. In an open lobby they only hold if the game
## ran on (`same_game`), because an answer ends with leaving.
func take_up(before: Dictionary, same_game: bool) -> void:
	if ["lobby", "me", "round"].all(func(k): return before.get(k) is String) and before.get("answers") is Array and before.answers.all(_is_answer) \
			and before.get("chat") is Dictionary and before.chat.values().all(func(a): return a is Dictionary and a.get("said") is bool and a.get("code") is String):
		_kept = before.duplicate(true)
		_kept.same_game = same_game


## Whether an answer decides anything about this mod. One that every PC needs can't be on while
## somebody plays without the companion.
func depends(m: Dictionary) -> bool:
	return _waits(m) and (m.kind in ["visual", "host"] or not somebody_without())


## Whether a row of `rows` can't be on in the next match although everybody agrees: somebody lacks
## what every PC needs, or the PC that runs the match lacks what runs there.
func is_stuck(row: Dictionary) -> bool:
	if not depends(row):
		return false
	match row.kind:
		"visual":
			return false
		"host":
			return _people.has(_host) and _people[_host].mods != null and not row.versions.any(func(v): return _host in v.who)
	return row.versions.size() > 1 or row.versions[0].who.size() < _people.size()


func somebody_without() -> bool:
	return _once("without", func(): return _people.keys().any(func(id): return _way(id) == "chat"))


## Whether an answer to that older question would still count now.
func still(code: String) -> bool:
	return _covers(code)


## Whether the pop-up should ask this player now.
func asks_me() -> bool:
	return question != "" and line.phase() == "open" and not _waits_for_unknown() and (mine() == null or no_was_for_more()) and is_calm() and _can_agree()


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


## Whether this player had answered already, and more people may be about to come in. Then one
## question after the last of them is better than one for each.
func still_filling() -> bool:
	return not _mine.is_empty() and _now - _came < FILLING and _now - _filling_since < FILLING_MOST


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
			if id != line.me() and m.kind in ["everyone", ""] and (m.asks == 0 or depends(m)) and here.get(m.id) != m.print and not out.has(m.id):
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
				row.kind = "never" if "never" in [m.kind, row.kind] else ""
			if m.asks != row.asks:
				row.asks = 2
			if m.hint != row.hint:
				row.hint = ""
			row.here = row.here or id == line.me()
			var same: Array = row.versions.filter(func(v): return v.print == m.print)
			if same.is_empty():
				row.versions.append({"version": m.version, "print": m.print, "who": [id]})
			else:
				same[0].who.append(id)
	return out.values()


## For the pop-up: [{id, name, me, way, said}]. `way`: "popup", "chat", "unknown" (just came in),
## "unreadable", and then `why`: "many" mods, another "version" of these rules, or "broken".
func people() -> Array:
	var out := []
	for id in _owner_first():
		out.append({"id": id, "name": _people[id].name, "me": id == line.me(), "way": _way(id), "said": answer_of(id), "why": _why_unreadable(id)})
	return out


## On whose PC the next match runs, as the lobby is set now: {id, name, me, can}. `can` is false if
## that player has no companion: then nobody's mods come on, whatever everybody said. Null if unknown.
func runs_on() -> Variant:
	if not _people.has(_host):
		return null
	return {"id": _host, "name": _people[_host].name, "me": _host == line.me(), "can": _way(_host) != "chat"}


## Whether this player opened the lobby, presses START and can change where the match runs.
func i_lead() -> bool:
	return _lobby != 0 and line.owner() == line.me()


## Who does.
func leader() -> String:
	return _people[line.owner()].name if _people.has(line.owner()) else ""


# --- For the chat -------------------------------------------------------------------------------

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


# --- Looking at the lobby -----------------------------------------------------------------------

func look() -> void:
	var lobby: int = line.lobby()
	if lobby != _lobby:
		_forget(lobby)
	if lobby == 0:
		_tell()
		return
	line.set_mark(HAS, RULES)
	line.set_mark(MODS, _packed)
	_look_at_people()
	_host = line.next_host()
	_notice_changes()
	_find_asker()
	_look_at_kept()
	if _asker != line.me():
		_chat = {}                   # whoever asks now hears the answers, also when somebody changes their mind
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
	_worked_out = {}
	_last_look = []
	_asker = 0
	_known = {}
	_listed = {}
	_mine = []
	_chat = {}
	_from_chat = {}
	_names = {}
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
			_people[id] = {"since": _now, "has": false, "raw": null, "mods": null}
			if _now - _came >= FILLING:
				_filling_since = _now
			_came = _now
		var one: Dictionary = _people[id]
		one.name = plain(p.name, 32)
		if id == line.me():
			one.has = true
			one.raw = _packed
			one.mods = _mods if _packed != "!" else null
			continue
		var mark: String = line.mark_of(id, HAS)
		one.has = mark == RULES
		one.other = mark != "" and mark != RULES
		var raw: String = line.mark_of(id, MODS) if one.has else ""
		if raw != one.raw:
			one.raw = raw
			one.mods = unpack(raw)
	for id in _people.keys():
		if not there.has(id):
			_people.erase(id)
			_chat.erase(id)
			_from_chat.erase(id)
	for id in _people:
		_people[id].way = _find_way(id)
	if not _people.keys().any(func(id): return _way(id) == "unknown"):
		_unknown_since = -1.0
	elif _unknown_since < 0.0:
		_unknown_since = _now


# With 20 people and their mods, working all of it out takes some milliseconds. That would be felt
# in a match if it was done in every look.
func _notice_changes() -> void:
	var now := [line.owner(), _people.keys().map(func(id): return [id, _people[id].name, _people[id].way, _people[id].raw])]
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
<<<<<<< HEAD
	var running: bool = line.phase() in ["ready", "playing"]
	if _asker == line.me():
		if _round == "":
			# Somebody else may have been the asker before we came in.
			for id in with:
				if id != line.me() and _is_round(line.mark_of(id, ROUND)):
					_round = line.mark_of(id, ROUND)
					break
			if _round == "" and _may_take_up() and _is_round(_kept.round):
				_round = _kept.round # The mods were loaded again, and nobody else has written it down.
		if _round == "" or (_ran and not running):
			_round = "%08x" % randi()
			_ran = false
		line.set_mark(ROUND, _round)
	elif _asker != 0:
		var theirs: String = line.mark_of(_asker, ROUND)
		if _is_round(theirs) and theirs != _round:
			_round = theirs
			_ran = false
		elif _ran and not running:
			# One's own yes was for that match, whatever the asker says. A new round comes in a moment.
			_mine = []
			_ran = false
			_calm_since = _now + 3.0
			keep.emit({})
	if running and not _ran:
		_ran = true
		_keep()


func _keep() -> void:
	if not _kept.is_empty():
		return                       # not over what may still be needed
	var chat := {}
	if _asker == line.me():
		for id in _from_chat:
			chat[str(id)] = _from_chat[id]
	var answers := []
	for a in _mine.slice(-MOST_KEPT):
		if a.round == _round:
			answers.append({"said": a.said, "code": a.code, "asked": a.asked, "listed": a.listed})
	keep.emit({"lobby": str(_lobby), "me": str(line.me()), "round": _round, "ran": _ran, "answers": answers, "chat": chat})


func _may_take_up() -> bool:
	if _kept.get("lobby") != str(_lobby) or _kept.me != str(line.me()):
		return false
	# What was said for a match that is over holds no longer, and what was said in the open lobby
	# only without leaving it.
	if line.phase() not in ["ready", "playing"]:
		return _kept.same_game and _kept.get("ran") != true
	return _kept.same_game or _kept.get("ran") == true


func _look_at_kept() -> void:
	if _kept.is_empty() or _round == "":
		return
	var open: bool = line.phase() not in ["ready", "playing"]
	if _may_take_up() and _kept.round == _round and _mine.is_empty():
		for a in _kept.get("answers", []):
			_mine.append({"said": a.said, "code": a.code, "round": _round, "asked": a.asked, "listed": a.listed})
			for id in a.asked.values() + a.listed.values():
				_names.get_or_add(id, id)
		if _kept.same_game:
			for id in _kept.chat:
				_from_chat[int(id)] = _kept.chat[id]
				if _people.has(int(id)):
					_people[int(id)].way = _find_way(int(id))
			_notice_changes()
		_kept = {}
		_keep()
	elif not _mine.is_empty() or (open and _now - _people[line.me()].since > KEPT_FOR):
		_kept = {}                   # that match is over, or they have answered anew
		if _mine.is_empty():
			keep.emit({})
=======
>>>>>>> origin/claude/project-thread-r7xm9s


# Whether an answer can ever turn it on. A new one of the others is no reason to ask again.
static func _waits(m: Dictionary) -> bool:
	return m.asks > 0 and m.kind != "never"


# Which mods the question is about: those that would be on if everybody said yes. One that every PC
# needs is only among them if the owner has it, because nothing else brings it to everybody. So the
# others aren't asked again because of what a newcomer happens to have.
func _find_asked() -> Dictionary:
	var out := {}
	var kinds := {}
	for r in rows():
		if depends(r):
			kinds[r.id] = r.kind
	for id in _people:
		for m in _people[id].mods if _people[id].mods != null else []:
			if _waits(m) and kinds.has(m.id) and (kinds[m.id] in ["visual", "host"] or id == line.owner()):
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
	if _people.size() >= 2 and not ids.is_empty():
		var mods := ids.keys()
		mods.sort()
		question = JSON.stringify([str(_lobby), mods]).sha256_text().left(12)
		if not _known.has(question) and _known.size() >= MOST_KNOWN:
			_known.erase(_known.keys()[0])
		_known[question] = {"mods": ids}
	if question != was:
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
			return _read_answer(line.mark_of(id, SAID))
		"chat":
			if _asker == line.me():
				return _said(_chat.get(id, []))
			var theirs: Dictionary = _from_chat.get(id, {})
			return theirs.said if not theirs.is_empty() and _covers(theirs.code) else null
	return null


# In the open lobby the asker's word is all there is, and the next one asks again. During a match
# nobody can be asked or take anything back, so if the asker's game goes, what they wrote still holds.
func _look_at_chat() -> void:
	var running: bool = line.phase() in ["ready", "playing"]
	if _asker == line.me():
		if running and _chat.is_empty():
			for id in _from_chat:
				if _known.has(_from_chat[id].code) and _way(id) == "chat":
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


func _read_answer(text: String) -> Variant:
	if text.length() != 14 or not text.substr(0, 2) in ["y.", "n."] or not _covers(text.substr(2)):
		return null
	return text[0] == "y"


# Always under the newest code, so that people who never saw the older question can read it.
func _write() -> void:
	var mine_now = answer_of(line.me())
	if mine_now == null:
		# The answers are kept here: if whoever came in goes again, they hold again.
		line.set_mark(SAID, "")
	else:
		line.set_mark(SAID, ("y." if mine_now else "n.") + question)
	var parts := PackedStringArray()
	if _asker == line.me():
		var now := {}
		for p in people():
			if p.way == "chat" and p.said != null:
				parts.append("%d=%s" % [p.id, "y" if p.said else "n"])
				now[p.id] = {"said": p.said, "code": question}
		if now != _from_chat:
			_from_chat = now
			_keep()
	line.set_mark(CHAT, question + ";" + ",".join(parts) if not parts.is_empty() else "")


func _tell() -> void:
	var now := JSON.stringify([_lobby, question, _asker, _host, line.owner(), line.phase() if _lobby != 0 else "", _last_look, people()] if _lobby != 0 else [])
	if now != _seen:
		_seen = now
		changed.emit()
	var ask := question if i_am_asker() and line.phase() == "open" else ""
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
	return "chat" if _now - one.since >= LATE or _from_chat.has(id) else "unknown"


# Not before it is known who has the companion and which mods they bring. But when one after the other
# comes in, those who are there don't wait for the last of them.
func _waits_for_unknown() -> bool:
	return _unknown_since >= 0.0 and _now - _unknown_since < FILLING_MOST


func _why_unreadable(id: int) -> String:
	if _way(id) != "unreadable":
		return ""
	if _people[id].get("other", false):
		return "version"
	return "many" if id == line.me() or _people[id].raw == "!" else "broken"


# As long as somebody's mods can't be read, nobody can say yes to them.
func _can_agree() -> bool:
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


## This PC's mods as the text for others. Names go first if it gets too long, then versions.
static func pack(mods: Array) -> String:
	if mods.size() <= MOST_MODS and not mods.any(func(m): return not _is_good(m)):
		for less in 3:
			var text := JSON.stringify(mods.map(func(m): return [m.id, m.name if less < 1 else "", m.version if less < 2 else "", m.print, m.kind, m.asks, m.page, m.hint]))
			if text.to_utf8_buffer().size() <= MOST_BYTES:
				return text
	return "!"


## A list from another player, or null if anything in it is wrong.
static func unpack(text: String) -> Variant:
	var json := JSON.new()
	if text.length() > 8192 or not text.begins_with("[") or json.parse(text) != OK or not json.data is Array or json.data.size() > MOST_MODS:
		return null
	var out := []
	var ids := {}
	for x in json.data:
		if not x is Array or x.size() != 8 or not range(5).all(func(i): return x[i] is String) or not x[5] is float or not x[6] is float or not x[7] is String:
			return null
		var m := {"id": x[0], "name": plain(x[1], 60), "version": plain(x[2], 24), "print": x[3], "kind": x[4], "asks": int(clampf(x[5], 0, 2)), "page": int(clampf(x[6], 0, 1e7)), "hint": _hint(x[7])}
		if not _is_good(m) or ids.has(m.id):
			return null
		ids[m.id] = true
		out.append(m)
	return out


static func _is_good(m: Dictionary) -> bool:
	return m.id != "" and plain(m.id, 100) == m.id and m.print.length() == 12 and m.print.is_valid_hex_number() and m.kind in KINDS


## One line without characters that are invisible or turn text around. It only ever goes into labels.
static func plain(text: Variant, most: int) -> String:
	var out := ""
	for c in str(text).left(most * 4):
		var u := c.unicode_at(0)
		if u < 32 or (u >= 0x7f and u <= 0xa0) or u == 0xad or u == 0x61c or u == 0x3164 or (u >= 0x200b and u <= 0x200f) or (u >= 0x2028 and u <= 0x202e) \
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
	return u >= 0x300 and u <= 0x36f
