const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

const EXTENDER = {
  missing: "Most mods need DefiladeSE. Download it from Nexus Mods, then add the file here like any mod.",
  needs_reinstall: "Part of DefiladeSE is missing, so mods won't load. Add its download again to fix it.",
};
const EXTENDER_MAC = "Most mods need the Mac version of DefiladeSE. Download its .zip from Nexus Mods, then add it here like any mod.";

// DefiladeSE's own switches, by the box that shows them.
const SWITCHES = { "se-solo": "single_process_sp", "se-badge": "show_corner_badge" };

let view = { mods: [] };
let picked = null; // Key of the mod shown in the details panel, or { gone: id } for one that isn't installed.
const chosen = new Set(); // Places of the mods selected to be turned on or off together.
let anchor = null; // Where a selection with Shift starts.
let shown = ""; // What the details panel was drawn from, so it is only redrawn when that changes.
let renaming = null;
let update = { state: "none" };
let manager = { state: "none" }; // Whether a newer version of this app is out.
let checkedVersion;
let checks = { mods: new Map(), asked: "" }; // What the files of the installed mods can do.
let startNote = { text: "", at: 0 }; // What was said when a game was started, and when.
let nexus = { state: "none", mods: new Map(), asked: "" }; // What Nexus Mods says about the installed mods.

// Without the characters that turn the text after them back to front. A mod could use one to
// change how a warning reads.
const plain = (text) => String(text).replace(/[\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/g, "");

// Mod details come from other people's files, so they are only ever set as text.
function el(tag, className, ...children) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  node.append(...children.filter((c) => c !== "" && c != null && c !== false).map((c) => (c instanceof Node ? c : plain(c))));
  return node;
}

function icon(name) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  const use = document.createElementNS(ns, "use");
  use.setAttribute("href", `#i-${name}`);
  svg.setAttribute("aria-hidden", "true");
  svg.append(use);
  return svg;
}

// `id` lets the focus return to the same button after a redraw.
function button(id, className, onclick, ...children) {
  const node = el("button", className, ...children);
  node.type = "button";
  node.dataset.focus = id;
  node.onclick = onclick;
  return node;
}

// Grey while the game runs, and says why when the mouse is over it.
function onlyWhenClosed(control, running = view.running, otherwise = false) {
  control.disabled = running || otherwise;
  if (running) {
    control.dataset.title ??= control.title;
    control.title = "Close Defilade first, then you can change this.";
  } else if ("title" in control.dataset) {
    control.title = control.dataset.title;
    delete control.dataset.title;
  }
}

function iconButton(id, name, label, onclick) {
  const node = button(id, "bare", onclick, icon(name));
  node.setAttribute("aria-label", label);
  node.title = label;
  return node;
}

function say(text, error = false) {
  $("message-text").textContent = plain(text);
  $("message").hidden = !text;
  $("message").classList.toggle("error", error);
}

// True for yes. With `other`, a third button, picking that one gives "other".
function ask(text, yes, other = "") {
  const dialog = $("confirm");
  $("confirm-text").textContent = plain(text);
  $("confirm-yes").textContent = yes;
  $("confirm-other").textContent = other;
  $("confirm-other").hidden = !other;
  dialog.returnValue = "no";
  dialog.showModal();
  return new Promise((done) => (dialog.onclose = () => done(dialog.returnValue === "other" ? "other" : dialog.returnValue === "yes")));
}

const keyOf = (mod) => ({ root: mod.root, entry: mod.entry, active_folder: mod.active_folder });
const sameKey = (a, b) => a.root === b.root && a.entry === b.entry && a.active_folder === b.active_folder;
const nameOf = (id) => view.mods.find((m) => m.id === id)?.name ?? id;
const loadable = () => view.mods.filter((m) => !m.problem);

const placeOf = (mod) => `${mod.root}/${mod.entry}`;
// Undefined once the mod's file has been replaced by another one, until that is looked up.
function onNexus(mod) {
  const known = mod.source && nexus.mods.get(placeOf(mod));
  return known && known.size === mod.source.size && known.mod_id === mod.source.mod_id ? known.details : undefined;
}
// Why a mod's file can't be downloaded any more. An author can take a mod down too, and a virus
// scan can be wrong, so none of this may say that a mod is harmful.
const TROUBLE = {
  staff: { flag: "Removed by staff", said: "Nexus Mods staff removed", more: "The manager can't see why. Staff remove mods that break a rule, and mods that are harmful. If this one was harmful, turning it off doesn't undo what it already did, so also scan your computer." },
  quarantined: { flag: "Flagged by scan", said: "Nexus Mods' virus scan flagged your copy of", more: "Downloads of that file are stopped. This happens to harmless mods too, and staff may still clear it. The mod's page may say more." },
  review: { flag: "Under review", said: "Nexus Mods staff are looking into", more: "Its page is closed until they are done. That doesn't mean something is wrong with it." },
  gone: { said: "The author removed or hid", more: "It won't get updates while its page is closed. Authors do this for all kinds of reasons." },
};
const keptName = (mod, trouble) => `${mod.source.mod_id}/${mod.source.size}/${trouble}`;
// What to warn about: not when only the author took it down, or when the person keeps it anyway.
function takenDown(mod) {
  const trouble = onNexus(mod)?.trouble;
  return TROUBLE[trouble]?.flag && !view.kept.includes(keptName(mod, trouble)) ? TROUBLE[trouble] : null;
}

// Nexus knows the real author. Some mods say "you" or "Local" in their own files.
const authorOf = (mod) => onNexus(mod)?.author || (["you", "local"].includes(mod.author.toLowerCase()) ? "" : mod.author);
const versionOf = (mod) => mod.version || onNexus(mod)?.version || "";
const dateOf = (seconds) => new Date(seconds * 1000).toLocaleDateString(undefined, { dateStyle: "long" });

// Turning a mod on or off moves it to another folder, so fall back to the same name.
function pickedMod() {
  if (!picked) return null;
  return view.mods.find((m) => sameKey(m, picked)) ?? view.mods.find((m) => m.root === picked.root && m.entry === picked.entry) ?? null;
}

// Mods the preset uses that aren't installed.
const gone = () => view.presets?.gone ?? [];
const pickedGone = () => gone().find((g) => g.id === picked?.gone);
const otherVersion = (mod) => view.presets?.other_versions.find((o) => o.id === mod.id)?.wants;
const isOpen = () => clashes.open || Boolean(pickedMod() ?? pickedGone());

// ---- Actions ----

// Runs an action, shows how it went, then redraws from what is really on disk.
async function run(action, done = "") {
  const focusAgain = rememberFocus();
  say("");
  document.body.inert = true;
  try {
    const result = await action();
    say(typeof done === "function" ? done(result) : done);
  } catch (e) {
    say(String(e), true);
  }
  try {
    await refresh();
  } catch (e) {
    say(String(e), true);
  }
  document.body.inert = false;
  focusAgain();
}

// Redrawing replaces the button that had the focus with a new one.
function rememberFocus() {
  const id = document.activeElement?.dataset.focus ?? document.activeElement?.id;
  return () => id && (document.querySelector(`[data-focus="${CSS.escape(id)}"]`) ?? $(id))?.focus();
}

function keepFocus(redraw) {
  const focusAgain = rememberFocus();
  redraw();
  focusAgain();
}

// What a mod can do beyond the game that the person hasn't accepted yet.
// What a mod can do, and with what, such as the name of a server. `fresh` is what an update adds.
function canDo(finding, fresh = []) {
  const all = [...fresh, ...finding.details.filter((d) => !fresh.includes(d))];
  const more = all.length > 3 ? ` and ${all.length - 3} more` : "";
  return `${finding.text}${all.length ? `: ${all.slice(0, 3).join(", ")}${more}` : ""}`;
}
// What to do about it, where that isn't plain.
const advice = (finding) => finding.kind === "sign_in" && "Never type the password of an account into a mod's window. Neither Defilade nor this app asks for one during a game.";
const unasked = (found) => (found && !found.trusted ? found.findings.filter((f) => f.asks) : []);
const checkOf = (mod) => checks.mods.get(placeOf(mod));
const lowerFirst = (text) => text[0].toLowerCase() + text.slice(1);

const setEnabled = (mod, enabled) => setAllEnabled([mod], enabled);

// The same mods, and the installed ones they can't load without.
function withNeeds(mods) {
  const all = [...mods];
  for (const mod of all)
    for (const id of mod.missing) {
      const other = view.mods.find((m) => m.id === id && !m.problem);
      if (other && !all.some((m) => m.id === id)) all.push(other);
    }
  return all;
}

// Asks about mods that reach beyond the game or were taken down. True if there is nothing to ask.
// `what` is what is about to happen to them, for the question and its button.
// What the player said yes to, by mod. A mod's files can change while the question is open or while
// the mod waits for the battle to end, so nothing that wasn't named is accepted.
const agreed = new Map();
const kindsOf = (mod) => unasked(checkOf(mod)).map((f) => f.kind);

async function sureAbout(mods, what) {
  const risky = mods.filter((m) => unasked(checkOf(m)).length);
  const down = mods.filter(takenDown);
  const doubtful = mods.filter((m) => risky.includes(m) || down.includes(m));
  if (!doubtful.length) return true;
  const can = (mod) => unasked(checkOf(mod)).map((f) => `it ${lowerFirst(canDo(f))}`).join("; ");
  const why = (mod) => {
    const { said, more } = takenDown(mod) ?? {};
    const nexus = said && (mods.length === 1 ? `${said} this mod. ${more}` : `${said} it.`);
    return [nexus, risky.includes(mod) && `The check found that ${can(mod)}.`].filter(Boolean).join(" ");
  };
  const question = mods.length === 1
    ? `${what} ${mods[0].name}? ${why(mods[0])}${risky.length ? " Only go on if you trust whoever made it." : ""}`
    : `${what} ${count(mods.length, "mod")}? ${doubtful.length === 1 ? "One needs" : `${doubtful.length} need`} a closer look:\n\n${doubtful.map((m) => `${m.name}: ${why(m)}`).join("\n")}\n\nOnly go on if you trust whoever made them.`;
  const kinds = risky.map((m) => [placeOf(m), kindsOf(m)]);
  if (!(await ask(question, what))) return false;
  for (const [place, named] of kinds) agreed.set(place, named);
  return true;
}

async function setAllEnabled(asked, enabled, done = "") {
  // Right after the window opened, nobody knows yet what there is to ask about.
  if (enabled) await waitForCheck();
  const mods = enabled ? withNeeds(asked) : asked;
  const extra = mods.slice(asked.length);
  if (extra.length)
    done = `${done || `Turned on ${named(asked.map((m) => m.name))}`}, and also ${named(extra.map((m) => m.name))}, which ${asked.length === 1 ? "it needs" : "they need"}`;
  if (enabled && !(await sureAbout(mods, "Turn on"))) return void drawTable();
  const risky = enabled ? mods.filter((m) => unasked(checkOf(m)).length) : [];
  await run(async () => {
    for (const mod of risky) await trust(mod);
    await invoke("set_all_enabled", { keys: mods.map(keyOf), enabled });
  }, done);
}

// With two copies of a mod, only one can load, so turning on many leaves the other off.
const canTurnOn = (mods) => mods.filter((m, i) => !m.enabled
  && !view.mods.some((o) => o.id === m.id && o.enabled) && mods.findIndex((o) => o.id === m.id) === i);

// Mods that the running game couldn't load. The tick for all mods leaves them out, or it would only
// ever try these again and never turn the others off.
const refused = new Set();
const asTried = (mod) => JSON.stringify([mod.root, mod.entry, mod.version]);
function allToTurnOn(mods) {
  const all = canTurnOn(mods);
  return mods.some((m) => m.enabled) ? all.filter((m) => !refused.has(asTried(m))) : all;
}

async function setMany(mods, enabled) {
  if (view.running) return changeInGame(enabled ? canTurnOn(mods) : mods.filter((m) => m.enabled), enabled);
  const change = enabled ? canTurnOn(mods) : mods.filter((m) => m.enabled);
  const all = enabled ? withNeeds(change) : change;
  if (change.length) await setAllEnabled(change, enabled, `Turned ${enabled ? "on" : "off"} ${count(change.length, "mod")}`);
  return all;
}

// The game can only add a mod behind those that run. Where two mods change the same thing, the order
// decides who wins, and other players may have them in the usual one. So `to_start` names the mods
// that have to be started again, and `fixed` those that only a restart puts right, with the reason.
const inOrder = { to_start: [], fixed: [] };
let places = inOrder;
let placesFor = "";
async function checkPlaces() {
  // Without a way in, nothing came late.
  const now = !view.live ? "" : JSON.stringify([view.order, view.remains, view.mods.filter((m) => m.enabled).map((m) => [placeOf(m), m.version])]);
  if (now === placesFor) return;
  placesFor = now;
  const next = now ? await invoke("live_places").catch(() => inOrder) : inOrder;
  if (now !== placesFor || JSON.stringify(next) === JSON.stringify(places)) return;
  places = next;
  keepFocus(() => {
    drawIssues();
    if ($("missing").open) drawMissing();
  });
}

// Starts mods again where the order matters, so that they run as after a restart. Says what it did.
async function putInOrder() {
  try {
    const { to_start: names } = await invoke("live_places");
    if (!names.length) return "";
    say(`Putting ${named(names)} in order…`);
    const done = await withWayOut(named(names), true, () => invoke("live_arrange"));
    return done.length ? `${named(done)} started again, so that your mods run in their usual order.` : "";
  } catch (e) {
    return String(e);
  }
}

// Into the game that is running.
async function loadNow(mod) {
  await waitForCheck();
  const all = withNeeds([mod]).filter((m) => !m.enabled);
  if (!(await sureAbout(all, "Load"))) return;
  await run(async () => {
    forget(all);
    const { done, failed, notes, text } = await loadEach(all);
    if (done.includes(mod)) picked = { ...keyOf(mod), active_folder: true };
    if (failed) throw text;
    const also = all.filter((m) => m !== mod).map((m) => m.name);
    return `${mod.name} is loaded and stays on.${also.length ? ` So ${also.length === 1 ? "is" : "are"} ${named(also)}, which it needs.` : ""}${notes.map((n) => ` ${n}`).join("")}`;
  }, (text) => text);
  if (document.activeElement === document.body) document.querySelector('[data-focus="take-out"]')?.focus();
}

// What the running game does next, as { root, entry, name, on, closed }: mods to load or take out as soon as
// the battle is over. If the game closes first, they are turned on or off for the next start.
// With `closed` they wait for that in any case. With `items` it is a new version of a mod that runs.
let queue = [];
const queued = (mod) => queue.find((q) => q.root === mod.root && q.entry === mod.entry);
const forget = (mods) => { queue = queue.filter((q) => !mods.some((m) => m.root === q.root && m.entry === q.entry)); };

// These stay as they are after all. Then a mod that stays on keeps what it needs, and one that doesn't
// come keeps away those that need it.
function takeBack(mods) {
  const all = [...mods];
  const tied = (mod) => (m) => queued(m) && !queued(m).items && !all.includes(m) && m.enabled === mod.enabled
    && (mod.enabled ? mod.needs.includes(m.id) : m.needs.includes(mod.id));
  for (const mod of all) all.push(...view.mods.filter(tied(mod)));
  forget(all);
}

// Loading is off, or it needs a yes that can't be saved now: during a game only the window that
// started it can do that.
const onlyClosed = (mods) => Boolean(view.live_problem) || (!view.adding && mods.some((m) => !m.enabled && unasked(checkOf(m)).length));

async function putInQueue(mods, on) {
  if (on) await waitForCheck();
  const all = on ? withNeeds(mods).filter((m) => !m.enabled) : await sureToTakeOut(mods);
  if (on && !(await sureAbout(all, "Load"))) return;
  const closed = onlyClosed(all);
  await run(async () => {
    if (on && !closed) for (const mod of all) if (unasked(checkOf(mod)).length) await trust(mod);
    // What waits for the opposite can't happen any more.
    const waits = (m) => queued(m) && !queued(m).items && m.enabled === on && !all.includes(m);
    takeBack(view.mods.filter((m) => waits(m) && all.some((o) => (on ? o.needs.includes(m.id) : m.needs.includes(o.id)))));
    forget(all);
    queue.push(...all.map((m) => ({ root: m.root, entry: m.entry, name: m.name, on, closed })));
  });
}

// From the list: now if the game can, otherwise as soon as it can.
async function changeInGame(mods, on) {
  if (view.live_busy || onlyClosed(on ? withNeeds(mods) : mods)) await putInQueue(mods, on);
  else if (mods.length === 1 && (on || withUsers(mods).length === 1)) await (on ? loadNow(mods[0]) : takeOutNow(mods[0]));
  else {
    if (on) await waitForCheck();
    const all = on ? withNeeds(mods).filter((m) => !m.enabled) : await sureToTakeOut(mods);
    if (!on || (await sureAbout(all, "Load"))) await run(async () => {
      forget(all);
      const { failed, text } = await (on ? loadEach(all) : takeOutEach(all));
      if (failed) throw text;
      return text;
    }, (text) => text);
  }
  keepFocus(drawTable); // A box that was clicked shows again what is so.
  return mods;
}

// Called after every look at the game.
async function workOffQueue() {
  if (!queue.length || document.body.inert || document.querySelector("dialog[open]:not(#missing)")) return;
  const closed = !view.running && !view.guarded;
  if (!closed && (!view.live || view.live_problem || view.live_busy)) return;
  const now = queue.filter((q) => closed || !q.closed);
  if (!now.length) return;
  const updates = now.filter((q) => q.items);
  if (updates.length) return workOffUpdates(updates, closed);
  const find = (q) => view.mods.find((m) => m.root === q.root && m.entry === q.entry && m.enabled !== q.on);
  const [on, off] = [true, false].map((which) => now.filter((q) => q.on === which).map(find).filter(Boolean));
  queue = queue.filter((q) => !now.includes(q));
  if (!on.length && !off.length) return draw();
  const open = $("missing").open;
  if (open) $("missing").close();
  if (closed) {
    const changed = on.filter((m) => kindsOf(m).some((k) => !agreed.get(placeOf(m))?.includes(k)));
    for (const mod of changed) on.splice(on.indexOf(mod), 1);
    await run(async () => {
      if (off.length) await invoke("set_all_enabled", { keys: off.map(keyOf), enabled: false });
      for (const mod of on) if (unasked(checkOf(mod)).length) await trust(mod);
      if (on.length) await invoke("set_all_enabled", { keys: on.map(keyOf), enabled: true });
    }, [
      on.length && `${named(on.map((m) => m.name))} ${on.length === 1 ? "is" : "are"} on for the next start.`,
      off.length && `${named(off.map((m) => m.name))} ${off.length === 1 ? "is" : "are"} off now.`,
      changed.length && `${named(changed.map((m) => m.name))} changed after you said yes, so ${changed.length === 1 ? "it stays" : "they stay"} off. Look at what ${changed.length === 1 ? "it" : "they"} can do before you turn ${changed.length === 1 ? "it" : "them"} on.`,
    ].filter(Boolean).join(" "));
  } else {
    const said = [];
    await run(async () => {
      if (off.length) said.push(await takeOutEach(off));
      if (on.length) said.push(await loadEach(on));
      if (said.some((s) => s.failed)) throw said.map((s) => s.text).join(" ");
      return said.map((s) => s.text).join(" ");
    }, (text) => text);
    // The next battle can begin in the middle of it.
    if (view.live_busy) queue.push(...now.filter((q) => find(q) && !queued(q)));
    draw();
  }
  const inUse = await adoptIfAllRuns();
  if (inUse) {
    const [before, wrong] = [$("message-text").textContent, $("message").classList.contains("error")];
    // The order of the preset only counts from now on.
    let order = "";
    if (view.live && !view.live_busy) await run(async () => { order = await putInOrder(); });
    say([before, inUse, order].filter(Boolean).join(" "), wrong);
  }
  if (open) {
    getting.note = $("message-text").textContent;
    showMissing();
  }
}

// New versions of mods that were running. The rest of the queue comes with the next look.
async function workOffUpdates(updates, closed) {
  queue = queue.filter((q) => !updates.includes(q));
  const items = updates.flatMap((q) => q.items);
  const mods = view.mods.filter((m) => m.enabled && updates.some((q) => q.root === m.root && q.entry === m.entry));
  const open = $("missing").open;
  if (open) $("missing").close();
  if (closed || !mods.length) await run(() => invoke("install_mods", { items }), (names) => `Added ${named(names)}.`);
  else await replaceInGame(withUsers(mods), items);
  if (!open) return;
  getting.note = $("message-text").textContent;
  showMissing();
}

// The rest of the window is locked while the game works on a mod. A mod can freeze the game for
// good, so after a while this offers the only thing that helps then.
const SLOW_MS = 10000;
async function withWayOut(name, on, action) {
  const dialog = $("slow");
  let timer;
  const later = () => { timer = setTimeout(() => dialog.showModal(), SLOW_MS); };
  $("slow-text").textContent = plain(`Defilade is still ${on ? "loading" : "taking out"} ${name}. That can take a minute, and the game stands still meanwhile. If it stays frozen, stop it. You leave your lobby then, if you're in one.`);
  $("slow-stop").disabled = false;
  $("slow-stop").onclick = async () => {
    $("slow-stop").disabled = true;
    await invoke("stop_game").catch((e) => { $("slow-text").textContent = String(e); });
  };
  $("slow-wait").onclick = () => dialog.close();
  dialog.onclose = later; // Also with Escape.
  later();
  try {
    return await action();
  } finally {
    dialog.onclose = null;
    clearTimeout(timer);
    if (dialog.open) dialog.close();
  }
}

// Goes on with the others if one fails, unless the game can't do anything now: then each would
// only fail the same way, some after a long wait.
async function oneByOne(mods, on, pick, action) {
  let waiting = mods;
  const failed = [], done = [], notes = [];
  let stuck = null;
  while (waiting.length && !stuck) {
    const next = pick(waiting);
    waiting = waiting.filter((m) => m !== next);
    say(`${on ? "Loading" : "Taking out"} ${next.name}${mods.length > 1 ? ` (${done.length + failed.length + 1} of ${mods.length})` : ""}…`);
    try {
      const note = await withWayOut(next.name, on, () => action(next));
      if (note) notes.push(note);
      done.push(next);
    } catch (e) {
      failed.push(String(e));
      stuck = await invoke("live_stuck").catch(String);
      if (on && !stuck) refused.add(asTried(next));
      if (stuck && waiting.length) failed.push(`${named(waiting.map((m) => m.name))} ${waiting.length === 1 ? "wasn't" : "weren't"} tried.`);
    }
  }
  const some = (all) => (all.length > 3 ? count(all.length, "mod") : named(all.map((m) => m.name)));
  if (failed.length > 4) failed.splice(3, failed.length - 3, `${failed.length - 3} more ${on ? "weren't loaded" : "weren't taken out"}.`);
  const text = [done.length && (on ? `Loaded ${some(done)} into the game.` : `Took ${some(done)} out of the game.`), ...notes, ...failed].filter(Boolean).join(" ");
  return { done, failed: failed.length, stuck, notes, text };
}

// What a mod needs comes before the mod itself.
async function loadEach(mods, sort = true) {
  const said = await loadAll(mods);
  const note = sort && said.done.length ? await putInOrder() : "";
  if (note) {
    said.notes.push(note);
    said.text = `${said.text} ${note}`;
  }
  return said;
}

const loadAll = (mods) => oneByOne(mods, true,
  (waiting) => waiting.find((m) => !m.missing.some((id) => waiting.some((o) => o.id === id && o !== m))) ?? waiting[0],
  async (mod) => {
    if (unasked(checkOf(mod)).length) await trust(mod);
    const errors = await invoke("load_now", { key: keyOf(mod) });
    return errors.length && `${mod.name} logged ${errors.length === 1 ? "an error" : "errors"}, so part of it may not work: ${errors.join("; ")}.`;
  });

// And here after it. Otherwise the last one that came goes first: then none has to start again because
// another one leaves.
const takeOutEach = (mods) => oneByOne([...mods].sort((a, b) => view.order.indexOf(b.id) - view.order.indexOf(a.id)), false,
  (waiting) => waiting.find((m) => !waiting.some((o) => o !== m && o.needs.includes(m.id))) ?? waiting[0],
  // What it left behind is in `view.remains` from the next look on.
  async (mod) => { await invoke("take_out", { key: keyOf(mod) }); });

// Out of the game that is running.
// With the mods that need it, because the game keeps a mod that another one still needs.
function withUsers(mods) {
  const all = [...mods];
  for (const mod of all)
    all.push(...view.mods.filter((m) => m.enabled && m.needs.includes(mod.id) && !all.includes(m)));
  return all;
}

async function sureToTakeOut(mods) {
  const all = withUsers(mods);
  const more = all.slice(mods.length);
  if (!more.length) return all;
  const names = named(more.map((m) => m.name));
  const question = `${names} ${more.length === 1 ? "needs" : "need"} ${mods.length === 1 ? mods[0].name : "what you take out"}, so ${more.length === 1 ? "it goes" : "they go"} too. Take out ${count(all.length, "mod")}?`;
  return (await ask(question, "Take out")) ? all : [];
}

const takeOutNow = (mod) => run(() => {
  forget([mod]);
  say(`Taking out ${mod.name}…`);
  return withWayOut(mod.name, false, () => invoke("take_out", { key: keyOf(mod) }));
}, (left) => {
  picked = { ...keyOf(mod), active_folder: false };
  return left.length
    ? `${mod.name} is out and off, but it left something behind: ${left.join(", ")}. Restart Defilade before you play with others.`
    : `${mod.name} is out of the running game and off. The check found nothing left of it, but it can't see everything. If something looks odd, restart Defilade.`;
});

async function trust(mod, kinds = agreed.get(placeOf(mod)) ?? []) {
  // Looked at again either way, because it refuses a mod that changed since it was checked.
  checks.asked = "";
  const found = checkOf(mod);
  await invoke("trust_mod", { key: keyOf(mod), accepted: { [mod.id]: kinds } });
  if (found && kindsOf(mod).every((k) => kinds.includes(k))) found.trusted = true; // The new check takes a moment, and nobody should be asked twice.
}

async function removeMod(mod) {
  const question = linkOf(mod)
    ? `Stop using ${mod.name}? Only the link is removed. Your folder stays as it is.`
    : `Remove ${mod.name}? You can put it back later, under Options.`;
  if (await ask(question, "Remove"))
    run(() => invoke("remove", { key: keyOf(mod) }), `Removed ${mod.name}`);
}

function move(mod, to) {
  const mods = loadable();
  // By key, because a refresh replaces the objects.
  const from = mods.findIndex((m) => sameKey(m, mod));
  if (from < 0 || to === from || to < 0 || to >= mods.length) return;
  mods.splice(to, 0, ...mods.splice(from, 1));
  run(() => invoke("reorder", { keys: mods.map(keyOf) }));
}

// Here the bright button doesn't save, because most people don't want a lobby's mods in their own preset.
async function askAboutBorrowed(from, to) {
  const answer = await ask(`Since you saved ${from}, mods were loaded or taken out for a game. Keep ${from} as you saved it, and switch to ${to}?`, "Switch", "Save the changes first");
  return answer === "other" || (answer && "other");
}

async function switchPreset(name) {
  const current = view.presets.list.find((p) => p.current);
  if (name === current.name && !view.presets.edited) return closeMenus();
  let save = false;
  if (view.presets.edited) {
    const answer = name === current.name
      ? await ask(`Go back to the saved ${name}? Changes since then are lost.`, "Go back")
      : isBorrowed() ? await askAboutBorrowed(current.name, name)
      : await ask(`Your changes to ${current.name} aren't saved. Save them before switching to ${name}?`, "Save and switch", "Don't save");
    if (!answer) return;
    save = name !== current.name && answer !== "other";
  }
  closeMenus();
  const risky = await acceptedIn(name, `Switch to ${name}`, "Switch");
  if (!risky) return;
  await run(async () => {
    for (const mod of risky) await trust(mod);
    if (save) await invoke("preset_save");
    await invoke("preset_switch", { name });
  });
}

// Asks once about all mods in a preset whose warnings weren't accepted yet, before a switch turns
// them on. Returns those mods, or nothing if the person doesn't want to go on.
function acceptedIn(name, what, yes) {
  const { mods } = view.presets.list.find((p) => p.name === name);
  return accepted(view.mods.filter((m) => mods.some((key) => sameKey(m, key))), what, yes);
}

async function accepted(mods, what, yes) {
  await waitForCheck();
  const risky = mods.filter((m) => unasked(checkOf(m)).length);
  if (!risky.length) return risky;
  const can = risky.map((m) => `${m.name}: The check found that ${unasked(checkOf(m)).map((f) => `it ${lowerFirst(canDo(f))}`).join("; ")}.`);
  const question = `${what}? ${risky.length === 1 ? "One mod in it needs" : `${risky.length} mods in it need`} a closer look:\n\n${can.join("\n")}\n\nOnly go on if you trust whoever made ${risky.length === 1 ? "it" : "them"}.`;
  // What they read now, because a mod can change until it is accepted.
  const kinds = risky.map((m) => [placeOf(m), kindsOf(m)]);
  if (!(await ask(question, yes))) return null;
  for (const [place, named] of kinds) agreed.set(place, named);
  return risky;
}

async function deletePreset(preset) {
  const next = view.presets.list.find((p) => p !== preset);
  const question = `Delete the preset ${preset.name}? Your mods stay installed.${preset.current ? ` This switches to ${next.name}.` : ""}`;
  if (!(await ask(question, "Delete"))) return;
  const risky = preset.current ? await acceptedIn(next.name, `Delete ${preset.name} and switch to ${next.name}`, "Delete and switch") : [];
  if (!risky) return;
  run(async () => {
    for (const mod of risky) await trust(mod);
    await invoke("preset_delete", { name: preset.name });
    listRenamed(preset.name, "");
  });
}

// ---- Saves ----

const momentOf = (seconds) => new Date(seconds * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });

async function putBackSaves() {
  closeMenus();
  let saves;
  try {
    saves = await invoke("list_saves");
  } catch (e) {
    return say(String(e), true);
  }
  const { copies, seen } = saves;
  if (!copies.length) return say("There are no copies yet. The first one is made when you play with mods.");
  const dialog = $("saves");
  const pick = $("saves-pick");
  const parts = { campaign: $("saves-campaign"), battles: $("saves-battles"), settings: $("saves-settings"), other: $("saves-other") };
  const ticked = () => Object.keys(parts).filter((name) => parts[name].checked);
  pick.replaceChildren(...copies.map((c) => new Option(`${momentOf(c.made)}, before ${c.reason === "play" ? "playing with mods" : "putting back saves"}`, c.id)));
  const chosen = () => copies.find((c) => c.id === pick.value);
  const check = () => {
    const copy = chosen();
    $("saves-yes").disabled = !ticked().length;
    // The things a person could regret, so it says exactly how far back this goes.
    const warnings = {
      campaign: ({ now, then }) => !then ? "There was no campaign then, so yours will be taken out."
        : now > then ? `This undoes all campaign progress since ${momentOf(then)}, made with or without mods.`
        : now ? "This replaces the campaign you have now." : "",
      battles: ({ now, then }) => !then ? "There were no saved battles then, so yours will be taken out."
        : now > then ? `This undoes every battle saved since ${momentOf(then)}, with or without mods.`
        : now ? "This replaces the saved battles you have now." : "",
      settings: () => "",
      other: () => "The manager doesn't know what the other files are for. Newer ones will be replaced or taken out.",
    };
    $("saves-warning").textContent = ticked().map((name) => warnings[name](copy[name])).filter(Boolean).join("\n");
  };
  const show = () => {
    const copy = chosen();
    for (const [name, box] of Object.entries(parts)) {
      const { changes, names, missing, now, then } = copy[name];
      box.disabled = !changes;
      box.checked = name === "campaign" && changes > 0;
      // Most people have none of these.
      box.parentElement.hidden = (name === "battles" && !now && !then) || (name === "other" && !changes && !missing);
      const some = names.length > 4 ? [...names.slice(0, 3), `${names.length - 3} more`] : names;
      const lost = !missing ? "" : ` ${missing} ${missing === 1 ? "file isn't in this copy and stays as it is" : "files aren't in this copy and stay as they are"}.`;
      $(`saves-${name}-text`).textContent = !changes ? lost.trim() || "The same as now"
        : name === "settings" ? `${changes} ${changes === 1 ? "file differs" : "files differ"} from now.${lost}`
        : name === "other" ? `Not known to the manager: ${some.join(", ")}.${lost}`
        : `Now: ${now ? `saved ${momentOf(now)}` : "none"}. Then: ${then ? `saved ${momentOf(then)}` : "none"}.${lost}`;
    }
    check();
  };
  pick.onchange = show;
  for (const box of Object.values(parts)) box.onchange = check;
  show();
  dialog.returnValue = "no";
  dialog.onclose = () => {
    if (dialog.returnValue !== "yes") return;
    run(() => invoke("restore_saves", { id: pick.value, parts: ticked(), seen }), (missing) => !missing.length ? "Your saves are back"
      : `Your saves are back, except ${missing.length === 1 ? "one file that isn't" : `${missing.length} files that aren't`} in that copy or ${missing.length === 1 ? "is" : "are"} damaged there: ${missing.slice(0, 3).join(", ")}${missing.length > 3 ? " and more" : ""}`);
  };
  dialog.showModal();
}

// ---- Removed mods ----

// "today, 9:41 AM", "yesterday, 9:41 AM", or the date.
function whenOf(seconds) {
  const then = new Date(seconds * 1000);
  const midnight = new Date().setHours(0, 0, 0, 0);
  const days = Math.round((midnight - new Date(then).setHours(0, 0, 0, 0)) / 86400000);
  const time = then.toLocaleTimeString(undefined, { timeStyle: "short" });
  return days === 0 ? `today, ${time}` : days === 1 ? `yesterday, ${time}` : momentOf(seconds);
}

async function openRemoved() {
  closeMenus();
  let mods;
  try {
    mods = await invoke("removed_mods");
  } catch (e) {
    return say(String(e), true);
  }
  $("removed-text").textContent = mods.length ? "Nothing you remove or update is deleted. Put it back here."
    : "Nothing here yet. Mods you remove, and versions an update replaces, are kept here so you can put them back.";
  $("removed-list").hidden = !mods.length;
  $("removed-list").replaceChildren(...mods.map((mod) => {
    const { installed } = mod;
    const now = installed === null ? "Not installed now"
      : installed && installed === mod.version ? "The same version is installed now"
      : `${installed || "Another copy"} is installed now`;
    const back = button(`removed ${mod.root} ${mod.entry}`, "", () => putBackMod(mod), installed === null ? "Put back" : "Go back to this");
    back.setAttribute("aria-label", `${back.textContent}: ${[mod.name, mod.version].filter(Boolean).join(" ")}`);
    return el("li", "",
      el("span", "", el("b", "", mod.name), mod.version && ` ${mod.version}`, el("small", "", `Taken out ${whenOf(mod.at)}. ${now}.`)),
      back);
  }));
  $("removed").showModal();
}

async function putBackMod(mod) {
  $("removed").close();
  const place = { root: mod.root, entry: mod.entry };
  const name = [mod.name, mod.version].filter(Boolean).join(" ");
  let found;
  await run(async () => {
    say(`Checking ${name}…`);
    found = await invoke("look_at_removed", { place });
  });
  if (!found) return;
  const asks = unasked(found);
  if (asks.length) {
    const what = asks.map((f) => `it ${lowerFirst(canDo(f))}`).join("; ");
    if (!(await ask(`Put back ${name}? The check found that ${what}. Only put it back if you trust whoever made it.`, "Put back"))) return;
  }
  await run(() => invoke("put_back_mod", { place, accepted: { [found.id]: found.findings.map((f) => f.kind) } }),
    mod.installed === null ? `${name} is back. It is off until you turn it on.` : `You're back to ${name}. The version you had is under Removed mods in Options.`);
  const back = view.mods.find((m) => m.id === found.id);
  if (!back || $("message").classList.contains("error")) return;
  $("filter").value = "";
  choose([placeOf(back)]);
  document.querySelector("tr.chosen")?.scrollIntoView({ block: "nearest" });
}

// ---- Adding mods ----

const count = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
const occupied = () => document.body.inert || Boolean(document.querySelector("dialog[open]"));

// Looks at what was chosen first, and returns what was added. A single mod with nothing to flag goes straight in.
// `prefer` can change which of the mods found are ticked.
// `prefer` can choose among copies, and `ready` runs before anything is installed. If it gives false,
// nothing is.
// `expected` says of a running mod that the window told already that it gets replaced.
async function addMods(getPaths, prefer = () => {}, expected = () => false) {
  closeMenus();
  let found;
  await run(async () => {
    const paths = await getPaths();
    if (!paths.length) return;
    say("Looking for mods…");
    found = await invoke("scan_mods", { paths });
  });
  if (!found) return;
  const { mods, failed, other } = found;
  if (!mods.length) return say(nothingFound(failed, other), true);
  prefer(mods);
  const simple = mods.length === 1 && !failed.length && !other.length && mods[0].pick && isPlain(mods[0]);
  return install(simple ? mods : await review(found), expected);
}

// Nothing about it needs a decision.
const isPlain = (found) => !unasked(found).length && !found.changes?.pages;

async function install(picks, expected = () => false) {
  const running = view.live && !view.live_problem ? runningCopies(picks) : [];
  // The game reads some files where they are until it closes.
  // It may also go on using what was switched off under F9 or taken out meanwhile.
  const stays = view.live && !view.live_problem ? view.mods.filter((m) => !m.enabled && m.active_folder && isAmong(picks)(m)) : [];
  for (const m of running) if (await invoke("live_stays", { key: keyOf(m) }).catch(() => false)) stays.push(m);
  // The mods that need them go out of the game and in again too. Nobody can be asked about their
  // warnings once that is under way, or later, when the battle is over.
  const again = running.filter((m) => !stays.includes(m));
  if (withUsers(again).length > again.length) await waitForCheck();
  const others = withUsers(again).slice(again.length).filter((m) => unasked(checkOf(m)).length);
  if (others.length && !(await sureAbout(others, "Reload"))) {
    say(`Nothing was added, because ${named(others.map((m) => m.name))} would have to be loaded again with ${named(again.map((m) => m.name))}. You can also update once Defilade is closed.`);
    return [];
  }
  const waits = view.live_busy ? [...new Set([...running, ...stays])] : stays;
  if (waits.length) {
    const isFor = (m) => (p) => p.id.toLowerCase() === m.id.toLowerCase();
    forget(waits);
    queue.push(...waits.map((m) => ({ root: m.root, entry: m.entry, name: m.name, on: true, closed: stays.includes(m), items: itemsOf(picks.filter(isFor(m))) })));
    picks = picks.filter((p) => !waits.some((m) => isFor(m)(p)));
    draw();
    say(`The new ${waits.length === 1 ? "version" : "versions"} of ${named(waits.map((m) => m.name))} ${waits.length === 1 ? "waits" : "wait"} until Defilade is ${stays.length ? "closed" : "at its main menu or in an open lobby"}.`);
  }
  if (!picks.length) return;
  const items = itemsOf(picks);
  const before = new Set(view.mods.map(placeOf));
  const used = view.live && !view.live_problem ? runningCopies(picks) : [];
  if (used.length) return (await updateInGame(used, items, used.every(expected))) ? picks : [];
  let done = [];
  await run(() => {
    say(`Adding ${count(picks.length, "mod")}…`);
    return invoke("install_mods", { items });
  }, (names) => (done = picks) && [`Added ${names.length > 5 ? count(names.length, "mod") : names.join(", ")}`, picks.length === 1 && changesOf(picks[0])].filter(Boolean).join(". "));
  // New mods start off. Selecting them makes turning them on one click.
  const added = view.mods.filter((m) => !m.problem && !m.enabled && !before.has(placeOf(m)));
  if (picks.some((p) => p.id === "DefiladeSE") && !$("message").classList.contains("error"))
    say(`${$("message-text").textContent}. It loads your mods, so it isn't in the list with them. Its version and switches are under Options.`);
  if (!added.length) return done;
  if (view.running) {
    if (!$("message").classList.contains("error"))
      say(`${$("message-text").textContent}. To use ${added.length === 1 ? "it" : "them"} in the running game, choose ${added.length > 1 ? "Turn on" : view.live_busy ? "Load when possible" : "Load now"}.`);
    if (added.length === 1) {
      $("filter").value = "";
      picked = keyOf(added[0]);
      draw();
      return done;
    }
  } else if (!$("message").classList.contains("error"))
    say(`${$("message-text").textContent}. ${picks.length === 1 ? "It is" : added.length === 1 ? `${added[0].name} is` : "New mods are"} off until you turn ${added.length === 1 ? "it" : "them"} on.`);
  $("filter").value = "";
  choose(added.map(placeOf));
  document.querySelector("tr.chosen")?.scrollIntoView({ block: "nearest" });
  return done;
}

// The mods among these that run in the game now, which holds on to their files.
const isAmong = (picks) => (m) => picks.some((p) => p.id.toLowerCase() === m.id.toLowerCase());
const runningCopies = (picks) => view.mods.filter((m) => m.enabled && isAmong(picks)(m));

// What the backend needs to install them. One archive can hold several mods.
function itemsOf(picks) {
  const items = new Map();
  for (const { path, id, findings } of picks) {
    if (!items.has(path)) items.set(path, { path, ids: [], accepted: {} });
    items.get(path).ids.push(id);
    items.get(path).accepted[id] = findings.map((f) => f.kind);
  }
  return [...items.values()];
}

// Out of the game, replaced, and in again, with the mods that need them. Whatever goes wrong on the
// way, those that are still there come back.
async function updateInGame(used, items, sure) {
  const all = withUsers(used);
  const others = all.slice(used.length).map((m) => m.name);
  const it = used.length === 1 ? "It is" : "They are";
  const question = `${named(used.map((m) => m.name))} ${used.length === 1 ? "is" : "are"} running. Replace ${used.length === 1 ? "it with the new file" : "them with the new files"}? ${it} taken out of the game${others.length ? `, with ${named(others)},` : ""} and loaded again.`;
  if (!sure && !(await ask(question, "Replace"))) return void say("Nothing was added. Mods that are running can also be updated once Defilade is closed.");
  return replaceInGame(all, items);
}

async function replaceInGame(all, items) {
  let added = false;
  const placeIn = (r) => `${r.root}/${r.entry}`;
  const before = new Set((await invoke("removed_mods").catch(() => [])).map(placeIn));
  await outAndIn(all, async () => {
    say(`Adding ${count(items.flatMap((i) => i.ids).length, "mod")}…`);
    const names = await invoke("install_mods", { items });
    added = true;
    return `Added ${named(names)}.`;
  }, async (bad) => {
    // What these replaced a moment ago.
    const old = (await invoke("removed_mods")).filter((r) => !before.has(placeIn(r)) && bad.some((m) => m.id.toLowerCase() === r.id.toLowerCase()));
    const back = [], failed = [];
    for (const { root, entry, name } of old) {
      try {
        await invoke("undo_update", { place: { root, entry } });
        back.push(name);
      } catch (e) {
        failed.push(String(e));
      }
    }
    const of = items.flatMap((i) => i.ids).length;
    if (back.length === of) added = false;
    return { back, failed, of };
  });
  return added;
}

// Ids of mods that the running game didn't let go.
const held = new Set();

// `undo` puts back the earlier versions of mods that the game couldn't load. Not if it can't load
// anything now, because then the new version isn't to blame.
const outAndIn = (all, between, undo) => run(async () => {
  forget(all);
  const out = await takeOutEach(all);
  const said = [];
  let wrong = out.failed > 0;
  for (const m of all) wrong && !out.done.includes(m) ? held.add(m.id) : held.delete(m.id);
  if (wrong) said.push(out.text);
  else {
    try {
      said.push(await between?.());
    } catch (e) {
      wrong = true;
      said.push(String(e));
    }
  }
  await refresh();
  const back = view.mods.filter((m) => !m.enabled && !m.problem && out.done.some((o) => o.id.toLowerCase() === m.id.toLowerCase()));
  const again = await loadEach(back);
  if (undo && !wrong && again.failed && !again.stuck) {
    const isBad = (m) => back.some((b) => b.id === m.id && !again.done.includes(b));
    const undone = await undo(back.filter(isBad));
    if (undone.back.length === undone.of) said.length = 0; // Nothing was added after all.
    said.push(again.text, ...undone.failed);
    if (undone.back.length) {
      await refresh();
      // With those that only failed because they need one of them.
      const old = view.mods.filter((m) => !m.enabled && !m.problem && isBad(m));
      for (const m of old) refused.delete(asTried(m));
      const last = await loadEach(old);
      const one = undone.back.length === 1;
      const others = last.done.map((m) => m.name).filter((n) => !undone.back.includes(n));
      if (last.failed) said.push(`${named(undone.back)} ${one ? "is" : "are"} back in the version you had before.`, last.text);
      else said.push(`${named(undone.back)} ${one ? "is" : "are"} on again in the version you had before.`, others.length ? `${named(others)} ${others.length === 1 ? "is" : "are"} on again, too.` : "");
      said.push(`The new ${one ? "one is" : "ones are"} under Put back a mod in Options.`);
    }
    throw said.filter(Boolean).join(" ");
  }
  const same = wrong && back.length > 0 && !again.failed; // The old ones, because nothing took their place.
  const text = [...said, same ? `${named(back.map((m) => m.name))} ${back.length === 1 ? "is" : "are"} on again as before.` : again.text].filter(Boolean).join(" ");
  if (wrong || again.failed) throw text;
  return text;
}, (text) => text);

// Mods that are on and couldn't start in the running game, such as because another one was off.
const whyFailed = (mod) => (view.live && mod.enabled ? view.failed[mod.id] : undefined);

async function startAgain(mod) {
  const all = [mod];
  for (const m of all) all.push(...view.mods.filter((o) => m.needs.includes(o.id) && whyFailed(o) && !all.includes(o)));
  // One that somebody put there by hand was never asked about.
  await waitForCheck();
  if (await sureAbout(all, "Load")) return outAndIn(all);
}

// Into the running game, and with it those that couldn't start without it.
async function bringNeeded(mod) {
  await changeInGame([mod], true);
  const now = view.mods.find((m) => placeOf(m) === placeOf(mod));
  const waiting = view.mods.find((m) => m.needs.includes(mod.id) && whyFailed(m));
  if (now?.enabled && !whyFailed(now) && waiting) await startAgain(waiting);
}

const agoOf = (seconds) => {
  const minutes = Math.max(0, Math.floor((Date.now() / 1000 - seconds) / 60));
  return minutes < 1 ? "just now" : minutes < 60 ? `${minutes} min ago`
    : minutes < 24 * 60 ? `${Math.floor(minutes / 60)} h ago` : count(Math.floor(minutes / 1440), "day") + " ago";
};

// Mods waiting in the downloads folder. Only looked for while the menu is open.
let searches = 0;
async function drawDownloads() {
  const mine = ++searches;
  $("downloads").hidden = !view.game || (view.running && !view.adding);
  if ($("downloads").hidden) return;
  $("downloads-title").textContent = "Looking for new mods in your Downloads folder…";
  $("download-list").replaceChildren();
  $("downloads-add").hidden = true;
  // Nobody asked for this, so a folder that can't be read is no reason for a message.
  const found = await invoke("new_downloads").catch(() => []);
  if (mine !== searches || $("adding").hidden) return;
  $("downloads").hidden = !found.length;
  $("downloads-title").textContent = "New in your Downloads folder";
  const ticks = new Map();
  const chosen = () => found.filter((mod) => ticks.get(mod).checked);
  const update = () => {
    const n = chosen().length;
    $("downloads-add").textContent = n ? `Add ${count(n, "mod")}` : "Add";
    $("downloads-add").disabled = !n;
  };
  $("download-list").replaceChildren(...found.map((mod) => {
    const box = el("input");
    box.type = "checkbox";
    // As in the list of what was found: the person ticks what needs a closer look.
    box.checked = isPlain(mod);
    box.onchange = update;
    ticks.set(mod, box);
    const what = mod.state === "new" ? "New" : mod.state === "newer" ? "Update" : "Another file";
    const li = el("li", "", el("label", "", box,
      el("span", "", `${mod.name} ${mod.version}`.trim(), !isPlain(mod) && el("small", "warn", icon("warn"), "Needs a closer look")),
      el("small", "", `${what}, ${agoOf(mod.saved)}`)));
    li.title = mod.path;
    return li;
  }));
  update();
  $("downloads-add").hidden = false;
  $("downloads-add").onclick = async () => {
    const picks = chosen();
    closeMenus();
    await install(picks.every(isPlain) ? picks : await review({ mods: picks, failed: [], other: [] }));
  };
}

function nothingFound(failed, other) {
  if (failed.length) return failed.map((f) => `${f.file}: ${f.problem}`).join("\n");
  return other.length ? `No mods found. Mods are .zip, .7z or .rar files, or folders with a mod.json. Found ${someOf(other)}.` : "No mods found there.";
}

const someOf = (names) => (names.length > 12 ? `${names.slice(0, 12).join(", ")} and ${names.length - 12} more` : names.join(", "));

function stateOf(mod) {
  const yours = mod.installed ? `your ${mod.installed}` : "your copy";
  switch (mod.state) {
    case "new": return "New";
    case "newer": return `Updates ${yours}`;
    case "older": return `Older than ${yours}`;
    case "same": return "Already installed";
    case "adds_page": return "Already installed, but adding it again finds its Nexus Mods page";
    default: return mod.installed === mod.version ? "Same version as yours, but a different file" : `Replaces ${yours}`;
  }
}

// What an update does to the installed copy. Empty for a new mod.
function changesOf({ changes }) {
  if (!changes) return "";
  const { changed, added, gone } = changes;
  const parts = [changed && `${count(changed, "file")} changed`, added && `${added} new`, gone && `${gone} gone`].filter(Boolean);
  if (!changed && parts.length) parts[0] = parts[0].replace(" ", (added || gone) === 1 ? " file " : " files ");
  return parts.length ? `Since your copy: ${parts.join(", ")}` : "The same files as your copy, apart from pictures, sounds, settings and notes";
}

// Shows what was found and resolves to the mods to install.
function review({ mods, failed, other }) {
  const boxes = new Map();
  const copies = (mod) => mods.filter((m) => m.id.toLowerCase() === mod.id.toLowerCase());
  const chosen = () => mods.filter((m) => boxes.get(m).checked);
  const update = () => {
    const n = chosen().length;
    $("review-yes").textContent = n ? `Add ${count(n, "mod")}` : "Add";
    $("review-yes").disabled = !n;
    $("review-note").hidden = !chosen().some((m) => m.installed !== null && m.id !== "DefiladeSE");
  };
  $("review-mods").replaceChildren(...mods.map((mod) => {
    const box = el("input");
    box.type = "checkbox";
    // Left for the person to tick, so that it is a choice.
    const found = unasked(mod);
    const pages = mod.changes?.pages;
    box.checked = mod.pick && !found.length && !pages;
    box.onchange = () => {
      // Only one copy of a mod can be installed.
      if (box.checked) for (const m of copies(mod)) boxes.get(m).checked = m === mod;
      update();
    };
    boxes.set(mod, box);
    const first = copies(mod)[0] === mod;
    const repeat = mod.repeated && el("span", "warn", icon("warn"), first ? `Found ${copies(mod).length} times, this looks newest` : "Duplicate");
    const known = mod.state !== "new" && el("span", mod.state === "newer" ? "new" : "muted", stateOf(mod));
    const li = el("li", mod.repeated && !first ? "copy" : "",
      el("label", "", box,
        el("span", "what", el("b", "", mod.name, mod.version && el("span", "muted", ` ${mod.version}`)), el("small", "", mod.file),
          mod.changes && el("small", "", changesOf(mod)),
          pages && el("small", "warn", icon("warn"), el("span", "", `Your copy is from Nexus Mods page ${pages[0]}, and this one is from page ${pages[1]}. Check that it is the mod you want.`)),
          ...found.map((f) => {
            const fresh = (mod.changes?.new_details ?? []).filter(([kind]) => kind === f.kind).map(([, what]) => what);
            const isNew = fresh.length || mod.changes?.new_kinds.includes(f.kind);
            return el("small", "warn", icon("warn"), el("span", "", `${isNew ? "New in this version: " : ""}${canDo(f, fresh)} (${f.places.join("; ")})`, advice(f) && el("small", "", advice(f))));
          })),
        el("span", "flags", repeat, known, !repeat && !known && el("span", "muted", "New"))));
    li.title = mod.path;
    return li;
  }));
  const ids = new Set(mods.map((m) => m.id.toLowerCase()));
  const twice = new Set(mods.filter((m) => m.repeated).map((m) => m.id.toLowerCase())).size;
  const have = new Set(mods.filter((m) => ["same", "adds_page"].includes(m.state)).map((m) => m.id.toLowerCase())).size;
  const risky = new Set(mods.filter((m) => unasked(m).length).map((m) => m.id.toLowerCase())).size;
  $("review-title").textContent = `Found ${count(ids.size, "mod")}`;
  $("review-text").textContent = [
    risky && `${ids.size === 1 ? "It needs" : `${risky} ${risky === 1 ? "needs" : "need"}`} a closer look. Mods aren't limited to the game, so only tick what you trust.`,
    twice && `${twice} ${twice === 1 ? "is" : "are"} in there more than once.`,
    have && `${have} ${have === 1 ? "is" : "are"} already installed.`,
    failed.length && `${count(failed.length, "file")} can't be added, listed at the end.`,
  ].filter(Boolean).join(" ");
  $("review-text").hidden = !$("review-text").textContent;
  $("review-rest").replaceChildren(...[
    failed.length && el("h3", "", "Can't be added"),
    failed.length && el("ul", "", ...failed.map((f) => el("li", "", el("b", "", f.file), ` ${f.problem}`))),
    other.length && el("h3", "", "Not mods, so left out"),
    other.length && el("p", "muted", someOf(other)),
  ].filter(Boolean));
  update();
  const dialog = $("review");
  dialog.returnValue = "no";
  dialog.showModal();
  $("review-body").scrollTop = 0;
  return new Promise((done) => (dialog.onclose = () => done(dialog.returnValue === "yes" ? chosen() : [])));
}

// Enter on a box would press the form's first button, which is Cancel. What needs a closer look isn't
// ticked, so this never says yes to that.
$("review").addEventListener("keydown", (e) => {
  if (e.key !== "Enter" || e.target.type !== "checkbox") return;
  e.preventDefault();
  if (!e.repeat) $("review-yes").click();
});

function onDrag({ payload }) {
  const { type, paths } = payload;
  if (type === "over") return;
  // Nothing in `paths` means it isn't a file, such as text dragged from a browser.
  // The window with mods to download takes them too.
  const waiting = $("missing").open && document.querySelectorAll("dialog[open]").length === 1 && !document.body.inert;
  const allowed = (waiting || !occupied()) && paths?.length;
  $("drop").hidden = type !== "enter" || !allowed;
  $("drop-text").textContent = !view.adding ? "Close Defilade to add mods" : "Drop to add mods";
  if (type === "drop" && allowed) (waiting ? addToMissing : addMods)(async () => paths);
}

$("add-files").onclick = () => addMods(() => invoke("choose_mods", { folder: false }));
$("add-folder").onclick = () => addMods(() => invoke("choose_mods", { folder: true }));
window.__TAURI__.webview.getCurrentWebview().onDragDropEvent(onDrag);

// ---- Mod list ----

const matches = (text) => text.toLowerCase().includes($("filter").value.trim().toLowerCase());
const inList = (mod) => matches(`${mod.name} ${authorOf(mod)}`) || hasTag(mod, $("filter").value);
// Only what is in view counts, so nothing the filter hides is changed by surprise.
const listedMods = () => loadable().filter(inList);
const chosenMods = () => listedMods().filter((m) => chosen.has(placeOf(m)));

function choose(places) {
  chosen.clear();
  for (const place of places) chosen.add(place);
  if (chosen.size) picked = null;
  draw();
}

// Ctrl adds or takes out one mod, and Shift takes everything from the last one to here.
function chooseWith(e, mod) {
  if (mod.problem) return;
  const place = placeOf(mod);
  const places = listedMods().map(placeOf);
  // An opened mod looks selected, so it counts as the first one.
  const open = pickedMod();
  const now = new Set(open && !open.problem ? [placeOf(open)] : chosen);
  if (e.shiftKey) {
    const from = places.includes(anchor) ? places.indexOf(anchor) : places.indexOf(place);
    const to = places.indexOf(place);
    if (!e.ctrlKey && !e.metaKey) now.clear();
    for (const p of places.slice(Math.min(from, to), Math.max(from, to) + 1)) now.add(p);
    anchor = places[from];
  } else {
    if (!now.delete(place)) now.add(place);
    anchor = place;
  }
  picked = null;
  choose(now);
  focusName(mod);
}

const focusName = (mod) => document.querySelector(`[data-focus="${CSS.escape(`name ${placeOf(mod)}`)}"]`)?.focus();

function drawChosen() {
  const all = listedMods();
  const mods = chosenMods();
  const on = all.filter((m) => m.enabled).length;
  if (!view.running) refused.clear();
  const more = allToTurnOn(all).length;
  const box = $("all-on");
  box.checked = on > 0 && !more;
  box.indeterminate = on > 0 && more > 0;
  box.disabled = (view.running && !view.live) || !all.length;
  const label = `${more ? "Turn on" : "Turn off"} ${$("filter").value.trim() ? "every mod listed" : "all mods"}`;
  box.setAttribute("aria-label", label);
  box.parentElement.title = label;
  $("chosen").hidden = !mods.length;
  $("chosen-count").textContent = mods.length ? `${count(mods.length, "mod")} selected` : "";
  $("chosen-on").disabled = (view.running && !view.live) || !canTurnOn(mods).length;
  $("chosen-off").disabled = (view.running && !view.live) || !mods.some((m) => m.enabled);
}

function status(mod) {
  if (mod.problem) return el("span", "warn", icon("warn"), mod.may_load ? "Can't be read" : "Won't load");
  const next = view.running && queued(mod);
  if (next) return next.items ? `${mod.enabled ? "On" : "Off"}, update waits` : next.on ? "Off, waits" : "On, leaves soon";
  if (!mod.enabled) return "Off";
  if (whyFailed(mod)) return el("span", "warn", icon("warn"), "Didn't start");
  if (mod.missing.length) return el("span", "warn", icon("warn"), isOpen() ? "Missing" : "Missing a mod");
  const down = takenDown(mod);
  if (down) return el("span", "warn", icon("warn"), isOpen() ? "Check this" : down.flag);
  if (unasked(checkOf(mod)).length) return el("span", "warn", icon("warn"), "Check this");
  if (hasClash(mod)) return el("span", "warn", icon("warn"), "Clash");
  if (mod.enabled && otherVersion(mod)) return el("span", "new", icon("info"), "Other version");
  if (onNexus(mod)?.update) return el("span", "new", icon("up"), isOpen() ? "Update" : "Update available");
  return view.extender === "installed" ? "Ready" : "Needs DefiladeSE";
}

function cell(tag, className, ...children) {
  const node = el(tag, className, ...children);
  if (tag === "th") node.scope = "row";
  return node;
}

function row(mod) {
  const tr = el("tr");
  const open = pickedMod() === mod;
  tr.classList.toggle("off", !mod.enabled);
  tr.classList.toggle("picked", open);
  const selected = !mod.problem && chosen.has(placeOf(mod));
  tr.classList.toggle("chosen", selected);
  const place = loadable().indexOf(mod);
  const id = `${mod.root}/${mod.entry}`;

  const toggle = el("input");
  toggle.type = "checkbox";
  toggle.checked = mod.enabled;
  toggle.disabled = Boolean(mod.problem) || (view.running && !view.live);
  toggle.indeterminate = view.running && Boolean(queued(mod));
  toggle.dataset.focus = `on ${id}`;
  toggle.setAttribute("aria-label", view.running ? `${mod.name} in the running game` : `Turn on ${mod.name}`);
  toggle.onchange = () => {
    if (!view.running) return setEnabled(mod, !mod.enabled);
    if (!queued(mod)) return changeInGame([mod], !mod.enabled);
    takeBack([mod]);
    keepFocus(draw);
  };

  const grip = el("span", "grip", icon("grip"));
  if (!mod.problem) {
    grip.title = "Drag to change the load order";
    grip.onpointerdown = (e) => drag(e, mod, tr);
  }
  tr.classList.toggle("fixed", Boolean(mod.problem || view.running || $("filter").value));

  const name = button(`name ${id}`, "name", null, mod.name);
  name.setAttribute("aria-expanded", open);
  name.title = mod.name;
  if (selected) name.setAttribute("aria-description", "Selected");
  name.onkeydown = (e) => {
    if (![" ", "Enter"].includes(e.key) || !(e.shiftKey || e.ctrlKey || e.metaKey)) return;
    e.preventDefault();
    chooseWith(e, mod);
  };
  const order = cell("td", "c-order", el("span", "", grip, place < 0 ? "–" : String(place + 1)));
  if ($("filter").value && !mod.problem && !view.running) order.title = "Clear the filter to drag mods";
  tr.append(
    cell("td", "c-on", el("label", "", toggle)),
    order,
    cell("th", "c-name", el("div", "", name, tagButtons(mod))),
    cell("td", "c-version", versionOf(mod) || "Unknown"),
    cell("td", "c-author", authorOf(mod) || "Unknown"),
    cell("td", "c-status", status(mod)),
  );
  // Clicking the name button lands here too.
  tr.onclick = (e) => {
    if (e.target.closest(".grip")) return;
    if (e.shiftKey || e.ctrlKey || e.metaKey) {
      e.preventDefault(); // Keeps the box in this row as it was.
      return chooseWith(e, mod);
    }
    if (e.target.closest("label")) return;
    anchor = placeOf(mod);
    chosen.clear();
    picked = open ? null : keyOf(mod);
    draw();
    focusName(mod);
  };
  return tr;
}

function goneRow(mod) {
  const open = pickedGone() === mod;
  const tr = el("tr", open ? "ghost picked" : "ghost");
  const name = button(`name gone ${mod.id}`, "name", null, mod.name);
  name.setAttribute("aria-expanded", open);
  name.title = mod.name;
  tr.append(
    cell("td", "c-on"),
    cell("td", "c-order", "–"),
    cell("th", "", name),
    cell("td", "c-version", mod.version || "Unknown"),
    cell("td", "c-author", "Not installed"),
    cell("td", "c-status", isOpen() ? "Required" : "Required download"),
  );
  tr.onclick = () => {
    picked = open ? null : { gone: mod.id };
    draw();
    document.querySelector(`[data-focus="${CSS.escape(`name gone ${mod.id}`)}"]`)?.focus();
  };
  return tr;
}

function drag(start, mod, tr) {
  if (start.button !== 0 || tr.classList.contains("fixed")) return;
  start.preventDefault();
  const grip = start.currentTarget;
  const rows = [...$("mods").rows].filter((r) => !r.classList.contains("ghost")).slice(0, loadable().length);
  const from = rows.indexOf(tr);
  let to = from;
  const clear = () => rows.forEach((r) => r.classList.remove("before", "after"));
  const finish = (save) => {
    grip.onpointermove = grip.onpointerup = grip.onpointercancel = null;
    window.removeEventListener("keydown", cancel, true);
    document.body.classList.remove("dragging");
    tr.classList.remove("dragged");
    clear();
    if (save) move(mod, to);
    if (!save || to === from) drawTable();
  };
  const cancel = (e) => {
    if (e.key !== "Escape") return;
    e.stopPropagation();
    finish(false);
  };
  grip.setPointerCapture(start.pointerId);
  document.body.classList.add("dragging");
  tr.classList.add("dragged");
  window.addEventListener("keydown", cancel, true);
  grip.onpointermove = (e) => {
    const area = $("scroll").getBoundingClientRect();
    if (e.clientY < area.top + 50) $("scroll").scrollTop -= 12;
    if (e.clientY > area.bottom - 25) $("scroll").scrollTop += 12;
    const over = rows.findIndex((r) => e.clientY < r.getBoundingClientRect().bottom);
    to = over < 0 ? rows.length - 1 : over;
    clear();
    if (to !== from) rows[to].classList.add(to < from ? "before" : "after");
  };
  grip.onpointerup = () => finish(true);
  grip.onpointercancel = () => finish(false);
}

function drawTable() {
  const rows = [];
  // Each missing mod goes where it will load.
  const addGone = (after) => gone().filter((g) => g.after === after).filter((g) => matches(g.name)).forEach((g) => rows.push(goneRow(g)));
  addGone(null);
  const seen = new Set();
  for (const m of view.mods) {
    if (inList(m)) rows.push(row(m));
    if (!m.problem && !seen.has(m.id)) addGone(m.id);
    seen.add(m.id);
  }
  const scroll = $("scroll").scrollTop;
  $("mods").replaceChildren(...rows);
  $("scroll").scrollTop = scroll;
  $("table").classList.toggle("narrow", isOpen());
  $("table").hidden = rows.length === 0;
  keepTip();
  drawChosen();
  $("start").hidden = !isStart();
  $("empty").hidden = rows.length > 0 || isStart();
  if (isStart()) drawStart();
}

// Until the first mod is in.
const isStart = () => !view.mods.length && !gone().length;

function drawStart() {
  const { game, game_was, extender } = view;
  const steps = [
    game ? ["Defilade found", game.dir]
      : game_was ? ["Find Defilade again", `It was in ${game_was}, but isn't there now. If that is on another drive, connect it and press Refresh. If you moved Defilade, choose its new folder.`, "Choose folder", chooseGame]
      : ["Find Defilade", "Choose the folder it is installed in. To see where that is, right-click Defilade in Steam, then choose Manage and Browse local files.", "Choose folder", chooseGame],
    extender === "installed" ? ["DefiladeSE is installed", "It loads your mods."]
      : ["Get DefiladeSE", "It loads your mods. On its page, choose Manual download. Then drop the file here, or choose Add mods.", "Open its page", getExtender],
    ["Add your first mod", "Download it the same way, then drop it here or choose Add mods.", "Find mods", () => openPage("mods")],
    ["Play", "Turn on the mods you want and press Play. From Steam, the game starts without mods."],
  ];
  const done = [Boolean(game), extender === "installed", false, false];
  const now = done.indexOf(false);
  $("start-steps").replaceChildren(...steps.map(([title, text, label, action], i) => {
    const step = el("li", done[i] ? "done" : i === now ? "now" : "",
      el("span", "number", done[i] ? icon("tick") : String(i + 1)),
      el("div", "", el("b", "", title), el("small", "", text)),
      action && button(`start ${i}`, i === now ? "primary" : "", action, label));
    if (i === now) step.setAttribute("aria-current", "step");
    return step;
  }));
}

// ---- Details panel ----

function drawGone(mod) {
  picked = { gone: mod.id };
  const all = gone();
  const at = all.indexOf(mod);
  const now = JSON.stringify([mod, view.running, at, all.length]);
  if (now === shown) return;
  shown = now;
  delete $("details").dataset.mod;
  const close = iconButton("close", "close", "Close details", () => { picked = null; draw(); });
  const link = mod.mod_id != null;
  $("details").replaceChildren(
    el("div", "body",
      el("div", "head", el("div", "", el("h2", "", mod.name), el("p", "", mod.version ? `Version ${mod.version}` : "Unknown version")), close),
      el("div", "alert", icon("get"), el("span", "", "Required download. This preset uses this mod, but it isn't installed.")),
      el("section", "", el("h3", "", "Nexus Mods"),
        el("div", "order", el("span", "", link ? `Mod ${mod.mod_id}` : "Page unknown"),
          button("page", "link", () => openGone(mod), link ? "Open mod page" : "Search Nexus Mods"))),
      el("p", "muted", "Download it there, then choose Add mods and pick the file. It takes this place in the load order."),
      all.length > 1 && el("div", "order", el("span", "", `Number ${at + 1} of ${all.length} to download`),
        button("next gone", "", () => {
          showGone(all[(at + 1) % all.length]);
          document.querySelector('[data-focus="next gone"]')?.focus();
        }, icon("later"), "Next"))),
    el("div", "foot", button("forget", "", () => {
      picked = null;
      run(() => invoke("preset_forget", { id: mod.id }), `${mod.name} is no longer in this preset`);
    }, icon("bin"), "Take out of preset")));
}

function showGone(mod) {
  picked = { gone: mod.id };
  $("filter").value = "";
  draw();
  document.querySelector("tr.picked")?.scrollIntoView({ block: "nearest" });
}

const openGone = (mod) => mod.mod_id != null ? run(() => invoke("open_gone_page", { id: mod.id })) : findOnNexus(mod.name);
const findOnNexus = (name) => run(() => invoke("find_on_nexus", { name }));

function drawDetails() {
  const missing = pickedGone();
  if (missing) {
    $("details").hidden = false;
    return drawGone(missing);
  }
  const mod = pickedMod();
  $("details").hidden = !mod;
  if (!mod) {
    picked = null;
    shown = "";
    return;
  }
  picked = keyOf(mod);
  const mods = loadable();
  const place = mods.indexOf(mod);
  const now = JSON.stringify([mod, view.developer, onNexus(mod), view.kept, checkOf(mod), nexus.state, otherVersion(mod), place, mods.length, view.running, view.live, view.live_problem, view.live_busy, view.partly.includes(mod.id), whyFailed(mod), queued(mod), view.adding, clashesOf(mod), tagsOf(mod), mod.missing.map((id) => [nameOf(id), view.mods.some((m) => m.id === id)])]);
  if (now === shown) {
    // The values may have changed in the game's F9 menu.
    const box = $("details").querySelector(".settings");
    if (box) drawSettings(mod, box);
    return;
  }
  shown = now;
  const scroll = $("details").querySelector(".body")?.scrollTop ?? 0;
  const same = $("details").dataset.mod === `${mod.root}/${mod.entry}`;
  $("details").dataset.mod = `${mod.root}/${mod.entry}`;

  const by = `${versionOf(mod) ? `Version ${versionOf(mod)}` : "Unknown version"} by ${authorOf(mod) || "an unknown author"}`;
  const head = el("div", "head",
    el("div", "", el("h2", "", mod.name), !mod.problem && el("p", "", by)),
    iconButton("close", "close", "Close details", () => { picked = null; draw(); }));
  const body = el("div", "body", head);

  if (mod.problem) body.append(el("div", "alert", icon("warn"), el("span", "", mod.problem)));
  if (mod.description) {
    const about = el("p", "about", mod.description);
    body.append(about);
    if (mod.description.length > 260) {
      about.classList.add("long");
      const more = button("more", "link more", () => {
        more.textContent = about.classList.toggle("long") ? "Show more" : "Show less";
      }, "Show more");
      body.append(more);
    }
  }
  const live = view.live && !mod.problem && liveRow(mod);
  if (live) body.append(el("div", `alert${whyFailed(mod) ? "" : " info"}`, icon(whyFailed(mod) ? "warn" : "info"), el("span", "", live[0]), live[1]));
  if (view.live && mod.enabled && view.partly.includes(mod.id))
    body.append(el("div", "alert info", icon("info"), el("span", "", "A part of this mod only starts the next time Defilade does.")));
  const wants = mod.enabled && otherVersion(mod);
  if (wants) body.append(el("div", "alert info", icon("info"), el("span", "", `The list this preset came from has version ${wants}. You have ${mod.version}.`)));
  for (const id of mod.enabled ? mod.missing : []) {
    const { text, action } = need(id, "Needs");
    body.append(el("div", "alert", icon("warn"), el("span", "", text), action));
  }

  for (const clash of clashesOf(mod)) {
    const others = named([...new Set(clash.parts.filter((p) => !sameKey(p.key, keyOf(mod))).map((p) => p.name))]);
    body.append(el("div", "alert", icon("warn"), el("span", "", `Clashes with ${others}: ${clashTitle(clash)}.`),
      button(`clash ${clash.what[0]}`, "link", () => toggleClashes(true, clash), "Show it")));
  }

  // A mod the person is still making has no page yet.
  const unpublished = !mod.source && view.developer?.mods.includes(mod.id);
  if (!mod.problem && !unpublished) body.append(el("section", "", el("h3", "", "Nexus Mods"), nexusRow(mod)));

  body.append(tagSection(mod), checkSection(mod));

  if (place >= 0) {
    const earlier = button("earlier", "", () => move(mod, place - 1), icon("up"), "Earlier");
    const later = button("later", "", () => move(mod, place + 1), icon("later"), "Later");
    onlyWhenClosed(earlier, view.running, place === 0);
    onlyWhenClosed(later, view.running, place === mods.length - 1);
    body.append(el("section", "", el("h3", "", "Load order"),
      el("div", "order", placeField(mod, place, mods.length), earlier, later),
      el("p", "note", "1 loads first. If two mods change the same thing, the later one usually counts. If they use the same key, the earlier one gets it.")));
    const settings = el("section", "", el("h3", "", "Settings"));
    // Keep the old list while the new one loads, so nothing jumps.
    const old = same && $("details").querySelector(".settings");
    settings.append(old || el("div", "settings"));
    body.append(settings);
    drawSettings(mod, settings.lastChild);
  }

  const remove = button("remove", "", () => removeMod(mod), icon("bin"), "Remove");
  onlyWhenClosed(remove);
  const dev = developerSection(mod);
  if (dev) body.append(dev);
  const foot = el("div", "foot",
    button("open", "", () => run(() => invoke("open_mod", { key: keyOf(mod) })), icon("folder"), "Open folder"), remove);
  $("details").replaceChildren(body, foot);
  if (same) body.scrollTop = scroll;
}

// Moves a mod far without dragging it past every other one.
function placeField(mod, place, total) {
  const input = el("input", "place");
  input.type = "number";
  input.min = 1;
  input.max = total;
  input.defaultValue = place + 1;
  onlyWhenClosed(input);
  input.dataset.focus = "place";
  input.setAttribute("aria-label", "Place in the load order");
  input.onchange = () => {
    const to = Math.round(input.valueAsNumber);
    // Redrawn with the new number if the move works.
    input.value = input.defaultValue;
    if (!Number.isNaN(to)) move(mod, Math.min(Math.max(to, 1), total) - 1);
  };
  return el("span", "", "Number ", input, ` of ${total}`);
}

function checkSection(mod) {
  const section = el("section", "", el("h3", "", "What it can do"));
  const found = checkOf(mod);
  if (!found) section.append(el("p", "muted", "Checking its files…"));
  else if (!found.findings.length) section.append(el("p", "", "Nothing found that reaches beyond the game."));
  else section.append(el("ul", "can", ...found.findings.map((f) =>
    el("li", f.asks && !found.trusted ? "warn" : "", icon(f.asks ? "warn" : "info"), el("span", "", canDo(f), el("small", "", f.places.join("; ")), advice(f) && el("small", "", advice(f)))))));
  if (unasked(found).length) {
    const kinds = kindsOf(mod);
    const accept = button("trust", "", () => run(() => trust(mod, kinds)), icon("tick"), "I trust this mod");
    accept.disabled = !view.adding;
    section.append(accept);
  }
  section.append(el("p", "note", "This check can miss things. Only use mods from people you trust."));
  return section;
}

// Something typed but not saved yet.
const unsaved = (input) => Boolean(input?.matches(".setting input:not([type=checkbox]), .place")) && input.value !== input.defaultValue;

function nexusRow(mod) {
  const known = onNexus(mod);
  if (!known && mod.source && nexus.state === "none") {
    return el("div", "order", el("span", "", "See the page for newer versions."), button("page", "link", () => openModPage(mod), "Open mod page"));
  }
  if (!known) {
    const text = !mod.source ? "Page unknown, so updates can't be checked. To fix it, add the mod again from the file you got from Nexus Mods, without renaming it."
      : nexus.state === "checking" ? "Checking for updates…"
      : nexus.state === "failed" ? "Couldn't check for updates."
      : "Couldn't find this file on Nexus Mods, so updates can't be checked.";
    return el("p", "muted", text);
  }
  const { update } = known;
  const trouble = TROUBLE[known.trouble];
  if (trouble) {
    const row = el("div", takenDown(mod) ? "alert" : "alert info", icon(takenDown(mod) ? "warn" : "info"),
      el("span", "", `${trouble.said} this mod. ${trouble.more}`));
    if (takenDown(mod)) row.append(button("keep", "link", () => run(() => invoke("keep_mod", { key: keyOf(mod), trouble: known.trouble })), "Hide warning"));
    // Only a flagged file still has a page to look at.
    if (known.trouble !== "quarantined") return row;
    return el("div", "", row, el("div", update ? "order new" : "order", el("span", "", update ? `Update available, from ${dateOf(update.published)}` : "No newer file yet"),
      button("page", "link", () => (update ? getUpdate(mod) : openModPage(mod)), update ? "Get update" : "Open mod page")));
  }
  // The file's number on Nexus often differs from the version the mod gives itself.
  const text = update ? `Update available, from ${dateOf(update.published)}` : "Up to date";
  return el("div", update ? "order new" : "order", el("span", "", text),
    button("page", "link", () => (update ? getUpdate(mod) : openModPage(mod)), update ? "Get update" : "Open mod page"));
}

const openModPage = (mod) => run(() => invoke("open_mod_page", { key: keyOf(mod), files: false }));
// The rest happens in the browser, so this stays here for when the person comes back.
const thenAdd = (what) => `On the page that opened, choose Manual download for ${what}. Then add the file here, without unpacking it.`;
const getUpdate = (mod) => run(() => invoke("open_mod_page", { key: keyOf(mod), files: true }), thenAdd(`the newest file of ${mod.name}`));
const getExtender = () => run(() => invoke("open_page", { page: "extender" }), thenAdd(view.game.build === "mac" ? "the Mac version" : "the main file"));

// The name of the preset in use, if it has settings of its own.
const ownSettings = () => view.presets?.list.find((p) => p.current && p.own_settings)?.name;
// A changed setting is then a change to the preset, which Save offers to keep.
const settingsChanged = () => { if (ownSettings()) refreshQuietly(); };

async function drawSettings(mod, box) {
  let list;
  try {
    list = await invoke("mod_settings", { key: keyOf(mod) });
  } catch (e) {
    box.replaceChildren(el("p", "muted", String(e)));
    return;
  }
  if (!box.isConnected || unsaved(document.activeElement)) return;
  const focus = box.contains(document.activeElement) && document.activeElement.dataset.focus;
  const note = view.live ? "Changes go straight to the running game. Some only count from the next battle or start." : view.running ? "Close Defilade to change these." : `The same settings as the F9 menu in the game.${ownSettings() ? ` ${ownSettings()} keeps its own.` : ""}`;
  box.replaceChildren(...list.map((s) => settingRow(mod, s, box)),
    list.length ? el("p", "note", note) : el("p", "muted", "No settings found for this mod. Some only show up here after you change them in the F9 menu."));
  // The tab only has the mods that are on.
  if (mod.enabled && (mod.page || list.length))
    box.append(button("to page", "link after", () => showPageOf(mod), mod.page ? "Open this mod's page" : "Show in Mod pages"));
  if (focus) box.querySelector(`[data-focus="${CSS.escape(focus)}"]`)?.focus();
}

// `changed` is told the new value instead of leaving the row as it is.
function settingRow(mod, setting, box, changed = null) {
  // It stands in our window, but it is the mod that asks.
  const beware = setting.asks_password && el("small", "warn", "This field is from the mod. Neither Defilade nor this app ever needs the password of an account, so don't type one here.");
  const row = el("label", "setting", el("span", "", setting.label, setting.description && el("small", "", setting.description), beware));
  if (setting.kind === "action") {
    row.append(el("small", "", "A button in the F9 menu"));
    return row;
  }
  if (setting.kind === "in_game") {
    row.append(el("small", "", "Change in the game"));
    return row;
  }
  const input = el(setting.kind === "choice" ? "select" : "input");
  const number = setting.kind === "int" || setting.kind === "float";
  if (setting.kind === "bool") {
    input.type = "checkbox";
    input.checked = setting.value;
  } else if (setting.kind === "choice") {
    input.append(...setting.options.map((o) => new Option(plain(o), o)));
    input.value = setting.value ?? "";
  } else {
    input.type = number ? "number" : "text";
    if (number) {
      input.min = setting.min ?? "";
      input.max = setting.max ?? "";
      input.step = setting.step ?? (setting.kind === "int" ? 1 : "any");
    }
    input.defaultValue = setting.value ?? "";
  }
  input.disabled = view.running && !view.live;
  input.dataset.focus = `setting ${setting.key}`;
  input.onchange = async () => {
    let value = setting.kind === "bool" ? input.checked : number ? input.valueAsNumber : input.value;
    if (setting.kind === "int") value = Math.round(value);
    // An empty number field means the person cleared it, so show the saved value again.
    if (Number.isNaN(value)) {
      input.value = input.defaultValue;
      return;
    }
    try {
      await invoke("change_setting", { key: keyOf(mod), setting: setting.key, value });
      say("");
      // Not redrawn, so it can't interrupt typing in the next setting.
      if (input.matches("input:not([type=checkbox])")) input.value = input.defaultValue = String(value);
      changed?.(value);
      settingsChanged();
    } catch (e) {
      say(String(e), true);
      if (input.matches("input:not([type=checkbox])")) input.value = input.defaultValue;
      if (box) drawSettings(mod, box);
      else loadPages();
    }
  };
  row.append(input);
  return row;
}

// ---- Things to look at ----

// What to say, and offer, about a mod that another one needs.
function need(id, start) {
  const other = view.mods.find((m) => m.id === id);
  if (other && !other.problem) {
    const on = button(`need ${id}`, "link", () => (view.live ? bringNeeded(other) : setEnabled(other, true)), "Turn it on");
    onlyWhenClosed(on, view.running && !view.live);
    return { text: `${start} ${other.name}, which is off.`, action: on };
  }
  const wanted = gone().find((g) => g.id === id);
  const page = button(`need ${id}`, "link", () => (wanted ? openGone(wanted) : findOnNexus(id)), "Find it");
  return { text: `${start} ${wanted?.name ?? nameOf(id)}, which ${!other ? "isn't installed" : other.may_load ? "can't be read" : "won't load"}.`, action: page };
}

// ---- The last game with mods ----

const serious = () => view.report?.problems.filter((p) => p.serious) ?? [];

const named = (names) => (names.length < 2 ? names.join("") : `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`);

// Which mods to try without after a crash or a stop. This is a hint, so it never says that one
// of them did it.
function newestText() {
  const newest = view.report?.newest ?? [];
  const names = (needs) => named(newest.filter((n) => n.needs_new === needs).map((n) => n.name));
  if (!newest.length) return "";
  return `New or changed since your last good game: ${names(false)}.${names(true) && ` Without ${newest.filter((n) => !n.needs_new).length === 1 ? "it" : "them"}, ${names(true)} can't load either.`}`;
}

const takeOut = () => button("take-out", "link", () => {
  $("report").close();
  run(() => invoke("take_out_files"), "Moved to mods_removed in Defilade's folder");
}, "Move them out");

const putBack = () => button("put-back", "link", () => {
  $("report").close();
  run(() => invoke("put_mods_back"), (left) => left ? `${count(left, "file")} couldn't be put back, because there is no copy. Add those mods' downloads again.` : "Your mods are as they were before that game");
}, "Put them back");

const withoutNewest = () => button("play-without", "link", async () => {
  const { newest } = view.report;
  $("report").close();
  const off = named(newest.map((n) => n.name));
  if (!(await ask(`This turns off ${off} and starts Defilade. You can turn ${newest.length === 1 ? "it" : "them"} back on in the list later.`, "Turn off and play"))) return;
  start(() => invoke("set_all_enabled", { keys: newest.map(keyOf), enabled: false }));
}, view.report.newest.length === 1 ? "Play without it" : "Play without them");

function openReport() {
  closeMenus();
  const { ended, problems } = view.report;
  $("report-when").textContent = `Ended ${momentOf(ended)}`;
  const items = problems.map((p) =>
    el("li", p.serious ? "warning" : "", icon(p.serious ? "warn" : "info"), el("span", "", el("b", "", p.title), el("small", "", p.advice), p.files?.length ? el("small", "", p.files.join(", ")) : "", p.files?.length ? takeOut() : "",
      ...(p.found ?? []).map((line) => el("small", "found", line)), p.can_put_back ? putBack() : "")));
  if (view.report.stopped)
    items.unshift(el("li", "", icon("info"), el("span", "", el("b", "", "You stopped the game"), el("small", "", "What wasn't saved is lost."))));
  if (newestText())
    items.push(el("li", "", icon("info"), el("span", "", el("b", "", "Try without your newest mods"), el("small", "", `${newestText()} This is a hint about what to try, not proof.`), withoutNewest())));
  $("report-list").replaceChildren(...(items.length ? items : [
    el("li", "", icon("tick"), el("span", "", "No problems found.", el("small", "", "Defilade doesn't record mistakes that mods make during a battle. If something went wrong there, turn half of your mods off and try again to find the one that causes it."))),
  ]));
  $("report-copied").textContent = "";
  $("report").showModal();
  $("report-list").scrollTop = 0;
}

async function copyReport() {
  try {
    await navigator.clipboard.writeText(`Game with mods, ended ${momentOf(view.report.ended)}\n${view.report.text}`);
    $("report-copied").textContent = "Copied";
  } catch (e) {
    $("report-copied").textContent = `Couldn't copy it: ${e.message ?? e}`;
  }
}

// ---- What an update of Defilade changed for the mods ----

let affected = [];

async function checkAffected() {
  let next = [];
  try {
    if (view.game) next = await invoke("affected_mods");
  } catch (e) {
    console.warn(e);
  }
  if (JSON.stringify(next) === JSON.stringify(affected)) return;
  affected = next;
  keepFocus(drawIssues);
}

const shortScript = (path) => path.replace("res://scripts/", "");

function changeText({ what, script, name }) {
  if (!name) return `${shortScript(script)} is gone`;
  return `${name} in ${shortScript(script)} ${what === "gone" ? "is gone" : "works differently"}`;
}

function openAffected() {
  const part = (u) => el("li", "", changeText(u),
    u.what === "changed" && el("code", "", `Was ${u.before}`), u.what === "changed" && el("code", "", `Now ${u.after}`),
    el("small", "", `Used in ${u.file}, line ${u.line}`));
  $("affected-list").replaceChildren(...affected.flatMap((m) => [el("h3", "", m.name), el("ul", "", ...m.uses.map(part))]));
  $("affected-copied").textContent = "";
  $("affected").showModal();
  $("affected-list").scrollTop = 0;
}
$("affected-close").onclick = () => $("affected").close();
$("affected-copy").onclick = async () => {
  const line = (u) => `- ${changeText(u)} (${u.file}, line ${u.line})${u.what === "changed" ? `\n  was: ${u.before}\n  now: ${u.after}` : ""}`;
  const text = affected.map((m) => `${m.name}, after the last Defilade update:\n${m.uses.map(line).join("\n")}`).join("\n\n");
  try {
    await navigator.clipboard.writeText(text);
    $("affected-copied").textContent = "Copied";
  } catch (e) {
    $("affected-copied").textContent = `Couldn't copy it: ${e.message ?? e}`;
  }
};

const openPage = (page) => run(() => invoke("open_page", { page }));

// What the running game can do with a mod, and the button for it.
function liveRow(mod) {
  const on = !mod.enabled;
  if (queued(mod))
    return [`${queued(mod).items ? `Its new version takes its place as soon as Defilade is ${queued(mod).closed ? "closed" : "at its main menu, in an open lobby or closed"}.` : view.live_problem || queued(mod).closed ? `This mod is turned ${on ? "on" : "off"} once Defilade is closed.` : `This mod is ${on ? "loaded" : "taken out"} as soon as Defilade is at its main menu or in an open lobby.`}`,
      button("not-then", "link", () => { takeBack([mod]); draw(); }, "Cancel")];
  if (view.live_problem)
    return [`Defilade is running, but can't ${on ? "load mods" : "take mods out"} now. ${view.live_problem}`,
      button("later-now", "link", () => putInQueue([mod], on), on ? "Turn on when it closes" : "Turn off when it closes")];
  if (on && onlyClosed([mod]))
    return ["This mod needs your OK first. That can't be saved during this game, because this window was closed since you pressed Play.",
      button("later-now", "link", () => putInQueue([mod], on), "Turn on when it closes")];
  if (view.live_busy)
    return [view.live_busy, button("later-now", "link", () => putInQueue([mod], on), on ? "Load when possible" : "Take out when possible")];
  if (whyFailed(mod))
    return [`This mod is on, but couldn't start in the running game. ${whyFailed(mod)}`, button("start-again", "link", () => startAgain(mod), "Try again")];
  return on
    ? ["Defilade is running. This mod can start without a restart. Most mods then count from your next battle.", button("load-now", "link", () => loadNow(mod), "Load now")]
    : ["Defilade is running. This mod can be taken out without a restart.", button("take-out", "link", () => changeInGame([mod], false), "Take out")];
}

const showButton = (mod) => button(`show ${mod.root}/${mod.active_folder}/${mod.entry}`, "link", () => {
  picked = keyOf(mod);
  draw();
  document.querySelector("tr.picked")?.scrollIntoView({ block: "nearest" });
}, "Show it");

function drawIssues() {
  const { game, extender, presets } = view;
  const issues = [];
  const add = (warning, text, ...actions) => {
    const li = el("li", warning ? "warning" : "", icon(warning ? "warn" : "info"), el("span", "", text), ...actions.filter(Boolean));
    issues.push(li);
  };
  if (view.running && !view.guarded && extender === "installed") add(false, "Defilade is running without mods. To play with them, close it and choose Play here.");
  else if (view.running) add(false, view.live_problem ? `Defilade is running, but can't load mods now. ${view.live_problem}` : view.live ? "Defilade is running. Turn mods on or off here to load them or take them out, without a restart. Close the game for other changes." : "Defilade is running. Close it to change mods.");
  if (queue.length)
    add(false, `${someOf(queue.map((q) => q.name))} ${queue.length === 1 ? "waits" : "wait"} for ${view.live_problem || queue.every((q) => q.closed) ? "Defilade to close" : "Defilade's main menu or an open lobby"}.`,
      button("queue-cancel", "link", () => { queue = []; draw(); }, "Cancel"));
  for (const mod of view.running ? view.mods.filter(whyFailed) : [])
    add(true, `${mod.name} is on, but couldn't start in the running game. ${whyFailed(mod)}`, showButton(mod));
  if (view.running && view.remains.length)
    add(true, `${named(view.remains)} left something behind in the game. Restart Defilade before you play with others.`);
  if (view.running && view.strays.length)
    add(true, `${named(view.strays)} still ${view.strays.length === 1 ? "runs" : "run"} in this game, although the files were moved or deleted. Restart Defilade before you play with others.`);
  if (places.to_start.length)
    add(true, `${named(places.to_start)} change the same things, but run in another order than after a restart. For other players that can turn out differently.`,
      !view.live_busy && button("put-in-order", "link", () => run(putInOrder, (text) => text), "Put in order"));
  for (const [name, why] of places.fixed)
    add(true, `${name} changes the same things as another mod, and the order can't be put right while Defilade runs. ${why} Restart Defilade before you play with others.`);
  if (view.problem) add(true, view.problem);
  if (view.damaged?.length)
    add(true, `The file with your ${view.damaged.join(" and the one with your ")} is damaged. Starting over makes a new one and keeps the damaged one beside it.`,
      button("start-over", "link", () => run(() => invoke("start_over"), (names) => `The damaged file is kept as ${names.join(" and ")}`), "Start over"));
  // Before the rest, because no mod works without it.
  // With no mods either, the empty list says it.
  if (game && extender !== "installed" && !(extender === "missing" && !view.mods.length && !gone().length))
    add(true, game.build === "mac" ? EXTENDER_MAC : EXTENDER[extender], button("extender", "link", getExtender, "Get DefiladeSE"));
  const wrong = serious();
  if (wrong.length && !view.running && !view.report.hidden)
    add(true, wrong.length === 1 ? `Last game with mods: ${wrong[0].title}.` : `${wrong.length} things went wrong in your last game with mods.`,
      button("report", "link", openReport, "See report"),
      button("report-hide", "link", () => run(() => invoke("hide_problems")), "Hide"));
  if (newestText() && !view.running && !view.guarded && !view.report.hidden)
    add(false, `${wrong.length ? "" : "You stopped your last game with mods. "}${newestText()}`, withoutNewest(),
      !wrong.length && button("newest-hide", "link", () => run(() => invoke("hide_problems")), "Hide"));
  if (view.report?.game_updated && extender === "installed" && view.mods.some((m) => m.enabled))
    add(false, "Defilade was updated since your last game with mods. If a mod stops working, look for a newer version of it.",
      button("game-update-hide", "link", () => run(() => invoke("hide_game_update")), "Hide"));
  const current = presets?.list.find((p) => p.current)?.name;
  if (!view.running && !presets?.edited) borrowed.clear();
  if (stillOn().length)
    add(false, `${areFew(stillOn().map((m) => m.name), "is", "are")} still on from your last game. ${current} is saved without ${stillOn().length === 1 ? "it" : "them"}.`,
      button("give-back", "link", () => switchPreset(current), `Back to ${current}`));
  if (affected.length && !view.running)
    add(true, `Defilade was updated, and ${affected.length === 1 ? `${affected[0].name} uses` : `${affected.length} mods use`} something it removed or changed.`,
      button("affected", "link", openAffected, "See what"),
      button("affected-hide", "link", () => run(() => invoke("hide_affected")), "Hide"));
  for (const mod of view.mods.filter((m) => m.enabled && takenDown(m)))
    add(true, `${takenDown(mod).said} ${mod.name}.`, showButton(mod), !view.running && button(`off ${placeOf(mod)}`, "link", () => setEnabled(mod, false), "Turn off"));
  for (const mod of view.mods.filter((m) => m.enabled))
    for (const id of mod.missing) {
      const { text, action } = need(id, `${mod.name} needs`);
      add(true, text, action);
    }
  for (const mod of view.mods.filter((m) => m.enabled && unasked(checkOf(m)).length))
    add(true, `${mod.name} needs a closer look before you play.`, showButton(mod));
  for (const mod of view.mods.filter((m) => m.problem))
    add(true, mod.may_load ? `The manager can't read ${mod.name}, but Defilade may still load it.` : `${mod.name} won't load.`, showButton(mod),
      mod.may_load && !view.running && button(`off ${placeOf(mod)}`, "link", () => setEnabled(mod, false), "Turn off"));
  const seen = new Set();
  for (const mod of loadable()) {
    const id = mod.id.toLowerCase();
    if (seen.has(id)) add(true, `${mod.name} is installed more than once, and only one copy can load. Remove the one you don't need.`, showButton(mod));
    seen.add(id);
  }
  for (const mod of view.mods) {
    const update = onNexus(mod)?.update;
    if (update) add(false, `${mod.name} has an update from ${dateOf(update.published)}.`, button(`update ${placeOf(mod)}`, "link", () => getUpdate(mod), "Get update"));
  }
  const loud = loudClashes();
  if (loud.length && !clashes.open)
    add(true, loud.length === 1 ? `${loud[0].parts[0].name} and ${loud[0].parts[1].name} clash.` : `${loud.length} clashes between mods.`,
      button("settle", "link", () => toggleClashes(true), loud.length === 1 ? "Show it" : "Show them"));
  if (presets?.gone.length)
    add(true, presets.gone.length === 1 ? `${presets.gone[0].name} is in this preset but isn't installed.` : `${presets.gone.length} mods in this preset aren't installed.`,
      button("show gone", "link", getForPreset, presets.gone.length === 1 ? "Get it" : "Get them"));
  if (game && extender === "installed" && update.state === "outdated") {
    add(false, `A newer DefiladeSE came out on ${dateOf(update.published)}. ${game.build === "mac" ? "Download the .zip of its Mac version, then add it here." : "Download its .zip, then add it here."}`,
      button("update", "link", getExtender, "Get update"));
  }
  if (canUpdate())
    add(false, `Version ${manager.newer[0].version} of this manager is out. Press Update below to get it.`,
      button("manager-news", "link", () => openPage("github"), "What's new"));
  else if (manager.newer?.length)
    add(false, managerNews(), ...manager.newer.map(({ site }) => button(`manager ${site}`, "link", () => openPage(site), manager.newer.length > 1 ? SITES[site] : "Get update")));
  $("issues").hidden = !issues.length;
  $("issues-title").textContent = issues.length === 1 ? "1 thing to look at" : `${issues.length} things to look at`;
  $("issue-list").replaceChildren(...issues);
}

// These run in the background, so being offline never holds up the rest of the app.
async function checkManager() {
  manager = { state: "checking" };
  drawOptions();
  try {
    manager = { state: "done", ...await invoke("check_manager") };
  } catch (e) {
    console.warn(e);
    manager = { state: "failed" };
  }
  drawOptions();
  drawIssues();
}

// Not if Nexus Mods has a newer one than GitHub, because only GitHub's can be installed here.
const canUpdate = () => Boolean(manager.newer?.some((n) => n.can_install && n.version === manager.newer[0].version));

// Ends with this window closing and the new version opening, unless something goes wrong.
const updateManager = () => {
  closeMenus();
  return run(async () => {
    say("Downloading the update…");
    await invoke("update_manager");
    // The window is about to close, so it stays locked.
    await new Promise(() => {});
  });
};
window.__TAURI__.event.listen("update-progress", ({ payload }) =>
  say(payload < 100 ? `Downloading the update… ${payload}%` : "Installing the update. The manager closes and opens again."));

// The download from Nexus Mods has no such command.
async function showOutcome() {
  const outcome = await invoke("update_outcome").catch(() => null);
  if (outcome) say(outcome.problem ?? `Updated to version ${versionText()}. Options, What's new lists what changed.`, Boolean(outcome.problem));
}

const versionText = () => view.version.replace("-test.", " test ");
const SITES = { nexus: "Nexus Mods", github: "GitHub" };

// The two sites can be at different versions, so it says which has what.
function managerNews() {
  const [first, second] = manager.newer ?? [];
  if (!first) return "";
  const both = second && second.version === first.version;
  const start = `Version ${first.version} of this manager is out on ${SITES[first.site]}`;
  return both ? `${start} and ${SITES[second.site]}.` : second ? `${start}. ${SITES[second.site]} has ${second.version}.` : `${start}.`;
}

function managerState() {
  if (manager.state === "checking") return "Checking for updates…";
  if (manager.state === "failed") return "Couldn't check for updates.";
  if (manager.state === "none") return "";
  if (manager.newer.length) return `${manager.newer[0].version} is available.`;
  const failed = manager.failed.map((s) => SITES[s]).join(" or ");
  return failed ? `Couldn't check ${failed}.` : "Up to date.";
}

async function checkExtender() {
  const version = (checkedVersion = view.extender_version ?? "");
  update = { state: "checking" };
  drawOptions();
  let result;
  try {
    result = await invoke("check_extender");
  } catch (e) {
    console.warn(e);
    result = { state: "failed" };
  }
  if (version !== checkedVersion) return; // Replaced by a newer check.
  update = result;
  drawOptions();
  drawIssues();
}

// Looks at the files again only when a mod was added or updated, or when `again` is set.
let fileCheck; // The check that runs or ran last, to wait for it.
function checkFiles(again = false) {
  const asked = JSON.stringify(view.mods.map((m) => [placeOf(m), m.version, m.source]).sort());
  if (asked !== checks.asked || again) fileCheck = lookAtFiles(asked);
  return fileCheck;
}

// Right after the window opened, or after a mod was added, the check can still be at it.
async function waitForCheck() {
  const focusAgain = rememberFocus();
  document.body.inert = true;
  await checkFiles();
  document.body.inert = false;
  focusAgain();
}

async function lookAtFiles(asked) {
  checks.asked = asked;
  let found;
  try {
    found = await invoke("check_files");
  } catch (e) {
    console.warn(e);
    checks.asked = "";
    return;
  }
  if (asked !== checks.asked) return; // Replaced by a newer check.
  // The same folder name can be there both on and off. Then the one with a warning counts.
  checks.mods = new Map(found.sort((x, y) => unasked(x).length - unasked(y).length).map((f) => [placeOf(f), f]));
  if (document.body.classList.contains("dragging")) return; // Drawn when the row is dropped.
  keepFocus(() => {
    drawTable();
    drawDetails();
    drawIssues();
  });
}

// Asks again only when a mod was added, updated or removed, or when `again` is set.
async function checkMods(again = false) {
  const sources = view.mods.filter((m) => m.source).map((m) => [placeOf(m), m.source]);
  const asked = JSON.stringify(sources.sort());
  if (asked === nexus.asked && !again) return;
  nexus = { state: sources.length ? "checking" : "none", mods: nexus.mods, asked };
  if (!sources.length) return;
  let next;
  try {
    const found = await invoke("check_mods");
    const source = new Map(sources);
    next = { state: "done", mods: new Map(found.map((f) => [placeOf(f), { ...source.get(placeOf(f)), details: f.details }])), asked };
  } catch (e) {
    console.warn(e);
    next = { state: "failed", mods: nexus.mods, asked };
  }
  if (asked !== nexus.asked) return; // Replaced by a newer check.
  nexus = next;
  if (document.body.classList.contains("dragging")) return; // Drawn when the row is dropped.
  keepFocus(() => {
    drawTable();
    drawDetails();
    drawIssues();
  });
}

// ---- Sharing ----

const note = (text) => el("li", "", text);

async function shareList() {
  closeMenus();
  let list;
  try {
    list = await invoke("share_list");
  } catch (e) {
    return say(String(e), true);
  }
  $("share-title").textContent = `Share ${$("preset-name").textContent}`;
  $("share-text").value = list.text;
  const notes = [];
  if (list.too_long) notes.push(note("This is longer than one Discord message without Nitro. Discord will offer to send it as a file, which friends can open and copy from. You can also post it in two parts."));
  if (list.no_link.length) notes.push(note(`No link for ${list.no_link.join(", ")}, because the manager doesn't know the page. Adding the mod again from its Nexus Mods file fixes that.`));
  if (list.left_out.length) notes.push(note(`Left out ${list.left_out.join(", ")}, because the id has characters a list can't hold.`));
  $("share-notes").replaceChildren(...notes);
  $("share").showModal();
  $("share-text").scrollTop = 0;
  $("share-copy").focus();
}

async function copyList() {
  const box = $("share-text");
  try {
    await navigator.clipboard.writeText(box.value);
  } catch {
    // Some systems only allow the older way.
    box.select();
    if (!document.execCommand("copy")) {
      $("share-notes").prepend(note("Couldn't copy it. The text is selected, so press Ctrl+C, or Cmd+C on a Mac."));
      return;
    }
  }
  $("share").close();
  say("Copied. Paste it in Discord.");
}

let reads = 0;
// Whether the list on the screen would only be kept, because the game runs.
let pasteLater = false;
// The preset whose place the list takes, if the player said so.
let pasteInstead = null;
// The preset that was made of the same list before.
let pasteSame = null;

// `sameList` keeps a name that somebody may have typed.
async function readList({ sameList = false } = {}) {
  const turn = ++reads;
  const text = $("paste-text").value;
  let list = null;
  let problem = "";
  if (text.trim()) {
    try {
      list = await invoke("read_list", { text });
    } catch (e) {
      problem = String(e);
    }
  }
  if (turn !== reads) return; // The text has changed since.
  $("paste-problem").textContent = problem;
  $("paste-problem").hidden = !problem;
  $("paste-found").hidden = !list;
  $("paste-use").disabled = !list;
  if (!list) return;
  const missing = list.mods.filter((m) => !m.installed);
  $("paste-summary").textContent = missing.length
    ? `${count(list.mods.length, "mod")}. You have ${list.mods.length - missing.length} and need to download ${missing.length}.`
    : `${count(list.mods.length, "mod")}. You have ${list.mods.length === 1 ? "it" : "all of them"}.`;
  // What needs doing comes first.
  const urgency = (m) => (!m.installed ? 0 : m.have != null ? 1 : 2);
  const sorted = [...list.mods].sort((a, b) => urgency(a) - urgency(b));
  $("paste-mods").replaceChildren(...sorted.map((m) => {
    const state = !m.installed ? el("span", "warn", m.mod_id == null ? "Required download, no link" : "Required download")
      : m.have != null ? el("span", "", `You have ${m.have}`)
      : el("span", "muted", "Installed");
    return el("li", "", el("span", "", m.name), el("span", "muted", m.version), state);
  }));
  const current = view.presets.list.find((p) => p.current);
  const notes = [];
  if (list.lost) notes.push(note(`${count(list.lost, "mod")} from this list ${list.lost === 1 ? "is" : "are"} missing in the text. Try copying the whole message again.`));
  if (list.unnamed) notes.push(note(`Whoever leads the lobby has ${count(list.unnamed, "more mod")} on, which the lobby had no room to name. Ask them for their own list: Preset, Copy for Discord.`));
  // The next list of the same lobby takes the place of the one before.
  const again = replaces() && list.name.startsWith(getting.preset);
  if (!sameList) $("paste-name").value = again ? getting.preset : list.name;
  if (!sameList) pasteInstead = null;
  pasteLater = view.running;
  pasteSame = pasteLater ? null : list.same;
  const earlier = list.earlier && !again && !(pasteLater && current?.name === list.earlier) && list.earlier;
  if (earlier && pasteInstead !== earlier) {
    const line = note(`You have an earlier list called ${plain(earlier)}. `);
    line.append(button("paste instead", "link", () => {
      pasteInstead = earlier;
      $("paste-name").value = earlier;
      line.replaceChildren(`This list takes the place of the earlier one, ${plain(earlier)}.`);
    }, "Replace it"));
    notes.push(line);
  } else if (earlier) notes.push(note(`This list takes the place of the earlier one, ${plain(earlier)}.`));
  if (view.running) {
    $("paste-use").textContent = missing.length ? "Get these mods" : "Continue";
    notes.push(note("Defilade is running, so nothing is switched yet. The list is kept as a preset, and next you see what you can load into the game."));
    return $("paste-notes").replaceChildren(...notes);
  }
  // A list from a stranger must not turn on what the person never accepted.
  const ids = new Set(list.mods.map((m) => m.id));
  const risky = view.mods.filter((m) => !m.enabled && !m.problem && ids.has(m.id) && unasked(checkOf(m)).length);
  if (risky.length) notes.push(el("li", "warn", `This turns on ${risky.map((m) => m.name).join(", ")}, which can do things outside the game. Open ${risky.length === 1 ? "it" : "them"} in the list of mods first to see what.`));
  $("paste-use").textContent = `${pasteSame ? "Switch to it" : "Make preset"}${risky.length ? " anyway" : ""}`;
  if (pasteSame) {
    $("paste-name").value = pasteSame;
    notes.unshift(note(`You have this list already, as the preset ${pasteSame}.`));
  }
  if (view.presets.edited) {
    const save = button("save first", "link", async () => {
      try {
        await invoke("preset_save");
        view.presets.edited = false;
        line.replaceChildren(`Saved your changes to ${plain(current.name)}.`);
      } catch (e) {
        line.append(` ${e}`);
      }
    }, "Save them first");
    const line = el("li", "", `Your changes to ${current.name} aren't saved. Making this preset loses them. `, save);
    notes.push(line);
  }
  notes.push(note("The new preset turns off every mod that isn't on the list. Nothing is downloaded for you."));
  $("paste-notes").replaceChildren(...notes);
}

// The preset that a list pasted earlier in this game was kept as, if it was only made for that.
const replaces = () => (view.running && getting.made ? getting.preset : null);

function pasteList(text = "") {
  closeMenus();
  if ($("paste").open) $("paste").close();
  $("paste-form").reset();
  $("paste-text").value = text;
  // Enter goes on, once there is something to go on with.
  readList().then(() => { if (text && !$("paste-use").disabled && document.activeElement === $("paste-text")) $("paste-use").focus(); });
  $("paste").showModal();
  $("paste-text").focus();
  // Whoever comes from the game and pastes at once is faster than the look at whether it runs.
  refresh().catch(() => {});
}

$("copy-list").onclick = shareList;
$("share-copy").onclick = copyList;
$("share-close").onclick = () => $("share").close();
$("paste-list").onclick = () => pasteList();
// Pasting a list anywhere in the window does the same, also into the filter by mistake, and into the
// window with the mods of an earlier list.
document.addEventListener("paste", (e) => {
  const text = (e.clipboardData?.getData("text/plain") ?? "").replaceAll("\u00a0", " ");
  const field = e.target.closest?.("input, textarea");
  const open = [...document.querySelectorAll("dialog[open]")].map((d) => d.id);
  if (field?.id === "paste-text" || document.body.inert || open.some((id) => !["missing", "paste"].includes(id))) return;
  const tell = (what) => {
    if (!open.includes("missing")) return say(what, true);
    getting.note = what;
    redrawMissing();
  };
  if (!text.includes("Defilade mod list") && !/^\D{0,3}\d+\. .+ \| .* \| .+ \| (no link|#\d|(https:\/\/)?(www\.)?nexusmods\.com)/m.test(text)) {
    if (field || open.includes("paste")) return;
    if (e.clipboardData?.files.length) tell("To add a mod, drag its file onto this window.");
    else if (text.trim()) tell("What you copied isn't a mod list. Copy the list again, then come straight back and paste it.");
    return;
  }
  e.preventDefault();
  if (!view.presets) return tell(view.problem ?? "Choose Defilade's folder first, then paste the list again.");
  if (view.running && !view.live) return tell("Defilade was started without mods. Close it to use that list.");
  pasteList(text);
});
$("paste-close").onclick = () => $("paste").close();
$("paste-text").oninput = () => readList();
// With another name it becomes a preset of its own after all.
$("paste-name").oninput = () => {
  if (pasteSame) $("paste-use").textContent = $("paste-use").textContent.replace(/^(Switch to it|Make preset)/, $("paste-name").value.trim() === pasteSame ? "Switch to it" : "Make preset");
};
$("paste-form").onsubmit = async (e) => {
  e.preventDefault();
  if ($("paste-use").disabled) return;
  $("paste-use").disabled = true; // Until this is done, so that a double click makes one preset.
  const text = $("paste-text").value;
  const name = $("paste-name").value.trim();
  // What the button said counts, unless the game was started since: then nothing can be switched.
  if (!pasteLater) await refresh().catch(() => {});
  const later = pasteLater || view.running;
  let list;
  let kept;
  try {
    list = await invoke("read_list", { text });
    if (!later) {
      const risky = await accepted(loadable().filter((m) => list.mods.some((i) => i.id === m.id)), "Turn on the mods of this list", "Turn them on");
      if (!risky) return void ($("paste-use").disabled = false);
      for (const mod of risky) await trust(mod);
    }
    if (later) kept = await invoke("preset_keep_list", { text, name, instead: pasteInstead ?? replaces() });
    else if (pasteSame && name === pasteSame) await invoke("preset_switch", { name });
    else await invoke("preset_add_list", { text, name, instead: pasteInstead });
  } catch (error) {
    $("paste-problem").textContent = String(error);
    $("paste-problem").hidden = false;
    $("paste-use").disabled = false;
    // Some mods can have been switched before it went wrong.
    refresh().catch((e) => say(String(e), true));
    return;
  }
  $("paste").close();
  if (later) {
    await run(async () => {});
    return getForGame(kept, list.mods, list.lost + list.unnamed);
  }
  picked = null;
  await run(async () => {}, () => (pasteSame && name === pasteSame ? `Switched to ${name}` : `Made the preset ${name}`));
  if (gone().length || inOtherVersion().length) getForPreset();
  else if ($("missing").open) $("missing").close();
};

// ---- What's new ----

$("whats-new").onclick = async () => {
  closeMenus();
  let entries;
  try {
    entries = await invoke("changelog");
  } catch (e) {
    return say(String(e), true);
  }
  // A test build such as 0.6.0-test.3 belongs to 0.6.0.
  const yours = view.version.split("-")[0];
  $("changelog-list").replaceChildren(...entries.map(({ version, date, changes }) => el("section", "",
    el("h3", "", version,
      el("span", "", date ? new Date(`${date}T12:00`).toLocaleDateString(undefined, { dateStyle: "long" }) : "Not released yet"),
      version === yours && el("span", "yours", version === view.version ? "Your version" : `You have ${versionText()}`)),
    el("ul", "", ...changes.map((c) => el("li", "", c))))));
  $("changelog").showModal();
  $("changelog-list").scrollTop = 0;
};
$("changelog-close").onclick = () => $("changelog").close();

// ---- Menus ----

function drawPresets() {
  const { presets, running } = view;
  $("preset").disabled = !presets;
  $("copy-list").disabled = !presets || !(view.mods.some((m) => m.enabled) || presets.gone.length);
  $("paste-list").disabled = running && !view.live;
  $("save").hidden = !presets?.edited;
  $("preset-name").textContent = presets?.list.find((p) => p.current).name ?? "";
  $("preset-list").replaceChildren(...(presets?.list ?? []).flatMap((preset) => {
    const li = el("li", preset.current ? "current" : "", icon("tick"));
    if (renaming === preset.name) {
      const input = el("input");
      input.value = preset.name;
      input.maxLength = 60;
      input.dataset.focus = "rename";
      input.setAttribute("aria-label", "Preset name");
      const done = () => {
        const to = input.value.trim();
        renaming = null;
        if (!to || to === preset.name) drawPresets();
        else run(async () => {
          await invoke("preset_rename", { from: preset.name, to });
          listRenamed(preset.name, to);
        });
      };
      input.onkeydown = (e) => {
        if (e.key === "Enter") done();
        if (e.key !== "Escape") return;
        e.stopPropagation();
        renaming = null;
        drawPresets();
      };
      li.append(input, button("done", "", done, "Done"));
      return li;
    }
    const use = button(`use ${preset.name}`, "row", () => (running ? presetInGame(preset) : switchPreset(preset.name)),
      el("span", "", preset.name), el("span", "", `${count(preset.on, "mod")}${preset.own_settings ? ", own settings" : ""}`));
    if (preset.current) use.setAttribute("aria-current", "true");
    const bin = iconButton(`delete ${preset.name}`, "bin", `Delete ${preset.name}`, () => deletePreset(preset));
    use.disabled = running && !view.live;
    if (running && (!preset.current || presets.edited)) use.title = view.live ? "See what of it can be loaded into the running game" : "Close Defilade to switch presets";
    onlyWhenClosed(bin, running, presets.list.length === 1);
    li.append(use, iconButton(`rename ${preset.name}`, "pen", `Rename ${preset.name}`, () => {
      renaming = preset.name;
      drawPresets();
      document.querySelector('[data-focus="rename"]').select();
    }), bin);
    if (!preset.current || !presets.edited) return li;
    const back = button("undo changes", "link", () => switchPreset(preset.name), "Undo changes");
    onlyWhenClosed(back, running);
    return [li, el("li", "edited", el("span", "", "Changed since you saved it"), back)];
  }));
}

// What DefiladeSE's choice means with the mods that are on now.
function soloText({ choice, unsaid }) {
  if (choice === "one") return "Works with every mod. Big battles can make the picture slow.";
  if (choice === "two") return "Keeps the picture smoother in big battles, but needs a lot more memory, and some mods may not work in solo battles.";
  if (view.game.build === "mac") return "On a Mac, that is one process.";
  if (!unsaid.length) return "All mods that are on say that they work in two, which keeps the picture smoother in big battles but needs a lot more memory.";
  const more = unsaid.length - 5;
  const names = unsaid.slice(0, 5).join(", ") + (more > 0 ? ` and ${count(more, "other")}` : "");
  return `One process for now, because not every mod says that it works in two. Most were made before DefiladeSE asked. These don't say it: ${names}.`;
}

function drawOptions() {
  const { game, extender, extender_version: version } = view;
  $("manager-text").textContent = `Version ${versionText()}. ${managerState()}`;
  $("manager-update").hidden = !canUpdate();
  $("manager-update").textContent = canUpdate() ? `Update to ${manager.newer[0].version}` : "";
  $("check-updates").checked = view.check_updates;
  $("splash").checked = view.splash;
  $("path").textContent = game?.dir ?? "Defilade wasn't found.";
  $("choose").textContent = game ? "Change folder" : "Choose folder";
  const states = { none: "", checking: "Checking for updates…", current: "Up to date.", outdated: "An update is available.", unknown: "Can't tell if it's up to date, because its files don't match a published version.", failed: "Couldn't check for updates." };
  $("se-text").textContent = !game || extender === "missing" ? "Not installed." : `Version ${version ?? "unknown"}. ${states[update.state]}`;
  onlyWhenClosed($("saves-open"), view.running, !game);
  onlyWhenClosed($("removed-open"), view.running, !game);
  $("se-check").hidden = !game || extender === "missing";
  for (const [id, name] of Object.entries(SWITCHES)) {
    $(id).checked = view.switches?.includes(name);
    onlyWhenClosed($(id));
    $(id).parentElement.hidden = !game || extender === "missing";
  }
  // DefiladeSE 1.3.0 has a choice in place of the first switch.
  const { solo } = view;
  $("se-battles").hidden = !solo;
  if (solo) {
    $("se-solo").parentElement.hidden = true;
    $("se-process").value = solo.choice;
    $("se-process").disabled = view.running;
    $("se-process-text").textContent = soloText(solo);
  }
  $("last-text").textContent = !view.report ? "Nothing yet. After a game with mods, this shows what went wrong."
    : view.report.problems.length ? `${count(view.report.problems.length, "problem")} found.` : "No problems found.";
  $("last-open").hidden = !view.report;
}

function closeMenus() {
  renaming = null;
  for (const opener of document.querySelectorAll("[data-menu]")) {
    $(opener.dataset.menu).hidden = true;
    opener.setAttribute("aria-expanded", "false");
  }
}

for (const opener of document.querySelectorAll("[data-menu]"))
  opener.onclick = () => {
    const menu = $(opener.dataset.menu);
    const open = menu.hidden;
    closeMenus();
    menu.hidden = !open;
    opener.setAttribute("aria-expanded", open);
    if (open) drawPresets();
    if (open && menu === $("adding")) drawDownloads();
    // Save, beside it, comes and goes.
    $("adding").style.left = `${$("install").offsetLeft}px`;
  };
document.addEventListener("pointerdown", (e) => {
  if (!e.target.closest(".menu, [data-menu], dialog")) closeMenus();
});
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || document.querySelector("dialog[open]")) return;
  if (unsaved(e.target)) {
    e.target.value = e.target.defaultValue;
    return;
  }
  const opener = document.querySelector('[aria-expanded="true"][data-menu]');
  if (opener) {
    closeMenus();
    opener.focus();
  } else if (chosenMods().length && !e.target.matches("input[type=search]")) {
    choose([]);
  } else if (clashes.open && !e.target.matches("input[type=search]")) {
    toggleClashes(false);
  } else if (picked && !e.target.matches("input[type=search]")) {
    picked = null;
    draw();
  }
});

document.addEventListener("keydown", (e) => {
  if (e.key.toLowerCase() !== "f" || !(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || occupied()) return;
  e.preventDefault();
  closeMenus();
  $({ mods: "filter", pages: "pages-find", scenarios: "scenes-find", data: "sheets-find" }[openTab])?.select();
});

document.addEventListener("keydown", (e) => {
  if (e.key.toLowerCase() !== "a" || !(e.ctrlKey || e.metaKey) || e.shiftKey || e.altKey || occupied()) return;
  // Where there is text to select, it keeps its usual meaning.
  if (e.target.closest("#dev-log, select, textarea") || (e.target.matches("input:not([type=checkbox])") && e.target.value)) return;
  e.preventDefault();
  closeMenus();
  choose(listedMods().map(placeOf));
});

// ---- Everything ----

function draw() {
  // Opening a mod's details ends a selection, wherever that was done.
  if (picked) chosen.clear();
  const { game, extender, mods, running } = view;
  const on = mods.filter((m) => m.enabled).length;
  const modded = extender === "installed" && game.build === "windows";
  $("play-text").textContent = modded && on ? `Play with ${on} ${on === 1 ? "mod" : "mods"}` : "Play";
  $("play").disabled = !game || running;
  // Only a game with mods, which the manager cleans up after.
  $("play").hidden = Boolean(running && view.guarded);
  $("stop").hidden = !$("play").hidden;
  $("open").disabled = !game;
  $("install").disabled = !game || !view.adding;
  $("install").title = !view.adding && view.live ? "This window opened after the game started, so it can't add mods to it. Close Defilade first." : "";
  $("count").textContent = game ? `${mods.length} installed, ${on} on${gone().length ? `, ${gone().length} to download` : ""}` : "";
  $("steam-note").textContent = modded ? "Starting from Steam plays without mods" : "";
  $("version").textContent = `Version ${versionText()}`;
  drawPresets();
  drawOptions();
  drawTable();
  drawDetails();
  drawClashes();
  drawDeveloper();
  drawIssues();
  drawScenes();
}

let loads = 0;

async function refresh() {
  const turn = ++loads;
  const next = await invoke("load");
  if (turn !== loads) return; // A newer refresh has started.
  // A mod can change any other while the game runs, so all of them are looked at again.
  if ((view.running || view.guarded) && !next.running && !next.guarded) checks.asked = "";
  // Back to a saved preset, whichever way: what was loaded for a game before says nothing any more.
  if (view.presets?.edited && !next.presets?.edited) borrowed.clear();
  view = next;
  // Once the game is there, or closed again, this is old news.
  if (startNote.text && (view.running || Date.now() - startNote.at > 180000)) {
    if ($("message-text").textContent === startNote.text) say("");
    startNote.text = "";
  }
  draw();
  if ($("missing").open) redrawMissing();
  else drawResume();
  if ($("paste").open && !$("paste-found").hidden && !$("paste-use").disabled && pasteLater !== view.running) readList({ sameList: true });
  if (openTab === "scenarios") readScenes();
  if (openTab === "pages") loadPages();
  if (openTab === "data") loadNumbers();
  checkFiles();
  checkTags();
  checkPlaces();
  if (!view.running) held.clear();
  // Reading every script takes a while, so while the game runs only if other mods are on.
  const on = view.mods.filter((m) => m.enabled).map(placeOf).join("\n");
  if (!clashes.found || !(view.running || view.guarded) || clashes.on !== on) checkClashes();
  clashes.on = on;
  if (!view.running) checkAffected();
  // What was found out about another version no longer counts.
  if (checkedVersion !== (view.extender_version ?? "")) update = { state: "none" };
  if (!view.check_updates) return drawOptions();
  if (manager.state === "none") checkManager();
  checkMods();
  if (canCheckExtender() && checkedVersion !== (view.extender_version ?? "")) checkExtender();
}

const canCheckExtender = () => Boolean(view.game) && view.extender !== "missing";

$("save").onclick = () => run(() => invoke("preset_save"), `Saved ${$("preset-name").textContent}`);
$("preset-new").onsubmit = (e) => {
  e.preventDefault();
  const name = $("new-name").value.trim();
  if (!name) return;
  run(async () => {
    await invoke("preset_add", { name, ownSettings: $("new-settings").checked });
    $("new-name").value = "";
    $("new-settings").checked = false;
    $("new-save").disabled = true;
    closeMenus();
  }, `Saved ${name}`);
};
$("new-name").oninput = () => ($("new-save").disabled = !$("new-name").value.trim());
const chooseGame = () => run(() => invoke("choose_game"));
$("choose").onclick = chooseGame;
$("removed-open").onclick = openRemoved;
$("removed-close").onclick = () => $("removed").close();
$("saves-open").onclick = putBackSaves;
$("se-check").onclick = checkExtender;
$("se-process").onchange = () => run(() => invoke("set_solo_battles", { choice: $("se-process").value }));
for (const [id, name] of Object.entries(SWITCHES))
  $(id).onchange = () => run(() => invoke("set_switch", { switch: name, on: $(id).checked }));
$("last-open").onclick = openReport;
$("report-copy").onclick = copyReport;
$("refresh").onclick = async () => {
  await run(async () => {});
  checkFiles(true);
  if (view.check_updates) checkMods(true);
};
$("check-all").onclick = () => {
  checkManager();
  checkMods(true);
  if (canCheckExtender()) checkExtender();
};
$("manager-update").onclick = updateManager;
$("check-updates").onchange = (e) => run(() => invoke("set_check_updates", { on: e.target.checked }));
$("splash").onchange = (e) => run(() => invoke("set_splash", { on: e.target.checked }));
$("open").onclick = () => run(() => invoke("open_mods"));
$("filter").oninput = drawTable;
$("all-on").onchange = async () => {
  const mods = listedMods();
  const on = allToTurnOn(mods).length > 0;
  // Outside the game one more click takes it back at once. The game takes a while for each.
  const all = on ? allToTurnOn(mods) : mods.filter((m) => m.enabled);
  if (view.running && all.length > 1 && !(await ask(on ? `Load ${count(all.length, "mod")} into the running game?` : `Take ${count(all.length, "mod")} out of the running game?`, on ? "Load them" : "Take them out")))
    return keepFocus(drawChosen);
  const changed = await setMany(all, on);
  // Exactly these stay selected, so one more click takes it back.
  choose(changed.map(placeOf));
};
for (const [id, other, enabled] of [["chosen-on", "chosen-off", true], ["chosen-off", "chosen-on", false]])
  $(id).onclick = async () => {
    await setMany(chosenMods(), enabled);
    // The button that was used has nothing left to do, so the focus moves on.
    if (document.activeElement === document.body) $(other).focus();
  };
$("chosen-clear").onclick = () => choose([]);
$("message-close").onclick = () => say("");
// Why a game that was just started has no mods, if someone might expect them.
function withoutMods() {
  if (!view.mods.length) return "";
  if (!view.mods.some((m) => m.enabled)) return ". All your mods are off";
  return { missing: " without mods, because DefiladeSE isn't installed", needs_reinstall: " without mods, because part of DefiladeSE is missing" }[view.extender] ?? "";
}

const askWithoutCopy = (problem) => ask(`${problem.replace(/\.?$/, ".")} If a mod spoils them while you play, the manager can't put them back as they are now.`, "Start without a copy");
// The same as in session.rs.
const NOT_COPIED = "Your saves weren't copied.";
async function start(first = async () => {}) {
  if (queue.length) await workOffQueue();
  if (!(await checkedToPlay())) return;
  let notCopied = "";
  const play = (copy) => run(async () => {
    if (copy) await first();
    // The last game may have closed just now, and its files have to be back first.
    const waiting = setTimeout(() => say("Getting Defilade ready to start"), 1000);
    try {
      return await invoke("play", { copy });
    } catch (e) {
      if (!String(e).startsWith(NOT_COPIED)) throw e;
      notCopied = String(e);
      return null;
    } finally {
      clearTimeout(waiting);
    }
  }, (left) => {
    if (!left) return "";
    const { battles, unread } = left;
    let text = `Starting Defilade${withoutMods()}`;
    if (battles) text += `. Your ${battles === 1 ? "oldest saved battle wasn't" : `${battles} oldest saved battles weren't`} copied, because the copies would take too much space`;
    if (unread.length) {
      const rest = unread.length - 3;
      text += `. Not copied, because the manager couldn't read ${unread.length === 1 ? "it" : "them"}: ${unread.slice(0, 3).join(", ")}${rest > 0 ? ` and ${rest} more` : ""}`;
    }
    if (battles || unread.length) return `${text}.`;
    startNote = { text, at: Date.now() };
    return text;
  });
  await play(true);
  if (!notCopied) return;
  if (await askWithoutCopy(notCopied)) await play(false);
  else say(notCopied, true);
}
$("play").onclick = () => start();
$("stop").onclick = async () => {
  if (await ask("Stop Defilade now? You lose everything since your last save, and leave an online match if you're in one.", "Stop game"))
    run(() => invoke("stop_game"), "Defilade stopped");
};
window.addEventListener("DOMContentLoaded", () => run(async () => {}).then(showOutcome));
// Show what changed on disk while the window was in the background.
function refreshQuietly() {
  // These windows show what the game has or does, so they have to keep up.
  const busy = document.body.inert || document.body.classList.contains("dragging") || renaming !== null || document.querySelector("dialog[open]:not(#missing, #paste, #snapshots)");
  if (!busy) refresh().then(workOffQueue).catch((e) => say(String(e), true));
}
window.addEventListener("focus", refreshQuietly);
// Asked for from the picture that shows while Defilade starts.
window.__TAURI__.event.listen("show-report", async () => {
  await refresh();
  if (view.report && !document.querySelector("dialog[open]")) openReport();
});
// Unlock the window again once the game closes, and show how it went.
const lookAtGame = () => { if (view.running || view.guarded || queue.length) refreshQuietly(); };
setInterval(lookAtGame, 5000);
// While the window is hidden. Nobody can answer a question there, and mods that wait would wait for it.
window.__TAURI__.event.listen("look-at-game", () => {
  if (queue.length) for (const dialog of document.querySelectorAll("dialog[open]:not(#missing, #slow)")) dialog.close("no");
  lookAtGame();
});
