extends "res://window.gd"
# What the pop-up says when players' set-ups differ, and whether it fits on other screens.
# Needs a screen, or xvfb-run.

func run() -> void:
	LOBBY.i = lobby
	var own := mod("rain", "Heavy Rain", "0.9", "everyone", 1)
	own.print = "0123456789ab"
	var quiet := range(150).map(func(n): return mod("quiet_%d" % n, "A mod that never asks %d" % n, "1", "", 0))
	asking.set_mods([mod("tanks", "More Tanks", "1.4", "host", 1), own, mod("demo", "Demo", "2", "", 3)])
	var hers := [mod("tanks", "More Tanks", "1.4", "host", 1), mod("rain", "Heavy Rain", "0.9", "everyone", 1)]
	theirs.set_mods(hers)
	lobby.members = {ANA: {"name": "Ana"}, ME: {"name": "NotInTheBand"}}
	lobby.owner_id = ANA
	lobby.lobby = 3
	await wait(4.0)
	ok("asks", page.is_open() and not page._yes.disabled)
	ok("the same number on other files: it says so, and what to do", "although the version number is the same" in words() and "get it again from its page" in words())
	ok("a mod that looks at the connection itself has a place of its own", "Decide for themselves".to_lower() in words().to_lower())
	ok("in one sentence", "Ana\u2069 has version 0.9; you have version 0.9." in words())
	await picture("other-files")
	theirs.set_mods(hers + quiet)
	await wait(1.5)
	ok("and what the list had no room for is counted", "that the list has no room for" in words())
	var tanks := mod("tanks", "More Tanks", "1.4", "everyone", 1)
	var rain := mod("rain", "Heavy Rain", "0.9", "everyone", 1)
	theirs.set_mods([tanks, rain])
	asking.set_mods([rain.merged({"clashes": ["tanks"]}), tanks.merged({"clashes": ["rain"]})])
	await wait(2.0)
	ok("clashing mods that load in another order", "Heavy Rain and More Tanks change the same things, and \u2068Ana\u2069 loads them the other way round." in words())
	await picture("other-order")
	asking.set_mods([tanks, rain])
	asking.consent.loader = "1.1.3"
	theirs.loader = "1.3.0"
	await wait(2.0)
	ok("an older DefiladeSE", "Your DefiladeSE is version 1.1.3, and somebody here has 1.3.0." in words())
	await picture("other-loader")
	theirs.loader = "1.1.3"
	asking._next_settings = INF      # this DefiladeSE has none of its own
	asking.consent.settings = {"rain": "aaaaaa"}
	theirs.settings = {"rain": "bbbbbb"}
	await wait(2.0)
	ok("other settings", "Ana\u2069 has other settings for it than you" in words())
	await picture("other-settings")
	theirs.settings = {"rain": "aaaaaa"}
	theirs.set_mods(hers + quiet)
	await wait(1.0)
	# Steam Deck, 4:3, very wide, and a screen on which everything is drawn larger.
	for size: Vector3 in [Vector3(1280, 800, 1), Vector3(1024, 768, 1), Vector3(3440, 1440, 1), Vector3(3840, 2160, 2), Vector3(1920, 1080, 1.5), Vector3(1280, 800, 1.5)]:
		get_window().size = Vector2i(int(size.x), int(size.y))
		get_window().content_scale_factor = size.z
		await wait(0.4)
		var room := page._root.size as Vector2
		var box: Rect2 = page._pane.get_global_rect()
		var buttons := [page._yes, page._no, page._later].map(func(b): return b.get_global_rect())
		ok("fits %d x %d, drawn at %.1f" % [size.x, size.y, size.z], Rect2(Vector2.ZERO, room).encloses(box) and buttons.all(func(b): return box.encloses(b)) and page._scroll.size.y >= 60)

func words() -> String:
	return "\n".join(page._list.find_children("*", "Label", true, false).map(func(l): return l.text))
