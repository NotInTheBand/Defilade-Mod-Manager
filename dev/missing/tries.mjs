// Tries the window with mods to get (ui/missing.js) as an impatient player would use it, with the
// made-up mods of dev/fake-backend.js. Needs Playwright:
//   node dev/missing/tries.mjs [folder for pictures] [--only=part of a name]
import { spawn } from "node:child_process";
import { createRequire } from "node:module";

const { chromium } = createRequire(import.meta.url)("playwright");
const args = process.argv.slice(2);
const only = args.find((a) => a.startsWith("--only="))?.slice(7) ?? "";
const pictures = args.find((a) => !a.startsWith("--"));
const DOWNLOADS = "C:\\Users\\Sam\\Downloads\\";

const line = (n, id, name, version, page) => `${n}. ${name} | ${version} | ${id} | ${page ? `nexusmods.com/defilade/mods/${page}` : "no link"}`;
const listOf = (title, ...mods) => ["```", `Defilade mod list "${title}": ${mods.length} mods, in load order`, ...mods.map((m, i) => line(i + 1, ...m)), "```"].join("\n");
const SIGHT = ["sight", "Longer Sight Ranges", "0.9.1", 5];
const ROADS = ["roads", "Better Roads", "2.0", 57];
const SMOKE = ["fog", "Thick Fog", "1.3", 61];
const WINTER = ["winter", "Winter Camouflage", "1.1.0", 6]; // 1.2.0 is here, and on.
const NIGHT = ["night", "Night Battles", "0.3.0", 7]; // 0.4.0 is here, and off.
const GONE = ["taken", "Taken Down", "1.0", 66];
const NOWHERE = ["home", "Homemade", "1.0", null];

// The other states of dev/fake-backend.js that some of them begin in.
const begins = {
  "an update in the middle of a battle waits for its end": "battle",
  "changing one's mind in a battle never leaves half of it": "battle",
  "coming back later still shows what is missing": "lobbylacks",
  "the game that started meanwhile counts": "none",
  "lists of the same friend don't pile up": "none",
  "a preset that gets another name or goes": "lobby",
  "only the Enter key": "lobby",
  "somebody new learns that mods need DefiladeSE": "first",
  "another version counts before the game starts, too": "none",
  "the window with snapshots notices that the game started": "none",
  "the way back follows a preset with another name": "lobbylacks",
  "two copies of a mod are one line": "twice",
  "a list doesn't turn on a mod with warnings unasked": "risky",
  "an update asks about the mods that have to come back with it": "lobbyrisky",
};

const tries = {
  "coming back later still shows what is missing": async (t) => {
    await t.click("#lobby-back button >> text=/^Get the/");
    await t.has("#missing-title", "Get the mods for With friends");
    await t.has("#missing-back", "Go back to the lobby");
    t.is(await t.page.$$eval("#missing-list li:not(.got)", (all) => all.length > 0), true);
  },
  "one press adds what was downloaded, and one loads it": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, ROADS, SMOKE));
    await t.use();
    await t.click("#missing-next");
    await t.has("#missing-list", "page opened");
    await t.set("unfinished", 1);
    await t.has("#missing-about", "1 download is still running");
    await t.hasNot("#missing-about", "in your browser");
    await t.page.evaluate(() => { getting.since -= 60000; });
    await t.has("#missing-about", "It may be asking whether to keep the file");
    await t.set("unfinished", 0);
    await t.arrive("roads@2.0", "fog@1.3");
    await t.has("#missing-found", "Add 2 downloads");
    await t.picture("found");
    await t.click("#missing-found");
    await t.confirmReview();
    await t.has("#missing-note", "Added Better Roads, Thick Fog.");
    await t.click("#missing-on");
    await t.has("#missing-about", "All of them are on");
    await t.click("#missing-close");
    await t.hidden("#get-link");
  },
  "lists of the same friend don't pile up": async (t) => {
    const lobbies = () => t.page.evaluate(() => view.presets.list.map((p) => p.name).filter((n) => n.startsWith("Lobby")).join());
    const made = async (list, press) => {
      await t.paste(list);
      await t.page.waitForSelector("#paste-use:enabled");
      await press();
      await t.page.click("#paste-use");
      await t.page.waitForSelector("#paste:not([open])", { state: "attached" });
      await t.page.waitForFunction(() => !document.body.inert);
      await t.page.keyboard.press("Escape");
    };
    await made(listOf("Lobby of Ann", SIGHT), () => t.has("#paste-use", "Make preset"));
    await made(listOf("Lobby of Ann", SIGHT), () => t.has("#paste-use", "Switch to it"));
    await made(listOf("Lobby of Ann", SIGHT, WINTER), async () => {
      await t.picture("earlier-list");
      await t.click("[data-focus='paste instead']");
      await t.has("#paste-notes", "takes the place of the earlier one");
    });
    t.is(await lobbies(), "Lobby of Ann");
    await made(listOf("Lobby of Ann", SIGHT, NIGHT), async () => {});
    t.is(await lobbies(), "Lobby of Ann,Lobby of Ann (2)");
  },
  "a mod that comes in late gets its usual place": async (t) => {
    await t.page.evaluate(async () => { await takeOutNow(view.mods.find((m) => m.id === "sight")); await loadNow(view.mods.find((m) => m.id === "sight")); });
    await t.has("#message-text", "Longer Sight Ranges and Drone Controls Plus started again, so that your mods run in their usual order.");
    await t.picture("in-order");
    await t.goes("#issues", "another order");
    // Somebody switched it off and on in the F9 menu.
    await t.page.evaluate(() => { order = ["drone", "sight"]; return refresh(); });
    await t.has("#issues", "run in another order than after a restart");
    await t.picture("out-of-order");
    await t.click("[data-focus='put-in-order']");
    // First the list, because the message from before says the same.
    await t.goes("#issues", "another order");
    await t.has("#message-text", "started again");
  },
  "one that the game holds on to needs a restart, and the manager only says so": async (t) => {
    await t.page.evaluate(() => { order = ["winter", "tunnel"]; return refresh(); });
    await t.has("#issues", "Rebel Tunnels Rework changes the same things as another mod, and the order can't be put right while Defilade runs. Winter Camouflage brings files");
    await t.picture("needs-restart");
    await t.page.evaluate(() => loadNow(view.mods.find((m) => m.id === "night")));
    await t.has("#message-text", "Night Battles is loaded");
  },
  "a mod of the list needs one that isn't on it": async (t) => {
    await t.page.evaluate(() => { mods.find((m) => m.id === "night").needs = ["lamps"]; return refresh(); });
    await t.paste(listOf("Lobby of Ann", SIGHT, NIGHT.with(2, "0.4.0")));
    await t.use();
    await t.has("#missing-list", "Night Battles needs it, and it isn't on the list");
    await t.has("#missing-next", "Search Nexus Mods");
    await t.hidden("#missing-on");
    await t.has("#missing-list", "Needs lamps");
    await t.picture("needed");
    await t.arrive("lamps@1.0");
    await t.click("#missing-found");
    await t.confirmReview();
    await t.has("#missing-on", "Load 2 mods");
    await t.click("#missing-on");
    await t.has("#missing-note", "Loaded lamps and Night Battles");
    await t.hasNot("#missing-about", "lamps");
  },
  "the newest download isn't always the right one": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, WINTER));
    await t.use();
    await t.arrive("winter@1.3.0");
    await t.has("#missing-list", "You have 1.2.0, the list has 1.1.0, and your download is 1.3.0");
    await t.hidden("#missing-found");
    await t.has("#missing-about", "Old files");
    await t.arrive("winter@1.1.0", "winter@1.3.0");
    await t.has("#missing-list", "the list has 1.1.0, downloaded");
    await t.has("#missing-found", "Add 1 download");
  },
  "the way back follows a preset with another name": async (t) => {
    await t.has("#lobby-back", "the mods of With friends");
    await t.page.click("#preset");
    await t.page.click("[data-focus='rename With friends']");
    await t.page.fill("[data-focus='rename']", "Fridays");
    await t.page.keyboard.press("Enter");
    await t.has("#lobby-back", "the mods of Fridays");
  },
  "a download without a mod is named": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, ROADS));
    await t.use();
    await t.set("noMod", { name: "old pictures.zip", saved: Date.now() / 1000 - 60 });
    await t.page.waitForTimeout(3300);
    await t.click("#missing-next");
    await t.hasNot("#missing-about", "There is no mod in");
    await t.set("noMod", { name: "roads-readme.zip", saved: Date.now() / 1000 + 1 });
    await t.has("#missing-about", "There is no mod in roads-readme.zip, or it is damaged.");
    await t.picture("no-mod");
  },
  "another version counts before the game starts, too": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, WINTER));
    await t.click("#paste-use:enabled", 450);
    await t.has("#missing-list", "You have 1.2.0, the list has 1.1.0");
    await t.click("#missing-next", 450);
    await t.arrive("winter@1.1.0");
    await t.click("#missing-found");
    await t.confirmReview("winter", "1.1.0");
    await t.has("#missing-about", "All of them are here and on.");
  },
  "lists of a lobby that changes a few times leave one preset": async (t) => {
    const before = await t.page.evaluate(() => view.presets.list.length);
    for (const mods of [[SIGHT, ROADS], [SIGHT, ROADS], [SIGHT, ROADS, SMOKE], [SIGHT, SMOKE]]) {
      await t.paste(listOf("Lobby of Ann", ...mods));
      await t.use();
    }
    t.is(await t.page.evaluate(() => view.presets.list.length), before + 1);
  },
  "a lobby's mods don't end up in the player's own preset": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, NIGHT.with(2, "0.4.0")));
    await t.use();
    await t.click("#missing-on");
    await t.has("#missing-note", "Loaded Night Battles");
    await t.click("#missing-close");
    await t.page.evaluate(() => { closeGame(); return refresh(); });
    await t.has("#issues", "Night Battles is still on from your last game. Everyday is saved without it.");
    await t.picture("still-on");
    await t.click("#get-link");
    await t.click("#missing-use", 450);
    await t.has("#confirm-text", "Keep Everyday as you saved it, and switch to Lobby of Ann?");
    await t.click("#confirm-yes");
    await t.page.waitForFunction(() => view.presets.list.find((p) => p.current).name === "Lobby of Ann");
    t.is((await t.calls("preset_save")).length, 0);
    await t.hasNot("#issues", "still on from");
  },
  "taking a mod out again leaves nothing behind": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, NIGHT));
    await t.use();
    await t.click("#missing-on");
    await t.has("#missing-list", "On");
    await t.click("#missing-close");
    t.is(await t.page.evaluate(async () => {
      const before = borrowed.size;
      await takeOutNow(view.mods.find((m) => m.id === "night"));
      await refresh();
      return `${before} ${view.running} ${view.presets.edited} ${borrowed.size}`;
    }), "1 true false 0");
  },
  "a change of the player's own is still asked about": async (t) => {
    await t.set("failing", { load_now: "It didn't work." });
    await t.paste(listOf("Lobby of Ann", SIGHT, NIGHT.with(2, "0.4.0")));
    await t.use();
    await t.click("#missing-on");
    await t.has("#missing-note", "It didn't work");
    await t.click("#missing-close");
    await t.page.evaluate(() => { closeGame(); return refresh(); });
    await t.page.evaluate(() => setEnabled(view.mods.find((m) => m.id === "radio"), false));
    await t.click("#get-link");
    await t.click("#missing-use", 450);
    await t.has("#confirm-text", "Your changes to Everyday aren't saved.");
  },
  "a lobby's mods can be put away with one press": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, NIGHT.with(2, "0.4.0")));
    await t.use();
    await t.click("#missing-on");
    await t.has("#missing-note", "Loaded Night Battles");
    await t.click("#missing-close");
    await t.page.evaluate(() => { closeGame(); return refresh(); });
    await t.click("[data-focus='give-back']");
    await t.click("#confirm-yes");
    await t.page.waitForFunction(() => !view.presets.edited && !view.mods.find((m) => m.id === "night").enabled);
  },
  "a list asked for in the game opens here, but not over something else": async (t) => {
    await t.page.evaluate(() => pasteList());
    await t.set("wished", [5, listOf("Lobby of Ann", SIGHT, ROADS), false]);
    await t.page.waitForTimeout(1500);
    await t.hidden("#missing");
    await t.page.keyboard.press("Escape");
    await t.has("#missing-title", "Get the mods for Lobby of Ann");
    await t.page.waitForTimeout(450);
    await t.click("#missing-next");
    // The host turns on another one. What was opened stays so.
    await t.set("wished", [6, listOf("Lobby of Ann", SIGHT, ROADS, SMOKE), false]);
    await t.has("#missing-list", "Thick Fog");
    await t.has("#missing-list", "page opened");
    t.is(await t.page.evaluate(() => view.presets.list.filter((p) => p.name.startsWith("Lobby of Ann")).length), 1);
  },
  "a browser that saves somewhere else": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, ROADS));
    await t.use();
    await t.click("#missing-next");
    await t.has("#missing-list", "page opened");
    await t.page.evaluate(() => { getting.opening -= 100; });
    await t.has("#missing-about", "Has your browser saved it somewhere else?");
    await t.arrive("roads@2.0");
    await t.has("#missing-found", "Add 1 download");
    await t.hasNot("#missing-about", "somewhere else");
  },
  "somebody new learns that mods need DefiladeSE": async (t) => {
    await t.paste(listOf("Lobby of Ann", ROADS));
    await t.click("#paste-use:enabled", 450);
    await t.hasNot("#missing-about", "DefiladeSE");
    await t.click("#missing-next", 450);
    await t.arrive("roads@2.0");
    await t.click("#missing-found");
    await t.confirmReview();
    await t.has("#missing-about", "Close this window, then choose Get DefiladeSE.");
    await t.click("#missing-close");
    await t.has("#issues", "Get DefiladeSE");
  },
  "only the Enter key": async (t) => {
    const enter = async () => { await t.page.waitForTimeout(500); await t.page.keyboard.press("Enter"); };
    const at = (id) => t.page.waitForFunction((id) => document.activeElement?.id === id && !document.body.inert, id, { timeout: 6000 });
    await t.paste(listOf("Lobby of Ann", ROADS, SMOKE));
    await at("paste-use");
    await enter();
    await at("missing-next");
    await enter();
    await t.arrive("roads@2.0", "fog@1.3");
    await at("missing-found");
    await enter();
    await t.page.waitForSelector("#review[open]");
    await enter();
    await t.page.waitForFunction(() => view.mods.some((m) => m.id === "roads"));
  },
  "a preset that gets another name or goes": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, NIGHT.with(2, "0.4.0")));
    await t.use();
    await t.page.keyboard.press("Escape");
    await t.page.click("#preset");
    await t.page.click("[data-focus='rename Lobby of Ann']");
    await t.page.fill("[data-focus='rename']", "Fridays");
    await t.page.keyboard.press("Enter");
    await t.page.waitForFunction(() => view.presets.list.some((p) => p.name === "Fridays") && !document.body.inert);
    await t.page.keyboard.press("Escape");
    // The host turns on another mod, and then the first list is right again.
    await t.paste(listOf("Lobby of Ann", SIGHT, NIGHT.with(2, "0.4.0"), ROADS));
    await t.use();
    t.is(await t.page.evaluate(() => view.presets.list.map((p) => p.name).join()).then((all) => all.includes("Fridays") && all.includes("Lobby of Ann")), true);
    await t.paste(listOf("Lobby of Ann", SIGHT, NIGHT.with(2, "0.4.0")));
    await t.use();
    await t.page.keyboard.press("Escape");
    await t.page.evaluate(() => { closeGame(); return refresh(); });
    await t.has("#get-link", "Switch to Fridays");
    await t.click("#get-link");
    await t.click("#missing-use", 450);
    await t.page.waitForFunction(() => view.presets.list.find((p) => p.current).name === "Fridays");
    await t.hidden("#get-link");
  },
  "a list without its first line still counts": async (t) => {
    await t.paste(listOf("Lobby of Ann", ROADS, SMOKE).split("\n").slice(2, 4).join("\n"));
    await t.has("#paste-summary", "need to download");
  },
  "a list that isn't complete takes nothing out": async (t) => {
    const all = listOf("Lobby of Ann", NIGHT.with(2, "0.4.0"));
    await t.paste(all.replace(/```$/, "And 12 more that the lobby had no room to name\n```"));
    await t.has("#paste-notes", "12 more mods on, which the lobby had no room to name");
    await t.use();
    await t.click("#missing-on");
    await t.has("#missing-about", "12 more mods are on for the others");
    await t.picture("incomplete");
    await t.hidden("#missing-out");
    // The host's own list.
    await t.paste(all);
    await t.use();
    await t.has("#missing-out", "not on the list");
  },
  "a page that gives another mod isn't the end": async (t) => {
    await t.paste(listOf("Lobby of Ann", ROADS));
    await t.use();
    await t.click("#missing-next");
    await t.page.evaluate(() => { window.pageOf = { fog: 57 }; });
    await t.drop("fog@1.3");
    await t.confirmReview();
    await t.has("#missing-note", "isn't on the list");
    await t.has("#missing-note", "gave another mod");
    await t.has("#missing-next", "Open the page again");
    t.is(await t.page.$eval("#missing-next", (b) => b.classList.contains("primary")), false);
    await t.page.waitForTimeout(700); // For a double click.
    await t.picture("another-mod");
    await t.click("[data-focus='find roads']");
    await t.page.waitForTimeout(100);
    t.is((await t.calls("find_on_nexus")).length, 1);
  },
  "after a restart nothing needs a restart": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, ["night", "Night Battles", "0.4.0", 7]));
    await t.use();
    await t.click("#missing-on");
    await t.has("#missing-list", "Partly on until a restart");
    await t.has("#missing-about", "needs a restart");
    await t.click("#missing-back");
    await t.has("#message", "You're back in the lobby", 9000);
    await t.paste(listOf("Lobby of Ann", SIGHT, ["night", "Night Battles", "0.4.0", 7]));
    await t.use();
    await t.has("#missing-about", "All of them are on");
    await t.hasNot("#missing-list", "Partly");
    await t.hidden("#missing-back");
  },
  "the game that started meanwhile counts": async (t) => {
    await t.page.evaluate(() => startGame());
    await t.paste(listOf("Lobby of Ann", ROADS));
    await t.has("#paste-use", "Get these mods");
    await t.page.fill("#paste-name", "Mine");
    await t.page.evaluate(() => closeGame());
    await t.page.evaluate(() => refresh());
    await t.has("#paste-use", "Make preset");
    await t.page.evaluate(() => startGame());
    await t.click("#paste-use");
    await t.has("#missing-title", "Get the mods for Mine");
    t.is((await t.calls("preset_add_list")).length, 0);
  },
  "the old version comes back if the new one can't be added": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, WINTER));
    await t.use();
    await t.arrive("winter@1.1.0");
    await t.set("failing", { install_mods: "The disk is full." });
    await t.click("#missing-found");
    await t.has("#missing-note", "The disk is full. Winter Camouflage is on again as before.");
    await t.has("#missing-list", "You have 1.2.0");
    t.is(await t.page.evaluate(() => view.mods.find((m) => m.id === "winter").enabled), true);
    await t.picture("disk-full");
    await t.has("#missing-found", "Add 1 download");
  },
  "a new version that doesn't load can be tried again": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, WINTER));
    await t.use();
    await t.arrive("winter@1.1.0");
    await t.set("failing", { load_now: "Winter Camouflage wasn't loaded. A battle has begun.", live_stuck: "A battle has begun." });
    await t.click("#missing-found");
    await t.has("#missing-note", "A battle has begun");
    await t.has("#missing-list", "Ready to load");
    await t.picture("not-loaded");
    await t.set("failing", {});
    await t.click("#missing-on");
    await t.has("#missing-list", "On");
    await t.hidden("#missing-on");
  },
  "a double click opens one page": async (t) => {
    await t.paste(listOf("Lobby of Ann", ROADS, SMOKE));
    await t.use();
    await t.page.dblclick("#missing-next");
    await t.page.waitForTimeout(100);
    t.is((await t.calls("open_need_page")).length, 1);
  },
  "a double click makes one preset": async (t) => {
    await t.paste(listOf("Lobby of Ann", ROADS));
    await t.page.waitForSelector("#paste-use:enabled");
    await t.page.dblclick("#paste-use");
    await t.has("#missing-title", "Get the mods for");
    t.is((await t.calls("preset_keep_list")).length, 1);
  },
  "the end of a double click or a held Enter does nothing": async (t) => {
    for (const how of ["click", "key"]) {
      await t.paste(listOf("Lobby of Ann", ["night", "Night Battles", "0.4.0", 7]));
      await t.page.waitForSelector("#paste-use:enabled");
      if (how === "click") {
        await t.page.click("#paste-use");
        await t.page.waitForSelector("#missing[open]");
        await t.page.evaluate(() => document.getElementById("missing-on").click());
      } else {
        await t.page.focus("#paste-name");
        await t.page.keyboard.down("Enter");
        for (let i = 0; i < 20; i++) {
          await t.page.waitForTimeout(40);
          await t.page.keyboard.down("Enter");
        }
        await t.page.keyboard.up("Enter");
      }
      await t.has("#missing-list", "Ready to load");
    }
    await t.page.waitForTimeout(100);
    t.is((await t.calls("load_now")).length, 0);
  },
  "the window with snapshots notices that the game started": async (t) => {
    await t.page.evaluate(() => { document.getElementById("dev-snapshots").click(); window.startGame(); window.dispatchEvent(new Event("focus")); });
    await t.has("#snapshot-take", "Take snapshot");
  },
  "Escape by accident loses nothing": async (t) => {
    await t.paste(listOf("Lobby of Ann", ROADS, SMOKE));
    await t.use();
    await t.page.keyboard.press("Escape");
    await t.picture("later");
    await t.has("#get-link", "Get mods: 2 left");
    await t.click("#get-link");
    await t.has("#missing-list", "Thick Fog");
  },
  "a newer list of the same lobby goes over the open window": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, ROADS));
    await t.use();
    await t.click("#missing-next");
    await t.has("#missing-list", "page opened");
    await t.paste(listOf("Lobby of Ann", SIGHT, ROADS, SMOKE));
    await t.use();
    await t.has("#missing-list", "Thick Fog");
    await t.has("#missing-list", "page opened"); // Still known.
    const names = await t.page.evaluate(() => view.presets.list.map((p) => p.name));
    t.is(names.length, 4);
  },
  "a list pasted into the filter still counts": async (t) => {
    await t.page.focus("#filter");
    await t.paste(listOf("Lobby of Ann", ROADS), "#filter");
    await t.has("#paste-summary", "need to download 1");
    t.is(await t.page.inputValue("#filter"), "");
  },
  "something else in the clipboard gets an answer": async (t) => {
    await t.paste("gg wp");
    await t.has("#message", "isn't a mod list");
    await t.paste(listOf("Lobby of Ann", ROADS));
    await t.use();
    await t.paste("gg wp");
    await t.has("#missing-note", "isn't a mod list");
  },
  "another version that runs doesn't lead in circles": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, WINTER));
    await t.use();
    await t.has("#missing-list", "You have 1.2.0, the list has 1.1.0");
    await t.has("#missing-about", "Winter Camouflage is on, but not as in the list");
    await t.set("stuckMods", ["winter"]);
    await t.arrive("winter@1.1.0");
    await t.click("#missing-found");
    await t.confirmReview("winter");
    await t.has("#missing-note", "needs it");
    await t.has("#missing-back", "Close Defilade to add it");
    await t.picture("other-version");
    await t.click("#missing-back");
    await t.arrive("winter@1.1.0");
    await t.click("#missing-found");
    await t.confirmReview("winter");
    await t.has("#missing-back", "Go back to the lobby");
    await t.hasNot("#missing-list", "the list has");
  },
  "another version that runs is changed over in the game": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, WINTER));
    await t.use();
    await t.hidden("#missing-back");
    await t.has("#missing-next", "Open first page");
    await t.arrive("winter@1.1.0");
    await t.has("#missing-found", "Add 1 download");
    await t.hidden("#missing-back");
    await t.picture("change-over");
    await t.click("#missing-found");
    await t.confirmReview("winter");
    await t.has("#missing-note", "Added Winter Camouflage");
    await t.has("#missing-list", "1.1.0");
    await t.hasNot("#missing-list", "the list has");
    t.is(await t.page.evaluate(() => view.mods.find((m) => m.id === "winter").enabled), true);
    await t.has("#missing-about", "left something behind");
  },
  "saying no in the review leaves the running mod alone": async (t) => {
    await t.paste(listOf("Lobby of Ann", ROADS, WINTER));
    await t.use();
    await t.arrive("winter@1.1.0", "roads@2.0");
    await t.click("#missing-found");
    await t.page.waitForSelector("#review[open]");
    await t.page.keyboard.press("Escape");
    await t.has("#missing-list", "You have 1.2.0");
    t.is((await t.calls("take_out")).length, 0);
  },
  "a battle that begins meanwhile only makes it wait": async (t) => {
    await t.paste(listOf("Lobby of Ann", NIGHT.with(2, "0.4.0"), WINTER));
    await t.use();
    await t.page.evaluate(() => startBattle());
    await t.arrive("winter@1.1.0");
    await t.has("#missing-about", "can be added now, and goes in a little later", 8000);
    await t.click("#missing-found");
    await t.confirmReview("winter");
    await t.has("#missing-about", "Winter Camouflage waits for that");
    await t.click("#missing-on");
    await t.has("#missing-about", "Winter Camouflage, Night Battles wait for that");
    await t.has("#missing-list", "Waits");
    await t.picture("battle");
    await t.page.evaluate(() => endBattle());
    await t.page.waitForFunction(() => view.mods.find((m) => m.id === "winter").version === "1.1.0" && view.mods.find((m) => m.id === "night").enabled, null, { timeout: 15000 });
    await t.hasNot("#missing-about", "not as in the list");
    t.is(await t.page.evaluate(() => queue.length), 0);
  },
  "an update in the middle of a battle waits for its end": async (t) => {
    await t.drop("radio@1.2.0");
    await t.has("#message", "Quiet Radio Chatter waits until Defilade is at its main menu");
    await t.has("#mods", "On, update waits");
    await t.page.evaluate(() => { endBattle(); dispatchEvent(new Event("focus")); });
    await t.has("#message", "Added Quiet Radio Chatter. Loaded Quiet Radio Chatter");
    t.is(await t.page.evaluate(() => view.mods.find((m) => m.id === "radio").version), "1.2.0");
  },
  "an update asks about the mods that have to come back with it": async (t) => {
    await t.page.evaluate(async () => { mods.find((m) => m.id === "drone").needs = ["radio"]; await refresh(); });
    const version = () => t.page.evaluate(() => view.mods.find((m) => m.id === "radio").version);
    await t.drop("radio@1.2.0");
    await t.has("#confirm-text", "Reload Drone Controls Plus?");
    await t.click("#confirm button[value=no]");
    await t.has("#message", "Nothing was added, because Drone Controls Plus would have to be loaded again");
    t.is((await t.calls("take_out")).length, 0);
    t.is(await version(), "1.1.0");
    await t.drop("radio@1.2.0");
    await t.click("#confirm-yes");
    await t.has("#confirm-text", "Replace it with the new file?");
    await t.click("#confirm-yes");
    await t.has("#message", "Added Quiet Radio Chatter. Loaded");
    t.is(await version(), "1.2.0");
    t.is(await t.page.evaluate(() => view.mods.find((m) => m.id === "drone").enabled), true);
    t.is((await t.calls("trust_mod")).map((c) => c.accepted.drone.length > 0).join(), "true");
  },
  "a mod whose files the game reads until it closes waits for that": async (t) => {
    await t.set("otherFiles", ["sight"]);
    await t.paste(listOf("Lobby of Ann", SIGHT));
    await t.use();
    await t.arrive("sight@0.9.1");
    await t.click("#missing-found");
    await t.confirmReview("sight");
    await t.has("#missing-about", "Longer Sight Ranges can only be replaced once Defilade is closed.");
    await t.has("#missing-back", "Close Defilade to add it");
    await t.hidden("#missing-found");
    await t.picture("at-close");
    await t.page.evaluate(() => closeGame());
    await t.has("#missing-note", "Added Longer Sight Ranges", 8000);
  },
  "a bad file brings the old version back": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, WINTER));
    await t.use();
    await t.arrive("winter@1.1.0");
    await t.page.evaluate(() => { commands.install_mods = () => { throw "winter@1.1.0.zip: This is no zip."; }; });
    await t.click("#missing-found");
    await t.has("#missing-note", "This is no zip.");
    await t.has("#missing-list", "You have 1.2.0, the list has 1.1.0");
    t.is(await t.page.evaluate(() => view.mods.find((m) => m.id === "winter").enabled), true);
  },
  "another version that is off isn't loaded by mistake": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, NIGHT));
    await t.use();
    await t.has("#missing-on", "Load 1 mod anyway");
    t.is(await t.page.$eval("#missing-on", (b) => b.classList.contains("primary")), false);
    await t.drop("night@0.4.0", "night@0.3.0", "night@0.5.0");
    await t.confirmReview("night", "0.3.0");
    await t.has("#missing-on", "Load 1 mod into the game");
  },
  "the same version with other files needs a download": async (t) => {
    await t.set("otherFiles", ["sight"]);
    await t.paste(listOf("Lobby of Ann", SIGHT));
    await t.use();
    await t.has("#missing-list", "with other files");
    await t.has("#missing-about", "without a restart");
    await t.hidden("#missing-back");
    await t.picture("other-files");
  },
  "a list doesn't turn on a mod with warnings unasked": async (t) => {
    await t.page.evaluate(() => closeGame());
    // As right after the window opened.
    await t.page.evaluate(() => { checks.mods = new Map(); checks.asked = ""; });
    await t.paste(listOf("Lobby of Ann", SIGHT, NIGHT));
    await t.click("#paste-use");
    await t.has("#confirm-text", "Night Battles: The check found");
    await t.click("#confirm button[value=no]");
    t.is(await t.page.evaluate(() => $("paste").open && view.presets.list.every((p) => p.name !== "Lobby of Ann")), true);
    await t.click("#paste-use");
    await t.click("#confirm-yes", 450);
    await t.page.waitForFunction(() => view.presets.list.some((p) => p.current && p.name === "Lobby of Ann"));
  },
  "a wrong version is still to get after Later": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, WINTER));
    await t.use();
    await t.click("#missing-close");
    await t.has("#get-link", "Get mods: 1 left");
    await t.click("#get-link");
    await t.has("#missing-list", "You have 1.2.0, the list has 1.1.0");
  },
  "two copies of a mod are one line": async (t) => {
    await t.page.evaluate(() => closeGame());
    await t.paste(listOf("Lobby of Ann", WINTER));
    await t.use();
    await t.has("#missing-list", "You have 1.2.0 and 1.1.0");
    t.is(await t.page.$$eval("#missing-list li", (all) => all.length), 1);
  },
  "a second download of the same name counts": async (t) => {
    const winter = ["winter", "Winter Camouflage", "1.0.2", 6];
    await t.set("otherFiles", ["winter"]);
    await t.paste(listOf("Lobby of Ann", winter));
    await t.use();
    await t.arrive("winter@1.0.2");
    await t.click("#missing-found");
    await t.confirmReview("winter");
    await t.has("#missing-list", "with other files", 8000);
    await t.hidden("#missing-found");
    await t.arrive("winter@1.0.2");
    await t.has("#missing-found", "Add 1 download");
  },
  "a page that is closed says so": async (t) => {
    await t.paste(listOf("Lobby of Ann", GONE, NOWHERE, ROADS));
    await t.use();
    await t.has("#missing-list", "Nexus Mods staff removed its page");
    await t.picture("closed-page");
    await t.click("#missing-list button >> nth=0");
    await t.click("#missing-list button >> nth=1", 800);
    await t.page.waitForTimeout(100);
    t.is((await t.calls("find_on_nexus")).map((c) => c.name).join(), "Taken Down,Homemade");
    await t.page.waitForTimeout(750);
    await t.click("#missing-next");
    await t.page.waitForTimeout(100);
    t.is((await t.calls("open_need_page")).map((c) => c.page).join(), "57");
    await t.has("#missing-about", "Taken Down can't be downloaded any more");
  },
  "a mod that isn't on the list is named": async (t) => {
    await t.paste(listOf("Lobby of Ann", ROADS));
    await t.use();
    await t.drop("wrong@1.0");
    await t.has("#missing-note", "wrong isn't on the list, so it stays off");
    await t.has("#missing-list", "Better Roads");
  },
  "the old version comes back if the game can't load the new one": async (t) => {
    await t.page.evaluate(() => { mods.find((m) => m.id === "names").needs = ["radio"]; return refresh(); });
    await t.set("broken", ["radio@1.2.0"]);
    await t.drop("radio@1.2.0");
    await t.click("#confirm-yes");
    await t.has("#message", "Quiet Radio Chatter is on again in the version you had before. Squad Names is on again, too. The new one is under Put back a mod in Options.");
    await t.has("#message", "DefiladeSE can't read its script main.gd");
    t.is(await t.page.evaluate(() => ["radio", "names"].map((id) => view.mods.find((m) => m.id === id)).map((m) => `${m.version} ${m.enabled}`).join()), "1.1.0 true,1.0.4 true");
    await t.picture("old-version-back");
    // A better one goes in as usual.
    await t.set("broken", []);
    await t.drop("radio@1.2.0");
    await t.click("#confirm-yes");
    await t.has("#message", "Added Quiet Radio Chatter");
    t.is(await t.page.evaluate(() => view.mods.find((m) => m.id === "radio").version), "1.2.0");
  },
  "an update of a mod that the game may still use waits, too": async (t) => {
    // Switched off under F9, so it is still in `mods`.
    await t.page.evaluate(() => { mods.find((m) => m.id === "radio").switched_off = true; return refresh(); });
    await t.drop("radio@1.2.0");
    await t.has("#message", "Quiet Radio Chatter waits until Defilade is closed");
    await t.has("#mods", "Off, update waits");
    await t.page.evaluate(() => { closeGame(); dispatchEvent(new Event("focus")); });
    await t.has("#message", "Added Quiet Radio Chatter");
  },
  "all mods at once in the running game": async (t) => {
    await t.click("#all-on");
    await t.has("#confirm-text", "Load 2 mods into the running game?");
    await t.page.keyboard.press("Escape");
    await t.page.waitForFunction(() => !$("all-on").checked && $("all-on").indeterminate && view.mods.filter((m) => m.enabled).length === 6);
    await t.page.fill("#filter", "e"); // Only those that are listed.
    await t.page.evaluate(() => { for (const m of mods) m.active_folder = true; return refresh(); });
    await t.click("#all-on");
    await t.has("#confirm-text", "out of the running game?");
    await t.click("#confirm-yes");
    await t.has("#message", "out of the game");
    await t.page.waitForFunction(() => !listedMods().some((m) => m.enabled));
  },
  "what a mod needs can be turned on in the running game, and the mod starts with it": async (t) => {
    await t.page.evaluate(() => { mods.find((m) => m.id === "sight").needs = ["night"]; failed.sight = "It needs Night Battles, which isn't running."; return refresh(); });
    t.is(await t.page.evaluate(() => [$("removed-open").disabled, $("removed-open").title].join()), "true,Close Defilade first, then you can change this.");
    await t.click('button:has-text("Turn it on") >> nth=0');
    await t.page.waitForFunction(() => view.mods.find((m) => m.id === "night").enabled && !whyFailed(view.mods.find((m) => m.id === "sight")) && view.mods.find((m) => m.id === "sight").enabled, null, { timeout: 3000 });
    await t.page.evaluate(() => { closeGame(); return refresh(); });
    t.is(await t.page.evaluate(() => [$("removed-open").disabled, $("removed-open").title].join()), "false,");
  },
  "a mod that can't be loaded doesn't keep the others from going off": async (t) => {
    await t.click("#all-on");
    await t.click("#confirm-yes");
    await t.has("#message", "Bigger Maps Pack wasn't loaded");
    await t.page.waitForFunction(() => $("all-on").checked);
    await t.click("#all-on");
    await t.has("#confirm-text", "Take 7 mods out of the running game?");
    await t.click("#confirm-yes");
    await t.has("#message", "Took 7 mods out of the game");
    await t.click("#all-on"); // With nothing on, it is tried again.
    await t.has("#confirm-text", "Load 8 mods into the running game?");
  },
  "changing one's mind in a battle never leaves half of it": async (t) => {
    await t.page.evaluate(() => { mods.find((m) => m.id === "names").needs = ["sight"]; mods.find((m) => m.id === "radio").needs = ["names"]; return refresh(); });
    const box = (name) => t.click(`#mods tr:has-text("${name}") input`);
    const waiting = (all) => t.page.waitForFunction((all) => !document.body.inert && queue.map((q) => `${q.entry} ${q.on}`).sort().join() === all, all, { timeout: 3000 });
    await box("Longer Sight Ranges");
    await t.click("#confirm-yes");
    await waiting("names false,radio false,sight false");
    await box("Quiet Radio Chatter"); // Stays, so what it needs has to stay.
    await waiting("");
    await t.page.evaluate(() => { for (const m of mods) if (["sight", "names", "radio"].includes(m.id)) m.active_folder = false; return refresh(); });
    await box("Quiet Radio Chatter");
    await waiting("names true,radio true,sight true");
    await box("Longer Sight Ranges"); // Doesn't come, so the others can't.
    await waiting("");
  },
  "another preset while the game runs": async (t) => {
    await t.click("#preset");
    await t.click("#preset-list button.row >> text=Realism");
    await t.has("#missing-title", "Use Realism in the running game");
    await t.picture("preset-1");
    await t.click("#missing-on", 550);
    await t.has("#missing-note", "Loaded Night Battles");
    await t.click("#missing-out");
    await t.has("#missing-about", "Night Battles needs a restart");
    await t.hasNot("#missing-about", "You also have");
    await t.has("#missing-note", "Realism is the preset in use now");
    await t.has("#preset-name", "Realism");
    await t.picture("preset-2");
    await t.click("#missing-close");
    await t.page.evaluate(() => { closeGame(); dispatchEvent(new Event("focus")); });
    t.is(await t.page.evaluate(() => $("get-link").hidden), true); // It is the preset in use already.
  },
  "another preset in a battle is the one in use once it is all there": async (t) => {
    await t.page.evaluate(() => { waits = "Go to Defilade's main menu first."; return refresh(); });
    await t.click("#preset");
    await t.click("#preset-list button.row >> text=Realism");
    await t.has("#missing-on", "when possible");
    await t.click("#missing-on", 450);
    await t.click("#missing-out");
    await t.click("#missing-close");
    await t.has("#preset-name", "Everyday");
    await t.page.evaluate(() => { closeGame(); dispatchEvent(new Event("focus")); });
    await t.has("#message", "Realism is the preset in use now.");
    await t.has("#preset-name", "Realism");
  },
  "another preset, with changes that aren't saved": async (t) => {
    await t.page.evaluate(() => invoke("take_out", { key: keyOf(view.mods.find((m) => m.id === "drone")) }).then(refresh));
    const choose = async (name, answer) => {
      await t.click("#preset");
      await t.click(`#preset-list button.row >> text="${name}"`);
      if (answer) await t.click(`#confirm button >> text="${answer}"`);
    };
    await choose("Realism", "Cancel");
    await t.hidden("#missing");
    await t.page.keyboard.press("Escape");
    await choose("Realism", "Save");
    await t.page.waitForTimeout(500);
    await t.click("#missing-on");
    await t.has("#missing-note", "Loaded");
    await t.page.waitForTimeout(500);
    await t.click("#missing-out");
    await t.has("#missing-note", "Realism is the preset in use now");
    await t.has("#preset-name", "Realism");
    await t.hidden("#save");
    await t.click("#missing-close");
    // Back again: what was saved is still in there.
    await choose("Everyday");
    await t.has("#missing-title", "Use Everyday in the running game");
    await t.page.waitForTimeout(500);
    t.is(await t.page.evaluate(() => getting.list.map((i) => i.id).includes("drone")), false);
    await t.click("#missing-close");
    await choose("Realism");
    await t.hidden("#missing");
  },
  "the window notices that Defilade was closed": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, NIGHT));
    await t.use();
    await t.page.evaluate(() => closeGame());
    await t.has("#missing-use", "Switch to this preset", 8000);
    await t.picture("closed-game");
    await t.click("#missing-use");
    await t.has("#preset-name", "Lobby of Ann");
    await t.hidden("#get-link");
  },
};

class Try {
  constructor(page) { this.page = page; }
  async paste(text, at = "body") {
    await this.page.evaluate(([text, at]) => {
      const data = new DataTransfer();
      data.setData("text/plain", text);
      const from = at === "body" ? document.activeElement : document.querySelector(at);
      from.dispatchEvent(new ClipboardEvent("paste", { clipboardData: data, bubbles: true, cancelable: true }));
    }, [text, at]);
  }
  async use() {
    await this.page.waitForSelector("#paste-use:enabled");
    await this.page.click("#paste-use");
    await this.page.waitForSelector("#missing[open]");
    await this.page.waitForSelector("#paste:not([open])", { state: "attached" });
    await this.page.waitForTimeout(450); // It ignores the end of a double click.
  }
  async click(what, wait = 0) {
    if (wait) await this.page.waitForTimeout(wait);
    await this.page.click(what, { timeout: 5000 });
  }
  async has(where, text, timeout = 5000) {
    await this.page.waitForFunction(([where, text]) => { const n = document.querySelector(where); return n && n.offsetParent !== null && n.textContent.includes(text); }, [where, text], { timeout })
      .catch(async () => { throw new Error(`${where} doesn't say "${text}" but "${await this.page.$eval(where, (n) => n.textContent).catch(() => "nothing")}"`); });
  }
  async hasNot(where, text) {
    if ((await this.page.textContent(where)).includes(text)) throw new Error(`${where} says "${text}"`);
  }
  // The same for what is only redrawn a moment after the message.
  async goes(where, text) {
    await this.page.waitForFunction(([where, text]) => !document.querySelector(where).textContent.includes(text), [where, text], { timeout: 3000 })
      .catch(() => this.hasNot(where, text));
  }
  async hidden(what) { await this.page.waitForSelector(what, { state: "hidden", timeout: 3000 }); }
  set(name, value) { return this.page.evaluate(([name, value]) => { window[name] = value; }, [name, value]); }
  arrive(...files) {
    return this.set("inDownloads", files.map((f) => ({ id: f.split("@")[0], version: f.split("@")[1], saved: Date.now() / 1000, path: `${DOWNLOADS}${f}.zip` })));
  }
  drop(...files) { return this.page.evaluate((paths) => dragFiles("drop", paths), files.map((f) => `${DOWNLOADS}${f}.zip`)); }
  // The window with what was found, if there is a choice to make.
  async confirmReview(id = "", version = "") {
    const open = await this.page.waitForSelector("#review[open], #missing[open]", { timeout: 3000 });
    if ((await open.getAttribute("id")) !== "review") return;
    if (version) {
      const ticked = await this.page.$$eval("#review-mods li", (all) => all.filter((li) => li.querySelector("input").checked).map((li) => li.title));
      this.is(ticked.join(), `${DOWNLOADS}${id}@${version}.zip`);
    }
    await this.page.click("#review-yes");
  }
  calls(name) { return this.page.evaluate((name) => calls.filter((c) => c[0] === name).map((c) => c[1]), name); }
  is(a, b) { if (a !== b) throw new Error(`${JSON.stringify(a)} instead of ${JSON.stringify(b)}`); }
  async picture(name) {
    if (pictures) await this.page.screenshot({ path: `${pictures}/${name}.png` });
  }
}

const server = spawn("node", [new URL("../preview.mjs", import.meta.url).pathname]);
await new Promise((done) => server.stdout.once("data", done));
const browser = await chromium.launch();
let failed = 0;
// Side by side, because most of the time is spent waiting.
await Promise.all(Object.entries(tries).filter(([name]) => name.includes(only)).map(async ([name, what]) => {
  const page = await browser.newPage({ viewport: { width: 1000, height: 680 }, deviceScaleFactor: pictures ? 2 : 1 });
  page.setDefaultTimeout(6000);
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  try {
    await page.goto(`http://127.0.0.1:5178/?state=${begins[name] ?? "lobby"}`);
    await page.waitForFunction(() => view?.game && !document.body.inert);
    await what(new Try(page));
    if (errors.length) throw new Error(errors.join("; "));
    console.log(`ok      ${name}`);
  } catch (e) {
    failed++;
    if (pictures) await page.screenshot({ path: `${pictures}/FAILED ${name}.png` });
    console.log(`FAILED  ${name}: ${e.message.split("\n")[0]} ${errors.join("; ")}`);
  }
  await page.close();
}));
await browser.close();
server.kill();
process.exit(failed ? 1 : 0);
