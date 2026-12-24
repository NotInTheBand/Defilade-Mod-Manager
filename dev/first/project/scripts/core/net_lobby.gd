extends Node
# Stands in for the game's lobby. The number is Steam's, 0 without one. The owner's file has the state.

signal changed

static var i
var lobby := 0
var link: Node
var owner_id := 0
var host_id := 0 # Whose PC runs the match, 0 for the owner's.
var members := {}
var state := "open"
var lines := []
var said := []

func enter(folder: String, id: int, owner: int) -> void:
	DirAccess.make_dir_recursive_absolute(folder)
	if link == null: # It stays, also from one lobby to the next.
		link = load("res://scripts/core/steam_link.gd").new()
		add_child(link)
	link.folder = folder
	link.my_id = id
	link.mine = {"name": "Player %d" % id}
	link.write(id, link.mine)
	owner_id = owner
	_look()
	lobby = 9

func leave() -> void:
	lobby = 0
	take_out(link.my_id)

func put_in(id: int, called: String, data: Dictionary) -> bool:
	link.write(id, data.merged({"name": called}))
	return true

func take_out(id: int) -> void:
	DirAccess.remove_absolute(link.folder.path_join("%d.json" % id))

func phase(now: String) -> void:
	link.set_member_data(lobby, "state", now)
	_look()

func name_of(id: int) -> String:
	return members.get(id, {}).get("name", "")

func say(text: String) -> void:
	# main.gd reads it back for everybody, as Steam sends every line also to who wrote it.
	var file: String = link.folder.path_join("chat.txt")
	var out := FileAccess.open(file, FileAccess.READ_WRITE if FileAccess.file_exists(file) else FileAccess.WRITE)
	out.seek_end()
	out.store_line("%d %s" % [link.my_id, text.replace("\n", " ")])

func _process(_delta: float) -> void:
	if lobby != 0:
		_look()

func _look() -> void:
	var there := {}
	for file in DirAccess.get_files_at(link.folder):
		if file.get_extension() == "json":
			var id := int(file.get_basename())
			there[id] = {"name": link.member_data(lobby, id, "name")}
	members = there
	var now: String = link.member_data(lobby, owner_id, "state")
	state = now if now != "" else "open"
