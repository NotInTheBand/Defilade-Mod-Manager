extends "res://window.gd"
# The same pop-up with somebody who clicks twice, does things at the wrong moment or has a tiny
# window. Each of these went wrong once. Needs a screen, or xvfb-run.

class Se extends Node:               # DefiladeSE's own node, as far as asking.gd looks at it
	var config := {"menu_hotkey": KEY_F10}
	var _mod_menu: Menu
class Menu extends CanvasLayer:
	var _is_open := false

var escapes := 0
var mouse_below := 0
var other_below := 0

func run() -> void:
	LOBBY.i = lobby
	asking.set_mods([mod("tanks", "More Tanks", "1.4", "host", 1)])
	theirs.set_mods([])
	lobby.members = {ANA: {"name": "Ana"}, ME: {"name": "NotInTheBand"}}
	lobby.owner_id = ANA
	var part := OS.get_environment("PART")      # 1 or 2, to run both halves at once
	for one in [twice, busy, other_menus, again_and_again, no_mouse] if part != "2" else []:
		await one.call()
	for one in [back_to_the_window, odd_games, sizes, lacking, switched_off, other_lobby, unreadable] if part != "1" else []:
		await one.call()

func enter(number: int) -> void:
	lobby.lobby = 0
	await wait(0.6)
	lobby.link.data.clear()          # Steam keeps them for one lobby only.
	lobby.lobby = number
	theirs.look()
	await until(func(): return page.is_open(), 4.0)
	await wait(0.9)

func until(what: Callable, longest: float) -> bool:
	var end := Time.get_ticks_msec() + longest * 1000
	while not what.call():
		if Time.get_ticks_msec() > end:
			return false
		await get_tree().process_frame
	return true

func twice() -> void:
	await enter(1)
	var under := Button.new()        # of the game, right under Agree
	add_child(under)
	under.global_position = page._yes.get_global_transform_with_canvas().origin
	under.size = page._yes.size
	under.pressed.connect(func() -> void: pressed_below += 1)
	pressed_below = 0
	var place := under.get_global_rect().get_center()
	await click_at(place)
	await click_at(place)
	ok("a second click on Agree presses nothing in the game", asking.consent.mine() == true and not page.is_open() and pressed_below == 0)
	await wait(0.6)
	await click_at(place)
	ok("a moment later the game has its clicks back", pressed_below == 1)
	under.free()
	await enter(2)
	escapes = 0
	key(KEY_ESCAPE)
	key(KEY_ESCAPE)
	ok("a second Escape doesn't leave the lobby", not page.is_open() and escapes == 0)
	await wait(0.6)
	key(KEY_ESCAPE)
	ok("a later one is the game's", escapes == 1)
	await enter(3)
	escapes = 0
	press(KEY_ESCAPE, true)
	await wait(0.6)
	press(KEY_ESCAPE, true, true)
	ok("nor does one that is held down", escapes == 0)
	press(KEY_ESCAPE, false)
	await enter(31)
	press(KEY_ESCAPE, true)          # and let go in another window
	await wait(0.6)
	escapes = 0
	key(KEY_ESCAPE)
	ok("Escape isn't lost if it was let go elsewhere", escapes == 1)
	await enter(32)
	for b in [JOY_BUTTON_DPAD_LEFT, JOY_BUTTON_A]:
		for down in [true, false]:
			var e := InputEventJoypadButton.new()
			e.button_index = b
			e.pressed = down
			Input.parse_input_event(e)
			Input.flush_buffered_events()
	ok("with a gamepad", not page.is_open())

func busy() -> void:
	chat.grab_focus()
	chat.text = "I'll be right b"
	chat.caret_column = 99
	page._since_key = 0.0
	await enter(4)
	ok("a line that was left half written doesn't keep the question away for ever", await until(func(): return page.is_open(), 3.0))
	await wait(0.9)
	await click(page._yes)
	type("a")
	ok("and the player can go on writing", chat.text == "I'll be right ba" and get_viewport().gui_get_focus_owner() == chat)
	chat.text = ""
	chat.release_focus()
	var beside := Window.new()       # of another mod, always there
	beside.position = Vector2i(900, 600)
	beside.size = Vector2i(100, 60)
	add_child(beside)
	await enter(33)
	ok("a small window of another mod doesn't keep it away", page.is_open())
	beside.free()
	lobby.members[ANA].name = "W".repeat(32)
	await click(page._yes)
	await wait(0.4)
	ok("a long name doesn't stretch the small button over the page", page._chip.size.x < 340)
	lobby.owner_id = ME
	await wait(0.4)
	ok("nor for the host, who also hears what START does", "START" in page._chip.text and page._chip.size.x < 350)
	lobby.owner_id = ANA
	lobby.members[ANA].name = "Ana"
	var list := OptionButton.new()
	for n in 5:
		list.add_item("Map %d" % n)
	add_child(list)
	list.position = Vector2(700, 300)
	list.show_popup()
	await enter(5)
	ok("it doesn't open over a list that is open", not page.is_open() and page._chip.visible)
	list.get_popup().hide()
	ok("but after that", await until(func(): return page.is_open(), 1.0))
	list.free()
	lobby.lobby = 0
	await wait(0.6)
	button(Vector2(20, 20), true)
	await enter(6)
	ok("nor while a mouse button is held", not page.is_open())
	button(Vector2(20, 20), false)
	ok("but once it is let go", await until(func(): return page.is_open(), 1.0))

func other_menus() -> void:
	api.se = Se.new()
	api.se._mod_menu = Menu.new()
	api.se.add_child(api.se._mod_menu)
	add_child(api.se)
	await enter(7)
	keys_below = 0
	key(KEY_F10)
	ok("the key for DefiladeSE's menu gets through, also another one", keys_below > 0)
	api.se._mod_menu._is_open = true
	keys_below = 0
	key(KEY_A)
	key(KEY_ESCAPE)
	ok("keys belong to a menu that lies over it", keys_below == 4 and page.is_open())
	await enter(8)
	ok("it doesn't open under one", not page.is_open())
	api.se._mod_menu._is_open = false
	ok("but once that is closed", await until(func(): return page.is_open(), 1.0))
	await wait(0.9)
	await click(page._yes)
	asking.aside(true)
	await wait(0.3)
	asking.aside(false)
	await wait(0.3)
	ok("the small button is back after another window", page._chip.visible)

# Somebody turns one mod after the other on and off.
func again_and_again() -> void:
	await enter(41)
	var opened := 0
	for n in 5:
		theirs.set_mods([mod("rain%d" % n, "Rain %d" % n, "1", "visual", 1)])
		if await until(func(): return page.is_open(), 2.5):
			opened += 1
			await until(func(): return not page._yes.disabled, 2.5)
			await click(page._yes)
			if page.is_open():       # on a slow PC the click can come too early
				await until(func(): return not page._yes.disabled, 2.5)
				await click(page._yes)
	ok("mods that change all the time don't open it each time: %d of 5" % opened, opened == 3 or opened == 2)
	ok("but the small button says that an answer is missing", page._chip.visible and "answer" in page._chip.text)
	page._quiet = 0.0
	ok("and after a while it asks again", await until(func(): return page.is_open(), 1.0))
	await until(func(): return not page._yes.disabled, 2.0)
	await click(page._yes)

# The game's lobby can be used with arrows, Enter and Escape alone.
func no_mouse() -> void:
	lobby.lobby = 0
	await wait(0.6)
	lobby.lobby = 44
	theirs.look()
	for n in 40:                     # the throttle of a flight stick, all the way back and never quite still
		stick(JOY_AXIS_LEFT_Y, -1.0 + 0.01 * (n % 2), 3)
		await wait(0.1)
	ok("a throttle that trembles doesn't keep it away", page.is_open())
	lobby.lobby = 0
	await wait(0.6)
	lobby.lobby = 43
	theirs.look()
	for n in 25:                     # through the game's rows, for longer than it takes to open
		key(KEY_DOWN)
		await wait(0.1)
	ok("it doesn't open while somebody goes through the lobby with keys", not page.is_open())
	ok("but right after", await until(func(): return page.is_open(), 2.0))
	lobby.lobby = 0
	await wait(0.6)
	press(KEY_V, true)               # push to talk
	await enter(42)
	keys_below = 0
	press(KEY_V, false)
	ok("the game hears that a key is let go that was down before", keys_below == 1)
	press(KEY_V, true)
	press(KEY_V, false)
	ok("but nothing of the next press", keys_below == 1 and page.is_open())
	mouse_below = 0
	for at in [Vector2(20, 20), Vector2(800, 450), page._scroll.get_global_rect().get_center()]:
		for which in [MOUSE_BUTTON_RIGHT, MOUSE_BUTTON_MIDDLE, MOUSE_BUTTON_WHEEL_UP, MOUSE_BUTTON_WHEEL_DOWN, MOUSE_BUTTON_XBUTTON1]:
			for down in [true, false]:
				var e := InputEventMouseButton.new()
				e.button_index = which
				e.position = at
				e.global_position = at
				e.pressed = down
				Input.parse_input_event(e)
				Input.flush_buffered_events()
	ok("no wheel and no other mouse button reaches the game: %d" % mouse_below, mouse_below == 0 and page.is_open())
	other_below = 0
	var pan := InputEventPanGesture.new()       # two fingers on a Mac
	pan.position = Vector2(20, 20)
	pan.delta = Vector2(0, 3)
	Input.parse_input_event(pan)
	var touch := InputEventScreenTouch.new()
	touch.position = Vector2(20, 20)
	for down in [true, false]:
		touch.pressed = down
		Input.parse_input_event(touch.duplicate())
	Input.flush_buffered_events()
	ok("nor do two fingers or a touch: %d" % other_below, other_below == 0 and page.is_open())
	stick(JOY_AXIS_LEFT_X, 0.0)
	stick(JOY_AXIS_LEFT_X, 1.0)
	stick(JOY_AXIS_LEFT_X, 0.0)
	ok("a stick doesn't lead through the game's page behind it: %d" % other_below, other_below == 0)
	ok("it goes through the buttons", get_viewport().gui_get_focus_owner() in [page._catch_up, page._later, page._no, page._yes])
	stick(JOY_AXIS_LEFT_X, 0.6)
	var at := get_viewport().gui_get_focus_owner()
	for much in [0.8, 0.9, 1.0]:
		stick(JOY_AXIS_LEFT_X, much)
	ok("one button for each push", at == get_viewport().gui_get_focus_owner())
	stick(JOY_AXIS_LEFT_X, 0.0)
	ok("and agrees to nothing", asking.consent.mine() == null and page.is_open())
	keys_below = 0
	key(KEY_F11)
	ok("F11 still switches to the whole screen", keys_below > 0 and page.is_open())
	key(KEY_ESCAPE)
	await wait(0.6)
	ok("put off with Escape: the small button names the key", not page.is_open() and "(Tab)" in page._chip.text)
	chat.grab_focus()
	key(KEY_TAB)
	ok("the chat keeps that key", not page.is_open())
	chat.release_focus()
	press(KEY_TAB, true, false, true)
	press(KEY_TAB, false)
	ok("and Alt and Tab only leaves", not page.is_open())
	keys_below = 0
	key(KEY_TAB)
	ok("it brings the pop-up back, and the game hears nothing of it", page.is_open() and keys_below == 0)
	await wait(0.9)
	key(KEY_ENTER)
	ok("without agreeing", page.is_open() and asking.consent.mine() == null)
	key(KEY_ESCAPE)
	await wait(0.6)
	await click_at(Vector2(700, 600))
	key(KEY_TAB)
	ok("with a mouse, that key stays the game's", not page.is_open() and not "Tab" in page._chip.text)

func back_to_the_window() -> void:
	await enter(9)
	page.notification(NOTIFICATION_APPLICATION_FOCUS_IN)
	await click(page._yes)
	ok("the click that brings the game to the front agrees to nothing", asking.consent.mine() == null and page.is_open())
	press(KEY_TAB, true, false, true)
	press(KEY_TAB, false)
	key(KEY_ENTER)
	ok("Alt and Tab chooses no button", asking.consent.mine() == null and page.is_open())
	for n in 2:                      # Steam's overlay opens and closes
		var e := InputEventKey.new()
		e.keycode = KEY_TAB
		e.shift_pressed = true
		e.pressed = true
		Input.parse_input_event(e)
		press(KEY_TAB, false)
	key(KEY_ENTER)
	ok("nor do the keys for Steam's overlay", asking.consent.mine() == null and page.is_open())

func odd_games() -> void:
	await enter(40)
	page._decide_later()
	Engine.time_scale = 0.0          # a mod or the game stopped its clock
	await until(func(): return page._after <= 0.0, 2.0)
	await click(page._chip)
	ok("it works while the game's clock stands still", await until(func(): return page.is_open() and not page._yes.disabled, 3.0))
	Engine.time_scale = 1.0
	page._decide_later()
	await wait(0.6)
	page._open(true)
	OS.delay_msec(1500)              # the game hangs for a moment
	await get_tree().process_frame
	await get_tree().process_frame
	ok("a hitch isn't time to read", page._yes.disabled)
	page._decide_later()
	TranslationServer.set_locale("ar")
	await wait(0.6)
	ok("the small button stays on the right in Arabic", page._chip.visible and page._chip.get_global_rect().position.x > 1000)
	TranslationServer.set_locale("en")

func sizes() -> void:
	var before: Dictionary = lobby.members
	lobby.members = lobby.members.duplicate()
	for n in 10:
		lobby.members[100 + n] = {"name": ["Bo", "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW", "Søren", "晴れのち曇り", "Kim"][n % 5] + str(n)}
	theirs.set_mods(range(40).map(func(n): return mod("m%d" % n, "A mod with quite a long name, as some of them have, number %d" % n, "1.%d" % n, ["host", "visual"][n % 2], 1)))
	await wait(9.0)
	page._open(true)
	for size in [Vector2i(1280, 720), Vector2i(1280, 800), Vector2i(1024, 576), Vector2i(800, 600), Vector2i(640, 480), Vector2i(2560, 1080), Vector2i(3840, 2160), Vector2i(1600, 900)]:
		get_window().size = size
		await wait(0.3)
		var pane: Rect2 = page._pane.get_global_transform_with_canvas() * Rect2(Vector2.ZERO, page._pane.size)
		ok("all of it is in a window of %d x %d" % [size.x, size.y], Rect2(Vector2.ZERO, get_viewport().get_visible_rect().size).encloses(pane) and page._scroll.size.y >= 60)
		await picture("size-%d" % size.x)
	var words: String = page._about.text
	page._about.text = " ".join(range(12).map(func(_n): return words))
	for size in [Vector2i(800, 600), Vector2i(1600, 900), Vector2i(2560, 1440)]:
		get_window().size = size
		await wait(0.3)
		var pane: Rect2 = page._pane.get_global_transform_with_canvas() * Rect2(Vector2.ZERO, page._pane.size)
		ok("however much there is to say, in %d x %d" % [size.x, size.y], Rect2(Vector2.ZERO, get_viewport().get_visible_rect().size).encloses(pane))
		await picture("wordy-%d" % size.x)
	get_window().size = Vector2i(1600, 900)
	page._about.text = words
	await wait(0.3)
	ok("and then it's as big as before", is_equal_approx(page.scale.y, 1.0))
	page._scroll.scroll_vertical = 400
	await wait(0.2)
	var at: int = page._scroll.scroll_vertical
	theirs.answer(true, theirs.question)
	await wait(0.6)
	ok("an answer of somebody else doesn't move the list", at > 0 and page._scroll.scroll_vertical == at and "Ana" in names_shown())
	theirs.set_mods(theirs._mods + [mod("zz", "One more", "1", "host", 1)])
	await wait(0.6)
	ok("nor does a new mod", page._scroll.scroll_vertical == at)
	page._decide_later()
	await wait(0.6)
	for n in 12:                     # clicks all over in one second
		await click(page._chip if page._chip.visible else page._no)
		await wait(0.08)
	await wait(1.2)
	ok("nobody gets stuck by clicking wildly", page.is_open() != page._chip.visible)
	if not page.is_open():
		page._open(true)
	var from := Time.get_ticks_usec()
	theirs.set_mods([])
	asking.set_mods(range(70).map(func(n): return mod("x%d" % n, "X", "1", "host", 1)))
	await wait(0.5)
	ok("all mods of a long list are there", page._list.get_child_count() >= 71)
	lobby.members = before
	print("        (%d ms)" % ((Time.get_ticks_usec() - from) / 1000))

func names_shown() -> String:
	return " ".join(page._who.find_children("*", "Label", true, false).map(func(l): return l.text))

func lacking() -> void:
	asking.get_missing.connect(func(_list) -> void: pass)
	theirs.set_mods([mod("winter", "Winter Uniforms", "3.1", "everyone", 1)])
	asking.set_mods([mod("tanks", "More Tanks", "1.4", "host", 1)])
	await enter(19)
	ok("a mod that is missing here isn't among those that will be on", "Off until everyone has them" in " ".join(page._list.find_children("*", "Label", true, false).map(func(l): return l.text)))
	ok("and getting it comes before Agree", page._first_catch_up)
	await picture("lacking")
	await click(page._yes)
	theirs.answer(true, theirs.question)
	await wait(0.6)
	ok("a yes doesn't hide that it is missing", "everyone agreed, 1 missing here" in page._chip.text)
	await picture("lacking-agreed")
	asking.set_mods([mod("tanks", "More Tanks", "1.4", "host", 1), mod("winter", "Winter Uniforms", "3.1", "everyone", 1)])
	await wait(0.6)
	ok("until it is there", "everyone agreed" in page._chip.text and not "missing" in page._chip.text)

func other_lobby() -> void:
	asking.set_mods([mod("tanks", "More Tanks", "1.4", "host", 1)])
	theirs.set_mods([])
	await enter(60)
	page._decide_later()
	await wait(0.6)
	link.data.clear()                # Steam keeps the marks for each lobby
	lobby.lobby = 61                 # an invitation, without a moment outside of both
	theirs.look()
	ok("'Decide later' doesn't hold in another lobby", await until(func(): return page.is_open() and not page._yes.disabled, 4.0))
	await click(page._yes)
	await wait(0.6)
	link.data.clear()                # Steam keeps the marks for each lobby
	lobby.lobby = 62
	theirs.look()
	await get_tree().process_frame
	await get_tree().process_frame
	ok("nor does a yes", asking.consent.mine() == null)
	ok("it asks there", await until(func(): return page.is_open(), 4.0))
	asking.set_mods(range(40).map(func(n): return mod("mod_%d" % n, "Mod %d" % n, "1", "host", 1)))
	await wait(2.0)
	stick(JOY_AXIS_LEFT_Y, 0.0)
	stick(JOY_AXIS_LEFT_Y, 1.0)
	await wait(0.5)
	stick(JOY_AXIS_LEFT_Y, 0.0)
	var down: int = page._scroll.scroll_vertical
	await wait(0.2)
	ok("the stick goes through a long list and stops: %d" % down, down > 50 and page._scroll.scroll_vertical == down)

# It is on this PC, only switched off in DefiladeSE's menu.
func switched_off() -> void:
	theirs.set_mods([mod("snow", "Winter Uniforms", "3.1", "everyone", 1)])
	asking.set_mods([])
	page.can_get = true
	asking.consent.off_here = {"snow": theirs._mods[0].print}
	await enter(50)
	ok("a mod that is only switched off here: it says where to turn it on", "switched off" in listed() and OS.get_keycode_string(page.menu_key) in listed())
	ok("and there is nothing to get", not page._catch_up.visible)
	await picture("switched-off")
	await click(page._yes)
	theirs.answer(true, theirs.question)
	await wait(0.6)
	ok("nor does the small button say that it's missing", "1 switched off here" in page._chip.text)
	asking.consent.off_here = {}
	await wait(0.6)

func listed() -> String:
	return "\n".join(page._list.find_children("*", "Label", true, false).map(func(l): return l.text))

func unreadable() -> void:
	asking.set_mods([mod("tanks", "More Tanks", "1.4", "host", 1)])
	await enter(20)
	page._decide_later()
	theirs.set_mods(range(150).map(func(n): return mod("a_mod_with_quite_a_long_id_%d" % n, "X", "1", "host", 1)))
	await wait(2.0)
	ok("too many mods: the small button doesn't wait for an answer that can't be given", page._chip.visible and "see why" in page._chip.text)
	await click(page._chip)
	await wait(0.9)
	ok("it says so and offers no answer", "too many mods" in names_shown() and not "answered" in names_shown() and not "?" in page._title.text and not page._yes.visible and not page._no.visible)
	ok("only the player who is the reason stands there", page._who.get_children().filter(func(c): return not c.is_queued_for_deletion()).size() == 1)
	await picture("too-many")
	page._decide_later()
	link.data[ANA]["dmm"] = "99"
	theirs = null
	await wait(1.0)
	await click(page._chip)
	ok("and when a manager is older or newer", "newer version" in names_shown() and "Update yours" in names_shown())
	link.data[ANA]["dmm"] = "0"
	await wait(1.0)
	ok("and who has to update", "older version" in names_shown() and "until they update" in names_shown())
	await picture("other-version")

func stick(axis: JoyAxis, value: float, device := 0) -> void:
	var e := InputEventJoypadMotion.new()
	e.device = device
	e.axis = axis
	e.axis_value = value
	Input.parse_input_event(e)
	Input.flush_buffered_events()

func press(code: Key, down: bool, echo := false, alt := false) -> void:
	var e := InputEventKey.new()
	e.keycode = code
	e.pressed = down
	e.echo = echo
	e.alt_pressed = alt
	Input.parse_input_event(e)
	Input.flush_buffered_events()

func type(letter: String) -> void:
	var e := InputEventKey.new()
	e.keycode = OS.find_keycode_from_string(letter.to_upper())
	e.unicode = letter.unicode_at(0)
	e.pressed = true
	Input.parse_input_event(e)
	Input.flush_buffered_events()

func button(place: Vector2, down: bool) -> void:
	var e := InputEventMouseButton.new()
	e.button_index = MOUSE_BUTTON_LEFT
	e.position = place
	e.global_position = place
	e.pressed = down
	Input.parse_input_event(e)
	Input.flush_buffered_events()

func _unhandled_input(event: InputEvent) -> void:
	super(event)
	if event is InputEventMouseButton:
		mouse_below += 1
	if event is InputEventPanGesture or event is InputEventScreenTouch or event is InputEventJoypadMotion:
		other_below += 1
	if event is InputEventKey and event.keycode == KEY_ESCAPE and event.pressed:
		escapes += 1
