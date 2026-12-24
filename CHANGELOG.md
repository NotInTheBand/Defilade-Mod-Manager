# Changelog

Only versions that players could download are listed, newest first. The manager shows this file under **Options**, **What's new**. A version starts with `## 1.2.3`, with `(2026-12-31)` after it once it is out, and each change is one line.

## 0.6.1

- New mods start turned off, so you choose when to turn them on. Updating a mod leaves it on or off as it was.
- Select several mods with Ctrl+click, Shift+click or Ctrl+A, and turn them on or off together. The box at the top of the list does it for all of them.
- Get told when Nexus Mods staff remove a mod you have, or when its virus scan flags the file you installed.
- See what an update changes before it replaces your copy, and get a warning if it comes from another Nexus Mods page.
- Stop a frozen game from the manager. After a crash or a stop, see which mods are new since your last good game, and play without them.
- The report on your last game with mods tells you when new program files turned up next to Defilade, and can move them out.
- Get a warning before you add a mod that can ask for a password or show a sign-in. Neither Defilade nor the manager ever asks for the password of an account during a game.
- Get told when your mods were changed while you played, and put them back with one click. A bad mod can hide in another one that way.
- Defilade goes back to how it was before you played in more cases where something got in the way of that, and the report on your last game tells you more often when its files were changed.
- The manager puts back which mod warnings you accepted if something changes that while you play, and tells you.
- Checking mods for updates no longer fails for all of them when Nexus Mods can't answer for one.
- Get told when something was set to start by itself with your computer while you played.
- See which of your mods use something that an update of Defilade removed or changed.
- Load a mod that is off while Defilade is running, without a restart. At the main menu, or in a lobby before the match starts, turn it on in the list or press **Load now** in its details, and the mods it needs come with it. In a battle, the manager offers to load it as soon as the battle is over. Most mods then count from your next battle.
- Take a mod out while Defilade is running, at the main menu or in a lobby before the match starts. The manager tells you if it finds something the mod left behind.
- See which mods are on but couldn't start in the running game, with the reason, and try them again without a restart.
- Add mods you just downloaded while Defilade is running, and load them right away. A mod that is running can be updated without a restart, too, at the main menu or in a lobby before the match starts. In a battle, the new version waits until it is over. A mod that replaces files of the game is updated once Defilade is closed.
- If Steam doesn't start Defilade, press **Play** again after a few seconds. Before, that could take five minutes.
- Paste a list of mods while Defilade is running. It is kept as a preset, and you see which mods to get, which you can load right away and which need a restart.
- Choose another preset while Defilade is running, and load or take out what differs without a restart.
- Developer mode: look up the functions, variables, signals and constants mods can use in the game.
- Developer mode can find mistakes that Defilade itself never reports. Turn on "Find hidden mistakes" in the log's options, play with your mod, and the log names the file and line.
- Developer mode can write notes for an AI assistant into your mod's folder, with what works in DefiladeSE and what to avoid.
- Those notes come with a guide to how Defilade is built, for AI assistants and for people. You can also copy it from the log's options and paste it into a chat.
- Developer mode is stricter about never running a script while it checks it.
- A new tab, **Mod pages**, shows the settings of all your mods in one place. Find any setting by name, undo what you changed, or go back to a mod's defaults.
- Mods can bring their own page for that tab, with numbers, tables and buttons. It comes with the mod's zip, and removing the mod removes it. Pages only hold data, so a mod can't run anything in the manager. The page and its warnings are marked as coming from the mod.
- Change mod settings while Defilade is running, if you started it with **Play**.
- Fixed: a mod with a huge script or an endless setting name could freeze the manager or bury its window.
- Save a battle as a snapshot and start Defilade straight into it, to test a mod (developer mode). It can also start a battle of the size you choose and save that.
- Take and start snapshots from a script or an AI assistant.
- With The Scenario Box installed: the **Scenarios** tab shows your scenarios and the mods each one needs. It turns those on and starts the game with that scenario chosen.
- Scenarios you added on The Scenario Box's own page in the game show up in that tab too.
- In the same tab, see the open lobbies of The Scenario Box as the game saw them last, which mods each one needs, and which scenarios are popular right now.
- A picture shows while Defilade starts, and tells you if the game didn't open. You can turn it off in Options.
- The check of a mod's files goes through its scripts step by step, without running them. It finds more tricks, such as changing other mods or sending your files away, and names the website, program or folder.
- The check asks you about a mod if it couldn't read a line of its scripts, because it may have missed something there.
- A mod that only searches a text for backslashes is no longer said to use files outside the game's folders.
- Get asked again when an update of a mod you trust reaches another website, program or folder.
- "I trust this mod" counts only for what the manager showed you. If the mod changed since then, you get to look again first. Your mods are also checked again after each game.
- Switching to a preset asks once about all mods in it whose warnings you haven't accepted yet, and says what they can do.
- Get a warning when a mod has a name that is easy to mistake for Defilade or a mod you have, such as "DefiIade" with a capital i.
- Update the manager with one button. If you got it from GitHub, press Update when a new version is out. It never updates by itself, and if the new version doesn't start, you get your old one back.
- Some mods could crash Defilade while it closed, because they left models behind. The manager now clears those away first.
- Developer mode can pack your mod into a zip for Nexus Mods, and tells you what to look at before you upload it.
- Turning on a mod also turns on the mods it needs, if you have them.
- **Get update** and **Get DefiladeSE** open the page at its downloads, and the manager says what to do there. **Find it** searches Nexus Mods for a mod that is missing.
- Starting out is clearer: until you have a mod, the window shows the four steps to playing with mods and ticks them off. It also says where to find Defilade's folder. Choosing Steam's folder or a folder inside the game works too.
- Choosing mod files starts in your Downloads folder, and later in the folder you used last.
- When Defilade starts or runs without your mods, the manager says so and why.
- Switch presets without losing changes: the manager offers to save them first. "Undo changes" in the preset menu goes back to what you saved.
- Got a mod list on Discord? Copy it and press Ctrl+V in the manager. When a preset needs several downloads, Next goes through them one by one.
- Type a number to move a mod in the load order, instead of dragging it past every other mod.
- A mod that clashes says with which mod and over what when you open it. If neither mod has a setting for it, you can turn one of them off right there.
- Go from a mod to its page with settings and back with one click. Ctrl+F goes to the search box.
- Developer mode remembers whether you closed the log.
- **Add mods** lists new mods and updates from your Downloads folder, so you can add them without looking for the files.
- Put back a mod you removed, or go back to the version you had before an update. Look for **Put back a mod** in Options.
- Save a preset with its own mod settings, so "Hard" and "With friends" can use the same mods with different options. Your other presets keep sharing theirs.
- Get all mods a preset, a scenario or a lobby still needs from one window. It opens each page in turn, finds the files in your Downloads folder, adds them with one click and ticks the mods off. If you close it, **Get mods** at the bottom brings it back.
- That window also tells you when a mod on the list can't be downloaded any more, and when you have another version than the list. While Defilade runs, it can put the right version in the place of the other one without a restart.
- Paste a list you already have as a preset, and the manager offers to switch to it. A newer list from the same friend can replace the earlier one.
- Get every mod of a pasted list with only the Enter key.
- Mods you loaded for a list while playing no longer slip into your own preset. After the game, one press takes them out again.
- When a download has no mod in it, is damaged or is another version than the list has, the manager says so.
- Copying a whole chat with several mod lists takes the last one, and a list still works without its first line.
- Adding a file that your browser hasn't finished says so, instead of calling it broken.
- Fixed: if you have two copies of a mod, an update now goes to the one that is turned on.
- If switching presets or updating DefiladeSE can't finish, for example because another program uses a file, everything goes back to how it was.
- When the disk is full, or something else holds on to a file, the manager says so in plain words and what to do. If the computer goes off while a game with mods starts, no odd mod called "dmm_..." stays behind in your list.
- Shutting down your computer while you play with mods now puts Defilade's own file back first, so the next start from Steam is without mods.
- Uninstalling the manager on Windows puts Defilade's own file back first, and tells you if the game is still open with mods.
- Opening the manager while it updates itself waits for the new version instead of bringing up the old one.
- Press **Play** again right after closing Defilade, or if Steam didn't start it. The manager no longer says that the game is already starting.
- Opening the manager twice brings up the window you already have. If you close it while you play with mods, it comes back as you left it, and you can still add mods to the running game.
- If your saves can't be copied, for example because the disk is full, you can choose to start Defilade without a copy.
- If Defilade's folder is gone, for example because its drive isn't connected, the manager says where it was instead of starting from zero.
- Coloured tags beside your mods show how each one is limited, such as **Limited online** or **One process**. Point at one to read what it means and whether you can change it.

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
