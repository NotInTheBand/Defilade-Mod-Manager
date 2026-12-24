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
var slow := 0.0                      # seconds until Steam brings a line back
var covered := []                    # older questions whose answers still count
var names := {OWNER: "Owner", BOB: "Bob", ANN: "Ann", CAT: "Cat"}
var bad := 0
var count := 0
var show := false


func _init() -> void:
	show = "show" in OS.get_cmdline_user_args()
	fresh()
	if chat == null:
		return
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
		print("FAILED  the script doesn't compile")
		quit(1)
		return
	chat = script.new()
	now = 1000.0
	lines = []
	said = []
	lost = false
	slow = 0.0
	_back = []
	covered = []
	chat.tick(now)
	chat.still = func(code: String) -> bool: return code == chat._code or code in covered
	chat.answered.connect(func(id: int, what: String, code: String) -> void: said.append([names[id], what, code]))
	# Steam gives our own line back a little later, not inside of the call.
	chat.say.connect(func(text: String) -> void:
		check(text.length() <= 120, "too long: " + text)
		check(text.begins_with("[Mods] "), "no tag: " + text)
		if not lost:
			_back.append([now + slow, text]))

var _back := []

func wait(seconds: float) -> void:
	var until := now + seconds
	while now < until:
		now += 0.25
		chat.tick(now)
		var due := _back.filter(func(b: Array) -> bool: return b[0] <= now)
		_back = _back.filter(func(b: Array) -> bool: return b[0] > now)
		for b in due:
			line(OWNER, b[1])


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
			"i consent", "yes to the mods", "fine with me", "that's fine with me", "yes yes", "👍", "👍🏽", "ja", "Oui", "sí", "да", "tak", "sim", "はい", "是", "네", "ye​s"]:
		same(chat.read(t).says, "yes", t)
	for t in ["n", "N", "[n]", "no", "NOOOO", "nope", "nah", "no thanks", "no mods", "no no", "not ok", "i dont agree", "I don't consent", "I do not agree", "👎", "nein", "non", "нет",
			"nie", "não", "いいえ", "不", "아니요", "no, thank you"]:
		same(chat.read(t).says, "no", t)
	for t in ["", "   ", "hi", "hello all", "not sure", "...", "yesterday", "now", "nothing", "none of my friends say yes to that ever",
			"x".repeat(200), "yes ".repeat(60), "please", "the mods", "123", "\u202e\u202d"]:
		same(chat.read(t).says, "", t)
	for t in ["yes?", "ok?", "y or n?", "yes no", "Y/N", "[Y] [N]", "no?", "yes but no tanks", "ok lets go", "no tanks please", "yeah no", "ok then not", "dont mind, ok", "ok but why"]:
		check(chat.read(t).says in ["yes?", "no?"], "%s: %s" % [t, chat.read(t).says])
	for t in ["mods?", "what mods?", "which mods", "I would say yes if I knew what these mods are doing", "what happens if i say no", "welche mods?", "что за моды?", "what do the mods do"]:
		same(chat.read(t).says, "help", t)
	for t in ["what is this?", "what", "huh?", "?", "who are you", "что?", "why", "was ist das", "was ist das?", "c'est quoi", "что это?"]:
		same(chat.read(t).says, "what", t)
	for t in ["no problem", "no worries", "sounds good", "go ahead", "of course", "+", "yse", "tes", "t", "н", "ㅛ", "good", "I don't mind", "rather not", "not really", "please dont", "大丈夫", "у"]:
		same(chat.read(t).says, "perhaps", t)
	for t in ["Yes I would like to consent to the mods", "id like to agree", "ｙ", "ＹＥＳ", "I do consent", "我同意", "동의합니다", "ㅇㅇ", "согласен", "d'accord", "yes to all of the mods", "mods ok", "yes i want mods"]:
		same(chat.read(t).says, "yes", t)
	for t in ["oops meant n", "changed my mind, no", "nvm no", "we dont want mods", "no we dont want them", "i already said no", "no way", "nty", "i dont want mods", "mods off", "turn off the mods please", "without mods", "vanilla please", "sorry no", "actually no", "ｎ", "ㄴㄴ", "nein danke", "не согласен", "nie zgadzam się", "no, i dont want these mods",
			"I would not like to consent", "nop", "нет, спасибо", "keine mods", "wait no", "kein mod bitte"]:
		same(chat.read(t).says, "no", t)
	for t in ["mods on", "turn the mods on", "yeah you can use the mods in this game", "i agree with bob that we need tanks", "dont turn off the mods", "oh no", "can i agree", "mods sound good", "yes but turn off snow"]:
		check(chat.read(t).says in ["yes?", "no?", ""], "%s: %s" % [t, chat.read(t)])
	for t in ["i was afk", "who is host", "gg", "what map", "good luck have fun", "lets go", "need more tanks", "im off", "3", "ready", "do you know if they have tanks"]:
		same(chat.read(t).says, "", t)
	# What people really type, and what it may look like.
	var real := {
		"yes": ["yes sir", "hell yes", "lol ok", "yes :D", "ok xD", "yes 😂", "👍👍", "okay cool", "ja gerne", "sí claro", "да, согласен", "да конечно", "tak jasne", "네 좋아요", "im fine with it", "it's ok with me", "ok thanks"],
		"no": ["hell no", "lol no", "no :(", "no ty", "i hate mods", "mods suck", "no quiero", "je ne veux pas", "ich will keine mods", "не хочу", "без модов", "nie chcę", "não quero", "不想", "不要mod", "結構です", "not agree"],
		"yes?": ["im ok", "i'm fine", "it's ok", "thats fine", "yes if they work", "yes to snow", "ok brb", "yes i am ready", "sure, i guess", "type y"],
		"no?": ["no it's fine", "no thats ok", "can we play without mods", "yes and no", "Y / N", "y for snow, n for tanks", "nah im good", "sure why not", "no mods?"],
		"perhaps": ["maybe", "i guess so", "y not", "if you want", "行吧", "いいです", "bien sûr"],
		"help": ["i dont have mods", "i have no mods installed", "do i need mods", "where do i get the mods", "do i have to install something", "没有mod"],
		"what": ["is this a virus", "are you a bot?", "bot?", "is it safe?"],
		"": ["brb", "1 sec", "😂", "thanks", "i need more tanks", "have fun", "got it", "i have no idea", "where is bob", "stop", "kick him"],
	}
	for says in real:
		for t in real[says]:
			same(chat.read(t).says, says, t)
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
	wait(4)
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


func test_a_name_is_never_cut() -> void:
	names[BOB] = "Sixteen Letters!"
	for state in ["yes", "no", "wait", "none"]:
		for word in ["y", "n", "help", "ok lets go"]:
			fresh()
			names[BOB] = "Sixteen Letters!"
			ask()
			chat.outcome(state)
			var from := lines.size()
			line(BOB, word)
			wait(10)
			check(not ours(from).is_empty() and "[Mods] Sixteen Letters!: " in "\n".join(ours(from)), "%s, %s: %s" % [state, word, ours(from)])
	names[BOB] = "Bob"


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
	wait(1)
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
	check(ours().any(func(l: String) -> bool: return l.begins_with("[Mods] Once more")), "another question is asked")


func test_no_without_a_question() -> void:
	ask()
	line(BOB, "y")
	chat.still = func(code: String) -> bool: return code == chat._code
	chat.question("", [])
	line(BOB, "n")
	same(said[-1].slice(0, 2), ["Bob", ""], "a no when nothing is asked takes the yes back")
	chat.question("one", MODS)
	wait(2)
	same(chat._people[BOB].said, "no", "and it is a no once the mods are back")


func test_yes_as_the_match_began() -> void:
	ask()
	wait(130)
	var before := ours().size()
	chat.question("", [])
	chat.missed(BOB, "gg")
	chat.question("one", MODS)
	wait(200)
	same(ours().size(), before, "one reminder is enough")
	chat.question("", [])
	chat.missed(BOB, "y")
	chat.question("one", MODS)
	wait(200)
	same(ours().size(), before + 1, "but somebody who thinks that they have answered gets another")
	same(said, [], "and it doesn't count")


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


# Somebody comes in, so for a few seconds there is no question. Then they go again and it is the same one.
func test_answer_while_the_question_is_away() -> void:
	ask()
	chat.question("", [])
	line(BOB, "yes")
	same(said, [], "not while nothing is asked")
	wait(3)
	chat.question("one", MODS)
	wait(1)
	same(said, [["Bob", "yes", "one"]], "counts, it was meant for this question")


func test_no_before_the_next_question() -> void:
	ask()
	line(BOB, "yes")
	wait(40)
	chat.question("two", MODS)
	line(BOB, "no")
	wait(15)
	same(said[-1], ["Bob", "no", "two"], "a no is never lost")
	check("no, noted" in lines[-1][1], "and is confirmed: " + lines[-1][1])


func test_typed_before_the_last_line() -> void:
	here([BOB])
	chat.question("one", MODS)
	while lines.is_empty():
		wait(0.25)
	line(BOB, "y")
	wait(12)
	same(said, [], "half a question isn't one")
	check(ours()[-1].begins_with("[Mods] Bob: is that about the mods?"), "but they hear that it didn't count: " + ours()[-1])
	line(BOB, "y")
	same(said.size(), 1, "then it does")


func test_too_fast_hears_why() -> void:
	ask([])
	here([BOB])
	while ours().size() < 3:
		wait(0.25)
	line(BOB, "y")
	wait(5)
	check("just [Y] or [N]" in ours()[-1], ours()[-1])


func test_twice_unclear() -> void:
	ask()
	line(BOB, "ok lets go")
	wait(5)
	line(BOB, "yes lets do that")
	wait(20)
	same(ours().size(), 5, "asked back twice, not at once")


func test_writes_in_two_lines() -> void:
	ask()
	line(BOB, "yes lets go")
	wait(0.5)
	line(BOB, "y")
	wait(10)
	check("yes, noted" in ours()[-1] and ours().size() == 4, "no question back to somebody who already said it clearly")


func test_asks_what_it_is() -> void:
	ask()
	line(BOB, "what mods?")
	wait(5)
	same(ours().size(), 5, "explained")
	check("Tough Tanks" in ours()[3] and ours()[4].begins_with("[Mods] Bob: [Y]"), "%s" % [ours().slice(3)])
	for i in 20:
		line(BOB, "what mods?")
		wait(3)
	check(ours().size() <= 8, "not forever: %d" % ours().size())
	line(BOB, "Y")
	same(said.size(), 1, "answer")


func test_other_talk_brings_nothing() -> void:
	ask([BOB, ANN])
	for t in ["hey all", "i was afk", "who is host", "need more tanks", "which map?", "what map?", "gg", "3", "ready", "lets go", "my mic is off"]:
		line(BOB, t)
		wait(0.5)
	same(ours().size(), 3, "quiet: %s" % [ours().slice(3)])


func test_question_out_of_sight() -> void:
	ask()
	for i in 8:
		line(CAT, "the plan, part %d" % i)
		wait(1)
	wait(15)
	check(ours().size() == 4 and "Tough Tanks" in ours()[3], "said again once it has gone from the page: " + ours()[-1])


func test_other_languages() -> void:
	for t in [["что это за моды?", "Вы"], ["да поехали", "Вы"], ["ja klar los gehts", "Dürfen"], ["ja aber was ist das", "Dürfen"], ["oui mais pourquoi", "Acceptes"], ["これは何", "この"], ["什么模组", "同意"], ["네 근데", "이 모드"], ["sí pero", "Aceptas"],
			["não sei, sim?", "Aceita"], ["tak ale czemu", "Zgadzasz"], ["evet ama", "Bu mod"], ["sì ma quali", "Accetti"], ["так але і", "Ви"]]:
		fresh()
		ask()
		line(BOB, t[0])
		wait(6)
		check(t[1] in ours()[-1] and "Tough Tanks" in ours()[-1] and "[Y]" in ours()[-1] and "[N]" in ours()[-1], "%s: %s" % [t[0], ours()[-1]])


func test_slow_connection() -> void:
	slow = 11.0
	here([BOB])
	chat.question("one", MODS)
	wait(60)
	same(ours().size(), 3, "each line once, however late")
	line(BOB, "y")
	same(said.size(), 1, "counts")


func test_confirmation_is_lost() -> void:
	ask()
	lost = true
	line(BOB, "y")
	wait(4)
	lost = false
	wait(30)
	same(ours().size(), 4, "said once more")
	lost = true
	line(BOB, "n")
	wait(300)
	lost = false
	wait(100)
	same(ours().size(), 4, "but not forever")


func test_many_answer_one_by_one() -> void:
	var crowd := range(100, 107)
	for id in crowd:
		names[id] = "P%d" % id
	ask(crowd)
	for id in crowd:
		line(id, "yes")
		wait(1)
	wait(10)
	check(ours().size() <= 6, "confirmed together: %d lines" % ours().size())


func test_how_it_ended() -> void:
	ask([BOB, ANN])
	chat.outcome("wait")
	line(BOB, "y")
	wait(5)
	check("Others still have to answer" in ours()[-1], ours()[-1])
	line(ANN, "y")
	wait(5)
	chat.outcome("yes")
	wait(20)
	check(" agreed, so " in ours()[-1], ours()[-1])
	var so_far := ours().size()
	wait(100)
	same(ours().size(), so_far, "once")
	chat.outcome("no")
	wait(20)
	check("stay off" in ours()[-1] and ours().size() == so_far + 1, "somebody with the manager took it back: " + ours()[-1])
	chat.outcome("yes")
	wait(20)
	line(BOB, "n")
	chat.outcome("no")
	so_far = ours().size()
	wait(40)
	same(ours().size(), so_far + 1, "their own no is only confirmed")


func test_all_agreed_at_once() -> void:
	ask()
	line(BOB, "y")
	chat.outcome("yes")
	wait(60)
	same(ours().size(), 4, "one line says both")
	check(" agreed, so " in ours()[-1], ours()[-1])


func test_page_without_a_chat() -> void:
	chat.hidden = true
	ask()
	wait(100)
	same(ours().size(), 0, "nothing for nobody")
	chat.hidden = false
	wait(10)
	same(ours().size(), 3, "asked once it can be read")


# A long evening with impatient people. Whatever happens, a yes has to be one and a no never gets lost.
func test_long_evening() -> void:
	seed(7)
	var talk := ["y", "Y", "yes", "ok", "n", "no", "nah", "yse", "what mods?", "?", "lets go", "ok lets go", "gg", "да", "ок го", "mods off", "sure", "why", "[Y] or [N]", "+", "yes?", "no?", "hey"]
	var last := {}
	for round in 60:
		fresh()
		slow = [0.0, 0.0, 0.5, 9.0][randi() % 4]
		var code := 0
		var in_it := [BOB]
		last.clear()
		here(in_it)
		chat.question("q0", MODS)
		for i in 400:
			match randi() % 40:
				0:
					in_it = [[BOB], [ANN], [BOB, ANN], []][randi() % 4]
					code += 1
					chat.question("", [])
					here(in_it)
				1:
					chat.question("q%d" % code, MODS)
				2, 3, 4, 5, 6, 7:
					var id: int = [BOB, ANN, CAT][randi() % 3]
					var text: String = talk[randi() % talk.size()]
					if id in in_it or id == CAT:
						var before := said.size()
						var asked: bool = chat._people.has(id) and chat._code != "" and chat._asked(chat._people[id])
						var other: bool = asked and chat._others_ask(id)
						line(id, text)
						var means: String = chat.read(text).says
						for s in said.slice(before):
							check(s[0] == names[id] and (s[1] == means or (s[1] == "" and means == "no" and not asked)), "%s wrote '%s' and it counted as %s" % [names[id], text, s])
						if asked and means == "no":
							check(chat._people[id].said == "no", "a no was lost: " + text)
						if asked and not other and means == "yes" and text in ["y", "Y"] and chat._now - chat._people[id].asked_at > 1.0:
							check(chat._people[id].said == "yes", "a clear yes was lost: " + text)
			wait([0.25, 0.5, 2.0][randi() % 3])
			if chat._code == "" and randi() % 8 == 0:
				chat.question("q%d" % code, MODS)
		check(ours().size() < 130, "too much is written: %d lines in %d seconds" % [ours().size(), int(now - 1000)])


func test_asks_before_the_last_line() -> void:
	here([BOB])
	chat.question("one", MODS)
	while lines.is_empty():
		wait(0.25)
	line(BOB, "what mods?")
	wait(8)
	check(ours()[-1].begins_with("[Mods] Bob: [Y]"), "explained: " + ours()[-1])


func test_only_one_of_the_mods() -> void:
	for t in ["only snow", "yes but no tanks", "yes to snow", "not the tanks", "y for snow, n for tanks"]:
		fresh()
		ask()
		line(BOB, t)
		same(said, [], t)
		wait(5)
		check("one answer for all" in ours()[-1], "%s: %s" % [t, ours()[-1]])
	fresh()
	ask()
	line(BOB, "need more tanks")
	wait(5)
	same(ours().size(), 3, "tanks alone are just tanks")


# A host who sees everything is more than the name tells, so it has to be said before anybody can agree to it.
func test_a_mode_is_explained() -> void:
	var eye := {"id": "scenario_box/gods_eye", "name": "Gods Eye View (The Scenario Box)", "version": "1", "kind": "host", "asks": 1}
	var told := func(from: int) -> int: return ours(from).filter(func(l: String) -> bool: return "sees the whole map" in l).size()
	here([BOB])
	chat.question("one", [eye])
	wait(20)
	check("Mods: Gods Eye View." in ours()[0], "its own name: " + ours()[0])
	same(told.call(0), 1, "said with the first question")
	check("[Y] or [N]" in ours()[-1], "the question comes last: " + ours()[-1])
	var before := lines.size()
	line(BOB, "what is gods eye view?")
	wait(12)
	same(told.call(before), 1, "said to somebody who asks")
	fresh()
	ask()
	line(BOB, "y")
	wait(40)
	before = lines.size()
	chat.question("two", MODS + [eye])
	wait(20)
	same(told.call(before), 1, "said when it's new beside mods they know")
	check("Gods Eye View" in ours()[-1] and "[Y] or [N]" in ours()[-1], "and the question names it: " + ours()[-1])
	check(ours(before).all(func(l: String) -> bool: return l.length() <= 120), "every line fits")


func test_mods_change() -> void:
	ask()
	line(BOB, "y")
	wait(40)
	var more := MODS.slice(0, 2) + range(8).map(func(i: int) -> Dictionary: return {"id": "m%d" % i, "name": "Another mod %d" % i, "version": "1", "kind": "visual", "asks": 1})
	var before := lines.size()
	chat.question("two", more)
	wait(20)
	same(ours(before).size(), 1, "one line for somebody who knows what it's about")
	check("Another mod 0" in ours()[-1] and "more" in ours()[-1] and not "Tough" in ours()[-1], "the new ones first: " + ours()[-1])


func test_host_turns_on_one_after_the_other() -> void:
	ask()
	wait(40)
	var before := lines.size()
	for i in 5:
		chat.question("t%d" % i, MODS.slice(0, 2) + range(i + 1).map(func(n: int) -> Dictionary: return {"id": "m%d" % n, "name": "Mod %d" % n, "version": "1", "kind": "visual", "asks": 1}))
		wait(5)
	wait(20)
	same(ours(before).filter(func(l: String) -> bool: return "changed" in l).size(), 1, "one question for all of it: %s" % [ours(before)])


func test_a_visual_mod_was_agreed_and_now_one_for_the_battle() -> void:
	here([BOB])
	chat.question("one", [MODS[1]])
	wait(15)
	line(BOB, "y")
	wait(40)
	var before := lines.size()
	chat.question("two", MODS)
	wait(20)
	check(ours(before).any(func(l: String) -> bool: return "change this battle" in l), "that is said: %s" % [ours(before)])


func test_all_mods_can_be_read() -> void:
	var many := range(14).map(func(i: int) -> Dictionary: return {"id": "m%d" % i, "name": "A long mod name %d" % i, "version": "1", "kind": "visual", "asks": 1})
	here([BOB])
	chat.question("one", many)
	wait(15)
	check("Type MODS" in ours()[0], ours()[0])
	line(BOB, "MODS")
	wait(12)
	for m in many:
		check(ours().slice(3).any(func(l: String) -> bool: return (m.name + ",") in l or l.ends_with(m.name)), "listed: " + m.name)
	check("[Y]" in ours()[-1], "and then what to type: " + ours()[-1])


func test_changes_their_mind_in_a_sentence() -> void:
	for t in ["changed my mind, no", "oops i meant no", "i said no", "we dont want mods"]:
		fresh()
		ask()
		line(BOB, "y")
		wait(5)
		line(BOB, t)
		same(said[-1][1], "no", t)
	fresh()
	ask()
	line(BOB, "y")
	wait(5)
	for t in ["not sure about no", "so no", "tanks no", "eh no", "changed my mind"]:
		line(BOB, t)
		wait(15)
	check(ours().filter(func(l: String) -> bool: return "about the mods?" in l).size() > 3, "whoever said yes is asked back also the fourth time: %s" % [ours()])


func test_asks_how_to_answer() -> void:
	for t in ["what do i type", "how do i answer", "what do i press"]:
		fresh()
		ask()
		line(BOB, t)
		wait(12)
		check(ours()[-1].begins_with("[Mods] Bob: [Y]"), "%s: %s" % [t, ours()[-1]])


func test_has_had_enough_of_us() -> void:
	ask()
	var before := lines.size()
	line(BOB, "Stop spamming!")
	wait(100)
	check(not ours(before).any(func(l: String) -> bool: return "Bob" in l), "no reminder: %s" % [ours(before)])
	line(BOB, "y")
	same(said.map(func(s: Array) -> String: return s[1]), ["yes"], "but can still answer")


func test_y_for_another_question() -> void:
	for t in ["everyone ready?", "ready? y/n", "3v3 ok?", "准备好了吗？"]:
		fresh()
		ask([BOB, ANN])
		line(ANN, t)
		wait(2)
		line(BOB, "y")
		same(said, [], "%s - y" % t)
		wait(5)
		check("about the mods?" in ours()[-1], "asked back: " + ours()[-1])
		line(BOB, "y")
		same(said.size(), 1, "and then it counts")
	for t in ["what mods?", "why?"]:
		fresh()
		ask([BOB, ANN])
		line(ANN, t)
		line(BOB, "y")
		same(said.size(), 1, "%s - that was about ours" % t)
	fresh()
	ask([BOB, ANN])
	line(ANN, "everyone ready?")
	line(BOB, "y to the mods")
	same(said.size(), 1, "clear anyway")
	fresh()
	ask([BOB, ANN])
	line(ANN, "map?")
	wait(35)
	line(BOB, "y")
	same(said.size(), 1, "long ago")


func test_words_of_two_languages() -> void:
	for t in ["takk", "tak", "igen", "Ano", "так"]:
		fresh()
		ask()
		line(BOB, t)
		same(said, [], t)
		wait(5)
		check("[Y]" in ours()[-1], "%s: asked back" % t)
		line(BOB, t)
		same(said.map(func(s: Array) -> String: return s[1]), ["yes"], t + " after that")
	fresh()
	ask()
	line(BOB, "nie rozumiem")
	wait(8)
	check("Zgadzasz" in ours()[-1], "in their language: " + ours()[-1])
	line(BOB, "tak")
	same(said.size(), 1, "somebody Polish")
	var polite := {"ja takk": "yes", "nej tak": "no", "nee bedankt": "no", "ei kiitos": "no", "ja graag": "yes", "sim por favor": "yes", "hayır teşekkürler": "no", "да пожалуйста": "yes"}
	for t in polite:
		same(chat.read(t).says, polite[t], t)


func test_laughter_is_no_yes() -> void:
	for t in ["kkkk", "kkkkkkk", "jajaja", "jaja", "ㅋㅋ", "ㅋ", "хахаха", "wwww", "rsrs"]:
		same(chat.read(t).says, "", t)
	for t in ["sim kkkk", "si jajaja", "kk", "jaaa", "네 ㅋㅋ", "да хаха"]:
		same(chat.read(t).says, "yes", t)


func test_does_not_understand() -> void:
	var hears := {"no entiendo": "¿Aceptas", "não entendi": "Aceita", "не понимаю": "Вы согласны", "听不懂": "同意使用", "no hablo ingles": "¿Aceptas", "I don't understand": "[Y]"}
	for t in hears:
		fresh()
		ask()
		line(BOB, t)
		same(said, [], t)
		wait(8)
		check(hears[t] in ours()[-1], "%s: %s" % [t, ours()[-1]])


func test_the_mod_they_did_not_want_is_gone() -> void:
	ask()
	line(BOB, "no")
	wait(10)
	var before := lines.size()
	covered = ["one"]
	chat.question("two", [MODS[1]])
	wait(20)
	same(ours(before).size(), 1, "one line: %s" % [ours(before)])
	check(ours()[-1].begins_with("[Mods] Bob: fewer mods now, only More Snow"), ours()[-1])
	said.clear()
	line(BOB, "y")
	same(said.size(), 1, "a yes to what is left")
	before = lines.size()
	wait(200)
	check(not ours(before).any(func(l: String) -> bool: return "fewer" in l), "said once: %s" % [ours(before)])


func test_careful_people() -> void:
	var real := {
		"no": ["turn them off", "leave them off", "keep them off", "disable the mods", "remove the mods", "turn them all off", "vanilla only", "i prefer vanilla", "no consent", "play normal"],
		"yes?": ["turn them on", "enable mods", "leave them on"],
		"no?": ["can you turn them off", "dont turn them on", "do not turn them off"],
		"what": ["will i get banned?", "can i get banned", "is it cheating", "is this vac safe", "will my game crash", "does it cost anything", "which ones", "what does it do", "how does this work", "consent to what"],
		"help": ["mod list", "show mods", "are the mods safe", "do the mods cheat"],
		"perhaps": ["idk", "maybe later", "lets try it", "depends"],
		"": ["turn off the lights", "what map is on", "i think bob is a cheater", "cheater", "my game will not crash again i hope so"],
	}
	for says in real:
		for t in real[says]:
			same(chat.read(t).says, says, t)
	for t in ["what does tough tanks do", "is More Snow heavy?", "will i get banned?"]:
		fresh()
		ask()
		line(BOB, t)
		wait(8)
		check(ours()[-1].begins_with("[Mods] Bob: [Y]"), "%s: %s" % [t, ours()[-1]])


func test_yes_about_something_else() -> void:
	for t in ["y do you do that", "you sure", "you ok", "i am fine", "all ok", "sure is", "yes thats me", "yes i have it", "yes my man", "yes it is", "y is that", "y me", "give me y"]:
		check(chat.read(t).says == "yes?", "%s: %s" % [t, chat.read(t).says])
	for t in ["yes i do", "yes i would", "yes to all", "yes thank you", "i will allow it", "im fine with that", "yes for me", "yes i want", "yes you can use the mods", "i agree to that", "sure by me"]:
		check(chat.read(t).says == "yes", "%s: %s" % [t, chat.read(t).says])


func test_says_hello_and_asks() -> void:
	for t in ["hi, what is this", "hey what's this?", "wait what", "um what is this"]:
		fresh()
		ask([BOB, ANN])
		line(OWNER, "hey bob")
		line(BOB, t)
		wait(8)
		check(ours()[-1].begins_with("[Mods] Bob: [Y]"), "%s: %s" % [t, ours()[-1]])
	fresh()
	ask([BOB, ANN])
	line(ANN, "seen the new tank?")
	line(BOB, "what")
	wait(8)
	same(ours().size(), 3, "that was for Ann")


func test_back_to_english() -> void:
	ask()
	line(BOB, "qué?")
	wait(25)
	check("¿Aceptas" in ours()[-1], ours()[-1])
	line(BOB, "just kidding, what is this")
	line(BOB, "what mods?")
	wait(10)
	check(ours()[-1].begins_with("[Mods] Bob: [Y] they"), ours()[-1])


func test_many_mods_in_another_language() -> void:
	here([BOB])
	chat.question("one", range(9).map(func(i: int) -> Dictionary: return {"id": "m%d" % i, "name": "Extremely long name of mod %d" % i, "version": "1", "kind": "host", "asks": 1}))
	wait(15)
	line(BOB, "ist das ein Virus?")
	wait(15)
	check("Dürfen" in ours()[-1] and "(+" in ours()[-1] and not "more" in ours()[-1], ours()[-1])


func test_a_no_in_other_words() -> void:
	for t in ["my answer is no", "i vote no", "hard no", "no from me", "its a no from me", "id say no", "im gonna say no", "ill go with no", "no chance", "count me out", "not a chance", "still no"]:
		same(chat.read(t).says, "no", t)
	for t in ["bob says no", "dont say no", "i dont want to say no", "did bob say no?", "why say no", "no, go left"]:
		check(chat.read(t).says != "no", "%s: %s" % [t, chat.read(t).says])
	for t in ["i vote yes", "my answer is yes", "yes from me"]:
		same(chat.read(t).says, "yes?", t)


func test_a_slip_makes_no_yes() -> void:
	var letters := "abcdefghijklmnopqrstuvwxyz "
	for t in ["no", "nope", "nah", "no mods", "i dont agree", "i cant agree", "turn them off", "disagree"]:
		var slips := {}
		for i in t.length():
			slips[t.erase(i)] = true
			for c in letters:
				slips[t.insert(i, c)] = true
				slips[t.left(i) + c + t.substr(i + 1)] = true
		for s in slips:
			var line: Dictionary = chat.read(s)
			if line.says == "yes" and line.two_ways == "" and not s in ["yah", "i want agree"]:    # what people do write for yes
				check(false, "'%s' for '%s' is a yes" % [s, t])
	count += 1


func test_other_keyboards() -> void:
	for t in ["nyet", "nahi", "không", "không đồng ý", "ไม่", "bu yao", "gak mau", "ne nado", "net spasibo", "nu vreau", "нельзя", "iie"]:
		same(chat.read(t).says, "no", t)
	for t in ["net", "davai", "hao de", "keyi", "đồng ý", "ได้", "boleh", "nai", "la", "natuurlijk", "sige", "мне пофиг", "я за", "hai"]:
		same(chat.read(t).says, "perhaps", t)
	for t in ["soglasen", "haan"]:
		same(chat.read(t).says, "yes", t)


func test_flips_all_the_time() -> void:
	ask()
	var before := lines.size()
	for i in 120:
		line(BOB, "n" if i % 2 == 0 else "yes i agree")
		wait(1)
	check(ours(before).size() < 14, "%d lines in two minutes" % ours(before).size())
	line(BOB, "n")
	wait(25)
	check("no, noted" in ours()[-1] and said[-1][1] == "no", "the last word is confirmed: " + ours()[-1])
	for i in 120:
		line(BOB, ["what mods?", "maybe", "only snow", "changed my mind", "y?"][i % 5])
		wait(1)
	check(ours(before).size() < 40, "%d lines after four minutes" % ours(before).size())


func test_did_that_count() -> void:
	ask()
	line(BOB, "y")
	wait(20)
	for t in ["y", "did that count?", "I already said yes!", "hello? i said yes"]:
		var before := lines.size()
		line(BOB, t)
		wait(8)
		check(ours(before).size() == 1 and "yes, noted" in ours(before)[0], "%s: %s" % [t, ours(before)])
		wait(20)
	var quiet := lines.size()
	for t in ["yeah lets play", "ok", "yes"]:
		line(BOB, t)
		wait(20)
	check(ours(quiet).is_empty(), "talk gets no answer: %s" % [ours(quiet)])
	same(said.size(), 1, "one answer")


func test_none_later_and_some() -> void:
	for t in ["none", "none of them", "neither"]:
		same(chat.read(t).says, "no", t)
	for t in ["later", "next match", "not yet", "not this match", "if everyone else does", "both", "only the second", "the first one", "not all of them", "who said no", "where do i get it", "cant type"]:
		fresh()
		ask()
		var before := lines.size()
		line(BOB, t)
		wait(20)
		check(ours(before).size() >= 1, t + " gets an answer")
		check(said.is_empty(), t + " is no answer: %s" % [said])
	fresh()
	ask()
	line(BOB, "stop the bot")
	var after := lines.size()
	wait(120)
	check(ours(after).is_empty(), "stop the bot: %s" % [ours(after)])


func test_taking_it_back() -> void:
	for t in ["revoke", "opt out", "i take back my yes", "count me out"]:
		same(chat.read(t).says, "no", t)
	for t in ["Undo", "I take it back", "sorry, wrong button", "misclick", "can i change my mind?", "how do i change my answer?", "changed my mind", "cancel"]:
		fresh()
		ask()
		line(BOB, "y")
		wait(20)
		var before := lines.size()
		line(BOB, t)
		wait(12)
		check(ours(before).size() == 1 and "Type N to change" in ours(before)[0], "%s: %s" % [t, ours(before)])
		same(said.size(), 1, t + " alone changes nothing")


func test_taking_it_back_elsewhere() -> void:
	for t in ["doch nicht", "Lieber nicht!", "mejor no", "finalement non", "лучше не надо", "melhor não", "raczej nie", "meglio di no", "mod istemiyorum", "やめておきます", "算了", "안할래요"]:
		same(chat.read(t).says, "no", t)
	for t in ["Kann ich das ändern?", "me equivoqué", "annuler", "я передумал", "errei", "anuluj", "ho sbagliato", "iptal", "キャンセル", "取消", "취소"]:
		fresh()
		ask()
		line(BOB, "y")
		wait(20)
		var before := lines.size()
		line(BOB, t)
		wait(12)
		check(ours(before).size() == 1 and "N" in ours(before)[0], "%s: %s" % [t, ours(before)])
		same(said.size(), 1, t + " alone changes nothing")
	for t in ["später", "más tarde", "plus tard", "позже", "depois", "później", "dopo", "sonra", "あとで", "下次", "나중에"]:
		fresh()
		ask()
		var before := lines.size()
		line(BOB, t)
		wait(20)
		check(ours(before).size() == 1 and said.is_empty(), "%s: %s" % [t, ours(before)])


func test_jo_for_no() -> void:
	for t in ["jo", "jo ok", "jo mods", "jo thanks", "jo im fine"]:
		fresh()
		ask()
		line(BOB, t)
		wait(8)
		check(said.is_empty() and "[Y]" in ours()[-1], "one key beside \"no\", so asked back: " + t)


func test_only_this_match() -> void:
	for t in ["only this match", "just this once", "yes for this match only", "ny", "yn", "yesn't", "yesno", "y for now"]:
		fresh()
		ask()
		line(BOB, t)
		wait(12)
		check(said.is_empty() and "[Y]" in ours()[-1] and ours()[-1].contains("Bob"), "%s: %s" % [t, ours()[-1]])


func test_faces_are_no_language() -> void:
	for t in ["¯\\_(ツ)_/¯", "щ(゚Д゚щ)", "(っ◕‿◕)っ", "( ͡° ͜ʖ ͡°)", "ಠ_ಠ"]:
		var r: Dictionary = chat.read(t)
		check(r.lang == "" and r.says == "", "%s: %s" % [t, r])
	for t in {"да": "ru", "はい": "ja", "モッド": "ja", "是": "zh", "네": "ko", "ок да": "ru"}:
		same(chat.read(t).lang, {"да": "ru", "はい": "ja", "モッド": "ja", "是": "zh", "네": "ko", "ок да": "ru"}[t], t)


func test_do_i_have_to() -> void:
	for t in ["do i have to?", "can i still play if i say no?", "so i don't need them?", "is it optional", "are they visual only?", "is this official?", "wtf"]:
		fresh()
		ask()
		var before := lines.size()
		line(BOB, t)
		wait(20)
		check(not ours(before).is_empty() and said.is_empty(), "%s: %s" % [t, ours(before)])


func test_said_to_others() -> void:
	for t in ["accept it guys", "accept it", "just say yes", "type y bob", "vote yes", "bob says yes", "we all agree", "off", "-1", "enable"]:
		fresh()
		ask()
		line(BOB, t)
		wait(12)
		check(said.is_empty() and "Bob" in ours()[-1] and "[Y]" in ours()[-1], "%s: %s" % [t, ours()[-1]])


func test_no_to_what_another_player_asked() -> void:
	here([BOB])
	line(BOB, "ok")
	same(said, [], "a yes to nothing")
	line(BOB, "no mods")
	same(said, [["Bob", "", ""]], "whatever they told somebody else before is taken back")
