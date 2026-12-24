extends CanvasLayer
# dmm-lobby-mods-not-for-release
# Part of the companion mod for agreed lobbies. "Get missing mods" in the pop-up opens this small
# window. It hands the host's mods to Defilade Mod Management as a list, also in the clipboard in case
# nobody takes it there, and ticks off what has arrived. It also tells the manager which lobby this is, and closes the game
# when the manager asks, so that it can come back to the same lobby with other mods. After such a
# restart it tells the manager and the player if the game didn't get in, and offers another try.
# Whether somebody gets in stays the game's business: a try is the game's own way of joining.
# It never loads or downloads anything. The text has to stay what crates/dmm-core/src/share.rs reads.

const HERE := "here.json"
const PAD := {JOY_BUTTON_A: KEY_ENTER, JOY_BUTTON_B: KEY_ESCAPE, JOY_BUTTON_DPAD_LEFT: KEY_LEFT, JOY_BUTTON_DPAD_RIGHT: KEY_RIGHT}
const LEAVE := "leave.json"
const LEFT := "left.json"
const BACK := "back.json"
const CAME := "came.json"
const WANTED := "wanted.json"
const OPENED := "opened.json"
# The window stays this long once nothing is missing, to be read.
const DONE_MS := 2500
# So long the game may take to get an answer from Steam, counted from its first frame here.
const JOIN_MS := 30000
# The lobby's owner gives out a seat within a moment. Later the player may have chosen one.
const SEAT_MS := 10000
const EVERY_MS := 500
const SHORT_PAGE := "nexusmods.com/defilade/mods/"
const MOST_MODS := 500
const LONGEST := 80
const LONGEST_ID := 100
const ROWS := 12
# So long the others' games get to hear that this player is coming back.
const NOTICE := 0.7
# A second click or Escape right after closing was still meant for this window.
const AFTER := 0.4
# The colours of the pop-up.
const INK := Color(0.94, 0.95, 0.96)
const FAINT := Color(0.56, 0.6, 0.65)
const GOLD := Color(0.88, 0.74, 0.46)
const GOOD := Color(0.55, 0.8, 0.6)

var _api
var _se
var _asking
var _next := 0
var _last := 0
var _told := ""
# What was missing since the window opened, so that it can be ticked off.
var _wanted: Array = []
# What is in the clipboard, to notice when something else is missing since.
var _copied: Array = []
# The last list for the manager, and whether it shows that one.
var _sent := 0
var _opened := false
# Since when nothing is missing, or 0.
var _done_since := 0
var _shield: ColorRect
var _closed_at := -1.0
var _by_key := false
# The buttons that Tab goes through.
var _keys: Array = []
# The lobby to go back to: {number, lobby, seat}, and since when.
var _back := {}
var _back_since := 0
var _in_since := 0
var _back_told := 0
var _miss: Control
var _panel: Control
var _rows: VBoxContainer
var _say: Label
var _copy: Button
var _shut: Button

# Before add_child. `asking` is the node with the question (asking.gd).
func setup(api, asking) -> void:
	_api = api
	_se = api.get_se()
	_asking = asking
	layer = 120                      # over the pop-up, under DefiladeSE's menu
	process_mode = Node.PROCESS_MODE_ALWAYS
	# Keeps clicks from the lobby's page underneath. Godot would still hand on the mouse wheel.
	_shield = ColorRect.new()
	_shield.color = Color(0, 0, 0, 0.45)
	_shield.set_anchors_preset(Control.PRESET_FULL_RECT)
	_shield.mouse_force_pass_scroll_events = false
	_shield.hide()
	add_child(_shield)
	# What was asked before this game is settled.
	_last = int(_read(_api.resolve_path(LEAVE)).get("number", 0))
	_asking.get_missing.connect(open)
	_asking.changed.connect(_on_changed)

func _process(_delta: float) -> void:
	if not _is_covered() and _shield.visible and not _is_settling():
		_shield.hide()
	var now := Time.get_ticks_msec()
	if now < _next or DisplayServer.get_name() == "headless":
		return
	_next = now + EVERY_MS
	var here := _here()
	if here.lobby != "" and not here.match:
		here.other_files = _other_files()
	if is_open() and (here.match or here.lobby == ""):
		close()
	_look_done(now)
	_look_opened()
	_look_back(here, now)
	var text := JSON.stringify(here)
	if text != _told and _write(HERE, text):
		_told = text
	var asked := _read(_api.resolve_path(LEAVE))
	var number := int(asked.get("number", 0))
	if number == _last or number == 0 or asked.get("off", false):
		return
	_last = number
	var why := "The match has begun, so Defilade stays open." if here.match else ""
	_write(LEFT, JSON.stringify({"number": number, "problem": why}))
	if why == "":
		_asking.consent.going_to_restart()
		# As the game's own Quit button does.
		get_tree().create_timer(NOTICE).timeout.connect(get_tree().quit)

# ---- Coming back after a restart ----

func _look_back(here: Dictionary, now: int) -> void:
	var wish := _read(_api.resolve_path(BACK))
	var number := int(wish.get("number", 0))
	if number != 0 and number != int(_back.get("number", 0)) and str(wish.get("lobby", "")).is_valid_int():
		_back = {"number": number, "lobby": str(wish.lobby), "seat": str(wish.get("seat", ""))}
		_back_since = now
		_in_since = 0
		_close_miss()
	if _back.is_empty():
		return
	if here.lobby == _back.lobby:
		_close_miss()
		if _in_since == 0:
			_in_since = now
		if _back.seat != "" and (now - _in_since > SEAT_MS or here.match or _take_seat(_back.seat)):
			_back.seat = ""
		return
	if here.lobby != "" or here.match or _in_since != 0:
		# Another lobby or a battle, or they were in and have left again.
		_close_miss()
		return
	if _back_told == _back.number:
		return
	var why := _why_not(now)
	if why != "" and _write(CAME, JSON.stringify({"number": _back.number, "problem": why})):
		_back_told = _back.number
		_show_miss(why)

# "" as long as there may still be an answer.
func _why_not(now: int) -> String:
	var lobbies = _lobbies()
	var late := now - _back_since > JOIN_MS
	if lobbies == null:
		return "Defilade has no connection to Steam. Start Steam, then start Defilade again." if late else ""
	# The game's own words, such as that the lobby is full. While it is asking, `_pending` is set.
	var status = lobbies.get("status")
	if lobbies.get("_pending") is int and lobbies.get("_pending") == 0 and status is String and status != "" and not status.ends_with("..."):
		return _plain(status, 200)
	return "Steam gave no answer. The lobby may be closed." if late else ""

# The seat from before the restart, if nobody has it. True once there is nothing more to do.
func _take_seat(seat: String) -> bool:
	var lobbies = _lobbies()
	if lobbies == null or not lobbies.get("seats") is Dictionary or not lobbies.has_method("take_seat") or not lobbies.has_method("my_seat"):
		return true
	var mine: String = str(lobbies.my_seat())
	if mine == "":
		return false # Not yet, or still at the password door.
	if mine != seat and int(lobbies.seats.get(seat, -1)) == 0:
		lobbies.take_seat(seat)
	return true

func _try_again() -> void:
	var lobbies = _lobbies()
	if lobbies == null or not lobbies.has_method("join") or _here().match or _here().lobby != "":
		return
	_close_miss()
	_back_since = Time.get_ticks_msec()
	_back_told = 0
	_write(CAME, JSON.stringify({"number": _back.number, "problem": ""}))
	# As when the player accepts an invitation.
	lobbies.join(int(_back.lobby))

func _show_miss(why: String) -> void:
	_close_miss()
	_miss = Control.new()
	var box := _frame(_miss)
	box.add_child(_label("You aren't back in the lobby", 24))
	var say := _label(why, 16)
	say.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(say)
	var more := _label("If it is full, wait for a free place and try again. If it has closed, join or open another one. The mods are the ones from that lobby's list. To go back to your own, close Defilade and look at Defilade Mod Management.", 14, FAINT)
	more.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(more)
	var buttons := _buttons(box)
	var shut := _button("CLOSE", false)
	shut.pressed.connect(_close_miss)
	buttons.add_child(shut)
	_keys = [shut]
	if _lobbies() != null:
		var again := _button("TRY AGAIN", true)
		again.pressed.connect(_try_again)
		buttons.add_child(again)
		_keys.append(again)
	_cover()

func _close_miss() -> void:
	if is_instance_valid(_miss):
		_miss.queue_free()
		_uncover()
	_miss = null

# ---- The window with the mods ----

func is_open() -> bool:
	return is_instance_valid(_panel)

func open(missing: Array) -> void:
	_wanted = clean(missing)
	if _wanted.is_empty():
		return
	close()
	_copied = []
	_asking.aside(true)
	_done_since = 0
	_build()
	_on_copy()

func close() -> void:
	if not is_open():
		return
	_panel.queue_free()
	_panel = null
	_uncover()
	_asking.aside(false)

func _cover() -> void:
	_by_key = false
	_shield.color.a = 0.45
	_shield.show()

# A second click right after the one that closed it must not land on the game's page.
func _uncover() -> void:
	_shield.color.a = 0.0
	_closed_at = Time.get_ticks_msec() / 1000.0

func _is_covered() -> bool:
	return is_open() or is_instance_valid(_miss)

func _is_settling() -> bool:
	return _closed_at >= 0.0 and Time.get_ticks_msec() / 1000.0 - _closed_at < AFTER

# As in the pop-up: no key gets to the game's page, so nobody leaves the lobby with Escape. While
# DefiladeSE's menu is open, keys belong to that.
func _input(event: InputEvent) -> void:
	if event is InputEventMouseButton:
		_by_key = false
	var key := 0
	var is_echo := false
	if event is InputEventKey:
		key = event.keycode
		is_echo = event.echo
	elif event is InputEventJoypadButton:
		key = PAD.get(event.button_index, 0)
	else:
		return
	if key == _asking.menu_key() or _asking.is_covered() or not (_is_covered() or _is_settling()):
		return
	get_viewport().set_input_as_handled()
	if not event.pressed or not _is_covered():
		return
	if event is InputEventKey and (event.alt_pressed or event.ctrl_pressed or event.meta_pressed):
		return # Alt and Tab only goes to the manager.
	var all := _keys.filter(func(b): return b.visible)
	var at := all.find(get_viewport().gui_get_focus_owner())
	match key:
		KEY_ESCAPE:
			if not is_echo:
				close()
				_close_miss()
		KEY_TAB, KEY_RIGHT, KEY_LEFT:
			var back: bool = key == KEY_LEFT or (event is InputEventKey and event.shift_pressed)
			all[posmod(at + (-1 if back else 1), all.size())].grab_focus()
			_by_key = true
		KEY_ENTER, KEY_KP_ENTER, KEY_SPACE:
			# Only what was chosen with a key, because an Enter can be meant for the chat.
			if _by_key and at >= 0 and not is_echo:
				all[at].pressed.emit()

func _build() -> void:
	_panel = Control.new()
	var box := _frame(_panel)
	box.add_child(_label("Get missing mods", 24))
	_rows = VBoxContainer.new()
	box.add_child(_rows)
	_say = _label("", 16)
	_say.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(_say)
	var buttons := _buttons(box)
	_shut = _button("CLOSE", false)
	_shut.pressed.connect(close)
	buttons.add_child(_shut)
	_copy = _button("", true)
	_copy.pressed.connect(_on_copy)
	buttons.add_child(_copy)
	_keys = [_shut, _copy]
	_cover()

# In the middle of the screen. Returns what to put things into.
func _frame(over: Control) -> VBoxContainer:
	over.set_anchors_preset(Control.PRESET_FULL_RECT)
	over.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(over)
	var middle := CenterContainer.new()
	middle.set_anchors_preset(Control.PRESET_FULL_RECT)
	middle.mouse_filter = Control.MOUSE_FILTER_IGNORE
	over.add_child(middle)
	var frame := PanelContainer.new()
	frame.mouse_force_pass_scroll_events = false
	var look := StyleBoxFlat.new()
	look.bg_color = Color("14181c")
	look.border_color = Color(1, 1, 1, 0.14)
	look.set_border_width_all(1)
	look.set_corner_radius_all(2)
	look.set_content_margin_all(24)
	frame.add_theme_stylebox_override("panel", look)
	middle.add_child(frame)
	var box := VBoxContainer.new()
	box.custom_minimum_size.x = 560
	box.add_theme_constant_override("separation", 12)
	frame.add_child(box)
	return box

func _buttons(box: Control) -> HBoxContainer:
	var buttons := HBoxContainer.new()
	buttons.alignment = BoxContainer.ALIGNMENT_END
	buttons.add_theme_constant_override("separation", 12)
	box.add_child(buttons)
	return buttons

func _button(text: String, main: bool) -> Button:
	var made := Button.new()
	made.auto_translate_mode = Node.AUTO_TRANSLATE_MODE_DISABLED
	made.text = text
	made.add_theme_font_size_override("font_size", 15)
	for n in ["font_color", "font_hover_color", "font_focus_color", "font_pressed_color", "font_hover_pressed_color"]:
		made.add_theme_color_override(n, Color(0.08, 0.075, 0.06) if main else INK)
	var plain := GOLD if main else Color(0.12, 0.13, 0.15)
	for n in ["normal", "hover", "pressed", "focus"]:
		var box := StyleBoxFlat.new()
		box.bg_color = plain if n == "normal" else plain.lightened(0.12)
		box.border_color = Color(1, 1, 1, 0.14)
		box.set_border_width_all(1)
		if n == "focus":
			box.draw_center = false
			box.border_color = INK if main else GOLD
			box.set_border_width_all(2)
			box.set_expand_margin_all(3)
		box.set_corner_radius_all(2)
		box.content_margin_left = 20
		box.content_margin_right = 20
		box.content_margin_top = 11
		box.content_margin_bottom = 11
		made.add_theme_stylebox_override(n, box)
	return made

# Names come from other players, so they are shown as plain text and never translated.
func _label(text: String, size: int, colour := INK) -> Label:
	var label := Label.new()
	label.text = text
	label.auto_translate_mode = Node.AUTO_TRANSLATE_MODE_DISABLED
	label.add_theme_font_size_override("font_size", size)
	label.add_theme_color_override("font_color", colour)
	return label

func _on_copy() -> void:
	var host := _host()
	var said := copy(host[0], host[1], host[2])
	_copied = host[0] if said == "" else []
	_hand_over(host)
	_show_rows()
	if said != "" and not _opened:
		_say.text = said

# The manager shows this list if it is open. The player asked for that with their click here, and
# it does no more than if they had pasted it there.
func _hand_over(host: Array) -> void:
	_sent = maxi(_sent + 1, int(Time.get_unix_time_from_system() * 1000.0))
	_opened = false
	if not host[0].is_empty():
		_write(WANTED, JSON.stringify({"number": _sent, "text": list_text(host[0], host[1], host[2])}))

func _look_opened() -> void:
	if is_open() and not _opened and int(_read(_api.resolve_path(OPENED)).get("number", 0)) == _sent:
		_opened = true
		_show_rows()

# So that the question comes back by itself, which is what the player is here for.
func _look_done(now: int) -> void:
	if not is_open() or not _left().is_empty():
		_done_since = 0
	elif _done_since == 0:
		_done_since = now
	elif now - _done_since > DONE_MS:
		close()

# The host can turn on another mod meanwhile, or somebody comes in with one.
func _on_changed() -> void:
	if not is_open():
		return
	for m in clean(_asking.consent.missing()):
		var at := _wanted.find_custom(func(w): return w[0] == m[0])
		if at < 0:
			_wanted.append(m)
		else:
			_wanted[at] = m
	_show_rows()

func _show_rows() -> void:
	if not is_open():
		return
	var left := _left()
	var mine := _mine()
	for old in _rows.get_children():
		_rows.remove_child(old)
		old.queue_free()
	# What is still missing comes first, so that a long list never hides it.
	var sorted := _wanted.filter(func(m): return left.has(m[0])) + _wanted.filter(func(m): return not left.has(m[0]))
	for m in sorted.slice(0, ROWS):
		var state := ""
		var colour := INK
		if left.has(m[0]) and mine.has(m[0]):
			state = "yours has other files" if m[2] == "" or _same(mine[m[0]], m[2]) else "you have %s" % mine[m[0]]
			colour = GOLD
		elif mine.has(m[0]):
			state = "loaded"
			colour = GOOD
		elif left.has(m[0]) and _rests(m[0]) != "":
			state = _rests(m[0])
			colour = GOLD
		elif not left.has(m[0]):
			state = "not needed any more"
			colour = FAINT
		_rows.add_child(_row("%s %s" % [m[1], m[2]], state, colour))
	if _wanted.size() > ROWS:
		_rows.add_child(_label("and %d more" % (_wanted.size() - ROWS), 16))
	_copy.show()
	var changed := not _copied.is_empty() and left.values().any(func(m): return not _copied.any(func(c): return c[0] == m[0] and c[2] == m[2]))
	if changed and _opened:
		# The manager has the old one open, so it gets the new one without another click here.
		var host := _host()
		_copied = host[0]
		_hand_over(host)
		_opened = true
		changed = false
	_copy.text = "COPY THE MOD LIST" if _copied.is_empty() else "COPY AGAIN"
	if left.is_empty():
		_say.text = "You have all of them now. Next comes the question about the mods."
		_copy.hide()
	elif left.keys().all(func(id): return not mine.has(id) and _rests(id) != ""):
		# A download wouldn't change anything, so don't send anybody to the manager.
		_copy.hide()
		_say.text = "What is missing is already on this PC. Press %s: the list of mods there turns it on again, or says why it couldn't start." % OS.get_keycode_string(_asking.menu_key())
	elif _opened:
		_copy.hide()
		_say.text = "Switch to Defilade Mod Management (%s+Tab). It has the list open, shows what to download and loads it into this game. You stay in the lobby." % ("Cmd" if OS.get_name() == "macOS" else "Alt")
	elif _copied.is_empty():
		_say.text = "Copy the list, then paste it into Defilade Mod Management. Nothing is downloaded or turned on until you say so there."
	elif changed:
		_say.text = "The mods in this lobby have changed since you copied the list. Copy it again and paste it into Defilade Mod Management once more. What you have already got stays."
	else:
		_say.text = "The list is copied. Go to Defilade Mod Management, open it if it is closed, and press %s there. It shows what to download and loads it into this game. You stay in the lobby." % ("Cmd+V" if OS.get_name() == "macOS" else "Ctrl+V")

# The mod on the left may be cut off, but never what is said about it.
func _row(text: String, state: String, colour: Color) -> HBoxContainer:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 16)
	var what := _label(text, 16, colour)
	what.clip_text = true
	what.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	what.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(what)
	if state != "":
		row.add_child(_label(state.left(40), 16, colour))
	return row

# By id, what is missing right now.
func _left() -> Dictionary:
	var left := {}
	for m in clean(_asking.consent.missing()):
		left[m[0]] = m
	return left

# Why a mod that is on this PC doesn't run, or "".
func _rests(id: String) -> String:
	var se = _api.get_se()
	var known = se.get("mods") if is_instance_valid(se) else null
	var record = known.get(id) if known is Dictionary else null
	match record.get("status") if record is Dictionary else "":
		"disabled":
			return "turned off here"
		"error":
			return "couldn't start here"
	return ""

# By id, the version of what is on here.
func _mine() -> Dictionary:
	var mine := {}
	for row in _asking.consent.rows():
		for v in row.versions:
			if _asking.consent.line.me() in v.who:
				mine[row.id] = _plain(str(v.version), LONGEST)
	return mine

# As share.rs compares them.
func _same(a: String, b: String) -> bool:
	return a.to_lower().lstrip("v") == b.to_lower().lstrip("v")

# Ids of mods that are here in the same version but with other files, which the manager can't see
# in a list. The version of a mod is left out where the lobby has no room for it.
func _other_files() -> Array:
	var mine := _mine()
	var left := _left()
	return left.keys().filter(func(id): return mine.has(id) and (left[id][2] == "" or _same(mine[id], left[id][2])))

# The whole list of the lobby's owner, so that the preset is the same as theirs, and a title. If the
# owner doesn't have the companion mod, or is us, the mods that are on here. What only others have
# and is missing comes on top, or the manager would say that all is there. Last, how many more mods
# the owner has on that the lobby has no room to name.
func _host() -> Array:
	var from := _owners()
	var list: Array = from[0].duplicate()
	for m in _left().values():
		var at := list.find_custom(func(l): return l[0] == m[0])
		if at < 0:
			list.append(m)
		else:
			list[at] = m
	return [list.slice(0, MOST_MODS), from[1], from[2]]

func _owners() -> Array:
	var owner_id: String = _here().owner
	for other in _asking.consent.others():
		if str(other.get("number")) == owner_id and not clean(other.get("mods")).is_empty():
			return [clean(other.mods), "Lobby of %s" % str(other.get("name", "")), int(other.get("more", 0))]
	return [clean(_asking.consent.my_mods()), "Mods for this lobby", 0]

# [[id, name, version, page], ...] of what the consent part knows about others' mods, cut to what a
# list can hold. The page is 0 if unknown.
func clean(from) -> Array:
	if from is Dictionary:
		from = from.values() # By id, still in load order.
	var list := []
	var seen := {}
	for m in from if from is Array else []:
		if list.size() >= MOST_MODS:
			break
		if not m is Dictionary or not m.get("id") is String:
			continue
		var id: String = m.id
		if id == "" or _plain(id, LONGEST_ID) != id or seen.has(id) or id.to_lower().begins_with("dmm_") or id.to_lower() == "defiladese":
			continue
		seen[id] = true
		var page := int(m.page) if m.get("page") is int or m.get("page") is float else 0
		var name := _plain(str(m.get("name", "")), LONGEST)
		list.append([id, name if name != "" else id, _plain(str(m.get("version", "")), LONGEST), page if page > 0 and page < 10000000 else 0])
	return list

# "" once it is in the clipboard, or why it isn't.
func copy(good: Array, title: String, more := 0) -> String:
	if good.is_empty():
		return "There are no mods to copy."
	var text := list_text(good, title, more)
	DisplayServer.clipboard_set(text)
	# Windows gives line ends back in its own way.
	if DisplayServer.clipboard_get().replace("\r\n", "\n") != text:
		return "The list couldn't be copied. Try again."
	return ""

func list_text(good: Array, title: String, more := 0) -> String:
	var out := "```\nDefilade mod list \"%s\": %s, in load order\n" % [_plain(title, LONGEST), "1 mod" if good.size() == 1 else "%d mods" % good.size()]
	for i in good.size():
		var m: Array = good[i]
		out += "%d. %s | %s | %s | %s\n" % [i + 1, m[1], m[2] if m[2] != "" else "?", m[0], SHORT_PAGE + str(m[3]) if m[3] > 0 else "no link"]
	if more > 0:
		out += "And %d more that the lobby had no room to name\n" % more
	return out + "To use it, copy all of this and choose Preset, Paste a list in Defilade Mod Management (%s208)\n```" % SHORT_PAGE

func _lobbies():
	var path := "res://scripts/core/net_lobby.gd"
	var script = load(path) if ResourceLoader.exists(path) else null
	var lobbies = script.get("i") if script is Script else null
	return lobbies if is_instance_valid(lobbies) else null

# The lobby's and its owner's numbers are text, because they are too long for a number in JSON.
# `people` is how many are in it, 0 if that can't be told, and `own` whether this player leads it.
# `with` is somebody else in it, for the way back.
func _here() -> Dictionary:
	var lobbies = _lobbies()
	var lobby = lobbies.get("lobby") if lobbies != null else 0
	var there: bool = lobby is int and lobby != 0
	var begun: bool = _api.is_in_match() or _api.is_online_mp() or (there and lobbies.get("state") != "open")
	var here := {"lobby": str(lobby) if there else "", "owner": str(lobbies.get("owner_id")) if there else "", "match": begun, "people": 0, "own": false, "with": "", "seat": "", "away": ""}
	if there:
		if lobbies.get("members") is Dictionary:
			here.people = lobbies.members.size()
		var link = lobbies.get("link")
		here.own = is_instance_valid(link) and link.get("my_id") is int and link.my_id == lobbies.get("owner_id")
		if here.people > 1 and is_instance_valid(link):
			here.with = str(lobbies.members.keys().filter(func(id): return id != link.get("my_id"))[0])
		if lobbies.has_method("my_seat"):
			here.seat = str(lobbies.my_seat())
		var away: Array = _asking.consent.away()
		if not away.is_empty():
			here.away = str(away[0].name)
	return here

func _plain(text: String, longest: int) -> String:
	var out := ""
	for c in text.left(longest * 4):
		var n := c.unicode_at(0)
		if c == "|":
			c = "/"
		elif c == "`" or c == "\"":
			c = "'"
		elif n == 0xA0 or n == 0x1680 or (n >= 0x2000 and n <= 0x200A) or n in [9, 10, 11, 12, 13, 0x85, 0x2028, 0x2029, 0x202F, 0x205F, 0x3000]:
			c = " "
		elif n < 32 or (n >= 0x7F and n < 0xA0) or n in [0xAD, 0x34F, 0x61C, 0x115F, 0x1160, 0x17B4, 0x17B5, 0x180E, 0x3164, 0xFEFF, 0xFFA0] or (n >= 0x200B and n <= 0x200F) or (n >= 0x202A and n <= 0x202E) or (n >= 0x2060 and n <= 0x206F) or (n >= 0xE0000 and n <= 0xE007F):
			continue
		if c == " " and (out == "" or out.ends_with(" ")):
			continue
		out += c
	return out.left(longest).strip_edges()

func _read(file: String) -> Dictionary:
	var json := JSON.new()
	if not FileAccess.file_exists(file) or json.parse(FileAccess.get_file_as_string(file)) != OK:
		return {}
	return json.data if json.data is Dictionary else {}

# Put in place whole, because the manager can look at any moment.
func _write(file_name: String, text: String) -> bool:
	var file: String = _api.resolve_path(file_name)
	var out := FileAccess.open(file + ".tmp", FileAccess.WRITE)
	if out == null:
		return false
	out.store_string(text)
	out.close()
	return DirAccess.rename_absolute(file + ".tmp", file) == OK
