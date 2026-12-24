extends "res://clumsy.gd"
# Clicks, keys and lobbies at random for SECONDS (40 unless told otherwise) from SEED. Whatever
# happens, nothing under the pop-up may be pressed through it, a yes has to come from a press on
# Agree, all of it has to be in the window, and there has to be a way to answer.

const NAMES := ["Ana", "Bo", "Cy", "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW", "晴れ"]

var others := {}                     # id -> their consent.gd
var ground: Button                   # everything of the game under the pop-up
var agreed := []                     # which mods were on the screen at each press on Agree since the last no
var shut_at := 0.0
var was_open := false
var lost_since := 0.0
var wrong_since := 0.0
var over_since := 0.0
var problems := {}
var log_of := []
var presses := 0
var catchup: Node                    # the real window for missing mods

func now() -> float:
	return Time.get_ticks_msec() / 1000.0

func bad(what: String) -> void:
	if not problems.has(what):
		problems[what] = true
		ok(what + " after " + " / ".join(log_of.slice(-14)), false)

func run() -> void:
	theirs = null
	RenderingServer.render_loop_enabled = false    # nobody looks, and it takes most of the time
	var seed_of := int(OS.get_environment("SEED")) if OS.has_environment("SEED") else 1
	seed(seed_of)
	ground = Button.new()
	ground.set_anchors_preset(Control.PRESET_FULL_RECT)
	ground.focus_mode = Control.FOCUS_NONE
	add_child(ground)
	move_child(ground, 1)
	ground.pressed.connect(func() -> void:
		if was_open or now() - shut_at < 0.3:
			bad("a click went through"))
	LOBBY.i = lobby
	api.se = Se.new()
	api.se._mod_menu = Menu.new()
	api.se.add_child(api.se._mod_menu)
	add_child(api.se)
	catchup = api.load_script("catchup.gd").new()
	catchup.setup(api, asking)
	add_child(catchup)
	page._yes.pressed.connect(func() -> void:
		presses += 1
		agreed.append(files(asking.consent.rows())))
	page._no.pressed.connect(func() -> void:
		if asking.consent.mine() == true and not page.is_open():
			bad("a no didn't count")
		if asking.consent.mine() == false:
			agreed = [])
	come(ANA)
	lobby.members[ME] = {"name": "NotInTheBand"}
	lobby.owner_id = ANA
	lobby.lobby = 1
	var seconds := float(OS.get_environment("SECONDS")) if OS.has_environment("SECONDS") else 40.0
	var end := now() + seconds
	var turns := 0
	while now() < end:
		turns += 1
		await step()
		if turns % 12 == 0:
			await agree_all()
		await wait([0.0, 0.0, 0.05, 0.05, 0.1, 0.3, 1.2].pick_random())
	ok("%d things at random with %d times Agree, seed %d" % [turns, presses, seed_of], problems.is_empty())

# Now and then everybody calms down and says yes, and it has to come out as one.
func agree_all() -> void:
	log_of.append("calm")
	lobby.lobby = maxi(lobby.lobby, 1)
	lobby.state = "open"
	api.in_match = false
	asking.aside(false)
	catchup.close()
	api.se._mod_menu._is_open = false
	chat.release_focus()
	for id in lobby.members.keys():
		if id != ME and not others.has(id):
			go(id)
	if lobby.members.size() < 2:
		come(140)
	lobby.owner_id = lobby.members.keys()[-1]
	var c = asking.consent
	var good := await until(func():
		for o in others.values():
			o.answer(true, o.question)
		if c.question != "" and c.mine() != true:
			if page.is_open():
				tap(page._yes)
			else:
				tap(page._chip)
		return c.state() in ["yes", "none"], 9.0)
	if not good:
		bad("no way to everybody's yes")

func come(id: int) -> void:
	lobby.members[id] = {"name": NAMES.pick_random()}
	if randi() % 6 > 0:
		var c = api.load_script("consent.gd").new()
		c.line = Line.new()
		c.line.link = link
		c.line.lb = lobby
		c.line.id = id
		c.set_mods(some())
		others[id] = c

func go(id: int) -> void:
	lobby.members.erase(id)
	link.data.erase(id)
	others.erase(id)

func files(rows: Array) -> Array:
	var out := []
	for row in rows:
		for v in row.versions:
			out.append(row.id + v.print)
	return out

func some() -> Array:
	return range([1, 1, 2, 3, 30].pick_random()).map(func(n): return mod("m%d" % (n + randi() % 3 * 100), "Mod with a name %d" % n, "1", ["host", "visual", "everyone", "", "never"].pick_random(), randi() % 3))

func step() -> void:
	var what := randi() % 27
	log_of.append(str(what) + ("*" if page.is_open() else ""))
	match what:
		0:
			if lobby.members.size() < 9:
				come(randi_range(100, 130))
		1:
			var who: int = lobby.members.keys().pick_random()
			if who != ME and lobby.members.size() > 2:
				go(who)
				if lobby.owner_id == who:
					lobby.owner_id = lobby.members.keys()[0]
		2: asking.set_mods(some())
		3:
			if not others.is_empty():
				others.values().pick_random().set_mods(some())
		4:
			lobby.state = ["open", "open", "open", "starting", "starting", "ready", "playing"].pick_random()
			api.in_match = lobby.state == "playing"
		5: get_window().size = [Vector2i(1280, 720), Vector2i(1600, 900), Vector2i(800, 600), Vector2i(2560, 1440)].pick_random()
		6: asking.aside(randi() % 3 == 0)
		7: page.notification(NOTIFICATION_APPLICATION_FOCUS_IN)
		8:
			if randi() % 4 == 0:
				lobby.lobby = [0, 1, 2].pick_random()
		9: chat.grab_focus()
		10: type("h")
		11, 12: key([KEY_ESCAPE, KEY_TAB, KEY_ENTER, KEY_LEFT, KEY_END, KEY_SPACE].pick_random())
		13, 14, 15:
			await until(func(): return page.is_open() and page._yes.is_visible_in_tree() and not page._yes.disabled, 2.5)
			tap(page._yes)
		16: tap(page._no)
		17: tap(page._later)
		18, 19: tap(page._chip)
		20:
			var place := Vector2(randf() * 1200, randf() * 700)
			click_at(place)
		22: OS.delay_msec([50, 400].pick_random())
		23: api.se._mod_menu._is_open = randi() % 3 == 0
		24:
			press(KEY_ESCAPE, true)      # let go somewhere else
		25:
			for b in [[JOY_BUTTON_DPAD_LEFT, JOY_BUTTON_A], [JOY_BUTTON_B], [JOY_BUTTON_Y]].pick_random():
				var e := InputEventJoypadButton.new()
				e.button_index = b
				e.pressed = true
				Input.parse_input_event(e)
				Input.flush_buffered_events()
			for much in [0.0, randf_range(-1, 1), [0.0, 1.0].pick_random()]:
				var e := InputEventJoypadMotion.new()
				e.axis = [JOY_AXIS_LEFT_X, JOY_AXIS_LEFT_Y].pick_random()
				e.axis_value = much
				Input.parse_input_event(e)
				Input.flush_buffered_events()
		26:
			if page._catch_up.is_visible_in_tree():
				await tap(page._catch_up)
				await wait(0.3)
				if catchup.is_open() and randi() % 2 == 0:
					key(KEY_ESCAPE)
		21:
			for c in others.values():
				c.answer(randi() % 4 > 0, c.question)

func tap(on: Control) -> void:
	if on.is_visible_in_tree():
		var place: Vector2 = on.get_global_transform_with_canvas() * (on.size / 2)
		for n in randi_range(1, 2):
			await click_at(place)

func _process(_seconds: float) -> void:
	if ground == null:
		return
	for c in others.values():
		c.tick(now())
	if was_open and not page.is_open():
		shut_at = now()
	was_open = page.is_open()
	var c = asking.consent
	# A change counts from the next look at the lobby. What somebody lacks can't be on, so nobody is asked again
	# because a newcomer brings it.
	if c.mine() == true and not agreed.any(func(then): return files(c.rows().filter(func(r): return r.id in c._known[c.question].mods.values() and c.depends(r) and not c.lacks(r))).all(func(f): return f in then)):
		wrong_since = now() if wrong_since == 0.0 else wrong_since
		if now() - wrong_since > 0.4:
			bad("a yes that nobody gave")
	else:
		wrong_since = 0.0
	# Over a match that runs, or a game that loads, it's in the way.
	if was_open and (api.in_match or lobby.state in ["ready", "playing"] or lobby.lobby == 0):
		over_since = now() if over_since == 0.0 else over_since
		if now() - over_since > 0.5:
			bad("still open over a match")
	else:
		over_since = 0.0
	if was_open:
		var pane: Rect2 = page._pane.get_global_transform_with_canvas() * Rect2(Vector2.ZERO, page._pane.size)
		if not Rect2(Vector2(-1, -1), get_viewport().get_visible_rect().size + Vector2(2, 2)).encloses(pane):
			lost_since = now() if lost_since == 0.0 else lost_since
			if now() - lost_since > 0.2:
				bad("not all of it in the window")
			return
	elif c.question != "" and lobby.state == "open" and not api.in_match and not asking._aside and not catchup.is_open() and not page._chip.visible:
		lost_since = now() if lost_since == 0.0 else lost_since
		if now() - lost_since > 0.5:
			bad("no way to answer")
		return
	lost_since = 0.0

func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventKey and event.keycode != KEY_F9 and page != null and page.is_open() and not api.se._mod_menu._is_open:
		bad("a key went through")
