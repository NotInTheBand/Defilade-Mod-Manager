extends RefCounted
# Three players who change their mods at random, in the lobby and during matches: on and off under F9,
# all loaded again, other files, leaving and coming back, and now and then a manager that brings its
# list up to date. They press what they like in the pop-up, and agree when it gets quiet. After each
# round of that, nobody may be left waiting, the lobby has to show what really runs, and a mod that
# everybody needs runs at all of them or at nobody.

const PEOPLE := [21, 22, 23]
const ROUNDS := 3
const OTHER := "# other\n"
const BROKEN := "func (\n"            # as after a slip in an editor: it does not load

var main: Node
var me := 0
var port := 0
var put := ""                        # the example that writes the manager's list
var log := []
var bad := 0
var seen := {}
var ids := []                       # of all mods that were there at the start
var was_open := false

func play() -> void:
	for arg in OS.get_cmdline_user_args():
		if arg.begins_with("--me="):
			me = int(arg.trim_prefix("--me="))
		if arg.begins_with("--seed="):
			seed(int(arg.trim_prefix("--seed=")) * 100 + me)
			port = 24800 + int(arg.trim_prefix("--seed="))
		if arg.begins_with("--put="):
			put = arg.trim_prefix("--put=")
	ids = main.se.mods.keys().filter(func(id): return not id.begins_with("dmm_"))
	main._lobby().enter(main.sync.path_join("steam"), me, PEOPLE[0])
	if not await together("in"):
		return
	for n in ROUNDS:
		await change(randf_range(2, 12), true)
		await calm("%d lobby" % n, n)
		if randf() < 0.5:
			var one: String = ids.pick_random()
			if main.se.mods.has(one):
				note("%s just before the start" % one)
				main.se.set_mod_enabled(one, main.se.mods[one].status != "loaded")
			await main._until(func(): return false, randf_range(0.0, 1.5))
		if me == PEOPLE[0]:
			main.net.host(port)
			main._lobby().phase("ready")
			await together("%d up" % n)
		else:
			await together("%d up" % n)
			main.net.join("steam", port)
		await main._until(func(): return main._state() in ["good", "bad"], 6.0)
		tell("%d match" % n, {"state": main._state(), "on": main._helper()._on.keys()})
		await together("%d in" % n)
		same("%d match begins" % n, n, "match")
		check("%d match: what everybody had agreed to runs, whatever somebody changed just before" % n, main._state() in ["good", "off"], main._helper()._why)
		seen["%s with %d on" % [main._state(), main._helper()._on.size()]] = true
		await change(randf_range(0, 3), false)
		await main._until(func(): return false, 4.0)
		note("later: %s %s %s %s" % [main._state(), main._helper()._where(), main._consent().state(), main._helper()._why])
		tell("%d later" % n, {"state": main._state(), "on": main._helper()._on.keys()})
		await together("%d changed" % n)
		same("%d match goes on" % n, n, "later")
		await together("%d ends" % n)
		main.net.stop()
		if me == PEOPLE[0]:
			main._lobby().phase("open")
		await main._until(func(): return main._state() == "off", 5.0)
		await together("%d over" % n)
	main._lobby().leave()
	print("\n".join(PackedStringArray(log)))
	print("matches seen: %s" % [seen.keys()])

func note(what: String) -> void:
	log.append("%8d %d %s" % [Time.get_ticks_msec(), me, what])

func check(what: String, good: bool, about = "") -> void:
	if not good:
		bad += 1
		note("FAILED " + what)
		# Whoever waits for the others would only make it longer.
		print("\n".join(PackedStringArray(log)))
		main._check(what + ": %s" % str(about), false)
		main.get_tree().quit(1)
	main._check(what + ("" if good else ": %s" % str(about)), good)

func file(id: String) -> String:
	return (main._mods().path_join(id) if there(id) else off_at(id)).path_join("main.gd")

# The things a player can do, in any order. In between they answer.
func change(seconds: float, asked: bool) -> void:
	var end := Time.get_ticks_msec() + seconds * 1000
	while Time.get_ticks_msec() < end:
		var id: String = ids.pick_random()
		match randi() % 14:
			0, 1, 2:
				if not main.se.mods.has(id):
					continue
				var on: bool = main.se.mods[id].status != "loaded"
				note("%s %s" % [id, "on" if on else "off"])
				main.se.set_mod_enabled(id, on)
			3:
				note("loads all again")
				main.se.reload_all_mods()
			4:
				var text := FileAccess.get_file_as_string(file(id)).trim_suffix(OTHER).trim_suffix(BROKEN)
				var end_of: String = ["", "", "", "", OTHER, OTHER, BROKEN].pick_random()
				note("%s has %s files" % [id, {"": "the usual", OTHER: "other", BROKEN: "broken"}[end_of]])
				FileAccess.open(file(id), FileAccess.WRITE).store_string(text + end_of)
			5:
				note("the manager looks")
				refresh()
			6, 7:
				if there(id):
					take_out(id)
				elif main.se.mods.has(id):
					note("%s put back by hand" % id)
					DirAccess.rename_absolute(off_at(id), main._mods().path_join(id))
				else:
					put_in(id)
			8:
				if randf() < 0.4:
					note("the helper itself off")
					main.se.set_mod_enabled("dmm_lobby", false)
					await main._until(func(): return false, randf_range(0.02, 1.5))
					main.se.set_mod_enabled("dmm_lobby", true)
			9:
				if asked and me != PEOPLE[0] and randf() < 0.5:
					await leave_and_come_back()
			10:
				if main.se.mods.has(id):
					note("%s on and off, fast" % id)
					for n in randi_range(3, 15):
						main.se.set_mod_enabled(id, main.se.mods[id].status != "loaded")
						await main._until(func(): return false, randf_range(0.0, 0.2))
			12:
				if asked and me == PEOPLE[0]:
					note("starts, and stops at once")
					main.net.host(port)
					main._lobby().phase("ready")
					await main._until(func(): return false, randf_range(0.0, 2.0))
					main.net.stop()
					main._lobby().phase("open")
			13:
				if asked:
					await sort()
			11:
				if there(id):
					note("%s: the folder is moved away by hand" % id)
					DirAccess.make_dir_recursive_absolute(off_at("").trim_suffix("/"))
					DirAccess.rename_absolute(main._mods().path_join(id), off_at(id))
		if asked:
			answer()
		await main._until(func(): return false, randf_range(0.02, 0.8))

# On Steam, what a player had written beside them is gone with them.
func leave_and_come_back() -> void:
	note("leaves")
	var lobby = main._lobby()
	lobby.leave()
	await main._until(func(): return false, randf_range(0.3, 4.0))
	note("comes back")
	lobby.link.mine = {"name": "Player %d" % me}
	lobby.link.write(me, lobby.link.mine)
	lobby.lobby = 9
	was_open = false

# The manager leaves a helper alone that isn't exactly its own, and ours is changed a little for this.
func refresh() -> void:
	var at: String = main._mods().path_join("dmm_lobby")
	var was: String = FileAccess.get_md5(at.path_join("lobby.json"))
	for step in ["ours", "tried"]:
		for file in ["main.gd", "asking.gd"]:
			DirAccess.copy_absolute(main._mods().get_base_dir().path_join(step).path_join(file), at.path_join(file))
		if step == "ours":
			OS.execute(put, [main._mods().get_base_dir(), "refresh"])

	if FileAccess.get_md5(at.path_join("lobby.json")) != was:
		note("the list is new")

func there(id: String) -> bool:
	return DirAccess.dir_exists_absolute(main._mods().path_join(id))

func off_at(id: String) -> String:
	return main._mods().get_base_dir().path_join("mods_disabled").path_join(id)

# What the manager and dmm_live do together for Take out and Load now.
func take_out(id: String) -> void:
	note("%s taken out" % id)
	main.se.set_mod_enabled(id, false)
	main.se.config.disabled_mods.erase(id)
	main.se.mods.erase(id)
	main.se.mod_order.erase(id)
	main.se.mods_changed.emit()
	DirAccess.make_dir_recursive_absolute(off_at("").trim_suffix("/"))
	DirAccess.rename_absolute(main._mods().path_join(id), off_at(id))
	refresh()

func put_in(id: String) -> void:
	note("%s loaded" % id)
	DirAccess.rename_absolute(off_at(id), main._mods().path_join(id))
	refresh()
	var dir: String = main._mods().path_join(id)
	var manifest: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(dir.path_join("mod.json")))
	manifest.merge({"id": id, "name": id, "version": "0.1.0", "author": "", "description": "", "priority": 100, "depends": [], "entry": "main.gd"})
	main.se.mods[id] = {"id": id, "dir": dir, "manifest": manifest, "status": "pending", "error": "", "script": null, "instance": null, "api": null, "nodes": []}
	main.se.mod_order.append(id)
	main.se._load_single_mod(main.se.mods[id])
	main.se.mods_changed.emit()

# What dmm_live does to put mods in the order of a normal start: some go out for a moment and come back.
func sort() -> void:
	var some := running().keys()
	some.shuffle()
	some = some.slice(0, randi_range(2, 4))
	note("put in order: %s" % [some])
	var helper := GDScript.new()
	helper.source_code = "extends Node\nvar sorting_until := 0\n"
	helper.reload()
	var live: Node = helper.new()
	live.sorting_until = Time.get_ticks_msec() + 10000
	var had: Dictionary = main._helper()._mods
	main.se.mods["dmm_live"] = {"id": "dmm_live", "dir": "", "manifest": {}, "status": "loaded", "error": "", "script": helper, "instance": live, "api": null, "nodes": []}
	var records := {}
	for id in some:
		records[id] = main.se.mods[id]
		main.se.unload_mod(id)
		main.se.mods.erase(id)
		main.se.mod_order.erase(id)
		await main._until(func(): return false, randf_range(0.0, 0.8))
	check("nobody hears of mods that are out for a moment", main._helper()._mods == had, [had.keys(), main._helper()._mods.keys()])
	for id in some:
		records[id].merge({"status": "pending", "error": "", "script": null, "instance": null, "api": null, "nodes": []}, true)
		main.se.mods[id] = records[id]
		main.se.mod_order.append(id)
		main.se._load_single_mod(records[id])
	live.sorting_until = 0
	main.se.mods_changed.emit()
	main.se.mods.erase("dmm_live")
	live.free()

# With the buttons of the pop-up, as a player does. `calm`: they want to play now, so they agree. Before
# that they press anything. Whoever wants to agree has to find a way in the window, or it's a dead end.
func answer(calm := false) -> void:
	var page = main._helper()._asking._page
	var chip: bool = page._chip.visible
	if not page.is_open():
		was_open = false
		if chip and main._consent().question != "" and (main._consent().mine() != true if calm else randf() < 0.1):
			note("opens it by hand: %s" % page._chip.text)
			page._chip.pressed.emit()
		return
	if not was_open:
		was_open = true
		note("it opens: %s %s" % [page._chip.text, page._news.text])
		# A question once more has to say what is new, or it looks as if the answer was lost.
		var before: Array = main._consent()._mine
		if not page._by_hand and not before.is_empty():
			check("asked again only for a reason", page._news.visible, main._consent().news())
	var can := [page._yes, page._yes, page._yes, page._no, page._later].filter(func(b): return b.visible and not b.disabled)
	var button = page._later if can.is_empty() else can.pick_random()
	if calm:
		button = page._yes if page._yes.visible else page._later
	if not button.disabled and (calm or randf() < 0.3):
		note("presses %s" % button.text)
		button.pressed.emit()

func window() -> Dictionary:
	var page = main._helper()._asking._page
	return {"open": page.is_open(), "yes": [page._yes.visible, page._yes.disabled], "chip": page._chip.text if page._chip.visible else "", "hold": page._hold, "asks": main._consent().asks_me(),
		"calm": main._consent().is_calm(), "filling": main._consent().still_filling(), "off": page._is_put_off(), "busy": page._is_busy(), "about": page._about.text}

func running() -> Dictionary:
	var out := {}
	for id in main.se.mod_order:
		if main.se.mods[id].status == "loaded" and not id.begins_with("dmm_"):
			out[id] = true
	return out

# So that they have the same again, or in the end hardly anything would be left to run.
func everything_back() -> void:
	note("puts everything back")
	for id in ids:
		var text := FileAccess.get_file_as_string(file(id)).trim_suffix(OTHER).trim_suffix(BROKEN)
		FileAccess.open(file(id), FileAccess.WRITE).store_string(text)
		if not there(id) and main.se.mods.has(id):
			DirAccess.rename_absolute(off_at(id), main._mods().path_join(id))
		elif not there(id):
			put_in(id)
		if main.se.mods[id].status != "loaded":
			main.se.set_mod_enabled(id, true)
	main.se.reload_all_mods()

func calm(what: String, n: int) -> void:
	note("calm")
	if n % 2 == 1:
		everything_back()
	refresh()
	await together(what)
	var done := func() -> bool:
		answer(true)
		return main._consent().state() in ["yes", "none"]
	check(what + ": nobody is left waiting", await main._until(done, 15.0), [main._consent().state(), main._consent().people().map(func(p): return [p.id, p.way, p.said]), window()])
	await main._until(func(): answer(true); return false, 1.5)
	check(what + ": and it stays so", main._consent().state() in ["yes", "none"], main._consent().people())
	check(what + ": the lobby shows what runs here", main._consent()._people[me].mods.map(func(m): return m.id) == running().keys(), [main._consent()._people[me].mods, running()])
	await together(what + " calm")

func tell(what: String, about: Dictionary) -> void:
	about["mods"] = main._helper()._mods
	about["runs"] = running().keys()
	var path: String = main.sync.path_join("%s %d.json" % [what, me])
	FileAccess.open(path + ".tmp", FileAccess.WRITE).store_string(JSON.stringify(about))
	DirAccess.rename_absolute(path + ".tmp", path)

func same(what: String, n: int, which: String) -> void:
	var all := PEOPLE.map(func(id): return JSON.parse_string(FileAccess.get_file_as_string(main.sync.path_join("%d %s %d.json" % [n, which, id]))))
	check(what + ": all decided the same", all.all(func(a): return (a.state == "good") == (all[0].state == "good")), all.map(func(a): return a.state))
	for id in ids.filter(func(id): return not id in ["hosted", "looks", "refuses"]):
		var on := all.map(func(a): return id in a.on)
		check("%s: %s runs at all or at nobody" % [what, id], on.all(func(o): return o == on[0]), on)
		if on[0]:
			check("%s: %s is the same everywhere" % [what, id], all.all(func(a): return id in a.runs and a.mods[id].print == all[0].mods[id].print))
	for a in all:
		for id in a.on:
			check("%s: only what is there" % what, id in a.runs and id != "refuses", [id, a.runs])

func together(what: String) -> bool:
	main._say("%s %d" % [what, me])
	var good: bool = await main._until(func(): return PEOPLE.all(func(id): return FileAccess.file_exists(main.sync.path_join("%s %d" % [what, id]))), 40.0)
	if not good:
		check("all are there: " + what, false)
	return good
