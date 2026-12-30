// Goes the whole way of a first modded lobby. Start it with run.sh.
import { spawn, spawnSync } from "node:child_process";
import * as fs from "node:fs";
import { join } from "node:path";

const env = process.env;
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
const LOADER = "DefiladeSE libsentry_orig";
const NAMES = { rain: "Heavy Rain", snow: "Deep Snow", roads: "Better Roads" };
let failed = 0;
// Several ways run at once, perhaps beside another run.
const port = 5000 + Math.floor(Math.random() * 20000);
let current = "";

const check = (what, good, more = "") => {
  if (!good) failed++;
  console.log(`${good ? "ok      " : "FAILED  "}${what}${good || !more ? "" : `\n        ${more}`}`);
};

async function until(what, seconds = 20) {
  const end = Date.now() + seconds * 1000;
  for (;;) {
    const got = await what();
    if (got) return got;
    if (Date.now() > end) return null;
    await wait(150);
  }
}

// ---- One PC with the game, its mods and perhaps the manager ----

function mod(folder, id, { version = "1.0", label = "", page = 0, more = "" } = {}) {
  const to = join(folder, id);
  fs.cpSync(join(env.DMM_MODS, "everywhere"), to, { recursive: true });
  if (more) fs.appendFileSync(join(to, "main.gd"), `\n${more}\n`);
  const about = { id, name: NAMES[id] ?? id, version, ...(label && { lobby_mods: label }) };
  fs.writeFileSync(join(to, "mod.json"), JSON.stringify(about));
  if (page) fs.writeFileSync(join(to, "dmm-source.json"), JSON.stringify({ mod_id: page, size: 1, version }));
}

function pc(place, program, pack) {
  const steam = join(place, "Steam/steamapps");
  const game = join(steam, "common/Defilade");
  const roaming = join(steam, "compatdata/5246700/pfx/drive_c/users/steamuser/AppData/Roaming");
  fs.mkdirSync(join(game, "mods"), { recursive: true });
  fs.mkdirSync(join(game, "mods_disabled"));
  fs.mkdirSync(join(roaming, "Godot/app_userdata/Defilade"), { recursive: true });
  fs.symlinkSync("Godot", join(roaming, "godot"));
  fs.copyFileSync(env.DMM_TEMPLATE, join(game, program));
  fs.chmodSync(join(game, program), 0o755);
  fs.copyFileSync(join(env.DMM_TRY, pack), join(game, `${program.replace(/\.exe$/, "")}.pck`));
  if (program !== "Defilade.exe") for (const f of ["Defilade.exe", "Defilade.pck"]) fs.writeFileSync(join(game, f), "");
  fs.cpSync(env.DMM_EXTENDER, join(game, "mods/DefiladeSE"), { recursive: true });
  fs.writeFileSync(join(game, "libsentry.windows.release.x86_64.dll"), "the game's own");
  return { place, game, roaming, mods: join(game, "mods"), off: join(game, "mods_disabled") };
}

// ---- The manager's window, through WebKit's driver. Only what a person can see and press ----

// The window can draw a button anew between the look for it and the press.
const redrawn = (e) => {
  if (!/stale element/.test(e.message)) throw e;
  return false;
};

class Window {
  async open(home, bin, vars) {
    this.port = port;
    this.session = "";
    this.driver = spawn("WebKitWebDriver", [`--port=${this.port}`], { env: { ...env, ...vars, HOME: home, PATH: `${bin}:${env.PATH}`, TAURI_AUTOMATION: "true", TAURI_WEBVIEW_AUTOMATION: "true" }, stdio: "ignore" });
    const made = await until(() => this.ask("", { capabilities: { alwaysMatch: { "webkitgtk:browserOptions": { binary: env.DMM_APP } } } }).catch(() => null));
    if (!made) throw new Error("The manager didn't open");
    this.session = made.sessionId;
    await until(async () => (await this.text("#version, footer, body")).length > 40);
  }
  async ask(path, body, method = body === undefined ? "GET" : "POST") {
    const r = await fetch(`http://127.0.0.1:${this.port}/session${this.session ? `/${this.session}` : ""}${path}`, { method, body: body === undefined ? undefined : JSON.stringify(body), signal: AbortSignal.timeout(60000) });
    const { value } = await r.json();
    if (value?.error) throw new Error(`${value.error}: ${value.message}`);
    return value;
  }
  run(script, ...args) {
    return this.ask("/execute/sync", { script, args });
  }
  text(what = "body") {
    return this.run(`const top = [...document.querySelectorAll("dialog[open]")].pop();
      return (arguments[0] === "body" && top ? top : document.querySelector(arguments[0]))?.innerText ?? ""`, what);
  }
  // The buttons that can be pressed right now: those of the topmost dialog, if there is one.
  buttons() {
    return this.run(`const top = [...document.querySelectorAll("dialog[open]")].pop() ?? document;
      return [...top.querySelectorAll("button")].filter((b) => b.checkVisibility() && !b.disabled).map((b) => b.innerText.trim() || b.ariaLabel || b.title).filter(Boolean)`);
  }
  // The button that stands out.
  main() {
    return this.run(`const top = [...document.querySelectorAll("dialog[open]")].pop() ?? document;
      return [...top.querySelectorAll("button.primary")].find((b) => b.checkVisibility() && !b.disabled)?.innerText.trim() ?? null`);
  }
  async press(text, seconds = 20) {
    const found = await until(() => this.run(`const top = [...document.querySelectorAll("dialog[open]")].pop() ?? document;
      if (document.body.inert) return null; // Busy for a moment, and it takes no clicks then.
      return [...top.querySelectorAll("button")].find((b) => b.checkVisibility() && !b.disabled && b.innerText.trim().startsWith(arguments[0])) ?? null`, text).catch(redrawn), seconds);
    if (!found) return false;
    if (await this.ask(`/element/${Object.values(found)[0]}/click`, {}).catch(redrawn) === false) return this.press(text, seconds);
    return true;
  }
  // As a person does it, with a moment between down and up, in which the window draws everything anew.
  async pressSlowly(text) {
    const found = await until(() => this.run(`return document.body.inert ? null : [...document.querySelectorAll("#missing button")].find((b) => b.checkVisibility() && b.innerText.trim() === arguments[0]) ?? null`, text), 15);
    if (!found) return false;
    const mouse = (...actions) => this.ask("/actions", { actions: [{ type: "pointer", id: "mouse", parameters: { pointerType: "mouse" }, actions }] });
    await this.run(`window.presses = 0; addEventListener("click", () => window.presses++, true)`);
    await mouse({ type: "pointerMove", duration: 0, x: 0, y: 0, origin: found }, { type: "pointerDown", button: 0 });
    await this.run("redrawMissing()");
    await mouse({ type: "pointerUp", button: 0 });
    await wait(200);
    return await this.run("return window.presses") === 1;
  }
  async keys(...downs) {
    const actions = [...downs.map((value) => ({ type: "keyDown", value })), ...downs.reverse().map((value) => ({ type: "keyUp", value }))];
    await this.ask("/actions", { actions: [{ type: "key", id: "keys", actions }] });
  }
  drop(paths) {
    return this.run(`window.__TAURI__.event.emit("tauri://drag-drop", { paths: arguments[0], position: { x: 1, y: 1 } })`, paths);
  }
  async picture(name) {
    if (env.DMM_PICTURES) fs.writeFileSync(join(env.DMM_PICTURES, `${name}.png`), Buffer.from(await this.ask("/screenshot"), "base64"));
  }
  async close() {
    await this.ask("", undefined, "DELETE").catch(() => {});
    this.driver.kill();
  }
}

// ---- The game's window ----

class Screen {
  constructor(steam) { this.steam = steam; this.number = 0; }
  async order(what, seconds = 10) {
    // Not its plain name, or the manager would take this for the game.
    if (spawnSync("pgrep", ["-f", "^[.]/Defilade[.]exe"]).status !== 0) return null;
    const number = ++this.number;
    fs.writeFileSync(join(this.steam, "me.tmp"), `${number} ${what}`);
    fs.renameSync(join(this.steam, "me.tmp"), join(this.steam, "me.txt"));
    return until(() => {
      try {
        const said = JSON.parse(fs.readFileSync(join(this.steam, "said.txt")));
        return said.number === number && said;
      } catch { return null; }
    }, seconds);
  }
  async seen() { return ((await this.order("look", 3))?.seen ?? []).join("\n"); }
  shows(text, seconds = 25) { return until(async () => (await this.seen()).includes(text), seconds); }
  press(text, seconds = 15) { return until(async () => (await this.order(`click ${text}`))?.good, seconds); }
  async picture(name) { if (env.DMM_PICTURES) await this.order(`picture ${join(env.DMM_PICTURES, `${name}.png`)}`); }
}

// ---- An evening: a host who waits in a lobby, and somebody who has never seen any of it ----

async function evening(name, { host: hosts, me: mine, settings = {}, pack = "game.pck", role = "host", newer = "" }, way) {
  console.log(name);
  current = name.replace(/\W+/g, "-");
  const place = join(env.DMM_TRY, name.replace(/\W+/g, "-"));
  const steam = join(place, "steam");
  const temp = join(place, "tmp");
  const bin = join(place, "bin");
  for (const d of [steam, temp, bin, join(place, "me/Downloads"), join(place, "me/config")]) fs.mkdirSync(d, { recursive: true });
  fs.copyFileSync(new URL("steam.sh", import.meta.url), join(bin, "xdg-open"));
  const host = pc(join(place, "host"), "hostgame", pack);
  const me = pc(join(place, "me"), "Defilade.exe", pack);
  fs.writeFileSync(join(me.game, "mods/DefiladeSE/dmm-loader.dll"), LOADER);
  fs.writeFileSync(join(host.game, "libsentry.windows.release.x86_64.dll"), LOADER);
  hosts(host);
  mine(me);
  fs.writeFileSync(join(place, "me/config/settings.json"), JSON.stringify({ game_dir: me.game, check_updates: true, modded_lobbies: true, ...settings }));
  spawnSync(env.DMM_PUT, [host.game], { stdio: "inherit" });
  const vars = { DMM_STEAM: steam, DMM_PORT: String(port + 20000), TMPDIR: temp };
  const hosting = spawn(join(host.game, "hostgame"), pack === "game.pck" ? ["--headless"] : ["--rendering-driver", "opengl3", "--audio-driver", "Dummy"], { env: { ...env, ...vars, DMM_ROLE: role, XDG_DATA_HOME: host.roaming }, stdio: ["ignore", fs.openSync(join(place, "host.log"), "w"), "inherit"] });
  const manager = new Window();
  const screen = new Screen(steam);
  const home = join(place, "me");
  // Which manager is the newest one, as the check hears it: "" for this one, a version, or "x" for no answer.
  const out = (version) => fs.writeFileSync(join(place, "newest.txt"), version);
  out(newer);
  // Every other check fails at once, because nothing listens there.
  const offline = Object.fromEntries(["https_proxy", "HTTPS_PROXY", "http_proxy", "HTTP_PROXY", "all_proxy", "ALL_PROXY"].map((k) => [k, "http://127.0.0.1:9"]));
  const open = () => manager.open(home, bin, { ...vars, ...offline, no_proxy: "127.0.0.1", NO_PROXY: "127.0.0.1", DMM_TEST_NEWER: `@${join(place, "newest.txt")}`, DMM_CONFIG_DIR: join(home, "config"), DMM_ROAMING: me.roaming, DMM_GAME: me.game });
  let turn = 0;
  const tell = (what) => fs.writeFileSync(join(steam, "host.txt"), `${++turn} ${what}`);
  // As a browser saves it, with the name that Nexus Mods gives.
  const download = (id, page, options) => {
    const made = join(place, "made", id);
    mod(join(place, "made"), id, options);
    const file = join(home, "Downloads", `${NAMES[id]} ${page} 1 2026-12-19T08-10Z kd82Hs.zip`);
    spawnSync("python3", ["-m", "zipfile", "-c", file, made]);
    return file;
  };
  const opened = () => (fs.existsSync(join(steam, "opened.txt")) ? fs.readFileSync(join(steam, "opened.txt"), "utf8").trim().split("\n") : []);
  try {
    await open();
    // Both are added to the page by the program (src-tauri/src/lobby), so only the real window shows whether they are there.
    const added = () => manager.run(`return ["lobby-mods", "modded-lobbies", "lobby-back"].filter((id) => !document.getElementById(id)).join()`);
    check("the switch and the way to the lobbies are in the window", await until(async () => await added() === "", 5), `missing: ${await added()}`);
    // As the green button in Steam does.
    const fromSteam = () => spawn(join(bin, "xdg-open"), ["steam://rungameid/5246700"], { env: { ...env, ...vars, DMM_ROAMING: me.roaming, DMM_GAME: me.game }, stdio: "ignore" });
    const hostRuns = () => { try { return fs.readFileSync(join(steam, "host-runs.txt"), "utf8"); } catch { return ""; } };
    await way({ out, fromSteam, hostRuns, manager, screen, tell, download, opened, me, host, open });
  } catch (e) {
    check("goes through", false, e.stack);
  } finally {
    if (failed) console.log("The game showed:\n" + await screen.seen(), "\nThe manager:\n" + await manager.text().catch(() => ""));
    await manager.close();
    hosting.kill();
  }
}

// Somebody who doesn't read: presses the button that stands out, in the game or in the manager's window, and
// downloads what the manager opened a page for. Goes to the other window only when nothing is left to press in this one.
// Ends when nothing stands out any more in either. Returns how many presses it took, or null if it goes in circles.
async function follow({ manager, screen, opened, download, files = {} }, most = 25) {
  const pressed = [];
  const got = new Set();
  let copied = false;
  let idle = 0;
  for (let looked = 0; looked < 200 && idle < 24; looked++) {
    const seen = await screen.seen();
    const main = /\[(.+)\] \(main\)/.exec(seen)?.[1];
    const inManager = await manager.main();
    const page = opened().map((o) => /mods\/(\d+)/.exec(o)?.[1]).find((n) => n && files[n] && !got.has(n));
    let did = "";
    if (page) {
      got.add(page);
      const file = download(files[page][0], page, files[page][1]);
      await wait(4000); // The manager may find it by itself.
      if (!/^Add /.test(await manager.main() ?? "")) {
        await manager.drop([file]);
        await wait(1500);
        did = "drop the download on the manager";
      }
    } else if (inManager && !/^(Play|Stop game)/.test(inManager)) {
      if (await manager.press(inManager, 1)) did = `manager: ${inManager}`;
    } else if (main) {
      if (await screen.press(main, 1)) did = `game: ${main}`;
    } else if (!copied && /press Ctrl\+V/.test(seen)) {
      // The manager may have it already.
      copied = true;
      await wait(2500);
      if (await manager.main() !== inManager) continue;
      await manager.keys("\uE009", "v");
      did = "manager: Ctrl+V";
    }
    if (did) {
      idle = 0;
      pressed.push(did);
      if (env.DMM_PICTURES) {
        const n = `${current}-${String(pressed.length).padStart(2, "0")}`;
        await wait(900);
        await Promise.all([manager.picture(`${n}-manager`), screen.picture(`${n}-game`)]);
      }
      if (pressed.length >= most) return console.log(`        ${pressed.join("\n        ")}`), null;
    } else idle++;
    await wait(500);
  }
  console.log(`        ${pressed.join("\n        ")}`);
  return pressed.length;
}

async function enter({ manager, screen }) {
  check("Play", await manager.press("Play"));
  if (!await screen.press("Join Ana's lobby", 60)) throw new Error("The game didn't open");
  check("the question comes", await screen.shows("May these mods be on in this lobby's matches?"));
}

// What the game asked the manager for, and what the manager knows of it.
async function why({ manager, me }) {
  const files = ["here", "wanted", "opened", "state"].map((name) => {
    const file = join(me.mods, name === "state" ? "dmm_live" : "dmm_lobby", `${name}.json`);
    return `${name}: ${fs.existsSync(file) ? fs.readFileSync(file, "utf8") : "none"}`;
  });
  const knows = await manager.run(`return Promise.all([invoke("lobby_here", { preset: "" }), invoke("lobby_wanted", { seen: 0 })]).then((all) => JSON.stringify([...all, view.running, view.live, document.body.inert, [...document.querySelectorAll("dialog[open]")].map((d) => d.id)]), String)`).catch(String);
  return [...files, `the manager: ${knows}`, await manager.text()].join("\n        ");
}

// From the main menu to the page before joining, for a lobby whose mods aren't all here.
async function choose({ manager, screen, hostRuns }) {
  check("the host's lobby is open", await until(hostRuns, 30));
  check("Play", await manager.press("Play"));
  if (!await screen.press("MODDED MULTIPLAYER", 60)) throw new Error("The game didn't open, or has no button of ours");
  check("the lobby is in the list", await screen.shows("Snow night"), await screen.seen());
  await screen.picture(`${current}-list`);
  await screen.press("Snow night");
  await screen.press("JOIN");
  check("the page says what is missing", await screen.shows("stays off for everyone", 5) || await screen.shows("may run for the others", 1), await screen.seen());
  await screen.picture(`${current}-page`);
}

async function match({ screen, tell }, on, off = []) {
  tell("start");
  // Before it is decided, mods can look on for a moment, because the game isn't connected yet.
  await screen.shows("BATTLE");
  await wait(3000);
  check(`in the match: ${on.join(", ") || "none"}`, await until(async () => {
    const seen = await screen.seen();
    return on.every((m) => seen.includes(`${m}: running`)) && off.every((m) => seen.includes(`${m}: off`));
  }, 8), await screen.seen());
}

const newer = { version: "2.0", more: "var newer := 1" };
const ways = {
  "Has all mods": [{
    host: (pc) => mod(pc.mods, "snow", { page: 78 }),
    me: (pc) => mod(pc.mods, "snow", { page: 78 }),
  }, async (all) => {
    await enter(all);
    check("one press is enough", (await follow(all)) === 1);
    await match(all, ["Snow"]);
    all.tell("end");
    check("still agreed after the match", await all.screen.shows("Mods: everyone agreed", 10), await all.screen.seen());
    check("and not asked again", !await all.screen.shows("May these mods be on in this lobby's matches?", 4));
    await match(all, ["Snow"]);
  }],

  "One mod is missing": [{
    host: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => mod(pc.mods, "snow", { page: 78 }),
  }, async (all) => {
    await enter(all);
    check("the way to the missing mod", await all.screen.press("GET MISSING MODS"));
    const presses = await follow({ ...all, files: { 77: ["rain"] } });
    check("the buttons that stand out lead there", presses !== null && presses <= 7, `${presses} presses`);
    await match(all, ["Rain", "Snow"]);
  }],

  "Another version is running": [{
    host: (pc) => { mod(pc.mods, "rain", { page: 77, ...newer }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.mods, "snow", { page: 78 }); },
  }, async (all) => {
    await enter(all);
    check("the way to the missing mod", await all.screen.press("GET MISSING MODS"));
    const presses = await follow({ ...all, files: { 77: ["rain", newer] } });
    check("the buttons that stand out lead there", presses !== null, "in circles");
    await match(all, ["Rain", "Snow"]);
  }],

  "The manager was closed after Play": [{
    host: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => mod(pc.mods, "snow", { page: 78 }),
  }, async (all) => {
    await enter(all);
    await all.manager.close();
    // During a game it only hides, and the driver finds no way back to a hidden window. So this one ends for good, as from the task manager.
    const windows = spawnSync("pgrep", ["-af", "defilade-mod-manager"], { encoding: "utf8" }).stdout.split("\n").filter((l) => l && !l.includes("--guard") && !l.includes("pgrep"));
    for (const line of windows) try { process.kill(parseInt(line)); } catch {}
    check("the way to the missing mod", await all.screen.press("GET MISSING MODS"));
    check("is told to open the manager", await all.screen.shows("open it if it is closed", 5), await all.screen.seen());
    await all.open();
    check("which then shows the list", await until(async () => (await all.manager.text()).includes("Get the mods for Lobby of Ana"), 15), await all.manager.text());
    const presses = await follow({ ...all, files: { 77: ["rain"] } });
    check("the buttons that stand out lead there", presses !== null && presses <= 9, `${presses} presses`);
    await match(all, ["Rain", "Snow"]);
  }],

  "The host changes mods meanwhile": [{
    host: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.mods, "roads", { page: 79 }); },
    me: () => {},
  }, async (all) => {
    await until(() => fs.existsSync(join(all.host.place, "../steam/76561198000000001.json")), 20);
    all.tell("without roads");
    await enter(all);
    check("the way to the missing mod", await all.screen.press("GET MISSING MODS"));
    await until(async () => (await all.manager.text()).includes("Heavy Rain"));
    await all.manager.press("Open first page");
    all.tell("with roads");
    check("the manager shows the new one, too", await until(async () => (await all.manager.text()).includes("Better Roads"), 10), await all.manager.text());
    const presses = await follow({ ...all, files: { 77: ["rain"], 79: ["roads"] } });
    check("the buttons that stand out lead there", presses !== null && presses <= 9, `${presses} presses`);
    await match(all, ["Rain", "Roads"]);
    const presets = JSON.parse(fs.readFileSync(join(all.me.place, "config/presets.json")));
    check("one preset is kept for that lobby", JSON.stringify(presets).split('"Lobby of Ana').length === 2, JSON.stringify(presets));
  }],

  "One mod has no page": [{
    host: (pc) => { mod(pc.mods, "rain"); mod(pc.mods, "roads", { page: 79 }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => mod(pc.mods, "snow", { page: 78 }),
  }, async (all) => {
    await enter(all);
    check("the way to the missing mods", await all.screen.press("GET MISSING MODS"));
    await follow({ ...all, files: { 79: ["roads"] } }, 9);
    await all.screen.press("CLOSE", 3);
    check("can still agree to the others", await all.screen.press("AGREE"), await all.screen.seen());
    await match(all, ["Roads", "Snow"], ["Rain"]);
    check("and in the match why one is off", await all.screen.shows("Heavy Rain isn't part of that", 5), await all.screen.seen());
  }],

  "Another preset in the lobby": [{
    host: (pc) => { mod(pc.mods, "roads", { page: 79 }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => {
      mod(pc.mods, "rain", { page: 77 });
      mod(pc.mods, "snow", { page: 78 });
      mod(pc.off, "roads", { page: 79 });
      const preset = (name, ...on) => ({ name, mods: ["rain", "roads", "snow"].map((id) => ({ id, name: NAMES[id], on: on.includes(id) })) });
      fs.writeFileSync(join(pc.place, "config/presets.json"), JSON.stringify({ current: 0, list: [preset("Everyday", "rain", "snow"), preset("With Ana", "roads", "snow")] }));
    },
  }, async (all) => {
    const choose = async (name) => {
      await all.manager.run(`document.getElementById("preset").click()`);
      return all.manager.press(name);
    };
    const title = (text) => until(async () => (await all.manager.text()).includes(text), 10);
    await enter(all);
    check("the other preset can be chosen", await choose("With Ana"));
    check("and shows what can be done now", await title("Use With Ana in the running game"), await all.manager.text());
    await wait(600); // A press right after the window opened may be the second half of a double click.
    check("loads", await all.manager.press("Load 1 mod") && await title("Loaded Better Roads"), await all.manager.text());
    await wait(600);
    check("takes out", await all.manager.press("Take out 1 mod"));
    check("it is the preset in use then", await title("With Ana is the preset in use now"), await all.manager.text());
    await all.manager.press("Close");
    check("nothing is left to save", !(await all.manager.buttons()).includes("Save"));
    check("the game asks about the new ones", await all.screen.press("AGREE"), await all.screen.seen());
    await match(all, ["Roads", "Snow"]);
    const { list } = JSON.parse(fs.readFileSync(join(all.me.place, "config/presets.json")));
    check("the first preset is as it was", list[0].name === "Everyday" && list[0].mods.filter((m) => m.on).map((m) => m.id).join() === "rain,snow", JSON.stringify(list));
  }],

  "Another preset during a match, and back again": [{
    host: (pc) => { mod(pc.mods, "roads", { page: 79 }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => {
      mod(pc.mods, "rain", { page: 77 });
      mod(pc.mods, "snow", { page: 78 });
      mod(pc.off, "roads", { page: 79 });
      const preset = (name, ...on) => ({ name, mods: ["rain", "roads", "snow"].map((id) => ({ id, name: NAMES[id], on: on.includes(id) })) });
      fs.writeFileSync(join(pc.place, "config/presets.json"), JSON.stringify({ current: 0, list: [preset("Everyday", "rain", "snow"), preset("With Ana", "roads", "snow")] }));
    },
  }, async (all) => {
    const { manager, screen } = all;
    const choose = async (name) => {
      await manager.run(`document.getElementById("preset").click()`);
      return manager.press(name);
    };
    const shows = (text) => until(async () => (await manager.text()).includes(text), 10);
    await enter(all);
    check("agrees", await screen.press("AGREE"), await screen.seen());
    await match(all, ["Snow"], ["Roads"]);
    check("the other preset can be chosen", await choose("With Ana"));
    check("the window says what to wait for", await shows("not right now"), await manager.text());
    await wait(600);
    await manager.picture(`${current}-in-the-match`);
    check("both can be asked for", await manager.press("Load 1 mod when possible") && await manager.press("Take out 1 mod not on the list when possible"), await manager.text());
    check("nothing goes into the running match", await wait(3000) || !(await screen.seen()).includes("Roads: running"), await screen.seen());
    all.tell("end");
    check("it is the preset in use then", await shows("With Ana is the preset in use now") || await shows("With Ana is the preset in use now"), await manager.text());
    check("the same files as at the others", !(await manager.text()).includes("other files"), await manager.text());
    await manager.press("Close");
    // Changed their mind, before they answered in the game.
    check("back to the first", await choose("Everyday"), await manager.text());
    await wait(600);
    check("loads", await manager.press("Load 1 mod") && await shows("Loaded Heavy Rain"), await manager.text());
    await wait(600);
    check("takes out the other", await manager.press("Take out 1 mod"), await manager.text());
    check("it is in use again", await shows("Everyday is the preset in use now"), await manager.text());
    await manager.press("Close");
    await wait(6000);
    await follow(all, 4);
    await match(all, ["Snow"], ["Roads"]);
    const { list } = JSON.parse(fs.readFileSync(join(all.me.place, "config/presets.json")));
    const on = list.map((p) => p.mods.filter((m) => m.on).map((m) => m.id).sort().join());
    check("both presets are as they were", on.join(" ") === "rain,snow roads,snow", on.join(" "));
  }],

  "An update that doesn't load": [{
    host: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.mods, "snow", { page: 78 }); },
  }, async (all) => {
    const { manager, me, screen } = all;
    const version = () => JSON.parse(fs.readFileSync(join(me.mods, "rain/mod.json"))).version;
    await enter(all);
    await manager.drop([all.download("rain", 77, { version: "2.0", more: "func (" })]);
    check("warns first", await until(async () => (await manager.text()).includes("It needs a closer look"), 10), await manager.text());
    await manager.run(`for (const box of document.querySelectorAll("#review input[type=checkbox]:not(:checked)")) box.click()`);
    check("can be added anyway", await manager.press("Add"), await manager.text());
    await manager.press("Replace", 5);
    check("the old version is back", await until(async () => (await manager.text("#message")).includes("Heavy Rain is on again in the version you had before."), 20), await manager.text());
    console.log(`        ${await manager.text("#message")}`);
    await manager.picture(`${current}-back`);
    check("its files are the old ones", version() === "1.0" && !fs.readFileSync(join(me.mods, "rain/main.gd"), "utf8").includes("func ("));
    await wait(3000);
    check("nothing is missing in the lobby", !(await screen.seen()).includes("GET MISSING MODS"), await screen.seen());
    await follow(all, 4);
    await match(all, ["Rain", "Snow"]);
    all.tell("end");
    await manager.press("Stop game");
    await manager.press("Stop", 3);
    check("the game is closed", await until(async () => (await manager.text()).includes("Play with"), 30), await manager.text());
    await wait(3000);
    check("the report blames nobody for the change", !(await manager.text()).includes("Mods were changed"), await manager.text());
  }],
  "The match starts too early": [{
    host: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => mod(pc.mods, "snow", { page: 78 }),
  }, async (all) => {
    await enter(all);
    await all.screen.press("GET MISSING MODS");
    await until(async () => (await all.manager.text()).includes("Heavy Rain"));
    await all.manager.press("Open first page");
    all.tell("start");
    await all.screen.shows("BATTLE");
    const file = all.download("rain", 77);
    await wait(4000);
    if (!await all.manager.press("Add 1 download", 2)) await all.manager.drop([file]);
    await wait(2500);
    const text = await all.manager.text();
    check("nothing stands out that can't work now", !/^Load.*game$/.test(await all.manager.main() ?? ""), `${await all.manager.main()}\n${text}`);
    check("the window says what to wait for", /match|battle/i.test(text), text);
    await all.manager.picture(`${current}-in-the-match`);
    all.tell("end");
    await all.screen.shows("LOBBY");
    const presses = await follow({ ...all, files: {} });
    check("after the match the bright buttons go on", presses !== null, "in circles");
    await match(all, ["Rain", "Snow"]);
  }],

  "Closes the game halfway": [{
    host: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => mod(pc.mods, "snow", { page: 78 }),
  }, async (all) => {
    await enter(all);
    await all.screen.press("GET MISSING MODS");
    await until(async () => (await all.manager.text()).includes("Heavy Rain"));
    await wait(4000); // The manager looks every few seconds which lobby this is.
    await all.screen.order("quit", 1);
    check("the game is gone", await until(async () => (await all.screen.order("look", 1)) === null, 15));
    check("the manager notices", await until(async () => /Defilade is closed now|Go back to the lobby/.test(await all.manager.text()), 25), await all.manager.text());
    const presses = await follow({ ...all, files: { 77: ["rain"] } });
    check("the buttons that stand out lead back into the lobby", presses !== null && presses <= 9, `${presses} presses`);
    await match(all, ["Rain", "Snow"]);
  }],

  "Has a mod that the host lacks": [{
    host: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => { mod(pc.mods, "roads", { page: 79 }); mod(pc.mods, "snow", { page: 78 }); },
  }, async (all) => {
    await enter(all);
    check("the way to the missing mod", await all.screen.press("GET MISSING MODS"));
    const presses = await follow({ ...all, files: { 77: ["rain"] } });
    check("the buttons that stand out lead there", presses !== null && presses <= 7, `${presses} presses`);
    await match(all, ["Rain", "Snow"], ["Roads"]);
  }],

  "Restarts into the lobby": [{
    host: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => { mod(pc.mods, "roads", { page: 79 }); mod(pc.mods, "snow", { page: 78 }); },
  }, async (all) => {
    const { manager, screen, me } = all;
    const bar = () => manager.run(`const bar = document.getElementById("lobby-back"); return bar.checkVisibility() ? bar.innerText : ""`);
    await enter(all);
    check("the way to the missing mod", await screen.press("GET MISSING MODS"));
    check("the manager shows the list", await until(async () => (await manager.text()).includes("Heavy Rain")), await why(all));
    await manager.drop([all.download("rain", 77)]);
    check("a restart is offered", await manager.press("Restart into the lobby", 15), await manager.text());
    const back = async () => (await manager.text("#message")).includes("You're back in the lobby.");
    check("the bar says what happens", await until(async () => (await bar()).includes("Going back to the lobby"), 30), await bar());
    check("the manager says when it is done", await until(back, 40), await manager.text());
    check("the question comes again", await screen.shows("May these mods be on in this lobby's matches?"));
    check("one press is enough then", (await follow(all)) === 1);
    await match(all, ["Rain", "Snow"], ["Roads"]);
    all.tell("end");
    await screen.shows("LOBBY of Ana");
    screen.order("quit", 1);
    check("the way back to the own mods", await manager.press("Back to Default", 30), await bar());
    check("which are on again", await until(() => ["roads", "snow"].every((id) => fs.existsSync(join(me.mods, id))) && !fs.existsSync(join(me.mods, "rain")), 10), fs.readdirSync(me.mods).join());
    check("nothing is left to do", await until(async () => !(await bar()), 10), await bar());
  }],

  "The manager's window is busy": [{
    host: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => mod(pc.mods, "snow", { page: 78 }),
  }, async (all) => {
    await enter(all);
    await all.manager.run(`document.getElementById("paste-list").click()`);
    await until(async () => /list/i.test(await all.manager.text()));
    check("the way to the missing mod", await all.screen.press("GET MISSING MODS"));
    await wait(4000);
    check("what is open there stays", !(await all.manager.text()).includes("Get the mods for"), await all.manager.text());
    check("and the game says to press Ctrl+V", (await all.screen.seen()).includes("Ctrl+V"), await all.screen.seen());
    await all.manager.keys("\uE00C");
    check("afterwards the list opens", await until(async () => (await all.manager.text()).includes("Get the mods for Lobby of Ana"), 10), await all.manager.text());
    const presses = await follow({ ...all, files: { 77: ["rain"] } });
    check("the buttons that stand out lead there", presses !== null && presses <= 7, `${presses} presses`);
    await match(all, ["Rain", "Snow"]);
  }],

  "Downloads the wrong version": [{
    host: (pc) => { mod(pc.mods, "rain", { page: 77, ...newer }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => mod(pc.mods, "snow", { page: 78 }),
  }, async (all) => {
    await enter(all);
    check("the way to the missing mod", await all.screen.press("GET MISSING MODS"));
    await follow({ ...all, files: { 77: ["rain"] } }, 9);
    const text = await all.manager.text();
    check("the manager says that it is another version", /You have 1\.0, the list has 2\.0/.test(text), text);
    await all.manager.picture(`${current}-says`);
    await all.manager.drop([all.download("rain", 77, newer)]);
    await wait(2500);
    const presses = await follow({ ...all, files: {} });
    check("the right one leads there", presses !== null && presses <= 9, `${presses} presses`);
    await match(all, ["Rain", "Snow"]);
  }],

  "Leaves and comes back": [{
    host: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => mod(pc.mods, "snow", { page: 78 }),
  }, async (all) => {
    await enter(all);
    await all.screen.press("GET MISSING MODS");
    await until(async () => (await all.manager.text()).includes("Heavy Rain"));
    await all.screen.press("CLOSE");
    await wait(1200);
    await all.screen.press("DECIDE LATER", 2);
    await wait(1000); // Right after it, a click isn't meant for the page underneath.
    check("leaves", await all.screen.press("Leave", 5) && await all.screen.shows("Join Ana's lobby", 5), await all.screen.seen());
    const presses = await follow({ ...all, files: { 77: ["rain"] } });
    check("gets the mod in the main menu", presses !== null && presses <= 5, `${presses} presses`);
    check("and joins again", await all.screen.press("Join Ana's lobby"));
    check("is asked", await all.screen.shows("May these mods be on in this lobby's matches?"));
    check("one press is enough then", (await follow(all)) === 1);
    await match(all, ["Rain", "Snow"]);
  }],

  "Plays without mods and is asked in the chat": [{
    host: (pc) => { mod(pc.mods, "rain", { page: 77, label: "host" }); mod(pc.mods, "snow", { page: 78 }); },
    me: () => {},
  }, async (all) => {
    all.fromSteam();
    if (!await all.screen.press("Join Ana's lobby", 60)) throw new Error("The game didn't open");
    check("the question comes in the chat", await all.screen.shows("[Y]", 40), await all.screen.seen());
    await wait(3500); // An answer sooner than anybody could read is asked back.
    await all.screen.order("say y");
    await wait(4000);
    await all.screen.picture(`${current}-chat`);
    all.tell("start");
    check("the mod runs at the host", await until(() => all.hostRuns() === "rain", 12), all.hostRuns());
  }],

  "Plays without mods and says no": [{
    host: (pc) => mod(pc.mods, "rain", { page: 77, label: "host" }),
    me: () => {},
  }, async (all) => {
    all.fromSteam();
    if (!await all.screen.press("Join Ana's lobby", 60)) throw new Error("The game didn't open");
    check("the question comes in the chat", await all.screen.shows("[Y]", 40), await all.screen.seen());
    await wait(1500);
    await all.screen.order("say no thanks");
    await wait(4000);
    all.tell("start");
    await wait(6000);
    check("no mod runs at the host", all.hostRuns() === "", all.hostRuns());
  }],

  "Agrees without reading": [{
    host: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => mod(pc.mods, "snow", { page: 78 }),
  }, async (all) => {
    await enter(all);
    check("agrees", await all.screen.press("AGREE"));
    check("is told that something is missing", await all.screen.shows("missing", 5), await all.screen.seen());
    await match(all, ["Snow"], ["Rain"]);
    check("and in the match why it is off", await all.screen.shows("Heavy Rain isn't part of that", 5), await all.screen.seen());
  }],

  "Gets the mods of a lobby in the list": [{
    pack: "modded.pck",
    host: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => mod(pc.mods, "snow", { page: 78 }),
  }, async (all) => {
    const { screen, manager } = all;
    await choose(all);
    check("the list goes to the manager", await screen.press("GET THEM FIRST"), await screen.seen());
    await manager.run(`dispatchEvent(new Event("focus"))`);
    check("which shows it", await until(async () => (await manager.text()).includes("Get the mods for Lobby Snow night"), 3), await why(all));
    const presses = await follow({ ...all, files: { 77: ["rain"] } });
    check("the buttons that stand out lead into the lobby", presses !== null && presses <= 9, `${presses} presses`);
    check("and everybody has agreed", await until(() => all.hostRuns() === "yes 2", 10), all.hostRuns());
  }],

  "Restarts into a lobby from the list": [{
    pack: "modded.pck",
    host: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => { mod(pc.mods, "roads", { page: 79 }); mod(pc.mods, "snow", { page: 78 }); },
  }, async (all) => {
    const { screen, manager, me } = all;
    await choose(all);
    check("the list goes to the manager", await screen.press("GET THEM FIRST"), await screen.seen());
    await manager.run(`dispatchEvent(new Event("focus"))`);
    check("the manager shows the list", await until(async () => (await manager.text()).includes("Get the mods for Lobby Snow night"), 15), await why(all));
    await manager.drop([all.download("rain", 77)]);
    check("the mod is added", await until(async () => (await manager.text()).includes("Added Heavy Rain."), 30), await manager.text());
    check("a press counts once, also if the window redraws meanwhile", await manager.pressSlowly("Restart into the lobby"), await manager.text());
    check("the manager says when it is done", await until(async () => (await manager.text("#message")).includes("You're in the lobby."), 60), await manager.text());
    check("the lobby's own mods are on", ["rain", "snow"].every((id) => fs.existsSync(join(me.mods, id))) && !fs.existsSync(join(me.mods, "roads")), fs.readdirSync(me.mods).join());
    check("the question comes", await screen.shows("May these mods be on in this lobby's matches?"), await screen.seen());
    // The room behind it has a button of its own that stands out: Ready, once or before the question as well.
    const more = await follow(all);
    check("one press is enough then, and one for Ready", more >= 1 && more <= 3, `${more} presses`);
    check("and everybody has agreed", await until(() => all.hostRuns() === "yes 2", 10), all.hostRuns());
  }],

  "Turns modded lobbies off and on": [{
    pack: "modded.pck",
    settings: { modded_lobbies: undefined, multiplayer_mods: false }, // As 0.6.2 left the file.
    host: (pc) => mod(pc.mods, "snow", { page: 78 }),
    me: (pc) => mod(pc.mods, "snow", { page: 78 }),
  }, async ({ manager, screen, me }) => {
    await manager.run(`document.getElementById("options-button").click()`);
    await manager.run(`document.getElementById("lobby-mods").scrollIntoView({ block: "center" })`);
    await manager.picture(`${current}-options`);
    const saved = () => JSON.parse(fs.readFileSync(join(me.place, "config/settings.json"), "utf8")).modded_lobbies;
    const flip = async () => (await manager.run(`document.getElementById("lobby-mods").click()`), wait(500));
    check("the switch under Options is on at first", saved() === undefined && await manager.run(`return document.getElementById("lobby-mods").checked`));
    await flip();
    check("goes off", saved() === false);
    await flip();
    check("and on", saved() === true);
    await flip();
    await manager.keys("\uE00C");
    check("the window has a way to modded lobbies", await manager.press("Modded lobbies"), await manager.text());
    check("which says that they are experimental", /experimental/.test(await manager.text()), await manager.text());
    await wait(300);
    await manager.picture(`${current}-asks`);
    check("and turns them on", await manager.press("Turn it on"), await manager.text());
    check("then says where they are", await until(async () => (await manager.text()).includes("choose Modded Multiplayer in Defilade's main menu"), 10), await manager.text());
    check("and starts the game", await manager.press("Play"));
    check("where the list opens", await screen.press("MODDED MULTIPLAYER", 60) && await screen.shows("Snow night", 20), await screen.seen());
    check("the switch under Options is on", await manager.run(`return document.getElementById("lobby-mods").checked`));
  }],

  "An update of the manager is out": [{
    pack: "modded.pck",
    newer: "0.9.0",
    host: (pc) => mod(pc.mods, "snow", { page: 78 }),
    me: (pc) => mod(pc.mods, "snow", { page: 78 }),
  }, async ({ manager, screen, out }) => {
    check("Play", await manager.press("Play"));
    if (!await screen.press("MODDED MULTIPLAYER", 60)) throw new Error("The game didn't open, or has no button of ours");
    check("the page says what to do", await screen.shows("Update the mod manager first") && await screen.shows("Version 0.9.0 is out", 2), await screen.seen());
    await wait(500);
    await screen.picture(`${current}-page`);
    check("and no list opens", !(await screen.seen()).includes("Snow night"), await screen.seen());
    check("Close leads back to the menu", await screen.press("Close") && await until(async () => !(await screen.seen()).includes("Update the mod manager first"), 3), await screen.seen());
    check("where the button says it again", await screen.press("MODDED MULTIPLAYER") && await screen.shows("Update the mod manager first", 3), await screen.seen());
    check("the manager's window has the button for it", await until(async () => (await manager.text()).includes("Version 0.9.0 of this manager is out"), 5), await manager.run("return JSON.stringify([manager, typeof drawIssues, document.scripts.length])") + await manager.text());
    await manager.picture(`${current}-manager`);
    out("");
    // The manager looks at most every 5 seconds, however often somebody presses.
    await wait(5500);
    check("once it's the newest, the list opens by itself", await screen.press("Try again") && await screen.shows("Snow night", 20), await screen.seen());
  }],

  "An update comes out while the room is open": [{
    pack: "modded.pck",
    role: "friend",
    host: (pc) => mod(pc.mods, "snow", { page: 78 }),
    me: (pc) => mod(pc.mods, "snow", { page: 78 }),
  }, async ({ manager, screen, out, me }) => {
    const page = "Update the mod manager first";
    const start = async (seconds, good) => until(async () => /^\[Start\]( \(main\))?$/mi.test(await screen.seen()) === good, seconds);
    // As if the 20 minutes until the next check were over.
    const look = () => fs.writeFileSync(join(me.mods, "dmm_lobby/again.json"), "{}");
    check("Play", await manager.press("Play"));
    if (!await screen.press("MODDED MULTIPLAYER", 60)) throw new Error("The game didn't open, or has no button of ours");
    check("opens a lobby", await screen.press("Host a lobby") && await screen.press("Create"), await screen.seen());
    if (await screen.shows("May these mods be on in this lobby's matches?", 20)) await screen.press("AGREE");
    check("START is there once the friend is ready", await start(20, true), await screen.seen());
    out("0.9.0");
    look();
    check("the page comes by itself", await screen.shows(page, 15), await screen.seen());
    await screen.picture(`${current}-page`);
    check("Close leads back to the room", await screen.press("Close") && await until(async () => !(await screen.seen()).includes(page), 3), await screen.seen());
    check("START waits, and the room says why", await start(3, false) && await screen.shows("Update it first", 3), await screen.seen());
    await screen.picture(`${current}-room`);
    await wait(5000);
    check("the page comes only once", !(await screen.seen()).includes(page), await screen.seen());
    check("nobody is thrown out", (await screen.seen()).includes("Ana"), await screen.seen());
    out("");
    look();
    check("and START is back once it's the newest again", await start(20, true), await screen.seen());
  }],

  "Closes the manager while a mod waits": [{
    host: (pc) => mod(pc.mods, "snow", { page: 78 }),
    me: (pc) => { mod(pc.mods, "snow", { page: 78 }); mod(pc.off, "rain", { page: 77 }); },
  }, async (all) => {
    const { manager, me } = all;
    await enter(all);
    await follow(all);
    await match(all, ["Snow"]);
    await until(() => manager.run("return view.live_busy"));
    await manager.run(`document.querySelector('#mods input[aria-label*="Heavy Rain"]').click()`);
    check("it waits for the end of the match", await until(async () => (await manager.text("#mods")).includes("Off, waits")), await manager.text());
    await manager.press("Stop game"); // And doesn't answer the question.
    spawnSync("wmctrl", ["-c", "Defilade Mod Management"]);
    check("the window is gone", await until(() => manager.run("return document.hidden")));
    all.tell("end");
    check("the mod comes all the same", await until(() => fs.readFileSync(join(me.mods, "dmm_live/late.json"), "utf8").includes('"rain"'), 30));
  }],
};

// Presses anything anywhere. SEED=<number> repeats a run, as far as two windows can be repeated.
// Only runs if it is asked for by name.
ways["Presses at random"] = [{
  host: (pc) => { mod(pc.mods, "rain", { page: 77, ...newer }); mod(pc.mods, "snow", { page: 78 }); },
  me: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.off, "roads", { page: 79 }); },
}, async (all) => {
  let seed = Number(env.SEED ?? Date.now() % 100000);
  console.log(`        SEED=${seed}`);
  const random = (n) => (seed = (seed * 48271) % 2147483647) % n;
  const { manager, screen } = all;
  const files = { 77: ["rain", newer], 78: ["snow"], 79: ["roads"] };
  const got = new Set();
  const log = [];
  const odd = new Set();
  let agreed = false;
  let playing = false;
  await manager.press("Play");
  const end = Date.now() + Number(env.SECONDS ?? 70) * 1000;
  while (Date.now() < end) {
    const text = await manager.text();
    const seen = await screen.seen();
    for (const t of [text, seen]) for (const m of t.match(/.*(undefined|\bnull\b|NaN|\[object).*/g) ?? []) odd.add(m);
    if (/(Rain|Snow|Roads): running/.test(seen) && !agreed) odd.add("a mod runs without a yes");
    const page = all.opened().map((o) => /mods\/(\d+)/.exec(o)?.[1]).find((n) => n && files[n] && !got.has(n));
    const what = random(10);
    if (page && what < 5) {
      got.add(page);
      all.download(files[page][0], page, files[page][1]);
      log.push(`download ${files[page][0]}`);
    } else if (what === 9) {
      playing = !playing;
      all.tell(playing ? "start" : "end");
      log.push(playing ? "the match starts" : "the match ends");
    } else if (what < 5) {
      const some = (await manager.buttons()).filter((b) => !/^(Choose|Add mods|Mod pages)/.test(b));
      const one = some[random(some.length || 1)];
      if (one && await manager.press(one.split("\n")[0], 0).catch(() => false)) log.push(`manager: ${one.split("\n")[0]}`);
    } else {
      const some = [...seen.matchAll(/^\[(.+?)\]( \(main\))?$/gm)].map((m) => m[1]);
      const one = some[random(some.length || 1)];
      if (one) {
        await screen.order(`click ${one}`, 3);
        if (one === "AGREE") agreed = true;
        log.push(`game: ${one}`);
      }
    }
    await wait(random(900));
  }
  console.log(`        ${log.join("\n        ")}`);
  check("nothing odd on the way", !odd.size, [...odd].join("\n        "));
  // Then they pull themselves together: whatever they did, there has to be a way into a match with mods.
  all.tell("end");
  for (let i = 0; i < 4 && (await manager.run(`return document.querySelectorAll("dialog[open]").length`)); i++) await manager.keys("\uE00C");
  if (await screen.order("look", 2) === null && !await screen.shows("", 5)) await manager.press("Play");
  if (await screen.shows("Join Ana's lobby", 20)) await screen.press("Join Ana's lobby");
  check("they get into the lobby", await screen.shows("LOBBY of Ana", 40), await screen.seen());
  await screen.press("Mods: your answer", 2);
  await wait(3000);
  await follow({ ...all, files });
  await manager.picture(`${current}-end-manager`);
  await screen.picture(`${current}-end-game`);
  all.tell("start");
  await screen.shows("BATTLE");
  await wait(4000);
  console.log(`        ${(await screen.seen()).replace(/\n/g, " / ")}`);
}];

const names = Object.keys(ways);
if (process.argv[2] === "list") {
  const part = (process.argv[3] ?? "").toLowerCase();
  console.log(names.flatMap((n, i) => (n.toLowerCase().includes(part) && (part || !/random/.test(n)) ? [i] : [])).join("\n"));
} else {
  const name = names[Number(env.DMM_WAY)];
  await evening(name, ...ways[name]);
  process.exit(failed ? 1 : 0);
}
