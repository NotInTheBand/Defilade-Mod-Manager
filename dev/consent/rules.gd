extends SceneTree
# Tries the rules of consent.gd with several made-up PCs in one lobby. Needs nothing from the game.

const PARTS := "../../crates/dmm-core/lobby/"
const ALL := 140

class Line:                          # what lobby_line.gd is for one PC
	var steam: Dictionary            # shared: {lobby, owner, phase, people: {id: name}, data: {id: {}}}
	var id := 0
	var writes := 0
	func lobby() -> int: return 0 if steam.get("lost") == id else number()
	func number() -> int: return steam.lobby if steam.people.has(id) else 0
	func me() -> int: return id
	func owner() -> int: return steam.owner
	func next_host() -> int: return steam.get("seen_by_owner", steam.get("host", steam.owner)) if id == steam.owner else steam.get("host", steam.owner)
	func host() -> int: return steam.get("runs", next_host())
	func phase() -> String: return steam.phase
	func people() -> Array: return steam.people.keys().map(func(p): return {"id": p, "name": steam.people[p]})
	func mark_of(who: int, key: String) -> String: return steam.data.get(who, {}).get(key, "")
	func set_mark(key: String, value: String) -> void:
		if mark_of(id, key) != value:
			writes += 1
			steam.data.get_or_add(id, {})[key] = value

var Consent: GDScript
var steam := {}
var pcs := {}                        # id -> Consent
var now := 0.0
var failed := 0
var done := 0

func _init() -> void:
	Consent = GDScript.new()
	Consent.source_code = FileAccess.get_file_as_string(ProjectSettings.globalize_path("res://").path_join(PARTS + "consent.gd"))
	Consent.reload()
	everybody_agrees()
	who_is_asked_again()
	chat()
	asker_goes()
	strangers()
	what_is_missing()
	many_mods()
	different_labels()
	asker_comes_back()
	match_is_over()
	a_file_changes()
	runs_elsewhere()
	picked_pc_is_silent()
	coming_back()
	coming_back_with_chat()
	many_come_in()
	another_lobby()
	owner_starts_anew()
	no_connection()
	no_at_the_wrong_moment()
	mods_reloaded()
	at_random()
	a_mode_of_a_mod()
	a_mod_goes_and_comes_back()
	somebody_restarts()
	# A mistake in here ends a test early without a word.
	if done != ALL:
		failed += 1
	print("All good" if failed == 0 else "%d failed, %d of %d ran" % [failed, done, ALL])
	quit(1 if failed > 0 else 0)

func ok(what: String, good: bool) -> void:
	done += 1
	if not good:
		failed += 1
	print(("ok      " if good else "FAILED  ") + what)

func mod(id: String, kind := "host", asks := 1, files := "a") -> Dictionary:
	return {"id": id, "name": id.capitalize(), "version": "1.0", "print": files.sha256_text().left(12), "kind": kind, "asks": asks, "page": 7, "hint": ""}

func start(people: Array, with: Dictionary) -> void:
	steam = {"lobby": 77, "owner": people[0], "phase": "open", "people": {}, "data": {}}
	pcs = {}
	for p in people:
		come(p, with.get(p))

func come(id: int, mods) -> void:
	steam.people[id] = "Player %d" % id
	if mods != null:
		var line := Line.new()
		line.steam = steam
		line.id = id
		pcs[id] = Consent.new()
		pcs[id].line = line
		pcs[id].set_mods(mods)

func go(id: int) -> void:
	steam.people.erase(id)
	steam.data.erase(id)
	pcs.erase(id)

func run(seconds: float) -> void:
	for n in int(seconds / 0.1):
		now += 0.1
		for id in pcs:
			pcs[id].tick(now)

func says(id: int, yes: bool) -> bool:
	var good: bool = pcs[id].answer(yes, pcs[id].question)
	run(1)
	return good

func all_say(what: String) -> bool:
	return pcs.values().all(func(c): return c.state() == what)

func everybody_agrees() -> void:
	start([5, 3], {5: [mod("tanks")], 3: []})
	ok("nobody is asked in the first moment", not pcs[5].asks_me())
	run(2)
	ok("both are asked the same", pcs[5].question != "" and pcs[5].question == pcs[3].question and pcs[5].asks_me() and pcs[3].asks_me())
	ok("no answer is no yes", all_say("wait") and pcs[5].others()[0].agree == null)
	says(5, true)
	ok("one yes isn't enough", all_say("wait") and pcs[3].others()[0].agree == true)
	says(3, true)
	ok("everybody said yes", all_say("yes") and not pcs[5].asks_me())
	says(3, false)
	ok("a yes can be taken back", all_say("no"))
	says(3, true)
	ok("and given again", all_say("yes"))
	start([5, 3], {5: [mod("skins", "visual", 0)], 3: [mod("old", "never")]})
	run(2)
	ok("no question if nothing depends on it", all_say("none") and not pcs[5].asks_me() and pcs[5].rows().size() == 2)
	start([5], {5: [mod("tanks")]})
	run(8)
	ok("nobody is asked alone", pcs[5].state() == "none")
	ok("the lobby hears nothing new without a reason", pcs[5].line.writes == 3)

func who_is_asked_again() -> void:
	start([5, 3, 9], {5: [mod("tanks"), mod("rain")], 3: [], 9: []})
	run(2)
	for p in [5, 3, 9]:
		says(p, true)
	ok("three agree", all_say("yes"))
	go(9)
	run(1)
	ok("somebody leaves: still agreed", all_say("yes"))
	pcs[3].set_mods([mod("tanks")])
	run(1)
	ok("somebody catches up: still agreed", all_say("yes"))
	pcs[5].set_mods([mod("tanks")])
	run(1)
	ok("a mod goes: still agreed", all_say("yes"))
	pcs[5].set_mods([mod("tanks"), mod("snow")])
	run(2)
	ok("a new mod: asked again", all_say("wait") and pcs[5].asks_me() and pcs[3].asks_me())
	says(5, true)
	says(3, true)
	pcs[3].set_mods([mod("tanks", "host", 1, "b")])
	run(2)
	ok("other files of the same mod: asked again", all_say("wait"))
	says(5, true)
	says(3, true)
	pcs[5].set_mods([mod("tanks", "visual"), mod("snow")])
	run(2)
	ok("another label: asked again", all_say("wait"))
	says(5, true)
	says(3, true)
	come(9, [])
	pcs[5].tick(now + 1)
	pcs[3].tick(now + 1)
	ok("somebody comes in: the old yes is over at once", pcs[5].state() != "yes" and pcs[3].state() != "yes")
	run(4)
	ok("only they are asked", all_say("wait") and pcs[9].asks_me() and not pcs[5].asks_me() and not pcs[3].asks_me())
	go(9)
	run(2)
	ok("they go before anybody answered: the old yes holds again", all_say("yes"))
	come(9, [])
	run(3)
	says(9, true)
	steam.phase = "playing"
	run(2)
	ok("a match keeps the answers", all_say("yes"))
	come(2, [])
	run(2)
	ok("somebody comes in during it: over, and nobody is asked now", all_say("wait") and pcs.values().all(func(c): return not c.asks_me()))
	go(2)
	run(1)
	ok("gone again: what was agreed holds", all_say("yes"))
	steam.phase = "open"
	run(2)
	ok("after a match: nobody is asked again", all_say("yes") and pcs.values().all(func(c): return not c.asks_me()))
	says(3, false)
	ok("but everybody can still change their mind", all_say("no"))
	says(3, true)
	var old: String = pcs[5].question
	pcs[3].set_mods([mod("other")])
	run(1)
	ok("a press on a question that has changed doesn't count", not pcs[5].answer(true, old) and pcs[5].mine() == null)

func chat() -> void:
	start([5, 3, 8], {5: [mod("tanks"), mod("maps", "everyone")], 3: []})
	run(3)
	ok("whoever just came in is waited for", not pcs[5].asks_me() and pcs[5].chat_people().is_empty())
	run(5)
	ok("then the owner asks in chat", pcs[5].i_am_asker() and not pcs[3].i_am_asker() and pcs[5].chat_people().map(func(p): return p.id) == [8])
	says(5, true)
	says(3, true)
	ok("still waiting for the chat", all_say("wait") and pcs[3].others()[1].mods == null)
	pcs[5].heard_in_chat(8, "yes", pcs[5].question)
	run(1)
	ok("a yes in chat counts for everybody", all_say("yes"))
	pcs[5].set_mods([mod("tanks")])
	run(1)
	ok("and holds when a mod goes", all_say("yes"))
	pcs[5].heard_in_chat(8, "no", pcs[5].question)
	run(1)
	ok("a no in chat, too", all_say("no"))
	pcs[5].heard_in_chat(8, "", "")
	run(1)
	ok("and it can be taken back", all_say("wait"))
	pcs[3].heard_in_chat(8, "yes", pcs[3].question)
	run(1)
	ok("only the asker's word counts", all_say("wait"))
	pcs[5].set_mods([mod("maps", "everyone"), mod("untold", "")])
	run(2)
	ok("no question about mods that can't be on with them", all_say("none"))

func asker_goes() -> void:
	start([5, 3, 8], {3: [mod("tanks")], 8: []})
	steam.host = 3
	run(8)
	ok("an owner without the companion: the lowest number asks", pcs[3].i_am_asker() and pcs[8].asker() == 3)
	for p in [3, 8]:
		says(p, true)
	pcs[3].heard_in_chat(5, "yes", pcs[3].question)
	run(1)
	ok("the owner said yes in chat", all_say("yes"))
	start([5, 3, 8], {5: [mod("tanks")], 3: [mod("tanks")], 8: []})
	run(2)
	for p in [5, 3, 8]:
		says(p, true)
	go(5)
	steam.owner = 3
	run(1)
	ok("the asker goes: what was answered holds", all_say("yes") and pcs[3].i_am_asker())

func strangers() -> void:
	start([5, 3], {5: [mod("tanks")], 3: []})
	run(2)
	says(5, true)
	var line = pcs[3].line
	pcs.erase(3)
	for bad in ["y.", "y.000000000000", "yes", "y." + pcs[5].question + "0", "Y." + pcs[5].question, "x".repeat(8000)]:
		line.set_mark("dmm_said", bad)
		run(0.5)
		if pcs[5].state() != "wait":
			ok("not a yes: " + bad.left(20), false)
	var good := '["a","A","1","0123456789ab","host",1,0,""]'
	for bad in ["x", "{}", "[[1]]", "[1, 2]", "[[]]", "[%s,%s]" % [good, good], "[%s]" % good.replace("ab", "xy"), "[%s]" % good.replace("host", "boss"), "[%s]" % good.replace('"a"', '"a\\u202eb"'),
			"[%s]" % good.replace("1,0,", "null,0,"), "[".repeat(8000), "!"]:
		if Consent.unpack(bad) != null:
			ok("read a broken list: " + bad.left(40), false)
	ok("one good list is read", Consent.unpack("[%s]" % good) != null)
	line.set_mark("dmm_mods", "!")
	run(2)
	ok("nobody is asked about mods that can't be shown", not pcs[5].asks_me() and pcs[5].state() != "yes")
	ok("no hidden letters", Consent.plain("a\u202eb\nc\u200bd\u0301\u0301\u0301\u0301", 60) == "ab cd\u0301\u0301")
	ok("nor a name that looks like nothing", Consent.plain("\u2800\u3000\uffa0\u2003", 60) == "" and Consent.plain("a\u3000b", 60) == "a b")
	ok("no piles of other signs either", Consent.plain("ab" + "\u20dd".repeat(30) + "\u0e47".repeat(30), 60).length() == 4)
	ok("Thai, Arabic and Hebrew stay as they are", ["\u0e17\u0e35\u0e48\u0e19\u0e31\u0e48\u0e19", "\u0645\u064f\u062d\u064e\u0645\u0651\u064e\u062f", "\u05e9\u05c1\u05b8\u05dc\u05d5\u05b9\u05dd"].all(func(t): return Consent.plain(t, 60) == t))
	ok("a number that's too large", Consent.unpack("[%s]" % good.replace("1,0,", "1e300,1e300,"))[0].page == 10000000)

# The label isn't part of the files, so two players can have the same files and different labels.
# What runs has to be the same for both, and what the pop-up said.
func different_labels() -> void:
	var Main := GDScript.new()
	Main.source_code = FileAccess.get_file_as_string(ProjectSettings.globalize_path("res://").path_join(PARTS + "main.gd"))
	Main.reload()
	var runs := func(id: int) -> Array:
		var mine := {}
		for m in pcs[id]._mods:
			mine[m.id] = m
		return Main.judge(true, mine, pcs[id].others()).on.keys()
	for pair in [["everyone", "never"], ["", "never"], ["host", "never"], ["host", "everyone"], ["visual", ""]]:
		for same in [true, false]:
			start([5, 3], {5: [mod("maps", pair[0]), mod("tanks")], 3: [mod("maps", pair[1], 1, "a" if same else "b")]})
			run(2)
			says(5, true)
			says(3, true)
			var on: Array = ["maps"] if same and pair[1] != "never" else []
			ok("\"%s\" here and \"%s\" there%s: the same runs at both" % [pair[0], pair[1], "" if same else ", with other files"],
				all_say("yes") and runs.call(5) == on + ["tanks"] and runs.call(3) == on)
	start([5, 3], {5: [mod("maps", "host")], 3: [mod("maps", "never")]})
	run(2)
	ok("no question about a mod that somebody's copy keeps out", all_say("none") and not pcs[5].asks_me())
	start([5, 3], {5: [mod("maps", "everyone")], 3: [mod("maps", "")]})
	run(2)
	says(5, true)
	says(3, true)
	ok("needed by everyone and nobody said are treated alike", runs.call(5) == ["maps"] and runs.call(3) == ["maps"])

# The game may run the match on another player's PC than the owner's.
# START named a PC that didn't answer. The game of whoever pressed it picks another one from then on,
# and tells nobody.
func picked_pc_is_silent() -> void:
	start([5, 3, 9], {5: [mod("tanks")], 3: []})
	steam.host = 9
	run(8)
	ok("on a PC without the companion nobody is asked", pcs[5].kept_off() and pcs[3].kept_off())
	steam.seen_by_owner = 5
	run(2)
	ok("the owner's game knows better who runs the match", not pcs[3].kept_off() and pcs[3].asks_me() and pcs[5].asks_me())
	for nonsense in ["", "-1", "77777", "x", "9".repeat(400)]:
		steam.data[5].dmm_host = nonsense
		pcs[3].tick(now + 0.3)
		if not pcs[3].kept_off():
			ok("nonsense in that mark doesn't count: " + nonsense.left(9), false)
	ok("without that mark a PC looks for itself", pcs[3].kept_off())
	run(2)
	steam.owner = 3
	steam.erase("seen_by_owner")
	run(2)
	ok("and only the owner's mark counts", pcs[3].kept_off() and pcs[5].kept_off())

func runs_elsewhere() -> void:
	start([5, 3, 8], {5: [mod("tanks")], 3: []})
	run(8)
	ok("the owner's PC runs the match", pcs[5].runs_on() == {"id": 5, "name": "Player 5", "me": true, "can": true} and pcs[5].i_lead() and not pcs[3].i_lead())
	for p in [5, 3]:
		says(p, true)
	var heard := []
	pcs[5].changed.connect(func(): heard.append(1))
	steam.host = 3
	run(1)
	ok("another PC is news, but no reason to ask again", heard.size() == 1 and pcs[5].runs_on().id == 3 and pcs[5].mine() == true)
	steam.host = 8
	run(1)
	ok("somebody without the companion can't run mods, so nobody is asked", pcs[5].runs_on().can == false and pcs[3].kept_off() and all_say("none") and not pcs[3].asks_me())
	steam.host = 5
	run(1)
	ok("elsewhere everybody is asked, and what was said holds", not pcs[3].kept_off() and all_say("wait") and pcs[3].mine() == true)
	pcs[5].heard_in_chat(8, "yes", pcs[5].question)
	steam.phase = "playing"
	steam.runs = 5
	steam.host = 8
	run(1)
	ok("in a match it doesn't matter who would run the next one", all_say("yes"))
	steam.phase = "open"
	go(8)
	run(1)
	ok("somebody who left runs nothing", pcs[5].runs_on() == null)
	steam.erase("host")
	run(1)
	ok("back to the owner", pcs[3].runs_on().id == 5)

func asker_comes_back() -> void:
	start([5, 3, 8], {5: [mod("tanks")], 3: [mod("tanks")]})
	run(8)
	for p in [5, 3]:
		says(p, true)
	pcs[5].asked_in_chat([8], pcs[5].question)
	run(1)
	steam.owner = 3
	run(1)
	ok("another asker knows who has read the question", pcs[3].was_asked(8) == pcs[3].question and pcs[3].mine() == true)
	steam.owner = 5
	run(1)
	pcs[5].heard_in_chat(8, "yes", pcs[5].question)
	run(1)
	steam.owner = 3
	run(1)
	ok("another asker takes over the answers from chat", pcs[3].i_am_asker() and all_say("yes"))
	pcs[3].heard_in_chat(8, "no", pcs[3].question)
	run(1)
	steam.owner = 5
	run(1)
	ok("the first asker is back: the no holds, not their old yes from chat", pcs[5].i_am_asker() and all_say("no"))
	pcs[5].heard_in_chat(8, "yes", pcs[5].question)
	run(1)
	pcs[3].overheard_no(8)
	go(5)
	steam.owner = 3
	run(1)
	ok("a no that the asker didn't pass on before leaving isn't lost", pcs[3].i_am_asker() and all_say("no"))

func match_is_over() -> void:
	start([5, 3], {5: [mod("tanks")], 3: []})
	run(2)
	for p in [5, 3]:
		says(p, true)
	for n in 3:
		steam.phase = "playing"
		run(2)
		if n == 1:
			steam.owner = 3          # Whoever asks may change meanwhile.
		steam.phase = "open"
		run(5)
	ok("a yes holds for every match in this lobby", all_say("yes") and not pcs[3].asks_me() and not pcs[5].asks_me())
	pcs[5].set_mods([mod("tanks", "host", 1, "b")])
	run(3)
	ok("but not for other files", all_say("wait") and pcs[3].asks_me() and pcs[5].asks_me())
	pcs[5].set_mods([mod("tanks")])
	steam.lobby = 78
	steam.data = {}
	run(4)
	ok("and not in the next lobby", all_say("wait") and pcs[3].asks_me() and pcs[5].asks_me())

# On Windows, a file is gone for a moment while a newer one takes its place.
func a_file_changes() -> void:
	var Main := GDScript.new()
	Main.source_code = FileAccess.get_file_as_string(ProjectSettings.globalize_path("res://").path_join(PARTS + "main.gd"))
	Main.reload()
	var main = Main.new()
	var file := OS.get_temp_dir().path_join("dmm-rules-%d.battle" % OS.get_process_id())
	FileAccess.open(file + ".tmp", FileAccess.WRITE).store_string('{"state": "good"}')
	ok("the battle finds the new word before it has its name", main._read(file) == {"state": "good"})
	main._word_file = file
	main._drop_word()
	ok("and nothing once it is taken back", main._read(file) == {})
	main.free()

func what_is_missing() -> void:
	start([5, 3, 9], {5: [mod("maps", "everyone"), mod("tanks"), mod("untold", "")], 3: [mod("untold", "", 1, "b")], 9: [mod("maps", "everyone", 1, "c"), mod("own", "")]})
	run(2)
	var of := func(id): return pcs[id].missing().map(func(m): return m.id)
	ok("what everybody needs is missing", of.call(3) == ["maps", "untold", "own"])
	ok("the owner's files come first", pcs[9].missing()[0].print == mod("maps").print and of.call(5) == ["own"])
	steam.host = 9
	run(1)
	ok("whose PC runs the match needs what runs there, too", of.call(9) == ["maps", "tanks", "untold"] and of.call(3) == ["maps", "untold", "own"])
	steam.erase("host")
	run(1)
	ok("and nobody else does", of.call(9) == ["maps", "untold"])
	ok("each mod once, with both versions", pcs[3].rows().size() == 4 and pcs[3].rows()[0].versions.size() == 2)

func many_mods() -> void:
	var lots := []
	for n in 45:
		lots.append(mod("a_mod_with_a_long_id_%d" % n))
	ok("45 mods fit", Consent.unpack(Consent.pack(lots)).size() == 45 and Consent.pack(lots).length() <= 3500)
	for n in 100:
		lots.append(mod("another_mod_with_a_long_id_%d" % n))
	start([5, 3], {5: lots, 3: []})
	run(2)
	ok("too many: no yes possible", Consent.pack(lots) == "!" and pcs[3].state() != "yes" and not pcs[3].asks_me() and not pcs[5].asks_me())

# Somebody drops out of the lobby and comes back, with the same mods. The others have agreed to exactly
# that already, so only whoever left is asked once more.
func coming_back() -> void:
	start([5, 3, 9], {5: [mod("tanks")], 3: [], 9: [mod("rain")]})
	run(2)
	for p in [5, 3, 9]:
		says(p, true)
	for n in 3:
		go(9)
		run(3)
		come(9, [mod("rain")])
		run(3)
	ok("back again with a mod: only whoever left is asked", pcs[9].asks_me() and not pcs[5].asks_me() and not pcs[3].asks_me() and all_say("wait"))
	says(9, true)
	ok("and with their yes everybody has agreed", all_say("yes"))
	go(9)
	run(2)
	come(9, [mod("rain"), mod("snow")])
	run(3)
	ok("back with another mod: everybody is asked", pcs.values().all(func(c): return c.asks_me()))
	go(9)
	run(2)
	come(9, [mod("rain")])
	run(3)
	ok("back without it: what was agreed holds", not pcs[5].asks_me() and not pcs[3].asks_me())
	says(5, false)
	go(9)
	run(2)
	come(9, [mod("rain")])
	run(3)
	says(9, true)
	ok("a no isn't asked about again either", not pcs[5].asks_me() and pcs[5].mine() == false and all_say("no"))
	go(9)
	run(2)
	says(5, true)
	come(9, [mod("rain")])
	run(3)
	says(9, true)
	ok("a yes without that mod isn't one with it", pcs[5].mine() != true and not all_say("yes"))
	says(5, true)
	ok("until they say so", all_say("yes"))
	says(3, false)
	go(9)
	run(2)
	come(9, [mod("rain")])
	run(3)
	says(9, true)
	ok("a yes that was taken back doesn't return", pcs[3].mine() != true and not all_say("yes"))

# The user's choice: whoever joins is asked, the others only about another mod.
func many_come_in() -> void:
	start([1, 2], {1: [mod("tanks")], 2: []})
	run(2)
	says(1, true)
	says(2, true)
	for id in range(3, 21):
		come(id, [mod("hud", "", 0), mod("cheat", "never")] if id % 2 else [mod("tanks")])
		run(1.5)
		if pcs[1].asks_me() or pcs[2].asks_me() or not pcs[id].asks_me() or pcs[1].state() == "yes" or pcs[id].state() == "yes":
			ok("only number %d is asked" % id, false)
		says(id, true)
	ok("20 people, everybody was asked once", all_say("yes") and pcs.size() == 20)
	come(21, [mod("own", "", 1), mod("maps", "everyone")])
	run(8)
	ok("somebody brings mods that can't be on: only they are asked", pcs[21].asks_me() and pcs.keys().all(func(id): return id == 21 or not pcs[id].asks_me()))
	says(21, true)
	pcs[1].set_mods([mod("tanks"), mod("maps", "everyone")])
	run(8)
	ok("now the owner has one of them: it's asked, but not where it was in the list", pcs[2].asks_me() and not pcs[21].asks_me() and pcs[2].news().mods == ["Maps"])
	come(22, [mod("snow")])
	run(8)
	ok("then somebody brings another mod: everybody is asked", pcs.values().all(func(c): return c.asks_me()))

	start([1, 2], {1: [mod("tanks")], 2: []})
	var asked_after := 0.0
	for id in range(3, 21):
		come(id, null)
		run(4)
		if asked_after == 0.0 and pcs[1].asks_me() and pcs[2].asks_me():
			asked_after = (id - 2) * 4.0
	ok("one after the other comes in without the companion: nobody waits for the last", asked_after > 6.0 and asked_after <= 20.0)

# The same with somebody who is asked in chat: chat_consent.gd as asking.gd runs it.
func coming_back_with_chat() -> void:
	var Chat := GDScript.new()
	Chat.source_code = FileAccess.get_file_as_string(ProjectSettings.globalize_path("res://").path_join(PARTS + "chat_consent.gd"))
	Chat.reload()
	start([5, 3, 8], {5: [mod("tanks")], 3: []})
	var chat = Chat.new()
	var asker = pcs[5]
	var lines := []
	chat.still = func(code: String) -> bool: return asker.still(code)
	chat.say.connect(func(text: String) -> void: lines.append(text))
	chat.answered.connect(func(id: int, said: String, code: String) -> void: asker.heard_in_chat(id, said, code))
	asker.asks_in_chat.connect(func(code: String) -> void:
		chat.people(asker.chat_people())
		chat.question(code, asker.rows() if code != "" else []))
	var pass_time := func(seconds: float) -> void:
		for n in int(seconds * 2):
			run(0.5)
			chat.people(asker.chat_people())
			chat.tick(now)
			if not chat._sent.is_empty():
				chat.heard(5, chat._sent.text)
	pass_time.call(25)
	chat.heard(8, "y")
	says(5, true)
	says(3, true)
	ok("agreed, one of them in chat", all_say("yes"))
	go(3)
	pass_time.call(10)
	come(3, [])
	var before := lines.size()
	pass_time.call(60)
	says(3, true)
	ok("back again: nobody in chat is asked a second time", all_say("yes") and lines.size() == before)
	chat.heard(8, "n")
	run(1)
	ok("a no in chat after that", all_say("no"))
	chat.heard(8, "y")
	run(1)
	ok("and a yes", all_say("yes"))

# A host leaves and opens a new lobby. There, nobody is asked in chat about what was on in the old one.
func another_lobby() -> void:
	start([5, 8], {5: [mod("tanks")]})
	var told := []
	pcs[5].asks_in_chat.connect(func(code: String) -> void: told.append(code))
	run(8)
	ok("the chat hears of a question", told.size() == 1 and told[0] != "")
	pcs[5].set_mods([])
	steam.lobby = 78
	steam.data = {}
	run(8)
	ok("and in the next lobby that there is none", told.size() == 2 and told[1] == "")

# The owner's game crashes and is back before Steam has noticed, or DefiladeSE loads all mods anew.
func owner_starts_anew() -> void:
	start([5, 3, 8], {5: [mod("tanks")], 3: [], 8: []})
	run(2)
	for id in [5, 3, 8]:
		says(id, true)
	pcs.erase(5)
	run(3)
	come(5, [mod("tanks")])
	run(3)
	ok("back after a crash: only the owner is asked", all_say("wait") and pcs[5].asks_me() and not pcs[3].asks_me() and not pcs[8].asks_me())
	says(5, true)
	ok("and all have agreed again", all_say("yes"))
	pcs.erase(5)
	steam.data.erase(5)
	come(5, [mod("tanks")])
	pcs[5].tick(now)
	run(4)
	ok("the same after all mods were loaded anew", all_say("wait") and pcs[5].asks_me() and not pcs[3].asks_me() and not pcs[8].asks_me())

# They had agreed to both mods, one goes, they look again and say no, and at that moment it's back.
func no_at_the_wrong_moment() -> void:
	start([5, 3], {5: [mod("tanks"), mod("rain")], 3: []})
	run(2)
	says(3, true)
	pcs[5].set_mods([mod("tanks")])
	run(2)
	var seen: String = pcs[3].question
	pcs[5].set_mods([mod("tanks"), mod("rain")])
	pcs[5].tick(now + 1)
	ok("a no to a question that just changed isn't heard as a no to the new one", not pcs[3].answer(false, seen))
	run(1)
	ok("but it ends the yes from before", pcs[3].mine() != true)

# "Reload mods" takes the companion away for a moment, with all it wrote.
func mods_reloaded() -> void:
	start([5, 3], {5: [mod("tanks")], 3: []})
	run(20)
	says(5, true)
	says(3, true)
	pcs.erase(3)
	steam.data.erase(3)
	run(2)
	ok("somebody whose mods are being reloaded isn't asked in chat", pcs[5].chat_people().is_empty() and pcs[5].state() != "yes")
	come(3, [])
	run(2)
	ok("they get the pop-up again, and nobody else does", pcs[3].asks_me() and pcs[5].mine() == true)

# Steam loses its connection for a moment. The game stays in the lobby, but nobody is in its list.
func no_connection() -> void:
	start([5, 3, 8], {5: [mod("tanks")], 3: []})
	run(8)
	says(5, true)
	says(3, true)
	pcs[5].heard_in_chat(8, "yes", pcs[5].question)
	run(1)
	steam.lost = 5
	run(10)
	ok("no connection: nothing is agreed, and nobody is asked", pcs[5].state() == "none" and not pcs[5].asks_me())
	steam.lost = 0
	run(1)
	ok("back again: all answers still count", all_say("yes"))
	steam.lost = 5
	run(40)
	steam.lost = 0
	run(8)
	ok("but not after a long time", pcs[5].state() == "wait" and pcs[5].asks_me())

# People come, go, change mods and answer. "yes" may only ever be there if everybody who is in said
# yes to at least these mods, together in one question, since they last said no.
func at_random() -> void:
	seed(4)
	var apart := []
	var bad := 0
	var yes := 0
	for game in 25:
		start([5, 3], {5: [mod("m0")], 3: []})
		var agreed := {}             # id -> the mods of every yes since the last no
		for turn in 80:
			var who: int = pcs.keys().pick_random()
			match randi() % 10:
				0:
					var id := randi_range(1, 9)
					if not steam.people.has(id):
						come(id, [mod("m%d" % (randi() % 3))] if id < 8 else null)
				1:
					if randi() % 4 == 0:
						who = steam.people.keys().pick_random()
					if pcs.size() > 2 or not pcs.has(who):
						go(who)
						agreed.erase(who)
						if who == steam.owner:
							steam.owner = steam.people.keys().pick_random()
				2:
					pcs[who].set_mods(range(randi() % 3).map(func(n): return mod("m%d" % n, "host", 1, ["a", "a", "a", "b"].pick_random())))
				3:
					steam.phase = "playing" if steam.phase == "open" and randi() % 3 == 0 else "open"
				4:
					run(1.5)
					if pcs[who].question != "" and pcs[who].answer(false, pcs[who].question):
						agreed.erase(who)
				_:
					run(1.5)
					for id in pcs:
						if pcs[id].asks_me():
							pcs[id].answer(true, pcs[id].question)
							agreed.get_or_add(id, []).append(pcs[id].all_mods().map(Consent._key))
						if pcs[id].i_am_asker() and steam.phase == "open":
							for p in pcs[id].chat_people():
								if pcs[id].question != "" and pcs[id].answer_of(p.id) == null:
									pcs[id].heard_in_chat(p.id, "yes", pcs[id].question)
									agreed.get_or_add(p.id, []).append(pcs[id].all_mods().map(Consent._key))
			run(1)
			for id in pcs:
				if pcs[id].state() == "yes":
					yes += 1
					for p in steam.people:
						if not agreed.get(p, []).any(func(there): return pcs[id].all_mods().filter(Consent._waits).all(func(m): return Consent._key(m) in there)):
							bad += 1
			if turn % 5 > 0:
				continue
			run(7)                   # It takes a while until everybody knows who has no companion.
			var said := {}
			for id in pcs:
				said[pcs[id].state()] = true
			if said.size() > 1:
				apart.append([game, turn, steam.duplicate(true), pcs.keys().map(func(p): return [p, pcs[p].state(), pcs[p]._round])])
	ok("%d times agreed at random, never without everybody's yes" % yes, bad == 0 and yes > 1000)
	ok("and all of them see the same", apart.is_empty())
	if not apart.is_empty():
		print(apart.size(), " ", apart[0])

# Gods Eye View in The Scenario Box: a question of its own, whatever else is asked in the same lobby.
func a_mode_of_a_mod() -> void:
	var box := mod("scenario_box", "host", 0)
	var eye := mod("scenario_box/gods_eye")
	var rain := mod("rain")
	start([5, 3, 8], {5: [box, rain], 3: []})
	run(8)
	says(5, true)
	says(3, true)
	pcs[5].heard_in_chat(8, "yes", pcs[5].question)
	run(1)
	ok("everybody agreed to a mod", all_say("yes"))
	var older: String = pcs[5].question
	pcs[5].set_mods([box, rain, eye])
	run(8)
	ok("that is no yes to the mode, although the Box was in the list", all_say("wait") and pcs[3].asks_me() and pcs[5].question != older)
	pcs[5].heard_in_chat(8, "yes", older)
	run(1)
	ok("a late yes from chat to the older question isn't one either", pcs[5].people().all(func(p): return p.said != true))
	says(5, true)
	says(3, false)
	pcs[5].heard_in_chat(8, "yes", pcs[5].question)
	run(1)
	ok("one no", all_say("no"))
	pcs[5].set_mods([box, rain])
	run(3)
	says(3, true)
	pcs[5].heard_in_chat(8, "yes", pcs[5].question)
	run(1)
	ok("the host does without the mode, and the mod can still be on", all_say("yes"))
	pcs[5].set_mods([box, rain, eye])
	run(8)
	ok("wanted again: whoever said no hasn't said yes to it since", not all_say("yes") and pcs[3].mine() != true)
	start([5, 3], {5: [box, eye], 3: []})
	run(8)
	says(5, true)
	says(3, true)
	ok("everybody agreed to the mode", all_say("yes"))
	pcs[5].set_mods([box, eye, rain])
	run(3)
	ok("that is no yes to a mod", all_say("wait") and pcs[3].asks_me())
	pcs[5].set_mods([mod("scenario_box", "host", 0, "b"), mod("scenario_box/gods_eye", "host", 1, "b")])
	run(3)
	ok("nor to the mode of another version", all_say("wait"))


func a_mod_goes_and_comes_back() -> void:
	start([5, 3, 8], {5: [mod("tanks"), mod("rain")], 3: []})
	run(8)
	says(5, true)
	says(3, true)
	pcs[5].heard_in_chat(8, "yes", pcs[5].question)
	run(1)
	pcs[5].set_mods([mod("tanks")])
	run(2)
	pcs[5].set_mods([mod("tanks"), mod("rain")])
	run(2)
	ok("a mod is turned off and on again: still agreed", all_say("yes"))
	pcs[5].set_mods([mod("tanks")])
	run(1)
	pcs[5].set_mods([mod("tanks"), mod("rain", "host", 1, "b")])
	run(2)
	ok("but not with other files", all_say("wait") and pcs[3].news() == {"mods": [], "changed": ["Rain"], "gone": []})
	start([5, 3], {5: [mod("tanks"), mod("rain")], 3: []})
	run(2)
	says(5, true)
	says(3, false)
	pcs[5].set_mods([mod("tanks")])
	run(2)
	ok("a mod goes after a no: it still counts, and they are shown the question again", all_say("no") and pcs[3].asks_me() and not pcs[5].asks_me() and pcs[3].news().gone == ["Rain"])
	says(3, true)
	ok("and can agree to the rest", all_say("yes") and not pcs[3].asks_me())
	come(9, [])
	pcs[5].set_mods([mod("tanks"), mod("snow")])
	run(3)
	ok("it says what is new", all_say("wait") and pcs[3].news() == {"mods": ["Snow"], "changed": [], "gone": []})
	start([5, 3, 9], {5: [mod("tanks"), mod("rain")], 3: [], 9: []})
	run(2)
	for p in [5, 3, 9]:
		says(p, true)
	pcs[5].set_mods([mod("tanks")])
	for id in [5, 3]:
		pcs[id].look()
	ok("those who see a change first don't take their yes from those who see it later", pcs[9].state() == "yes" and all_say("yes"))
	says(3, false)
	pcs[5].set_mods([])
	pcs[3].look()
	ok("nor does a no become a yes", pcs[9].state() != "yes")
	start([5, 3], {5: [mod("tanks")], 3: []})
	run(2)
	says(3, true)
	says(5, true)
	run(10)
	var asked := 0
	var before := false
	for n in 4:
		pcs[5].set_mods(range(n + 2).map(func(i): return mod("m%d" % i)))
		for i in 12:
			run(0.25)
			var now: bool = pcs[3].asks_me() and not pcs[3].still_filling()
			asked += 1 if now and not before else 0
			before = now
	run(5)
	ok("one question after somebody turned on four mods, not four", asked == 0 and pcs[3].asks_me() and not pcs[3].still_filling())
	pcs[5].set_mods([mod("tanks")])
	run(1)
	for n in 12:
		pcs[5].set_mods([mod("tanks"), mod("n%d" % n)])
		run(2)
	ok("but not later and later", not pcs[3].still_filling())



func somebody_restarts() -> void:
	start([5, 3, 9], {5: [mod("tanks")], 3: [], 9: []})
	run(2)
	for p in [5, 3, 9]:
		says(p, true)
	go(9)
	run(1)
	ok("somebody who just leaves isn't expected back", pcs[5].away().is_empty())
	pcs[3].going_to_restart()
	run(0.7)
	go(3)
	run(1)
	ok("the others hear that somebody is restarting", pcs[5].away() == [{"id": 3, "name": "Player 3"}] and pcs[5].others().is_empty())
	come(3, null)
	run(12)
	ok("whose mods may still be loading, so they aren't asked in chat", pcs[5].people().all(func(p): return p.way != "chat"))
	steam.people.erase(3)
	run(0.2)
	come(3, [])
	run(3)
	ok("until they are back. Then only they are asked", pcs[5].away().is_empty() and pcs[5].mine() == true and pcs[3].asks_me() and not pcs[5].asks_me())
	says(3, true)
	ok("and everybody agrees again", all_say("yes"))
	pcs[3].going_to_restart()
	run(0.7)
	go(3)
	run(290)
	var still: int = pcs[5].away().size()
	run(20)
	ok("nobody is expected for ever", still == 1 and pcs[5].away().is_empty())
	pcs[5].going_to_restart()
	steam.lobby = 78
	run(1)
	ok("another lobby knows nothing of it", pcs[5].away().is_empty())
