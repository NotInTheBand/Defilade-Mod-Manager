# Defilade Mod Manager

A small desktop app that installs and manages mods for [Defilade](https://store.steampowered.com/app/5246700/Defilade/) on Windows, Mac and Linux. It is an unofficial community project.

**Status: early (0.1.0).** Back up your saves before modding. Only the Windows version has been run by hand so far. The Mac and Linux versions are built and tested automatically, but nobody has tried them with the game yet.

## What it does

- Finds Defilade in any Steam library, or lets you choose the folder.
- Installs mods from the `.zip` files you download, including updates to mods you already have.
- Turns mods on and off, and removes them.
- Installs Defilade Script Extender (DefiladeSE), which most mods need, and warns you when a game update has switched it off.
- Shows when a mod needs another mod that is missing or off.
- Starts the game through Steam.

It never changes `Defilade.exe` or `Defilade.pck`.

## Get it

There is no release yet. For a test build, open the newest successful run on the [Actions page](https://github.com/NotInTheBand/Defilade-Mod-Manager/actions) while signed in to GitHub, and download the file for your system under Artifacts. The builds aren't signed, so Windows and Mac will warn you before opening them.

## Use it

1. Start Defilade once, then quit it.
2. Download [DefiladeSE](https://www.nexusmods.com/defilade/mods/3) as a `.zip` with Manual Download. Don't unpack it.
3. In the manager, choose **Install from .zip** and pick that file.
4. Install other mods the same way.
5. Choose **Play**, then press **F9** in the game to see your mods and their settings.

Close the game before you change mods. The game reads them when it starts, and DefiladeSE can overwrite changes made while it is running.

Mods are scripts that run with the same access to your computer as the game. Only install ones you trust.

### After a game update

Steam puts back a file that DefiladeSE replaces, so mods stop loading. The manager shows a notice when this happens. Install the DefiladeSE `.zip` again to fix it.

### Linux and Steam Deck

The manager runs natively and manages the Windows version of the game that Steam runs through Proton. It looks for Steam in the usual places, including Flatpak and Snap.

DefiladeSE's file sits next to `Defilade.exe`, where Proton should load it with no launch options. This hasn't been tested yet, so please report how it goes.

### Mac

You can manage mods, but DefiladeSE itself has to be installed by hand for now. Its Nexus Mods page has a Mac version with instructions.

## Where files go

| Folder | What's in it |
| --- | --- |
| `mods` | Mods that are on |
| `mods_disabled` | Mods you turned off |
| `mods_removed` | Mods you removed, and old versions replaced by an update. Delete it whenever you like. |

On Windows and Linux these are in the game folder. On Mac they are in `~/Library/Application Support/Godot/app_userdata/Defilade`. The manager also lists mods from the other folder that DefiladeSE reads on each system.

To undo DefiladeSE on Windows or Linux, delete `mods/DefiladeSE`, then use **Verify integrity of game files** in Steam.

## Not supported yet

- `.7z` and `.rar` files. Unpack them and zip the mod's folder.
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
