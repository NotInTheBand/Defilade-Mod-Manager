# Defilade Mod Management

A small desktop app that installs and manages mods for [Defilade](https://store.steampowered.com/app/5246700/Defilade/) on Windows, Mac and Linux. It is an unofficial community project.

**Status: early.** Back up your saves before modding. Only the Windows version has been used with the real game. The Mac and Linux versions install and open on test computers, but nobody has tried them with the game, or on a Steam Deck, yet.

## What it does

- Finds Defilade in any Steam library, or lets you choose the folder.
- Installs mods from the `.zip`, `.7z` and `.rar` files you download, including updates to mods you already have.
- Adds a whole folder of mods at once, and points out duplicates before it installs anything.
- Turns mods on and off, one at a time or many at once, and removes them.
- Saves presets, so you can switch between mod lists.
- Shares a preset as text you can post in Discord, and makes a preset from one you paste.
- Changes the order mods load in, and the mods' own settings.
- Gives each mod a page in a tab of its own, with its settings and whatever else its author puts there.
- Installs Defilade Script Extender (DefiladeSE), which most mods need, and tells you when a newer version is out.
- Shows each mod's author, version and Nexus Mods page, and marks the ones with an update.
- Looks through each mod's files, and warns you before you add one that can do things outside the game.
- Tells you which other mods a mod needs, right after you add it, and shows when one is missing, off or too old.
- Points out mods that clash, and lets you change a key or turn off just the part that clashes.
- Tells you which mods didn't load in your last game and why, and when Defilade was updated since.
- Points out mods that use something an update of Defilade removed or changed.
- Starts the game with mods, while starting it from Steam stays vanilla.
- Copies your campaign, saved battles and game settings before each game with mods, and puts back the ones you choose.
- Tells you when a newer version of the manager is out, installs it when you press **Update**, and shows what changed in each version.
- Lists your scenarios for The Scenario Box, turns on what one needs and starts the game with it chosen, and shows the open lobbies the game saw last.
- Adds a menu to the game for finding and hosting lobbies with mods. You can turn it off. This is [experimental](#modded-lobbies-experimental).
- Shows the numbers behind the game in a tab of its own: units, guns, explosions, artillery, prices and every value in the scripts, read from your own game. You can save them as a web page or as tables, and AI programs can read them.
- Has a developer mode for people who make mods, with a live log, a check for mistakes in scripts, and a search through what mods can use in the game.
- Has a button beside **Play** that opens the invite to our Discord in your browser.

It never changes `Defilade.exe` or `Defilade.pck`.

## Get it

Download the file for your system from the [Releases page](https://github.com/NotInTheBand/Defilade-Mod-Manager/releases), or get it from [Nexus Mods](https://www.nexusmods.com/defilade/mods/208). If the version you want isn't there yet, use a test build, as described below.

| System | File |
| --- | --- |
| Windows | `windows-setup.exe` |
| Mac (Apple silicon and Intel) | `mac.dmg` |
| Steam Deck and most Linux systems | `linux.AppImage` |
| Ubuntu, Debian and similar | `linux.deb` |

Your system may warn you the first time you open a new version:

- **Windows:** if SmartScreen appears, choose **More info**, then **Run anyway**.
- **Mac:** drag the app to Applications and try to open it. Then go to **System Settings > Privacy & Security**, scroll down and choose **Open Anyway**.
- **Linux AppImage:** allow the file to run as a program in its properties, or use `chmod +x`.

When a newer version is out, press **Update** at the bottom of the window. In the download from Nexus Mods, that button shows the steps and opens the page. The `.deb` has no such button: close the game and the manager, then install the newer version the same way. Your mods and settings stay either way.

For a test build of the newest code, open the latest successful run on the [Actions page](https://github.com/NotInTheBand/Defilade-Mod-Manager/actions) while signed in to GitHub, and look under Artifacts.

## Use it

1. Start Defilade once, then quit it.
2. Download [DefiladeSE](https://www.nexusmods.com/defilade/mods/3) as a `.zip` with Manual Download. Don't unpack it. On Mac, pick the MacOS file under Optional files.
3. In the manager, choose **Add mods**. If the file is in your Downloads folder, it is already listed there. Otherwise pick it, or drag it onto the window.
4. DefiladeSE isn't listed with your mods, because it is what loads them. Its version is under Options. Install other mods the same way, or [a whole folder at once](#add-many-mods-at-once).
5. New mods start turned off. Tick the ones you want to play with.
6. Choose **Play with mods**, then press **F9** in the game to see your mods and their settings.

Close the game before you change mods. The game reads them when it starts, and DefiladeSE can overwrite changes made while it is running.

There is one exception: a mod that is off can be loaded while Defilade runs. Go to its main menu, or stay in a lobby whose match hasn't started, turn the mod on in the list, or open it and press **Load now**. Mods it needs are loaded with it. If you are in a battle, choose **Load when possible** and the manager does it once you're back at the main menu. It has to stay open for that. If you close Defilade first, the mod is on for the next start. Your other mods keep running, and this one stays on for the next time too. Most mods then count from your next battle. The game has to be started with **Play**. In the real game, 12 popular mods were turned on, taken out and updated this way, one at a time. With all 12 loaded together, the game crashed once as a battle began, and the cause isn't known. It hasn't been tried in a match with others yet.

You can also add new mods while it runs, and newer versions of the ones you have. They are checked as always, and you're asked about anything that reaches beyond the game. For that, the manager's window has to stay open from **Play** on. To take a mod out of the running game, turn it off in the list, or open it and press **Take out**, also at the main menu or in a lobby before the match starts. Most of what mods change belongs to a battle and is gone by then. The manager looks for the rest and names what it finds, but it can't see everything. If it finds something, restart Defilade before you play with others. If you add a newer version of a mod that is running, the manager asks and then swaps it: out of the game, replaced, and loaded again. A mod that is on but couldn't start is named with the reason, and **Try again** starts it without a restart. If an update of Defilade or DefiladeSE takes away something that loading needs, the manager says so and you restart the game instead.

If a mod brings pictures, sounds or models that replace the game's, those change right away. Replaced scripts of the game only count from the next start, and the manager tells you.

Where mods change the same thing, the load order can decide which one counts. So if a mod loaded this way belongs before such a mod, the manager starts the ones concerned again, in their usual order. Your battles, and other players who have the same mods in the same order, then get the same result. If mods still run in another order, the list says so, and **Put in order** does the same.

Some mods can't be started again while Defilade runs, such as those that replace files of the game, or that leave something behind. The manager then suggests a restart before you play with others, and it's up to you. It only knows about clashes it can find in the mods' scripts. In the real game, putting mods in order was tried with small test mods, not yet with popular mods or in a match with others.

Mods are scripts that run with the same access to your computer as the game. Only install ones you trust, and see [what the check tells you](#what-a-mod-can-do).

### What a mod can do

DefiladeSE runs mods inside the game without limits, so a mod could read your files, start programs or go online. The manager can't prevent that. What it does is read a mod's files before adding it, without running them, and warn you if it finds something that:

- starts programs, or opens files on your computer
- connects to the internet
- uses files outside the game's folders
- sends files, copied text or pictures of your screen to the internet
- downloads code and runs it
- changes other mods, or puts program files on your computer
- changes how the game starts
- has a name that is easy to mistake for Defilade or for a mod you have, such as "DefiIade" with a capital i
- asks for a password or shows a sign-in
- hides what it does
- can't be checked, such as program files and most `.pck` files with scripts in them

It also goes through the mod's scripts step by step, with nothing behind them: where a script would start a program or connect to a website, the manager only writes that down. That is how it can often name the website, program or folder. If it can't read a line of a script, it tells you which one, because it may have missed something there.

A mod with a warning isn't ticked in the list, so it is only added if you choose it. A warning doesn't mean that the mod is harmful. The author's page may explain it. Mods you put in the folder yourself are checked too: open one to see **What it can do**, and choose **I trust this mod** to stop the warning. You are asked again if an update can do something new or reaches another website, program or folder, and at every update of a mod that has parts the check can't read.

A version of DefiladeSE that the manager doesn't know gives a warning as well, because it is program code. Check that you downloaded it from its [Nexus Mods page](https://www.nexusmods.com/defilade/mods/3).

**Never type the password of an account into a window in the game.** Neither Defilade nor this app ever asks for one there, such as that of Steam or Discord. A mod can draw a window that looks like a real sign-in, and what you type goes to the mod. The password of a lobby is fine, because it is only for that lobby. The check warns about fields that hide what you type and about words of a sign-in, but it can't recognise a window that is only a picture.

**No warning doesn't mean a mod is safe.** Someone who wants to hide something from the check can. It mostly helps against careless mods and simple malware, so keep your antivirus on and prefer mods whose authors you know.

### New downloads

When you open **Add mods**, the manager looks in your Downloads folder and lists mods you don't have yet and newer versions of the ones you have. It only looks while you open that menu or the window with mods to get, only at `.zip`, `.7z` and `.rar` files from the last 7 days, and not in folders inside. The window with mods to get also finds a mod that your browser or you have unpacked there. Mods with a warning aren't ticked, and nothing is added until you choose **Add**. On a Mac, the system may ask first whether the manager can use that folder. The window with mods to get also looks in the folder you last chose files from, for browsers that save somewhere else.

### Add many mods at once

Drag files or folders onto the window, or choose **Add mods**, then **Choose a folder**. The manager looks through the folder and the ones inside it for `.zip`, `.7z` and `.rar` files and for mods that are already unpacked. Your own files stay where they are.

If there is more than one mod, or something to point out, you see a list first and nothing is installed until you choose **Add**:

- If the same mod is in there more than once, the one that looks newest is ticked. That goes by the mod's version, then by the upload time in the name Nexus Mods gave the file, then by the file's date.
- Mods you already have are marked as an update, older, or already installed. Older and already installed ones aren't ticked.
- For a mod you already have, you see how many files the other copy changes, adds and leaves out. Pictures, sounds, settings and notes aren't counted. If it comes from another Nexus Mods page than your copy, it isn't ticked.
- Mods that can do things outside the game are marked, and aren't ticked.
- Files that can't be installed are listed with the reason, and don't stop the rest.

The manager also tells you if a mod is already installed twice.

### Put back a mod or an older version

Removing or updating a mod never deletes the old files. Under **Options**, **Put back a mod** lists them with the date. A removed mod comes back turned off. An older version takes the place of the one you have, which goes to the same list, so you can switch back. The mod stays on or off, and keeps settings it saved in its own folder. It is checked like a new download, and you are asked first if there is a warning.

### Tags: how a mod is limited

Small tags beside a mod's name tell you what to expect from it. In a small window, some or all of them show only their icon. Point at one to read what it means, or open the mod to see all of them under **How it runs**. They only inform you, and never stop you from using a mod.

Blue tags are about online matches:

- **Limited online:** the mod checks whether a match is online. Mods do that to switch off all or part of themselves there.
- **Not for online**, **Host only**, **Needed by everyone** and **Visual** are what the mod's author says about it.

Violet tags are about solo battles, with DefiladeSE 1.3.0 or newer:

- **One process:** while this mod is on, all your solo battles run in one process, and big ones can run less smoothly. DefiladeSE does that for every mod whose author hasn't said that it works with two. You can override it for each mod in the F9 menu, under **Mods & Settings**.

A dashed outline means that nobody has said, or that the manager can't tell. No tag doesn't mean that a mod works online. **Show all** in a mod's details lists every mod with the same tag.

Do you make mods? The guide that developer mode writes into your mod's folder explains the lines in `mod.json` behind these tags, under "What mod.json tells players".

### Turn many mods on or off

A new mod is off until you turn it on. Turning on a mod also turns on the mods it needs, if they are installed. If some are missing, or older than the mod asks for, a window names them right after you add it and opens their pages on Nexus Mods. You can also do that later or play without them. A mod's details list everything it needs, as far as its author wrote it down. If you make mods, see [how to say what yours needs](docs/needed-mods.md). An update stays on or off as the old version was. The mods you just added are selected, so **Turn on** at the bottom of the list turns them all on.

To select mods yourself:

- **Ctrl+click** adds a mod to the selection or takes it out. On a Mac, use Cmd.
- **Shift+click** selects everything from the last mod you clicked to this one.
- **Ctrl+A** selects all mods, and **Esc** clears the selection.

With the keyboard, use Ctrl or Shift with the space bar on a mod's name. The box at the top of the list turns all mods on or off. If you typed something in the filter, all of this only touches the mods that are listed, and mods that those need.

### Presets

A preset remembers which mods are on and the order they load in. Your first one, **Default**, is made from the mods you have. When you change mods, **Save** appears next to the preset's name, and **Undo changes** in the preset menu goes back to what you saved. If you switch presets before saving, the manager asks whether to save first. If a preset has mods with a [warning](#what-a-mod-can-do) you haven't accepted, it asks once about all of them before it switches. All presets share the mods' settings, unless you tick **Also keep the mods' settings** when you save a new one. Such a preset has settings of its own: what you change while you use it only counts there, once you choose **Save**, and switching to another preset puts the shared settings back. Mods the preset doesn't know are turned off.

If the file with your presets ever gets damaged, the manager offers **Start over**. That makes a new one and keeps the damaged file beside it.

A preset can hold mods you don't have, for example from a list someone shared. They show up as **Required download**. Once you add such a mod, it takes its place in the load order. Like any new mod, it is off until you turn it on. If you don't want it, open its row and choose **Take out of preset**.

### Share a mod list

Open the preset menu and choose **Copy for Discord**, then **Copy**, and paste it in Discord. The list has the mods that are on, in load order, with their versions and their Nexus Mods pages where the manager knows them. Up to about 20 mods fit in one Discord message with full links. Longer lists use short ones, such as `#12`.

To use a list, copy the whole message, open the preset menu and choose **Paste a list**, or just press Ctrl+V in the manager. You first see which mods you have, which have another version and which you need to download. If that would turn on a mod with a [warning](#what-a-mod-can-do) you haven't accepted, it says so. **Make preset** then turns on the mods you have and turns off the ones that aren't on the list. For the others, open the row and choose **Open mod page**. **Next** takes you to the next mod you still need. **Get them**, at the bottom of the window, shows all of them in one place: open each page in turn, and once a file is in your Downloads folder, **Add** puts it in. You can also drop files on the window. Turn the mods on when they are all there. If you close the window, **Get mods** at the bottom brings it back. It also opens after **Make preset**, and for scenarios and lobbies.

You can also paste a list while Defilade runs, if you started it with **Play**. Nothing is switched then. The list is kept as a preset for later, and the same window shows which of its mods are on, which can be loaded into the running game, and which need a restart. Pasting a newer list of the same lobby replaces the one before. If you have a mod in another version than the list, it says so: to play with others you need the same one. Once you have downloaded that, **Add** puts it in the place of yours, also in the running game if that lets go of it. Nobody has tried this with the real game yet.

The same window opens when you choose another preset while Defilade runs. You can load what is missing and take out what isn't in it. Once exactly its mods are on, it is the preset in use. Its load order, and settings of its own, count once you close the game and switch to it.

A list holds only names, versions and Nexus page numbers. It can't install anything, and its links only ever open Defilade pages on Nexus Mods. Anyone can write a list though, so look at a mod's page before you download it.

### Scenarios and open lobbies

Scenarios made with our mod The Scenario Box can be shared as mods. Add such a `.zip` like any other and turn it on. The list marks it as **Scenario Box addon**, and its details say how many scenarios it brings, and whether The Scenario Box is missing or older than the version they were made with.

With The Scenario Box installed, the **Scenarios** tab shows two lists. That mod works without the manager too.

- **Scenarios:** the ones you made, the ones you added, and those that came with the mod, each with the mods it needs. **Play** turns on what is off, after the usual warnings, and starts Defilade with that scenario chosen. You start the battle there. **Edit** opens the scenario in the editor, in Defilade or in the World Editor, a program of its own that works without the game. It isn't out yet. The first time, you show the manager where it is, and under **Options** you can choose another copy. Your own scenarios are changed directly, all others open as a copy that is saved with yours. What you save in either one is in this list and in the game.
- **Open lobbies:** what players had open when your game last looked, how many are in, and which mods each one needs. The manager can't look by itself, because Steam shows lobbies only to the game. So the list says how old it is. While Defilade is at its main menu, **Look again** makes the game look once.

A link to a mod's page comes from the player who opened the lobby, so check that it is the right mod.

### Modded lobbies (experimental)

This is new. It is on by default, and you can turn it off under **Options** with **Allow Multiplayer Mods**. **Modded Multiplayer has only been tried by one person alone, never with other players.** The question about mods had one evening in a real lobby. Mods can behave oddly online or end a match early. Please [tell us](https://github.com/NotInTheBand/Defilade-Mod-Manager/issues) what goes wrong.

It adds **Modded Multiplayer** to Defilade's main menu, from the next **Play** on:

- **Find a lobby:** the list shows which mods each lobby has, and which of them you don't have. Before you join, you see what to get.
- **Host one:** choose the game's modes, maps, seats and settings, with a password if you like. Friends without the manager can join by invitation.

Many mods hold back when a match is online. In any lobby, also a normal one, everybody is asked whether the mods may be on. If all agree, those mods run in full, and one no keeps them off. Players without the manager are asked in the lobby's chat, and can agree to mods that only change the picture or run at the host. Mods that never look whether they're online run whatever people answer. A mod's author can keep it out with [one line in `mod.json`](docs/lobby-mods-for-authors.md).

Things to know:

- **Everybody in a lobby with you can see** which mods you have on, their versions, and the versions of DefiladeSE and the manager.
- **The manager has to be up to date.** Modded lobbies and the question about mods pause while a newer version is out, or if no check in the last hour got through. A message in the game says why. So leave the manager open, and **Look for updates by itself** on: while you play with this turned on, it looks for a newer version of itself about every 20 minutes. Defilade's own multiplayer isn't affected, and a match that runs is never interrupted.
- **Everybody's manager has to be the same version, made from the same source.** The managers in a lobby compare that, and the lobby shows it under each name. It keeps honest copies together. It can't catch somebody who changes theirs so that it gives a wrong answer.

### Load order

Mods load from the top of the list down. Drag a mod, or open it and use **Earlier** and **Later**, or type its new number. A mod always loads after the mods it needs. DefiladeSE takes the order from `priority` in each mod's `mod.json`, so that is what the manager changes. It keeps the mod's own value there as `dmm_own_priority`, and an update keeps the place you chose.

### Mod settings

Open a mod to see the same settings as in the F9 menu. The manager reads them from the mod's scripts without running them, so a few can only be changed in the game.

You can also change them while you play, if you started the game with **Play**. The change goes to the running game as if you had made it in the F9 menu. Some mods only look at a setting when the next battle or the game starts. If you started Defilade from Steam, close it first.

### Look at your mods inside the game

Press **F6** in a game you started with **Play**. You see all your mods, which of them run, which didn't start and why, and which clash. Open one for its page: what we see it change, what the check of its files found, whether a newer version is out, how it is limited online, and its settings, which you can change there.

At the main menu and in a lobby you can also turn mods on or off there. During a battle they stay as they are, and the page of a mod only takes the left edge of the screen while the battle goes on. A mod that was off before the game started may have to be turned on in the manager's window.

If another mod uses F6, the next free key is taken, and a message in the game tells you which. You can choose one yourself in the F9 menu, under **Mod inspector**, or switch the whole page off there. It was tried in the real game at the main menu and in short solo battles, also beside 12 popular mods. It hasn't been tried in a lobby yet.

### Mod pages

The **Mod pages** tab lists every mod that is on and has settings. A link below a mod's settings in the **Mods** tab opens its page, and **Show in Mods** goes back. You can find a setting of any mod by its name, undo what you changed until you close the manager, and put a mod back to its own defaults. A page that a mod brings says **From the mod**, and so do its warnings, because the manager didn't write them.

A mod can also have a page of its own there, with numbers, tables and buttons. It comes with the mod's zip, so you add it like any mod. The manager draws the page itself: a mod can't run anything in the manager, and its page can only show data from the mod's own folder. Buttons and live numbers work while Defilade runs, started with **Play**.

Do you make mods? [Give your mod a page](docs/mod-pages.md) explains how, with an example to copy.

### Mods that clash

When two mods want the same key or replace the same game script, both are marked **Clash**. Open one of them, or choose the link at the bottom of the window, to see why, and to settle it without giving up a whole mod:

- **Same key:** pick another key for one of them. The manager uses the mod's own setting if it has one. Otherwise it adds a small helper mod, `mods/dmm_keys`, that changes the key while the game runs. The mod's own text can still name the old key. Keys that Defilade, DefiladeSE or Steam use by default, such as F11 for fullscreen, aren't offered. It can't see keys you changed in the game's own options.
- **Same value,** such as soldier health: turn off the part of a mod that changes it, if the mod has a setting for that. Many of these overlaps are fine as they are.
- **Same game script:** the manager says so, but can't combine them yet. It offers to turn off one of the two.

**Undo** in the same place takes back each choice. Your choices stay when a mod is updated, and the mods' own files aren't changed.

This can miss clashes. The manager reads the scripts without running them, so it doesn't see everything. It also doesn't point out a mod that uses one of the game's own keys.

### With mods or without

**Play with mods** turns mods on for that run only. Starting Defilade from Steam runs it without them.

The manager does this by putting DefiladeSE's file in the game folder when you press Play, and putting the game's own file back when the game closes. It does the same if you open it while the game is already running with mods. A small background process handles this, so you can close the manager while you play. Its window then only hides, so opening it again brings it back as it was, with everything you were doing in it. It ends by itself soon after the game has closed. If it is already open, opening the manager again brings that window to the front. If you shut the computer down during a modded game, the game's own file goes back first. If the power goes out, or the computer crashes, open the manager once before starting from Steam, so it can finish putting things back.

It also checks a few files that decide what Defilade starts with, before and after each game with mods. If something else changed one while you played, the manager puts it back and says so in the report. Changes that come from a Steam update stay.

The game only starts with mods once that background process is running. If a virus scanner blocks it, the manager says so, and you can still play without mods.

This also applies if you installed DefiladeSE by hand or with Vortex: once you open this manager, starting from Steam runs the game without mods.

Until the game opens, a picture shows your preset and how long it has been starting. It closes by itself once Defilade's window is there, never takes the focus, and stays behind any window you put over it. **Hide** closes it for this start. If the game closes again before it opened, the picture says so and takes you to the report. On Mac and Linux it goes away a few seconds after Defilade starts running, which can be just before you see the game. To turn it off, open **Options** and untick **Show a picture while Defilade starts**.

### When something goes wrong

After a game with mods, the manager reads DefiladeSE's and the game's logs. If a mod didn't load or the game crashed, it says so at the bottom of the window. **See report** explains each problem and what to try. **Copy report** gives you a text to send to the mod's author, with your mods, the problems and DefiladeSE's log. It leaves your user name out of folder names, but mods can write anything in that log, so look it over before you post it. Nothing is sent anywhere by itself.

Defilade doesn't record mistakes that mods make during a battle, so the report can't explain those.

Some mods leave models behind when the game closes, and that can crash it. While you play with mods, a small helper mod called `dmm_closing` sits in your mods folder and clears those away once all mods are gone. It does nothing before that, and it is removed after the game. It misses models it can't tell from the game's own.

Some crashes leave nothing in the logs, such as one while the game is closing. The manager notices those by the exit code the game ends with. That shows that Defilade crashed, not why or which mod did it. On Linux this needs kernel 6.15 or newer. On an older one, the copied report says `Exit codes: unknown`, and only crashes that the logs mention are found.

If a game with mods freezes, switch to the manager and choose **Stop game**, where **Play** was. That ends Defilade at once, so you lose everything since your last save. If you were in an online match, you leave it.

After a crash or a stop, or when one of the changes below was found, the manager names the mods that are new or changed since your last good game, and can start Defilade again without them. A good game is one of at least 10 minutes with no serious problem in it. Mods that need one of the new ones are turned off along with them. This is only a hint about what to try first: all mods run inside one program, so the manager can't tell which one caused it. Turn them back on in the list whenever you like.

The report also says when new program files, such as a `.dll`, turned up next to Defilade while you played, or when existing ones changed. Windows can load such a file each time Defilade starts, even without mods. **Move them out** puts the new ones in `mods_removed` in Defilade's folder. For changed ones, let Steam verify the game's files. The manager says nothing about this if Steam updated the game in the meantime.

It tells you as well when program files of your mods changed while you played, or a mod was added. A mod can write itself into another one, and would then stay after you remove it. **Put them back** restores your mods as they were before that game, and keeps what was there in `mods_removed`. Files over 1 MB can't be put back, so add that mod's download again. Mods you're working on in developer mode are left out.

The manager also watches its own list of the mod warnings you accepted. If something changes that while the game runs, it puts the list back and names the mods that were added to it. What you accept in the manager's window while the game runs still counts.

The last thing it looks for is what was set to start by itself while you played: with your computer, when you sign in, or as a scheduled task. Other programs do that too, for example when they update themselves, so the manager shows you what is new and changes nothing. If it couldn't read one of these places, the report says so. It knows the usual places, not every one, and can't see what a program does after the game has closed.

It says when a solo battle couldn't run in two processes, most likely because of a mod. It also tells you when Steam has updated Defilade since your last game with mods, because an update can break them.

### DefiladeSE's switches

These are under Options. Change them while the game is closed.

- **Let mods change solo battles** is on by default. Defilade normally runs solo battles in a second process, which would undo what mods change. DefiladeSE leaves online games as they are either way.
- **Where solo battles run** takes the place of that switch from DefiladeSE 1.3.0 on. By default a solo battle runs in two processes if every mod that is on says it works that way, which keeps the picture smoother in big battles and needs a lot more memory. Otherwise it runs in one, and the manager lists the mods that don't say it. That is no fault of those mods: most were made before DefiladeSE asked.
- **Show the Mods button in the game** is the small button DefiladeSE adds to the screen. F9 works without it.

### Put back saves

Each time you choose **Play with mods**, the manager first copies your campaign, saved battles and Defilade's own settings. If a mod spoils them, close the game, open the options menu and choose **Put back saves**. You can pick a copy, and choose what to put back. Only the campaign is ticked at first.

It shows when your campaign and battles were last saved and how far back you would go, because this also undoes what you saved without mods since then. What you had is copied first, so you can come back to it the same way. Mods and their settings aren't changed.

Files the manager doesn't know, such as those of a newer Defilade or of a mod, are copied too. They have their own box that names them, and are left alone unless you tick it.

The last 20 different copies are kept, usually about 5 MB in all without saved battles. A saved battle takes about 20 MB, and one that hasn't changed is stored once for all copies. Battles can take up to 500 MB together, and files the manager doesn't know up to 100 MB. When that is full, the ones saved last are kept. What putting back a copy replaced or took out comes on top, and stays as long as the copy made at that moment. The manager tells you when it leaves out a battle, and putting back a copy never removes or replaces a battle that was left out of it. Every stored file is checked before it is used. Recordings and logs aren't copied. If the copy can't be made, for example because the disk is full, the manager says why and asks whether to start without one. A file it doesn't know and can't read doesn't stop the game. The manager names it, and leaves it alone when you put back saves.

This protects against mistakes, not against a mod that means harm. Such a mod could delete the copies too.

### Updates

When it opens, and when you add or remove a mod, the manager asks Nexus Mods whether your mods and DefiladeSE have newer files. You don't need an account for this. It sends the Nexus page numbers of your mods, and nothing about you. For a list you paste, it also sends the page numbers of the mods you still need, to tell you if one of those pages is closed. **Get update** opens the downloads on the mod's page. Choose **Manual download** there, and add the new file the same way.

The same check tells you when Nexus Mods took a mod you have down:

- **Staff removed it**, or are looking into it. The manager can't see why. It can be for breaking a rule as well as for being harmful.
- **The virus scan flagged the file you have**, so nobody can download it for now. This happens to harmless mods too.
- **The author removed or hid it.** This is only mentioned in the mod's details.

Nothing is turned off for you. Choose **Turn off**, or **Hide warning** in the mod's details to keep using it. Turning a mod off doesn't undo what it already did.

The manager learns which page a mod is from by the name of the file you add, so don't rename downloads. For a mod it doesn't recognise, or one you put in the folder yourself, add the file again. Everything else about the mod still works without this.

DefiladeSE works the same way, and keeps your settings.

The manager also looks for a newer version of itself, and does so again during a game if you use [modded lobbies](#modded-lobbies-experimental). It never downloads or installs anything by itself.

If you got it from GitHub with the Windows installer, the Mac disk image or the AppImage, an **Update** button shows up at the bottom of the window. Press it, and the manager downloads the same kind of file from the [Releases page](https://github.com/NotInTheBand/Defilade-Mod-Manager/releases), compares it with the checksum GitHub gives for it, installs it and opens again. Close Defilade first. The old version is kept until the new one has opened, and comes back if that fails. The checksum shows that you got the file from our page undamaged. The builds aren't signed yet, so it can't show more than that.

The download from Nexus Mods doesn't install anything itself, because the rules there don't allow it. Its **Update** button shows the steps, opens the page, and links to the version from GitHub. Everyone else gets a link to the page with the new version. The download from GitHub asks both Nexus Mods and GitHub, and says which one has the newer version. The download from Nexus Mods only asks Nexus Mods.

To stop all of this, open **Options** and untick **Look for updates by itself**. **Check everything**, next to it, still looks when you ask. If a check fails, everything else keeps working.

**Options**, then **What's new**, lists what changed in each version. The same list is in [CHANGELOG.md](CHANGELOG.md).

### After an update of Defilade

The first time you play with mods after an update, a small helper mod called `dmm_names` writes down at the main menu which names mods can use in the game. The manager keeps that list on your computer, compares it with the one from before the update, and removes the helper. If a mod that is on uses something that is gone or works differently, the manager says so and shows what. **Copy for the authors** makes a text to send along when you report it.

This compares names, so it is a hint. A mod it lists can still work, and one it doesn't list can still have trouble. The first list has nothing to be compared with, so this starts with the second version of Defilade you play. The helper does nothing in an online game.

### Make your own mods

Open the options and tick **Show tools for making mods**. It is off unless you turn it on.

- **Start a mod:** **Add mods**, then **Make a new mod** puts a small working mod in your mods folder. If you keep your mod somewhere else, such as a Git folder, choose **Link my mod's folder**. The game then loads it from there, after the same [check](#what-a-mod-can-do) as any other mod. If you change its place in the load order, that is saved in your own `mod.json`.
- **Log:** press Play in the manager, and everything mods log shows up at the bottom while you play, with the script and line it came from. That includes `print`, `push_error` and mistakes that keep a script from loading. If the game crashes, the last message shows how far your mod got. The log also names the scripts that called the one with the error.
- **Reload:** when you save a `.gd` file of a mod you're working on, the game reloads its mods. **Reload in game** does it by hand, for example after changing a picture. Both do the same as **Reload Mods** in the F9 menu, so other mods reload too. Neither works during an online game. A solo battle that runs in a process of its own keeps the mods as they were, so start a new one to see the change there.
- **Check:** **Check my mods** looks for mistakes without running anything, and pressing Play does so too. It finds things like a misspelled DefiladeSE function or a missing file. Choose your own copy of [Godot 4.7.1](https://godotengine.org/download/archive/4.7.1-stable/) in the log's own options, and it also finds whatever would stop Godot from loading a script.
- **Snapshots:** save a battle once, right away or as soon as there are as many men as you want, and start Defilade straight into it as often as you need. It takes as long as loading the map. Each start plays out a little differently, so compare several. The manager can also start a battle of up to 1,000 men, without reinforcements, and save that. Snapshots only work offline and are kept apart from your own saved battles. A game started from one doesn't touch your campaign, so start Defilade again before you play on in it. An update of Defilade can make old snapshots useless. If a mod gives soldiers, squads or vehicles its own script, Defilade can leave those out of a snapshot. The manager warns about that, and about anything that didn't come back after loading.

  Scripts and AI assistants can do the same, and get an answer in JSON:

  ```
  defilade-mod-manager snapshot make "300 men" --men 300 --close
  defilade-mod-manager snapshot start "300 men" --seconds 60 --close
  ```

  The second starts that battle, runs it for a minute, closes the game and says how fast it ran, how many men were left and what went wrong in the log. `snapshot` without anything behind it lists the rest. Use the name of the program you downloaded, and in PowerShell add `| Out-Host` to see the answer.

- **Look up names:** search the functions, variables, signals and constants of the game's scripts, with their arguments and types, or see what the last update changed. The list is made on your computer, from your own game. The code of the game can't be seen this way.
- **Find hidden mistakes:** the released game doesn't report mistakes in a script that is already running. Calling something that doesn't exist, or using an empty variable, is skipped without a word. Tick **Find hidden mistakes while I play** in the log's own options, and the log names them with their file and line. When the mods reload or the game closes, it also lists the functions that never ran, and the names your mod looked for with care but never found.
- **Notes for an AI assistant:** a button in the details of a mod you're working on puts `AGENTS.md` and `DEFILADE.md` in its folder. Most assistants read that by themselves. It explains how Defilade mods work, lists what your version of DefiladeSE offers, and names what often goes wrong. Files of those names that you wrote yourself are left alone.
- **Guide to Defilade:** [`DEFILADE.md`](crates/dmm-core/developer/game.md) explains how the game is built: its main systems, soldiers and their minds, squads, money, threads, online games, and safe ways to change things. It says how sure each part is. For an AI in a chat, which can't read your files, **Copy the guide to Defilade** in the log's own options puts it on the clipboard.
- **Pack for Nexus Mods:** tick **I'm working on this mod** in the mod's details, then choose this button to save a zip that you can upload yourself. It leaves out hidden files, backups, logs and the notes for an AI assistant that this app made, and test-installs the zip before it saves it. The log lists what to look at first, such as a missing author, a file that may hold your own settings, or what players will be warned about. Nothing is uploaded for you.

Finding hidden mistakes only covers mods you're working on. The manager's helper adds checks to their scripts in memory, and no file changes. Those mods run slower meanwhile, so turn it off to judge how smoothly they run. It pauses in online games. It doesn't see everything, so an empty log doesn't prove that a mod works. Using something that was already removed, such as a dead soldier, can crash the game, so use `is_instance_valid` for things you keep, and log what matters.

If your mod still holds models when the game closes, the log names the variable they are in. Free them in `_exit_tree()`, because DefiladeSE 1.1.3 calls `_mod_unload()` only for a reload or when the mod is turned off.

While developer mode is on, a small helper mod called `dmm_developer` sits in your mods folder. It writes the log and reloads mods, and turning developer mode off removes it. The same goes for `dmm_snapshots`, which takes and starts snapshots. The snapshots themselves stay in `battle_snapshots`, beside your mods folder.

### Linux and Steam Deck

The manager runs natively and manages the Windows version of the game that Steam runs through Proton. It looks for Steam in the usual places, including Flatpak and Snap.

While you play, DefiladeSE's file sits next to `Defilade.exe`, where Proton should load it with no launch options. This hasn't been tested yet, so please report how it goes.

### Mac

The manager installs the Mac version of DefiladeSE. While you play with mods, its file replaces one inside `Defilade.app`. When the game closes, the app goes back to exactly how Steam installed it. In the game, press **fn+F9** if F9 alone does nothing.

This hasn't been tried with the real game yet, so please report how it goes. macOS may get in the way:

- If it stops the manager from changing Defilade, open System Settings, then Privacy & Security, then App Management, and allow Defilade Mod Management.
- If it blocks Defilade itself, open Privacy & Security and choose Open Anyway.
- If the manager says this copy of Defilade only loads files from its own developer, use the Terminal command in the Mac instructions on DefiladeSE's page. It signs the game again on your Mac. Steam's Verify integrity of game files undoes it.

## Game data

The **Game data** tab shows the numbers behind Defilade, for people who make mods or want to know how something works. Press **Turn on and play** there. A small helper mod called `dmm_numbers` then reads them from your running game: a few seconds after the main menu appears, and once more in your first battle against the computer, because the kind of match changes some prices, ranges and damage. It does nothing in matches with other players, changes nothing in the game, and is removed when the game closes. Everything stays on your PC.

- **Tables** of soldiers, ranks, squads, vehicles, guns, artillery, explosions, prices, buildings and factions. Click a unit for everything about it.
- **Curves** over distance, speed or height, such as the chance to hit or a shell's time in the air. The game's own functions give the answers. Where the game has none that can be asked, as for damage by distance, the page says that we worked it out.
- **All values** of every script, with a search.
- **How it works** explains in words how the numbers belong together. We wrote these texts, so an update can make them wrong. Each says which version it was read in, and warns you when a script it is about has changed. If you began to use this after an update, it can only say that it doesn't know.
- **What changed** compares with the numbers from before the last update of Defilade, with the time before (such as without one of your mods), or a battle with the main menu.

Because they come from the running game, the numbers include what your mods change. The page and the exports say which mods were on. Turn your mods off once if you want to see the game's own.

**Save as web page** makes one file that works in any browser, with search and charts. **Save as CSV** makes a folder with a file for each table and curve, for spreadsheets.

**Use with AI** gives you the lines that connect a program such as Claude, through the Model Context Protocol. The manager then answers its questions about the same numbers. It only reads, and the window doesn't have to be open. Scripts can ask the same:

```
defilade-mod-manager numbers list
defilade-mod-manager numbers sheet id=vehicles rows=[TANK]
defilade-mod-manager numbers find text="grenade lethal"
defilade-mod-manager numbers csv <folder>
```

`numbers` without anything behind it lists the rest. Use the name of the program you downloaded.

This was tried in Defilade v0.1.277 on Windows, in three battles against the computer (December 2026). It hasn't been tried in a match with other players, on Mac, or with a real AI program.

## Where files go

| Folder | What's in it |
| --- | --- |
| `mods` | Mods that are on |
| `mods/dmm_keys` | The helper for keys you moved, if there are any. It goes away when you undo them. |
| `mods_disabled` | Mods you turned off |
| `mods_removed` | Mods you removed, and old versions replaced by an update. The manager can put them back. Delete it whenever you like. |
| `saves_backup` | Copies of your campaign, saved battles and game settings |

On Windows and Linux these are in the game folder. On Mac they are in `~/Library/Application Support/Godot/app_userdata/Defilade`. The manager also lists mods from the other folder that DefiladeSE reads on each system.

To remove DefiladeSE on Windows or Linux, close the game, open the manager once, then delete `mods/DefiladeSE` and `libsentry_orig.dll` from the game folder. On Mac, do the same with `mods/DefiladeSE` in the folder above. Nothing is left inside `Defilade.app`.

## Not supported yet

- Archives with a password, `.rar` files split into parts, and a few rare `.7z` compression methods. Unpack them and zip the mod's folder.
- Mods with their own installer, or without a `mod.json`.
- Downloading from Nexus Mods inside the app.

## Build it

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) and [Tauri's system requirements](https://tauri.app/start/prerequisites/).

```sh
npm install
npm run dev     # run the app
npm test        # test the mod handling
npm run build   # make an installer for your system
```

### Make a release

1. Set `version` in `Cargo.toml` to the plain number players will see, such as `0.6.0`. A version with a test label, such as `0.6.0-test.1`, is refused. Run `cargo check` so `Cargo.lock` follows, add the date to that version in `CHANGELOG.md`, and update `.github/release-notes.md`. Push it all to `main`.
2. On the Actions page, open **Build**, choose **Run workflow**, tick **Make a draft release** and run it.
3. When it finishes, check the draft on the Releases page and publish it. Nobody else can see it until then.
4. Set `version` to the next one with a test label, such as `0.6.1-test.1`.

## Licence

Copyright (C) 2026 NotInTheBand. This program is free software under the [GNU General Public License, version 3](LICENSE). You can use, change and share it, as long as versions you share stay under the same licence and come with their source. It comes without any warranty. The licences of the software it is built from are in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt), which comes with every download.
