extends RefCounted
# Three players who change their mods at random, in the lobby and during matches: on and off under F9,
# all loaded again, other files, and now and then a manager that brings its list up to date. Whoever is
# asked agrees. After each round of that, nobody may be left waiting, the lobby has to show what really
# runs, and a mod that everybody needs runs at all of them or at nobody.

const PEOPLE := [21, 22, 23]
const ROUNDS := 5

var main: Node
var me := 0
var port := 0
var put := ""                        # the example that writes the manager's list
var log := []
var bad := 0
var seen := {}

func play() -> void:
	for arg in OS.get_cmdline_user_args():
		if arg.begins_with("--me="):
			me = int(arg.trim_prefix("--me="))
		if arg.begins_with("--seed="):
			seed(int(arg.trim_prefix("--seed=")) * 100 + me)
			port = 24800 + int(arg.trim_prefix("--seed="))
		if arg.begins_with("--put="):
			put = arg.trim_prefix("--put=")
	main._lobby().enter(main.sync.path_join("steam"), me, PEOPLE[0])
	if not await together("in"):
		return
	for n in ROUNDS:
		await change(randf_range(1, 6), true)
		await calm("%d lobby" % n, n)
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
	print("matches seen: %s" % [seen.keys()])
	if bad > 0:
		print("\n".join(PackedStringArray(log)))

func note(what: String) -> void:
	log.append("%8d %d %s" % [Time.get_ticks_msec(), me, what])

func check(what: String, good: bool, about = "") -> void:
	if not good:
		bad += 1
		note("FAILED " + what)
	main._check(what + ("" if good else ": %s" % str(about)), good)

func file(id: String) -> String:
	return (main._mods().path_join(id) if there(id) else off_at(id)).path_join("main.gd")

# The things a player can do, in any order. In between they answer.
func change(seconds: float, asked: bool) -> void:
	var end := Time.get_ticks_msec() + seconds * 1000
	while Time.get_ticks_msec() < end:
		var id: String = ["everywhere", "looks", "hosted", "differs", "refuses"].pick_random()
		match randi() % 9:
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
				var text := FileAccess.get_file_as_string(file(id)).trim_suffix("# other\n")
				var other := randf() < 0.3
				note("%s has %s files" % [id, "other" if other else "the usual"])
				FileAccess.open(file(id), FileAccess.WRITE).store_string(text + ("# other\n" if other else ""))
			5:
				note("the manager looks")
				OS.execute(put, [main._mods().get_base_dir(), "refresh"])
			6, 7:
				if there(id):
					take_out(id)
				else:
					put_in(id)
			8:
				if randf() < 0.4:
					note("the helper itself off")
					main.se.set_mod_enabled("dmm_lobby", false)
					await main._until(func(): return false, randf_range(0.02, 1.5))
					main.se.set_mod_enabled("dmm_lobby", true)
		if asked:
			answer()
		await main._until(func(): return false, randf_range(0.02, 0.8))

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
	OS.execute(put, [main._mods().get_base_dir(), "refresh"])

func put_in(id: String) -> void:
	note("%s loaded" % id)
	DirAccess.rename_absolute(off_at(id), main._mods().path_join(id))
	OS.execute(put, [main._mods().get_base_dir(), "refresh"])
	var dir: String = main._mods().path_join(id)
	var manifest: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(dir.path_join("mod.json")))
	manifest.merge({"id": id, "name": id, "version": "0.1.0", "author": "", "description": "", "priority": 100, "depends": [], "entry": "main.gd"})
	main.se.mods[id] = {"id": id, "dir": dir, "manifest": manifest, "status": "pending", "error": "", "script": null, "instance": null, "api": null, "nodes": []}
	main.se.mod_order.append(id)
	main.se._load_single_mod(main.se.mods[id])
	main.se.mods_changed.emit()

func answer() -> void:
	if main._consent().asks_me():
		note("agrees")
		main._consent().answer(true, main._consent().question)

func running() -> Dictionary:
	var out := {}
	for id in main.se.mod_order:
		if main.se.mods[id].status == "loaded" and not id.begins_with("dmm_"):
			out[id] = true
	return out

func calm(what: String, _n: int) -> void:
	note("calm")
	OS.execute(put, [main._mods().get_base_dir(), "refresh"])
	await together(what)
	var done := func() -> bool:
		answer()
		return main._consent().state() in ["yes", "none"]
	check(what + ": nobody is left waiting", await main._until(done, 15.0), [main._consent().state(), main._consent().people()])
	await main._until(func(): answer(); return false, 1.5)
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
	for id in ["everywhere", "differs"]:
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
