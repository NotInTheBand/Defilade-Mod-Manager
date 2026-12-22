extends Object

# Part of Defilade Mod Management's developer mode. A release build of Godot passes over most
# mistakes in a running script without a word. So while "Find hidden mistakes" is on, the mods
# the person works on are loaded with small checks added in memory, which write what they find
# to the log. No file of a mod is changed.
#
# A check goes in front of a statement, in the same line, so line numbers stay the same:
#   `g.monney += 5` becomes `__w.at(12, g, []); g.monney += 5`
# It only looks at what can be looked at twice without harm: names, properties, `x[i]` and a
# few getters. The statement itself stays as it was.
#
# Never freed, because scripts still point to it while the game closes.

const MARK := 'static var __w = Engine.get_meta(&"dmm_watch")'
## Functions without side effects, so a check may call them too.
const PURE := ["get_game", "get_tree", "get_root", "get_se", "get_camera", "get_parent", "get_viewport"]
const WORDS := ["if", "elif", "else", "for", "while", "match", "when", "return", "and", "or", "not", "in", "is", "as", "var", "const", "func", "class", "extends", "static", "await", "pass", "break", "continue", "self", "super", "true", "false", "null", "signal", "enum", "breakpoint", "assert", "preload", "load", "void"]
## Calls that name something of an object in quotes.
const BY_NAME := {"get": "get", "set": "set", "call": "call", "call_deferred": "call", "set_deferred": "set"}
const API := {"get_prop": "get", "set_prop": "set", "scale_prop": "set"}
const API_GAME := {"get_game_prop": "get", "set_game_prop": "set"}
## A line that was fine this often is only looked at now and then, so the game stays playable.
const OFTEN := 2000
const SKIP := 20
const MAX_NEVER := 40

## In an online game nothing is checked.
var paused := false

var _recorder
# What Array, Dictionary, Vector3 and so on can do: function -> [fewest, most arguments].
var _builtins: Dictionary
var _sites: Array[Dictionary] = []
var _arguments := {}
var _made := {}
# What was there at least once, of the names a mod isn't sure about.
var _met := {}
var _main := OS.get_main_thread_id()

var _strings := RegEx.create_from_string("\"\"\"[\\s\\S]*?(?:\"\"\"|$(?![\\s\\S]))|'''[\\s\\S]*?(?:'''|$(?![\\s\\S]))|\"(?:\\\\[\\s\\S]|[^\"\\\\])*\"?|'(?:\\\\[\\s\\S]|[^'\\\\])*'?|#[^\\n]*")
var _visible := RegEx.create_from_string("[^\\n]")
var _brackets := RegEx.create_from_string("[()\\[\\]{},]")
var _word := RegEx.create_from_string("[A-Za-z_]\\w*")
var _lambda := RegEx.create_from_string("\\bfunc\\s*\\w*\\s*\\([^()]*\\)\\s*(?:->\\s*\\w+\\s*)?:\\s*$")
var _named := RegEx.create_from_string("^(?:static\\s+)?func\\s+(\\w+)")
var _no_check := RegEx.create_from_string("^(?:(?:elif|else|func|class|static|enum|signal|const)\\b|[@)\\]}])")
var _member := RegEx.create_from_string("^(?:static|func|class|enum|signal|const|var|pass)\\b")
var _fresh := RegEx.create_from_string("\\b(?:for|var)\\s+(\\w+)")
var _params := RegEx.create_from_string("\\bfunc\\s*\\w*\\s*\\(([^()]*)\\)")
var _guard := RegEx.create_from_string("\\b(?:and|or|if|else|while|is_instance_valid|has_method|has_signal|is)\\b|&&|\\|\\|")
var _simple := RegEx.create_from_string("^(?:[a-z_]\\w*|\\d+|\"[^\"\\\\]*\")$")
var _literal := RegEx.create_from_string("^\\s*&?\"(\\w+)\"")
var _object_and_name := RegEx.create_from_string("^\\s*([a-z_]\\w*)\\s*,\\s*\"(\\w+)\"")
var _asks := RegEx.create_from_string("\\bhas_(?:method|signal|prop)\\([^\\n\"]*\"(\\w+)\"\\)|\"(\\w+)\" in\\b")
var _maybe := RegEx.create_from_string("\\b(?:and|or)\\b|&&|\\|\\||^\\s*(?:if|while|for)\\b.*:")
var _choice := RegEx.create_from_string("\\bif\\b[^\\n]*\\belse\\b")
var _null_test := RegEx.create_from_string("[=!]=\\s*null\\b|\\btypeof\\(|\\bis\\b|\\bis_instance_valid\\(")
var _kept_in := RegEx.create_from_string("^\\s*(?:var\\s+)?(\\w+)\\s*(?::\\s*\\w*\\s*)?=(?!=)")
# Name -> how a script finds out what kind of thing it holds.
var _kind_tests := {}
# Names the script asks about before it uses them, as good mods do.
var _asked_for := {}
var _assigned := RegEx.create_from_string("^\\s*=(?!=)")

func start(recorder, builtins: Dictionary) -> void:
	_recorder = recorder
	_builtins = builtins


# ---- Loading a script with checks ----

## The script with checks, or null if they don't fit, so that it is loaded as it is.
func load_checked(id: String, file: String, path: String) -> GDScript:
	if paused or not FileAccess.file_exists(path):
		return null
	var text := FileAccess.get_file_as_string(path).replace("\r\n", "\n")
	var raw := text.split("\n")
	var key := "%s/%s" % [id, file]
	if not _made.has(key) or _made[key][0] != text:
		_made[key] = [text, _weave(text, raw, id, file)]
	var lines: PackedStringArray = _made[key][1]
	# Should a check not fit somewhere, that line does without.
	for attempt in 4:
		var script := GDScript.new()
		script.source_code = "\n".join(lines) + "\n" + MARK + "\n"
		_recorder.catch_errors(true)
		var error := script.reload(false)
		var wrong: Array = _recorder.catch_errors(false)
		if error == OK:
			_recorder.name_script(script.source_code, id, file)
			return script
		var changed := false
		for line in wrong:
			if line > 0 and line <= raw.size() and lines[line - 1] != raw[line - 1]:
				lines[line - 1] = raw[line - 1]
				changed = true
		_made[key][1] = lines
		if not changed:
			break
	return null

func _weave(text: String, raw: PackedStringArray, id: String, file: String) -> PackedStringArray:
	var code := _blank(text)
	var lines := code.split("\n")
	var out := raw.duplicate()
	var pairs := _pair(code)
	_asked_for.clear()
	for m in _asks.search_all(text):
		_asked_for[m.get_string(1) + m.get_string(2)] = true
	# How deep in brackets each line starts, and where in the text.
	var depths := PackedInt32Array()
	var offsets := PackedInt32Array()
	var offset := 0
	var depth := 0
	var joined := false
	var long := false
	# Blocks that are open: what they are, their indent, and how deep in brackets.
	var blocks: Array[Dictionary] = [{"kind": "file", "indent": -1, "depth": 0}]
	var starts: Array[Dictionary] = []
	for n in lines.size():
		var line := lines[n]
		var words := line.strip_edges()
		offsets.append(offset)
		offset += line.length() + 1
		depths.append(depth)
		var before := depth
		depth += _deeper(line)
		if words != "" and not joined and not long:
			var indent := line.length() - line.lstrip(" \t").length()
			while blocks.size() > 1 and (blocks[-1]["indent"] >= indent or blocks[-1]["depth"] > before):
				blocks.pop_back()
			var inside: Dictionary = blocks[-1]
			var statement: bool = inside["depth"] == before
			if statement:
				starts.append({"line": n, "indent": indent, "inside": inside})
			if words.ends_with(":"):
				var found := _named.search(words)
				if not found and _lambda.search(line):
					blocks.append({"kind": "func", "name": "a function without a name", "indent": indent, "depth": depth, "line": n})
				elif statement:
					var kind := "func" if found else "block"
					if words.begins_with("class ") or words.begins_with("match "):
						kind = words.get_slice(" ", 0)
					blocks.append({"kind": kind, "name": found.get_string(1) if found else "", "indent": indent, "depth": depth, "line": n})
		joined = words.ends_with("\\")
		if (line.count("\"\"\"") + line.count("'''")) % 2:
			long = not long
	for i in starts.size():
		var n: int = starts[i]["line"]
		var indent: int = starts[i]["indent"]
		var inside: Dictionary = starts[i]["inside"]
		var words := lines[n].strip_edges()
		var added := ""
		if inside["kind"] == "class":
			# A class inside a script doesn't see the script's own variable.
			if not inside.has("seen") and _member.search(words):
				inside["seen"] = true
				added = MARK + "; "
		elif inside["kind"] in ["func", "block"] and not _no_check.search(words):
			if inside["kind"] == "func" and not inside.has("seen"):
				inside["seen"] = true
				added = "__w.ran(%d); " % _sites.size()
				_sites.append({"mod": id, "file": file, "line": int(inside["line"]) + 1, "name": inside["name"], "ran": false})
			var end := offsets[starts[i + 1]["line"]] if i + 1 < starts.size() else code.length()
			for check in _checks(code, text, offsets[n], end, pairs):
				added += "__w.at(%d, %s, [%s]); " % [_sites.size(), check["root"], ", ".join(check["values"])]
				check.merge({"mod": id, "file": file, "line": n + 1, "passes": 0, "done": false})
				_sites.append(check)
		if added != "":
			out[n] = raw[n].left(indent) + added + raw[n].substr(indent)
	return out

## The same text with strings and comments blanked, so what is in them doesn't count.
func _blank(text: String) -> String:
	var parts := PackedStringArray()
	var at := 0
	for m in _strings.search_all(text):
		var found := m.get_string()
		parts.append(text.substr(at, m.get_start() - at))
		var quotes := 0
		if not found.begins_with("#"):
			quotes = 3 if found.length() >= 6 and found.left(3) in ["\"\"\"", "'''"] else 1
		if quotes and found.length() >= 2 * quotes:
			parts.append(found.left(quotes) + _visible.sub(found.substr(quotes, found.length() - 2 * quotes), " ", true) + found.right(quotes))
		else:
			parts.append(_visible.sub(found, " ", true))
		at = m.get_end()
	parts.append(text.substr(at))
	return "".join(parts)

func _deeper(line: String) -> int:
	return line.count("(") + line.count("[") + line.count("{") - line.count(")") - line.count("]") - line.count("}")

## For each bracket that opens: where it closes, and how many things are between them.
func _pair(code: String) -> Dictionary:
	var pairs := {}
	var open: Array[Array] = []
	for m in _brackets.search_all(code):
		var at := m.get_start()
		match m.get_string():
			"(", "[", "{":
				open.append([at, 0, at])
			",":
				if not open.is_empty():
					open[-1][1] += 1
					open[-1][2] = at
			_:
				if not open.is_empty():
					var from: Array = open.pop_back()
					var last := code.substr(from[2] + 1, at - from[2] - 1).strip_edges()
					pairs[from[0]] = [at, from[1] + (0 if last == "" else 1)]
	return pairs

## The checks for the statement between `from` and `to`.
func _checks(code: String, text: String, from: int, to: int, pairs: Dictionary) -> Array[Dictionary]:
	var statement := code.substr(from, to - from)
	# Names made in this statement don't exist yet in front of it.
	var fresh := {}
	for m in _fresh.search_all(statement):
		fresh[m.get_string(1)] = true
	for m in _params.search_all(statement):
		for p in m.get_string(1).split(","):
			var name := _word.search(p)
			if name:
				fresh[name.get_string()] = true
	var guarded := _guard.search(statement) != null
	var choice := _choice.search(statement) != null
	var tested := _tests_result(code, statement, from, to)
	var found: Array[Dictionary] = []
	var seen := {}
	# Searching only this part matters: Godot goes through the whole text for every search.
	var names := {}
	var all := _word.search_all(statement)
	for m in all:
		names[from + m.get_start()] = m.get_string()
	for m in all:
		var root := m.get_string()
		if root in WORDS or root[0] != root[0].to_lower() or fresh.has(root):
			continue
		var prior := from + m.get_start() - 1
		if prior >= from and (code[prior] in ".$%@&^" or code[prior].is_valid_int()):
			continue
		var at := from + m.get_end()
		var steps := []
		var values := PackedStringArray()
		var last := []
		while at < to:
			if code[at] == "[" and pairs.has(at):
				var end: int = pairs[at][0]
				var key := text.substr(at + 1, end - at - 1).strip_edges()
				if not _simple.search(key) or fresh.has(key) or key in WORDS:
					break
				# Setting a new key in a dictionary is fine.
				if _assigned.search(code.substr(end + 1, 8)):
					last = []
					break
				last = ["index", values.size(), key]
				steps.append(last)
				values.append(key)
				at = end + 1
				continue
			if code[at] != "." or not names.has(at + 1):
				break
			var word: String = names[at + 1]
			var after := at + 1 + word.length()
			if after < code.length() and code[after] == "(":
				if not pairs.has(after):
					break
				var end: int = pairs[after][0]
				var count: int = pairs[after][1]
				var args := text.substr(after + 1, mini(end - after - 1, 200))
				if word in PURE and count == 0 and code.substr(end + 1, 1) == ".":
					steps.append(["call", word])
					last = []
					at = end + 1
					continue
				last = ["call", word, count]
				var literal := _literal.search(args)
				if literal and BY_NAME.has(word):
					last = [BY_NAME[word] + "_named", literal.get_string(1), count - 1 if BY_NAME[word] == "call" else 0]
				elif literal and API_GAME.has(word):
					last = [API_GAME[word] + "_game", literal.get_string(1), maxi(count - 1, 0)]
				elif API.has(word):
					var other := _object_and_name.search(args)
					if other and not fresh.has(other.get_string(1)) and not other.get_string(1) in WORDS:
						found.append({"root": other.get_string(1), "steps": [], "values": PackedStringArray(), "last": [API[word] + "_named", other.get_string(2), 0], "guarded": guarded, "asked": false,
							"quiet": API[word] == "get" and (tested or count > 2) or _sorted_out(statement, m.get_start(), other.get_string(1), choice)})
				break
			last = ["prop", word]
			steps.append(last)
			at = after
		if last.is_empty() and steps.is_empty():
			continue
		if not last.is_empty() and not steps.is_empty() and steps[-1] == last:
			steps.pop_back()
		var id := str([root, steps, last])
		if seen.has(id):
			continue
		seen[id] = true
		var reads: bool = not last.is_empty() and last[0] in ["get_named", "get_game"]
		var quiet: bool = reads and (tested or last[2] > 0) or _sorted_out(statement, m.get_start(), root, choice)
		var asked: bool = not last.is_empty() and last[0] != "index" and _asked_for.has(last[1])
		found.append({"root": root, "steps": steps, "values": values, "last": last, "guarded": guarded, "asked": asked, "quiet": quiet})
	return found

## True if the code looks at what it got by name, so it expects that there may be nothing.
func _tests_result(code: String, statement: String, from: int, to: int) -> bool:
	if not (".get(" in statement or "get_prop(" in statement or "get_game_prop(" in statement):
		return false
	if _null_test.search(statement):
		return true
	var kept := _kept_in.search(statement)
	if not kept:
		return false
	var name := kept.get_string(1)
	var next := code.substr(to, 2000).get_slice("\nfunc ", 0)
	return RegEx.create_from_string("\\b%s\\s*(?:[=!]=\\s*null\\b|is\\b)|\\b(?:typeof|is_instance_valid)\\(\\s*%s\\b|\\bif\\s+(?:not\\s+)?%s\\s*(?::|and\\b|or\\b)" % [name, name, name]).search(next) != null

## True if the same statement first finds out what kind of thing `root` is, as in
## `if unit is Tank and unit.turret`. A check comes before all of it, so it can't tell.
func _sorted_out(statement: String, at: int, root: String, choice: bool) -> bool:
	var before := statement if choice else statement.left(at)
	if not choice and not _maybe.search(before):
		return false
	if not _kind_tests.has(root):
		_kind_tests[root] = RegEx.create_from_string("\\b%s\\s+is\\b|\\b%s\\.(?:has_\\w+|is_class|is_in_group|get_class|get_script|get)\\(|\\bin\\s+%s\\b|\\b(?!(?:is_instance_valid|str|and|or|not|if|in)\\b)\\w+\\([^()]*\\b%s\\b(?!\\s*[.\\[(])" % [root, root, root, root])
	return _kind_tests[root].search(before) != null


# ---- While the mod runs ----

func ran(site: int) -> void:
	_sites[site]["ran"] = true

func at(site: int, root: Variant, values: Array) -> void:
	# Two threads can't both change what is kept here.
	if paused or OS.get_thread_caller_id() != _main:
		return
	var s := _sites[site]
	if s["done"]:
		return
	var passes: int = s["passes"]
	s["passes"] = passes + 1
	if passes > OFTEN and passes % SKIP:
		return
	var on: Variant = root
	var name: String = s["root"]
	for step in s["steps"]:
		if not _there(s, on, name):
			return
		match step[0]:
			"prop":
				if not _has(s, on, name, step[1]):
					return
				if not (on is Object or on is Dictionary):
					return
				on = on.get(step[1])
				name += "." + step[1]
			"index":
				var key: Variant = values[step[1]]
				if not _in_range(s, on, name, key):
					return
				on = on[key]
				name += "[%s]" % step[2]
			"call":
				if not on is Object or not on.has_method(step[1]):
					return
				on = on.call(step[1])
				name += ".%s()" % step[1]
	var last: Array = s["last"]
	if last.is_empty() or not _there(s, on, name):
		return
	match last[0]:
		"prop":
			_has(s, on, name, last[1])
		"index":
			_in_range(s, on, name, values[last[1]])
		"call", "call_named":
			if on is Object:
				_can_call(s, on, name, last[1], last[2])
			elif last[0] == "call":
				_builtin(s, on, name, last[1], last[2])
		"get_named":
			if on is Object and _missing(s, on, last[1]) and not s["asked"]:
				_tell(s, "warn", "%s has no \"%s\", so this gives nothing%s" % [_what(on, name), last[1], _near(on, last[1])])
		"set_named":
			if on is Object and _missing(s, on, last[1]) and not s["asked"]:
				_tell(s, "error", "%s has no \"%s\", so nothing is set%s" % [_what(on, name), last[1], _near(on, last[1])])
		"get_game", "set_game":
			var game = on.get_game() if on is Object and on.has_method("get_game") else null
			if game and _missing(s, game, last[1]):
				_tell(s, "error" if last[0] == "set_game" else "warn", "The game has no \"%s\"%s" % [last[1], _near(game, last[1])])

## False when there is nothing to look at.
func _there(s: Dictionary, on: Variant, name: String) -> bool:
	if typeof(on) != TYPE_NIL and (typeof(on) != TYPE_OBJECT or is_instance_valid(on)):
		return true
	if not s["guarded"]:
		# A freed object also equals null in a release build.
		var gone := str(on) == "<Freed Object>"
		_tell(s, "error", ("%s no longer exists. Using it can crash the game" if gone else "%s is null, so this line does nothing") % name)
	return false

func _has(s: Dictionary, on: Variant, name: String, wanted: String) -> bool:
	if on is Dictionary:
		if on.has(wanted) or on.has(StringName(wanted)):
			return true
		if not s["guarded"]:
			_tell(s, "error", "%s has no \"%s\"" % [name, wanted])
		return false
	if not on is Object:
		return true
	if not _missing(s, on, wanted):
		return wanted in on
	if s["asked"] or on.has_method(wanted) or on.has_signal(wanted):
		return false
	var script: Script = on if on is Script else on.get_script()
	while script:
		if script.get_script_constant_map().has(wanted):
			return false
		script = script.get_base_script()
	_tell(s, "error", "%s has no \"%s\"%s" % [_what(on, name), wanted, _near(on, wanted)])
	return false

## True if this is worth telling. Where the mod itself finds out whether it is there, it is
## only kept for the end.
func _missing(s: Dictionary, on: Object, wanted: String) -> bool:
	if wanted in on:
		if s["quiet"]:
			_met["%s/%s/%s" % [s["mod"], s["file"], wanted]] = true
		return false
	if not s["quiet"]:
		return true
	if not s["asked"]:
		s.get_or_add("missed", {})[wanted] = true
	return false

func _in_range(s: Dictionary, on: Variant, name: String, key: Variant) -> bool:
	if not _there(s, on, name):
		return false
	var fits := true
	if on is Dictionary:
		fits = on.has(key)
	elif typeof(on) >= TYPE_ARRAY:
		fits = key is int and key < on.size() and key >= -on.size()
	else:
		return false
	if not fits and not s["guarded"]:
		_tell(s, "error", "%s has no [%s]%s" % [name, str(key).left(80), "" if on is Dictionary else ". It holds %d" % on.size()])
	return fits

func _can_call(s: Dictionary, on: Object, name: String, method: String, given: int) -> void:
	if not on.has_method(method):
		if s["quiet"]:
			s.get_or_add("missed", {})[method] = true
		elif not s["asked"] and not (on is Script and method == "new"):
			_tell(s, "error", "%s has no %s(), so this does nothing%s" % [_what(on, name), method, _near(on, method)])
		return
	var key := [on.get_script(), on.get_class(), method]
	if not _arguments.has(key):
		_arguments[key] = [0, 999]
		for m in on.get_method_list():
			if m["name"] == method:
				var most: int = m["args"].size()
				_arguments[key] = [most - m["default_args"].size(), 999 if m["flags"] & METHOD_FLAG_VARARG else most]
				break
	_fits(s, name, method, given, _arguments[key])

func _builtin(s: Dictionary, on: Variant, name: String, method: String, given: int) -> void:
	# Asking Godot itself (`Callable.create`) crashes a release build if there is no such function.
	var type := type_string(typeof(on))
	if not _builtins.has(type):
		return
	if not _builtins[type].has(method):
		return _tell(s, "error", "%s has no %s(), so this does nothing" % ["%s (%s)" % [name, type], method])
	_fits(s, name, method, given, _builtins[type][method])

func _fits(s: Dictionary, name: String, method: String, given: int, wants: Array) -> void:
	if given < wants[0] or given > wants[1]:
		var number := "%d" % wants[0] if wants[0] == wants[1] else "%d or more" % wants[0] if wants[1] == 999 else "%d to %d" % wants
		_tell(s, "error", "%s.%s() needs %s value%s but gets %d, so this does nothing" % [name, method, number, "" if number == "1" else "s", given])

func _what(on: Object, name: String) -> String:
	var script: Script = on.get_script()
	return "%s (%s)" % [name, script.resource_path if script and script.resource_path.begins_with("res://") else on.get_class()]

## Only for what is told, because going through every name takes long.
func _near(on: Object, wanted: String) -> String:
	var best := ""
	var score := 0.6
	for list in [on.get_property_list(), on.get_method_list()]:
		for p in list:
			var like := wanted.similarity(p["name"])
			if like > score:
				best = p["name"]
				score = like
	return ". Did you mean \"%s\"?" % best if best != "" else ""

## Once for each check. Playing on tells nothing new.
func _tell(s: Dictionary, level: String, text: String) -> void:
	s["done"] = true
	_recorder.found({"level": level, "mod": s["mod"], "file": s["file"], "line": s["line"], "text": text})

## Names the functions that never ran, which is how a misspelled event shows, and what the mod
## looked for with care but never found, which can be a misspelled name.
func finish() -> void:
	var never := {}
	var missed := {}
	for s in _sites:
		var place := [s["mod"], s["file"]]
		if s.has("ran") and not s["ran"]:
			never.get_or_add(place, []).append("%s (line %d)" % [s["name"], s["line"]])
		for name in s.get("missed", {}):
			var names: Array = missed.get_or_add(place, [])
			var text := "\"%s\" (line %d)" % [name, s["line"]]
			if not _met.has("%s/%s/%s" % [s["mod"], s["file"], name]) and not text in names:
				names.append(text)
	_list(never, "Never ran: ")
	_list(missed, "Looked for but never found, which may be on purpose: ")

func _list(places: Dictionary, title: String) -> void:
	for place in places:
		var names: Array = places[place]
		if names.is_empty():
			continue
		var more := " and %d more" % (names.size() - MAX_NEVER) if names.size() > MAX_NEVER else ""
		_recorder.found({"level": "info", "mod": place[0], "file": place[1], "line": 0, "text": "%s%s%s" % [title, ", ".join(names.slice(0, MAX_NEVER)), more]})
