Defilade Mod Management installs and manages mods for [Defilade](https://store.steampowered.com/app/5246700/Defilade/). It is an unofficial community project, and this is an early version, so back up your saves before modding.

**Mac and Linux, including Steam Deck, haven't been tried with the real game yet.** The Mac and Linux versions install and open on test computers, but only the Windows version has been used to play. If you try one of the others, please [report how it goes](https://github.com/NotInTheBand/Defilade-Mod-Manager/issues).

## Download

| System | File |
| --- | --- |
| Windows | `Defilade-Mod-Management-{{version}}-windows-setup.exe` |
| Mac (Apple silicon and Intel) | `Defilade-Mod-Management-{{version}}-mac.dmg` |
| Steam Deck and most Linux systems | `Defilade-Mod-Management-{{version}}-linux.AppImage` |
| Ubuntu, Debian and similar | `Defilade-Mod-Management-{{version}}-linux.deb` |

Your system may warn you the first time you open a new version:

- **Windows:** if SmartScreen appears, choose **More info**, then **Run anyway**.
- **Mac:** drag the app to Applications and try to open it. Then go to **System Settings > Privacy & Security**, scroll down and choose **Open Anyway**.
- **Linux AppImage:** allow the file to run as a program in its properties, or use `chmod +x`.

If you use the `.zip` version from Nexus Mods on Windows, delete that program after you install this one. Your mods, presets and settings stay.

## New since 0.6.1

- **Modded Multiplayer (experimental).** A new entry in Defilade's main menu lists lobbies that are played with mods. See which mods each one has and which you still need, or host your own with the game's modes, maps and settings.
- **Mods in lobbies, if everyone agrees (experimental).** Many mods hold back online. If everybody in a lobby says yes, they run in full. One no keeps them off.
- **Scenarios for The Scenario Box** install like any mod. That mod isn't out yet.
- **Game data**, a tab for people who make mods: the numbers behind Defilade, read from your own game.
- **Join our Discord** with the button beside **Play**.

Both experimental parts are now on by default. To turn them off, untick **Allow Multiplayer Mods** under **Options**. **The new menu has only been tried by one person alone, never with other players**, so expect faults and [tell us](https://github.com/NotInTheBand/Defilade-Mod-Manager/issues) about them. With the switch on, everybody in a lobby with you can see which mods you have on. Modded lobbies need the newest manager on every PC, so they pause while an update is out. Defilade's own multiplayer isn't affected.

**Updating:** in 0.6.1 from here, close Defilade and press **Update** at the bottom of the window. The `.deb` and older versions have to be installed by hand.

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
- Finds and hosts lobbies with mods, if you turn that on (experimental).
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

When it opens, the manager asks Nexus Mods and GitHub if there are newer versions of itself, DefiladeSE and your mods. It asks Nexus Mods again when you add or remove a mod. It sends Nexus Mods the page numbers of your mods and the manager's own version, and nothing about you. For a list you paste, it also sends the page numbers of the mods you still need. With **Allow Multiplayer Mods** on, it looks for a newer version of itself about every 20 minutes during a game. It never downloads or installs anything by itself: a new version of the manager is only installed when you press **Update**. To turn this off, open **Options** and untick **Look for updates by itself**.

`SHA256SUMS.txt` lists checksums, if you want to check a download.

Free software under the [GPL 3.0](https://github.com/NotInTheBand/Defilade-Mod-Manager/blob/v{{version}}/LICENSE).
