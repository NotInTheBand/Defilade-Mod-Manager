extends RefCounted
# dmm-lobby-mods-not-for-release
#
# Asks players without the manager in the lobby's chat whether they consent to the mods, reads their answers
# and confirms them. It knows neither the game nor Steam: `asking.gd` passes people, questions and lines in, sends
# what `say` hands out, and calls `tick`. It runs on one PC of the lobby only, so the question comes once.
#
# A no always counts. A yes counts only if it is surely meant for the question, because "ok" and "yes" are
# also what people say to each other. Silence is never a yes. Answers belong to a player's Steam number,
# which Steam puts on every line, never to a name.

signal say(text: String)                           # one line for the lobby's chat, at most LONGEST letters
signal answered(id: int, said: String, code: String)      # "yes" or "no", and the question that was answered

const TAG := "[Mods]"
const LONGEST := 120                # the game cuts what is longer
const LINE_GAP := 1.2               # seconds between two of our lines
const ECHO := 8.0                   # Steam sends our own lines back. Without that, nobody has read them
const SETTLE := 8.0                 # after the question changed: whoever joined may turn out to have no manager
const SETTLE_PEOPLE := 2.0
const SETTLE_MOST := 30.0
const ROUND_GAP := 30.0
const MOST_ROUNDS := 5              # questions to one player within ROUNDS_IN seconds, however often they come back
const ROUNDS_IN := 600.0
const PATIENT := 120.0              # after that many questions: only those who stay, and only so often
const MOST_PAST := 50
const REMIND := 60.0
const TOO_SOON := 1.0               # nobody reads that fast, so it was meant for an older question
const CONFIRM_GAP := 5.0
const HINT_GAP := 20.0
const MOST_HINTS := 3
const NAME_LONGEST := 16
const MOD_LONGEST := 24
## In place of the usual line, for a part of a mod that lets its host do more than the name tells.
const ABOUT := {
	"scenario_box/gods_eye": [" With Gods Eye View the host sees the whole map and can add, move and remove units on every side.",
		" The host can also give them orders and call in fire."],
}

## Whether an answer to an older question still counts for the one there is now, for example because
## somebody has only left. `consent.gd` knows that.
var still := func(code: String) -> bool: return code == _code

# Repeated letters are taken out of both sides before comparing, so "yesss" is "yes".
const YES := "y,yes,yeah,yea,yep,yup,yess,yas,ye,yah,ya,aye,ok,okay,okey,k,sure,fine,agree,agreed,accept,accepted,consent,allow,absolutely,definitely,affirmative,👍,✅," \
	+ "ja,jo,oui,ouais,si,sí,sim,sì,tak,da,да,так,ano,áno,evet,igen,kyllä,joo,是,是的,好,好的,可以,同意,はい,うん,네,예,응"
const NO := "n,no,nope,nah,na,nay,never,disagree,decline,declined,refuse,refused,deny,reject,negative,👎,❌," \
	+ "nein,nö,non,não,nao,nie,nee,нет,не,ні,ne,hayır,hayir,nem,ei,nej,nei,不,不是,不要,不行,不同意,いいえ,いや,아니,아니요,아니오"
const NOT := "not,dont,cant,wont,cannot"
const FILLER := "please,pls,plz,thanks,thank,you,thx,ty,man,bro,mate,dude,sir,guys,to,the,mod,mods,modded,with,me,by,i,im,am,do,it,its,is,thats,that,for,of"
# These say that the question is meant, whatever else is being talked about.
const SURE := "y,agree,agreed,accept,accepted,consent,mod,mods,modded,同意"
# In front of a yes they make it a question, also without a question mark: "is it ok", "do i agree".
const ASKING := ["is", "do", "am"]
const NEITHER := ["not sure", "no sure", "no fine", "no problem", "no worries"]
const MARKS := ".,!()[]{}<>*\"“”„«»:;-_/\\~|+=…！。、，「」【】"

var _code := ""                     # the question there is now, "" for none
var _mods := []                     # names of the mods that a yes from these players could turn on
var _about := []                    # what ABOUT says about them
var _in_battle := false             # whether one of them can change the battle, or only its owner's picture
var _people := {}                   # Steam number -> what is known about somebody without the manager
var _rounds := {}                   # Steam number -> when they were asked
var _talk := {}                     # Steam number -> when they last said something that was no answer
var _count := 0                     # lines heard so far, to tell what came before what
var _now := 0.0
var _out := []                      # our lines that still have to go: {"text", "kind", "ids", "code"}
var _sent := {}                     # the one that Steam hasn't sent back yet
var _next := 0.0
var _last_round := -ROUND_GAP
var _question_at := 0.0
var _people_at := 0.0
var _waiting_since := -1.0

static var _words := {}


## The question there is now, or "" when there is none, as during a match.
## `mods`: [{"id", "name", "kind", "asks"}], each mod once.
func question(code: String, mods: Array) -> void:
	if code == _code:
		return
	_code = code
	_question_at = _now
	# What was half asked goes by the old question. Whoever isn't covered by it is asked anew.
	_out = _out.filter(func(o: Dictionary) -> bool: return code != "" and o.kind == "confirm")
	if code == "":
		_sent = {}
	# Without the mod on their own PC, they can only play along with these two kinds. And what runs online
	# anyway isn't up to them. If that can't be told, their yes counts for it, so they have to hear of it.
	var theirs := mods.filter(func(m: Dictionary) -> bool: return m.kind in ["visual", "host"] and int(m.asks) in [1, 2])
	_mods = theirs.map(func(m: Dictionary) -> String:
		# A part of a mod has the mod's name behind its own.
		var shown := str(m.name).get_slice(" (", 0) if "/" in str(m.id) else str(m.name)
		return clean(shown, MOD_LONGEST, str(m.id)))
	_about = []
	for m in theirs:
		_about.append_array(ABOUT.get(str(m.id), []))
	_in_battle = theirs.any(func(m: Dictionary) -> bool: return m.kind == "host")


## Everybody in the lobby who has to be asked in chat: [{"id", "name"}]. Whoever leaves is forgotten.
func people(list: Array) -> void:
	var here := {}
	for p in list:
		var id := int(p.id)
		here[id] = true
		var shown := clean(str(p.name), NAME_LONGEST, "a player")
		if _people.has(id):
			_people[id].name = shown
			continue
		_people_at = _now
		_people[id] = {"name": shown, "came": _now, "past": [], "code": "", "asked_at": 0.0, "saw": [], "said": "", "since": 0, "reminded": false,
			"confirm": false, "confirmed_at": -CONFIRM_GAP, "hint": false, "hints": 0, "hinted_at": -HINT_GAP}
	for id in _people.keys():
		if not here.has(id):
			_people.erase(id)


## Every line of the lobby's chat, also those of people with the manager and our own ones when Steam sends them
## back, with the number that Steam gives as its sender.
func heard(id: int, text: String) -> void:
	if _code == "":
		# The match is about to start, and nobody is asked any more. A no still counts.
		if _people.has(id) and _people[id].said == "yes" and _asked(_people[id]) and read(text).says == "no":
			_take(id, "no")
		return
	_count += 1
	if is_ours(text) and not _people.has(id):
		if not _sent.is_empty() and text == _sent.text:
			_arrived()
		return
	var line := read(text)
	if line.says != "yes" and line.says != "no":
		_talk[id] = _count
	if not _people.has(id) or not _asked(_people[id]):
		return
	var p: Dictionary = _people[id]
	match line.says:
		"no":
			_take(id, "no")
		"yes":
			if p.said == "yes" or _now - p.asked_at < TOO_SOON:
				return
			if line.sure or not _others_talked(id):
				_take(id, "yes")
			else:
				_hint(id)
		"no?":
			_hint(id)
		"yes?":
			if p.said == "":
				_hint(id)


func tick(now: float) -> void:
	_now = now
	if _code == "":
		return
	if not _sent.is_empty():
		if now - _sent.at < ECHO:
			return
		# It never arrived, so the question starts anew.
		_out = _out.filter(func(o: Dictionary) -> bool: return not o.kind in ["ask", "asked"])
		_sent = {}
	if now < _next:
		return
	if _out.is_empty():
		_plan()
	while not _out.is_empty():
		var o: Dictionary = _out.pop_front()
		o.ids = o.ids.filter(func(id: int) -> bool: return _people.has(id))
		if o.ids.is_empty():
			continue
		_next = now + LINE_GAP
		o.at = now
		_sent = o
		say.emit(o.text)
		return


# --- What to say next --------------------------------------------------------------------------------

# Whether what they were asked is still the question. If somebody left and came back, it can be an
# older one again that they have answered.
func _asked(p: Dictionary) -> bool:
	var now: bool = p.code != "" and still.call(p.code)
	if now and p.said != "":
		return true
	for n in range(p.past.size() - 1, -1, -1):
		if still.call(p.past[n].code):
			p.code = p.past[n].code
			p.said = p.past[n].said
			p.confirm = false
			return true
	return now


func _plan() -> void:
	for said in ["no", "yes"]:
		var ids := _those(func(p: Dictionary) -> bool: return p.confirm and p.said == said and _asked(p) and _now - p.confirmed_at >= CONFIRM_GAP)
		if not ids.is_empty():
			for id in ids:
				_people[id].confirm = false
				_people[id].confirmed_at = _now
			_put("confirm", ids, ": yes, noted, also if others join. Type N to change your mind." if said == "yes"
				else ": no, noted. These mods stay off, everybody can still play. Type Y to change your mind.")
			return
	var unclear := _those(func(p: Dictionary) -> bool: return p.hint)
	if not unclear.is_empty():
		for id in unclear:
			_people[id].hint = false
		_put("hint", unclear, ": is that about the mods? Please type just [Y] or [N].")
		return
	if _mods.is_empty():
		return
	var fresh := _those(func(p: Dictionary) -> bool: return not _asked(p)).filter(_may_ask)
	if fresh.is_empty():
		_waiting_since = -1.0
	else:
		if _waiting_since < 0.0:
			_waiting_since = _now
		var quiet := _now - _question_at >= SETTLE and _now - _people_at >= SETTLE_PEOPLE
		if _now - _last_round >= ROUND_GAP and (quiet or _now - _waiting_since >= SETTLE_MOST):
			_waiting_since = -1.0
			_ask(fresh)
			return
	var silent := _those(func(p: Dictionary) -> bool: return _asked(p) and p.said == "" and not p.reminded and _now - p.asked_at >= REMIND)
	if not silent.is_empty():
		for id in silent:
			_people[id].reminded = true
		_put("remind", silent, ": would you like to consent to the mods? Type [Y] or [N].")


func _may_ask(id: int) -> bool:
	_rounds[id] = _rounds.get(id, []).filter(func(at: float) -> bool: return _now - at < ROUNDS_IN)
	if _rounds[id].size() < MOST_ROUNDS:
		return true
	# Others come and go, and this one can't answer without being asked.
	return _now - _people[id].came >= PATIENT and _now - _rounds[id][-1] >= PATIENT


func _ask(ids: Array) -> void:
	_last_round = _now
	for id in ids:
		_rounds[id].append(_now)
	# Whoever has read about these mods already gets one line. The others see it too, but it's meant for all of them.
	var all := ids.size() == _people.size()
	if ids.all(func(id: int) -> bool: return _people[id].saw == _mods):
		var again := "nce more, because a mod changed or a match ended: do you consent to the mods? Type [Y] or [N]."
		if all:
			_put("asked", [], " O" + again, ids)
		else:
			_put("asked", ids, ": o" + again)
		return
	_put("ask", [], " This is a modded lobby. Mods: %s." % _list(_mods, LONGEST - TAG.length() - 33), ids)
	for line in _about:
		_put("ask", [], line, ids)
	_put("ask", [], " They can change this battle for everyone. Nothing is installed on your PC." if _in_battle
		else " They are meant to change only what their owners see. Nothing is installed on your PC.", ids)
	# With names only if somebody else in the chat isn't asked.
	if all:
		_put("asked", [], " Would you like to consent? Type [Y] or [N]. N or no answer: these mods stay off, you can still play.", ids)
	else:
		_put("asked", ids, ": would you like to consent? Type [Y] or [N]. N or no answer: they stay off, you can still play.")


# `named`: whose names stand in front. `ids`: whom it is for, if those are others.
func _put(kind: String, named: Array, rest: String, ids := named) -> void:
	var text := TAG
	if not named.is_empty():
		text += " " + _list(named.map(func(id: int) -> String: return _people[id].name), LONGEST - TAG.length() - 1 - rest.length())
	_out.append({"kind": kind, "ids": ids, "text": text + rest, "code": _code, "mods": _mods})


# As many as fit, then how many more there are. Always something, however little room there is.
static func _list(names: Array, room: int) -> String:
	for n in range(names.size(), 0, -1):
		var left := names.size() - n
		var text := ", ".join(PackedStringArray(names.slice(0, n))) + (" and %d more" % left if left > 0 else "")
		if text.length() <= room:
			return text
	return ("%d players" % names.size() if names.size() > 1 else str(names[0])).left(room)


# --- Answers ----------------------------------------------------------------------------------------

# Our line is in the chat, so from here on it can be answered.
func _arrived() -> void:
	for id in _sent.ids:
		if not _people.has(id):
			continue
		var p: Dictionary = _people[id]
		if _sent.kind == "asked":
			p.merge({"code": _sent.code, "asked_at": _now, "saw": _sent.mods, "said": "", "reminded": false, "confirm": false, "hint": false, "hints": 0}, true)
		if _sent.kind != "ask":
			p.since = _count
	_sent = {}


func _others_talked(id: int) -> bool:
	for other in _talk:
		if other != id and _talk[other] > _people[id].since:
			return true
	return false


func _take(id: int, said: String) -> void:
	var p: Dictionary = _people[id]
	p.hint = false
	if p.said == said:
		return
	p.said = said
	p.confirm = true
	# As in `consent.gd`: a no takes back every yes before it.
	p.past = p.past.filter(func(a: Dictionary) -> bool: return a.code != p.code and (said == "yes" or a.said == "no")).slice(1 - MOST_PAST)
	p.past.append({"code": p.code, "said": said})
	answered.emit(id, said, p.code)


func _hint(id: int) -> void:
	var p: Dictionary = _people[id]
	if p.hints < MOST_HINTS and _now - p.hinted_at >= HINT_GAP:
		p.hints += 1
		p.hinted_at = _now
		p.hint = true


func _those(which: Callable) -> Array:
	return _people.keys().filter(func(id: int) -> bool: return which.call(_people[id]))


# --- Reading ----------------------------------------------------------------------------------------

## Whether a line starts like ours. Only together with who sent it does that say that it is ours.
static func is_ours(text: String) -> bool:
	return text.begins_with(TAG + " ")


## {"says": "yes", "no", "yes?", "no?" (has such a word, but isn't an answer) or "", "sure": bool}
static func read(text: String) -> Dictionary:
	if _words.is_empty():
		var lists := {"yes": YES, "no": NO, "not": NOT, "filler": FILLER, "sure": SURE}
		for part in lists:
			var all := {}
			for w in lists[part].split(","):
				all[_short(w)] = true
			_words[part] = all
	var nothing := {"says": "", "sure": false}
	if text.length() > LONGEST:
		return nothing
	var asks := text.contains("?") or text.contains("？")
	var plain := clean(text.to_lower(), LONGEST).replace("'", "").replace("’", "").replace("?", " ").replace("？", " ")
	for m in MARKS:
		plain = plain.replace(m, " ")
	var yes := false
	var no := false
	var turned := false
	var sure := false
	var other := false
	var rest := PackedStringArray()
	var words := plain.split(" ", false)
	for w in words:
		w = _short(w)
		sure = sure or _words.sure.has(w)
		if _words.yes.has(w):
			yes = true
		elif _words.no.has(w):
			no = true
		elif _words.not.has(w):
			turned = true
		elif _words.filler.has(w):
			continue
		else:
			other = true
		rest.append(w)
	var says := ""
	if yes or no:
		says = "no?" if no or turned else "yes?"
		if NEITHER.any(func(n: String) -> bool: return _short(n) == " ".join(rest)):
			return {"says": "", "sure": false}
		if not asks and not other:
			if no != yes and not turned:
				if no or not _short(words[0]) in ASKING:
					says = "yes" if yes else "no"
			elif turned and yes and not no:
				says = "no"
		# In a longer sentence the word means something else.
		elif words.size() > 5:
			return nothing
	return {"says": says, "sure": sure and says == "yes"}


static func _short(word: String) -> String:
	var out := ""
	for c in word:
		if not out.ends_with(c):
			out += c
	return out


## A stranger's text, made fit for one line: no control or invisible characters, and no brackets like in our tag.
static func clean(text: String, longest: int, instead := "") -> String:
	var out := ""
	for c in text.left(400):
		var n := c.unicode_at(0)
		if n < 32 or (n >= 127 and n < 160) or n == 0x2028 or n == 0x2029:
			out += " "
		elif (n >= 0x200b and n <= 0x200f) or (n >= 0x202a and n <= 0x202e) or (n >= 0x2060 and n <= 0x206f) or n == 0xfeff or n == 0xfe0f \
				or n == 0xad or n == 0x61c or (n >= 0x1f3fb and n <= 0x1f3ff):
			continue
		elif c == "[" or c == "]":
			out += " "
		else:
			out += c
	out = " ".join(out.split(" ", false)).left(longest).strip_edges()
	return out if out != "" else instead
