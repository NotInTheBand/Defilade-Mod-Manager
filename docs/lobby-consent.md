# Asking everybody in the lobby whether mods may be on

For people who work on this. **In development and in no release.** It belongs to the feature `lobby-mods`, which is off
by default. Read in the game's scripts of v0.1.261 and tried outside the game only (December 2026).

## The rules in words

- **The question** is always the same: "May these mods be on in this lobby's matches?" It is about the exact files of the mods that would
  be on if everybody agreed: `visual` and `host` ones of anybody, and those that every PC needs if the lobby's owner has them. The game's version is the same for all of them anyway.
- **It is only asked** when at least two people are in the lobby and an answer decides something: at least one mod asks
  whether it is online, or can't be told (`asks` 1 or 2), isn't `never`, and could be on. Mods of kind `everyone` or
  `""` can't be on while somebody plays without the companion, so they don't count then. Mods that run online anyway are shown, and the text
  says that an answer doesn't change them.
  Nobody is asked either while the match is set to run on the PC of somebody without the companion, because then nothing can be
  on. The pop-up and its small button say so, and how to change it. Earlier answers hold again after that.
- **A yes** is a press on Agree in the pop-up, or a yes in chat. Nothing else is: closing the pop-up, pressing Ready,
  taking a seat, having agreed yesterday or having the manager isn't one.
- **A no** leaves the mods off. Everybody can still play, and the pop-up has a calm line for it, no reproach.
- **No answer** is never a yes. There is no time limit, the host can start whenever they like, and then the mods stay off.
  If everybody had agreed and somebody turns on one more mod just before the start, only that one stays off (`_remember_agreed`
  in `main.gd`): whoever has it lets it wait for the next match, so the question is again the one that everybody answered.
- Everybody can change their answer as long as they are in the lobby.
- **Everybody in the lobby** has to agree. Whoever comes in is asked, and until they have answered the mods stay off.
- **Only whoever came in** is asked then, not the others (the user's choice, December 2026): their yes goes on counting as
  long as the mods are the same, and the pop-up says so.
- **Asked again** when a mod is there that wasn't in the question (also other files of the same mod, or another label),
  or another lobby. **Not** asked again after a match, when somebody joins or leaves, a mod is turned off, somebody
  gets a mod that was in the list already, or somebody brings a mod that can't be on because the owner doesn't have it. So catching up with "Get missing
  mods" asks nobody again, as long as the files are the same.
- Every answer is kept with the question it was given to, for all matches in this lobby (the user's choice, December 2026). So when a mod is turned off and on
  again, or whoever has it leaves and comes back, the others aren't asked: they have agreed to exactly that.
- When Steam loses its connection while the game stays in the lobby, nothing is agreed on that PC meanwhile. If it is
  back within 30 seconds, all answers count again.
- An answer ends with leaving, so whoever comes back is asked. A no takes back every yes before it. So
  does a clear no in chat while there is no question, as when whoever has the mods has just left.
- A no holds, too, when a mod it may have been about is gone. But they are shown the question once more.
- If several come in one after the other and bring mods, whoever had answered before is asked once after the last of
  them, at most 15 seconds later. The same when they come one after the other and it isn't known
  yet who has the companion: nobody waits longer than 15 seconds for that. "Decide later" holds until there is another mod, the missing ones are there, or a match has begun.
  After opening three times in a row it leaves the player alone for 20 seconds, then 40, up to 5 minutes. The small
  button says meanwhile that an answer is missing.
- Whoever closed the pop-up with keys or a gamepad can open it again with Tab or Y. The small button says so. After a click
  with the mouse, both belong to the game again.
- While the game counts down (`starting`, at most 10 seconds of it), the pop-up doesn't open by itself, but whoever is still
  reading can answer, and everybody can change their mind. The match goes by the answers it finds once it runs.
- **Two labels for one mod**: the label isn't one of the files in `print`, so players can have the same files and different
  labels. A `never` then keeps the mod off for everybody, and any other difference counts as `""`. Pop-up, question and `judge`
  in `main.gd` have to agree on this, or a mod would run at one player and not at the other.
- **A crash isn't leaving.** If somebody's game goes during a match and they come back to the lobby while a match runs, their own
  answer still counts, yes or no, for the mods it was about. Their PC keeps it in the folder for temporary files. The same after
  all mods were loaded anew. It doesn't count after leaving the lobby, or when they come back to an open one, where they are asked.
  What somebody without the companion said in chat is gone with their game: from outside, a crash and leaving look the same.
- If the asker's game goes during a match, the yes and no from chat go on counting. Nobody could be asked again.
- **What counts as on** is what DefiladeSE runs at this moment, not what was on at Play. Its F9 menu can switch a mod on or off,
  and somebody can put a mod into the folder by hand. "Reload Mods" there asks nobody again.
- A mod that is switched on during a match isn't part of what everybody agreed to. It hears the truth until the match is over,
  and the others' mods go on. One that is switched off is off at once.
- During a match nobody is asked. Whoever comes in then has no answer, so nothing is agreed while they are there.
- Whoever stands at the game's password door isn't in the lobby yet: not counted, not asked, not shown a list.
- Someone with a changed companion can lie. This helps honest people agree. It is no protection against cheating.

## Who has the manager

Our companion writes short texts beside its player in the lobby (Steam's member data; it never writes the lobby's own
data, which belongs to the game). Strangers write them too, so everything is checked and cut by `consent.gd`. It keeps out
of The Scenario Box's lobbies, which compare mods themselves, and of quick matches: nobody is asked there, and single
player mods stay off.

| Key | Value |
| --- | --- |
| `dmm` | `2`: the version of these rules. Whoever has it gets the pop-up |
| `dmm_mods` | The mods that run there, see below. Not one that was switched off under F9 or couldn't start. At most 3,500 bytes. `!` if those that an answer changes don't fit (about 50): then nobody can agree |
| `dmm_said` | `y.<code>` or `n.<code>`, or empty. `code` is the question that was answered |
| `dmm_host` | On the lobby's owner: the number of the player whose PC the next match runs on. Only the owner's game knows for sure |
| `dmm_match` | During a match: `good`, `bad`, `wait` or `off`, what `main.gd` decided on that PC. Behind the host's `good` can be a list of mods that stay off, also of those that aren't possible right now |
| `dmm_se` | The version of DefiladeSE there, like `1.3.0`. Whoever has an older one than somebody else is told, and can agree all the same |
| `dmm_set` | For each mod that everyone needs and that waits for an answer: 6 letters of its `print` and 6 that change with its settings under F9. Never the settings. The pop-up says who has others. It only advises, and answers stay valid |
| `dmm_chat` | On the asker: `<code>;<id>=y,<id>=n,<id>=a`, what people without the companion said in chat. `a`: asked, no answer yet |
| `dmm_back` | `1` from the moment the manager closes the game to bring in other mods. Whoever leaves with it is shown as "restarting" for 5 minutes. It changes nothing about who is asked or what counts |
| `dmm_use` | On the PC that runs the match: the part of a mod in use now, `scenario_box/gods_eye`, or empty |

- **Without the companion**: somebody who has had no `dmm` for 6 seconds, or 20 after they restarted. They get the question in chat. If it turns up
  later, they get the pop-up and their chat answer no longer counts.
- **The asker** is one player: the lobby's owner if they have the companion, else the lowest Steam number among those who
  have it. Only the asker writes in chat and reads answers there. If the asker leaves, the next one goes on.
  Whoever stops being the asker forgets the answers from chat, because they no longer hear when somebody changes their mind.
  The next one takes over what the last one had passed on (`dmm_chat`) about the same question, so nobody has to say it twice, and
  whoever was asked but hasn't answered is only reminded. A no that was written just then counts, whether or not it was passed on.
- From Start until the match runs, nothing is written in chat, but a no there still counts. Later a "no" alone doesn't, because it is
  about something else then. "No mods" or "I don't want mods" counts from the end of that match.
  A "no" from the first and last 4 seconds counts the same way: the lobby may have been open for whoever wrote it.
  While the asker's PC stands still, a no that others hear counts on their PCs at once.
- Nobody writes a line in chat if everybody has the companion.
- A clear yes in chat is one of the words in `chat_consent.gd`, in about 25 languages, with nothing else in the line but words
  like "please". Everything that only might be one ("sounds good", "yse", "ok lets go") is asked back, at most three times.
  "What mods?" gets an explanation, and "mods" the whole list. Whoever writes in one of 12 languages gets the question back in that language. Nobody who
  speaks them has read these texts yet.
- An answer typed while there is no question for a moment, because somebody is coming in or the question is only half
  written, isn't lost: a no counts for the next question, a yes only if the same question comes back, or it is asked back.
- Whoever asks in chat whether their answer counted, or how to change it, gets the confirmation once more.
- People in chat hear when everybody has agreed, and when that no longer holds.
- For a front that is defended, the game's lobby page has no chat. Then nothing is written, and the pop-up says why somebody
  can't be asked. If that can't be told, the chat is taken to be there.
- Lines that the companion writes in chat begin with `[Mods] `. For people with the companion they are taken out of the
  chat box on their own PC, but only if they come from the asker.

What is known about each mod comes from the manager, in `lobby.json`: at Play for everything in `mods`, and again whenever the
manager's window looks and something there has changed. `scripts` in it says which files it is about. `main.gd` compares that
with the scripts at the moment DefiladeSE loaded the mod. Without a match, the mod counts as one that can't be told (`asks` 2) with
a fingerprint of its own, until the manager has looked. So a file that changes under a running mod means nothing until the mod is loaded again.
Only at the lobby's owner the mod then is `reload` and stays off at everybody, also if its folder is gone: the battle's own process
would load other files than the others have agreed to, or none.

`dmm_mods` is JSON: `[[id, name, version, print, kind, asks, page, hint], ...]`. `print`: the first 12 letters of
the fingerprint of what the mod runs. `kind`: `visual`, `host`, `everyone`, `never`, `reload` (its owner has to choose Reload Mods first) or `""` (nobody said: shown as "Not tested online", treated like
`everyone`). `asks`: 1 asks whether it is online, 0 doesn't, 2 can't tell, 3 looks at the connection itself, so that no answer changes it. `page`: number on Nexus Mods or 0. `hint`: `host`,
`everyone` or `""`, what the manager guesses when nobody gave a label. It is shown as a guess and never counts. If it gets
too long, the names go first, then the versions, each time first of those that no answer changes. After that these mods
go, and a number at the end of the list says how many. Mods whose id can't be shown (invisible letters, over 100 letters)
count there, too, and stay off.

Two players can have different versions of the manager, and then see different things in the same files. For `asks` the
higher number counts at both. What a Mac leaves in folders (`._main.gd`, `.DS_Store`), our notes for people who make a mod, git's examples and
how lines end (Windows or not) aren't in `print`.

The list is in load order. Where two mods change the same thing, the order can decide who wins, so the pop-up tells the
player whose PC runs the match and a player who load such mods the other way round (`other_order`). Which mods those are is worked out by the
manager at Play (`clashes` in `lobby.json`) and isn't sent. It only advises: everybody can still agree.
While the manager puts mods in order (`arrange` in `live.rs`), some are out for a moment. The companion waits for that, at most 10 seconds
(`sorting_until` of `dmm_live`), so nobody has to answer again. The question stays the same, because its code doesn't depend on the order.

`code`: 12 letters of a SHA-256 over the lobby's number and the mods that the question is about (id, print, kind), sorted. Everybody
works it out from what they see. Each companion remembers what every code of this lobby stood for. An answer counts if its
question covers what is there now: no other mods. For one's own answer, everything counts that was in the list.

## Parts, all in `crates/dmm-core/lobby/`

| File | |
| --- | --- |
| `consent.gd` | The rules above. Knows neither Steam nor the game nor a window |
| `lobby_line.gd` | The only file that touches the game's lobby. No searching, no lobby data, no connection |
| `consent_page.gd` | The pop-up and the small button that opens it again |
| `asking.gd` | A node that puts these and the chat together. `main.gd` adds it |
| `chat_consent.gd` | Question, answers and confirmation in chat. Plain data in and out |
| `parts.gd` | One mode of a mod that is asked about only while the host wants it. See "One part of a mod" |
| `part_sign.gd` | The line that says the host is using it |
| `main.gd` | Whether the lobby is good or bad for mods, and what mods hear. See "In the match" |

### For `main.gd`

    var asking = api.load_script("asking.gd").new()
    asking.setup(api)                 # before add_child
    asking.set_mods(list)             # [{id, name, version, print, kind, asks, page, hint}], again whenever it changes
    asking.changed                    # signal: anything below may be different
    asking.consent.state()            # "none" no question, "wait", "yes" everybody agreed, "no"
    asking.consent.mine()             # true, false, null: what this player said
    asking.consent.others()           # [{number, name, agree, mods}]. `number` is the Steam number
    asking.consent.missing()          # mods of kind everyone or "" that others have and this PC doesn't, or has with other files, and those of kind host that it lacks if it runs the match

`others()` has `agree` as true, false or null for no answer, and `mods` as `id -> mod`, or null for people without the companion.

### For `chat_consent.gd`

`asking.gd` runs it on the asker's PC only and calls

    people([{id, name}])              # everybody who has to be asked in chat, whenever that changes
    question(code, mods)              # a new question, or "" when there is none or a match starts. mods: [{id, name, kind, asks}], each once
    heard(id, text)                   # every chat line of anybody, also our own when Steam sends them back
    tick(now)                         # seconds
    outcome(state)                    # consent.state(), before each tick
    hidden = bool                     # whether the lobby's page shows no chat just now
    still = func(code) -> bool        # set by asking.gd: whether an answer to that older question would still count

    signal say(text)                  # one line of at most 120 letters, already with `[Mods] ` in front
    signal answered(id, "yes" | "no" | "", code)     # "" takes an answer back. code: the question it was an answer to
    signal asked(ids, code)           # these have the whole question in front of them. Goes to consent.asked_in_chat
    knows(id, "yes" | "no" | "", code)     # what the last asker passed on. "": asked, but not answered

What was answered goes into `dmm_chat`. `consent.gd` decides whether it still counts.

### For "Get missing mods"

The pop-up shows a button "Get missing mods" when `missing()` isn't empty and somebody has connected to
`asking.get_missing` (signal, with that list). Afterwards `main.gd` calls `set_mods` again. The pop-up steps aside while
another window of ours is open: `asking.aside(true)`, and `false` to come back.

## In the match

`main.gd` decides once a match from the lobby runs.

- "Host" here is the player on whose PC the match runs. That needn't be the lobby's owner, who opened the lobby and
  presses START: with "Runs on" in the lobby the owner can choose another player's PC, and on AUTO the game takes one that is clearly
  faster. `lobby_line.gd` tells them apart: `owner()`, `host()` for this match, `next_host()` for the next. The pop-up
  says so if that PC has no companion or lacks a mod for the host.
- The host's window decides, and the others follow `dmm_match`. A joined player's own answers have to be complete as well.
  If the host has no companion, single player mods stay off for everybody.
- A `bad` of anybody turns mods off for everybody, or a mod would run at some players and not at others. Whoever is in the
  match before the host waits for the host's word, however long that takes, with their mods off.
- The host's battle mostly runs in a process of its own, without a lobby. The window hands it the outcome in
  `<folder for temporary files>/dmm-lobby/<nonce>.battle`, named after the match, again every second. On Windows a file is gone for a
  moment while a newer one takes its place, so whoever reads it then takes the one that ends in `.tmp`. The battle hears the
  truth without that file, when no new one has come for 60 seconds (by its own time, because a PC's clock can be set in the middle of a battle), and when more players are connected than were in the lobby.
  If the window can't write it for about 5 seconds, such as on a full disk, mods go off for everybody.
- The file names each mod with its fingerprint. The battle's process loads the mods from the disk again, and one whose files have
  changed since the window loaded it hears the truth there.
- Where a mod runs: `host` only where the battle runs, `visual` and the others in every window that has them and in the battle.
- If somebody comes in, mods go off at once and the players read who it was. If they haven't gone again after 20 seconds, that holds for
  the rest of the match. The time in which a window stood still, as when it loads a map, isn't counted in these seconds.
  A window that hung from one match into the next begins anew, and its `bad` from before doesn't count for the first 20 seconds.
- If people leave, the match goes on with the same mods, also for the last one. A mod that only becomes possible because somebody
  left stays off until the next match. The host names such mods behind its `good`, as in `good["more"]`, for whoever comes back later.
- Mods hear the decision from the moment the map is built, when nobody is connected yet. Some ask only then.
- The match is over when the lobby is open again, although the joined players can stay connected for a while. Nothing of it may be left then.
- `<Steam number>.answer` in the same folder is what this player answered, see "A crash isn't leaving". What is older than a day there is
  deleted when the game starts.

## One part of a mod

A mod can hold back just one mode online, such as Gods Eye View in The Scenario Box. Then nobody is asked about the mod, only
about that mode, and only while the player whose PC runs the match wants it.

- The mod names it in `mod.json`: `"lobby_parts": {"gods_eye": {"name": "Gods Eye View", "kind": "host"}}`, at most 4. The
  mod itself then has `asks` 0. In the question the part is an entry of its own, `scenario_box/gods_eye`, with the mod's `print`.
- The mod says what its player wants with DefiladeSE's event `lobby_part` `{mod, part, on}`. The wish counts for one lobby and
  can't change during a match. It only turns into a question on the PC that runs the match.
- We answer with `lobby_part_is` `{mod, part, state, why, yes, all}` after each wish and whenever something changes. `state`: `none` (no
  lobby, or the match runs elsewhere), `wait`, `yes`, `no`, and in a match `on` or `off`. A mod that gets no answer is without
  the companion, so the mode has to stay off online.
- While the player uses it, the mod sends `lobby_part_use` `{mod, part, on}`. The others then see a line at the top of the battle
  (`part_sign.gd`, again in our words). Players without the companion see nothing of that.
- After everybody's yes, `is_online_mp()` answers "not online" to the whole mod, because the question carries no more than the mod's
  name. So a mod with parts has to ask `get_se().is_online_mp()`, which is always true to fact, about everything else.
- What a mode does is told by us, in `ABOUT` in `consent_page.gd` and `chat_consent.gd`, and never by the mod: a mod could make
  itself sound harmless. A part we don't know shows only its name.

## Trying it

`dev/lobby/run.sh` plays whole matches with DefiladeSE and made-up copies of the game, also one from a lobby. The others need nothing
from the game. `rules.gd` puts several made-up PCs in one lobby, `setups.gd` tries players whose set-ups differ (`setups_window.tscn` what they see, also on other screens),
`crowd.gd` lets people come and go at random and looks for
anybody who is left without a question or an answer, `matches.gd` plays whole evenings of matches with crashes, rematches and
people who come late, and `window.tscn` runs the pop-up with a
made-up lobby, mouse and keys, and saves pictures. `clumsy.tscn` does the same with somebody who clicks twice, has another
menu open or a tiny window: add whatever a player found to break. `hosting.gd` plays whole matches at
random, with the match on one PC or another, and START pressed too early or taken back. `monkey.tscn` clicks at random, with another `SEED` each time.

```
godot --headless --script dev/lobby/chat_consent.gd
godot --headless --script dev/lobby/whole_chat.gd -- 60
PICTURES=<folder> godot --path dev/consent --script "$PWD/dev/lobby/chat_pictures.gd"
godot --headless --path dev/consent --script rules.gd
godot --headless --path dev/consent --script setups.gd
godot --headless --path dev/consent --script crowd.gd
godot --headless --path dev/consent --script matches.gd [-- part of a test's name]
godot --headless --path dev/consent --script hosting.gd
PICTURES=<folder> godot --path dev/consent window.tscn
godot --path dev/consent clumsy.tscn
godot --path dev/consent setups_window.tscn
SEED=5 godot --path dev/consent monkey.tscn
```

`matches.gd` also plays 5 evenings at random. `EVENINGS=100` plays more, and `EVENING=<number>` repeats one and tells what happened.

## Not tried yet

Tried in the real game (24 December 2026) with one player and a made-up second one: the pop-up, its answers and the small
button, which covers nothing of the game's page at 1600x900. Not tried: a second real player, other sizes of the window,
whether a quick match really stays without a question, and how fast Steam passes the marks on.
