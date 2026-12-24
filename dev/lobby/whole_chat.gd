extends SceneTree
# Whole evenings in a made-up lobby: several PCs with the companion's rules (consent.gd) and its chat
# (chat_consent.gd), and players who have only the chat. People come, go, change their mods, start, cancel and
# write whatever comes to mind. Whatever happens, a yes has to be one, a no is never lost, and whoever types Y in a
# quiet moment is heard. It needs nothing from the game:
#   godot --headless --script dev/lobby/whole_chat.gd -- [evenings] [first seed] [show]

const PARTS := "crates/dmm-core/lobby/"
const WITH := [1, 2, 3]              # players with the companion
const CHATTERS := [11, 12, 13]       # and without
const NAMES := {1: "Owner", 2: "Cat", 3: "Dan", 11: "Bob", 12: "Ann", 13: "Eve"}
const TALK := ["y", "Y", "yes", "yes", "ok", "n", "no", "nah", "yse", "what mods?", "?", "lets go", "ok lets go", "gg", "да", "mods off", "sure", "why", "+", "yes?", "hey", "map?"]
const STEP := 0.25

class Line:                          # what lobby_line.gd is for one PC
	var steam: Dictionary
	var id := 0
	func lobby() -> int: return 7 if steam.people.has(id) else 0
	func me() -> int: return id
	func owner() -> int: return steam.owner
	func phase() -> String: return steam.phase
	func people() -> Array: return steam.people.keys().map(func(p): return {"id": p, "name": NAMES[p]})
	func mark_of(who: int, key: String) -> String: return steam.data.get(who, {}).get(key, "")
	func set_mark(key: String, value: String) -> void: steam.data.get_or_add(id, {})[key] = value

var Consent: GDScript
var Chat: GDScript
var steam := {}
var pcs := {}                        # id -> {"consent", "chat"}
var now := 0.0
var way := []                        # lines on their way: [when, from, text]
var slow := 0.3
var last := {}                       # who -> [when, "yes" or "no"], their last clear word since they came in
var ours := 0
var show := false
var bad := {}                        # what went wrong -> [how often, first seed]
var evening := 0


func _init() -> void:
	var args := OS.get_cmdline_user_args()
	show = "show" in args
	var many := int(args[0]) if args.size() > 0 else 60
	var first := int(args[1]) if args.size() > 1 else 1
	Consent = _script("consent.gd")
	Chat = _script("chat_consent.gd")
	if Consent == null or Chat == null:
		quit(1)
		return
	for i in many:
		evening = first + i
		seed(evening)
		_evening()
	for what in bad:
		print("FAILED  %s (%d times, first in evening %d)" % [what, bad[what][0], bad[what][1]])
	print("All good, %d evenings" % many if bad.is_empty() else "%d kinds of trouble" % bad.size())
	quit(0 if bad.is_empty() else 1)


func _script(name: String) -> GDScript:
	var made := GDScript.new()
	made.source_code = FileAccess.get_file_as_string(ProjectSettings.globalize_path("res://").path_join(PARTS + name))
	if made.reload() != OK:
		print("FAILED  %s doesn't compile" % name)
		return null
	return made


func _wrong(what: String) -> void:
	if show and not bad.has(what):
		print("%7.1f  !!! %s" % [now, what])
	bad[what] = [bad.get(what, [0, evening])[0] + 1, bad.get(what, [0, evening])[1]]


func _tell(text: String) -> void:
	if show:
		print("%7.1f  %s" % [now, text])


func _come(id: int) -> void:
	if steam.people.has(id):
		return
	_tell("-> " + NAMES[id])
	steam.people[id] = true
	steam.data.erase(id)
	last.erase(id)
	if not steam.people.has(steam.owner):
		steam.owner = id
	if id in WITH:
		_companion(id)


func _companion(id: int) -> void:
	var consent = Consent.new()
	var chat = Chat.new()
	consent.line = Line.new()
	consent.line.steam = steam
	consent.line.id = id
	chat.still = func(code: String) -> bool: return consent.still(code)
	chat.say.connect(func(text: String) -> void:
		ours += 1
		_write(id, text))
	chat.answered.connect(func(who: int, said: String, code: String) -> void: consent.heard_in_chat(who, said, code))
	consent.asks_in_chat.connect(func(code: String) -> void:
		chat.people(consent.chat_people())
		chat.question(code, consent.rows() if code != "" else [])
		for p in consent.people() if code != "" else []:
			if p.way == "chat" and p.said != null:
				chat.knows(p.id, "yes" if p.said else "no", code))
	consent.set_mods(_mods())
	pcs[id] = {"consent": consent, "chat": chat}


func _go(id: int) -> void:
	if not steam.people.has(id):
		return
	_tell("<- " + NAMES[id])
	steam.people.erase(id)
	steam.data.erase(id)
	last.erase(id)
	way = way.filter(func(l: Array) -> bool: return l[1] != id)
	if pcs.has(id):
		pcs[id].consent.asks_in_chat.get_connections().map(func(c: Dictionary) -> void: c.signal.disconnect(c.callable))
		pcs.erase(id)
	if steam.owner == id and not steam.people.is_empty():
		steam.owner = steam.people.keys()[randi() % steam.people.size()]


func _mods() -> Array:
	var all := [["tough", "host", 1], ["snow", "visual", 1], ["guns", "", 1], ["hud", "visual", 2]]
	return all.filter(func(_m: Array) -> bool: return randi() % 3 > 0).map(func(m: Array) -> Dictionary:
		return {"id": m[0], "name": m[0].capitalize(), "version": "1", "print": m[0].sha256_text().left(12), "kind": m[1], "asks": m[2], "page": 0, "hint": ""})


func _write(id: int, text: String) -> void:
	way.append([now + slow * randf_range(0.5, 1.5), id, text])


func _wait(seconds: float) -> void:
	var until := now + seconds
	while now < until:
		now += STEP
		for l in way.filter(func(l: Array) -> bool: return l[0] <= now):
			way.erase(l)
			_tell("%s: %s" % [NAMES[l[1]], l[2]])
			var says: String = Chat.read(l[2]).says
			if l[1] in CHATTERS and says in ["yes", "no"]:
				last[l[1]] = [now, says]
			for id in pcs:
				if steam.phase in ["open", "starting"]:
					if pcs[id].consent.i_am_asker():
						pcs[id].chat.heard(l[1], l[2])
					elif says == "no":
						pcs[id].consent.overheard_no(l[1])
		for id in pcs.keys():
			var c = pcs[id].consent
			c.tick(now)
			pcs[id].chat.people(c.chat_people() if c.i_am_asker() else [])
			if c.i_am_asker():
				pcs[id].chat.outcome(c.state())
				pcs[id].chat.tick(now)
		if steam.phase == "open":
			_look()


func _look() -> void:
	for id in pcs:
		var c = pcs[id].consent
		for p in c.people():
			if p.way == "chat" and p.said == true and (not last.has(p.id) or (last[p.id][1] == "no" and now - last[p.id][0] > 1.0)):
				_wrong("somebody counts as yes whose last clear word was " + ("no" if last.has(p.id) else "never said"))


func _evening() -> void:
	steam = {"owner": 0, "phase": "open", "people": {}, "data": {}}
	for id in pcs.keys():
		_go(id)
	pcs = {}
	way = []
	last = {}
	now = 0.0
	ours = 0
	slow = [0.05, 0.3, 2.0][randi() % 3]
	_tell("--- evening %d" % evening)
	_come(1)
	_come(CHATTERS[randi() % 3])
	for i in 80:
		_wait([0.25, 1.0, 5.0, 12.0][randi() % 4])
		match randi() % 18:
			16:
				# Steam hands the lobby to somebody else, who may have no companion.
				steam.owner = steam.people.keys()[randi() % steam.people.size()]
				_tell("(%s owns the lobby)" % NAMES[steam.owner])
			17:
				for id in pcs:
					pcs[id].chat.hidden = not pcs[id].chat.hidden
				_tell("(the page changes)")
			0, 1:
				_come((WITH + CHATTERS)[randi() % 6])
			2:
				_go(steam.people.keys()[randi() % steam.people.size()] if steam.people.size() > 1 else 0)
			3:
				var who = pcs.keys()[randi() % pcs.size()] if not pcs.is_empty() else 0
				if who != 0:
					_tell("(%s changes mods)" % NAMES[who])
					pcs[who].consent.set_mods(_mods())
			4:
				if steam.phase == "open":
					_tell("(start)")
					steam.phase = "starting"
					_wait(randf_range(0.5, 5))
					if randi() % 2 == 0:
						_tell("(playing)")
						steam.phase = "playing"
						_wait(20)
					_tell("(open)")
					steam.phase = "open"
			5, 6:
				for id in pcs:
					if randi() % 2 == 0:
						pcs[id].consent.answer(randi() % 4 > 0, pcs[id].consent.question)
			_:
				var id: int = steam.people.keys()[randi() % steam.people.size()]
				_write(id, TALK[randi() % TALK.size()])
	if ours > 40 + now / 8:
		_wrong("too many lines in chat")
	for id in pcs:
		pcs[id].chat.hidden = false
	# Now it's quiet, and everybody wants to play with the mods.
	_come(1)
	for id in pcs:
		pcs[id].consent.set_mods([{"id": "tough", "name": "Tough", "version": "1", "print": "aaaaaaaaaaaa", "kind": "host", "asks": 1, "page": 0, "hint": ""}])
	_wait(60)
	for again in 2:                  # whoever was asked very often gets another question only after the first Y
		for id in steam.people:
			if id in CHATTERS:
				_write(id, "Y")
		_wait(45 if again == 0 else 5)
	for id in pcs:
		pcs[id].consent.answer(true, pcs[id].consent.question)
	_wait(3)
	for id in pcs:
		var state: String = pcs[id].consent.state()
		if steam.people.size() > 1 and state != "yes":
			_wrong("everybody said yes after a quiet minute, and it still says " + state)
