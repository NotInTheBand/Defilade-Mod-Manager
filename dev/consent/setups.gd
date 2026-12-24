extends SceneTree
# Tries players whose set-ups differ: other versions of the manager, hundreds of mods, odd names. With the rules
# of consent.gd and the decision in main.gd, on several made-up PCs. Needs nothing from the game.

const PARTS := "../../crates/dmm-core/lobby/"

class Line:                          # what lobby_line.gd is for one PC
	var steam: Dictionary
	var id := 0
	func lobby() -> int: return 77 if steam.people.has(id) else 0
	func number() -> int: return lobby()
	func me() -> int: return id
	func owner() -> int: return 5
	func host() -> int: return owner()
	func next_host() -> int: return steam.get("next", owner())
	func phase() -> String: return "open"
	func people() -> Array: return steam.people.keys().map(func(p): return {"id": p, "name": steam.people[p]})
	func mark_of(who: int, key: String) -> String: return steam.data.get(who, {}).get(key, "")
	func set_mark(key: String, value: String) -> void: steam.data.get_or_add(id, {})[key] = value

var Consent := part("consent.gd")
var Main := part("main.gd")
var steam := {}
var pcs := {}
var now := 0.0
var failed := 0

func _init() -> void:
	many()
	odd_ids()
	alone()
	other_asks()
	names()
	slow_steam()
	order()
	loaders()
	settings()
	at_random()
	print("All good" if failed == 0 else "%d failed" % failed)
	quit(1 if failed > 0 else 0)

func part(name: String) -> GDScript:
	var made := GDScript.new()
	made.source_code = FileAccess.get_file_as_string(ProjectSettings.globalize_path("res://").path_join(PARTS + name))
	made.reload()
	return made

func ok(what: String, good: bool) -> void:
	if not good:
		failed += 1
	print(("ok      " if good else "FAILED  ") + what)

func mod(id: String, kind := "", asks := 1, files := "a") -> Dictionary:
	return {"id": id, "name": id.capitalize(), "version": "1.0", "print": files.sha256_text().left(12), "kind": kind, "asks": asks, "page": 107, "hint": ""}

func start(with: Dictionary) -> void:
	steam = {"people": {}, "data": {}}
	pcs = {}
	for p in with:
		steam.people[p] = "Player %d" % p
		var line := Line.new()
		line.steam = steam
		line.id = p
		pcs[p] = Consent.new()
		pcs[p].line = line
		pcs[p].set_mods(with[p])
	run(3)

func run(seconds: float) -> void:
	for n in int(seconds / 0.1):
		now += 0.1
		for id in pcs:
			pcs[id].tick(now)

func agree() -> bool:
	for id in pcs:
		pcs[id].answer(true, pcs[id].question)
	run(1)
	return pcs.values().all(func(c): return c.state() == "yes")

# What runs there, worked out by the same function as in a match.
func on(id: int, mods: Array = pcs[id]._mods) -> Array:
	var main = Main.new()
	for m in mods:
		main._mods[m.id] = m
		main._asked[m.id] = m
	var out: Array = main._judge_shown(pcs[id], pcs[id].others()).get("on", {}).keys()
	main.free()
	out.sort()
	return out

func many() -> void:
	for n in [40, 60, 100, 150, 250]:
		var lots := []
		for i in n:
			lots.append(mod("some_mod_or_other_%d" % i, "", 1 if i % 10 == 3 else 0, str(i)))
		start({5: lots, 3: lots})
		ok("%d mods at both: they can agree, and the same runs" % n, pcs[3].asks_me() and agree() and on(5) == on(3) and on(3).size() == n / 10)
		var said: Dictionary = pcs[3].people()[0]
		ok("  and it says how many weren't listed: %d" % said.more, said.more + pcs[3].rows().size() == n)
		ok("  what they answer about has a name", pcs[3].rows().filter(pcs[3].depends).all(func(m): return m.name != m.id))
	start({5: range(90).map(func(i): return mod("one_that_asks_%d" % i)), 3: []})
	ok("more that ask than fit: no yes to what isn't shown", not pcs[3].asks_me() and not agree())

func odd_ids() -> void:
	for id in ["x".repeat(120), " space", "a\u200bb", "战场模组", "Größer & schöner", "a|b`c\"d"]:
		start({5: [mod("tanks"), mod(id)], 3: [mod("tanks"), mod(id)]})
		ok("a mod called %s doesn't keep others off" % JSON.stringify(id.left(20)), pcs[3].asks_me() and agree() and "tanks" in on(5) and on(5) == on(3))

func other_asks() -> void:
	start({5: [mod("tanks"), mod("rain", "", 0)], 3: [mod("tanks"), mod("rain", "", 1)]})
	agree()
	ok("one manager sees the question in a mod, an older one doesn't: the same runs", on(5) == on(3))

	start({5: [mod("tanks"), mod("rain", "", 1)], 3: [mod("tanks"), mod("rain", "", 3)]})
	agree()
	ok("nor does it if only one of them sees that our answer doesn't reach it", on(5) == ["tanks"] and on(3) == ["tanks"])

# Some mods look at the connection themselves. No answer changes them.
func alone() -> void:
	start({5: [mod("demo", "", 3)], 3: [mod("demo", "", 3)]})
	ok("nobody is asked for a mod that doesn't hear the answer", pcs[3].state() == "none" and not pcs[3].asks_me() and pcs[3].rows().size() == 1)

func names() -> void:
	start({5: [], 3: [], 8: []})
	steam.people = {5: "you", 3: "", 8: "\u200b"}
	run(1)
	ok("nobody is called like this player, or nothing", pcs[3].people().map(func(p): return p.name) == ["\"you\"", "A player", "A player"])

func order() -> void:
	var clash := func(id: String, with: Array, kind := "") -> Dictionary: return mod(id, kind).merged({"clashes": with})
	var a: Dictionary = clash.call("a", ["b"])
	var b: Dictionary = clash.call("b", ["a"])
	var c: Dictionary = clash.call("c", [])
	start({5: [a, b, c], 3: [b, c, a], 8: [c, a, b]})
	ok("clashing mods in another order: the owner and that player hear of it, nobody else", pcs[5].other_order() == [{"who": 3, "mods": ["a", "b"]}]
		and pcs[3].other_order() == [{"who": 5, "mods": ["b", "a"]}] and pcs[8].other_order() == [])
	ok("  and can agree all the same", agree())
	steam.next = 3
	run(1)
	ok("if the match runs on another player's PC, that one counts", pcs[3].other_order().map(func(o): return o.who) == [5, 8] and pcs[8].other_order().map(func(o): return o.who) == [3])
	start({5: [clash.call("a", ["b"], "host"), b], 3: [b, clash.call("a", ["b"], "host")]})
	ok("not if one of them only runs at the host", pcs[5].other_order() == [] and pcs[3].other_order() == [])

func loaders() -> void:
	start({5: [mod("tanks")], 3: [mod("tanks")], 8: [mod("tanks")]})
	pcs[5].loader = "1.10.0"
	pcs[3].loader = "1.9.4"
	pcs[8].loader = ""
	run(1)
	ok("an older DefiladeSE: only that player hears of it", pcs[3].newer_loader() == "1.10.0" and pcs[5].newer_loader() == "" and pcs[8].newer_loader() == "")
	ok("  and can agree all the same", agree())
	for odd in ["9", "9.9.9.9", "9.9.x", "-9.9.9", "+9.9.9", "99999.99999.99999", "9..9", "[b]9.9.9"]:
		steam.data[5]["dmm_se"] = odd
		pcs[5].loader = odd
		run(1)
		ok("  \"%s\" is no version" % odd, pcs[3].newer_loader() == "")

class Loader extends Node:           # DefiladeSE with one mod and its settings
	var registered_settings := {"rain": [{"key": "much", "type": "int", "default": 3}, {"key": "on", "type": "bool", "default": true},
		{"key": "go", "type": "action", "default": false}, {"key": "name", "type": "string", "default": ""}]}
	var config := {"mod_settings": {"rain": {"much": 3, "on": true, "name": "a"}}}

func settings() -> void:
	var asking := part("asking.gd")
	var fresh := Loader.new()
	var before: Dictionary = asking.settings_of(fresh)
	fresh.config = JSON.parse_string('{"mod_settings": {"rain": {"on": true, "much": 3.0, "name": "b", "go": 1, "old": 5}}}')
	ok("the same settings, new or read from the file, give the same letters", before.rain.length() == 6 and asking.settings_of(fresh) == before)
	fresh.config = {}
	ok("  also if nothing was ever saved", asking.settings_of(fresh) == before)
	fresh.config = {"mod_settings": {"rain": {"much": 4.0}}}
	ok("  and another number gives others", asking.settings_of(fresh).rain != before.rain and asking.settings_of(null) == {})
	fresh.free()
	start({5: [mod("rain"), mod("tanks", "host", 1, "b")], 3: [mod("rain"), mod("tanks", "host", 1, "b")], 8: [mod("rain", "", 1, "c")]})
	agree()
	for id in pcs:
		pcs[id].settings = {"rain": "aaaaaa" if id != 3 else "bbbbbb", "tanks": "%06d" % id}
	run(1)
	var other := func(id: int, which: String) -> Array: return pcs[id].other_settings({"id": which})
	ok("other settings: both hear of it, not whoever has other files", other.call(3, "rain") == [5] and other.call(5, "rain") == [3] and other.call(8, "rain") == [])
	ok("  not for a mod that only runs at the host", other.call(3, "tanks") == [])
	ok("  the yes still counts", pcs[3].state() == "yes")
	pcs[3].settings = pcs[5].settings
	run(1)
	ok("  and it goes once they are the same", other.call(3, "rain") == [] and other.call(5, "rain") == [])
	for odd in ["x", "a".repeat(5000), "[b]"]:
		steam.data[5]["dmm_set"] = odd
		pcs[3].look()
	ok("  nonsense changes nothing", other.call(3, "rain") == [])

class Slow extends Node:             # Steam, giving back what was written only when told to
	var my_id := 3
	var data := {}
	var sent := []
	func member_data(_lobby: int, _id: int, key: String) -> String: return data.get(key, "")
	func set_member_data(_lobby: int, key: String, value: String) -> void: sent.append([key, value])
	func arrive() -> void:
		for one in sent:
			data[one[0]] = one[1]
class Lobby extends Node:
	var lobby := 7

func slow_steam() -> void:
	var line = part("lobby_line.gd").new()
	var link := Slow.new()
	line._link = link
	line._lb = Lobby.new()
	for n in 10:
		line.set_mark("dmm", "2")
	ok("on a slow connection, the same isn't written again and again", link.sent == [["dmm", "2"]])
	link.arrive()
	line.set_mark("dmm", "2")
	line.set_mark("dmm", "y")
	line.set_mark("dmm", "2")
	link.arrive()
	ok("an answer that is taken back at once is taken back for the others too", link.data.dmm == "2" and link.sent.size() == 3)
	line._lb.lobby = 8
	link.data = {}
	line.set_mark("dmm", "2")
	ok("another lobby starts anew", link.sent.size() == 4)
	line._lb.free()
	link.free()

# Everything mixed. Whatever each of them has, a mod that everybody needs is on for all or for none, and what is on
# anywhere was shown to everybody as waiting for their answer.
func at_random() -> void:
	seed(11)
	var bad := {}
	var agreed := 0
	var ran := 0
	var ids := range(12).map(func(n): return "m%d" % n) + ["odd\u200b", "x".repeat(130), "模组", " edge"]
	for game in 300:
		var with := {}
		var lots: int = [0, 0, 0, 0, 80].pick_random()
		var labels := {}
		for id in ids:
			labels[id] = ["", "", "everyone", "host", "visual", "never"].pick_random()
		for p in [5, 3, 8].slice(0, randi_range(2, 3)):
			with[p] = range(lots).map(func(n): return mod("filler_with_a_name_%d" % n, "", 0))
			for id in ids:
				if randf() < 0.8:
					var kind: String = labels[id] if randf() < 0.9 else ["", "everyone", "host", "visual", "never"].pick_random()
					with[p].insert(randi_range(0, with[p].size()), mod(id, kind, [0, 1, 1, 1, 2, 3].pick_random(), ["a", "a", "a", "a", "b"].pick_random()))
		start(with)
		if not agree():
			if pcs[5].state() != "none":
				bad["nobody could agree"] = game
			continue
		agreed += 1
		var on_at := {}
		for p in pcs:
			on_at[p] = on(p, with[p])
			ran += on_at[p].size()
		# What the pop-up lists under "If everyone agrees" is on then, and nothing else that asks. Where the
		# versions differ in whether they ask, it only says that it can't be told.
		for p in pcs:
			for row in pcs[p].rows():
				if row.here and row.versions.all(func(v): return v.asks == row.versions[0].asks) \
						and (pcs[p].depends(row) and not pcs[p].lacks(row)) != (row.id in on_at[p]):
					bad["the pop-up says something else than what happens"] = [game, row]
		for p in pcs:
			for id in on_at[p]:
				for q in pcs:
					var row: Array = pcs[q].rows().filter(func(r): return r.id == id)
					if row.is_empty() or not pcs[q].depends(row[0]):
						bad["on without being asked about"] = [game, id]
					elif row[0].kind in ["", "everyone"] and not id in on_at[q]:
						bad["on at one and off at another"] = [game, id]
	ok("%d lobbies at random, %d agreed, %d mods on: the same for all of them %s" % [300, agreed, ran, bad], bad.is_empty() and agreed > 200 and ran > 1000)
