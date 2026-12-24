extends SceneTree
# Tries crates/dmm-core/lobby/chat_consent.gd with a made-up chat. It needs nothing from the game:
#   godot --headless --script dev/lobby/chat_consent.gd
# With `-- show` it also prints the chat as players would see it.

const OWNER := 1
const BOB := 76561190000000002
const ANN := 76561190000000003
const CAT := 76561190000000004       # has the manager
const MODS := [{"id": "tough", "name": "Tough Tanks", "version": "1", "kind": "host", "asks": 1},
	{"id": "snow", "name": "More Snow", "version": "1", "kind": "visual", "asks": 1},
	{"id": "guns", "name": "New Guns", "version": "1", "kind": "", "asks": 1}]

var chat
var now := 0.0
var lines := []                      # everything in the chat: [who, text]
var said := []                       # answers that came out
var lost := false                    # Steam swallows our lines
var covered := []                    # older questions whose answers still count
var names := {OWNER: "Owner", BOB: "Bob", ANN: "Ann", CAT: "Cat"}
var bad := 0
var count := 0
var show := false


func _init() -> void:
	show = "show" in OS.get_cmdline_user_args()
	for m in get_method_list():
		if m.name.begins_with("test_"):
			if show:
				print("--- ", m.name)
			fresh()
			call(m.name)
	print("All good, %d checks" % count if bad == 0 else "%d of %d failed" % [bad, count])
	quit(1 if bad > 0 else 0)


func fresh() -> void:
	var script := GDScript.new()
	script.source_code = FileAccess.get_file_as_string(ProjectSettings.globalize_path("res://").path_join("crates/dmm-core/lobby/chat_consent.gd"))
	if script.reload() != OK:
		print("The script doesn't compile")
		quit(1)
	chat = script.new()
	now = 1000.0
	lines = []
	said = []
	lost = false
	covered = []
	chat.tick(now)
	chat.still = func(code: String) -> bool: return code == chat._code or code in covered
	chat.answered.connect(func(id: int, what: String, code: String) -> void: said.append([names[id], what, code]))
	# Steam gives our own line back a little later, not inside of the call.
	chat.say.connect(func(text: String) -> void:
		check(text.length() <= 120, "too long: " + text)
		check(text.begins_with("[Mods] "), "no tag: " + text)
		if not lost:
			_back.append(text))

var _back := []

func wait(seconds: float) -> void:
	var until := now + seconds
	while now < until:
		now += 0.25
		chat.tick(now)
		var all := _back
		_back = []
		for text in all:
			line(OWNER, text)


func line(id: int, text: String) -> void:
	lines.append([names[id], text])
	if show:
		print("%6.1f  %s: %s" % [now - 1000.0, names[id], text])
	chat.heard(id, text)


func here(ids: Array) -> void:
	chat.people(ids.map(func(id: int) -> Dictionary: return {"id": id, "name": names[id]}))


func ours(from := 0) -> Array:
	return lines.slice(from).filter(func(l: Array) -> bool: return l[1].begins_with("[Mods]")).map(func(l: Array) -> String: return l[1])


func check(ok: bool, what: String) -> void:
	count += 1
	if not ok:
		bad += 1
		print("FAILED ", what)


func same(got, want, what: String) -> void:
	check(got == want, "%s: got %s, wanted %s" % [what, got, want])


func ask(ids := [BOB]) -> void:
	here(ids)
	chat.question("one", MODS)
	wait(15)


func test_words() -> void:
	for t in ["y", "Y", "[Y]", " yes ", "Yes!", "YESSSS", "yeah", "yep", "yup", "ok", "OK.", "okay", "k", "kk", "sure", "sure man", "yes please", "I agree",
			"i consent", "yes to the mods", "fine with me", "that's fine", "yes yes", "👍", "👍🏽", "ja", "Oui", "sí", "да", "tak", "sim", "はい", "是", "네", "ye​s"]:
		same(chat.read(t).says, "yes", t)
	for t in ["n", "N", "[n]", "no", "NOOOO", "nope", "nah", "no thanks", "no mods", "no no", "not ok", "i dont agree", "I don't consent", "I do not agree", "👎", "nein", "non", "нет",
			"nie", "não", "いいえ", "不", "아니요", "no, thank you"]:
		same(chat.read(t).says, "no", t)
	for t in ["", "   ", "hi", "hello all", "what is this?", "mods?", "not sure", "no problem", "no worries", "?", "...", "yesterday", "now", "nothing", "none of my friends say yes to that ever",
			"I would say yes if I knew what these mods are doing", "x".repeat(200), "yes ".repeat(60), "please", "the mods", "123", "\u202e\u202d"]:
		same(chat.read(t).says, "", t)
	for t in ["yes?", "ok?", "y or n?", "yes no", "Y/N", "[Y] [N]", "no?", "yes but no tanks", "ok lets go", "no tanks please", "yeah no", "ok then not", "dont mind, ok", "ok but why"]:
		check(chat.read(t).says in ["yes?", "no?"], "%s: %s" % [t, chat.read(t).says])
	for w in chat.YES.split(","):
		same(chat.read(w).says, "yes", w)
	for w in chat.NO.split(","):
		same(chat.read(w).says, "no", w)


func test_questions_without_a_mark() -> void:
	for t in ["do i agree", "do i consent to the mods", "is it ok", "is that fine", "is it ok with the mods", "am i ok"]:
		same(chat.read(t).says, "yes?", t)
	same(chat.read("do not agree").says, "no", "do not agree")


# The files of this one can't be read, so it can't be told whether it holds back online. It would
# get the same answer as the others, so a yes has to be about it, too.
func test_names_all_that_a_yes_turns_on() -> void:
	here([BOB])
	chat.question("one", [MODS[0], {"id": "packed", "name": "Packed Sky", "version": "1", "kind": "visual", "asks": 2}, {"id": "hud", "name": "Clean Hud", "version": "1", "kind": "visual", "asks": 0}])
	wait(15)
	check("Packed Sky" in lines[0][1] and not "Clean Hud" in lines[0][1], "names every mod that waits for an answer: " + lines[0][1])


# The host pressed Start, so nothing is asked any more. Until the match runs, a no still counts.
func test_no_while_it_starts() -> void:
	ask([BOB, ANN])
	line(BOB, "yes")
	line(ANN, "yes")
	said.clear()
	covered = ["one"]
	chat.question("", [])
	line(BOB, "no")
	line(ANN, "yes")
	same(said, [["Bob", "no", "one"]], "a no counts, and nothing else")
	wait(5)
	check(not lines.slice(-1)[0][1].begins_with("[Mods]"), "nothing is written then")


func test_yes_and_no() -> void:
	ask([BOB, ANN])
	same(ours().size(), 3, "one question for both")
	check("Tough Tanks" in lines[0][1] and "More Snow" in lines[0][1], "names the mods")
	check(not "New Guns" in lines[0][1], "a mod that everybody needs isn't asked about")
	line(BOB, "Yeah")
	line(ANN, "nope")
	same(said, [["Bob", "yes", "one"], ["Ann", "no", "one"]], "answers")
	wait(10)
	same(ours().size(), 5, "both confirmed")
	check(ours()[3].begins_with("[Mods] Ann: no") and ours()[4].begins_with("[Mods] Bob: yes"), "confirmations: %s" % [ours().slice(3)])
	wait(300)
	same(ours().size(), 5, "quiet afterwards")


func test_mind_changed() -> void:
	ask()
	line(BOB, "y")
	wait(10)
	line(BOB, "y")
	wait(10)
	same(ours().size(), 4, "the same again needs no line")
	line(BOB, "no")
	line(BOB, "yes")
	line(BOB, "no")
	wait(10)
	same(said.map(func(s: Array) -> String: return s[1]), ["yes", "no", "yes", "no"], "each change counts at once")
	same(ours().size(), 5, "only the last one is confirmed")
	check("no, noted" in ours()[4], ours()[4])


func test_silence_and_reminder() -> void:
	ask()
	wait(1000)
	same(said, [], "silence is no answer")
	same(ours().size(), 4, "one reminder, then quiet")
	line(BOB, "ok")
	same(said.size(), 1, "still counts late")


func test_ok_meant_for_somebody_else() -> void:
	ask()
	line(CAT, "can you take west?")
	line(BOB, "ok")
	same(said, [], "ok to somebody else")
	wait(5)
	check("just [Y] or [N]" in lines[-1][1], "asks back: %s" % [lines[-1]])
	line(BOB, "ok")
	same(said, [["Bob", "yes", "one"]], "after asking back")


func test_talk_around() -> void:
	ask()
	line(CAT, "gl")
	line(BOB, "Y")
	same(said.size(), 1, "a bare Y counts whatever else is said")
	line(CAT, "need more tanks?")
	line(BOB, "nah")
	same(said[-1], ["Bob", "no", "one"], "a no always counts")
	line(CAT, "sure?")
	line(BOB, "yes")
	same(said.size(), 2, "back to yes only if it's meant")


func test_not_asked_not_counted() -> void:
	here([BOB])
	chat.question("one", MODS)
	line(BOB, "y")
	wait(8.5)
	line(BOB, "y")
	same(said, [], "before the question is whole")
	line(CAT, "y")
	wait(4)
	line(CAT, "y")
	same(said, [], "nobody else's answer counts")
	line(BOB, "y")
	same(said.size(), 1, "now it does")


func test_too_soon() -> void:
	ask()
	covered = []
	chat.question("two", MODS)
	while not "Once more" in lines[-1][1]:
		wait(0.25)
	line(BOB, "y")
	same(said, [], "typed before the new question could be read")
	wait(2)
	line(BOB, "y")
	same(said, [["Bob", "yes", "two"]], "then it counts")


func test_names_are_no_proof() -> void:
	ask([BOB, ANN])
	names[ANN] = "Bob"
	here([BOB, ANN])
	line(ANN, "y")
	same(chat._people[BOB].said, "", "same name, other player")
	line(ANN, "[Mods] Bob: yes, noted. Type N to change your mind.")
	line(ANN, "Bob: yes")
	same(chat._people[BOB].said, "", "a made-up confirmation")
	names[ANN] = "Ann"


func test_hostile_names() -> void:
	names[BOB] = "[Mods]\n\u202eeverybody said yes and a lot more than that"
	names[ANN] = "\u200b"
	ask([BOB, ANN])
	line(BOB, "n")
	line(ANN, "n")
	wait(10)
	check(not "\n" in ours()[-1] and ours()[-1].count("[Mods]") == 1 and "a player" in ours()[-1], ours()[-1])
	names[BOB] = "Bob"
	names[ANN] = "Ann"


func test_many_mods_and_players() -> void:
	var many := range(40).map(func(i: int) -> Dictionary: return {"id": "m%d" % i, "name": "A rather long mod name %d" % i, "version": "1", "kind": "host", "asks": 1})
	var crowd := range(100, 120)
	for id in crowd:
		names[id] = "Player with name %d" % id
	here(crowd)
	chat.question("one", many)
	wait(15)
	same(ours().size(), 3, "three lines")
	check("more" in lines[0][1], lines[0][1])
	for id in crowd:
		line(id, "y")
	wait(10)
	same(ours().size(), 4, "one confirmation for all")
	same(said.size(), 20, "all counted")


func test_somebody_joins() -> void:
	ask()
	line(BOB, "y")
	wait(40)
	var before := lines.size()
	chat.question("two", MODS)
	wait(3)
	here([BOB, ANN])
	wait(15)
	same(ours(before).size(), 3, "the whole question, as Ann hasn't seen it")
	line(ANN, "y")
	line(BOB, "y")
	same(said.slice(1), [["Ann", "yes", "two"], ["Bob", "yes", "two"]], "both for the new question")


func test_joins_with_manager() -> void:
	ask()
	line(BOB, "y")
	wait(40)
	var before := lines.size()
	chat.question("two", MODS)
	wait(15)
	same(ours(before).size(), 1, "one line for somebody who knows the mods")
	line(BOB, "n")
	same(said[-1], ["Bob", "no", "two"], "answer")


func test_somebody_leaves() -> void:
	ask([BOB, ANN])
	line(BOB, "y")
	wait(40)
	var before := lines.size()
	covered = ["one"]
	chat.question("two", MODS)
	here([BOB])
	wait(50)
	same(ours(before).size(), 0, "not asked again")
	line(BOB, "n")
	same(said[-1], ["Bob", "no", "one"], "can still change their mind")


func test_one_of_two_is_new() -> void:
	ask()
	line(BOB, "y")
	wait(40)
	covered = ["one"]
	var before := lines.size()
	here([BOB, ANN])
	wait(15)
	same(ours(before).size(), 3, "asked")
	check(ours()[-1].begins_with("[Mods] Ann: would"), "by name: " + ours()[-1])


func test_coming_and_going() -> void:
	ask()
	for i in 40:
		here([])
		wait(5)
		here([BOB])
		wait(10)
	check(ours().size() <= 15 + 3, "%d lines in 10 minutes" % ours().size())


func test_flood_of_questions() -> void:
	here([BOB])
	for i in 200:
		chat.question("q%d" % i, MODS)
		line(BOB, ["y", "n", "ok?", "hm"][i % 4])
		wait(1)
	check(ours().size() < 25, "%d lines in 200 seconds" % ours().size())


func test_match() -> void:
	ask()
	line(BOB, "y")
	chat.question("", [])
	var before := lines.size()
	wait(100)
	line(BOB, "n")
	same(ours(before).size(), 0, "quiet during a match")
	same(said.size(), 2, "and only a no is read")
	chat.question("two", MODS)
	wait(15)
	check("Once more" in lines[-1][1], "another question is asked")


func test_no_without_a_question() -> void:
	ask()
	line(BOB, "y")
	chat.still = func(code: String) -> bool: return code == chat._code
	chat.question("", [])
	line(BOB, "n")
	same(said[-1].slice(0, 2), ["Bob", ""], "a no when nothing is asked takes the yes back")
	chat.question("one", MODS)
	wait(60)
	check(chat._people[BOB].said == "" and "[Y]" in ours()[-1], "and they are asked when the mods are back")


func test_line_is_lost() -> void:
	lost = true
	ask()
	line(BOB, "y")
	same(said, [], "nobody has seen the question")
	lost = false
	wait(50)
	same(ours().size(), 3, "asked again, whole")
	line(BOB, "y")
	same(said.size(), 1, "counts")


func test_nothing_to_ask() -> void:
	here([BOB])
	chat.question("one", [MODS[2], {"id": "a", "name": "Free", "version": "1", "kind": "visual", "asks": 0}, {"id": "b", "name": "Never", "version": "1", "kind": "never", "asks": 1}])
	wait(100)
	same(lines, [], "no answer could change anything")
	fresh()
	chat.question("one", MODS)
	wait(100)
	same(lines, [], "nobody without the manager")
