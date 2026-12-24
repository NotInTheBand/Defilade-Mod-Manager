extends Node
# A made-up Defilade with a main menu, a lobby and a match, for trying the whole way of a first modded lobby.
# The host's copy plays by itself. The newcomer's is operated by play.mjs, which may only do what
# somebody at the screen can: read what is visible and click on it. Start it with run.sh.

const LOBBY := 109775241234567890
const HOST := 76561198000000001
const ME := 76561198000000002
const MODS := ["rain", "snow", "roads"]

var se: Node
var game: Node
var net: Node
var Net: Script
var lobbies: Node
var port := int(OS.get_environment("DMM_PORT"))
var folder := OS.get_environment("DMM_STEAM")
var is_host := OS.get_environment("DMM_ROLE") == "host"
var page: VBoxContainer
var where := ""
var typed: LineEdit
var last_order := ""
var chat_at := 0
var ran := "?"

func _ready() -> void:
	game = load("res://game.gd").new()
	game.name = "Main"
	get_tree().root.add_child.call_deferred(game)
	await get_tree().process_frame
	Net = load("res://scripts/core/net.gd")
	net = Net.new()
	net.name = "NetSession"
	Net.session = net
	game.net_game = Node.new()
	game.add_child(game.net_game)
	game.net_game.add_child(net)
	for part in ["net_lobby", "mp_split", "solo_split"]:
		var script = load("res://scripts/core/%s.gd" % part)
		script.i = script.new()
		game.add_child(script.i)
	lobbies = load("res://scripts/core/net_lobby.gd").i
	_build()
	_show("menu")
	# Steam starts vanilla. Only with the loader in place are there mods.
	var here := OS.get_executable_path().get_base_dir()
	if "DefiladeSE" in FileAccess.get_file_as_string(here.path_join("libsentry.windows.release.x86_64.dll")):
		var script := GDScript.new()
		script.source_code = FileAccess.get_file_as_string(here.path_join("mods/DefiladeSE/core/DefiladeSE.gd"))
		script.reload(false)
		se = script.new()
		se.name = "DefiladeSE"
		get_tree().root.add_child(se)
	if is_host or "+connect_lobby" in OS.get_cmdline_user_args():
		# The game takes the lobby at its start, a moment later.
		await get_tree().create_timer(1.0).timeout
		_enter()

func _enter() -> void:
	lobbies.enter(folder, HOST if is_host else ME, HOST)
	lobbies.link.write(lobbies.link.my_id, {"name": "Ana" if is_host else "Sam"})
	lobbies.link.mine = {"name": "Ana" if is_host else "Sam"}
	lobbies.lobby = LOBBY
	_show("lobby")

# Steam sends every line to everybody, also back to who wrote it.
func _chat() -> void:
	var path := folder.path_join("chat.txt")
	var all := FileAccess.get_file_as_string(path).split("\n", false) if FileAccess.file_exists(path) else PackedStringArray()
	while lobbies.lobby != 0 and chat_at < all.size():
		var from := int(all[chat_at].get_slice(" ", 0))
		var text := all[chat_at].substr(all[chat_at].find(" ") + 1)
		chat_at += 1
		lobbies.lines.append([lobbies.name_of(from), text])
		lobbies.link.lobby_message.emit(lobbies.lobby, from, text, 1)

func _exit_tree() -> void:
	if lobbies != null and lobbies.lobby != 0:
		lobbies.leave()

func _process(_delta: float) -> void:
	if lobbies == null or se != null and not is_instance_valid(se):
		return
	if where == "lobby" and lobbies.state == "playing":
		game.arena = Node.new()
		game.add_child(game.arena)
		if not is_host:
			net.join("steam", port)
		_show("match")
	elif where == "match" and lobbies.state == "open":
		net.stop()
		game.arena.free()
		game.arena = null
		_show("lobby")
	_chat()
	if is_host:
		_lead()
	else:
		_obey()
	if where != "menu":
		_draw_page()
	if is_host and where == "match":
		var runs := " ".join(MODS.filter(_runs))
		if runs != ran:
			ran = runs
			FileAccess.open(folder.path_join("host-runs.txt"), FileAccess.WRITE).store_string(runs)

# ---- The host, who agrees to everything ----

func _lead() -> void:
	if where == "" or lobbies.lobby == 0:
		return
	if se != null and se.mods.has("dmm_lobby") and is_instance_valid(se.mods.dmm_lobby.instance) and se.mods.dmm_lobby.instance._asking != null:
		var consent = se.mods.dmm_lobby.instance._asking.consent
		if consent.asks_me():
			consent.answer(true, consent.question)
	# What the test asks the host to do: start or end the match, or say something.
	var order := _read("host.txt")
	if order == last_order or order == "":
		return
	last_order = order
	match order.get_slice(" ", 1):
		"start":
			net.host(port)
			lobbies.phase("playing")
		"end":
			lobbies.phase("open")
		"without", "with":
			# As if the host had turned that mod off, or on again.
			var helper = se.mods.dmm_lobby.instance
			var on: Array = helper._mods.keys().filter(func(id): return order.get_slice(" ", 1) == "with" or id != order.get_slice(" ", 2))
			helper._asking.set_mods(on.map(func(id): return helper._mods[id].merged({"id": id})))

func _read(file: String) -> String:
	var path := folder.path_join(file)
	return FileAccess.get_file_as_string(path) if FileAccess.file_exists(path) else ""

# ---- The newcomer, operated by the test ----

func _obey() -> void:
	var order := _read("me.txt")
	if order == "" or order == last_order:
		return
	last_order = order
	var number := order.get_slice(" ", 0)
	var rest := order.substr(number.length() + 1)
	var said := {"number": int(number), "good": true}
	if rest == "look":
		var seen := []
		_visible_texts(get_tree().root, seen)
		said.seen = seen
	elif rest.begins_with("click "):
		said.good = _click(rest.trim_prefix("click "))
	elif rest.begins_with("picture "):
		await RenderingServer.frame_post_draw
		get_viewport().get_texture().get_image().save_png(rest.trim_prefix("picture "))
	elif rest.begins_with("say "):
		lobbies.say(rest.trim_prefix("say "))
	elif rest == "quit":
		get_tree().quit()
	elif rest.begins_with("key "):
		_key(OS.find_keycode_from_string(rest.trim_prefix("key ")))
	var file := folder.path_join("said.txt")
	FileAccess.open(file + ".tmp", FileAccess.WRITE).store_string(JSON.stringify(said))
	DirAccess.rename_absolute(file + ".tmp", file)

func _visible_texts(from: Node, into: Array) -> void:
	for node in from.get_children(true):
		if node is CanvasItem and not node.visible or node is CanvasLayer and not node.visible:
			continue
		if node is Button and node.text != "":
			into.append("[%s]%s" % [node.text, " (off)" if node.disabled else " (main)" if _stands_out(node) else ""])
		elif (node is Label or node is RichTextLabel) and node.text != "":
			into.append(node.text)
		_visible_texts(node, into)

# The one button in a bright colour, which people press without reading.
func _stands_out(button: Button) -> bool:
	var look := button.get_theme_stylebox("normal")
	return look is StyleBoxFlat and look.bg_color.get_luminance() > 0.4 and look.bg_color.a > 0.5

func _find(from: Node, text: String) -> Control:
	var found: Control = null
	for node in from.get_children(true):
		if node is CanvasItem and not node.visible or node is CanvasLayer and not node.visible:
			continue
		if node is Button and node.text.to_lower() == text.to_lower():
			found = node
		# What comes later lies above.
		var inside := _find(node, text)
		found = inside if inside != null else found
	return found

# With the mouse, so that whatever lies over the button gets the click instead.
func _click(text: String) -> bool:
	var button := _find(get_tree().root, text)
	if button == null or button.disabled:
		return false
	for down in [true, false]:
		var event := InputEventMouseButton.new()
		event.button_index = MOUSE_BUTTON_LEFT
		event.position = button.get_global_rect().get_center()
		event.global_position = event.position
		event.pressed = down
		Input.parse_input_event(event)
	Input.flush_buffered_events()
	return true

func _key(code: Key) -> void:
	for down in [true, false]:
		var event := InputEventKey.new()
		event.keycode = code
		event.pressed = down
		Input.parse_input_event(event)
	Input.flush_buffered_events()

# ---- What is on the screen ----

func _build() -> void:
	var ground := ColorRect.new()
	ground.color = Color(0.16, 0.18, 0.17)
	ground.set_anchors_preset(Control.PRESET_FULL_RECT)
	game.add_child(ground)
	page = VBoxContainer.new()
	page.position = Vector2(80, 90)
	page.custom_minimum_size.x = 460
	page.add_theme_constant_override("separation", 12)
	game.add_child(page)

func _show(what: String) -> void:
	where = what
	_draw_page()

func _draw_page() -> void:
	if page == null:
		return
	var lines := []
	match where:
		"menu":
			lines = ["DEFILADE (made up)", "Main menu"]
		"lobby":
			lines = ["LOBBY of Ana (made up)"] + lobbies.members.values().map(func(m): return "In the lobby: " + m.name) + lobbies.lines.map(func(l): return "%s: %s" % l)
		"match":
			lines = ["BATTLE (made up)"]
			for id in MODS:
				lines.append("%s: %s" % [id.capitalize(), "running" if _runs(id) else "off"])
	var buttons := {"menu": ["Join Ana's lobby"], "lobby": ["Leave"], "match": []}.get(where, []) as Array
	var text := "\n".join(lines)
	if page.get_child_count() > 0 and page.get_child(0).text == text and page.get_child_count() == 1 + buttons.size():
		return
	for old in page.get_children():
		page.remove_child(old)
		old.queue_free()
	var label := Label.new()
	label.text = text
	page.add_child(label)
	for called in buttons:
		var button := Button.new()
		button.text = called
		button.pressed.connect(func():
			if called == "Leave":
				lobbies.leave()
				_show("menu")
			else:
				_enter())
		page.add_child(button)

func _runs(id: String) -> bool:
	return se != null and se.mods.has(id) and se.mods[id].status == "loaded" and not se.mods[id].instance.online()
