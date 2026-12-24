extends CanvasLayer
# dmm-lobby-mods-not-for-release
#
# A line at the top of the battle while the host is using what everybody agreed to, so that nobody has to
# guess where a tank came from. For players who joined; the host sees the mode itself. It takes no key and no click.

# In our own words, like ABOUT in consent_page.gd. What isn't listed here is never shown.
const IN_USE := {
	"scenario_box/gods_eye": "The host is in Gods Eye View",
}
const TOP := 108.0                   # below what the game shows there

var _frame: PanelContainer
var _text: Label


func _ready() -> void:
	layer = 13
	process_mode = Node.PROCESS_MODE_ALWAYS
	_frame = PanelContainer.new()
	var back := StyleBoxFlat.new()
	back.bg_color = Color(0.03, 0.04, 0.05, 0.85)
	back.set_corner_radius_all(3)
	back.content_margin_left = 14
	back.content_margin_right = 14
	back.content_margin_top = 6
	back.content_margin_bottom = 6
	_frame.add_theme_stylebox_override("panel", back)
	_frame.set_anchors_preset(Control.PRESET_CENTER_TOP)
	_frame.grow_horizontal = Control.GROW_DIRECTION_BOTH
	_frame.offset_top = TOP
	_frame.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_text = Label.new()
	_text.auto_translate_mode = Node.AUTO_TRANSLATE_MODE_DISABLED
	_text.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_text.add_theme_font_size_override("font_size", 15)
	_text.add_theme_color_override("font_color", Color(0.92, 0.94, 0.96))
	_frame.add_child(_text)
	add_child(_frame)
	show_use("")


func show_use(id: String) -> void:
	_text.text = IN_USE.get(id, "")
	_frame.visible = _text.text != ""


func shown() -> String:
	return _text.text if _frame.visible else ""
