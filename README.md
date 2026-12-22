# Defilade Mod Manager

A small desktop app that installs and manages mods for [Defilade](https://store.steampowered.com/app/5246700/Defilade/) on Windows, Mac and Linux. It is an unofficial community project.

**Status: early (0.2.0).** Back up your saves before modding. Only the Windows version has been run by hand so far. The Mac and Linux versions are built and tested automatically, but nobody has tried them with the game yet.

## What it does

- Finds Defilade in any Steam library, or lets you choose the folder.
- Installs mods from the `.zip`, `.7z` and `.rar` files you download, including updates to mods you already have.
- Turns mods on and off, and removes them.
- Installs Defilade Script Extender (DefiladeSE), which most mods need, and tells you when a newer version is out.
- Shows when a mod needs another mod that is missing or off.
- Starts the game with mods, while starting it from Steam stays vanilla (Windows and Linux).

It never changes `Defilade.exe` or `Defilade.pck`.

## Get it

There is no release yet. For a test build, open the newest successful run on the [Actions page](https://github.com/NotInTheBand/Defilade-Mod-Manager/actions) while signed in to GitHub, and download the file for your system under Artifacts. The builds aren't signed, so Windows and Mac will warn you before opening them.

## Use it

1. Start Defilade once, then quit it.
2. Download [DefiladeSE](https://www.nexusmods.com/defilade/mods/3) as a `.zip` with Manual Download. Don't unpack it.
3. In the manager, choose **Install from .zip** and pick that file.
4. Install other mods the same way.
5. Choose **Play with mods**, then press **F9** in the game to see your mods and their settings.

Close the game before you change mods. The game reads them when it starts, and DefiladeSE can overwrite changes made while it is running.

Mods are scripts that run with the same access to your computer as the game. Only install ones you trust.

### With mods or without

**Play with mods** turns mods on for that run only. Starting Defilade from Steam runs it without them.

The manager does this by putting DefiladeSE's file in the game folder when you press Play, and putting the game's own file back when the game closes. A small background process handles this, so you can close the manager while you play. If the computer shuts down during a modded game, open the manager once before starting from Steam, so it can finish putting things back.

This also applies if you installed DefiladeSE by hand or with Vortex: once you open this manager, starting from Steam runs the game without mods. On Mac, mods still load whichever way you start the game.

### DefiladeSE updates

The manager asks Nexus Mods whether a newer DefiladeSE is out when it opens. You don't need an account for this, and it sends nothing about you or your mods. If there is a newer one, download its `.zip` and install it the same way. Your settings are kept.

### Linux and Steam Deck

The manager runs natively and manages the Windows version of the game that Steam runs through Proton. It looks for Steam in the usual places, including Flatpak and Snap.

While you play, DefiladeSE's file sits next to `Defilade.exe`, where Proton should load it with no launch options. This hasn't been tested yet, so please report how it goes.

### Mac

You can manage mods, but DefiladeSE itself has to be installed by hand for now. Its Nexus Mods page has a Mac version with instructions.

## Where files go

| Folder | What's in it |
| --- | --- |
| `mods` | Mods that are on |
| `mods_disabled` | Mods you turned off |
| `mods_removed` | Mods you removed, and old versions replaced by an update. Delete it whenever you like. |

On Windows and Linux these are in the game folder. On Mac they are in `~/Library/Application Support/Godot/app_userdata/Defilade`. The manager also lists mods from the other folder that DefiladeSE reads on each system.

To remove DefiladeSE on Windows or Linux, close the game, open the manager once, then delete `mods/DefiladeSE` and `libsentry_orig.dll` from the game folder.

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
