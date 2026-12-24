Defilade Mod Management installs and manages mods for [Defilade](https://store.steampowered.com/app/5246700/Defilade/). It is an unofficial community project, and this is an early version, so back up your saves before modding.

**Mac and Linux, including Steam Deck, haven't been tried with the real game yet.** The Mac and Linux versions install and open on test computers, but only the Windows version has been used to play. If you try one of the others, please [report how it goes](https://github.com/NotInTheBand/Defilade-Mod-Manager/issues).

## Download

| System | File |
| --- | --- |
| Windows | `Defilade-Mod-Management-{{version}}-windows-setup.exe` |
| Mac (Apple silicon and Intel) | `Defilade-Mod-Management-{{version}}-mac.dmg` |
| Steam Deck and most Linux systems | `Defilade-Mod-Management-{{version}}-linux.AppImage` |
| Ubuntu, Debian and similar | `Defilade-Mod-Management-{{version}}-linux.deb` |

These builds aren't signed with a paid certificate, so your system may warn you the first time:

- **Windows:** if SmartScreen appears, choose **More info**, then **Run anyway**.
- **Mac:** drag the app to Applications and try to open it. Then go to **System Settings > Privacy & Security**, scroll down and choose **Open Anyway**.
- **Linux AppImage:** allow the file to run as a program in its properties, or use `chmod +x`.

If you use the `.zip` version from Nexus Mods on Windows, delete that program after you install this one. Your mods, presets and settings stay.

## New since 0.6.0

- **Change mods while you play.** Turn mods on, take them out and update them at Defilade's main menu, or in a lobby before the match starts, without a restart. This is new and has hardly been tried in the real game. If something looks odd, restart Defilade.
- **A closer look at mods before you add them.** The check follows a mod's scripts step by step, and warns about password windows and look-alike names.
- **More to go on after a game.** The manager tells you when your mods were changed, or when program files turned up next to Defilade. It can stop a frozen game, and start again without your newest mods.
- **Less work with many mods.** Select several at once, get everything a list needs from one window, and go back to a mod's earlier version.
- **All mod settings in one tab**, and tags that show how each mod is limited.
- **An Update button.** 0.6.0 doesn't have it yet, so install this version by hand once. After that, press **Update** when a new one is out.

New mods now start turned off, so tick the ones you want to play with.

The [changelog](https://github.com/NotInTheBand/Defilade-Mod-Manager/blob/v{{version}}/CHANGELOG.md) lists everything that is new.

## What it does

- Finds Defilade in your Steam libraries.
- Installs mods from the `.zip`, `.7z` and `.rar` files you download, and updates ones you already have.
- Adds a whole folder of mods at once, and points out duplicates before it installs anything.
- Turns mods on and off, one at a time or many at once, and removes them.
- Loads a mod into the running game, or takes it out, at the main menu or in a lobby before the match starts.
- Saves presets, so you can switch between mod lists.
- Shares a preset as text you can post in Discord, and makes a preset from one you paste.
- Changes the order mods load in, and the mods' own settings.
- Shows the settings of all your mods in one tab.
- Installs Defilade Script Extender (DefiladeSE), which most mods need, and tells you when a newer version is out.
- Shows each mod's author, version and Nexus Mods page, and marks the ones with an update.
- Looks through each mod's files, and warns you before you add one that can do things outside the game.
- Shows when a mod needs another mod that is missing or off.
- Points out mods that clash, and lets you change a key or turn off just the part that clashes.
- Tells you which mods didn't load in your last game and why, if the game crashed, and when Defilade was updated since.
- Points out mods that use something an update of Defilade removed or changed.
- Starts the game with mods, while starting it from Steam stays vanilla.
- Copies your campaign, saved battles and game settings before each game with mods, and puts back the ones you choose.
- Has a developer mode for people who make mods, with a live log and a check for mistakes in scripts.
- Tells you when a newer version of the manager is out, installs it when you press **Update**, and shows what changed in each version.

It never changes `Defilade.exe` or `Defilade.pck`.

## Getting started

1. Start Defilade once, then quit it.
2. Download [DefiladeSE](https://www.nexusmods.com/defilade/mods/3) as a `.zip` with Manual Download. Don't unpack it. On Mac, pick the MacOS file under Optional files.
3. In the manager, choose **Add mods** and pick that file. Install other mods the same way.
4. New mods start turned off. Tick the ones you want to play with.
5. Choose **Play with mods**, then press **F9** in the game to see your mods.

Mods are scripts that run with the same access to your computer as the game. Only install ones you trust. The manager warns you about some risky mods, but no warning doesn't mean a mod is safe.

## Internet use

When it opens, the manager asks Nexus Mods and GitHub if there are newer versions of itself, DefiladeSE and your mods. It asks Nexus Mods again when you add or remove a mod. It sends Nexus Mods the page numbers of your mods and the manager's own version, and nothing about you. For a list you paste, it also sends the page numbers of the mods you still need. It never downloads or installs anything by itself: a new version of the manager is only installed when you press **Update**. To turn this off, open **Options** and untick **Look for updates by itself**.

`SHA256SUMS.txt` lists checksums, if you want to check a download.

Free software under the [GPL 3.0](https://github.com/NotInTheBand/Defilade-Mod-Manager/blob/v{{version}}/LICENSE).
