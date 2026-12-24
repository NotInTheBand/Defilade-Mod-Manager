extends SceneTree
# A made-up lobby in which people come, go, come back, change mods and take over as owner at random, some of
# them without the companion, and each PC hears of everything a little later. Three things must hold:
# - Nobody counts as agreed who didn't say yes to all of these mods, in one question, after their last no.
# - Nobody is asked again about what they have agreed to.
# - Once it is calm and everybody wants the mods, everybody ends up agreed: nobody is left who isn't asked, or
#   whose answer isn't heard.
#   godot --headless --path dev/consent --script crowd.gd [-- first seed, how many]

const PARTS := "../../crates/dmm-core/lobby/"

class Line:                          # each PC hears of everything a little later, each in its own time
	var steam: Dictionary
	var id := 0
	var lag := 0.0
	var since := 0.0                 # when they came in, so that they don't see the lobby from before
	func _then() -> Dictionary:
		for n in range(steam.past.size() - 1, -1, -1):
			if steam.past[n].at <= steam.now - lag:
				return steam.past[n]
		return steam.past[0]
	func lobby() -> int: return 0 if id in steam.lost else number()
	func number() -> int: return steam.lobby if steam.now - lag >= since and _then().people.has(id) else 0
	func me() -> int: return id
	func owner() -> int: return _then().owner
	func next_host() -> int: return owner()
	func host() -> int: return next_host()
	func phase() -> String: return _then().phase
	func people() -> Array:
		var there: Dictionary = _then().people
		return there.keys().map(func(p): return {"id": p, "name": there[p]})
	func mark_of(who: int, key: String) -> String:
		var all: Array = steam.data.get(who, {}).get(key, [])
		for n in range(all.size() - 1, -1, -1):
			if who == id or all[n][0] <= steam.now - lag:
				return all[n][1]
		return ""
	func set_mark(key: String, value: String) -> void:
		if mark_of(id, key) != value:
			steam.data.get_or_add(id, {}).get_or_add(key, []).append([steam.now, value])

var Consent: GDScript
var Chat: GDScript
var Main: GDScript
var steam := {}
var pcs := {}                        # id -> {consent, chat, mods}
var plain := {}                      # id -> when they answer, 0 for nothing to answer
var now := 0.0
var said := []                       # lines on their way: [who, text]
var asked := {}                      # id -> how often
var gave := {}                       # id -> [{mods, until}] of every yes in the pop-up
var moody := true                    # some say no
var wrong := ""
var log := []


func _init() -> void:
	Consent = part("consent.gd")
	Main = part("main.gd")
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
	return {"id": "m%d" % n, "name": "Mod %d" % n, "version": "1", "print": str(n).sha256_text().left(12), "kind": ["host", "visual", "", "everyone"][n % 4], "asks": 1 if n < 4 else 0, "page": 7, "hint": ""}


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
	consent.line.since = now
	consent.line.lag = [0.0, 0.3, 1.0, 3.0].pick_random()
	consent.set_mods(mods)
	chat.still = func(code: String) -> bool: return consent.still(code)
	chat.say.connect(func(text: String) -> void: said.append([id, text]))
	chat.answered.connect(func(who: int, what: String, code: String) -> void: consent.heard_in_chat(who, what, code))
	chat.asked.connect(func(ids: Array, code: String) -> void: consent.asked_in_chat(ids, code))
	consent.asks_in_chat.connect(func(code: String) -> void:
		chat.people(consent.chat_people())
		chat.question(code, consent.rows() if code != "" else [])
		for p in consent.people() if code != "" else []:
			if p.way == "chat" and p.said != null:
				chat.knows(p.id, "yes" if p.said else "no", code)
			elif p.way == "chat" and consent.was_asked(p.id) != "":
				chat.knows(p.id, "", consent.was_asked(p.id)))
	pcs[id] = {"consent": consent, "chat": chat, "late": {}}


# What somebody said is seen elsewhere for a moment longer.
func take_back(id: int, seconds := 5.0) -> void:
	for y in gave.get(id, []):
		y.until = minf(y.until, now + seconds)


func answer(id: int, yes: bool) -> void:
	var c = pcs[id].consent
	var about: Array = c.all_mods().map(Consent._key)
	# What came into the list in the very last moment may be asked about again.
	var seen := about.filter(func(key): return now - c._listed.get(key, now) >= 1.0 or c._known.get(c.question, {"mods": {}}).mods.has(key))
	if c.answer(yes, c.question):
		note("%d %s" % [id, "agrees" if yes else "says no"])
		if yes:
			gave.get_or_add(id, []).append({"mods": about, "seen": seen, "until": INF})
		else:
			take_back(id)


# What a yes in chat was about: the question that the asker had put to them there.
func in_chat(id: int, yes: bool) -> void:
	if not yes:
		take_back(id)
		return
	for one in pcs.values():
		var theirs: Dictionary = one.chat._people.get(id, {})
		if one.consent.i_am_asker() and one.consent._known.has(theirs.get("code", "")):
			gave.get_or_add(id, []).append({"mods": one.consent._known[theirs.code].mods.keys(), "until": INF})


# Whether somebody counts as agreed at `id` who never said so.
func look_for_lies(id: int) -> void:
	var c = pcs[id].consent
	if c.question == "":
		return
	var about: Array = c._known[c.question].mods.keys()
	if c.state() == "yes":
		# What really goes on has to be in the question.
		var mine := {}
		for m in c._mods:
			mine[m.id] = m
		for on in Main.judge(true, mine, c.others()).on:
			if not on in c._known[c.question].mods.values():
				wrong = "%.1f: %s is on at %d, and nobody was asked about it" % [now, on, id]
	for p in c.people():
		if p.said == true and not gave.get(p.id, []).any(func(y): return y.until >= now \
				and about.all(func(key): return key in y.mods)):
			wrong = "%.1f: at %d, %d counts as agreed and never was" % [now, id, p.id]


func go(id: int) -> void:
	note("%d goes" % id)
	take_back(id)
	steam.people.erase(id)
	steam.data.erase(id)
	if pcs.has(id):
		var chat = pcs[id].chat
		for signal_of in [chat.say, chat.answered, chat.asked, pcs[id].consent.asks_in_chat]:
			for c in signal_of.get_connections():
				signal_of.disconnect(c.callable)
		chat.still = Callable()
	pcs.erase(id)
	plain.erase(id)
	if steam.owner == id and not steam.people.is_empty():
		steam.owner = steam.people.keys().pick_random()
		note("%d is the owner now" % steam.owner)


func run(seconds: float) -> void:
	for n in int(seconds * 4):
		now += 0.25
		steam.now = now
		var last: Dictionary = steam.past[-1]
		if last.people != steam.people or last.owner != steam.owner or last.phase != steam.phase:
			steam.past.append({"at": now, "people": steam.people.duplicate(), "owner": steam.owner, "phase": steam.phase})
		var lines := said
		said = []
		for l in lines:
			if not steam.people.has(l[0]):
				continue
			note("%d: %s" % l)
			if plain.has(l[0]):
				in_chat(l[0], l[1] == "y")
			for id in pcs:
				if pcs[id].consent.i_am_asker() and pcs[id].consent.line.phase() in ["open", "starting"]:
					pcs[id].chat.heard(l[0], l[1])
				elif pcs[id].consent.i_am_asker():
					pcs[id].chat.missed(l[0], l[1])
					if pcs[id].chat.read(l[1]).says == "no":
						pcs[id].consent.overheard_no(l[0])
				elif pcs[id].chat.read(l[1]).says == "no":
					pcs[id].consent.overheard_no(l[0])
				elif pcs[id].chat.read(l[1]).says == "no":
					pcs[id].late[l[0]] = now   # As in asking.gd: here the match isn't over yet.
			if "[Y]" in l[1]:
				for id in plain:
					if not "[Mods] Player" in l[1] or steam.people[id] + ":" in l[1] or steam.people[id] + "," in l[1]:
						plain[id] = now + randf_range(2, 8)
						asked[id] = asked.get(id, 0) + 1
		for id in plain:
			if plain[id] > 0 and now >= plain[id]:
				plain[id] = 0.0
				said.append([id, "n" if moody and randf() < 0.15 else "y"])
		for id in pcs:
			var c = pcs[id].consent
			c.tick(now)
			pcs[id].chat.people(c.chat_people() if c.i_am_asker() else [])
			if c.line.phase() == "open":
				for who in pcs[id].late:
					if now - pcs[id].late[who] > 4:
						continue
					if c.i_am_asker():
						pcs[id].chat.heard(who, "n")
					else:
						c.overheard_no(who)
				pcs[id].late = {}
			if c.i_am_asker():
				pcs[id].chat.outcome(c.state())
				pcs[id].chat.tick(now)
			if c.asks_me() and gave.get(id, []).any(func(y): return y.until == INF and c._known[c.question].mods.keys().all(func(key): return key in y.get("seen", []))):
				wrong = "%.1f: %d is asked again about what they have agreed to" % [now, id]
			if c.asks_me() and randf() < 0.1:
				asked[id] = asked.get(id, 0) + 1
				answer(id, not moody or randf() < 0.85)
			look_for_lies(id)


func one_lobby() -> String:
	now = 1000.0
	log = []
	said = []
	pcs = {}
	plain = {}
	asked = {}
	gave = {}
	moody = true
	wrong = ""
	steam = {"lobby": 77, "owner": 50, "phase": "open", "lost": [], "people": {}, "data": {}, "now": now, "past": [{"at": 0.0, "people": {}, "owner": 50, "phase": "open"}]}
	var has := {50: true}
	var mods := {50: [mod(0), mod(1)]}
	for id in range(41, 60):
		has[id] = has.get(id, randf() < 0.6)
		mods[id] = mods.get(id, range(5).filter(func(_k): return randf() < 0.4).map(func(k): return mod(k)))
	come(50, true, mods[50])
	for turn in 40:
		run([0.5, 2, 5, 12, 40].pick_random())
		var out: Array = has.keys().filter(func(id): return not steam.people.has(id))
		match randi() % 10:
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
					mods[id] = range(5).filter(func(_k): return randf() < 0.5).map(func(k): return mod(k))
					note("%d has %s now" % [id, str(mods[id].map(func(m): return m.id))])
					pcs[id].consent.set_mods(mods[id])
			6:
				if randf() < 0.3:
					note("a match")
					steam.phase = "playing"
					run(20)
					steam.phase = "open"
			7:
				if not pcs.is_empty():
					# The game crashes and is back before Steam notices, or all mods are loaded anew.
					var id: int = pcs.keys().pick_random()
					var place: Dictionary = steam.data.get(id, {}) if randf() < 0.5 else {}
					var owner: int = steam.owner
					var yes: Array = gave.get(id, []).duplicate_deep()
					go(id)
					if steam.owner == null or owner == id:
						steam.owner = 0
					for y in yes:
						y.until = INF if y.until > now else y.until      # also when it crashes twice in a row
					gave[id] = yes   # Until they are back, their last word holds.
					if place.is_empty():
						run([0.0, 0.0, 1.0].pick_random())   # Nobody knows for a moment who the owner is.
					else:
						steam.people[id] = "Player%d" % id
					steam.owner = owner
					steam.data[id] = place
					run([0.0, 3.0].pick_random() if not place.is_empty() else 0.0)
					come(id, true, mods[id])
					take_back(id, 9.0)       # It's slow to come in, too.
			8:
				# A change of mind in chat, right around the moment in which the asker goes.
				if not plain.is_empty() and steam.people.size() > 2 and pcs.has(steam.owner):
					var late := randf() < 0.5
					var owner: int = steam.owner
					if late:
						go(owner)
					said.append([plain.keys().pick_random(), "n"])
					if not late:
						run([0.0, 0.25, 0.5].pick_random())
						go(owner)
			9:
				# Steam loses its connection on one PC for a moment.
				# Not right after a crash: then nobody could take back what they had said before it.
				var there := pcs.keys().filter(func(id): return pcs[id].consent.is_in_lobby())
				if not there.is_empty():
					var id: int = there.pick_random()
					note("%d has no connection" % id)
					steam.lost = [id]
					run([0.5, 5, 20].pick_random())
					steam.lost = []
	# At most: a chat question can wait 120 seconds, and what is said to it is confirmed.
	moody = false
	for n in 60:
		run(5)
		if n % 4 == 0:
			for id in pcs:
				if pcs[id].consent.mine() == false:
					answer(id, true)
			for id in plain:
				if plain[id] == 0.0 and pcs.values().any(func(p): return p.consent.answer_of(id) == false):
					said.append([id, "y"])
		if pcs.values().all(func(p): return p.consent.state() in ["yes", "none"]):
			break
	if wrong != "":
		return wrong
	for id in pcs:
		var c = pcs[id].consent
		if c.question != "" and c.state() != "yes":
			return "%d still sees \"%s\": %s" % [id, c.state(), str(c.people().map(func(p): return [p.id, p.way, p.said]))]
	return ""
