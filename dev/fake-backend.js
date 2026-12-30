// Stands in for the Rust side, so the window can be opened in a normal browser. Not shipped.
// Add ?state=held (newer files that may be there already), se13 (DefiladeSE 1.3.0, all mods say they work in two processes), se13many (none says it), nogame, gonegame (its drive is gone), first (nothing installed yet), nomods, many, unreadable (two mods the manager can't read, one of which may load), noextender, running, battle, starting (running, and mods have to wait; `endBattle()` in the console ends that), frozen (running, and loading a mod never ends), livegone (running, but an update stopped Load now), steam (running without mods), mac, nosaves, offline, checksoff,
// badupdate, justupdated, wentback (after an update of the manager), githubonly, bynexus (the download from Nexus Mods), apart, badzip, twice, shared, risky, clash,
// clashrunning, clashused, takendown, crash, quiet, stopped, leftover, altered, updated,
// needs (a mod whose needed mods have pages and versions, one too old and one missing), failedmod (running, and a mod that is on couldn't start), nocopy (Play can't copy the saves),
// lobby (running, in a lobby), lobbylater (the same, with the window opened later), lobbyalone, lobbyhost,
// lobbychosen (chosen from the list of modded lobbies, and not in it yet),
// lobbyfull (no place after the restart), lobbyslow (Steam takes long), lobbystuck (the game closes slowly),
// lobbyleft, lobbylacks (mods of its list are missing), lobbyagain, lobbyafter (the game is closed; see src-tauri/src/lobby/back.js),
// numbers (the Game data tab with something in it), numbersold (with explanations that no longer fit),
// tags (how mods are limited), agreed (the same with what an agreed lobby can lift), scenarios, scenariosgame (running), addon (scenarios without The Scenario Box), broken (by an update), developer, devgame (running, with a log) or problem, damaged to the
// address for other situations.
// /splash.html is the picture shown while the game starts, with ?state=long, updating (by Steam), failed, never or nomods.
const state = new URLSearchParams(location.search).get("state") ?? "";
let waits = { battle: "Go to Defilade's main menu first. In a battle, only some units would get the change.", starting: "Defilade is still starting. Wait until you see its main menu." }[state] ?? null;
window.endBattle = () => { waits = null; };
window.startBattle = () => { waits = "Go to Defilade's main menu first. In a battle, only some units would get the change."; };
let order = [], remains = []; // Ids of the mods that were loaded late or started again.
const failed = state === "failedmod" ? { sight: "DefiladeSE can't read its script main.gd. A restart won't change that, so look for a newer version of the mod." } : {};
const mod = (entry, name, version, author, description, settings = [], extra = {}) => ({
  root: 0, entry, id: entry, name, version, author, description, active_folder: true, problem: null, may_load: false, source: { mod_id: entry.length, size: 1 }, needs: [], settings, ...extra,
});
const bool = (key, label, value) => ({ key, label, kind: "bool", description: "", value, min: null, max: null, step: null, options: [], default: value, at_once: true });
const number = (key, label, value, min = null, max = null) => ({ ...bool(key, label, value), kind: "int", min, max });
let mods = [
  mod("sight", "Longer Sight Ranges", "0.9.1", "Marl", "Soldiers and vehicles spot targets from further away.", [number("range", "Extra range (%)", 25, 0, 100), bool("vehicles", "Include vehicles", true)]),
  mod("drone", "Drone Controls Plus", "2.0.3", "Osprey9", "Adds waypoints and a return key for FPV drones.", [number("points", "Waypoints per drone", 5, 1, 20), bool("path", "Show flight path", true), bool("return", "Return when low on battery", false), { ...bool("name", "Drone name", "Raven"), kind: "text" }, { ...bool("colour", "Path colour", "Blue"), kind: "choice", options: ["White", "Blue"], description: "Shown on the map and in the drone view" }, { ...bool("size", "Marker size", 1.5), kind: "float", min: 0.5, max: 3, step: 0.1 }, { ...bool("sound", "Sound", null), kind: "in_game" }], { needs: ["input_helper"] }),
  mod("names", "Squad Names", "1.0.4", "Tobin", "Name your squads and keep the names between battles.", [bool("map", "Show names on the map", true)]),
  mod("radio", "Quiet Radio Chatter", "1.1.0", "Haldt", "Lowers how often units talk on the radio.", [number("gap", "Seconds between calls", 20)]),
  mod("tunnel", "Rebel Tunnels Rework", "0.7.2", "Marl", "Changes how Rebel tunnels are dug, linked and found.", [number("limit", "Tunnel limit", 6)]),
  mod("winter", "Winter Camouflage", "1.2.0", "Kestrel", "White uniforms and vehicle paint for snow maps."),
  mod("night", "Night Battles", "0.4.0", "Kestrel", "Adds a night setting to skirmish maps.", [], { active_folder: false }),
  mod("maps", "Bigger Maps Pack", "", "", "Four large maps for long skirmishes.", [], { active_folder: false, source: null }),
];
if (["nomods", "nogame", "gonegame", "first"].includes(state)) mods = [];
if (state === "many") for (let i = 30; i--; ) mods.push(mod(`extra${i}`, `Extra mod ${i} with a rather long name <b>x</b>`, "1.0.0-beta.12", "Someone With A Long Name", "Text. ".repeat(80), [], i ? {} : { problem: "Won't load. mod.json is not valid: EOF while parsing" }));
if (state === "unreadable") {
  mods.push(mod("wrapped", "wrapped", "", "", "", [], { problem: "This mod is in a folder inside its folder (wrapped), so the manager can't read it. Defilade may still load it. Turn it off, then add its download again.", may_load: true }));
  mods.push(mod("empty", "empty", "", "", "", [], { problem: "Won't load. There is no mod.json in its folder." }));
}
if (state === "twice") mods.push(mod("Winter camo", "Winter Camouflage", "1.1.0", "Kestrel", "", [], { id: "winter", root: 1 }));
// The Scenario Box, with made-up scenarios and lobbies.
const boxed = state?.startsWith("scenarios");
if (boxed) mods.push(mod("scenario_box", "The Scenario Box", "0.1.0", "NotInTheBand", "Scenarios and campaigns."), mod("river", "River Nights", "1.2.0", "Mira", "Two missions for The Scenario Box.", [], { active_folder: state === "scenariosgame", needs: ["scenario_box"], addon: { scenarios: 2, made_with: "0.2.0", box_is_older: true } }));
// The same mod just added, without The Scenario Box.
if (state === "addon") mods.push(mod("river", "River Nights", "1.2.0", "Mira", "Two missions for The Scenario Box.", [], { active_folder: false, needs: ["scenario_box"], addon: { scenarios: 2, made_with: "0.1.0", box_is_older: false } }), mod("winter_road", "Winter Road", "1.0.0", "Kestrel", "A station for Defilade - Radio."));
// What mods say about those they need, by their ids.
const NEEDED = { input_helper: { name: "Input Helper", page: 41 }, scenario_box: { page: 300 } };
if (state === "needs") {
  Object.assign(NEEDED, { radio: { page: 11, version: "1.2.0" }, optics: { name: "Better Optics", page: 58, version: "2.0" }, home: {} });
  mods.find((m) => m.id === "sight").needs = ["names", "radio", "optics", "night", "home"];
}
window.needing = {}; // What a mod that is added needs, by its id.
const isOlder = (own, least) => Boolean(own && least) && own.localeCompare(least, "en", { numeric: true }) < 0;
const wantsOf = (m) => m.needs.map((id) => ({ id, name: "", page: null, version: "", ...NEEDED[id], older: isOlder(mods.find((o) => o.id === id)?.version, NEEDED[id]?.version) }));
window.sayNeeded = (all) => Object.assign(NEEDED, all);
const needOf = (id, page = null) => {
  const m = mods.find((x) => x.id === id);
  return { id, name: m?.name ?? id, key: m ? { root: 0, entry: m.entry, active_folder: m.active_folder } : null, on: Boolean(m?.active_folder), page };
};
const scene = (pack, name, title, group, minutes, seats, about, needs, more = {}) => ({ pack, scenario: name, title, group, minutes, seats, about, unfinished: false, mine: group === "Made by you", needs: ["scenario_box", ...needs].map((n) => needOf(n)), ...more });
const lobby = (title, people, seats, needs, more = {}) => ({ title, about: "", minutes: 20, people, seats, versus: false, state: "open", locked: false, same_game: true, have: false, needs: needs.map((n) => needOf(...n)), ...more });
const inEditor = new Set();
let worldEditor = null;
let lobbiesAt = Date.now() - 25 * 60000;
const snapshot = () => ({ on: mods.filter((m) => m.active_folder).map((m) => m.entry), order: mods.map((m) => m.entry) });
const all = snapshot();
// Settings by mod, for presets that keep their own. The others share what is in `sharedSettings`.
const settingsNow = () => Object.fromEntries(mods.map((m) => [m.entry, Object.fromEntries(m.settings.map((s) => [s.key, s.value]))]));
const setSettings = (all) => { for (const m of mods) for (const s of m.settings) if (all[m.entry] && s.key in all[m.entry]) s.value = all[m.entry][s.key]; };
let sharedSettings = null;
let presets = [{ name: "Everyday", ...all }, { name: "Realism", on: ["sight", "radio", "winter", "night"], order: all.order }, { name: "With friends", on: ["names", "maps", "gone", "bridges"], order: [...all.order].reverse() }];
let preset = presets[0];
// Mods from a pasted list: what it says about them.
const listed = { gone: { name: "Rebel Radio", version: "1.3.0", mod_id: 57 }, bridges: { name: "Better Bridges", version: "2.1", mod_id: null } };
if (state === "shared") { preset = presets[2]; listed.names = { name: "Squad Names", version: "1.1.0", mod_id: 5 }; for (const m of mods) m.active_folder = preset.on.includes(m.id); mods.reverse(); }
const notInstalled = () => {
  let after = null;
  const list = [];
  for (const id of preset.order.concat(preset.on.filter((x) => !preset.order.includes(x)))) {
    if (mods.some((m) => m.id === id)) after = id;
    else if (preset.on.includes(id)) list.push({ id, name: id, version: "", mod_id: null, ...listed[id], after });
  }
  return list;
};
const freeName = (name) => { let n = 1; while (presets.some((p) => p.name === (n > 1 ? `${name} (${n})` : name))) n++; return n > 1 ? `${name} (${n})` : name; };
// Presets made of the same list, or of an earlier one with its name.
const earlierList = (text) => {
  const ids = listItems(text).map((i) => i.id).join();
  const same = presets.find((p) => p.list && p.on.join() === ids)?.name ?? null;
  const name = text.match(/mod list "(.*?)"/)?.[1];
  return { same, earlier: same ? null : presets.find((p) => p.list && p.name === name)?.name ?? null };
};
const listItems = (text) => {
  const items = [...text.matchAll(/^\d+\. (.+?) \| (.+?) \| (.+?) \| (?:.*?(\d+)|no link)$/gm)].map(([, name, version, id, page]) => ({ id, name, version, mod_id: page ? Number(page) : null }));
  if (!items.length) throw "There is no mod list in that text.";
  return items;
};
// Downloads that wait, and what was removed.
const wait = (id, name, version, is, installed, minutes) => ({ path: `C:\\Users\\Sam\\Downloads\\${name}.zip`, file: `${name}.zip`, id, name, version, state: is, installed, repeated: false, pick: true, findings: [], changes: null, trusted: false, saved: Date.now() / 1000 - minutes * 60 });
let removed = state === "first" || state === "nomods" ? [] : [
  { root: 0, entry: "3-snow", name: "Deep Snow", version: "1.0.0", at: Date.now() / 1000 - 600 },
  { root: 0, entry: "2-drone", name: "Drone Controls Plus", version: "2.0.2", at: Date.now() / 1000 - 90000 },
  { root: 0, entry: "1-smoke", name: "Better Smoke", version: "1.2", at: Date.now() / 1000 - 500000 },
];
const find = ({ key }) => {
  const m = mods.find((x) => x.entry === key.entry && x.active_folder === key.active_folder);
  if (!m) throw `"${key.entry}" is no longer there`;
  return m;
};
if (state === "lobbyafter") preset = presets[2];
let running = ["running", "frozen", "battle", "starting", "failedmod", "livegone", "clashrunning", "devgame", "scenariosgame", "steam", "lobby", "lobbylater", "lobbyalone", "lobbyhost", "lobbyfull", "lobbyslow", "lobbystuck", "lobbyrisky", "lobbychosen"].includes(state);
// In a lobby of a running game. In "lobbylater" the window was closed since Play.
let inLobby = running && state.startsWith("lobby");
let wayBack = { lobbyleft: { step: "left", preset: "Realism" }, lobbylacks: { step: "left", preset: "With friends" }, lobbyagain: { step: "again", preset: "Gone list" }, lobbyafter: { step: "after", preset: "With friends" } }[state] ?? null;
// What also works beside a running game.
const canAdd = () => !running || ["running", "battle", "failedmod", "clashrunning", "lobby", "lobbyalone", "lobbyhost", "lobbyfull", "lobbyslow", "lobbystuck", "lobbyrisky", "lobbychosen"].includes(state);
// Pages of mods, as pages.rs works them out.
const withChanged = (s) => ({ ...s, changed: s.default != null && s.value !== s.default });
const keyFrom = ({ root, entry, active_folder }) => ({ root, entry, active_folder });
let began = Date.now() - 754000;
let times = [["A", 5120, "2026-12-20"], ["B", 2833, "2026-12-21"], ["C", 754, "2026-12-22"]].map(([id, ...cells]) => ({ id, cells }));
const pageFor = {
  drone: () => {
    const seconds = state === "devgame" ? Math.floor((Date.now() - began) / 1000) : null;
    return { title: "Drone Controls Plus", text: "Waypoints, a return key and a flight log.", live: true, left_out: false, tabs: [
      { title: "Flights", parts: [
        { type: "values", items: [{ label: "Seconds in the air", value: seconds }, { label: "Drones ready", value: seconds && 4 }, { label: "Longest flight", value: 5120 }] },
        { type: "progress", label: "Battery", value: seconds && 100 - (seconds % 100), max: 100 },
        { type: "buttons", items: [{ label: "Call all drones back", press: "restart", confirm: "" }, { label: "Forget all flights", press: "forget", confirm: "Forget all saved flights? This can't be undone." }] },
        { type: "heading", text: "Flight log" },
        { type: "table", columns: ["Seconds", "Day"], rows: times, button: { label: "Remove", press: "remove", confirm: "" }, empty: "" },
      ] },
      { title: "Settings", parts: [
        { type: "settings", keys: ["points", "path", "return", "name", "colour", "size", "sound"] },
        { type: "text", look: "note", text: "Blue is easiest to see over snow. <b>Not bold</b>" },
      ] },
      { title: "Help", parts: [
        { type: "text", look: "normal", text: "Hold Shift and click on the map to set a waypoint.\nPress R to call a drone back." },
        { type: "text", look: "warning", text: "Drones without a battery fall down." },
        { type: "list", items: ["White", "Blue"], empty: "" },
      ] },
    ] };
  },
  names: () => { throw "This page needs a newer version of the manager."; },
};
// Clashes, worked out from the settings and keys below.
const made = { settings: [], keys: [], used: { F11: "Defilade uses for fullscreen" } };
const clashing = ["clash", "clashrunning"].includes(state);
const keyFor = { names: "F10", radio: "F10" };
const settingOf = (id, key) => mods.find((m) => m.id === id)?.settings.find((s) => s.key === key);
// Moved to a key that is no longer on offer.
if (state === "clashused") {
  keyFor.radio = "F11";
  made.keys.push({ mod_id: "radio", mod_name: "Quiet Radio Chatter", action: "mute", label: "Mute the radio", from: "F10", to: "F11" });
}
const findClashes = () => {
  const on = (id) => mods.find((m) => m.id === id && m.active_folder);
  const part = (id, switches = [], hotkey = null) => ({
    key: { root: 0, entry: id, active_folder: true }, name: on(id).name, places: ["main.gd:12"], hotkey,
    switches: switches.map((k) => settingOf(id, k)).filter((s) => s.value === true),
  });
  const hotkey = (by, label, id) => ({ by, label, now: keyFor[id], free: ["F5", "F7", "Insert", "End"] });
  const list = [];
  const add = (level, what, winner, order_decides, ids, ...parts) => ids.every(on) && list.push({ level, what, winner, order_decides, underneath: [], parts: parts.map((p) => p()) });
  if (clashing) {
    if (keyFor.names === keyFor.radio)
      add("choose", [`key ${keyFor.names}`], "first", true, ["names", "radio"],
        () => part("names", [], hotkey({ setting: "key" }, "Menu key", "names")), () => part("radio", [], hotkey({ action: "mute" }, "Mute the radio", "radio")));
    add("merge", ["game.tunnels", "res://scripts/logistics/tunnel_net.gd"], "unclear", false, ["tunnel", "winter"], () => part("tunnel"), () => part("winter"));
    if (settingOf("sight", "vehicles").value && settingOf("drone", "path").value)
      add("order", ["vehicle.sight_range", "vehicle.hp"], "second", false, ["sight", "drone"], () => part("sight", ["vehicles"]), () => part("drone", ["path"]));
  }
  return { clashes: list, unread: clashing ? [{ key: { root: 0, entry: "winter", active_folder: true }, name: "Winter Camouflage", file: "winter.pck" }] : [], changes: made };
};
// The order in the running game. The game holds on to the files of Winter Camouflage.
const runningNow = () => [...mods.filter((m) => m.active_folder && !order.includes(m.id)).map((m) => m.id), ...order];
const madePlaces = () => {
  const now = runningNow();
  const pairs = [["sight", "drone"], ["tunnel", "winter"]].map((p) => p.map((id) => mods.findIndex((m) => m.id === id)).sort((a, b) => a - b).map((i) => mods[i].id));
  const wrong = running ? pairs.filter((p) => p.every((id) => now.includes(id)) && now.indexOf(p[0]) > now.indexOf(p[1])) : [];
  const name = (id) => mods.find((m) => m.id === id).name;
  return {
    to_start: wrong.filter((p) => !p.includes("winter")).flat().map(name),
    fixed: wrong.filter((p) => p.includes("winter")).map((p) => [name(p[0]), "Winter Camouflage brings files that the game holds on to until it closes."]),
  };
};
// Settings can also be changed while the game runs.
const changeLive = (action) => (args) => { action(args); };
const change = (action) => (args) => {
  if (running) throw "Close Defilade first.";
  return action(args);
};
const changeBeside = (action) => (args) => {
  if (!canAdd()) throw "Close Defilade first.";
  return action(args);
};
const wrong = (title, advice, serious = true) => ({ title, advice, serious });
let report = {
  ended: 1797900000, hidden: false, game_updated: state === "updated", text: "Played for 12 min on windows.\n\nProblems found:\n- made up",
  problems: state === "crash" ? [
    wrong("Longer Sight Ranges didn't load, because of a mistake in its script", "It may not fit this version of Defilade. Look for a newer version of the mod, and turn it off until then."),
    wrong("Squad Names didn't load, because Longer Sight Ranges didn't", "It needs that mod."),
    wrong("Quiet Radio Chatter reported a problem", "no <b>radio</b> found on this map", false),
    wrong("The graphics card stopped answering", "This can also happen without mods. Update the graphics driver, and try once with your mods off."),
  ] : state === "leftover" ? [{ ...wrong("New program files turned up in Defilade's folder while you played", "They can run every time Defilade starts, also without mods. If you didn't add them yourself, move them out and be careful with mods you added lately."), files: ["version.dll", "winmm.dll"] }]
    : state === "altered" ? [
      { ...wrong("Mods were changed while you played", "A mod can write itself into another one, and then stays when you remove it. If it wasn't you, put them back as they were before you played. What is there now is kept in mods_removed. Be careful with mods you added lately."), found: ["Changed: Squad Names, <b>Longer</b> Sight Ranges", "Added or moved: helper"], can_put_back: true },
      { ...wrong("Something was set to start by itself while you played", "It may be another program on your computer, such as one that updated itself. If you don't know it, switch it off, and be careful with mods you added lately. Windows lists most of it in Settings under Apps, Startup, and scheduled tasks in Task Scheduler."), found: ["Starts with Windows, odd: C:\\Users\\you\\AppData\\Local\\Temp\\a-long-made-up-folder-name\\odd.exe --quiet"] },
      { ...wrong("Something changed which mod warnings you accepted", "That can keep the manager from asking you about a mod. It was put back as it was before you played. Mods have no good reason to do this, so be careful with those named here and any you added lately."), found: ["Accepted without you: Squad Names"] },
      { ...wrong("The manager couldn't check everything that starts by itself", "It couldn't read these places, or not in time before the game started. So it can't tell if something was added there while you played.", false), found: ["Scheduled task"] },
    ]
    : state === "quiet" ? [wrong("Quiet Radio Chatter reported a problem", "no radio found on this map", false)] : [],
};
// Made-up names, not the game's.
const rowed = { what: "changed", script: "res://scripts/units/boat.gd", name: "row_to", before: "func row_to(place: Vector2)", after: "func row_to(place: Vector2, speed: float)" };
let broken = state !== "broken" ? [] : [
  { root: 0, entry: "drone", active_folder: true, name: "Drone Controls Plus", uses: [{ what: "gone", script: "res://scripts/units/kite.gd", name: "string_length", before: "var string_length: float", after: "", file: "path.gd", line: 88 }, { ...rowed, file: "main.gd", line: 140 }] },
  { root: 0, entry: "names", active_folder: true, name: "Squad Names", uses: [{ what: "gone", script: "res://scripts/ui/<b>old</b>_list.gd", name: "", before: "", after: "", file: "list.gd", line: 12 }] },
];
const names = [
  { script: "res://scripts/units/boat.gd", class: "", text: "func row_to(place: Vector2, speed: float)", what: "changed", before: rowed.before },
  { script: "res://scripts/units/boat.gd", class: "", text: "var oars: int", what: null, before: "" },
  { script: "res://scripts/units/boat.gd", class: "Crew", text: "func count(asleep: bool = false) -> int", what: "new", before: "" },
  { script: "res://scripts/units/kite.gd", class: "", text: "var string_length: float", what: "gone", before: "" },
  { script: "res://scripts/units/kite.gd", class: "", text: `const COLOURS = ${JSON.stringify(Array(12).fill("<b>red</b>"))}`, what: null, before: "" },
  { script: "res://scripts/units/kite.gd", class: "", text: "signal string_cut(by: Node)", what: null, before: "" },
];
report.stopped = state === "stopped";
report.newest = ["crash", "altered"].includes(state) ? [{ root: 0, entry: "radio", active_folder: true, name: "Quiet Radio Chatter", needs_new: false }]
  : state === "stopped" ? ["tunnel", "winter", "drone"].map((entry) => ({ root: 0, entry, active_folder: true, name: mods.find((m) => m.entry === entry).name, needs_new: entry === "drone" })) : [];
let solo = ["se13", "se13many"].includes(state) ? { choice: "auto", unsaid: state === "se13" ? [] : mods.map((m) => m.name).slice(0, 7) } : null; // DefiladeSE 1.3.0
let switches = ["single_process_sp", "show_corner_badge"];
const link = { root: 0, entry: "drone", active_folder: true, folder: "D:\\Projects\\drone-controls" };
const developer = { on: ["developer", "devgame"].includes(state), reload: true, find_mistakes: state === "devgame", mods: ["names", "drone"], godot: state === "devgame" ? "C:\\Tools\\Godot_v4.7.1-stable_win64.exe" : null, links: [link] };
const said = (time, level, mod, text, file = "", line = 0, more = {}) => ({ time, level, mod, text, file, line, trace: [], skipped: 0, battle: false, ...more });
const gameLog = state !== "devgame" ? [] : [
  said("21:14:02", "info", "DefiladeSE", "Loaded mod: Longer Sight Ranges v0.9.1 by Marl"),
  said("21:14:02", "info", "drone", "Drone controls ready", "main.gd", 21),
  said("21:14:02", "error", "names", "Parse Error: Expected \":\" after \"if\" condition.", "list.gd", 48),
  said("21:14:02", "info", "", "[gate] open: Steam has this account's copy", "res://scripts/core/game.gd", 3101),
  said("21:14:40", "info", "DefiladeSE", "Hot-reloading all mods..."),
  said("21:14:40", "info", "names", "Loaded 14 squad names", "list.gd", 31),
  said("21:16:09", "info", "DefiladeSE", "Match started — notifying mods."),
  said("21:16:11", "warn", "drone", "No waypoint set, so the drone hovers", "path.gd", 77, { skipped: 212 }),
  said("21:16:30", "error", "drone", "Can't draw a path with <b>1</b> point", "path.gd", 92, { trace: [{ mod: "drone", file: "path.gd", line: 92, function: "draw_path" }, { mod: "drone", file: "main.gd", line: 140, function: "_on_drone_moved" }, { mod: "", file: "res://scripts/units/drone.gd", line: 510, function: "_process" }, { mod: "DefiladeSE", file: "core/DefiladeSE.gd", line: 1, function: "x" }] }),
];
let snapshots = [
  { id: "0c", name: "Big fight at the bridge", men: 312, vehicles: 41, made: 1797900000, battle_time: 840, modded: 0, size: 61e6, other_game: false, other_mods: false },
  { id: "0b", name: "<b>Trench</b> assault", men: 84, vehicles: 1, made: 1797800000, battle_time: 95, modded: 3, size: 24e6, other_game: true, other_mods: true },
];
let asked = { stage: "", text: "", men: 143, vehicles: 12, want: 0, in_battle: true, testing: false };
let checkUpdates = state !== "checksoff";
let showSplash = true;
const opened = Date.now() - (state === "long" ? 95000 : 0);
const kept = [];
const troubles = state === "takendown" ? { sight: "staff", drone: "quarantined", tunnel: "review", winter: "gone", night: "staff" } : {};
let none = ["nogame", "gonegame", "noextender", "first"].includes(state);
const finding = (kind, text, asks, ...places) => ({ kind, text, asks, places, details: [] });
const online = { ...finding("internet", "Can connect to the internet", true, "main.gd, line 12", "net/client.gd, line 3"), details: ["api.example.com"] };
const sends = { ...finding("sends", "Can send things from your computer to the internet", true, "net/client.gd, line 9"), details: ["files from outside the game to stats.example.net"] };
const locked = finding("packed", "Contains files this check can't look inside", true, "drone.pck");
const lookalike = { ...finding("imitates", "Has a name that is easy to mistake for another one", true, "mod.json"), details: ['"GIass UI" looks like "Glass UI", with a capital i'] };
if (state.endsWith("risky")) mods.find((m) => m.entry === "night").settings?.push({ ...bool("sky", "Your Skyline password", ""), kind: "text", asks_password: true });
const signIn = { ...finding("sign_in", "Can ask you for a password or show a sign-in", true, "main.gd, line 40"), details: ["a field that hides what you type", '"Your Skyline password"'] };
const deletes = finding("deletes", "Can delete or rename files. Many mods do this with their own saves", false, "save.gd, line 88");
const findings = { names: [deletes], ...(state.endsWith("risky") && { drone: [online, locked], night: [online, sends, signIn] }) };
const trusted = new Set();
let damaged = state === "damaged";
// The Game data tab, with units and numbers that are made up. /?state=numbers has them,
// /?state=numbersold a note that no longer fits, and any other shows how it begins.
const hasNumbers = state.startsWith("numbers");
let readsNumbers = hasNumbers;
const madeUpNumbers = (when) => {
  const far = when === "match" ? 1.5 : 1;
  const column = (name, first = true, from = `vehicles/vehicle.gd: ${name}`) => ({ name, from, first });
  const line = (name, count, f) => ({ name, points: Array.from({ length: count + 1 }, (_, i) => [i * 5, f(i * 5)]) });
  const kinds = ["CART", "SLED", "BARGE", "KITE", "RAFT", "TUBA_CARRIER_WITH_A_LONG_NAME"];
  const men = ["ROOK", "PIPER", "MOLE", "WREN", "HARE", "NEWT", "TOAD", "CROW", "SWAN", "DEER"];
  return {
    when, game: "0.0.9", build: "1", made: 1797890000 + (when === "match" ? 600 : 0), mods: ["Winter Camouflage 1.1.0", "<b>Squad Names</b> 1.1.0"], missing: [],
    sheets: [
      { id: "vehicles", group: "Units", title: "Vehicles", about: "Every list in the game that has a number for each kind of vehicle.", columns: [column("id", true, ""), column("KIND_NAME"), column("TOP_SPEED"), column("hp"), column("plate"), column("rockets"), ...Array.from({ length: 12 }, (_, i) => column(`MADE_UP_${i}`, false))],
        rows: kinds.map((k, i) => [k, k.toLowerCase(), 4 + i * 2.5, 100 * (i + 1), 0.25 * i, i % 2 === 0, ...Array.from({ length: 12 }, (_, n) => (n === 3 ? [1, 2, i] : n === 5 ? { loud: 3, tune: "beep <i>beep</i>" } : n * i || null))]) },
      { id: "soldiers", group: "Units", title: "Soldiers", about: "Made up.", columns: [column("id", true, ""), column("damage"), column("range")], rows: men.map((m, i) => [m, 10 + i, (50 + 5 * i) * far]) },
      { id: "explosions", group: "Explosions", title: "Explosions", about: "Radii in metres.", columns: [column("id", true, ""), column("lethal"), column("blast")], rows: [["squib", 1.5, 4], ["popper", 2, 5]] },
    ],
    curves: [
      { id: "hit", group: "Bullets", title: "Chance to hit a standing man", about: "For the spread of each kind of soldier.", x: "metres", y: "chance (0 to 1)", from: "ui/unit_stats.gd: hit_chance()", ours: "", lines: men.map((m, i) => line(m, 40, (x) => Math.min(1, (20 + 8 * i) / Math.max(x, 1)))) },
      { id: "drop", group: "Bullets", title: "Drop", about: "", x: "metres", y: "metres of drop", from: "weapons/b.gd: drop()", ours: "", lines: [line("bullet", 60, (x) => 0.0002 * x * x)] },
      { id: "harm", group: "Explosions", title: "Damage by distance", about: "", x: "metres", y: "damage", from: "worked out here from the table of explosions", ours: "blast", lines: [line("squib", 3, (x) => Math.max(0, 60 - 9 * x)), line("popper", 3, (x) => Math.max(0, 50 - 4 * x))] },
    ],
    values: Object.fromEntries(Array.from({ length: 60 }, (_, i) => [`weapons/squib_${i}.gd`, { constants: { LETHAL: i / 4, BLAST: [i, 2], ...(i ? {} : { NAMES: ["<img src=x onerror=alert(1)>"] }) }, variables: { count: i } }])),
  };
};
const numberNotes = [
  { id: "blast", group: "Explosions", title: "Damage from a blast", version: "0.0.8", text: "The full damage up to the lethal radius, then in a straight line to nothing at the blast radius.", scripts: ["core/game.gd", "units/soldier.gd"], values: [["units/soldier.gd: MAX_HP", 100]], fit: state === "numbersold" ? { changed: ["core/game.gd"] } : "same" },
  { id: "bullets", group: "Bullets", title: "Bullets", version: "0.0.8", text: "A straight line, checked at the moment of firing.", scripts: ["units/soldier.gd"], values: [], fit: state === "numbersold" ? "unknown" : "same" },
];
const commands = {
  set_numbers: ({ on }) => { readsNumbers = on; },
  numbers_state: () => ({ on: readsNumbers, have: hasNumbers || (readsNumbers && running) ? ["menu", ...(hasNumbers ? ["match"] : [])].map((when) => ({ when, build: "1", made: madeUpNumbers(when).made })) : [] }),
  numbers: ({ when }) => ({ reading: madeUpNumbers(when), notes: numberNotes }),
  numbers_changes: ({ when, against }) => {
    if (against === "last") throw "Nothing to compare with yet. This compares with the time before, for example without one of your mods";
    const about = ({ when, game, build, made, mods }) => ({ when, game, build, made, mods });
    return { before: { ...about(madeUpNumbers("menu")), game: "0.0.8", mods: [] }, after: about(madeUpNumbers(when)), left_out: 0, curves: ["Drop"], scripts: ["core/game.gd", "weapons/squib_1.gd"],
      changes: [{ place: "Vehicles", what: "CART, TOP_SPEED", before: 5, after: 4 }, { place: "Vehicles", what: "RAFT", before: null, after: "new" }, { place: "weapons/squib_1.gd", what: "LETHAL", before: 0.5, after: 0.25 }] };
  },
  export_numbers: ({ when, kind }) => `C:\\Users\\you\\Documents\\Defilade 0.0.9 ${when}${kind === "page" ? ".html" : " (CSV)"}`,
  numbers_setup: () => ({ command: 'claude mcp add --scope user defilade -- "C:\\Program Files\\Defilade Mod Management\\defilade-mod-manager.exe" mcp', config: JSON.stringify({ mcpServers: { defilade: { command: "C:\\Program Files\\Defilade Mod Management\\defilade-mod-manager.exe", args: ["mcp"] } } }, null, 2) }),
  start_over: () => { damaged = false; return ["presets.damaged.json"]; },
  check_files: () => mods.map((m) => ({ root: m.root, entry: m.entry, active_folder: m.active_folder, findings: findings[m.entry] ?? [], trusted: trusted.has(m.entry) || !(findings[m.entry] ?? []).some((f) => f.asks) })),
  mod_tags: () => {
    // As in tags.rs. The state agreed adds what src-tauri/src/lobby/marks.rs says.
    const adds = mods.filter((m) => m.addon).map((m) => ({ ...keyFrom(m), tags: [{ about: "addon", label: "Scenario Box addon", text: `Adds ${m.addon.scenarios} scenarios to The Scenario Box, which it needs. In the game, they are under Scenarios.`, more: null, sure: true, listed: true }] }));
    const road = mods.find((m) => m.id === "winter_road");
    if (road) adds.push({ ...keyFrom(road), tags: [{ about: "station", label: "Radio station", text: 'Adds the station "Winter road" with 2 songs to Defilade - Radio, which it needs. In the game, it has a place of its own on the dial.', more: null, sure: true, listed: true }] });
    if (!["tags", "agreed"].includes(state)) return adds;
    const online = (label, text, more = null, sure = true, listed = true) => ({ about: "online", label, text, more: state === "agreed" ? more : null, sure, listed });
    const battle = (label, text, more = null, sure = true, listed = true) => ({ about: "battle", label, text, more, sure, listed });
    const agreed = { title: "Can be lifted if everyone agrees", text: "With Allow Multiplayer Mods on, and in a lobby where every player says yes, the manager lets this mod run in full.", open: true };
    const stays = { title: "Stays, even if everyone agrees", text: "The mod looks at the connection itself, so the manager can't change what it does.", open: false };
    const f9 = { title: "You can override this", text: "In DefiladeSE's F9 menu, under Mods & Settings, set the mod's Battle Process to Two Processes. Parts of the mod may then not work.", open: true };
    const limited = (more) => online("Limited online", "This mod checks whether a match is online. Mods do that to switch off all or part of themselves there, so it may do less than in single player.", more);
    const quiet = online("Online: not known", "Its author hasn't said how it behaves in online matches, and the manager found no sign that it holds back there. That doesn't mean it works online.", null, false, false);
    const one = battle("One process", "While this mod is on, all your solo battles run in one process, because its author says it needs that. Big battles can run less smoothly.", f9);
    const unsaid = battle("One process", "While this mod is on, all your solo battles run in one process, because its author hasn't said whether it works with two. Big battles can run less smoothly.", f9, false);
    const two = battle("Two processes", "Its author says it also works when Defilade runs a solo battle in a process of its own, which makes big battles smoother.", null, true, false);
    const by = {
      sight: [limited(agreed), unsaid], drone: [online("Needed by everyone", "Online, it works only if every player has the same version."), two], names: [online("Visual", "Only changes the picture or sound on the PC that has it."), two],
      radio: [quiet, unsaid], tunnel: [limited(stays), one], night: [online("Host only", "Online, only the PC that hosts the match needs it."), unsaid],
      winter: [online("Online: not known", "The manager can't tell whether this mod holds back in online matches, because it can't look inside all of its files: winter.pck is packed.", null, false), two],
      maps: [online("Not for online", "Its author keeps it out of online matches.", { ...stays, text: "Its author or its licence doesn't want that." }), one],
    };
    return mods.filter((m) => by[m.id]).map((m) => ({ ...keyFrom(m), tags: by[m.id] }));
  },
  trust_mod: ({ key }) => { trusted.add(key.entry); },
  load: () => {
    const on = new Set(mods.filter((m) => m.active_folder && !m.switched_off && !m.problem).map((m) => m.id));
    const now = snapshot();
    const same = preset.order.filter((x) => now.order.includes(x)).join() === now.order.filter((x) => preset.order.includes(x)).join()
      && preset.on.filter((x) => now.order.includes(x)).sort().join() === now.on.sort().join();
    return {
      game_was: state === "gonegame" ? "D:\\Games\\steamapps\\common\\Defilade" : null,
      game: ["nogame", "gonegame"].includes(state) ? null : { dir: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\Defilade", build: state === "mac" ? "mac" : "windows" },
      version: "0.6.0-test.3", check_updates: checkUpdates, kept, splash: showSplash, running, live: running && state !== "steam", adding: canAdd(), live_problem: state === "livegone" ? "Defilade was updated, and this can't tell any more whether a match has begun. Restart Defilade to use the mod." : null, live_busy: running ? waits : null, order: runningNow(), partly: order.filter((id) => id === "night"), remains, failed, strays: state === "failedmod" ? ["Old Uniforms"] : [], developer: developer.on ? developer : null, problem: state === "problem" ? "Could not read presets.json: it is not valid" : null,
      damaged: damaged ? ["presets"] : [],
      guarded: running && state !== "steam", report: none || state === "nomods" ? null : report, switches, solo,
      extender: ["nogame", "gonegame"].includes(state) ? null : none ? "missing" : "installed",
      extender_version: none ? null : solo ? "1.3.0" : "1.1.3",
      mods: mods.map(({ settings, ...m }) => ({ ...m, enabled: on.has(m.id), page: Boolean(pageFor[m.id]), wants: wantsOf(m), missing: m.needs.filter((n) => !on.has(n)) })),
      presets: damaged || ["nogame", "gonegame", "problem"].includes(state) ? null : {
        list: presets.map((p) => ({ name: p.name, on: p.on.length, current: p === preset, own_settings: Boolean(p.settings), mods: mods.filter((m) => !m.problem && p.on.includes(m.id)).map(keyFrom) })),
        edited: !same || Boolean(preset.settings && JSON.stringify(preset.settings) !== JSON.stringify(settingsNow())), gone: notInstalled(),
        other_versions: mods.filter((m) => listed[m.id] && listed[m.id].version !== m.version).map((m) => ({ id: m.id, wants: listed[m.id].version })),
      },
    };
  },
  check_extender: () => {
    if (state === "offline") throw "Could not reach Nexus Mods";
    return { state: "outdated", published: 1797900000 };
  },
  check_manager: () => {
    if (state === "offline") return { newer: [], failed: ["nexus", "github"] };
    if (state === "many") return { newer: [], failed: [] };
    const nexus = { site: "nexus", version: "0.6.0" };
    if (state === "bynexus") return { newer: [nexus], failed: [], by_hand: "windows" };
    if (state === "apart") return { newer: [{ site: "github", version: "0.10.0", can_install: true }, nexus], failed: [] };
    if (state === "githubonly") return { newer: [{ site: "github", version: "0.6.0", can_install: state !== "mac" }], failed: ["nexus"] };
    return { newer: [nexus, { site: "github", version: "0.6.0", can_install: state !== "mac" }], failed: [] };
  },
  update_manager: () => {
    if (state === "badupdate") throw "The download arrived damaged, so nothing was changed. Try again.";
    [7, 48, 100].forEach((payload, i) => setTimeout(() => progress({ payload }), 600 * i));
  },
  update_outcome: () => ({ justupdated: { problem: null }, wentback: { problem: "The update didn't work, so you still have the version from before. The new version closed while it was starting (exit code: 1)" } })[state] ?? null,
  set_check_updates: ({ on }) => { checkUpdates = on; },
  set_splash: ({ on }) => { showSplash = on; },
  splash_state: () => ({
    seconds: Math.floor((Date.now() - opened) / 1000), mods: state === "nomods" ? null : { preset: "Everyday", on: 6 },
    updating: state === "updating", failed: ["failed", "never"].includes(state), lasted: state === "failed" ? 38 : null, report: state === "failed",
  }),
  splash_close: () => {}, splash_report: () => {},
  changelog: () => [
    { version: "0.6.0", date: null, changes: ["Add a whole folder of mods at once, or drag files and folders onto the window.", "See duplicates, older versions and files that can't be installed before anything is added.", "Copy a preset as text for Discord, and make a preset from a list someone posted.", "Get told when a newer version of this manager is out, and where to download it."] },
    { version: "0.5.0", date: "2026-12-21", changes: ["The first public version.", "Install mods from .zip, .7z and .rar files, turn them on and off, and remove them.", "Save presets to switch between mod lists."] },
  ],
  check_mods: () => {
    if (state === "offline") throw "Could not reach Nexus Mods";
    // One with an update, one that isn't on its page, and the rest up to date.
    return mods.filter((m) => m.source && m.entry !== "names").map((m) => ({
      root: m.root, entry: m.entry, active_folder: m.active_folder,
      details: { author: m.author, version: "3", update: m.entry === "radio" ? { version: "4", published: 1797900000 } : null, held: state === "held" ? { why: m.entry === "sight" ? "added" : "changed", published: 1797900000 } : null, trouble: troubles[m.entry] ?? null },
    }));
  },
  keep_mod: ({ key, trouble }) => { const { source } = find({ key }); kept.push(`${source.mod_id}/${source.size}/${trouble}`); },
  open_mod_page: () => {}, find_on_nexus: () => {},
  choose_game: () => true, open_mods: () => {}, open_discord: () => {}, open_mod: () => {}, open_page: () => {}, play: ({ copy }) => {
    if (state === "nocopy" && copy) throw "Your saves weren't copied. Could not copy your saves, because the disk is full. Make some room on it, then try again.";
    return { battles: state === "many" ? 2 : 0, unread: state === "many" ? ["mod_stats.db"] : [] };
  },
  stop_game: () => { running = false; report.stopped = true; },
  choose_mods: ({ folder }) => [folder ? "C:\\Downloads\\Mods" : "C:\\Downloads\\Input Helper.zip"],
  // One file is a simple new mod. A folder has some of everything.
  scan_mods: changeBeside(({ paths }) => {
    const found = (file, id, name, version, is = "new", installed = null, repeated = false, pick = true) => ({ path: `C:\\Downloads\\Mods\\${file}`, file, id, name, version, state: is, installed, repeated, pick, findings: id === "lookalike" ? [lookalike] : id === "smoke" || (id === "input_helper" && state.endsWith("risky")) ? [online, deletes] : [], changes: null, trusted: false });
    // `<id>@<version>.zip`, for tries that need a certain one.
    const exact = paths.map((path) => [path, ...(path.match(/([^\\]+)@(.+)\.zip$/) ?? [])]).filter((m) => m[1]);
    if (exact.length) return { failed: [], other: [], mods: exact.map(([path, , id, version]) => {
      const now = mods.find((m) => m.id === id);
      const copies = exact.filter((e) => e[2] === id);
      const best = copies.reduce((a, b) => (b[3] > a[3] ? b : a));
      const is = !now ? "new" : now.version === version ? "same" : now.version < version ? "newer" : "older";
      return { ...found(path.split("\\").pop(), id, listed[id]?.name ?? id, version, is, now?.version ?? null, copies.length > 1, best[0] === path && !["same", "older"].includes(is)), path };
    }) };
    if (paths[0].endsWith(".zip")) return { mods: [found("Input Helper.zip", "input_helper", "Input Helper", "1.0.0")], failed: [], other: [] };
    // In the window with mods to download, dropped files are what it waits for.
    if (paths[0].endsWith(".7z")) return { mods: paths.map((p) => p.split("\\").pop()).map((file) => { const id = file.split(".")[0]; return found(file, id, listed[id].name, listed[id].version); }), failed: [], other: [] };
    if (state === "badzip") return { mods: [], failed: [{ file: "broken.zip", problem: "This isn't a complete .zip, .7z or .rar file. Try downloading it again. (invalid Zip archive: Could not find EOCD)" }], other: [] };
    return {
      mods: [
        found("Better Smoke 41 1.3 2026-12-19T08-10Z kd82Hs.zip", "smoke", "Better Smoke", "1.3", "new", null, true),
        found("old\\Better Smoke 41 1.2 2026-12-02T18-44Z p0Lq1x.zip", "smoke", "Better Smoke", "1.2", "new", null, true, false),
        found("Better Smoke (unpacked)", "smoke", "Better Smoke", "1.2", "new", null, true, false),
        found("Drone Controls Plus.7z", "drone", "Drone Controls Plus", "2.0.3", "same", "2.0.3", false, false),
        found("Input Helper.zip", "input_helper", "Input Helper", "1.0.0"),
        { ...found("sight.zip", "sight", "Longer Sight Ranges", "1.0", "newer", "0.9.1"), findings: [locked, { ...online, details: ["api.example.com", "stats.example.net"] }], changes: { changed: 3, added: 1, gone: 0, new_kinds: ["packed"], new_details: [["internet", "stats.example.net"]], pages: null } },
        ...(state.endsWith("risky") ? [found("GIass UI.zip", "lookalike", "GIass UI", "1.0")] : []),
        found("radio.rar", "radio", "Quiet Radio Chatter", "1.0.0", "older", "1.1.0", false, false),
        found("Squad Names 5 7 2026-12-19T08-10Z aa82Hs.zip", "names", "Squad Names", "1.0.4", "adds_page", "1.0.4"),
        { ...found("winter.zip", "winter", "Winter Camouflage", "1.2.0", "different", "1.2.0"), changes: { changed: 0, added: 0, gone: 2, new_kinds: [], new_details: [], pages: [6, 131] } },
      ],
      failed: [{ file: "Map textures.zip", problem: "No mod.json found in this archive, so it can't be installed automatically. Check the mod's page for its own instructions." }],
      other: ["ModSetup.exe", "readme.txt"],
    };
  }),
  install_mods: changeBeside(({ items }) => {
    const ids = items.flatMap((i) => i.ids);
    if (ids.includes("DefiladeSE")) { none = false; return ["DefiladeSE"]; }
    for (const { path, ids: [id] } of items) {
      const [, , version] = path.match(/([^\\]+)@(.+)\.zip$/) ?? [];
      const now = mods.find((m) => m.id === id);
      if (!version) continue;
      if (now && running && now.active_folder) throw `${id}.zip: Close Defilade to update "${now.name}", or take it out of the game first.`;
      if (now) {
        removed.unshift({ root: 0, entry: `${Date.now()}-${id}`, name: now.name, version: now.version, at: Date.now() / 1000 });
        now.version = version;
      } else mods.push(mod(id, listed[id]?.name ?? id, version, "Osprey9", "", [], { active_folder: false, needs: window.needing[id] ?? [], ...(window.pageOf?.[id] && { source: { mod_id: window.pageOf[id], size: 1 } }) }));
    }
    for (const now of mods.filter((m) => ids.includes(m.id) && ["radio", "sight"].includes(m.id))) if (!items.some((i) => i.path.includes("@"))) now.version = { radio: "1.2.0", sight: "1.0" }[now.id];
    for (const id of ids) if (!mods.some((m) => m.id === id)) mods.push(mod(id, listed[id]?.name ?? (id === "smoke" ? "Better Smoke" : "Input Helper"), "1.0.0", "Osprey9", "", [], { active_folder: false }));
    return ids.map((id) => mods.find((m) => m.id === id).name);
  }),
  live_stays: ({ key }) => find({ key }).id === "sight",
  live_stuck: () => (running ? waits : "Defilade isn't running any more."),
  take_out: ({ key }) => {
    const mod = find({ key });
    if (window.stuckMods.includes(mod.id)) throw `${mod.name} wasn't taken out. Another mod needs it. Take that out first.`;
    if (waits) throw `${mod.name} wasn't taken out. ${waits}`;
    mod.active_folder = mod.enabled = false;
    delete failed[mod.id];
    order = order.filter((id) => id !== mod.id);
    if (mod.id === "winter") remains.push(mod.name);
    return mod.id === "winter" ? ["vehicle.gd: snow", "files that take the place of the game's"] : [];
  },
  new_downloads: () => {
    if (["nogame", "gonegame"].includes(state)) return [];
    if (running) return [wait("smoke", "Better Smoke", "1.3", "new", null, 1)];
    if (state === "first") return !none ? [] : [{ ...wait("DefiladeSE", "DefiladeSE", "1.2.1", "new", null, 1) }];
    return [
      ...(mods.find((m) => m.id === "radio")?.version === "1.1.0" ? [wait("radio", "Quiet Radio Chatter", "1.2.0", "newer", "1.1.0", 2)] : []),
      ...(mods.some((m) => m.id === "input_helper") ? [] : [wait("input_helper", "Input Helper", "1.0.0", "new", null, 3)]),
      ...(mods.some((m) => m.id === "smoke") ? [] : [{ ...wait("smoke", "Better Smoke", "1.3", "new", null, 1500), findings: [online, deletes] }]),
    ];
  },
  removed_mods: () => removed.map((m) => ({ ...m, id: m.entry.split("-")[1], installed: mods.find((x) => x.id === m.entry.split("-")[1])?.version ?? null })),
  undo_update: changeBeside(({ place }) => {
    const m = removed.find((x) => x.entry === place.entry);
    const now = mods.find((x) => x.id === m.entry.split("-")[1]);
    if (now.active_folder) throw "Close Defilade first.";
    removed = removed.filter((x) => x !== m);
    removed.unshift({ ...m, entry: `${Date.now()}-${now.id}`, version: now.version });
    now.version = m.version;
    return m.name;
  }),
  look_at_removed: ({ place }) => {
    const m = removed.find((x) => x.entry === place.entry);
    const id = m.entry.split("-")[1];
    return { ...wait(id, m.name, m.version, "older", null, 0), findings: id === "smoke" ? [online] : [] };
  },
  put_back_mod: change(({ place }) => {
    const m = removed.find((x) => x.entry === place.entry);
    const id = m.entry.split("-")[1];
    const now = mods.find((x) => x.id === id);
    removed = removed.filter((x) => x !== m);
    if (now) {
      removed.unshift({ root: 0, entry: `9-${id}`, name: now.name, version: now.version, at: Date.now() / 1000 });
      now.version = m.version;
    } else mods.push(mod(id, m.name, m.version, "Kestrel", "", [], { active_folder: false }));
    return m.name;
  }),
  live_places: () => madePlaces(),
  live_arrange: async () => {
    if (waits) throw `The order of your mods wasn't changed. ${waits}`;
    await new Promise((done) => setTimeout(done, 300));
    const { to_start } = madePlaces();
    const again = mods.filter((m) => to_start.includes(m.name)).map((m) => m.id);
    order = [...order.filter((id) => !again.includes(id)), ...again];
    return to_start;
  },
  load_now: async ({ key }) => {
    const mod = find({ key });
    while (state === "frozen" && running) await new Promise((done) => setTimeout(done, 200));
    if (state === "frozen") throw `Defilade closed while it was loading ${mod.name}, so that mod may have crashed it. It is off again, so Play starts without it.`;
    if (waits) throw `${mod.name} wasn't loaded. ${waits}`;
    const lacks = mods.find((m) => mod.needs.includes(m.id) && !m.active_folder);
    if (lacks) throw `${mod.name} wasn't loaded. It needs ${lacks.name}, which isn't running.`;
    if (window.broken.includes(`${mod.id}@${mod.version}`)) throw `${mod.name} wasn't loaded. DefiladeSE can't read its script main.gd. A restart won't change that, so look for a newer version of the mod.`;
    if (mod.id === "maps") throw `${mod.name} wasn't loaded. DefiladeSE can't read its script main.gd. A restart won't change that, so look for a newer version of the mod.`;
    mod.active_folder = mod.enabled = true;
    order.push(mod.id);
    return mod.id === "drone" ? ["[drone] Could not read waypoints.json"] : [];
  },
  set_all_enabled: change((a) => { for (const m of a.keys.map((key) => find({ key }))) m.active_folder = a.enabled; }),
  remove: change((a) => { const m = find(a); mods = mods.filter((x) => x !== m); }),
  mod_settings: (a) => find(a).settings.map(withChanged),
  change_setting: changeLive((a) => { find(a).settings.find((s) => s.key === a.setting).value = a.value; }),
  reset_settings: changeLive((a) => { for (const s of find(a).settings) if (!a.setting || a.setting === s.key) s.value = s.default; }),
  mod_pages: () => mods.filter((m) => (m.active_folder || m.id === "defilade_radio") && !m.switched_off && !m.problem).map((m) => ({ ...keyFrom(m), page: Boolean(pageFor[m.id]), settings: m.settings.map(withChanged) })),
  mod_page: (a) => pageFor[find(a).id](),
  press_button: ({ button, row }) => {
    if (button === "restart") began = Date.now();
    if (button === "remove") times = times.filter((t) => t.id !== row);
  },
  developer_mode: change(({ on }) => { developer.on = on; }),
  developer_reload_on_save: ({ on }) => { developer.reload = on; },
  developer_find_mistakes: ({ on }) => { developer.find_mistakes = on; },
  developer_work_on: ({ key, on }) => { const { id } = find({ key }); developer.mods = developer.mods.filter((m) => m !== id).concat(on ? id : []); },
  developer_new_mod: change(({ name, author }) => {
    const id = name.toLowerCase().replace(/[^a-z0-9]+/g, "_");
    if (mods.some((m) => m.id === id)) throw `You already have a mod with the id "${id}": ${name}`;
    mods.push(mod(id, name, "0.1.0", author, "", [bool("say_hello", "Say hello when a battle starts", true)], { source: null }));
    developer.mods.push(id);
    return id;
  }),
  developer_notes: () => {},
  developer_guide: () => "# How Defilade is put together",
  developer_look: change(() => ({ path: "D:\\Projects\\my-radio", id: "my_radio", name: "My Radio", findings: [online] })),
  developer_link: change(({ path }) => {
    mods.push(mod("my_radio", "My Radio", "0.2.0", "Osprey9", "", [], { source: null }));
    developer.mods.push("my_radio");
    developer.links.push({ root: 0, entry: "my_radio", active_folder: true, folder: path });
    findings.my_radio = [online];
    trusted.add("my_radio");
  }),
  developer_choose_godot: () => { developer.godot = "C:\\Tools\\Godot_v4.7.1-stable_win64.exe"; return true; },
  developer_check: () => ({ scripts: 6, with_godot: Boolean(developer.godot), note: null, mistakes: [
    { mod: "names", file: "list.gd", line: 52, text: "DefiladeSE has no get_squad(). The game skips it without a word. Did you mean get_squads()?", sure: true },
    ...(developer.godot ? [{ mod: "drone", file: "path.gd", line: 88, text: 'The method "set_txt()" is not present on the inferred type "Label" (but may be present on a subtype).', sure: false }] : []),
  ] }),
  developer_log: ({ position }) => ({ entries: gameLog.slice(position.log ?? 0), position: { log: gameLog.length }, fresh: false, more: false }),
  developer_reload: () => { gameLog.push(said(new Date().toTimeString().slice(0, 8), "info", "DefiladeSE", "Hot-reloading all mods...")); },
  developer_open: () => {},
  scenario_list: () => !boxed ? [] : [
    scene("own", "ridge", "The ridge at noon", "Made by you", 0, 1, "", []),
    scene("river", "crossing", "Night crossing", "River Nights", 20, 2, "Take the crossing before dawn and hold it until the column is over. The other side knows that you're coming.", ["river", "winter"], { made_with: "0.2.0" }),
    scene("river", "home", "<b>The long way</b> home", "River Nights", 15, 1, "What is left of the platoon has to get back.", ["river", "better_roads"]),
    scene("small", "stand", "Last stand", "The Scenario Box", 10, 1, "Twelve men and a trench.", [], { unfinished: true }),
  ],
  lobby_list: () => !boxed ? null : { age: Math.floor((Date.now() - lobbiesAt) / 1000), lobbies: [
    lobby("The last truck", 2, 3, [], { about: "One truck is still out there, and it carries what everybody waits for.", have: true }),
    lobby("King of the hill", 5, 6, [["winter"], ["night"], ["better_roads", 57]], { versus: true, state: "playing" }),
    lobby("The last truck", 1, 3, [], { locked: true, have: true }),
    lobby("Cold <b>engine</b>", 1, 2, [["sound_pack"]], { same_game: false }),
  ] },
  scenario_wish: ({ wish }) => { if (wish.what === "find") setTimeout(() => { lobbiesAt = Date.now(); }, 1500); },
  // /?state=scenarios knows no World Editor at first.
  world_editor: () => worldEditor,
  choose_world_editor: () => { worldEditor = "C:\\Tools\\Scenario Box World Editor\\Scenario Box World Editor.exe"; return true; },
  edit_scenario: ({ which }) => {
    console.log("World Editor", JSON.stringify(which));
    const same = JSON.stringify(which);
    if (which?.mine && inEditor.has(same)) return false;
    inEditor.add(same);
    return true;
  },
  open_need_page: () => {},
  snapshot_list: () => ({ list: snapshots, state: running ? asked : null }),
  snapshot_ask: ({ ask }) => {
    if (!running) return;
    asked = ask.do === "stop" ? { ...asked, stage: "done" } : ask.do === "take" ? { ...asked, stage: "waiting", want: ask.men } : { ...asked, stage: "loading", testing: true };
  },
  snapshot_delete: ({ id }) => { snapshots = snapshots.filter((s) => s.id !== id); },
  developer_pack: ({ key }) => {
    const { id, version } = find({ key });
    return { path: `D:\\Uploads\\${id}-${version}.zip`, files: 12, left_out: [".git", "main.gd.bak"], mistakes: [
      { mod: id, file: "mod.json", line: null, text: 'It has no "description".', sure: false },
      { mod: id, file: "own.json", line: null, text: "The mod writes this file, so it may hold your own settings or progress.", sure: false },
    ] };
  },
  find_clashes: () => { if (state === "problem") throw "Could not read your clash choices"; return findClashes(); },
  turn_off_part: change(({ key, setting }) => {
    const m = find({ key });
    const s = settingOf(m.id, setting);
    made.settings.push({ mod_id: m.id, mod_name: m.name, setting, label: s.label, shown: s.value, after: false });
    s.value = false;
  }),
  move_key: change(({ key, by, to }) => {
    const m = find({ key });
    made.keys.push({ mod_id: m.id, mod_name: m.name, action: by.action ?? by.setting, label: by.action ? "Mute the radio" : "Menu key", from: keyFor[m.id], to });
    keyFor[m.id] = to;
  }),
  undo_part: change(({ modId, setting }) => {
    const i = made.settings.findIndex((s) => s.mod_id === modId && s.setting === setting);
    settingOf(modId, setting).value = made.settings.splice(i, 1)[0].shown;
  }),
  undo_key: change(({ modId, action }) => {
    const i = made.keys.findIndex((k) => k.mod_id === modId && k.action === action);
    keyFor[modId] = made.keys.splice(i, 1)[0].from;
  }),
  set_solo_battles: change(({ choice }) => { solo.choice = choice; }),
  set_switch: change((a) => { switches = switches.filter((s) => s !== a.switch).concat(a.on ? a.switch : []); }),
  take_out_files: () => { report.problems = []; },
  put_mods_back: () => { report.problems = report.problems.slice(1); return 0; },
  hide_problems: () => { report.hidden = true; },
  affected_mods: () => broken,
  hide_affected: () => { broken = []; },
  developer_names: ({ query, show }) => {
    if (state === "developer") return { made: null, updated: null, total: 0, hits: [] };
    const found = names.filter((n) => (show === "all" || (show === "update" ? n.what : n.text.includes({ functions: "func ", variables: "var ", signals: "signal ", constants: "const " }[show])))
      && query.toLowerCase().split(/\s+/).every((w) => `${n.script} ${n.text}`.toLowerCase().includes(w)));
    return { made: today - 86400, updated: today - 90000, total: found.length === names.length ? 4210 : found.length, hits: found.map((n) => ({ ...n, what: show === "update" ? n.what : null, before: show === "update" ? n.before : "" })) };
  },
  hide_game_update: () => { report.game_updated = false; },
  reorder: change(({ keys }) => { mods = [...keys.map((k) => find({ key: k })), ...mods.filter((m) => m.problem)]; }),
  preset_switch: change(({ name }) => {
    const next = presets.find((p) => p.name === name).settings;
    if (sharedSettings) setSettings(sharedSettings);
    sharedSettings = next ? settingsNow() : null;
    if (next) setSettings(next);
    preset = presets.find((p) => p.name === name);
    const rank = (m) => preset.order.indexOf(m.entry) + 1 || Infinity;
    mods.sort((a, b) => (rank(a) === rank(b) ? 0 : rank(a) - rank(b)));
    for (const m of mods) m.active_folder = preset.on.includes(m.entry);
  }),
  preset_save: () => { Object.assign(preset, snapshot(), preset.settings && { settings: settingsNow() }); },
  preset_add: ({ name, ownSettings }) => {
    if (presets.some((p) => p.name === name)) throw `There is already a preset called ${name}`;
    if (ownSettings) sharedSettings ??= settingsNow();
    else if (sharedSettings) { setSettings(sharedSettings); sharedSettings = null; }
    presets.push((preset = { name, ...snapshot(), ...(ownSettings && { settings: settingsNow() }) }));
  },
  share_list: () => {
    const on = mods.filter((m) => m.active_folder);
    const lines = on.map((m, i) => `${i + 1}. ${m.name} | ${m.version || "?"} | ${m.id} | ${m.source ? `nexusmods.com/defilade/mods/${m.source.mod_id}` : "no link"}`);
    const text = ["```", `Defilade mod list "${preset.name}": ${on.length} mods, in load order`, "Needs DefiladeSE 1.1.3: nexusmods.com/defilade/mods/3", ...lines, "```"].join("\n");
    return { text, too_long: state === "many", no_link: on.filter((m) => !m.source).map((m) => m.name), left_out: [] };
  },
  read_list: ({ text }) => ({
    ...earlierList(text),
    name: freeName(text.match(/mod list "(.*?)"/)?.[1] ?? "Shared list"), lost: 0, unnamed: Number(text.match(/^And (\d+) more/m)?.[1] ?? 0), mods: listItems(text).map((i) => {
      const m = mods.find((x) => x.id === i.id);
      return { ...i, name: m?.name ?? i.name, installed: Boolean(m), have: m && m.version !== i.version ? m.version : null };
    }),
  }),
  preset_add_list: change(({ text, name, instead }) => {
    const items = listItems(text);
    for (const i of items) listed[i.id] = i;
    presets = presets.filter((p) => p.name !== instead);
    presets.push({ name, list: true, on: items.map((i) => i.id), order: items.map((i) => i.id) });
    commands.preset_switch({ name });
  }),
  preset_mods: ({ name }) => presets.find((p) => p.name === name).on.map((id) => ({ id, name: mods.find((m) => m.id === id)?.name ?? listed[id]?.name ?? id, version: listed[id]?.version ?? "", mod_id: listed[id]?.mod_id ?? null })),
  preset_keep_list: ({ text, name, instead }) => {
    const items = listItems(text);
    for (const i of items) listed[i.id] = i;
    const same = presets.find((p) => p.on.join() === items.map((i) => i.id).join());
    if (same) return { name: same.name, made: false };
    presets = presets.filter((p) => p === preset || p.name !== instead);
    if (presets.some((p) => p.name === name)) throw `There is already a preset called ${name}`;
    presets.push({ name, list: true, on: items.map((i) => i.id), order: items.map((i) => i.id) });
    return { name, made: true };
  },
  preset_adopt: ({ name }) => {
    const to = presets.find((p) => p.name === name);
    if (mods.every((m) => m.active_folder === to.on.includes(m.id)) && !to.settings && !preset.settings) preset = to;
    return preset === to;
  },
  closed_pages: ({ pages }) => { if (!checkUpdates) return {}; return pages.includes(66) ? { 66: "staff" } : {}; },
  listed_downloads: ({ wanted, seen }) => {
    if (!canAdd()) throw "Close Defilade first.";
    const files = window.inDownloads.filter((f) => wanted.some((w) => w.id === f.id));
    const mark = JSON.stringify([files, window.noMod, wanted, mods.map((m) => m.version)]);
    return { mark, files: mark === seen ? null : files, unfinished: window.unfinished, no_mod: window.noMod ?? null };
  },
  multiplayer_mods: () => window.allowed ?? true,
  set_multiplayer_mods: ({ on }) => { window.allowed = on; },
  can_keep_mods: () => true,
  private_mods: () => mods.filter((m) => m.enabled).map((m) => [m.id, m.name, false]),
  set_private_mod: () => {},
  lobby_here: () => ({ running, other_files: running ? window.otherFiles : [], open: running && inLobby, chosen: running && inLobby && state === "lobbychosen", alone: state === "lobbyalone", away: "", own: ["lobbyhost", "lobbyalone"].includes(state), back: wayBack && {
    why: "", was: "Everyday", open: state !== "lobbyalone", first: state === "lobbychosen", own: state === "lobbyhost", updated: false, ...wayBack,
    mods: presets.find((p) => p.name === wayBack.preset)?.on.map((id) => ({ id, name: mods.find((m) => m.id === id)?.name ?? listed[id]?.name ?? id, version: listed[id]?.version ?? "", mod_id: listed[id]?.mod_id ?? null })) ?? null } }),
  // `wished` is what "Get missing mods" in the game left: [number, list, whether it was opened].
  lobby_wanted: ({ seen }) => (window.wished && window.wished[0] !== seen ? window.wished : null),
  lobby_opened: () => {},
  lobby_leave: ({ preset }) => {
    if (state === "lobbystuck") { wayBack = { step: "closing", preset }; setTimeout(() => { running = inLobby = false; wayBack.step = "left"; }, 5000); throw "Defilade is still closing. If it doesn't, press Stop game. You can go back to the lobby afterwards."; }
    running = inLobby = false;
    wayBack = { step: "left", preset };
  },
  // The first try fails in "lobbyfull", and Steam sleeps in "lobbyslow".
  lobby_return: () => {
    if (!running && presets.some((p) => p.name === wayBack.preset)) commands.preset_switch({ name: wayBack.preset });
    const tried = wayBack.tried;
    wayBack = { ...wayBack, tried: true, step: "coming" };
    const then = (step, ms) => setTimeout(() => {
      Object.assign(wayBack, { step, why: step === "missed" ? "That lobby is full." : "" });
      if (step !== "slow") window.startGame();
      inLobby = step === "arrived";
    }, ms);
    if (!tried && state === "lobbyslow") return void then("slow", 2000);
    then(!tried && state === "lobbyfull" ? "missed" : "arrived", 2000);
  },
  lobby_forget: () => { wayBack = null; },
  preset_forget: ({ id }) => { preset.on = preset.on.filter((x) => x !== id); preset.order = preset.order.filter((x) => x !== id); },
  open_gone_page: () => {},
  preset_rename: ({ from, to }) => { presets.find((p) => p.name === from).name = to; if (wayBack?.preset === from) wayBack.preset = to; },
  preset_delete: change(({ name }) => {
    const current = preset.name === name;
    presets = presets.filter((p) => p.name !== name);
    if (current) commands.preset_switch(presets[0]);
  }),
};
const hour = 3600;
const today = Math.floor(Date.now() / 1000);
const part = (changes, now, then, names = [], missing = 0) => ({ changes, names, missing, now: now && today - now * hour, then: then && today - then * hour });
let copies = [
  { id: "3-play", made: today - 3 * hour, reason: "play", campaign: part(1, 1, 20), battles: part(2, 1, 30), settings: part(3, 1, 4), other: part(2, 1, 40, ["mod_stats.json", "skirmishes"]) },
  { id: "2-restore", made: today - 50 * hour, reason: "restore", campaign: part(0, 1, 1), battles: part(0, 1, 1), settings: part(1, 1, 51), other: part(0, 1, 1) },
  { id: "1-play", made: today - 90 * hour, reason: "play", campaign: part(1, 1, null), battles: part(2, 1, 95, [], 3), settings: part(4, 1, 91), other: part(0, null, null) },
];
commands.list_saves = () => ({ copies: state === "nosaves" ? [] : copies, seen: "a" });
commands.restore_saves = change(({ id, parts }) => {
  if (!copies.some((c) => c.id === id)) throw "That copy is no longer there";
  return id === "1-play" && parts.includes("battles") ? ["saved_games/game/0123456789abcdef/g1.dsav"] : [];
});
window.calls = [];
// What a try can put into the downloads folder, and what the lobby says about files.
Object.assign(window, { inDownloads: [], unfinished: 0, otherFiles: [], stuckMods: [], broken: [], failing: {}, slow: {}, closeGame: () => { running = inLobby = false; }, startGame: () => { running = true; order = []; remains = []; } });
// Call window.dragFiles("enter" | "drop" | "leave", paths) to act out a drag from the desktop.
const webview = { getCurrentWebview: () => ({ onDragDropEvent: async (f) => { window.dragFiles = (type, paths, position) => f({ payload: { type, paths, position } }); } }) };
let progress;
const event = { listen: async (name, f) => { if (name === "update-progress") progress = f; } };
window.__TAURI__ = { webview, event, core: { invoke: async (name, args = {}) => {
  await new Promise((r) => setTimeout(r, window.slow[name] ?? 15));
  window.calls.push([name, args]);
  if (window.failing[name]) throw window.failing[name];
  if (!commands[name]) throw `Unknown command ${name}`;
  return structuredClone(await commands[name](args));
} } };
