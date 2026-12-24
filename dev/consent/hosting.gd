extends SceneTree
# Several made-up PCs in one lobby play matches at random, with consent.gd and main.gd as they run
# in the game. Owners leave, the match runs on anybody's PC, START comes too early, and people come
# and go. What may never happen: a mod that every PC needs runs at one player and not at the other,
# a mod runs that somebody didn't agree to, or everybody agreed and nothing comes on.
#   godot --headless --path dev/consent --script hosting.gd [-- <number of rounds> <seed>]

const PARTS := "../../crates/dmm-core/lobby/"
const STEP := 0.25

class Line:                          # what lobby_line.gd is for one PC
	var steam: Dictionary
	var id := 0
	func lobby() -> int: return steam.lobby if steam.people.has(id) else 0
	func number() -> int: return lobby()
	func me() -> int: return id
	func owner() -> int: return steam.owner
	func host() -> int: return steam.host if steam.host != 0 else steam.owner
	func next_host() -> int: return picked(steam, id == steam.owner)
	func phase() -> String: return steam.phase
	# Only the owner's game knows whose PC didn't answer at START, and passes over it from then on.
	static func picked(of: Dictionary, by_owner: bool) -> int:
		return of.next if of.next in of.people and not (by_owner and of.next in of.silent) else of.owner
	func people() -> Array: return steam.people.keys().map(func(p): return {"id": p, "name": "Player %d" % p})
	# Steam hands marks on after a moment, to each PC in its own time but in their order.
	func mark_of(who: int, key: String) -> String:
		var list: Array = steam.data.get(who, {}).get(key, [])
		var late: float = 0.0 if who == id else steam.late.get_or_add([who, id], [0.0, 0.2, 0.6, 1.5].pick_random())
		for n in range(list.size() - 1, -1, -1):
			if list[n][0] + late <= steam.now:
				return list[n][1]
		return ""
	func set_mark(key: String, value: String) -> void:
		var list: Array = steam.data.get_or_add(id, {}).get_or_add(key, [])
		if list.is_empty() or list[-1][1] != value:
			list.append([steam.now, value])

class Asking extends Node:
	var consent
	var line

# main.gd without the game: only what it looks up there is made up.
const GAME := """
var pc := {}
func _where() -> String:
	if not pc.playing: return ""
	return "window" if _asking.line.host() == _asking.line.me() else "joined"
func _runs_elsewhere() -> bool: return false
func _shape() -> String:
	return "%s %d %s %s" % [_where(), _asking.line.lobby(), _asking.consent.state(), false]
func _write_state() -> void: pass
func _say(_text: String) -> void: pass
"""

var Consent: GDScript
var Main: GDScript
var steam := {}
var pcs := {}                        # id -> {consent, main, playing}
var now := 0.0
var agreed := {}                     # id -> the mods of every yes since the last no
var bad := {}                        # what went wrong -> [how often, where first]
var good_matches := 0
var place := ""

func _init() -> void:
	var args := OS.get_cmdline_user_args()
	seed(int(args[1]) if args.size() > 1 else 7)
	Consent = _script("consent.gd")
	Main = _script("main.gd")
	for game in int(args[0]) if not args.is_empty() else 60:
		_play(game)
	for id in pcs.keys():
		_go(id)
	print("%d matches with mods on" % good_matches)
	for what in bad:
		print("FAILED  %s: %d times, first in %s" % [what, bad[what][0], bad[what][1]])
	if bad.is_empty() and good_matches > 20:
		print("All good")
	quit(0 if bad.is_empty() and good_matches > 20 else 1)

func _script(file: String) -> GDScript:
	var made := GDScript.new()
	made.source_code = FileAccess.get_file_as_string(ProjectSettings.globalize_path("res://").path_join(PARTS + file))
	if file == "main.gd":
		# Functions that are made up here take the place of the real ones.
		for name in ["_where", "_runs_elsewhere", "_shape", "_write_state", "_say"]:
			made.source_code = made.source_code.replace("\nfunc %s(" % name, "\nfunc _real%s(" % name)
		made.source_code = made.source_code.replace("_api.notify(", "print.bind().unbind(3).call(") + GAME
		made.source_code = made.source_code.replace("DisplayServer.get_name() != \"headless\"", "false")
	if made.reload() != OK:
		quit(1)
	return made

func _come(id: int, mods) -> void:
	steam.people[id] = true
	if mods == null:
		return
	var line := Line.new()
	line.steam = steam
	line.id = id
	var one := {"playing": false, "consent": Consent.new(), "main": Main.new(), "asking": Asking.new()}
	one.consent.line = line
	one.asking.consent = one.consent
	one.asking.line = line
	one.main._asking = one.asking
	one.main.pc = one
	pcs[id] = one
	_set_mods(id, mods)

func _set_mods(id: int, mods: Array) -> void:
	pcs[id].consent.set_mods(mods)
	var by_id := {}
	for m in mods:
		by_id[m.id] = m
	pcs[id].main._mods = by_id
	pcs[id].main._asked = by_id

func _go(id: int) -> void:
	steam.people.erase(id)
	steam.silent.erase(id)
	steam.data.erase(id)
	agreed.erase(id)
	if pcs.has(id):
		pcs[id].main.free()
		pcs[id].asking.free()
		pcs.erase(id)
	if id == steam.owner and not steam.people.is_empty():
		steam.silent = []
		steam.owner = steam.people.keys().pick_random()

func _mod(id: String) -> Dictionary:
	return {"id": id, "name": id, "version": "1", "print": ["a", "a", "a", "b"].pick_random().sha256_text().left(12), "kind": {"h": "host", "v": "visual", "e": "everyone", "n": ""}[id[0]], "asks": 1, "page": 0, "hint": ""}

func _some_mods() -> Array:
	return ["h1", "v1", "e1", "e2", "n1"].filter(func(_m): return randi() % 2 == 0).map(_mod)

func _run(seconds: float) -> void:
	for n in int(seconds / STEP):
		now += STEP
		steam.now = now
		for id in pcs:
			pcs[id].consent.tick(now)
			_main(id)

# As `_process` in main.gd, with our clock.
func _main(id: int) -> void:
	var main = pcs[id].main
	if main._where() == "":
		main._forget()
		main._settle("off", "")
	else:
		main._in_lobby(int(now * 1000))

func _play(game: int) -> void:
	for id in pcs.keys():
		_go(id)
	steam = {"lobby": 77, "owner": 5, "host": 0, "next": 0, "phase": "open", "people": {}, "data": {}, "late": {}, "now": now, "silent": []}
	agreed = {}
	_come(5, _some_mods())
	_come(3, _some_mods())
	_run(2)
	for turn in 40:
		place = "round %d, turn %d" % [game, turn]
		if pcs.is_empty():           # Nobody with the companion is left.
			for id in steam.people.keys():
				_go(id)
			steam.owner = 5
			_come(5, _some_mods())
		match randi() % 8:
			0:
				var id := randi_range(1, 9)
				if not steam.people.has(id):
					_come(id, _some_mods() if id < 8 else null)
			1:
				if pcs.size() > 2 and steam.phase == "open":
					_go(steam.people.keys().pick_random())
					_run(1)          # Nobody is back in no time.
			2:
				if steam.phase == "open":
					_set_mods(pcs.keys().pick_random(), _some_mods())
			3:
				steam.next = steam.people.keys().pick_random()
			4:
				_match()
			_:
				_answer()
				_run(8 if randi() % 2 == 0 else 1)

func _answer() -> void:
	for id in pcs:
		var consent = pcs[id].consent
		if consent.asks_me() and randi() % 8 > 0:
			if consent.answer(true, consent.question):
				# What the pop-up showed at that moment.
				var last: Dictionary = consent._mine[-1]
				agreed.get_or_add(id, []).append_array(last.asked.keys() + last.listed.keys())
		if consent.question != "" and randi() % 15 == 0 and consent.answer(false, consent.question):
			agreed.erase(id)         # Takes back every yes before it.
		if consent.i_am_asker():
			for p in consent.chat_people():
				if consent.question != "" and consent.answer_of(p.id) == null:
					agreed.get_or_add(p.id, []).append_array(consent._known[consent.question].mods.keys())
					consent.heard_in_chat(p.id, "yes", consent.question)

func _match() -> void:
	_run(2)                          # What changed in this moment, nobody knows yet.
	if pcs.has(steam.owner) and pcs.values().any(func(o): return o.consent._host != Line.picked(steam, true)):
		_wrong("the PCs don't agree on who runs the match")
	var leads: int = Line.picked(steam, true)
	var all_said: bool = pcs.values().all(func(o): return o.consent.state() == "yes")
	steam.host = leads
	steam.phase = "starting"
	if randi() % 5 == 0 and pcs.size() > 0:   # Somebody turns a mod on or off at the last moment.
		_set_mods(pcs.keys().pick_random(), _some_mods())
		all_said = false
	_run([0.5, 6].pick_random())
	if randi() % 5 == 0 and steam.owner != leads and steam.people.size() > 2:
		_go(steam.owner)             # Whoever pressed START is gone before the match has begun.
		all_said = false
	if randi() % 5 == 0 and not steam.people.has(9):
		_come(9, _some_mods() if randi() % 2 == 0 else null)
		all_said = false
	if randi() % 6 == 0:             # The chosen PC didn't answer, so START is taken back.
		steam.phase = "open"
		if leads != steam.owner:
			steam.silent.append(leads)
		return
	steam.phase = "ready"
	# Everybody's game gets there in its own time, some before the host.
	var order := pcs.keys()
	order.shuffle()
	for id in order:
		pcs[id].playing = true
		_run([0.5, 1, 5].pick_random())
	steam.phase = "playing"
	_run(4)
	_look(leads, all_said)
	if randi() % 3 == 0:             # Somebody leaves in the middle, perhaps the owner.
		var id: int = steam.people.keys().filter(func(p): return p != leads).pick_random() if steam.people.size() > 2 else 0
		if id != 0:
			_go(id)
			_run(4)
			_look(leads, false)
	if randi() % 4 == 0:
		_come(10, _some_mods())
		_run(3)
		for id in pcs:
			if not pcs[id].main._on.is_empty() and pcs[id].main._good_now:
				_wrong("somebody came in and mods stay on")
		_go(10)
		_run(1)
	if randi() % 6 == 0:             # The PC that runs the match is gone, before the others notice.
		var had: bool = pcs.has(leads)
		_go(leads)
		_run(3)
		for id in pcs:
			if had and "doesn't have" in pcs[id].main._why:
				_wrong("whoever ran the match has left, and it says that they don't have the mods")
			if not pcs[id].main._on.is_empty():
				_wrong("whoever ran the match has left, and mods stay on")
	for id in pcs:
		pcs[id].playing = false
	steam.phase = "open"             # A yes holds for the next match, too.
	_run(1)

func _look(leads: int, all_said: bool) -> void:
	var on := {}
	for id in pcs:
		on[id] = pcs[id].main._on.keys() if pcs[id].main._state == "good" else []
	if on.values().any(func(list): return not list.is_empty()):
		good_matches += 1
	elif all_said and pcs.has(leads):
		var could: bool = pcs.values().any(func(o): return o.main._mods.has("v1"))
		if could:
			_wrong("everybody agreed, and nothing is on (%s)" % str(pcs.values().map(func(o): return [o.main._state, o.main._why])))
	for id in on:
		for m in on[id]:
			if m[0] in ["e", "n"] and (not on.values().all(func(list): return m in list) or on.size() < steam.people.size()):
				_wrong("a mod that every PC needs runs only at some")
			if m[0] == "h" and id != leads:
				_wrong("a mod for the host runs elsewhere")
			var key: String = Consent._key(pcs[id].main._mods[m])
			for p in steam.people:
				if not key in agreed.get(p, []):
					_wrong("a mod is on without everybody's yes")

func _wrong(what: String) -> void:
	bad[what] = [bad.get(what, [0, place])[0] + 1, bad.get(what, [0, place])[1]]
