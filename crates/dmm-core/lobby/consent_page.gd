extends CanvasLayer
# dmm-lobby-mods-not-for-release
#
# The pop-up that asks, and the small button that opens it again. It decides nothing: `consent`
# says what there is to show, and `answered` says what the player pressed. Everything that comes
# from others goes into plain labels, never into a RichTextLabel, whose tags can load files.

signal answered(yes: bool, code: String)
signal wants_missing

const INK := Color(0.94, 0.95, 0.96)
const SOFT := Color(0.74, 0.77, 0.8)
const FAINT := Color(0.56, 0.6, 0.65)
const GOLD := Color(0.88, 0.74, 0.46)
const GOOD := Color(0.55, 0.8, 0.6)
const WARN := Color(0.95, 0.66, 0.36)
const LINE := Color(1, 1, 1, 0.12)

const WIDE := 680.0
const MOST_LIST := 360.0
const HOLD := 0.7                    # seconds in which a press doesn't count, after it opened or changed
const MOST_ROWS := 250
const MOST_ORDERS := 3
const OFTEN := 3                     # after so many times it waits before it opens by itself again,
const REST := 20.0                   # first so long and then twice as long each time,
const LONGEST_REST := 300.0          # up to this. The small button is there meanwhile
const AFTER := 0.4                   # seconds in which clicks and keys still stay here after it closed
const WRITING := 4.0                 # seconds since the last key, after which nobody is writing any more
const FEW := 6                       # so many players get a line each

const SHADE := 0.55
const PAD := {JOY_BUTTON_A: KEY_ENTER, JOY_BUTTON_B: KEY_ESCAPE, JOY_BUTTON_DPAD_LEFT: KEY_LEFT, JOY_BUTTON_DPAD_RIGHT: KEY_RIGHT,
	JOY_BUTTON_DPAD_UP: KEY_UP, JOY_BUTTON_DPAD_DOWN: KEY_DOWN}

const KIND := {
	"visual": ["Visual", "Only changes the picture on the PC that has it."],
	"host": ["Host only", "Runs on the PC that hosts the match."],
	"everyone": ["Needed by everyone", "Works only if every player has the same version."],
	"never": ["Not for online", "Its author keeps it out of online matches."],
	"reload": ["Off for now", "A player's game has to load it again first, with Reload Mods in the F9 menu."],
	"": ["Not tested online", "Nobody has said whether it works online."],
}
## Parts of mods that need more words. They are ours and not the host's, so that everybody reads the same.
const ABOUT := {
	"scenario_box/gods_eye": "While the battle runs, the host can see the whole map, add, move, heal and remove units on every side, give them orders, and call in fire. "
		+ "You need nothing for it. Messages and goals from the host only show if you have The Scenario Box.",
}

var consent                          # consent.gd
var _chat_shown := true
var can_get := false                 # whether "Get missing mods" leads anywhere
var is_covered := func() -> bool: return false    # whether another menu lies over this one
var menu_key: int = KEY_F9           # opens DefiladeSE's menu, so it always gets through

var _root: Control                   # as large as the window, whatever `scale` is
var _back: ColorRect
var _pane: PanelContainer
var _title: Label
var _about: Label
var _list: VBoxContainer
var _scroll: ScrollContainer
var _who: VBoxContainer
var _news: Label
var _where: Label                    # what is in the way on the PC that runs the match
var _catch_up: Button
var _yes: Button
var _no: Button
var _later: Button
var _chip: Button
var _code := ""                      # the question that is on the screen
var _hold := 0.0
var _by_key := false                 # a button was chosen with the keyboard, so Enter presses it
var _by_hand := false                # opened with the small button
var _put_off := ""                   # "Decide later" for this question
var _lacked := false                 # mods were missing here at the last look
var _compared := []                  # what `_is_same` is about
var _is_same := false                # nothing new since "Decide later"
var _shown := ""                     # the question that was on the screen last, or was answered
var _fonts := {}
var _is_open := false
var _may := false
var _first_catch_up := false         # "Get missing mods" is the golden button, not Agree
var _after := 0.0                    # how long clicks and keys still stay here
var _times := 0                      # how often it opened by itself lately
var _quiet := 0.0                    # how long it leaves the player alone, see `REST`
var starting := false:               # the game counts down
	set(on):
		if on != starting:
			starting = on
			_tell_news()
var _since_choice := 99.0            # seconds since a key that chooses something in the game's lobby
var _way_back := ""                  # what opens it again for somebody who closed it without a mouse
var _needs := 0.0                    # how high it has to be with the shortest list
var _sticks := {}                    # [device, axis] -> 1 while it is pushed, 0 in the middle
var _stick_down := 0.0               # how far it is held down, for the list
var _pushed := 0.0                   # what is left of a pixel after scrolling with it
var _taken := {}                     # keys and buttons that went down while it was open
var _held := 0                       # the key that closed it, until it is let go
var _since_key := 1000.0
var _looked := 0
var _focus_before: Control           # where the player was in the game's page
var _was_editing := false
var _listed := ""                    # what the list shows, so that it is only built again if it's different


func _init() -> void:
	layer = 100                      # over the game's menus, under DefiladeSE's
	process_mode = Node.PROCESS_MODE_ALWAYS


func _ready() -> void:
	_build()
	_back.hide()
	_chip.hide()
	get_viewport().size_changed.connect(_on_size)
	_on_size()


# The click that brings the game back to the front may be right on a button.
func _notification(what: int) -> void:
	if what == NOTIFICATION_APPLICATION_FOCUS_IN and _is_open:
		_hold = HOLD
		_yes.disabled = true
		_no.disabled = true


func _on_size() -> void:
	var room := get_viewport().get_visible_rect().size
	var small := minf(1.0, minf(room.x / (WIDE + 40.0), room.y / 620.0))
	var by := maxf(small, room.y / 1080.0) if room.y > 1300.0 and small == 1.0 else small
	by = minf(by, room.y / maxf(_needs, 1.0))
	scale = Vector2(by, by)
	_root.size = room / by


# --- What asking.gd says -------------------------------------------------------------------------

func is_open() -> bool:
	return _is_open


## Something changed, or time has passed. `may`: whether a pop-up or the small button may be there.
func look(may: bool) -> void:
	# Not the frame's own time: the game can slow that down, and after a hitch it's longer than
	# anybody has seen the pop-up.
	var now := Time.get_ticks_msec()
	_since_key += (now - _looked) / 1000.0
	_since_choice += (now - _looked) / 1000.0
	var seconds := minf((now - _looked) / 1000.0, 0.1)
	_looked = now
	_hold = maxf(_hold - seconds, 0.0)
	if _after > 0.0:
		_after -= seconds
		if _after <= 0.0 and not _is_open:
			_back.hide()
	# "Later" was about this lobby, and about mods that the player perhaps had to get first.
	var lacks: bool = not consent.missing().is_empty()
	if consent.line.lobby() == 0 or (_lacked and not lacks):
		_put_off = ""
	_lacked = lacks
	_quiet = maxf(_quiet - seconds, -LONGEST_REST)
	if _quiet <= -LONGEST_REST:
		_times = 0
	if not may:
		_may = false
		_times = 0
		_quiet = 0.0
		_shut()
		_chip.hide()
		return
	if not _may:
		_may = true
		_update_chip()
	if not is_open() and _quiet <= 0.0 and consent.asks_me() and not _is_put_off() and not consent.still_filling() and not _is_busy():
		_open(false)
	elif is_open() and not _by_hand and consent.question == "":
		_shut()                      # nothing to ask any more
	_catch_up.visible = can_get and _to_get() > 0
	if _is_open:
		_fit()
		_pushed += _stick_down * 700.0 * seconds
		_scroll.scroll_vertical += int(_pushed)
		_pushed -= int(_pushed)
	# First things first: whoever lacks something sees that before they agree.
	if _catch_up.visible != _first_catch_up:
		_first_catch_up = _catch_up.visible
		_dress(_catch_up, _first_catch_up)
		_dress(_yes, not _first_catch_up)
	for b in [_yes, _no]:
		b.disabled = _hold > 0.0 or consent.question == "" or not consent.is_calm()


## Whether people without the manager can see the question in chat at all.
func show_chat(on: bool) -> void:
	if on != _chat_shown:
		_chat_shown = on
		update()


## After `consent.changed`.
func update() -> void:
	_update_chip()
	if not is_open():
		return
	if consent.question != _code:
		_code = consent.question
		_tell_news()
		_hold = HOLD
		_by_key = false
	_fill()


func _open(by_hand: bool) -> void:
	_by_key = false
	_by_hand = by_hand
	_times += 0 if by_hand else 1
	_code = consent.question
	_shown = ""
	_tell_news()
	_hold = HOLD
	_is_open = true
	_after = 0.0
	_focus_before = get_viewport().gui_get_focus_owner()
	_was_editing = _focus_before is LineEdit and _focus_before.is_editing()
	_back.color.a = SHADE
	_pane.show()
	_back.show()
	_chip.hide()
	_scroll.scroll_vertical = 0
	_taken.clear()
	_stick_down = 0.0                # whoever still holds it was in the game's page
	_fill()
	# Whoever is in another window would never know that everybody waits for them.
	if not by_hand and not get_window().has_focus():
		get_window().request_attention()


# It stays there for a moment without being seen, so that a second click or Escape doesn't press
# or leave something in the game's page.
func _shut() -> void:
	if not is_open():
		return
	_is_open = false
	_needs = 0.0
	_on_size()
	if not _by_hand:
		# Somebody who turns mods on and off all the time, or wants to annoy, can't keep others busy.
		_quiet = minf(REST * pow(2, _times - OFTEN), LONGEST_REST) if _times >= OFTEN else 0.0
	_by_hand = false
	_after = AFTER
	_back.color.a = 0.0
	_pane.hide()
	if is_instance_valid(_focus_before) and _focus_before.is_visible_in_tree() and get_viewport().gui_get_focus_owner() == null:
		_focus_before.grab_focus()
		if _was_editing:
			_focus_before.edit()
	_focus_before = null
	_update_chip()


# "Decide later" holds until there is another mod, or a match has begun.
func _is_put_off() -> bool:
	if _put_off == "":
		return false
	# Asked in every frame, and going through long lists takes a while.
	if _compared != [_put_off, consent.question]:
		_compared = [_put_off, consent.question]
		var new: Dictionary = consent.news(_put_off)
		_is_same = not new.is_empty() and new.mods.is_empty() and new.changed.is_empty()
	return _is_same


## A match has begun, or the player has left the lobby. "Decide later" meant until then.
func later_is_over() -> void:
	_put_off = ""


# Why it is asked again, or what has changed under the player's eyes.
func _tell_news() -> void:
	var text := PackedStringArray()
	if starting:
		text.append("The match is starting.")
	if consent.question != "":
		var new: Dictionary = consent.news(_shown) if consent.mine() == null or consent.no_was_for_more() else {}
		if not new.is_empty():
			if not new.mods.is_empty():
				text.append("New: %s." % _some(new.mods))
			if not new.changed.is_empty():
				text.append("Changed: %s." % _some(new.changed))
			if not new.gone.is_empty():
				text.append("No longer on: %s." % _some(new.gone))
			if consent.no_was_for_more():
				text.append("Your no still counts, unless you agree now.")
		if _shown == "" and not consent.has_answered():
			_shown = consent.question
	_news.text = " ".join(text)
	_news.visible = not text.is_empty()


# Writing, going through the game's lobby with keys, holding a mouse button, or in an open list or another menu: it waits until that is done.
func _is_busy() -> bool:
	var at := get_viewport().gui_get_focus_owner()
	if at is LineEdit or at is TextEdit:
		if _since_key < WRITING or at.has_ime_text():
			return true
	return _since_choice < 1.0 or Input.get_mouse_button_mask() != 0 or is_covered.call() \
			or get_viewport().get_embedded_subwindows().any(func(w): return w.visible and (w.popup_window or w.exclusive))


func _press(yes: bool) -> void:
	if _hold > 0.0 or _code == "":
		return
	var code := _code
	_put_off = ""
	_shut()
	answered.emit(yes, code)


func _decide_later() -> void:
	_put_off = consent.question
	_shut()


# The game's menu listens to keys, too. While this is open, none of them gets there, so nobody
# leaves the lobby with Escape or agrees with an Enter that was meant for the chat.
func _input(event: InputEvent) -> void:
	if event is InputEventMouseButton:
		_by_key = false              # a click leaves the focus on a button, even on one that is off
		if _way_back != "":
			_way_back = ""
			_update_chip()
	var key := 0
	var is_echo := false
	if event is InputEventKey:
		key = event.keycode
		is_echo = event.echo
		_since_key = 0.0
	elif event is InputEventJoypadButton:
		key = PAD.get(event.button_index, 0)
	elif event is InputEventJoypadMotion:
		_on_stick(event)
		return
	elif event is InputEventGesture or event is InputEventScreenTouch or event is InputEventScreenDrag:
		# Godot makes clicks of its own out of a touch, and those reach our buttons.
		if _is_open and not is_covered.call():
			if event is InputEventPanGesture:
				_scroll.scroll_vertical += int(event.delta.y * 20.0)
			get_viewport().set_input_as_handled()
		return
	else:
		return
	if key == menu_key or is_covered.call():
		return
	if not _is_open:
		if key in [KEY_UP, KEY_DOWN, KEY_LEFT, KEY_RIGHT, KEY_ENTER, KEY_KP_ENTER]:
			_since_choice = 0.0
		if event.pressed and not is_echo and _after <= 0.0:
			_held = 0                # let go while another window had the keys
		if key != 0 and (key == _held or (_after > 0.0 and key in [KEY_ESCAPE, KEY_ENTER, KEY_KP_ENTER, KEY_SPACE])):
			get_viewport().set_input_as_handled()
			if not event.pressed:
				_held = 0
		elif event.pressed and not is_echo and _is_way_back(event) and _chip.visible:
			get_viewport().set_input_as_handled()
			_open(true)
			_taken[_which(event)] = true         # the game hasn't heard of it, so not of its end either
		return
	if key == KEY_F11:
		return                       # the game goes to the whole screen and back
	# A key that was down before this opened, such as push to talk: the game has to hear that it's let go.
	var which := _which(event)
	if event.pressed:
		_taken[which] = true
	elif not _taken.erase(which):
		return
	get_viewport().set_input_as_handled()
	if key == KEY_TAB and event.shift_pressed:
		return                       # opens and closes Steam's overlay, and Agree would be chosen after that
	if not event.pressed or (event is InputEventKey and (event.alt_pressed or event.ctrl_pressed or event.meta_pressed)):
		return                       # Alt and Tab only leaves the window
	_way_back = "Tab" if event is InputEventKey else "Y"
	var all := _choices()
	var at := all.find(get_viewport().gui_get_focus_owner()) if _by_key else -1
	match key:
		KEY_ESCAPE:
			if not is_echo:
				_held = key
				_decide_later()
		KEY_TAB, KEY_RIGHT, KEY_LEFT:
			_choose(-1 if key == KEY_LEFT else 1)
		KEY_DOWN:
			_scroll.scroll_vertical += 60
		KEY_UP:
			_scroll.scroll_vertical -= 60
		KEY_PAGEDOWN:
			_scroll.scroll_vertical += int(_scroll.size.y * 0.9)
		KEY_PAGEUP:
			_scroll.scroll_vertical -= int(_scroll.size.y * 0.9)
		KEY_HOME:
			_scroll.scroll_vertical = 0
		KEY_END:
			_scroll.scroll_vertical = int(_list.size.y)
		KEY_ENTER, KEY_KP_ENTER, KEY_SPACE:
			if at >= 0 and not is_echo:
				_held = key
				all[at].pressed.emit()


# A gamepad's stick: to the sides through the buttons, up and down through the list. The throttle of
# a flight stick or a pedal can report a full push all the time. So a push only counts from the middle.
func _on_stick(event: InputEventJoypadMotion) -> void:
	if is_covered.call():
		return
	if _is_open:
		get_viewport().set_input_as_handled()
	if not event.axis in [JOY_AXIS_LEFT_X, JOY_AXIS_LEFT_Y, JOY_AXIS_RIGHT_Y]:
		return
	var which := [event.device, event.axis]
	var much := absf(event.axis_value)
	if much < 0.3:
		_sticks[which] = 0
		if event.axis != JOY_AXIS_LEFT_X:
			_stick_down = 0.0
		return
	if not _sticks.has(which):
		return
	if event.axis != JOY_AXIS_LEFT_X:
		_stick_down = event.axis_value
	if much > 0.5 and _sticks[which] == 0:
		_sticks[which] = 1
		if not _is_open:
			_since_choice = 0.0 if event.axis != JOY_AXIS_RIGHT_Y else _since_choice
		elif event.axis == JOY_AXIS_LEFT_X:
			_way_back = "Y"
			_choose(1 if event.axis_value > 0.0 else -1)


# The next button for somebody without a mouse.
func _choose(step: int) -> void:
	var all := _choices()
	if all.is_empty():
		return
	var at := all.find(get_viewport().gui_get_focus_owner()) if _by_key else -1
	all[posmod(at + step, all.size()) if at >= 0 else 0].grab_focus()
	_by_key = true


func _choices() -> Array:
	return [_catch_up, _later, _no, _yes].filter(func(b): return b.visible and not b.disabled)


static func _which(event: InputEvent) -> Array:
	return [event.get_class(), event.keycode if event is InputEventKey else event.button_index]


# The game's lobby can be used with keys alone, and the small button isn't among its buttons.
func _is_way_back(event: InputEvent) -> bool:
	if event is InputEventJoypadButton:
		return _way_back == "Y" and event.button_index == JOY_BUTTON_Y
	var at := get_viewport().gui_get_focus_owner()
	return _way_back == "Tab" and event.keycode == KEY_TAB and not (at is LineEdit or at is TextEdit) \
			and not (event.shift_pressed or event.alt_pressed or event.ctrl_pressed or event.meta_pressed)


# --- What it shows -------------------------------------------------------------------------------

# The small button may not grow over the game's page.
func _short(name: String, wide := 130.0) -> String:
	var out := name
	while _font(620).get_string_size(out, HORIZONTAL_ALIGNMENT_LEFT, -1, 14).x > wide and out.length() > 1:
		out = out.trim_suffix("…").left(-1).strip_edges() + "…"
	return out


static func _some(names: Array) -> String:
	if names.size() == 1:
		return names[0]
	if names.size() > 3:
		return "%s and %d more" % [", ".join(names.slice(0, 3)), names.size() - 3]
	return "%s and %s" % [", ".join(names.slice(0, -1)), names[-1]]


# Or a name in Arabic would turn the rest of the sentence around.
static func _apart(name: String) -> String:
	return "\u2068%s\u2069" % name


func _update_chip() -> void:
	var rows: Array = consent.rows()
	var people: Array = consent.people()
	var away: Array = consent.away()
	if is_open() or not _may or (away.is_empty() and rows.is_empty()):
		_chip.hide()
		return
	var text := "Mods in this lobby: %d" % rows.size()
	var colour := SOFT
	if people.size() == 1:
		text = "Your mods: %d. Whoever joins is asked" % rows.size() if rows.any(consent.depends) else "Your mods: %d" % rows.size()
	if consent.kept_off():
		text = "Mods stay off: see why"
		if consent.i_lead():         # They can do something about it.
			colour = WARN
	match consent.state():
		"yes":
			text = "Mods: everyone agreed"
			colour = GOOD
			# A yes doesn't bring a mod to those who lack it, and nobody else would tell them.
			var lacking := _to_get()
			var off: int = consent.missing().size() - lacking
			var late := rows.filter(consent.is_stuck).size()
			if lacking > 0:
				text += ", %d missing here" % lacking
				colour = GOLD
			elif off > 0:
				text += ", %d switched off here" % off
				colour = GOLD
			elif late > 0:
				text += ", %d not on yet" % late
				colour = WARN
		"no":
			text = "Mods stay off in this match"
		"wait":
			var waiting := people.filter(func(p): return p.said == null)
			if _blocked(people):
				text = "Mods stay off: see why"
			elif consent.mine() == null:
				text = "Mods: your answer is missing" if waiting.size() > 1 else "Mods: everyone waits for your answer"
				colour = GOLD
			else:
				text = "Mods: waiting for %s" % (_apart(_short(waiting[0].name, 70.0 if consent.i_lead() else 130.0)) if waiting.size() == 1 else "%d players" % waiting.size())
			if consent.i_lead() and not _blocked(people):
				text = text.replace("Mods:", "No mods at START yet:")
	# Unless something is wanted from this player.
	if not away.is_empty() and colour != GOLD:
		text = "%s to change mods" % (_short(away[0].name) + " is restarting" if away.size() == 1 else "%d players are restarting" % away.size())
		colour = SOFT
	_chip.text = text + (" (%s)" % _way_back if _way_back != "" else "")
	for n in ["font_color", "font_hover_color", "font_pressed_color", "font_focus_color"]:
		_chip.add_theme_color_override(n, colour)
	_chip.show()


func _fill() -> void:
	var asks: bool = consent.question != ""
	var said = consent.mine()
	_title.text = "May these mods be on in this lobby's matches?" if asks else "Mods in this lobby"
	var people: Array = consent.people()
	var blocked := _blocked(people)
	if asks and blocked:
		_title.text = "These mods stay off for now"
		_about.text = "Nobody can be asked about them at the moment. Everyone can still play. The reason is below."
	elif said != false and consent.state() == "no" and consent.i_lead():
		_about.text = "Somebody would rather play without them, so they stay off. You can start as usual. If it is only about one of them, turn that one off with %s: then they are asked about the rest." % OS.get_keycode_string(menu_key)
	elif asks:
		_about.text = "They are only turned on if everyone agrees. If anyone says no, they stay off and everyone can still play. Your answer holds for every match in this lobby, also when others join, as long as the mods stay the same."
	elif people.size() == 1:
		_about.text = "Nobody else is here yet. Whoever joins sees this list, and everyone is asked. If you want other mods, change them before anybody joins: after that, everyone is asked again."
	elif consent.kept_off():
		_about.text = "They stay off as the lobby is set now, so nobody is asked. Everyone can play as usual."
	else:
		_about.text = "There is nothing to decide right now."
	_where.text = _in_the_way()
	_where.visible = _where.text != ""
	var names := {}
	for p in people:
		names[p.id] = "You" if p.me else _apart(p.name)
	var rows: Array = consent.rows()
	var more := people.filter(func(p): return p.more > 0)
	var shows := JSON.stringify([rows, names, more.map(func(p): return [p.id, p.more]), consent.somebody_without(), blocked, consent.other_order(), consent.newer_loader(), rows.map(consent.other_settings), consent.kept_off(), consent.runs_on(), consent.can_choose_host(), consent.i_lead(), consent.off_here])
	if shows != _listed:
		_listed = shows
		_fill_list(rows, names, blocked, more)
	_clear(_who)
	for line in _lines(people):
		_who.add_child(_person(line))
	for p in consent.away():
		_who.add_child(_person({"who": [p.name], "text": "is restarting Defilade to change mods, and means to come back", "colour": FAINT}))
	# Only what would change something.
	_yes.visible = asks and said != true and not blocked
	_no.visible = asks and said != false and not blocked
	_later.text = "DECIDE LATER" if asks and said == null and not blocked else "CLOSE"


# Somebody's mods can't be shown, so nobody can say yes to them.
func _blocked(people: Array) -> bool:
	return consent.question != "" and people.any(func(p): return p.way == "unreadable")


func _fill_list(rows: Array, names: Dictionary, blocked: bool, more: Array) -> void:
	_clear(_list)
	var on := []
	var late := []
	var anyway := []
	var off := []
	var alone := []
	for row in rows:
		if row.asks == 0:
			anyway.append(row)
		elif row.asks == 3 and not row.kind in ["never", "reload"]:
			alone.append(row)
		elif consent.lacks(row):
			late.append(row)
		elif consent.depends(row):
			on.append(row)
		else:
			off.append(row)
	var nobody_asked: bool = blocked or consent.kept_off()
	_section("These mods" if blocked else "Stay off for now" if nobody_asked else "If everyone agrees", "", on, names)
	_section("Off until everyone has them", "" if nobody_asked else "Your answer counts for these too, but they can only be on once everyone has them.", late, names)
	var order: Array = consent.other_order()
	for one in order.slice(0, MOST_ORDERS):
		_list.add_child(_wrapped(_other_order(one, rows, names), 13, WARN))
	if order.size() > MOST_ORDERS:
		_list.add_child(_wrapped("That goes for %d more pairs of mods." % (order.size() - MOST_ORDERS) if order.size() > MOST_ORDERS + 1 else "That goes for 1 more pair of mods.", 13, WARN))
	if not order.is_empty():
		_list.add_child(_wrapped("A mod that was loaded during the game comes last until Defilade is restarted. Otherwise, use the same mod list in the mod manager, which sets the order too.", 13, SOFT))
	# Mods that are only at the host or only here do the same whatever the others have.
	if consent.newer_loader() != "" and on.any(func(row): return row.kind in ["", "everyone"]):
		_list.add_child(_wrapped("Your DefiladeSE is version %s, and somebody here has %s. Some of these mods may do less in your game, so the match can turn out differently for you. The mod manager shows where to get the new one." % [consent.loader, consent.newer_loader()], 13, WARN))
	_section("On whatever you answer", "These mods don't check whether a match is online, so your answer doesn't change them.", anyway, names)
	_section("Decide for themselves", "These mods look at the connection themselves. They hold back in a match as they always do, whatever you answer.", alone, names)
	_section("Off in this match", "", off, names)
	for p in more:
		_list.add_child(_wrapped("%s %s %s that the list has no room for. Your answer doesn't change %s." % [names[p.id], "have" if p.me else "has",
			"1 more mod" if p.more == 1 else "%d more mods" % p.more, "it" if p.more == 1 else "them"], 13, SOFT))


# The match may run on another PC than that of the player who opened the lobby. Without the
# companion there, nothing comes on, and nobody would know why.
func _in_the_way() -> String:
	if not consent.kept_off():
		return ""
	return "The match is set to run on %s's PC, and they play without the mod manager. %s" % [_apart(consent.runs_on().name), _runs_on_advice()]


func _runs_on_advice() -> String:
	if not consent.can_choose_host():
		return "In this kind of lobby it always runs on the PC of the player who opened it."
	return "%s can choose the PC of another player who has a seat, with \"Runs on\" in the lobby." % ("You" if consent.i_lead() else _apart(consent.leader()))


# What isn't the list keeps its size, and the list gets the rest. In every frame, because labels
# only know their height once they have been laid out.
func _fit() -> void:
	var others := _pane.get_combined_minimum_size().y - _scroll.custom_minimum_size.y
	# With much to say and many people, all of it gets smaller. Or the buttons would leave the window.
	if absf(others + 84.0 - _needs) > 0.5:
		_needs = others + 84.0
		_on_size()
	var high := clampf(_list.get_combined_minimum_size().y, 0.0, clampf(_root.size.y - 24.0 - others, 60.0, MOST_LIST))
	if not is_equal_approx(high, _scroll.custom_minimum_size.y):
		_scroll.custom_minimum_size.y = high
	if not _pane.size.is_equal_approx(_pane.get_combined_minimum_size()):
		_pane.get_parent().queue_sort()


func _section(name: String, about: String, rows: Array, names: Dictionary) -> void:
	if rows.is_empty():
		return
	var head := _label(name if rows.size() < 4 else "%s: %d mods" % [name, rows.size()], 12, FAINT, 620)
	head.uppercase = true
	head.language = "en"             # Turkish has another large i
	_list.add_child(head)
	if about != "":
		_list.add_child(_wrapped(about, 13, FAINT))
	for row in rows.slice(0, MOST_ROWS):
		_list.add_child(_row(row, names))
	if rows.size() > MOST_ROWS:
		_list.add_child(_label("and %d more" % (rows.size() - MOST_ROWS), 14, SOFT))
	var gap := Control.new()
	gap.custom_minimum_size.y = 6
	_list.add_child(gap)


func _row(row: Dictionary, names: Dictionary) -> Control:
	var out := VBoxContainer.new()
	out.add_theme_constant_override("separation", 2)
	var top := HBoxContainer.new()
	top.add_theme_constant_override("separation", 10)
	var name := _label(row.name, 16, INK, 600)
	name.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	name.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	top.add_child(name)
	var tag := _label(KIND[row.kind][0], 13, WARN if row.kind in ["", "never", "reload"] else GOLD, 600)
	top.add_child(tag)
	out.add_child(top)
	var about: String = ABOUT.get(row.id, KIND[row.kind][1])
	if row.kind == "" and row.hint != "":
		about += " Our guess from its files: %s." % KIND[row.hint][0].to_lower()
	if row.asks == 2:
		about += " It may run online already, that can't be told from its files."
	out.add_child(_wrapped(about, 13, SOFT))
	var have := PackedStringArray()
	for v in row.versions:
		var who := _who_has(v.who, names)
		if not have.is_empty() and who.begins_with("You"):
			who = "you" + who.substr(3)
		have.append(who + (" version " + v.version if v.version != "" else " it"))
	out.add_child(_wrapped("; ".join(have) + ".", 13, FAINT))
	if row.kind == "host" and consent.is_stuck(row):
		var on: Dictionary = consent.runs_on()
		out.add_child(_wrapped("The match is set to run on %s, which doesn't have it, so it won't run. %s" % ["your PC" if on.me else _apart(on.name) + "'s PC", _runs_on_advice()], 13, WARN))
	if row.versions.size() > 1:
		var text := "The files differ between players."
		var numbers: Array = row.versions.map(func(v): return v.version)
		if numbers.any(func(n): return n != "" and numbers.count(n) > 1):
			text = "The files differ between players, although the version number is the same. Whoever changed theirs or has an older download can get it again from its page."
		if row.kind in ["", "everyone"]:
			text += " It stays off until they are the same."
		out.add_child(_wrapped(text, 13, WARN))
	elif consent.lacks(row):
		out.add_child(_wrapped(_who_lacks(row, consent.lacking(row), names), 13, WARN))
	elif row.kind in ["", "everyone"] and row.asks in [1, 2] and consent.somebody_without():
		out.add_child(_wrapped("Somebody here plays without the mod manager, so it can't be on.", 13, WARN))
	elif row.kind in ["", "everyone"] and not consent.other_settings(row).is_empty():
		out.add_child(_wrapped("%s other settings for it than you, so it may not do the same for everyone. You find yours with %s." % [_who_has(consent.other_settings(row), names, false), OS.get_keycode_string(menu_key)], 13, WARN))
	return out


func _other_order(one: Dictionary, rows: Array, names: Dictionary) -> String:
	var called: Array = one.mods.map(func(id): return rows.filter(func(r): return r.id == id)[0].name)
	return "%s and %s change the same things, and %s loads them the other way round. The match can turn out differently for you two." % [called[0], called[1], names[one.who]]


# How many mods are missing here that the player has to fetch first.
func _to_get() -> int:
	return consent.missing().filter(func(m): return not consent.off_here.get(m.id) == m.print).size()


func _who_lacks(row: Dictionary, ids: Array, names: Dictionary) -> String:
	if consent.is_off_here(row):
		return "You have it, but it's switched off. You can turn it on in the %s menu." % OS.get_keycode_string(menu_key)
	if consent.line.me() in ids:
		return "You don't have it, or it isn't running here."
	return "%s %s have it, or it isn't running there." % [_some(ids.map(func(id): return names[id])), "doesn't" if ids.size() == 1 else "don't"]


func _who_has(ids: Array, names: Dictionary, may_be_all := true) -> String:
	if may_be_all and ids.size() == names.size():
		return "Everyone has"
	var who := PackedStringArray(ids.map(func(id): return names.get(id, "?")))
	if consent.line.me() in ids:
		who.remove_at(ids.find(consent.line.me()))
		who.insert(0, "You")
	if who.size() == 1:
		return who[0] + (" have" if who[0] == "You" else " has")
	return ", ".join(who.slice(0, -1)) + " and " + who[-1] + " have"


# [{who, text, colour}]: a line for each player, or for each answer if there are many.
func _lines(people: Array) -> Array:
	var out := []
	var blocked := _blocked(people)
	for p in people:
		var line := _line(p)
		if line.text == "" and blocked:
			continue                 # only those who are the reason
		line.who = ["You" if p.me else p.name]
		var same: Array = out.filter(func(l): return l.text == line.text) if people.size() > FEW and not p.me else []
		if same.is_empty() or same[0].me:
			line.me = p.me
			out.append(line)
		else:
			same[0].who.append(p.name)
	return out


func _line(p: Dictionary) -> Dictionary:
	var text := "hasn't answered yet" if not p.me else "haven't answered yet"
	var colour := FAINT
	if p.way == "unreadable":
		colour = WARN
		if p.why == "many":
			text = "%s too many mods on to show them all, so nobody can agree to them. Fewer mods would help." % ("have" if p.me else "has")
		elif p.why == "newer":
			text = "has a newer version of the mod manager. Update yours, then you can agree."
		elif p.why == "older":
			text = "has an older version of the mod manager. Nobody can agree until they update it."
		else:
			text = "has a list of mods that can't be read, so nobody can agree to it"
	elif p.way == "unknown":
		text = "just came in"
	elif consent.question == "" or _blocked(consent.people()):
		text = "plays without the mod manager" if p.way == "chat" else ""
	elif p.said == true:
		text = "agreed"
		colour = GOOD
	elif p.said == false:
		# Nobody has to explain themselves here, so it doesn't stand out.
		text = "would rather play without them"
	elif p.way == "chat":
		text = "is asked in chat, because they play without the mod manager" if _chat_shown \
			else "can't be asked now: they play without the mod manager, and this kind of battle has no chat in the lobby"
	return {"text": text, "colour": colour, "me": false}


func _person(line: Dictionary) -> Control:
	var out := HBoxContainer.new()
	out.add_theme_constant_override("separation", 10)
	var name := _label(line.who[0] if line.who.size() == 1 else "%d players" % line.who.size(), 14, INK)
	name.custom_minimum_size.x = 200
	name.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	name.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	out.add_child(name)
	var text: String = line.text
	if line.who.size() > 1:
		for pair in [["hasn't", "haven't"], ["is asked", "are asked"], ["plays", "play"], ["has ", "have "]]:
			if text.begins_with(pair[0]):
				text = pair[1] + text.trim_prefix(pair[0])
		text += " (%s)" % ", ".join(line.who)
	out.add_child(_wrapped(text, 14, line.colour))
	return out


# --- Building it ---------------------------------------------------------------------------------

func _build() -> void:
	_root = Control.new()
	_root.mouse_filter = Control.MOUSE_FILTER_IGNORE
	# The words are English, so it isn't mirrored in Arabic or Hebrew. The small button would lie
	# over the game's page.
	_root.layout_direction = Control.LAYOUT_DIRECTION_LTR
	add_child(_root)
	_back = ColorRect.new()
	_back.color = Color(0, 0, 0, SHADE)
	_back.set_anchors_preset(Control.PRESET_FULL_RECT)
	_back.mouse_filter = Control.MOUSE_FILTER_STOP
	_back.mouse_force_pass_scroll_events = false      # or the wheel would turn something in the game
	_root.add_child(_back)
	var middle := CenterContainer.new()
	middle.set_anchors_preset(Control.PRESET_FULL_RECT)
	middle.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_back.add_child(middle)
	_pane = PanelContainer.new()
	var sheet := _box(Color(0.035, 0.045, 0.055, 0.97), 30, 26)
	sheet.border_width_top = 2
	sheet.border_color = GOLD
	_pane.add_theme_stylebox_override("panel", sheet)
	_pane.custom_minimum_size.x = WIDE
	middle.add_child(_pane)
	var all := VBoxContainer.new()
	all.add_theme_constant_override("separation", 12)
	_pane.add_child(all)
	_title = _label("", 24, INK, 620)
	all.add_child(_title)
	_about = _wrapped("", 15, SOFT)
	all.add_child(_about)
	_news = _wrapped("", 14, GOLD)
	all.add_child(_news)
	_where = _wrapped("", 14, WARN)
	all.add_child(_where)
	all.add_child(_rule())
	_scroll = ScrollContainer.new()
	_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	all.add_child(_scroll)
	var inset := MarginContainer.new()
	inset.add_theme_constant_override("margin_right", 14)
	inset.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_scroll.add_child(inset)
	_list = VBoxContainer.new()
	_list.add_theme_constant_override("separation", 10)
	inset.add_child(_list)
	all.add_child(_rule())
	_who = VBoxContainer.new()
	_who.add_theme_constant_override("separation", 4)
	all.add_child(_who)
	var feet := HBoxContainer.new()
	feet.add_theme_constant_override("separation", 10)
	all.add_child(feet)
	_catch_up = _button("GET MISSING MODS", false)
	_catch_up.pressed.connect(func() -> void: wants_missing.emit())
	feet.add_child(_catch_up)
	var push := Control.new()
	push.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	feet.add_child(push)
	_later = _button("DECIDE LATER", false)
	_later.pressed.connect(_decide_later)
	feet.add_child(_later)
	_no = _button("KEEP THEM OFF", false)
	_no.pressed.connect(_press.bind(false))
	feet.add_child(_no)
	_yes = _button("AGREE", true)
	_yes.pressed.connect(_press.bind(true))
	feet.add_child(_yes)
	_chip = _button("", false)
	_chip.add_theme_font_size_override("font_size", 14)
	_chip.set_anchors_preset(Control.PRESET_TOP_RIGHT)
	_chip.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	_chip.offset_right = -24
	_chip.offset_left = -24
	_chip.offset_top = 64
	_chip.focus_mode = Control.FOCUS_NONE      # the game's menu goes from button to button by itself
	_chip.pressed.connect(func() -> void: _open(true))
	_root.add_child(_chip)


func _font(weight: int) -> Font:
	if not _fonts.has(weight):
		var made := SystemFont.new()
		made.font_names = ["Inter", "Segoe UI", "Helvetica Neue", "Noto Sans"]
		made.font_weight = weight
		_fonts[weight] = made
	return _fonts[weight]


func _label(text: String, size: int, colour: Color, weight := 450) -> Label:
	var made := Label.new()
	made.auto_translate_mode = Node.AUTO_TRANSLATE_MODE_DISABLED
	made.text = text
	made.text_direction = Control.TEXT_DIRECTION_LTR
	made.add_theme_font_override("font", _font(weight))
	made.add_theme_font_size_override("font_size", size)
	made.add_theme_color_override("font_color", colour)
	made.mouse_filter = Control.MOUSE_FILTER_IGNORE
	return made


func _wrapped(text: String, size: int, colour: Color) -> Label:
	var made := _label(text, size, colour)
	made.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	made.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	return made


func _rule() -> ColorRect:
	var made := ColorRect.new()
	made.color = LINE
	made.custom_minimum_size.y = 1
	made.mouse_filter = Control.MOUSE_FILTER_IGNORE
	return made


func _box(fill: Color, left: float, top: float) -> StyleBoxFlat:
	var made := StyleBoxFlat.new()
	made.bg_color = fill
	made.set_corner_radius_all(2)
	made.content_margin_left = left
	made.content_margin_right = left
	made.content_margin_top = top
	made.content_margin_bottom = top
	return made


func _button(text: String, main: bool) -> Button:
	var made := Button.new()
	made.auto_translate_mode = Node.AUTO_TRANSLATE_MODE_DISABLED
	made.text = text
	made.add_theme_font_override("font", _font(620))
	made.add_theme_font_size_override("font_size", 15)
	_dress(made, main)
	return made


func _dress(made: Button, main: bool) -> void:
	for n in ["font_color", "font_hover_color", "font_focus_color", "font_pressed_color", "font_hover_pressed_color"]:
		made.add_theme_color_override(n, Color(0.08, 0.075, 0.06) if main else INK)
	made.add_theme_color_override("font_disabled_color", FAINT)
	var looks := {"normal": GOLD if main else Color(0.12, 0.13, 0.15, 0.95), "hover": GOLD.lightened(0.18) if main else Color(0.2, 0.21, 0.23, 0.95),
		"disabled": Color(0.1, 0.11, 0.12, 0.95)}
	looks["pressed"] = looks["hover"]
	for n in looks:
		var box := _box(looks[n], 20, 11)
		box.set_border_width_all(1)
		box.border_color = Color(1, 1, 1, 0.14)
		made.add_theme_stylebox_override(n, box)
	var ring := _box(Color.TRANSPARENT, 20, 11)
	ring.set_border_width_all(2)
	ring.set_expand_margin_all(3)
	ring.border_color = INK if main else GOLD
	made.add_theme_stylebox_override("focus", ring)


func _clear(box: Control) -> void:
	for c in box.get_children():
		box.remove_child(c)
		c.queue_free()
