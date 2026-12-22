// Stands in for the Rust side, so the window can be opened in a normal browser. Not shipped.
// Add ?state=nogame, nomods, many, noextender, running, mac, nosaves, offline, nexus, badzip or problem to the address
// for other situations.
const state = new URLSearchParams(location.search).get("state");
const mod = (entry, name, version, author, description, settings = [], extra = {}) => ({
  root: 0, entry, id: entry, name, version, author, description, active_folder: true, problem: null, source: { mod_id: entry.length, size: 1 }, needs: [], settings, ...extra,
});
const bool = (key, label, value) => ({ key, label, kind: "bool", description: "", value, min: null, max: null, step: null, options: [] });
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
if (state === "nomods" || state === "nogame") mods = [];
if (state === "many") for (let i = 30; i--; ) mods.push(mod(`extra${i}`, `Extra mod ${i} with a rather long name <b>x</b>`, "1.0.0-beta.12", "Someone With A Long Name", "Text. ".repeat(80), [], i ? {} : { problem: "Won't load. mod.json is not valid: EOF while parsing" }));
const snapshot = () => ({ on: mods.filter((m) => m.active_folder).map((m) => m.entry), order: mods.map((m) => m.entry) });
const all = snapshot();
let presets = [{ name: "Everyday", ...all }, { name: "Realism", on: ["sight", "radio", "winter", "night"], order: all.order }, { name: "With friends", on: ["names", "maps", "gone"], order: [...all.order].reverse() }];
let preset = presets[0];
const find = ({ key }) => {
  const m = mods.find((x) => x.entry === key.entry && x.active_folder === key.active_folder);
  if (!m) throw `"${key.entry}" is no longer there`;
  return m;
};
const change = (action) => (args) => {
  if (state === "running") throw "Close Defilade first.";
  return action(args);
};
const none = ["nogame", "noextender"].includes(state);
const commands = {
  load: () => {
    const on = new Set(mods.filter((m) => m.active_folder && !m.problem).map((m) => m.id));
    const now = snapshot();
    const same = preset.order.filter((x) => now.order.includes(x)).join() === now.order.join()
      && preset.on.filter((x) => now.order.includes(x)).sort().join() === now.on.sort().join();
    return {
      game: state === "nogame" ? null : { dir: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\Defilade", build: state === "mac" ? "mac" : "windows" },
      online: state !== "nexus", running: state === "running", problem: state === "problem" ? "Could not read presets.json: it is not valid" : null,
      extender: state === "nogame" ? null : state === "noextender" ? "missing" : "installed",
      extender_version: none ? null : "1.1.3",
      mods: mods.map(({ needs, settings, ...m }) => ({ ...m, enabled: on.has(m.id), missing: needs.filter((n) => !on.has(n)) })),
      presets: ["nogame", "problem"].includes(state) ? null : {
        list: presets.map((p) => ({ name: p.name, on: p.on.length, current: p === preset })),
        edited: !same, gone: preset.on.filter((x) => !mods.some((m) => m.id === x)),
      },
    };
  },
  check_extender: () => {
    if (state === "offline") throw "Could not reach Nexus Mods";
    return { state: "outdated", published: 1797900000 };
  },
  check_mods: () => {
    if (state === "offline") throw "Could not reach Nexus Mods";
    // One with an update, one that isn't on its page, and the rest up to date.
    return mods.filter((m) => m.source && m.entry !== "names").map((m) => ({
      root: m.root, entry: m.entry, active_folder: m.active_folder,
      details: { author: m.author, version: "3", update: m.entry === "radio" ? { version: "4", published: 1797900000 } : null },
    }));
  },
  open_mod_page: () => {},
  choose_game: () => true, open_mods: () => {}, open_mod: () => {}, open_page: () => {}, play: () => {},
  install_mods: change(() => {
    if (state === "badzip") throw "broken.zip: this isn't a zip file\nother.zip: no mod.json inside";
    mods.push(mod("input_helper", "Input Helper", "1.0.0", "Osprey9", "Shared key handling for other mods."));
    return ["Input Helper"];
  }),
  set_enabled: change((a) => { find(a).active_folder = a.enabled; }),
  remove: change((a) => { const m = find(a); mods = mods.filter((x) => x !== m); }),
  mod_settings: (a) => find(a).settings,
  change_setting: change((a) => { find(a).settings.find((s) => s.key === a.setting).value = a.value; }),
  reorder: change(({ keys }) => { mods = [...keys.map((k) => find({ key: k })), ...mods.filter((m) => m.problem)]; }),
  preset_switch: change(({ name }) => {
    preset = presets.find((p) => p.name === name);
    const rank = (m) => preset.order.indexOf(m.entry) + 1 || Infinity;
    mods.sort((a, b) => (rank(a) === rank(b) ? 0 : rank(a) - rank(b)));
    for (const m of mods) m.active_folder = preset.on.includes(m.entry);
  }),
  preset_save: () => { Object.assign(preset, snapshot()); },
  preset_add: ({ name }) => {
    if (presets.some((p) => p.name === name)) throw `There is already a preset called ${name}`;
    presets.push((preset = { name, ...snapshot() }));
  },
  preset_rename: ({ from, to }) => { presets.find((p) => p.name === from).name = to; },
  preset_delete: change(({ name }) => {
    const current = preset.name === name;
    presets = presets.filter((p) => p.name !== name);
    if (current) commands.preset_switch(presets[0]);
  }),
};
const hour = 3600;
const today = Math.floor(Date.now() / 1000);
const part = (changes, now, then) => ({ changes, now: now && today - now * hour, then: then && today - then * hour });
let copies = [
  { id: "3-play", made: today - 3 * hour, reason: "play", campaign: part(1, 1, 20), settings: part(3, 1, 4) },
  { id: "2-restore", made: today - 50 * hour, reason: "restore", campaign: part(0, 1, 1), settings: part(1, 1, 51) },
  { id: "1-play", made: today - 90 * hour, reason: "play", campaign: part(1, 1, null), settings: part(4, 1, 91) },
];
commands.list_saves = () => ({ copies: state === "nosaves" ? [] : copies, seen: "a" });
commands.restore_saves = change(({ id }) => { if (!copies.some((c) => c.id === id)) throw "That copy is no longer there"; });
window.calls = [];
window.__TAURI__ = { core: { invoke: async (name, args = {}) => {
  await new Promise((r) => setTimeout(r, 15));
  window.calls.push([name, args]);
  if (!commands[name]) throw `Unknown command ${name}`;
  return structuredClone(commands[name](args));
} } };
