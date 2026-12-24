extends Node

var whose := "paged"
var count := 0
var gone := 0
var pressed := []

func _mod_init(api) -> void:
	count = api.register_setting("count", {"type": "int", "default": 1, "callback": func(v): count = v})
	api.register_setting("go", {"type": "action", "callback": func(_v): gone += 1})
	api.on("manager_pressed", _on_pressed)
	api.emit("manager_show", {"mod": "paged", "values": {"men": 12, "rows": [{"id": "x1"}]}})
	api.emit("manager_show", {"mod": "paged", "values": {"later": true}})
	api.emit("manager_show", {"mod": 5, "values": {"strange": true}})
	api.emit("manager_show", "strange")

func _on_pressed(e: Dictionary) -> void:
	if e.mod != "paged":
		return
	if e.button == "fail":
		var nothing = null
		nothing.fall_over()
	pressed.append([e.button, e.row])
