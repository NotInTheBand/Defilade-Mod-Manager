extends SceneTree
# A made-up lobby in which people come, go, come back, change mods and take over as owner at random, some of
# them without the companion. Everybody agrees whenever they are asked. Once it is calm, everybody has to have
# agreed: nobody may be left who isn't asked, or whose answer isn't heard. It also counts the questions.
#   godot --headless --path dev/consent --script crowd.gd [-- first seed, how many]

const PARTS := "../../crates/dmm-core/lobby/"

class Line:
	var steam: Dictionary
	var id := 0
	func lobby() -> int: return steam.lobby if steam.people.has(id) else 0
	func me() -> int: return id
	func owner() -> int: return steam.owner
	func next_host() -> int: return owner()
	func phase() -> String: return steam.phase
	func people() -> Array: return steam.people.keys().map(func(p): return {"id": p, "name": steam.people[p]})
	func mark_of(who: int, key: String) -> String: return steam.data.get(who, {}).get(key, "")
	func set_mark(key: String, value: String) -> void: steam.data.get_or_add(id, {})[key] = value

var Consent: GDScript
var Chat: GDScript
var steam := {}
var pcs := {}                        # id -> {consent, chat, mods}
var plain := {}                      # id -> when they answer, 0 for nothing to answer
var now := 0.0
var said := []                       # lines on their way: [who, text]
var asked := {}                      # id -> how often
var log := []


func _init() -> void:
	Consent = part("consent.gd")
	Chat = part("chat_consent.gd")
	var args := OS.get_cmdline_user_args()
	var first := int(args[0]) if args.size() > 0 else 1
	var many := int(args[1]) if args.size() > 1 else 40
	var bad := 0
	for n in range(first, first + many):
		seed(n)
		var why := one_lobby()
		if why != "":
			bad += 1
			print("FAILED  lobby %d: %s" % [n, why])
			if many == 1:
				print("\n".join(PackedStringArray(log)))
	print("All good, %d lobbies" % many if bad == 0 else "%d of %d failed" % [bad, many])
	quit(1 if bad > 0 else 0)


func part(name: String) -> GDScript:
	var made := GDScript.new()
	made.source_code = FileAccess.get_file_as_string(ProjectSettings.globalize_path("res://").path_join(PARTS + name))
	made.reload()
	return made


func mod(n: int) -> Dictionary:
	return {"id": "m%d" % n, "name": "Mod %d" % n, "version": "1", "print": str(n).sha256_text().left(12), "kind": ["host", "visual"][n % 2], "asks": 1, "page": 7, "hint": ""}


func note(text: String) -> void:
	log.append("%7.1f  %s" % [now, text])


func come(id: int, companion: bool, mods: Array) -> void:
	steam.people[id] = "Player%d" % id
	note("%d comes%s" % [id, " with " + str(mods.map(func(m): return m.id)) if companion else ", no companion"])
	if not companion:
		plain[id] = 0.0
		return
	var consent = Consent.new()
	var chat = Chat.new()
	consent.line = Line.new()
	consent.line.steam = steam
	consent.line.id = id
	consent.set_mods(mods)
	chat.still = func(code: String) -> bool: return consent.still(code)
	chat.say.connect(func(text: String) -> void: said.append([id, text]))
	chat.answered.connect(func(who: int, what: String, code: String) -> void: consent.heard_in_chat(who, what, code))
	consent.asks_in_chat.connect(func(code: String) -> void:
		chat.people(consent.chat_people())
		chat.question(code, consent.rows() if code != "" else []))
	pcs[id] = {"consent": consent, "chat": chat}


func go(id: int) -> void:
	note("%d goes" % id)
	steam.people.erase(id)
	steam.data.erase(id)
	if pcs.has(id):
		var chat = pcs[id].chat
		for signal_of in [chat.say, chat.answered, pcs[id].consent.asks_in_chat]:
			for c in signal_of.get_connections():
				signal_of.disconnect(c.callable)
		chat.still = Callable()
	pcs.erase(id)
	plain.erase(id)
	if steam.owner == id:
		steam.owner = steam.people.keys().pick_random()
		note("%d is the owner now" % steam.owner)


func run(seconds: float) -> void:
	for n in int(seconds * 4):
		now += 0.25
		var lines := said
		said = []
		for l in lines:
			if not steam.people.has(l[0]):
				continue
			note("%d: %s" % l)
			for id in pcs:
				if pcs[id].consent.i_am_asker() and steam.phase in ["open", "starting"]:
					pcs[id].chat.heard(l[0], l[1])
			if "[Y]" in l[1]:
				for id in plain:
					if not "[Mods] Player" in l[1] or steam.people[id] + ":" in l[1] or steam.people[id] + "," in l[1]:
						plain[id] = now + randf_range(2, 8)
						asked[id] = asked.get(id, 0) + 1
		for id in plain:
			if plain[id] > 0 and now >= plain[id]:
				plain[id] = 0.0
				said.append([id, "y"])
		for id in pcs:
			var c = pcs[id].consent
			c.tick(now)
			pcs[id].chat.people(c.chat_people() if c.i_am_asker() else [])
			if c.i_am_asker():
				pcs[id].chat.tick(now)
			if c.asks_me() and randf() < 0.1:
				note("%d agrees" % id)
				asked[id] = asked.get(id, 0) + 1
				c.answer(true, c.question)


func one_lobby() -> String:
	now = 1000.0
	log = []
	said = []
	pcs = {}
	plain = {}
	asked = {}
	steam = {"lobby": 77, "owner": 50, "phase": "open", "people": {}, "data": {}}
	var has := {50: true}
	var mods := {50: [mod(0), mod(1)]}
	for id in range(41, 60):
		has[id] = has.get(id, randf() < 0.6)
		mods[id] = mods.get(id, range(randi() % 3).map(func(k): return mod(k)))
	come(50, true, mods[50])
	for turn in 40:
		run([0.5, 2, 5, 12, 40].pick_random())
		var out: Array = has.keys().filter(func(id): return not steam.people.has(id))
		match randi() % 8:
			0, 1, 2:
				if steam.people.size() < 6:
					var id: int = out.pick_random()
					come(id, has[id], mods[id])
			3, 4:
				if steam.people.size() > 2:
					go(steam.people.keys().pick_random())
			5:
				if not pcs.is_empty():
					var id: int = pcs.keys().pick_random()
					mods[id] = range(3).filter(func(_k): return randf() < 0.5).map(func(k): return mod(k))
					note("%d has %s now" % [id, str(mods[id].map(func(m): return m.id))])
					pcs[id].consent.set_mods(mods[id])
			6:
				if randf() < 0.3:
					note("a match")
					steam.phase = "playing"
					run(20)
					steam.phase = "open"
	# At most: a chat question can wait 120 seconds, and what is said to it is confirmed.
	for n in 60:
		run(5)
		if pcs.values().all(func(p): return p.consent.state() in ["yes", "none"] and not p.consent.settling()):
			break
	for id in pcs:
		var c = pcs[id].consent
		if c.question != "" and c.state() != "yes":
			return "%d still sees \"%s\": %s" % [id, c.state(), str(c.people().map(func(p): return [p.id, p.way, p.said]))]
	return ""
