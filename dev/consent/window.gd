extends Node
# Tries the pop-up as it runs in the game: asking.gd with a made-up lobby, mouse and keys. Saves pictures
# to the folder in PICTURES. Needs a screen, or xvfb-run.

class Api:                           # what DefiladeSE gives a mod, as far as asking.gd uses it
	var parts := ProjectSettings.globalize_path("res://").path_join("../../crates/dmm-core/lobby")
	var in_match := false
	var se: Node                     # DefiladeSE itself
	var warned := []
	var told := []
	func resolve_path(name: String) -> String: return (OS.get_user_data_dir() if name.get_extension() == "json" else parts).path_join(name)
	func is_online_mp() -> bool: return in_match
	func is_in_match() -> bool: return in_match
	func log_warn(text: String) -> void: warned.append(text)
	func notify(text: String, _kind: String, _seconds: float) -> void: told.append(text)
	func get_se() -> Node: return se
	func load_script(name: String) -> GDScript:
		var made := GDScript.new()
		made.source_code = FileAccess.get_file_as_string(resolve_path(name))
		made.reload()
		return made

const ME := 11
const ANA := 5
const WORF := 30
const BO := 31
const LINK := preload("res://scripts/core/steam_link.gd")
const LOBBY := preload("res://scripts/core/net_lobby.gd")
const DOOR := preload("res://scripts/core/lobby_door.gd")
const HOSTING := preload("res://scripts/core/lobby_host.gd")
const QUICK := preload("res://scripts/core/quick_match.gd")
const DEFEND := preload("res://scripts/modes/front_defend.gd")

var api := Api.new()
var link: Node
var lobby: Node
var asking: Node
var page: CanvasLayer
var below: Button                    # a button of the game under the pop-up
var chat: LineEdit
var pressed_below := 0
var keys_below := 0
var asked_for := []
var theirs                           # Ana's consent.gd
var failed := 0

class Line:                          # Ana's PC, on the same made-up Steam
	var link: Node
	var lb: Node
	var id := 0
	func lobby() -> int: return lb.lobby
	func number() -> int: return lb.lobby
	func me() -> int: return id
	func owner() -> int: return lb.owner_id
	func next_host() -> int: return load("res://scripts/core/lobby_host.gd").chosen(lb)
	func host() -> int: return next_host()
	func can_choose() -> bool: return true
	func phase() -> String: return lb.state
	func people() -> Array: return lb.members.keys().map(func(p): return {"id": p, "name": lb.members[p].name})
	func mark_of(who: int, key: String) -> String: return link.data.get(who, {}).get(key, "")
	func set_mark(key: String, value: String) -> void: link.data.get_or_add(id, {})[key] = value

class Ear:                           # stands in for chat_consent.gd
	var early := []
	var late := []
	func heard(_id: int, text: String) -> void: early.append(text)
	func missed(_id: int, text: String) -> void: late.append(text)
	func read(_text: String) -> Dictionary: return {"says": "yes", "about": false}

func _ready() -> void:
	_scenery()
	link = LINK.new()
	link.my_id = ME
	lobby = LOBBY.new()
	lobby.link = link
	add_child(link)
	add_child(lobby)
	asking = api.load_script("asking.gd").new()
	asking.setup(api)
	add_child(asking)
	page = asking._page
	if page == null:                 # without a screen there is no pop-up, and nothing would be tried
		print("Nothing tried: this needs a screen, or xvfb-run")
		get_tree().quit(1)
		return
	theirs = api.load_script("consent.gd").new()
	theirs.line = Line.new()
	theirs.line.link = link
	theirs.line.lb = lobby
	theirs.line.id = ANA
	await run()
	print("All good" if failed == 0 else "%d failed" % failed)
	get_tree().quit(1 if failed > 0 else 0)

func run() -> void:
	await wait(0.3)
	ok("nothing without a lobby", not page.is_open() and not page._chip.visible)
	LOBBY.i = lobby
	asking.set_mods([mod("tanks", "More Tanks", "1.4", "host", 1), mod("rain", "Heavy Rain", "0.9", "visual", 1), mod("hud", "Clean HUD", "2.0", "", 0)])
	theirs.set_mods([mod("tanks", "More Tanks", "1.4", "host", 1), mod("winter", "Winter Uniforms", "3.1", "everyone", 1), mod("cheat", "Cheat Menu", "1.24", "never", 1),
		mod("gore", "Brutal Gore", "5", "", 1)])
	lobby.members = {ANA: {"name": "Ana"}, ME: {"name": "NotInTheBand"}}
	lobby.owner_id = ANA
	DOOR.out = [ME]
	lobby.lobby = 7
	await wait(1.6)
	ok("nothing while still at the password door", not page.is_open() and link.data.get(ME, {}).is_empty())
	DOOR.out = []
	chat.grab_focus()
	for n in 10:
		key(KEY_A)
		await wait(0.2)
	ok("doesn't interrupt somebody who is writing", not page.is_open() and page._chip.visible)
	await picture("1-while-writing")
	await wait(4.2)
	ok("then it opens", page.is_open())
	await click(page._yes)
	ok("a press in the first moment doesn't count", page.is_open() and asking.consent.mine() == null)
	await wait(0.9)
	await picture("2-asks")
	keys_below = 0
	key(KEY_ENTER)
	key(KEY_A)
	await wait(0.1)
	ok("Enter without a chosen button does nothing, and no key gets through", page.is_open() and keys_below == 0)
	await click(below)
	ok("nothing under it can be pressed", pressed_below == 0)
	ok("no button for missing mods if nobody listens", not page._catch_up.visible)
	asking.get_missing.connect(func(list: Array) -> void: asked_for = list)
	theirs.set_mods([mod("tanks", "More Tanks", "1.4", "host", 1), mod("winter", "Winter Uniforms", "3.1", "everyone", 1)])
	await wait(0.4)
	ok("it says when something changed under the hand", page._news.visible and page._yes.disabled)
	await wait(1.4)
	await picture("3-changed")
	await click(page._catch_up)
	ok("missing mods are handed on", asked_for.map(func(m): return m.id) == ["winter"] and page.is_open())
	await click(page._yes)
	ok("Agree", asking.consent.mine() == true and not page.is_open())
	await wait(0.4)
	ok("the small button waits for Ana", page._chip.text == "Mods: waiting for \u2068Ana\u2069")
	await picture("4-agreed-waiting")
	theirs.answer(true, theirs.question)
	await wait(0.6)
	ok("everybody agreed", asking.consent.state() == "yes" and "everyone agreed" in page._chip.text and theirs.state() == "yes")
	await click(page._chip)
	await wait(1.9)
	ok("the small button opens it again", page.is_open())
	await picture("5-everyone-agreed")
	await click(page._no)
	await wait(0.4)
	ok("and a yes can be taken back", asking.consent.state() == "no" and theirs.state() == "no" and "stay off" in page._chip.text)
	await picture("6-somebody-said-no")

	lobby.members[WORF] = {"name": "[img]res://x[/img] Worf"}
	await wait(8.0)
	ok("somebody without the manager comes in: what was answered holds", not page.is_open() and asking.consent.mine() == false and asking.consent.others().any(func(o): return o.number == WORF and o.mods == null))
	theirs.set_mods([mod("tanks", "More Tanks", "1.4", "host", 1), mod("winter", "Winter Uniforms", "3.1", "everyone", 1), mod("snow", "More Snow", "1", "visual", 1)])
	await wait(5.5)
	ok("another mod: asked again, and it says which", page.is_open() and page._news.text == "New: More Snow.")
	ok("no button for mods that can't be on with them", not page._catch_up.visible)
	await picture("7-with-a-chat-player")
	lobby.front = true
	DEFEND.on = true
	await wait(0.2)
	ok("it says that nobody can be asked where the lobby shows no chat", says("no chat in the lobby"))
	DEFEND.on = false
	await wait(0.2)
	ok("and that they are asked once it does", says("is asked in chat"))
	lobby.members[BO] = {"name": "Bo"}
	await wait(1)
	ok("somebody comes in while it is open: it stays and can be answered", page.is_open() and not page._yes.disabled)
	lobby.members.erase(BO)
	await wait(0.5)
	ok("and when they go again", page.is_open() and not page._yes.disabled)
	lobby.hear(ANA, "[Mods] This is a modded lobby.")
	lobby.hear(WORF, "[Mods] I made this up")
	lobby.hear(WORF, "Y")
	await wait(0.1)
	ok("the chat question isn't shown here, other people's lines are", lobby.lines.size() == 2)
	key(KEY_ESCAPE)
	await wait(0.4)
	ok("Escape decides nothing", not page.is_open() and asking.consent.mine() == null and page._chip.text.contains("your answer"))
	await wait(2)
	ok("and it doesn't come back by itself", not page.is_open())
	lobby.members[BO] = {"name": "Bo"}
	await wait(8)
	lobby.members.erase(BO)
	await wait(1.5)
	ok("nor because somebody comes and goes", not page.is_open() and page._chip.text.contains("your answer"))
	lobby.lobby = 0
	await wait(0.6)
	lobby.lobby = 7
	await wait(8)
	ok("but it asks again in the next lobby", page.is_open())
	await wait(0.9)
	for n in 3:                      # Decide later, Keep them off, Agree
		key(KEY_TAB)
	key(KEY_ENTER)
	await wait(0.3)
	ok("with keys alone", asking.consent.mine() == true)

	# The game may run the match on another player's PC than the owner's.
	HOSTING.who = WORF
	await wait(0.5)
	await click(page._chip)
	await wait(1)
	ok("it says that the match would run at somebody without the manager", page._where.visible and "Worf\u2069's PC" in page._where.text and "Ana\u2069 can choose" in page._where.text)
	HOSTING.fixed = true
	await wait(0.5)
	page._fill()
	ok("and not that Ana can change it where nobody can", "always runs on" in page._where.text)
	HOSTING.fixed = false
	page._fill()
	await picture("10-runs-on-another-pc")
	HOSTING.who = ME
	await wait(0.5)
	ok("and stops saying it", not page._where.visible)
	theirs.set_mods([mod("cheats", "More Supplies", "1", "host", 1), mod("tanks", "More Tanks", "1.4", "host", 1)])
	await wait(1)
	await picture("11-host-only-elsewhere")
	ok("a mod for the host that the running PC lacks is marked", _says("run on your PC, which doesn't have it"))
	HOSTING.who = 0
	await wait(1)
	ok("and not where it is", not _says("which doesn't have it"))
	lobby.owner_id = ME
	await wait(1.9)
	await click(page._yes)
	await wait(0.5)
	ok("the host hears what START does now", page._chip.text.begins_with("No mods at START yet: "))
	await picture("12-host-waits")

	await click(page._chip)
	lobby.state = "starting"
	await wait(0.9)
	ok("it stays while the game counts down, and says so", page.is_open() and page._news.visible and page._news.text.contains("starting"))
	await click(page._no)
	ok("so a yes can still be taken back", asking.consent.mine() == false and not page.is_open())
	await click(page._chip)
	asking._open_until -= 10.0
	await wait(0.3)
	ok("but not while the game loads", not page.is_open() and not page._chip.visible)
	lobby.state = "open"
	await wait(0.6)
	ok("a match that was called off after all: the answer holds", page._chip.visible and asking.consent.mine() == false)
	await click(page._chip)
	await wait(0.9)
	await click(page._yes)
	await click(page._chip)
	lobby.state = "playing"
	api.in_match = true
	await wait(0.6)
	ok("it goes away when the match runs", not page.is_open() and not page._chip.visible)
	lobby.state = "open"
	api.in_match = false
	await wait(2)
	ok("not asked again after a match", not page.is_open() and asking.consent.mine() == true)
	theirs.set_mods(range(24).map(func(n): return mod("m%d" % n, "A mod with quite a long name, as some of them have, number %d" % n, "1.%d" % n, ["host", "visual", "", "everyone"][n % 4], 1)))
	await wait(5.5)
	ok("but for other mods", page.is_open())
	await picture("8-many-mods")
	get_window().size = Vector2i(1280, 720)
	page.update()
	await wait(0.3)
	var box: Rect2 = page._pane.get_global_rect()
	ok("fits a small window", box.position.y >= 0 and box.end.y <= 720)
	await picture("9-small-window")
	# Only one mode of a mod, wanted by the host.
	get_window().size = Vector2i(1600, 900)
	asking.set_mods([])
	theirs.set_mods([mod("scenario_box/gods_eye", "Gods Eye View (The Scenario Box)", "0.1.0", "host", 1)])
	await wait(2.5)
	ok("a mode of a mod is told in our own words", page.is_open() and page.find_children("*", "Label", true, false).any(func(l): return "see the whole map" in l.text))
	await picture("10-one-mode")
	lobby.lobby = 0
	await wait(0.4)
	ok("gone with the lobby", not page.is_open() and not page._chip.visible)
	asking.set_mods([mod("tanks", "More Tanks", "1.4", "host", 1), mod("rain", "Heavy Rain", "0.9", "visual", 1), mod("hud", "Clean HUD", "2.0", "", 0)])
	link.of_lobby = {"game": "scenario_box"}
	lobby.lobby = 8
	await wait(2.5)
	ok("not in The Scenario Box's lobbies", not page.is_open() and not page._chip.visible)
	link.of_lobby = {"game": "defilade"}
	QUICK.room = true
	await wait(2.5)
	ok("nor in a quick match", not page.is_open() and not page._chip.visible)
	QUICK.room = false
	# A lobby of one's own with somebody who has no manager, so the question goes into the chat from here.
	lobby.lobby = 0
	await wait(0.4)
	lobby.members = {ME: {"name": "NotInTheBand"}, WORF: {"name": "Worf"}}
	lobby.owner_id = ME
	lobby.said.clear()
	lobby.lines.clear()
	lobby.front = true
	DEFEND.on = true
	lobby.lobby = 9
	await wait(12)
	ok("nothing is written where the page shows no chat", lobby.said.is_empty() and page.is_open())
	DEFEND.on = false
	for n in 40:                     # Three lines, one after the other. A slow PC takes longer.
		if lobby.said.size() < 3:
			await wait(0.25)
	await wait(1.2)                  # Nobody reads that fast, so an answer at once isn't taken for one.
	ok("asked in chat once it does", lobby.said.size() == 3 and "consent" in lobby.said[2])
	lobby.link.lobby_message.emit(9, WORF, "yep", 1)
	await wait(1.5)
	ok("the answer counts and is confirmed", asking.consent.others()[0].agree == true and "Worf: yes, noted" in lobby.said[-1] and "Others still" in lobby.said[-1])
	asking.consent.answer(true, asking.consent.question)
	await wait(4.5)
	ok("and they hear that everybody agreed", asking.consent.state() == "yes" and "Everybody agreed" in lobby.said[-1])
	ok("none of it is in the host's own chat box", lobby.lines.is_empty())
	lobby.state = "playing"
	await wait(0.6)
	lobby.link.lobby_message.emit(9, WORF, "no", 1)
	lobby.link.lobby_message.emit(9, WORF, "no mods next time please", 1)
	lobby.link.lobby_message.emit(9, WORF, "i dont want mods", 1)
	await wait(0.6)
	ok("during a match nothing changes", asking.consent.others()[0].agree == true and asking.consent.state() == "yes")
	lobby.state = "open"
	await wait(3)
	ok("but whoever wrote that they want no mods has taken back their yes", asking.consent.others()[0].agree == false and "Worf: no, noted" in lobby.said[-1])
	lobby.link.lobby_message.emit(9, WORF, "yes i agree", 1)
	await wait(1.5)
	for early in [true, false]:
		lobby.state = "playing"
		await wait(0.6)
		await wait(4.2 if early else 0.0)
		lobby.link.lobby_message.emit(9, WORF, "n", 1)
		await wait(4.6 if early else 0.4)
		lobby.state = "open"
		await wait(2)
		ok("a bare n during a match %s" % ("is about something else" if early else "counts if the match was just over"), asking.consent.others()[0].agree == early)
	lobby.lobby = 0
	lobby.front = false
	await wait(0.4)
	lobby.members = {ME: {"name": "NotInTheBand"}}
	lobby.owner_id = ME
	lobby.lobby = 10
	await wait(1)
	ok("a host who is still alone sees what the others will be asked", page._chip.text == "Your mods: 3. Whoever joins is asked")
	await click(page._chip)
	await wait(0.3)
	ok("and when to change mods", "before anybody joins" in page._about.text and not page._yes.visible)
	await picture("13-host-alone")
	key(KEY_ESCAPE)
	theirs.set_mods([])
	lobby.members = {ME: {"name": "NotInTheBand"}, WORF: {"name": "Worf"}}
	link.data.erase(WORF)
	await wait(1)
	ok("somebody just came in: START is too early", page._chip.text.begins_with("No mods at START yet: your answer is missing"))
	lobby.members = {ME: {"name": "NotInTheBand"}, ANA: {"name": "Ana"}}
	await wait(5)
	ok("Ana is asked and so is the host", page.is_open() and not page._yes.disabled)
	await click(page._yes)
	theirs.answer(true, theirs.question)
	HOSTING.who = ANA
	await wait(1)
	ok("agreed, but not everything can be on", page._chip.text == "Mods: everyone agreed, 1 not on yet")
	await picture("14-agreed-but")
	HOSTING.who = 0
	await wait(1)
	ok("and all of it on the host's own PC", page._chip.text == "Mods: everyone agreed")
	theirs.answer(false, theirs.question)
	await wait(1)
	await click(page._chip)
	await wait(0.3)
	ok("somebody would rather not: the host hears what can be done", "with F9" in page._about.text and not page._yes.visible)
	await picture("15-host-after-a-no")
	key(KEY_ESCAPE)
	asking.set_mods([mod("tanks", "More Tanks", "1.4", "host", 1)])
	await wait(5)
	ok("with a mod turned off, Ana is asked about the rest", theirs.asks_me() and theirs.mine() == false)
	ok("marks are there", link.data[ME].dmm == "2")
	lobby.members[ANA] = {"name": "Ana"}
	await wait(1.5)
	theirs.going_to_restart()
	await wait(0.7)
	lobby.members.erase(ANA)
	lobby.members.erase(WORF)
	link.data.erase(ANA)
	lobby.owner_id = ME
	theirs = null
	await wait(0.6)
	ok("alone, but it says who will be back", not page.is_open() and page._chip.visible and page._chip.text.begins_with("Ana is restarting to change mods"))
	await picture("10-restarting")
	await click(page._chip)
	await wait(0.3)
	ok("also among the people", page.is_open() and page._who.get_child_count() == 2)
	await picture("11-restarting-open")
	key(KEY_ESCAPE)
	await wait(1)
	# "Decide later", then out and in again: whoever comes in is asked.
	const BACK := 92
	lobby.members[BACK] = {"name": "Back"}
	link.data[BACK] = {"dmm": "2", "dmm_mods": JSON.stringify([["fog", "Fog", "1", "fedcba987654", "visual", 1, 5, ""]])}
	ok("another mod: asked", await until(func(): return page.is_open(), 8))
	await wait(1.5)
	await click(page._later)
	await wait(1.0)
	var was_in: int = lobby.lobby
	lobby.lobby = 0
	link.data.erase(ME)
	await wait(0.6)
	lobby.lobby = was_in
	ok("asked again after leaving and coming back", await until(func(): return page.is_open(), 8))
	# The game stands still just as somebody comes in. Their texts are read a moment after that.
	const LATE_ONE := 91
	lobby.members[LATE_ONE] = {"name": "Late"}
	await wait(0.4)
	var lines_before: int = lobby.said.size()
	OS.delay_msec(7000)
	await wait(0.6)
	ok("while the game stands still, nobody is taken for somebody without the manager", not asking.consent.people().any(func(p): return p.id == LATE_ONE and p.way == "chat") and lobby.said.size() == lines_before)
	# A yes that comes just as the match has begun has to get to the part that reminds them of it.
	var chat = asking._chat
	var ear := Ear.new()
	asking._chat = ear
	lobby.state = "playing"
	asking.line.heard.emit(LATE_ONE, "y")
	lobby.state = "open"
	asking._chat = chat
	ok("a yes in chat that came too late for the match isn't forgotten", asking.consent.i_am_asker() and ear.late == ["y"] and ear.early == [])
	asking.free()
	ok("and taken away when the mod is unloaded", link.data[ME].values().all(func(t): return t == ""))

	var late: Node = api.load_script("asking.gd").new()
	late.setup(api)
	late.line.problem = "steam_link.gd: member_data"
	add_child(late)
	await wait(0.2)
	ok("an update of the game broke it: the log says what", api.warned.size() == 1 and "member_data" in api.warned[0])
	await wait(6.0)
	ok("and the player hears once what to do", api.told.size() == 1 and "Look for updates" in api.told[0])
	late.free()

func _process(_seconds: float) -> void:
	if theirs != null:
		theirs.tick(Time.get_ticks_msec() / 1000.0)

func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventKey:
		keys_below += 1

func mod(id: String, name: String, version: String, kind: String, asks: int) -> Dictionary:
	return {"id": id, "name": name, "version": version, "print": id.sha256_text().left(12), "kind": kind, "asks": asks, "page": 12, "hint": "host" if id == "gore" else ""}

func ok(what: String, good: bool) -> void:
	if not good:
		failed += 1
	print(("ok      " if good else "FAILED  ") + what)

func _says(text: String) -> bool:
	return page._list.find_children("*", "Label", true, false).any(func(l): return text in l.text)


func until(what: Callable, longest: float) -> bool:
	var end := Time.get_ticks_msec() + longest * 1000
	while not what.call() and Time.get_ticks_msec() < end:
		await get_tree().process_frame
	return what.call()

func wait(seconds: float) -> void:
	await get_tree().create_timer(seconds).timeout

func key(code: Key) -> void:
	for down in [true, false]:
		var e := InputEventKey.new()
		e.keycode = code
		e.pressed = down
		Input.parse_input_event(e)
	Input.flush_buffered_events()

func click(on: Control) -> void:
	await click_at(on.get_global_transform_with_canvas() * (on.size / 2))

func click_at(place: Vector2) -> void:
	for down in [true, false]:
		var e := InputEventMouseButton.new()
		e.button_index = MOUSE_BUTTON_LEFT
		e.position = place
		e.global_position = e.position
		e.pressed = down
		Input.parse_input_event(e)
		await get_tree().process_frame
	await get_tree().process_frame

func says(text: String) -> bool:
	return page._who.find_children("*", "Label", true, false).any(func(l: Label) -> bool: return text in l.text)

func picture(name: String) -> void:
	var to := OS.get_environment("PICTURES")
	if to != "":
		await RenderingServer.frame_post_draw
		get_viewport().get_texture().get_image().save_png(to.path_join(name + ".png"))

# Something that looks a little like a lobby, made up.
func _scenery() -> void:
	var ground := ColorRect.new()
	ground.color = Color(0.16, 0.18, 0.17)
	ground.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(ground)
	var column := VBoxContainer.new()
	column.position = Vector2(80, 120)
	column.custom_minimum_size.x = 420
	column.add_theme_constant_override("separation", 14)
	add_child(column)
	for text in ["LOBBY (made up for this picture)", "West: Ana", "East: NotInTheBand"]:
		var l := Label.new()
		l.text = text
		column.add_child(l)
	below = Button.new()
	below.text = "Start"
	below.pressed.connect(func() -> void: pressed_below += 1)
	column.add_child(below)
	chat = LineEdit.new()
	chat.placeholder_text = "say something to the others"
	column.add_child(chat)

