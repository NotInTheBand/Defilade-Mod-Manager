# Changelog

Only versions that players could download are listed, newest first. The manager shows this file under **Options**, **What's new**. A version starts with `## 1.2.3`, with `(2026-12-31)` after it once it is out, and each change is one line.

## 0.6.3

- **Modded lobbies are now on by default**, also if you had them off in 0.6.2. Modded Multiplayer is in Defilade's main menu, and everybody in a lobby is asked whether mods may be on. Others in a lobby with you can see which mods you have on. Still experimental. To turn it off, untick **Allow Multiplayer Mods** under **Options**.
- **Mod inspector**: press F6 in a game started with **Play** to see all your mods, and a page for each with what it changes, clashes, warnings and settings. At the main menu you can turn mods on and off there too. It hasn't been tried in a lobby yet.
- **Edit** your scenarios for The Scenario Box from the **Scenarios** tab: in Defilade, where the editor opens by itself, or without the game in the World Editor, a program of its own that isn't out yet. Scenarios made by others open as a copy.
- When you add a mod that needs others you don't have, a window names them right away and opens their pages on Nexus Mods. If its author didn't say where they are, you get a search instead.
- The manager tells you when a mod needs a newer version of another one than you have. A mod's details now list all the mods it needs.
- For people who make mods: say in `mod.json` where the mods that yours needs are found, and the oldest versions that work. The guide is `docs/needed-mods.md` on our GitHub page.
- Modded Multiplayer: if two sides in a lobby have the same army, the second one is now called **Blue II**, for example, as in the match.
- Fixed: a mod could keep saying **Update available** although you had the update, if you unpacked it over the old one by hand, or if the author brought it out as another mod. Open the mod to see why the manager isn't sure.
- Fixed: after you took a mod out while Defilade ran, the manager could say that it left the sound volume changed although it hadn't, for example with Warhammer 40K.

## 0.6.2 (2026-12-28)

- Scenarios for The Scenario Box install like any mod, and are marked as an addon for it. Open one to see how many scenarios it adds. The manager says when The Scenario Box is missing or older than the version they were made with.
- **Modded Multiplayer**, experimental: a new entry in Defilade's main menu with a list of lobbies that are played with mods. See which mods each lobby has and which you still need, and host your own with the game's modes, maps and settings. Turn it on under **Options**. The menu hasn't been tried with other players yet, so expect faults and tell us about them.
- **Get missing mods**, for a lobby you chose or are in: the game hands the list to the manager, which helps you download them and can start Defilade again right into that lobby. Nothing is downloaded or turned on by itself. Experimental too, and not tried with a real lobby yet.
- Mods that hold back online can run in full if everyone in the lobby agrees, also in normal lobbies. Players without the manager are asked in the chat. Part of the same switch, and experimental too.
- With that switch on, everybody in a lobby with you can see which mods you have on and their versions. All managers there have to be the same version.
- Modded lobbies pause while an update of the manager is out, or if it couldn't check for one. So with the switch on, the manager also looks for a newer version of itself about every 20 minutes while you play. A message in the game says why it pauses and what to do. Defilade's own multiplayer goes on as always.
- In the download from Nexus Mods, an **Update** button shows how to get a new version and takes you to its page.
- Join our Discord with the button beside **Play**.
- For people who make mods: one line in `mod.json` tells players how your mod works in such lobbies, or keeps it out of them.
- For people who make mods: a new tab, **Game data**, reads the numbers behind Defilade from your own game, such as units, guns, explosions, artillery and prices. Search them, look at curves, see what an update changed, and save it all as a web page or as tables. AI programs can ask for the same numbers. It's off until you turn it on in the tab.
- Fixed: after taking a mod out of the running game, the manager named sound channels of other mods as left behind.
- Fixed: the check of a mod said "Has code that takes too long to check" about some ordinary mods with long lists in their code.
- Fixed: now and then the manager missed a press on a button, because it redrew its window at that moment.
- Fixed: when you ticked several mods quickly, one after the other, some ticks were lost.
- Fixed: mods you chose to add were gone if Defilade turned out to be running. They now stay on offer until you close it.

## 0.6.1 (2026-12-27)

- Ready for Defilade v0.1.275, which can get a solo battle ready while you are still choosing it. Mods and settings you change in that moment count too.
- Turn on a mod while Defilade is running, without a restart: at the main menu, or in a lobby before the match starts. The mods it needs come with it. In a battle, the manager offers to load it once the battle is over. Most mods then count from your next battle.
- Take a mod out of the running game the same way. It puts back some of what a mod forgets to undo, and tells you if it finds something that is left.
- Mods you turn on during a game take their usual place in the load order if they change the same thing as others. If one of them can't be moved while Defilade runs, the manager says so and suggests a restart.
- Add mods you just downloaded while Defilade is running, and update most mods without a restart. A mod that replaces files of the game is updated once Defilade is closed. If the game can't load the new version, you get your old one back.
- Choose another preset or paste a list of mods while Defilade is running. You see which mods to get, which you can load right away and which need a restart. Mods you loaded for a list don't slip into your own preset.
- See which mods are on but couldn't start in the running game, with the reason, and try them again.
- Change mod settings while Defilade is running, if you started it with **Play**.
- A new tab, **Mod pages**, shows the settings of all your mods in one place. Find any setting by name, undo what you changed, or go back to a mod's defaults.
- Mods can bring their own page for that tab, with numbers, tables and buttons. Pages only hold data, so a mod can't run anything in the manager.
- Coloured tags beside your mods show how each one is limited, such as **Limited online** or **One process**. Point at one to read what it means and whether you can change it.
- New mods start turned off, so you choose when to turn them on. Updating a mod leaves it on or off as it was.
- Select several mods with Ctrl+click, Shift+click or Ctrl+A, and turn them on or off together. The box at the top of the list does it for all of them.
- Turning on a mod also turns on the mods it needs, if you have them.
- **Add mods** lists new mods and updates from your Downloads folder, so you can add them without looking for the files.
- Get all mods a preset or a list still needs from one window. It opens each page in turn, finds the files in your Downloads folder and ticks the mods off. It also says when a mod can't be downloaded any more, when a download is damaged, and when you have another version than the list.
- Got a mod list on Discord? Copy it and press Ctrl+V in the manager. A newer list from the same friend can replace the earlier one.
- Save a preset with its own mod settings, so "Hard" and "With friends" can use the same mods with different options. Your other presets keep sharing theirs.
- Switch presets without losing changes: the manager offers to save them first. "Undo changes" in the preset menu goes back to what you saved.
- Put back a mod you removed, or go back to the version you had before an update. Look for **Put back a mod** in Options.
- Type a number to move a mod in the load order, instead of dragging it past every other mod.
- A mod that clashes says with which mod and over what when you open it. If neither mod has a setting for it, you can turn one of them off right there.
- Mods that you put into the game's folder yourself, and that the manager can't read, are now named even if Defilade may still load them. You can turn them off from there.
- Starting out is clearer: until you have a mod, the window shows the four steps to playing with mods and ticks them off. It also helps you find Defilade's folder.
- **Get update** and **Get DefiladeSE** open the page at its downloads, and the manager says what to do there. **Find it** searches Nexus Mods for a mod that is missing.
- A picture shows while Defilade starts, and tells you if Steam is updating the game or if it didn't open. You can turn it off in Options.
- If Steam doesn't start Defilade, press **Play** again after a few seconds. Before, that could take five minutes.
- Opening the manager twice brings up the window you already have. If you close it while you play with mods, it comes back as you left it.
- Update the manager with one button. If you got it from GitHub, press **Update** when a new version is out. It never updates by itself, and if the new version doesn't start, you get your old one back.
- The check of a mod's files goes through its scripts step by step, without running them. It finds more, such as changing other mods or sending your files away, names the website, program or folder where it can, and says when it couldn't read something.
- Get a warning before you add a mod that can ask for a password or show a sign-in. Neither Defilade nor the manager ever asks for the password of an account during a game.
- Get a warning when a mod has a name that is easy to mistake for Defilade or a mod you have, such as "DefiIade" with a capital i.
- See what an update changes before it replaces your copy. You are asked again if it reaches another website, program or folder, or comes from another Nexus Mods page.
- Switching to a preset asks once about all mods in it whose warnings you haven't accepted yet, and says what they can do.
- Get told when Nexus Mods staff remove a mod you have, or when its virus scan flags the file you installed.
- Your mods are checked again after each game. If they were changed while you played, the report says so, and you can put them back with one click.
- That report also tells you when new program files turned up next to Defilade, or when something was set to start by itself with your computer.
- The warnings you accepted stay as you left them while you play.
- Fewer false warnings about files outside the game's folders.
- Stop a frozen game from the manager. After a crash or a stop, see which mods are new since your last good game, and play without them.
- See which of your mods use something that an update of Defilade removed or changed.
- Some mods could crash Defilade while it closed, because they left models behind. The manager now clears those away first.
- With DefiladeSE 1.3.0 or newer, choose in Options whether solo battles run in one or two processes, and see which of your mods keep them in one. The report on your last game then also covers mistakes that mods made in the battle's own process.
- That report also says when a solo battle couldn't run in two processes, and finds crashes in very long logs.
- Going back to vanilla after a game with mods is more reliable, also when you shut down your computer or uninstall the manager on Windows while you play.
- When Defilade starts or runs without your mods, the manager says so and why.
- If your saves can't be copied, for example because the disk is full, you can choose to start Defilade without a copy.
- **Put back saves** is more reliable, and keeps what it replaced or took out for longer.
- Defilade's replays and clips are no longer copied with your saves, which saves room and time. Putting back saves leaves them alone.
- When the disk is full or another program uses a file, the manager says so in plain words. Switching presets or updating DefiladeSE then goes back to how it was, instead of stopping halfway.
- If Defilade's folder is gone, for example because its drive isn't connected, the manager says where it was instead of starting from zero.
- Ready for The Scenario Box, our scenario mod that isn't out yet: with it, a **Scenarios** tab shows your scenarios, the mods each one needs, and the open lobbies the game saw last.
- Developer mode can find mistakes that Defilade itself never reports. Turn on "Find hidden mistakes" in the log's options, play with your mod, and the log names the file and line.
- Developer mode can look up the functions, variables, signals and constants mods can use in the game.
- Developer mode can save a battle as a snapshot and start Defilade straight into it, to test a mod. Scripts and AI assistants can do that too.
- Developer mode can write notes for an AI assistant into your mod's folder, with a guide to how Defilade is built. You can also copy the guide and paste it into a chat.
- Developer mode can pack your mod into a zip for Nexus Mods, and tells you what to look at before you upload it.
- Fixed: if you have two copies of a mod, an update now goes to the one that is turned on.
- Checking for updates and showing very large or unusual mods is more reliable, and so is developer mode's check for mistakes in scripts. It no longer lists parts of your own mod as possible mistakes.
- Defilade now uses F10, Home, Page Up and Page Down itself, so the manager no longer offers them when two mods clash over a key. If a mod is on one of them, it tells you.
- DefiladeSE 1.3.0, 1.3.1 and 1.3.2 can be added without a question about their program file.
- Your options stay as they are when another program, such as a virus scanner, holds on to their file for a moment.

## 0.6.0 (2026-12-22)

- Mac and Linux versions to download, including Steam Deck. Nobody has tried them with the real game yet, so please report how it goes.
- Add a whole folder of mods at once, or drag files and folders onto the window.
- See duplicates, older versions and files that can't be installed before anything is added.
- Get a warning before you add or turn on a mod that can do things outside the game, such as going online or starting other programs.
- Copy a preset as text for Discord, and make a preset from a list someone posted.
- Presets keep a place for mods you don't have yet, and show which ones to download.
- Undo damage to your saves: your campaign, saved battles and game settings are copied before each game with mods, and you can choose which to put back.
- See mods that clash over a key or a value, and change just that part. You can undo each change.
- Change two DefiladeSE switches in Options: whether mods can change solo battles, and the Mods button in the game.
- Get told when a newer version of this manager is out, and where to download it.
- The Nexus Mods download now also checks for updates to your mods and DefiladeSE. You can turn all update checks off in Options.
- Read what changed in each version of the manager.
- See why a mod didn't load or the game crashed, copy a report for the mod's author, and get told when Defilade was updated.
- That report also catches crashes that leave nothing in the game's logs, such as one while the game is closing.
- Developer mode, for people who make mods: a live log, a check for mistakes in scripts, and mods that reload when you save. Turn it on in Options.
- Fixed: with 0.5.0 on Windows, the game could start without your mods after you pressed Play.
- Going back to vanilla after a game with mods is more reliable, also when the disk is full or files were moved or deleted. The manager checks the game's files before putting them back.
- Fixed: damaged presets no longer leave you stuck. The manager offers to start over and keeps the old file.
- Fixed: a mod that asks to load last of all can now be moved up in the load order.
- Fixed: switching presets no longer stops halfway when you have two copies of a mod.
- A mod with an odd or endless name or description can no longer garble or freeze the window.
- Archives made to freeze the manager or fill your disk with folders are refused, and a mod that can't be added completely no longer leaves a part of itself behind.
- A new app icon that matches the picture on Nexus Mods.

## 0.5.0 (2026-12-21)

- The first public version.
- Install mods from .zip, .7z and .rar files, turn them on and off, and remove them.
- Install Defilade Script Extender (DefiladeSE), which most mods need.
- Play with mods from the manager, while starting from Steam stays vanilla.
- Save presets to switch between mod lists.
- Change the load order and the mods' own settings.
- See each mod's author, version and Nexus Mods page, and which mods it still needs.
