extends RefCounted

# Reads the numbers of the running game into `book`, a small piece with each `step`.
#
# Tables find their columns by themselves: every list in a script that has one entry for each
# kind of unit becomes a column, so a value that an update adds turns up without a change here.
# Curves come from the game's own functions, asked for one distance after the other. So both
# follow the game, and nothing in here says how strong anything is.
#
# A name that an update took away goes into `missing`, and what needed it is left out. The
# released game skips a call that doesn't exist and says nothing, so `_ask` looks first.
# Only functions that work something out are called, never one that changes something.

const ROOT := "res://scripts/"
const VEHICLE := "vehicles/vehicle.gd"
const SOLDIER := "units/soldier_class.gd"
const RANKS := "units/veterancy.gd"
const FACTION := "core/faction.gd"
const SHOP := "ui/command.gd"
const CARDS := "logistics/squad_cards.gd"
const SHED := "logistics/facility.gd"
const GRAD := "vehicles/grad_launcher.gd"
const HEAVY := "vehicles/heavy_artillery_launcher.gd"
const HOWITZER := "vehicles/howitzer_launcher.gd"
const BM13 := "vehicles/bm13_launcher.gd"
const TOS := "vehicles/tos_launcher.gd"
const SCUD := "vehicles/scud_launcher.gd"
const MORTAR := "units/mortar_team.gd"
const BOMB := "weapons/mortar_bomb.gd"
const ROCKET := "weapons/grad_rocket.gd"
const SNIPER := "weapons/sniper_ballistics.gd"
const ARMOUR := "vehicles/artillery_armour.gd"
const SUPPLY := "logistics/supply_net.gd"
const MORALE := "logistics/front_morale.gd"
const BALANCE := "modes/skirmish_balance.gd"

# Shown first. The other columns of a table are there too, one click away.
const FIRST := {
	"vehicles": ["name", "KIND_NAME", "ROLE", "hp_of", "TOP_SPEED", "ACCEL", "BRAKE", "TURN_RATE", "plate", "RICOCHET_CHANCE", "tank_round_kills"],
	"soldiers": ["name", "NAME", "damage", "fire_interval", "mag_size", "mags", "reload_time", "rounds_per_minute", "spread", "sight_range", "ideal_range",
		"suppression_weight", "suppress_radius", "move_scale", "grenades", "rockets", "air_damage"],
	"shop": ["name", "TOOL_NAME", "cost", "TOOL_COST", "weight_of_tool", "men_for_tool", "soldiers_of_tool", "TOOL_TECH"],
	"factions": ["name", "NAME", "INFANTRY_PRICE", "MANPOWER", "AIM_SPREAD", "RECOIL", "JAM", "HIPFIRE_GAP", "BLIND_BIAS", "TUNNELS", "AMBUSH", "SAM", "SAM_PRICE", "SHAHED_PRICE"],
	"artillery": ["rounds", "between rounds", "least range", "range", "aim error", "spread error", "smallest circle", "largest circle", "set up", "loading", "crates to load", "shell"],
	"buildings": ["name", "cost", "unit_cost", "work_for"],
}

# Each weapon on wheels and the mortar: where its numbers are. A name with () is a function.
const BATTERIES := {
	"Mortar": {"rounds": [MORTAR, "ROUNDS"], "least range": [BOMB, "MIN_RANGE"], "range": [BOMB, "max_range()"], "smallest circle": [MORTAR, "SHEAF_MIN"],
		"largest circle": [MORTAR, "SHEAF_MAX"], "set up": [MORTAR, "SET_UP"], "loading": [MORTAR, "REARM_TIME"], "crates to load": [MORTAR, "rearm_crates()"], "shell": [BOMB, ""]},
	"Howitzer": {"rounds": [HOWITZER, "M119_ROUNDS"], "between rounds": [HOWITZER, "M119_RELOAD"], "least range": [HEAVY, "heavy_min_range()"], "range": [HEAVY, "heavy_max_range()"],
		"aim error": [HEAVY, "HEAVY_AIM_ERROR"], "spread error": [HEAVY, "HEAVY_SPREAD_ERROR"], "smallest circle": [HEAVY, "HEAVY_SHEAF_MIN"], "largest circle": [HEAVY, "HEAVY_SHEAF_MAX"],
		"loading": [HEAVY, "REARM_TIME_HEAVY"], "crates to load": [HEAVY, "REARM_CRATES_HEAVY"], "calibre": [HOWITZER, "M119_CALIBRE"], "shell": ["weapons/heavy_artillery_shell.gd", ""]},
	"Grad": {"rounds": [GRAD, "ROUNDS"], "between rounds": [GRAD, "CADENCE"], "least range": [GRAD, "min_range()"], "range": [GRAD, "max_range()"], "aim error": [GRAD, "AIM_ERROR"],
		"spread error": [GRAD, "SPREAD_ERROR"], "smallest circle": [GRAD, "GRAD_SHEAF_MIN"], "largest circle": [GRAD, "SHEAF_MAX"], "loading": [GRAD, "REARM_TIME"],
		"crates to load": [GRAD, "REARM_CRATES"], "shell": [ROCKET, ""]},
	"BM-13": {"rounds": [BM13, "BM_ROUNDS"], "between rounds": [BM13, "BM_CADENCE"], "least range": [BM13, "bm_min_range()"], "range": [BM13, "bm_max_range()"],
		"loading": [BM13, "BM_REARM_TIME"], "crates to load": [BM13, "BM_REARM_CRATES"], "shell": [ROCKET, ""]},
	"TOS": {"rounds": [TOS, "TOS_ROUNDS"], "between rounds": [TOS, "TOS_CADENCE"], "least range": [TOS, "tos_min_range()"], "range": [TOS, "tos_max_range()"], "aim error": [TOS, "aim_error()"],
		"spread error": [TOS, "spread_error()"], "smallest circle": [TOS, "POINT_SHEAF"], "largest circle": [TOS, "TOS_SHEAF_MAX"], "loading": [TOS, "TOS_REARM_TIME"],
		"crates to load": [TOS, "TOS_REARM_CRATES"], "shell": ["weapons/tos_rocket.gd", ""]},
	"Scud": {"rounds": [SCUD, "LOAD"], "least range": [SCUD, "scud_min_range()"], "range": [SCUD, "scud_max_range()"], "aim error": [SCUD, "SCUD_ERROR_K"], "smallest circle": [SCUD, "SCUD_SHEAF"],
		"set up": [SCUD, "deploy_time()"], "loading": [SCUD, "REARM_TIME_SCUD"], "crates to load": [SCUD, "REARM_CRATES_SCUD"], "shell": ["weapons/scud_missile.gd", ""]},
}

const MAX_TEXT := 200
const MAX_ITEMS := 80
# Steam's numbers for people are larger than this.
const MAX_WHOLE := 1000000000000

var book := {}
var _held := {}
var _todo := []
var _constants := {}
var _methods := {}
var _blasts := {}               # What the table of explosions found: name -> [lethal, blast, damage]


# `held`: path -> script, for those the game has loaded.
func setup(held: Dictionary, when: String) -> void:
	_held = held
	book = {"format": 1, "game": str(ProjectSettings.get_setting("application/config/version", "")), "when": when,
		"sheets": [], "curves": [], "values": {}, "prints": {}, "missing": []}
	_todo = [_soldiers, _cards, _ranks, _vehicles, _guns, _aircraft, _batteries, _explosions, _shop, _squads, _buildings, _factions, _match_rules,
		_curves_rifles, _curves_sniper, _curves_throwing, _curves_guns, _curves_blasts, _curves_supply]
	for path in held:
		_todo.append(_values.bind(path))


# One piece. True once everything is read.
func step() -> bool:
	if not _todo.is_empty():
		_todo.pop_front().call()
	return _todo.is_empty()


# ---- Asking the game ----

func _script(path: String) -> GDScript:
	return _held.get(ROOT + path)


func _miss(what: String) -> void:
	if not what in book.missing:
		book.missing.append(what)


func _constants_of(path: String) -> Dictionary:
	if not _constants.has(path):
		_constants[path] = _script(path).get_script_constant_map() if _script(path) else {}
	return _constants[path]


# A constant or a static variable, or null.
func _of(path: String, name: String) -> Variant:
	var script := _script(path)
	if script == null:
		_miss(path)
		return null
	var got: Variant = _constants_of(path)[name] if _constants_of(path).has(name) else script.get(name)
	if got == null:
		_miss("%s: %s" % [path, name])
	return got


# What a static function answers, or null.
func _ask(path: String, name: String, with := []) -> Variant:
	var script := _script(path)
	if script == null:
		_miss(path)
		return null
	if not _methods.has(path):
		_methods[path] = {}
		for m in script.get_script_method_list():
			if m.flags & METHOD_FLAG_STATIC:
				_methods[path][str(m.name)] = [m.args.size() - m.default_args.size(), m.args.size()]
	var takes: Variant = _methods[path].get(name)
	if takes == null or with.size() < takes[0] or with.size() > takes[1]:
		_miss("%s: %s()" % [path, name])
		return null
	return script.callv(name, with)


func _number(path: String, name: String) -> Variant:
	var got: Variant = _ask(path, name.trim_suffix("()")) if name.ends_with("()") else _of(path, name)
	return got if got is float or got is int else null


func _enum(path: String, name := "Kind") -> Dictionary:
	var got: Variant = _of(path, name)
	return got if got is Dictionary else {}


# ---- Tables ----

# `rows`: name -> {column: value}. `from`: column -> where in the game it is.
func _sheet(id: String, group: String, title: String, about: String, rows: Dictionary, from := {}) -> void:
	if rows.is_empty():
		return
	var names := []
	for wanted in FIRST.get(id, []):
		if rows.values().any(func(r): return r.has(wanted)):
			names.append(wanted)
	for row in rows.values():
		for name in row:
			if not name in names:
				names.append(name)
	var first: Array = FIRST.get(id, names)
	var columns := [{"name": "id", "from": "", "first": true}]
	for name in names:
		columns.append({"name": name, "from": from.get(name, from.get(name.get_slice(".", 0), "")), "first": name in first})
	var out := []
	for key in rows:
		out.append([key] + names.map(func(n): return _plain(rows[key].get(n), 2, true)))
	book.sheets.append({"id": id, "group": group, "title": title, "about": about, "columns": columns, "rows": out})


# Adds every list and dictionary of a script that has something for each kind.
func _add_lists(path: String, kinds: Dictionary, rows: Dictionary, from: Dictionary, prefix := "") -> void:
	var script := _script(path)
	if script == null or kinds.is_empty():
		_miss(path)
		return
	var all := _constants_of(path).duplicate()
	for property in _statics(script):
		all[property] = script.get(property)
	var most: int = kinds.values().max() + 1
	for name in all:
		var list: Variant = all[name]
		var by_kind := {}
		if list is Dictionary:
			if list.is_empty() or not list.keys().all(func(k): return k is int and k >= 0 and k < most):
				continue
			by_kind = list
		elif typeof(list) >= TYPE_ARRAY and list.size() == most:
			for i in most:
				by_kind[i] = list[i]
		else:
			continue
		from[prefix + str(name)] = "%s: %s" % [path, name]
		for kind in kinds:
			var value: Variant = by_kind.get(kinds[kind])
			if value is Dictionary:
				for part in value:
					rows[kind]["%s%s.%s" % [prefix, name, part]] = value[part]
			elif value != null:
				rows[kind][prefix + str(name)] = value


func _add_answers(path: String, names: Array, kinds: Dictionary, rows: Dictionary, from: Dictionary) -> void:
	for name in names:
		from[name] = "%s: %s()" % [path, name]
		for kind in kinds:
			var got: Variant = _ask(path, name, [kinds[kind]])
			if got != null:
				rows[kind][name] = got


func _rows_for(kinds: Dictionary) -> Dictionary:
	var rows := {}
	for kind in kinds:
		rows[kind] = {}
	return rows


func _soldier(kind: int) -> Object:
	var made: Variant = _ask(SOLDIER, "make", [kind])
	return made if typeof(made) == TYPE_OBJECT and is_instance_valid(made) else null


func _soldiers() -> void:
	var kinds := _enum(SOLDIER)
	var rows := _rows_for(kinds)
	var from := {}
	_add_lists(SOLDIER, kinds, rows, from)
	for kind in kinds:
		var made := _soldier(kinds[kind])
		if made == null:
			continue
		for property in made.get_property_list():
			if int(property.usage) & PROPERTY_USAGE_SCRIPT_VARIABLE:
				rows[kind][str(property.name)] = made.get(property.name)
				from[str(property.name)] = "%s: make(kind).%s" % [SOLDIER, property.name]
		var pause: Variant = made.get("fire_interval")
		var size: Variant = made.get("mag_size")
		var again: Variant = made.get("reload_time")
		if pause is float and size is int and again is float and size > 0 and pause * size + again > 0.0:
			rows[kind]["rounds_per_minute"] = 60.0 * size / (pause * size + again)
	from["rounds_per_minute"] = "worked out here: 60 * mag_size / (fire_interval * mag_size + reload_time)"
	_sheet("soldiers", "Units", "Soldiers", "What each kind of soldier has before ranks and factions change it.", rows, from)


func _cards() -> void:
	var rows := {}
	var kinds := _enum(SOLDIER)
	var sides := _enum(FACTION)
	for kind in kinds:
		for side in sides:
			var card: Variant = _ask("ui/unit_stats.gd", "of_kind", [kinds[kind], sides[side], 0])
			if card is Dictionary:
				var row := {"faction": side}
				for part in card:
					if card[part] is Dictionary:
						for inner in card[part]:
							row["%s.%s" % [part, inner]] = card[part][inner]
					else:
						row[str(part)] = card[part]
				rows["%s %s" % [kind, side]] = row
	_sheet("cards", "Units", "Soldiers by faction", "What the game works out for its own unit card, for each faction at the lowest rank.", rows, {})


func _ranks() -> void:
	var rows := {}
	var kinds := _enum(SOLDIER)
	var sides := _enum(FACTION)
	var grades: Variant = _number(RANKS, "GRADES")
	for kind in kinds:
		for side in sides:
			for grade in (mini(grades, 12) if grades != null else 0):
				var got: Variant = _ask(RANKS, "body_numbers", [kinds[kind], sides[side], grade])
				if got is Dictionary:
					var row := {"kind": kind, "faction": side, "rank": grade}
					row.merge(got)
					rows["%s %s %d" % [kind, side, grade]] = row
	_sheet("ranks", "Units", "Ranks", "How a soldier's numbers change with each rank. 0 is the lowest.", rows, {})


func _vehicles() -> void:
	var kinds := _enum(VEHICLE)
	var rows := _rows_for(kinds)
	var from := {}
	_add_lists(VEHICLE, kinds, rows, from)
	_add_lists("vehicles/hull_ammo.gd", kinds, rows, from, "ammo ")
	_add_answers(VEHICLE, ["hp_of", "road_pace", "tank_round_kills"], kinds, rows, from)
	_add_answers("vehicles/hull_motion.gd", ["grip_of", "wheelbase"], kinds, rows, from)
	# One that never comes onto the field answers for its kind. It is in no scene, so nothing sees it.
	var script := _script(VEHICLE)
	if script and script.can_instantiate():
		for kind in kinds:
			var blank: Variant = script.new()
			if typeof(blank) != TYPE_OBJECT or not is_instance_valid(blank):
				break
			blank.set("kind", kinds[kind])
			if blank.has_method("armour_multiplier"):
				rows[kind]["plate"] = blank.call("armour_multiplier", Vector3.INF)
			if blank is Node:
				blank.free()
	from["plate"] = VEHICLE + ": armour_multiplier(), asked for a hit on the side"
	_sheet("vehicles", "Units", "Vehicles and aircraft", "Every list in the game that has a number for each kind of vehicle.", rows, from)


func _guns() -> void:
	var kinds := _enum(VEHICLE)
	var rows := _rows_for(kinds)
	var from := {}
	for path in ["vehicles/apc_guns.gd", "vehicles/mrap_hull.gd"]:
		_add_lists(path, kinds, rows, from, "%s " % path.get_file().get_basename())
	for kind in rows.keys():
		if rows[kind].is_empty():
			rows.erase(kind)
	_sheet("guns", "Weapons", "Guns of light vehicles", "Tank guns, autocannons and missiles are single values in vehicles/vehicle.gd. Look for SHELL, IFV, COAX and TOW under All values.", rows, from)
	var reach := {}
	for name in ["tank_gun_reach", "tank_hull_reach", "ifv_gun_reach", "coax_reach", "tow_reach"]:
		var got: Variant = _ask(VEHICLE, name)
		if got != null:
			reach[name] = {"metres": got, "from": "%s: %s()" % [VEHICLE, name]}
	_sheet("reach", "Weapons", "Reach of vehicle guns", "As the game answers right now. Some matches make it longer or shorter.", reach)


func _aircraft() -> void:
	var kinds := _enum(VEHICLE)
	var rows := {}
	for kind in kinds:
		var spec: Variant = _of("vehicles/heli_airframe.gd", "SPEC")
		if spec is Dictionary and spec.get(kinds[kind]) is Dictionary and not spec[kinds[kind]].is_empty():
			rows[kind] = spec[kinds[kind]]
	_sheet("aircraft", "Units", "Helicopters", "From vehicles/heli_airframe.gd: SPEC. A kind without an entry uses the values in vehicles/helicopter.gd.", rows)
	var defence := {}
	var guns: Variant = _of("vehicles/sam_hull.gd", "SPEC")
	for name in (guns if guns is Dictionary else {}):
		defence[str(name)] = guns[name]
	_sheet("air_defence", "Weapons", "Air defence vehicles", "From vehicles/sam_hull.gd: SPEC.", defence)
	var missiles := {}
	var types := _enum("weapons/sam_missile.gd", "Type")
	var specs: Variant = _of("weapons/sam_missile.gd", "SPEC")
	for name in types:
		if specs is Dictionary and specs.get(types[name]) is Dictionary:
			missiles[name] = specs[types[name]]
	_sheet("missiles", "Weapons", "Air defence missiles", "From weapons/sam_missile.gd: SPEC.", missiles)


func _batteries() -> void:
	var rows := {}
	for name in BATTERIES:
		var row := {}
		for what in BATTERIES[name]:
			var at: Array = BATTERIES[name][what]
			var got: Variant = at[0] if at[1] == "" else _number(at[0], at[1])
			if got != null:
				row[what] = got
				if at[1] != "":
					row[what + ": where"] = "%s: %s" % at
		rows[name] = row
	_sheet("artillery", "Artillery", "Artillery", "Distances in metres, times in seconds, before anything a match changes. An error is a share of the distance. The smallest circle is the tightest one a player can order.", rows)


# Whatever has a lethal radius and a blast radius beside it, in any script.
func _explosions() -> void:
	var rows := {}
	for full in _held:
		var path: String = full.trim_prefix(ROOT)
		var all := _constants_of(path)
		for name in all:
			if not "LETHAL" in str(name) or not (all[name] is float or all[name] is int):
				continue
			var row := {"lethal": all[name]}
			for pair in [["blast", ["BLAST"]], ["damage", ["DAMAGE", "MAX_DAMAGE"]], ["armour", ["ARMOUR"]]]:
				for word in pair[1]:
					var value: Variant = all.get(str(name).replace("LETHAL", word))
					if value is float or value is int:
						row[pair[0]] = value
			if not row.has("blast") or str(name).ends_with("_F"):
				continue
			var extra := str(name).replace("LETHAL", "").replace("__", "_").trim_prefix("_").trim_suffix("_")
			var key: String = path.get_file().get_basename() + ("" if extra == "" else " " + extra)
			row["from"] = "%s: %s" % [path, name]
			rows[key] = row
			if row.has("damage"):
				_blasts[key] = [float(row.lethal), float(row.blast), float(row.damage)]
	_sheet("explosions", "Explosions", "Explosions", "lethal and blast are radii in metres, damage is what a man in the open takes inside the lethal one, armour what a vehicle takes. As written in the scripts: calibre, load and kind of match can change them.", rows)


func _shop() -> void:
	var kinds := _enum(SHOP, "Tool")
	var rows := _rows_for(kinds)
	var from := {}
	_add_lists(SHOP, kinds, rows, from)
	_add_answers("core/rts_settings.gd", ["cost"], kinds, rows, from)
	_add_answers("logistics/army_cap.gd", ["weight_of_tool"], kinds, rows, from)
	_add_answers(SUPPLY, ["men_for_tool"], kinds, rows, from)
	_add_answers("logistics/men_cap.gd", ["soldiers_of_tool"], kinds, rows, from)
	_sheet("shop", "Economy", "Everything that can be ordered", "Prices before a faction, a match or finished buildings change them.", rows, from)


func _squads() -> void:
	var rows := {}
	var kinds := _enum(SOLDIER)
	var sides := _enum(FACTION)
	var names: Variant = _of(CARDS, "CARDS")
	for i in (names.size() if names is Array else 0):
		var row := {}
		var men: Variant = _ask(CARDS, "book_men", [i])
		var count := {}
		for kind in (men if men != null else []):
			var name := str(kinds.find_key(int(kind)))
			count[name] = count.get(name, 0) + 1
		row["men"] = ", ".join(count.keys().map(func(k): return "%d %s" % [count[k], k]))
		for pair in [["count", "men_of"], ["price", "book_price"]]:
			var got: Variant = _ask(CARDS, pair[1], [i])
			if got != null:
				row[pair[0]] = got
		var tool: Variant = _ask(CARDS, "tool_of", [i])
		if tool is int:
			row["factions"] = ", ".join(sides.keys().filter(func(s): return _ask(CARDS, "card_for_side", [tool, sides[s]]) == true))
		var card: Variant = _ask(CARDS, "def", [i])
		for part in (card if card is Dictionary else {}):
			row["card.%s" % part] = card[part]
		rows[str(names[i])] = row
	_sheet("squads", "Units", "Squads", "Who is in each squad that can be ordered. From " + CARDS + ".", rows)


func _buildings() -> void:
	var kinds := _enum(SHED)
	var rows := _rows_for(kinds)
	var from := {}
	_add_lists(SHED, kinds, rows, from)
	_add_answers(SHED, ["cost", "work_for"], kinds, rows, from)
	_sheet("buildings", "Economy", "Buildings", "Price and work for each building.", rows, from)


func _factions() -> void:
	var kinds := _enum(FACTION)
	var rows := _rows_for(kinds)
	var from := {}
	_add_lists(FACTION, kinds, rows, from)
	_sheet("factions", "Economy", "Factions", "1 is normal for prices, spread, recoil and jams.", rows, from)


# What this kind of match multiplies. At the menu most of it is 1.
func _match_rules() -> void:
	var rows := {}
	for path in [BALANCE, "modes/balance_1218.gd"]:
		var script := _script(path)
		for m in (script.get_script_method_list() if script else []):
			if m.flags & METHOD_FLAG_STATIC and m.args.is_empty() and str(m.name).ends_with("_k"):
				rows[str(m.name)] = {"now": script.call(m.name), "from": "%s: %s()" % [path, m.name]}
	for name in ["reach_scale"]:
		var got: Variant = _number(SOLDIER, name)
		if got != null:
			rows[name] = {"now": got, "from": "%s: %s" % [SOLDIER, name]}
	_sheet("match", "Economy", "What the match changes", "Factors the game uses at the moment the numbers were read. Compare the main menu with a battle.", rows)


# ---- Curves ----

# `lines`: name -> a function that gives y for x. An answer that is no number is left out.
func _curve(id: String, group: String, title: String, about: String, x: String, y: String, from: String, xs: Array, lines: Dictionary, ours := "") -> void:
	var out := []
	for name in lines:
		var points := []
		for at in xs:
			var got: Variant = lines[name].call(at)
			if (got is float or got is int) and is_finite(got):
				points.append([snappedf(at, 0.001), _short(got)])
		if points.size() > 1:
			out.append({"name": str(name), "points": points})
	if not out.is_empty():
		book.curves.append({"id": id, "group": group, "title": title, "about": about, "x": x, "y": y, "from": from, "ours": ours, "lines": out})


static func _steps(least: float, most: float, count := 60) -> Array:
	var out := []
	for i in count + 1:
		out.append(lerpf(least, most, float(i) / count))
	return out


func _curves_rifles() -> void:
	var kinds := _enum(SOLDIER)
	var hit := {}
	var fear := {}
	var pace := {}
	for kind in kinds:
		var made := _soldier(kinds[kind])
		var spread: Variant = made.get("spread") if made else null
		if not spread is float:
			continue
		hit[kind] = func(d): return _ask("ui/unit_stats.gd", "hit_chance", [spread, d])
		fear[kind] = func(s): return _cone(made, s, 0.0)
		pace[kind] = func(v): return _cone(made, 0.0, v)
	_curve("hit_chance", "Bullets", "Chance to hit a standing man", "What the game's unit card says for the spread of each kind of soldier.", "metres", "chance (0 to 1)", "ui/unit_stats.gd: hit_chance()", _steps(5.0, 200.0), hit)
	var asked := "Asked for a settled man who stands, at the lowest rank, on his feet, without a faction's own spread."
	_curve("cone_fear", "Bullets", "Spread under fire", asked, "suppression", "spread", "units/aim_cone.gd: spread()", _steps(0.0, 1.0, 20), fear)
	_curve("cone_speed", "Bullets", "Spread on the move", asked, "metres a second", "spread", "units/aim_cone.gd: spread()", _steps(0.0, 6.0, 24), pace)


func _cone(made: Object, suppression: float, speed: float) -> Variant:
	return _ask("units/aim_cone.gd", "spread", [made, suppression, speed, 1.0, 0.0, false, false, 0.0, 1.0, 1.0])


func _curves_sniper() -> void:
	var far := _steps(0.0, 1400.0, 70)
	var group := "Bullets"
	_curve("sniper_time", group, "Sniper: flight time", "", "metres", "seconds", SNIPER + ": tof()", far, {"bullet": func(d): return _ask(SNIPER, "tof", [d])})
	_curve("sniper_drop", group, "Sniper: drop", "How far the bullet falls below a straight line.", "metres", "metres of drop", SNIPER + ": drop()", far, {"bullet": func(d): return _ask(SNIPER, "drop", [d])})
	_curve("sniper_speed", group, "Sniper: speed", "", "metres", "metres a second", SNIPER + ": speed_at(tof())", far, {"bullet": func(d):
		var t: Variant = _ask(SNIPER, "tof", [d])
		return _ask(SNIPER, "speed_at", [t]) if t is float else null})
	_curve("sniper_hold", group, "Sniper: how much to hold over", "For a scope set to each of these distances.", "metres", "mils", SNIPER + ": hold_mils()", _steps(100.0, 1400.0, 65),
		{"set to 100 m": func(d): return _ask(SNIPER, "hold_mils", [d, 100.0]), "set to 300 m": func(d): return _ask(SNIPER, "hold_mils", [d, 300.0]), "set to 600 m": func(d): return _ask(SNIPER, "hold_mils", [d, 600.0])})


func _curves_throwing() -> void:
	_curve("grenade", "Rockets and grenades", "Grenade: how far a man can throw", "", "metres the target is higher", "metres", "weapons/grenade.gd: max_range()", _steps(-10.0, 10.0, 40), {"grenade": func(h): return _ask("weapons/grenade.gd", "max_range", [h])})
	_curve("rocket", "Rockets and grenades", "Anti-tank rocket: flight time", "", "metres", "seconds", "weapons/rocket.gd: flight_time()", _steps(0.0, 150.0), {"rocket": func(d): return _ask("weapons/rocket.gd", "flight_time", [d])})
	_curve("rocket_drop", "Rockets and grenades", "Anti-tank rocket: drop", "", "seconds in the air", "metres", "weapons/rocket.gd: drop_at()", _steps(0.0, 5.0, 50),
		{"rocket": func(t): return _ask("weapons/rocket.gd", "drop_at", [t]), "guided missile": func(t): return _ask("weapons/rocket.gd", "drop_at", [t, true])})
	_curve("atgm_reach", "Rockets and grenades", "Guided missile team: reach from a height", "", "metres above the ground", "metres", "units/atgm_team.gd: reach_at()", _steps(0.0, 40.0, 40), {"missile": func(h): return _ask("units/atgm_team.gd", "reach_at", [Vector3(0.0, h, 0.0)])})


func _curves_guns() -> void:
	var group := "Artillery"
	var least: Variant = _number(BOMB, "MIN_RANGE")
	var most: Variant = _number(BOMB, "max_range()")
	if least != null and most != null:
		var xs := _steps(least, most)
		_curve("mortar_time", group, "Mortar: time in the air", "On level ground.", "metres", "seconds", BOMB + ": time_of_flight(solve())", xs, {"mortar": func(d):
			var v: Variant = _ask(BOMB, "solve", [Vector3.ZERO, Vector3(d, 0.0, 0.0)])
			return _ask(BOMB, "time_of_flight", [v]) if v is Vector3 else null})
		_curve("mortar_angle", group, "Mortar: angle of the tube", "", "metres", "degrees", BOMB + ": elevation_for()", xs, {"mortar": func(d):
			var a: Variant = _ask(BOMB, "elevation_for", [d])
			return rad_to_deg(a) if a is float else null})
	# The three rocket trucks share the way their rockets are worked out.
	var trucks := {
		"Grad": [_number(GRAD, "min_range()"), _number(GRAD, "max_range()"), _number(GRAD, "ELEV_MIN"), _number(GRAD, "ELEV_MAX")],
		"BM-13": [_number(BM13, "bm_min_range()"), _number(BM13, "bm_max_range()"), _number(BM13, "BM_ELEV_MIN"), _number(BM13, "BM_ELEV_MAX")],
		"TOS": [_number(TOS, "tos_min_range()"), _number(TOS, "tos_max_range()"), _number(TOS, "TOS_ELEV_MIN"), _number(TOS, "TOS_ELEV_MAX")]}
	var time := {}
	var angle := {}
	var far := 0.0
	for name in trucks:
		var t: Array = trucks[name]
		if null in t:
			continue
		far = maxf(far, t[1])
		var lay := func(d): return _ask(ROCKET, "elevation_for", [d, t[0], t[1], t[2], t[3]]) if d >= t[0] and d <= t[1] else null
		angle[name] = func(d):
			var a: Variant = lay.call(d)
			return rad_to_deg(a) if a is float else null
		time[name] = func(d):
			var a: Variant = lay.call(d)
			var v: Variant = _ask(ROCKET, "solve", [Vector3.ZERO, Vector3(d, 0.0, 0.0), a]) if a is float else null
			return _ask(ROCKET, "paced_flight", [v, 0.0]) if v is Vector3 else null
	_curve("rocket_truck_time", group, "Rocket trucks: time in the air", "On level ground, between the least and the greatest range.", "metres", "seconds", ROCKET + ": paced_flight(solve())", _steps(0.0, far, 80), time)
	_curve("rocket_truck_angle", group, "Rocket trucks: angle of the launcher", "", "metres", "degrees", ROCKET + ": elevation_for()", _steps(0.0, far, 80), angle)
	least = _number(SCUD, "scud_min_range()")
	most = _number(SCUD, "scud_max_range()")
	if least != null and most != null:
		_curve("scud_time", group, "Scud: time in the air", "", "metres", "seconds", "weapons/scud_missile.gd: flight_time()", _steps(least, most), {"Scud": func(d): return _ask("weapons/scud_missile.gd", "flight_time", [d])})
	_curve("high_ground", group, "Longer reach from high ground", "What the reach is multiplied by.", "metres the gun stands higher", "times", "weapons/high_ground.gd: reach_k()", _steps(-20.0, 20.0, 40), {"reach": func(h): return _ask("weapons/high_ground.gd", "reach_k", [h, 0.0])})
	var hurt := {}
	for pair in [["Grad rocket", "GRAD"], ["mortar shell", "MORTAR"]]:
		var v := ["_TOUCH", "_FULL", "_ZERO"].map(func(end): return _number(ARMOUR, pair[1] + end))
		if not null in v:
			hurt[pair[0]] = func(d): return _ask(ARMOUR, "worth", [d] + v)
	_curve("shell_armour", group, "What a shell close by does to a vehicle", "Distance from the hull, before its armour counts.", "metres", "damage", ARMOUR + ": worth()", _steps(0.0, 5.0, 50), hurt)


func _curves_blasts() -> void:
	var splinters := {}
	var harm := {}
	var far := 0.0
	for name in _blasts:
		var b: Array = _blasts[name]
		far = maxf(far, b[1])
		splinters[name] = func(d): return _ask("fx/shrapnel.gd", "hit_chance", [d, b[1]])
		harm[name] = func(d): return b[2] * (1.0 - clampf((d - b[0]) / maxf(b[1] - b[0], 0.01), 0.0, 1.0))
	far = minf(far, 120.0)
	_curve("blast_harm", "Explosions", "Damage by distance, for a man in the open", "", "metres", "damage", "worked out here from the table of explosions", _steps(0.0, far, 120), harm, "blast")
	_curve("splinters", "Explosions", "Chance that splinters hit a standing man", "On top of the blast.", "metres", "chance (0 to 1)", "fx/shrapnel.gd: hit_chance()", _steps(0.0, far, 120), splinters)


func _curves_supply() -> void:
	_curve("haul", "Economy", "What a longer way does to supplies", "What the income of a base is multiplied by.", "metres", "times", SUPPLY + ": haul_k_at(), ammo_haul_k_at()", _steps(0.0, 1500.0, 75),
		{"supplies": func(d): return _ask(SUPPLY, "haul_k_at", [d]), "ammunition": func(d): return _ask(SUPPLY, "ammo_haul_k_at", [d])})
	_curve("haul_time", "Economy", "How long a supply lorry takes", "", "metres", "seconds", SUPPLY + ": run_secs()", _steps(0.0, 1500.0, 75), {"lorry": func(d): return _ask(SUPPLY, "run_secs", [d])})
	_curve("late", "Economy", "Frontlines: morale falls faster later on", "", "minutes", "times", MORALE + ": late_k()", _steps(0.0, 70.0, 70), {"loss": func(m): return _ask(MORALE, "late_k", [m * 60.0])})


# ---- Every value ----

func _values(full: String) -> void:
	var path := full.trim_prefix(ROOT)
	var script: GDScript = _held[full]
	var fixed := {}
	for name in _constants_of(path):
		var value: Variant = _constants_of(path)[name]
		if not (value is GDScript and value.resource_path == ""):
			fixed[str(name)] = _plain(value, 5, true)
	var now := {}
	for name in _statics(script):
		var value: Variant = script.get(name)
		if value != null and not value is Object:
			now[name] = _plain(value, 3, false)
	if not fixed.is_empty() or not now.is_empty():
		book.values[path] = {"constants": fixed, "variables": now}
	# Only a mark that tells whether an update changed this file. Nothing can be read from it.
	var mark := FileAccess.get_sha256(full.get_basename() + ".gdc")
	if mark == "":
		mark = FileAccess.get_sha256(full)
	if mark != "":
		book.prints[path] = mark.left(16)


func _statics(script: GDScript) -> Array:
	var out := []
	var after := false
	var headings := PROPERTY_USAGE_CATEGORY | PROPERTY_USAGE_GROUP | PROPERTY_USAGE_SUBGROUP
	for property in script.get_property_list():
		if property.name == "script/source":
			after = true
		elif after and property.name != "script" and int(property.usage) & headings == 0:
			out.append(str(property.name))
	return out


static func _short(value: float) -> float:
	# Six digits that count, however small the number is.
	if value == 0.0 or not is_finite(value):
		return value
	return snappedf(value, pow(10.0, floorf(log(absf(value)) / log(10.0)) - 5.0))


# `own`: from the game's files. What it only knows while running can hold a player's name, an
# address or a path, and people share these lists, so of that no text is written down.
func _plain(value: Variant, depth: int, own: bool) -> Variant:
	match typeof(value):
		TYPE_NIL, TYPE_BOOL:
			return value
		TYPE_INT:
			return value if absi(value) < MAX_WHOLE else "<number>"
		TYPE_FLOAT:
			return _short(value) if is_finite(value) else str(value)
		TYPE_STRING, TYPE_STRING_NAME, TYPE_NODE_PATH:
			var text := str(value)
			# A long word without spaces could be an address or a password.
			if not own or not text.begins_with("res://") and (text.contains("://") or text.length() > 32 and not text.contains(" ")):
				return "<text>" if text != "" else ""
			return text.left(MAX_TEXT)
		TYPE_VECTOR2, TYPE_VECTOR2I:
			return [_plain(value.x, 0, own), _plain(value.y, 0, own)]
		TYPE_VECTOR3, TYPE_VECTOR3I:
			return [_plain(value.x, 0, own), _plain(value.y, 0, own), _plain(value.z, 0, own)]
		TYPE_COLOR:
			return "#" + value.to_html()
		TYPE_OBJECT:
			if not is_instance_valid(value):
				return null
			return value.resource_path if value is Resource and value.resource_path != "" else "<%s>" % value.get_class()
		TYPE_DICTIONARY:
			if depth <= 0 or not own and value.keys().any(func(k): return not (k is int or k is float) or k >= MAX_WHOLE):
				return "<%d entries>" % value.size()
			var out := {}
			for key in value:
				if out.size() >= MAX_ITEMS:
					out["<more>"] = value.size() - MAX_ITEMS
					break
				out[str(key).left(MAX_TEXT)] = _plain(value[key], depth - 1, own)
			return out
	if typeof(value) >= TYPE_ARRAY:
		if depth <= 0:
			return "<%d items>" % value.size()
		var out := []
		for i in mini(value.size(), MAX_ITEMS):
			out.append(_plain(value[i], depth - 1, own))
		if value.size() > MAX_ITEMS:
			out.append("<%d more>" % (value.size() - MAX_ITEMS))
		return out
	return "<%s>" % type_string(typeof(value)) if not own else str(value).left(MAX_TEXT)
