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
const begins = { "an update in the middle of a battle waits for its end": "battle", "another version that runs doesn't lead in circles": "lobbylater", "coming back later still shows what is missing": "lobbylacks" };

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
    await t.has("#missing-about", "Winter Camouflage runs already");
    await t.has("#missing-back", "Close Defilade to add it");
    await t.picture("other-version");
    await t.click("#missing-back");
    await t.arrive("winter@1.1.0");
    await t.click("#missing-found");
    await t.confirmReview("winter");
    await t.has("#missing-back", "Go back to the lobby");
    await t.hasNot("#missing-list", "the list has");
  },
  "another version that runs is swapped in the game": async (t) => {
    await t.paste(listOf("Lobby of Ann", SIGHT, WINTER));
    await t.use();
    await t.has("#missing-about", "takes the place of the other in the running game");
    await t.has("#missing-next", "Open first page");
    await t.arrive("winter@1.1.0");
    await t.click("#missing-found");
    await t.has("#confirm-text", "Winter Camouflage is running. Replace it with the new file?");
    await t.picture("swap");
    await t.click("#confirm-yes");
    await t.has("#missing-note", "Added Winter Camouflage.");
    await t.hasNot("#missing-list", "the list has");
    await t.has("#missing-about", "Winter Camouflage left something behind");
    await t.has("#missing-back", "Restart into the lobby");
  },
  "an update in the middle of a battle waits for its end": async (t) => {
    await t.drop("radio@1.2.0");
    await t.has("#message", "Quiet Radio Chatter waits until Defilade is at its main menu");
    await t.has("#mods", "On, update waits");
    await t.page.evaluate(() => { endBattle(); dispatchEvent(new Event("focus")); });
    await t.has("#message", "Added Quiet Radio Chatter. Loaded Quiet Radio Chatter");
    t.is(await t.page.evaluate(() => view.mods.find((m) => m.id === "radio").version), "1.2.0");
  },
  "a mod whose files the game reads until it closes waits for that": async (t) => {
    await t.set("otherFiles", ["sight"]);
    await t.paste(listOf("Lobby of Ann", SIGHT));
    await t.use();
    await t.arrive("sight@0.9.2");
    await t.click("#missing-found");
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
    await t.click("#confirm-yes");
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
    await t.has("#missing-about", "takes the place of the other in the running game");
    await t.picture("other-files");
  },
  "a page that is closed says so": async (t) => {
    await t.paste(listOf("Lobby of Ann", GONE, NOWHERE, ROADS));
    await t.use();
    await t.has("#missing-list", "Nexus Mods staff removed its page");
    await t.has("#missing-about", "Taken Down can't be downloaded any more");
    await t.picture("closed-page");
    await t.click("#missing-list button >> nth=0");
    await t.click("#missing-list button >> nth=1", 800);
    await t.page.waitForTimeout(100);
    t.is((await t.calls("find_on_nexus")).map((c) => c.name).join(), "Taken Down,Homemade");
    await t.page.waitForTimeout(750);
    await t.click("#missing-next");
    await t.page.waitForTimeout(100);
    t.is((await t.calls("open_need_page")).map((c) => c.page).join(), "57");
  },
  "a mod that isn't on the list is named": async (t) => {
    await t.paste(listOf("Lobby of Ann", ROADS));
    await t.use();
    await t.drop("wrong@1.0");
    await t.has("#missing-note", "wrong isn't on the list, so it stays off");
    await t.has("#missing-list", "Better Roads");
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
  async hidden(what) { await this.page.waitForSelector(what, { state: "hidden", timeout: 3000 }); }
  set(name, value) { return this.page.evaluate(([name, value]) => { window[name] = value; }, [name, value]); }
  arrive(...files) {
    return this.set("inDownloads", files.map((f) => ({ id: f.split("@")[0], version: f.split("@")[1], path: `${DOWNLOADS}${f}.zip` })));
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
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  try {
    await page.goto(`http://127.0.0.1:5178/?state=${begins[name] ?? "lobby"}`);
    await page.waitForFunction(() => view?.mods?.length && !document.body.inert);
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
