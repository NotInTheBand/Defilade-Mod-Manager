extends CanvasLayer
# dmm-lobby-mods-not-for-release
# Part of the companion mod for agreed lobbies. "Get missing mods" in the pop-up opens this small
# window. It puts the host's mods in the clipboard as a list that Defilade Mod Management reads, and
# ticks off what has arrived. It also tells the manager which lobby this is, and closes the game
# when the manager asks, so that it can come back to the same lobby with other mods.
# It never loads or downloads anything. The text has to stay what crates/dmm-core/src/share.rs reads.

const HERE := "here.json"
const LEAVE := "leave.json"
const LEFT := "left.json"
const EVERY_MS := 500
const SHORT_PAGE := "nexusmods.com/defilade/mods/"
const MOST_MODS := 500
const LONGEST := 80
const LONGEST_ID := 100
const ROWS := 12

var _api
var _se
var _asking
var _next := 0
var _last := 0
var _told := ""
# What was missing when the window opened, so that it can be ticked off.
var _wanted: Array = []
var _copied := false
var _panel: Control
var _rows: VBoxContainer
var _say: Label
var _copy: Button

# Before add_child. `asking` is the node with the question (asking.gd).
func setup(api, asking) -> void:
	_api = api
	_se = api.get_se()
	_asking = asking
	layer = 120
	process_mode = Node.PROCESS_MODE_ALWAYS
	# What was asked before this game is settled.
	_last = int(_read(_api.resolve_path(LEAVE)).get("number", 0))
	_asking.get_missing.connect(open)
	_asking.changed.connect(_show_rows)

func _process(_delta: float) -> void:
	var now := Time.get_ticks_msec()
	if now < _next or DisplayServer.get_name() == "headless":
		return
	_next = now + EVERY_MS
	var here := _here()
	if is_open() and (here.match or here.lobby == ""):
		close()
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
		# As its own Quit button does.
		get_tree().quit()

func is_open() -> bool:
	return is_instance_valid(_panel)

func open(missing: Array) -> void:
	_wanted = clean(missing)
	if _wanted.is_empty():
		return
	close()
	_copied = false
	_asking.aside(true)
	_build()
	_show_rows()

func close() -> void:
	if not is_open():
		return
	_panel.queue_free()
	_panel = null
	_asking.aside(false)

func _build() -> void:
	_panel = Control.new()
	_panel.set_anchors_preset(Control.PRESET_FULL_RECT)
	_panel.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_panel)
	var middle := CenterContainer.new()
	middle.set_anchors_preset(Control.PRESET_FULL_RECT)
	middle.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_panel.add_child(middle)
	var frame := PanelContainer.new()
	var look := StyleBoxFlat.new()
	look.bg_color = Color("14181c")
	look.border_color = Color("6fb7e0")
	look.set_border_width_all(1)
	look.set_corner_radius_all(4)
	look.set_content_margin_all(24)
	frame.add_theme_stylebox_override("panel", look)
	middle.add_child(frame)
	var box := VBoxContainer.new()
	box.custom_minimum_size.x = 560
	box.add_theme_constant_override("separation", 12)
	frame.add_child(box)
	box.add_child(_label("Get missing mods", 24))
	_rows = VBoxContainer.new()
	box.add_child(_rows)
	_say = _label("", 16)
	_say.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(_say)
	var buttons := HBoxContainer.new()
	buttons.alignment = BoxContainer.ALIGNMENT_END
	buttons.add_theme_constant_override("separation", 12)
	box.add_child(buttons)
	var shut := Button.new()
	shut.text = "Close"
	shut.pressed.connect(close)
	buttons.add_child(shut)
	_copy = Button.new()
	_copy.pressed.connect(_on_copy)
	buttons.add_child(_copy)
	_copy.grab_focus.call_deferred()

# Names come from other players, so they are shown as plain text and never translated.
func _label(text: String, size: int, colour := Color("e6ebef")) -> Label:
	var label := Label.new()
	label.text = text
	label.auto_translate_mode = Node.AUTO_TRANSLATE_MODE_DISABLED
	label.add_theme_font_size_override("font_size", size)
	label.add_theme_color_override("font_color", colour)
	return label

func _on_copy() -> void:
	var host := _host()
	var said := copy(host[0], host[1])
	_copied = said == ""
	_show_rows()
	if said != "":
		_say.text = said

func _show_rows() -> void:
	if not is_open():
		return
	var left := {}
	for m in clean(_asking.consent.missing()):
		left[m[0]] = true
	for old in _rows.get_children():
		_rows.remove_child(old)
		old.queue_free()
	for m in _wanted.slice(0, ROWS):
		var row := _label("%s %s" % [m[1], m[2]], 16)
		row.clip_text = true
		if not left.has(m[0]):
			row.text += "   loaded"
			row.add_theme_color_override("font_color", Color("6fb7e0"))
		_rows.add_child(row)
	if _wanted.size() > ROWS:
		_rows.add_child(_label("and %d more" % (_wanted.size() - ROWS), 16))
	_copy.text = "Copy again" if _copied else "Copy the mod list"
	if _wanted.all(func(m): return not left.has(m[0])):
		_say.text = "You have all of them now."
		_copy.hide()
	elif _copied:
		_say.text = "Copied. Go to Defilade Mod Management and press Ctrl+V (Cmd+V on a Mac). It shows what to download and loads it into this game. You stay in the lobby."
	else:
		_say.text = "Copy the list, then paste it into Defilade Mod Management. Nothing is downloaded or turned on until you say so there."

# The whole list of the lobby's owner, so that the preset is the same as theirs, and a title.
# If the owner doesn't have the companion mod, or is us, only what is missing here.
func _host() -> Array:
	var owner_id: String = _here().owner
	for other in _asking.consent.others():
		if str(other.get("number")) == owner_id and not clean(other.get("mods")).is_empty():
			return [clean(other.mods), "Lobby of %s" % str(other.get("name", ""))]
	return [_wanted, "Mods for this lobby"]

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
func copy(good: Array, title: String) -> String:
	if good.is_empty():
		return "There are no mods to copy."
	var text := list_text(good, title)
	DisplayServer.clipboard_set(text)
	# Windows gives line ends back in its own way.
	if DisplayServer.clipboard_get().replace("\r\n", "\n") != text:
		return "The list couldn't be copied. Try again."
	return ""

func list_text(good: Array, title: String) -> String:
	var out := "```\nDefilade mod list \"%s\": %s, in load order\n" % [_plain(title, LONGEST), "1 mod" if good.size() == 1 else "%d mods" % good.size()]
	for i in good.size():
		var m: Array = good[i]
		out += "%d. %s | %s | %s | %s\n" % [i + 1, m[1], m[2] if m[2] != "" else "?", m[0], SHORT_PAGE + str(m[3]) if m[3] > 0 else "no link"]
	return out + "To use it, copy all of this and choose Preset, Paste a list in Defilade Mod Management (%s208)\n```" % SHORT_PAGE

# The lobby's and its owner's numbers are text, because they are too long for a number in JSON.
func _here() -> Dictionary:
	var path := "res://scripts/core/net_lobby.gd"
	var script = load(path) if ResourceLoader.exists(path) else null
	var lobbies = script.get("i") if script is Script else null
	var lobby = lobbies.get("lobby") if is_instance_valid(lobbies) else 0
	var there: bool = lobby is int and lobby != 0
	var begun: bool = _api.is_in_match() or _api.is_online_mp() or (there and lobbies.get("state") != "open")
	return {"lobby": str(lobby) if there else "", "owner": str(lobbies.get("owner_id")) if there else "", "match": begun}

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
