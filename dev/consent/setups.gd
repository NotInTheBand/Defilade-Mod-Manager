extends SceneTree
# Tries players whose set-ups differ: other versions of the manager, hundreds of mods, odd names. With the rules
# of consent.gd and the decision in main.gd, on several made-up PCs. Needs nothing from the game.

const PARTS := "../../crates/dmm-core/lobby/"

class Line:                          # what lobby_line.gd is for one PC
	var steam: Dictionary
	var id := 0
	func lobby() -> int: return 77 if steam.people.has(id) else 0
	func me() -> int: return id
	func owner() -> int: return 5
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

func on(id: int) -> Array:
	var mine := {}
	for m in pcs[id]._mods:
		mine[m.id] = m
	var out: Array = Main.judge(true, mine, pcs[id].others()).get("on", {}).keys()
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
