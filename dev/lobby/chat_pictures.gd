extends SceneTree
# Draws the question in the lobby's chat as a player without the manager would read it, in a made-up box with
# made-up names. The real page looks different. Saves pictures into a folder:
#   PICTURES=<folder> godot --path dev/consent --script "$PWD/dev/lobby/chat_pictures.gd"

const OWNER := 1
const BOB := 2
const ANN := 3
const NAMES := {OWNER: "Host", BOB: "Bob", ANN: "Ann"}
const MODS := [{"id": "tough", "name": "Tough Tanks", "version": "1", "kind": "host", "asks": 1}, {"id": "snow", "name": "More Snow", "version": "1", "kind": "visual", "asks": 1}]
const SHOWN := 8                     # so many lines the lobby's page keeps
# [title, who is there, [[seconds to wait, who, what they write, what is known about everybody then]]]
const SCENES := [
	["1-question", "The question", [BOB, ANN], []],
	["2-answers", "Two answers", [BOB, ANN], [[1, BOB, "yep", "wait"], [5, ANN, "ok", "yes"]]],
	["3-unclear", "Something that might be a yes, and one who asks", [BOB, ANN], [[1, BOB, "ok lets go", ""], [6, ANN, "what mods?", ""]]],
	["4-language", "Somebody who writes in another language", [BOB], [[1, BOB, "was ist das?", ""], [8, BOB, "ja", "yes"]]],
	["6-many", "Many mods, and somebody who wants to see all of them", [BOB], [[1, BOB, "mods", ""]], 14],
	["5-no", "A no", [BOB], [[1, BOB, "no thanks", "no"]]],
]

var chat
var now := 0.0
var lines := []
var back := []


func _init() -> void:
	_draw_all.call_deferred()


func _draw_all() -> void:
	var folder := OS.get_environment("PICTURES")
	DirAccess.make_dir_recursive_absolute(folder)
	root.size = Vector2i(1500, 640)
	for s in SCENES:
		_play(s[2], s[3], s[4] if s.size() > 4 else 2)
		var box := _box(s[1])
		root.add_child(box)
		for i in 3:
			await process_frame
		await RenderingServer.frame_post_draw
		root.get_texture().get_image().get_region(Rect2i(Vector2i.ZERO, Vector2i(1500, mini(int(box.size.y), 640)))).save_png(folder.path_join(s[0] + ".png"))
		box.free()
	quit()


func _play(who: Array, steps: Array, many: int) -> void:
	chat = _chat()
	now = 1000.0
	lines = []
	back = []
	chat.say.connect(func(text: String) -> void: back.append(text))
	chat.people(who.map(func(id: int) -> Dictionary: return {"id": id, "name": NAMES[id]}))
	var mods := MODS.duplicate()
	for i in many - 2:
		mods.append({"id": "m%d" % i, "name": "Another mod %d" % (i + 1), "version": "1", "kind": "host", "asks": 1})
	chat.question("one", mods)
	_wait(15)
	for step in steps:
		_wait(step[0])
		_line(step[1], step[2])
		chat.outcome(step[3])
	_wait(6)


func _chat() -> Object:
	var script := GDScript.new()
	script.source_code = FileAccess.get_file_as_string(ProjectSettings.globalize_path("res://").path_join("../../crates/dmm-core/lobby/chat_consent.gd"))
	script.reload()
	return script.new()


func _wait(seconds: float) -> void:
	var until := now + seconds
	while now < until:
		now += 0.25
		chat.tick(now)
		var all := back
		back = []
		for text in all:
			_line(OWNER, text)


func _line(id: int, text: String) -> void:
	lines.append([id, text])
	chat.heard(id, text)


func _box(title: String) -> Control:
	var out := PanelContainer.new()
	var sheet := StyleBoxFlat.new()
	sheet.bg_color = Color(0.07, 0.08, 0.09)
	sheet.set_content_margin_all(28)
	out.add_theme_stylebox_override("panel", sheet)
	out.custom_minimum_size.x = 1500
	var all := VBoxContainer.new()
	all.add_theme_constant_override("separation", 8)
	out.add_child(all)
	all.add_child(_label(title, 28, Color(0.95, 0.93, 0.88)))
	all.add_child(_label("Made-up chat from our test, not a picture of the game. The last %d lines, as the lobby keeps them." % SHOWN, 18, Color(0.95, 0.75, 0.35)))
	var gap := Control.new()
	gap.custom_minimum_size.y = 10
	all.add_child(gap)
	for l in lines.slice(-SHOWN):
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 14)
		var ours: bool = l[0] == OWNER
		var name := _label(NAMES[l[0]], 20, Color(0.62, 0.75, 0.88) if ours else Color(0.6, 0.85, 0.6))
		name.custom_minimum_size.x = 60
		row.add_child(name)
		row.add_child(_label(l[1], 20, Color(0.86, 0.86, 0.84)))
		all.add_child(row)
	return out


func _label(text: String, size: int, colour: Color) -> Label:
	var made := Label.new()
	var font := SystemFont.new()
	font.font_names = ["Inter", "Segoe UI", "Noto Sans", "DejaVu Sans"]
	made.add_theme_font_override("font", font)
	made.text = text
	made.add_theme_font_size_override("font_size", size)
	made.add_theme_color_override("font_color", colour)
	return made
