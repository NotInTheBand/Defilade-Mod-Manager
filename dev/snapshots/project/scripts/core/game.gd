extends Node3D
# Stands in for the game. Made up; nothing here comes from Defilade but the names mods can see.
# It shows a menu, and starts DefiladeSE as its loader would. With --battle it begins a battle
# of 5 men that grows by 5 a second. With --reload it reloads the mods after 4 seconds.
const Campaign = preload("res://scripts/core/campaign_save.gd")
const Menu = preload("res://scripts/ui/tester_menu.gd")
const Squad = preload("res://scripts/ai/squad.gd")
const Pause = preload("res://scripts/ui/pause_menu.gd")
const Benchmark = preload("res://scripts/modes/benchmark.gd")
class Man extends Node3D:
	var dead := false
	var downed := false
var soldiers := []
var vehicles := []
var squads := []
var arena
var sim_time := 0.0
var growing := false
var menu: Node
var pause_menu: Node
var can_be_saved := false
var _menu_in_match := false
var _menu_backdrop := false
var match_over := false
var net_game
func _ready() -> void:
	var script := GDScript.new()
	script.source_code = FileAccess.get_file_as_string(OS.get_executable_path().get_base_dir() + "/mods/DefiladeSE/core/DefiladeSE.gd")
	script.reload()
	var se = script.new()
	se.name = "DefiladeSE"
	get_tree().root.add_child.call_deferred(se)
	add_child(preload("res://scripts/core/solo_split.gd").new())
	open_menu()
	var args := OS.get_cmdline_user_args()
	if "--battle" in args:
		growing = true
		start(5)
	if "--reload" in args:
		await get_tree().create_timer(4.0).timeout
		se.reload_all_mods()
func open_menu() -> void:
	menu = Menu.new()
	menu.benchmark_pressed.connect(start_benchmark)
	add_child(menu)
func _quit_to_tester_menu() -> void:
	Benchmark.active = false
	arena = null
	_menu_in_match = false
	open_menu()
# The game places men of its own a while after the battle began, and its pause menu after that.
func start_benchmark() -> void:
	start(0)
	Benchmark.active = true
	await get_tree().create_timer(4.0).timeout
	add_men(10)
	pause_menu = Pause.new()
	add_child(pause_menu)
# As in the game, any battle writes to the one campaign.
func start(men: int, at := 0.0) -> void:
	if menu:
		menu.queue_free()
		menu = null
	Campaign.save(self)
	can_be_saved = not Benchmark.active
	for man in soldiers:
		man.queue_free()
	soldiers.clear()
	for squad in squads:
		squad.queue_free()
	squads.clear()
	add_men(men)
	_menu_in_match = true
	sim_time = at
	arena = self
func add_men(n: int) -> void:
	for i in n:
		var man := Man.new()
		add_child(man)
		soldiers.append(man)
		if soldiers.size() % 5 == 0:
			add_squad()
func add_squad() -> void:
	squads.append(Squad.new())
	add_child(squads[-1])
var _next := 1.0
func _process(delta: float) -> void:
	if arena == null:
		return
	sim_time += delta
	if growing and sim_time > _next:
		_next += 1.0
		add_men(5)
