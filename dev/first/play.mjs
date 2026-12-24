// Goes the whole way of a first modded lobby. Start it with run.sh.
import { spawn, spawnSync } from "node:child_process";
import * as fs from "node:fs";
import { join } from "node:path";

const env = process.env;
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
const LOADER = "DefiladeSE libsentry_orig";
const NAMES = { rain: "Heavy Rain", snow: "Deep Snow", roads: "Better Roads" };
let failed = 0;
// Several ways run at once.
const port = 4700 + Number(env.DMM_WAY ?? 0);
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

function pc(place, program) {
  const steam = join(place, "Steam/steamapps");
  const game = join(steam, "common/Defilade");
  const roaming = join(steam, "compatdata/5246700/pfx/drive_c/users/steamuser/AppData/Roaming");
  fs.mkdirSync(join(game, "mods"), { recursive: true });
  fs.mkdirSync(join(game, "mods_disabled"));
  fs.mkdirSync(join(roaming, "Godot/app_userdata/Defilade"), { recursive: true });
  fs.symlinkSync("Godot", join(roaming, "godot"));
  fs.copyFileSync(env.DMM_TEMPLATE, join(game, program));
  fs.chmodSync(join(game, program), 0o755);
  fs.copyFileSync(join(env.DMM_TRY, "game.pck"), join(game, `${program.replace(/\.exe$/, "")}.pck`));
  if (program !== "Defilade.exe") for (const f of ["Defilade.exe", "Defilade.pck"]) fs.writeFileSync(join(game, f), "");
  fs.cpSync(env.DMM_EXTENDER, join(game, "mods/DefiladeSE"), { recursive: true });
  fs.writeFileSync(join(game, "libsentry.windows.release.x86_64.dll"), "the game's own");
  return { place, game, roaming, mods: join(game, "mods"), off: join(game, "mods_disabled") };
}

// ---- The manager's window, through WebKit's driver. Only what a person can see and press ----

class Window {
  async open(home, bin, vars) {
    this.port = port;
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
      return [...top.querySelectorAll("button")].find((b) => b.checkVisibility() && !b.disabled && b.innerText.trim().startsWith(arguments[0])) ?? null`, text), seconds);
    if (!found) return false;
    await this.ask(`/element/${Object.values(found)[0]}/click`, {});
    return true;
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
  async seen() { return ((await this.order("look"))?.seen ?? []).join("\n"); }
  shows(text, seconds = 25) { return until(async () => (await this.seen()).includes(text), seconds); }
  press(text, seconds = 15) { return until(async () => (await this.order(`click ${text}`))?.good, seconds); }
  async picture(name) { if (env.DMM_PICTURES) await this.order(`picture ${join(env.DMM_PICTURES, `${name}.png`)}`); }
}

// ---- An evening: a host who waits in a lobby, and somebody who has never seen any of it ----

async function evening(name, { host: hosts, me: mine, settings = {} }, way) {
  console.log(name);
  current = name.replace(/\W+/g, "-");
  const place = join(env.DMM_TRY, name.replace(/\W+/g, "-"));
  const steam = join(place, "steam");
  const temp = join(place, "tmp");
  const bin = join(place, "bin");
  for (const d of [steam, temp, bin, join(place, "me/Downloads"), join(place, "me/config")]) fs.mkdirSync(d, { recursive: true });
  fs.copyFileSync(new URL("steam.sh", import.meta.url), join(bin, "xdg-open"));
  const host = pc(join(place, "host"), "hostgame");
  const me = pc(join(place, "me"), "Defilade.exe");
  fs.writeFileSync(join(me.game, "mods/DefiladeSE/dmm-loader.dll"), LOADER);
  fs.writeFileSync(join(host.game, "libsentry.windows.release.x86_64.dll"), LOADER);
  hosts(host);
  mine(me);
  fs.writeFileSync(join(place, "me/config/settings.json"), JSON.stringify({ game_dir: me.game, check_updates: false, multiplayer_mods: true, ...settings }));
  spawnSync(env.DMM_PUT, [host.game], { stdio: "inherit" });
  const vars = { DMM_STEAM: steam, DMM_PORT: String(port + 20000), TMPDIR: temp };
  const hosting = spawn(join(host.game, "hostgame"), ["--headless"], { env: { ...env, ...vars, DMM_ROLE: "host", XDG_DATA_HOME: host.roaming }, stdio: ["ignore", fs.openSync(join(place, "host.log"), "w"), "inherit"] });
  const manager = new Window();
  const screen = new Screen(steam);
  const home = join(place, "me");
  const open = () => manager.open(home, bin, { ...vars, DMM_CONFIG_DIR: join(home, "config"), DMM_ROAMING: me.roaming, DMM_GAME: me.game });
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
    await way({ manager, screen, tell, download, opened, me, host, open });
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
  for (let looked = 0; looked < 200 && idle < 8; looked++) {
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
    } else if (seen.includes("[Copy the mod list]")) {
      if (await screen.press("Copy the mod list", 1)) did = "game: Copy the mod list";
    } else if (!copied && /press Ctrl\+V/.test(seen)) {
      copied = true;
      await manager.keys("\uE009", "v");
      did = "manager: Ctrl+V";
    } else if (/have all of them now/.test(seen) && await screen.press("Close", 1)) did = "game: Close";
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
    const presses = await follow({ ...all, files: { 77: ["rain"] } });
    check("the buttons that stand out lead there", presses !== null && presses <= 9, `${presses} presses`);
    await match(all, ["Rain", "Snow"]);
  }],

  "Another version is running": [{
    host: (pc) => { mod(pc.mods, "rain", { page: 77, ...newer }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.mods, "snow", { page: 78 }); },
  }, async (all) => {
    await enter(all);
    const presses = await follow({ ...all, files: { 77: ["rain", newer] } });
    check("the buttons that stand out lead there", presses !== null, "in circles");
    await match(all, ["Rain", "Snow"]);
  }],

  "Agrees without reading": [{
    host: (pc) => { mod(pc.mods, "rain", { page: 77 }); mod(pc.mods, "snow", { page: 78 }); },
    me: (pc) => mod(pc.mods, "snow", { page: 78 }),
  }, async (all) => {
    await enter(all);
    check("agrees", await all.screen.press("AGREE"));
    check("is told that something is missing", await all.screen.shows("missing", 5), await all.screen.seen());
    await match(all, ["Snow"], ["Rain"]);
    check("and in the match why it is off", await all.screen.shows("Heavy Rain stays off", 5), await all.screen.seen());
  }],
};

const names = Object.keys(ways);
if (process.argv[2] === "list") {
  const part = (process.argv[3] ?? "").toLowerCase();
  console.log(names.flatMap((n, i) => (n.toLowerCase().includes(part) ? [i] : [])).join("\n"));
} else {
  const name = names[Number(env.DMM_WAY)];
  await evening(name, ...ways[name]);
  process.exit(failed ? 1 : 0);
}
