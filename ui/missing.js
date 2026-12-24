// The window that lists mods to download, for a preset, a scenario or a lobby, and ticks them off
// as they are added. Loaded after main.js, which it builds on.

// `list` holds { id, name, version, page }, as it was when the window opened. `preset` is the name
// of a preset kept for later, if the list was pasted while the game ran, and `made` says whether
// that paste made it. `unnamed` is how many mods should be on the list but aren't.
const nothingToGet = () => ({ title: "", list: [], shown: [], opened: new Set(), note: "", preset: "", made: false, unnamed: 0,
  clean: false, // Whether the preset in use had no unsaved changes when this one was opened.
  otherFiles: new Set(), // Ids of mods whose version is right and files aren't, if the game says so.
  tried: new Map(), // Paths of files that were added already, and when.
  misled: new Set(), // Ids of mods whose page gave another mod.
  closed: new Map(), // Page numbers to why Nexus Mods doesn't offer them any more.
  waiting: [], unfinished: 0, noMod: null, mark: "", // What was found in the downloads folder.
  opening: 0, // When the first page was opened, in seconds.
  since: 0, asked: false }); // Since when that many downloads run, and whether a hint about it shows.
let getting = nothingToGet();

// Two copies of a mod can be there. The one that is on counts.
const copyOf = (item) => view.mods.find((m) => m.id === item.id && !m.problem && m.enabled)
  ?? view.mods.find((m) => m.id === item.id && !m.problem);
const toGet = () => getting.list.filter((i) => !copyOf(i));
// What can still be downloaded, as far as anybody knows.
const canGet = () => toGet().filter((i) => !getting.closed.has(i.page));
const toTurnOn = () => canTurnOn(getting.list.map(copyOf).filter(Boolean));

// What a mod of the list can't load without comes along, also if the list doesn't have it. Whoever
// made the list may have taken it out, or have a version of the mod that didn't need it.
function addNeeded() {
  const listed = getting.list.filter((i) => !i.by);
  const before = getting.list.filter((i) => i.by);
  const more = [];
  for (const mod of listed.map(copyOf).filter(Boolean))
    for (const id of mod.needs) {
      if ([...listed, ...more].some((i) => i.id === id)) continue;
      const had = before.find((i) => i.id === id);
      if (had || !copyOf({ id })) more.push(had ?? { id, name: nameOf(id), version: "", page: null, by: mod.name });
    }
  if (more.length === before.length && more.every((i) => before.includes(i))) return;
  getting.list = [...listed, ...more];
  getting.shown = [...more.filter((i) => !getting.shown.includes(i)), ...getting.shown.filter((i) => getting.list.includes(i))];
}

function getMissing(title, list, preset = "", made = false, unnamed = 0) {
  closeMenus();
  const before = getting;
  getting = { ...nothingToGet(), title, list, preset, made, unnamed, clean: !view.presets?.edited };
  // The next list of the same lobby.
  if (preset && before.preset) for (const what of ["opened", "closed"]) getting[what] = before[what];
  // What needs doing comes first. It keeps its place afterwards, so nothing moves under the mouse.
  const done = (i) => Boolean(copyOf(i)) && !isOther(i, copyOf(i));
  getting.shown = [...list.filter((i) => !done(i)), ...list.filter(done)];
  begun = Date.now();
  showMissing();
  lookAtPages();
}

// The end of a double click or a held Enter, meant for the button before, may not open a page or load
// anything here.
let begun = 0;
for (const what of ["click", "keydown"]) $("missing").addEventListener(what, (e) => {
  if (!e.repeat && Date.now() - (what === "click" ? begun : Math.max(begun, moved)) > 400) return;
  if (what === "keydown" && !["Enter", " "].includes(e.key)) return;
  e.preventDefault();
  e.stopPropagation();
}, true);

// Mods that are on in another version than the list of this preset had count too, because in a lobby
// everybody needs the same one.
const inOtherVersion = () => view.mods.filter((m) => m.enabled && copyOf(m) === m && otherVersion(m));
function getForPreset() {
  getMissing(`Get the mods for ${$("preset-name").textContent}`, [
    ...gone().map((g) => ({ id: g.id, name: g.name, version: g.version, page: g.mod_id })),
    ...inOtherVersion().map((m) => ({ id: m.id, name: m.name, version: otherVersion(m), page: m.source?.mod_id ?? null })),
  ]);
}

// What a scenario or a lobby needs. A page number from a lobby can be wrong, so it says nothing
// more than which page to look at.
function getNeeds(title, needs) {
  getMissing(`Get the mods for ${title}`,
    missingOf(needs).map((n) => ({ id: n.id, name: n.name, version: "", page: n.page })));
}

// A list pasted while the game runs, such as the one of a lobby's host. The preset waits until the
// game is closed, and what is on the list can be loaded into the game.
function getForGame({ name, made }, mods, unnamed = 0) {
  // The same list once more changes nothing about where the preset came from.
  made ||= getting.made && getting.preset === name;
  getMissing(`Get the mods for ${name}`,
    mods.map((m) => ({ id: m.id, name: m.name, version: m.version, page: m.mod_id })), name, made, unnamed);
}

// The preset that this window is for has another name now, or none if it was deleted.
function listRenamed(from, to) {
  if (getting.preset !== from) return;
  // A name of their own means that they want to keep it, so the next list doesn't replace it.
  if (to) Object.assign(getting, { preset: to, title: `Get the mods for ${to}`, made: false });
  else getting = nothingToGet();
}

// Another preset while the game runs, such as in a lobby. Its settings wait until the game is closed, and
// its order until all of its mods run.
async function presetInGame({ name, own_settings, current }) {
  const was = view.presets.list.find((p) => p.current).name;
  if (current && !view.presets.edited) return closeMenus();
  let clean = !view.presets.edited;
  let save = false;
  if (!clean && !current) {
    const answer = await ask(`Your changes to ${was} aren't saved. Save them before you go on with ${name}?`, "Save", "Don't save");
    if (!answer) return;
    clean = true;
    save = answer !== "other";
  }
  closeMenus();
  let mods;
  try {
    if (save) await invoke("preset_save");
    mods = await invoke("preset_mods", { name });
  } catch (e) {
    return say(String(e), true);
  }
  $("preset").focus(); // The menu closes, and the keyboard would start at the top again afterwards.
  getMissing(`Use ${name} in the running game`, mods.map((m) => ({ id: m.id, name: m.name, version: m.version, page: m.mod_id })), name);
  getting.clean = clean;
  if (own_settings) getting.note = `${name} keeps settings of its own. They only come with it once Defilade is closed and you switch to it.`;
  drawMissing();
}

const forRunning = () => Boolean(getting.preset) && view.running;
const plainVersion = (v) => v.trim().toLowerCase().replace(/^v+/, "");
const isOther = (item, mod) => (Boolean(item.version) && plainVersion(item.version) !== plainVersion(mod.version)) || getting.otherFiles.has(item.id);
// Runs, but not as on the list. That needs another download.
const otherOn = () => getting.list.filter((i) => copyOf(i)?.enabled && isOther(i, copyOf(i)));
// The game lets go of the wrong one, and loads the right one in its place.
const canSwap = () => forRunning() && view.adding && view.live && !view.live_problem;
// The right version is chosen, and goes in after the battle or once the game has closed.
const isChosen = (item) => Boolean(copyOf(item) && queued(copyOf(item))?.items);
// Those that wait for the game to close, because it reads their files until then.
const atClose = () => otherOn().filter((i) => isChosen(i) && queued(copyOf(i)).closed);
// Those that only a closed game lets go.
const toSwapClosed = () => otherOn().filter((i) => !isChosen(i) && (!canSwap() || held.has(i.id)));
// What has to be added before this mod can load.
const lacksFor = (mod) => mod.needs.filter((id) => !copyOf({ id }));
const toLoad = () => {
  if (view.live_problem) return [];
  const off = getting.list.filter((i) => copyOf(i) && !copyOf(i).enabled && !lacksFor(copyOf(i)).length);
  const right = off.filter((i) => !isOther(i, copyOf(i)));
  // Another version doesn't count for the others, but whoever wants it can have it.
  return (right.length ? right : off).map(copyOf);
};
const loadsOther = () => {
  const loads = new Set(toLoad().map((m) => m.id));
  return getting.list.some((i) => loads.has(i.id) && isOther(i, copyOf(i)));
};
// Runs only partly, which a running game can't change. Or nothing can be loaded into it.
const toRestart = () => getting.list.filter((i) => copyOf(i)
  && (copyOf(i).enabled ? view.partly.includes(i.id) : view.live_problem));
// Nobody can say that of a list with something missing.
const notListed = () => (getting.unnamed ? [] : view.mods).filter((m) => m.enabled
  && !getting.list.some((i) => i.id === m.id || copyOf(i)?.needs.includes(m.id)));

function showMissing() {
  drawMissing();
  if (!$("missing").open) $("missing").showModal();
  const next = ["missing-found", "missing-next", "missing-on", "missing-use", "missing-close"].find((id) => !$(id).hidden && !$(id).disabled);
  $(next).focus();
  lookForDownloads();
}

const canAddNow = () => !view.running || view.adding;

// Nexus Mods is asked once for each list, and only if the player lets the manager look for updates.
async function lookAtPages() {
  const mine = getting;
  const pages = toGet().map((i) => i.page).filter((page) => page && !mine.closed.has(page));
  if (!pages.length || !view.check_updates) return;
  const closed = await invoke("closed_pages", { pages }).catch(() => ({}));
  if (mine !== getting) return;
  for (const [page, trouble] of Object.entries(closed)) mine.closed.set(Number(page), trouble);
  if ($("missing").open) redrawMissing();
}

// Downloads show up by themselves, ready to be added with one press.
let watching = false;
async function lookForDownloads() {
  if (watching || !$("missing").open || document.body.inert || document.querySelectorAll("dialog[open]").length > 1 || !canAddNow()) return;
  const mine = getting;
  const wanted = mine.list.filter((i) => !copyOf(i) || isOther(i, copyOf(i))).map(({ id, version }) => ({ id, version, other_files: mine.otherFiles.has(id) }));
  if (!wanted.length) return;
  watching = true;
  try {
    const { mark, files, unfinished, no_mod } = await invoke("listed_downloads", { wanted, seen: mine.mark });
    const noMod = files === null ? mine.noMod : no_mod;
    const same = unfinished === mine.unfinished && noMod?.saved === mine.noMod?.saved && (files === null || JSON.stringify(files) === JSON.stringify(mine.waiting));
    if (unfinished !== mine.unfinished) mine.since = Date.now();
    Object.assign(mine, { mark, unfinished, noMod, waiting: files ?? mine.waiting });
    const asks = mayAsk() || mayBeElsewhere();
    const hint = mine === getting && asks !== mine.asked;
    mine.asked = asks;
    if (mine === getting && (!same || hint) && $("missing").open) redrawMissing();
  } catch {
    // Nobody asked for this, and files can still be dropped on the window.
  }
  watching = false;
}
setInterval(lookForDownloads, 3000);

// Only what still helps: the file may have been added since it was found.
const waitingFor = (item) => {
  const mod = copyOf(item);
  if (isChosen(item)) return null;
  if (mod && (!isOther(item, mod) || (view.running && mod.enabled && !canSwap()))) return null;
  const file = getting.waiting.find((f) => f.id === item.id && !wasTried(f));
  // One wrong version for another would be no help.
  return file && !(mod && item.version && plainVersion(file.version) !== plainVersion(item.version)) ? file : null;
};
// A download of the same name that came later is another try.
const wasTried = (file) => getting.tried.has(file.path) && !(file.saved > getting.tried.get(file.path) && file.saved <= Date.now() / 1000);
// A newer download is what most people take first, and it wouldn't help.
const unfitting = (item, mod) => getting.waiting.find((f) => f.id === item.id && !wasTried(f) && item.version
  && ![item.version, mod.version].some((v) => plainVersion(v) === plainVersion(f.version)));
const waitingFiles = () => (canAddNow() ? [...new Set(getting.list.map(waitingFor).filter(Boolean).map((f) => f.path))] : []);

let opening = 0;
async function openToGet(item, byName = false) {
  // A second click of an impatient double click would open the next page.
  if (Date.now() - opening < 700) return;
  opening = Date.now();
  getting.note = "";
  const search = byName || !item.page || getting.closed.has(item.page);
  try {
    await (search ? invoke("find_on_nexus", { name: item.name }) : invoke("open_need_page", { page: item.page, files: true }));
    getting.opened.add(item.id);
    getting.opening ||= Date.now() / 1000;
  } catch (e) {
    getting.note = String(e);
  }
  redrawMissing();
}

const CLOSED = { staff: "Nexus Mods staff removed its page", review: "Nexus Mods staff closed its page while they look into it", gone: "its author closed its page" };

function openButton(item) {
  const search = !item.page || getting.closed.has(item.page);
  const open = button(`get ${item.id}`, "", () => openToGet(item), search ? "Search Nexus Mods" : "Open its page");
  open.setAttribute("aria-label", `${open.textContent}: ${item.name}`);
  if (search || !getting.misled.has(item.id)) return [open];
  const find = button(`find ${item.id}`, "", () => openToGet(item, true), "Search");
  find.setAttribute("aria-label", `Search Nexus Mods: ${item.name}`);
  return [find, open];
}

function missingRow(item) {
  const mod = copyOf(item);
  if (mod) return hereRow(item, mod);
  const file = waitingFor(item);
  const about = [item.version, item.by ? `${item.by} needs it, and it isn't on the list` : !item.page && "no link known", CLOSED[getting.closed.get(item.page)],
    file ? (item.version && plainVersion(file.version) !== plainVersion(item.version) ? `${file.version || "another version"} is downloaded` : "downloaded")
      : getting.opened.has(item.id) && "page opened"].filter(Boolean).join(", ");
  return el("li", "", icon(getting.closed.has(item.page) ? "warn" : "get"),
    el("span", "", item.name, about && el("small", "", about)), ...openButton(item));
}

function hereRow(item, mod) {
  const other = isOther(item, mod);
  const file = waitingFor(item);
  const unfit = other && !file && unfitting(item, mod);
  const twin = other && item.version && !getting.otherFiles.has(item.id)
    && view.mods.some((m) => m !== mod && m.id === item.id && !m.problem && plainVersion(m.version) === plainVersion(item.version));
  const about = !other ? versionOf(mod)
    : twin ? `You have ${mod.version || "another version"} and ${item.version}, and only one of them can be on. Remove ${mod.version || "the other one"} in the list of mods`
    : [getting.otherFiles.has(item.id) ? `You have ${mod.version || "it"}, too, but with other files than the others in the lobby`
      : `You have ${mod.version || "another version"}, the list has ${item.version}`, file && "downloaded", unfit && `and your download is ${unfit.version || "another one"}`].filter(Boolean).join(", ");
  const state = mod.enabled && view.partly.includes(item.id) ? "Partly on until a restart"
    : !getting.preset ? (mod.enabled ? "Added, on" : "Added, off")
    : !view.running ? "Added"
    : mod.enabled ? "On"
    : view.live_problem ? "Needs a restart"
    : queued(mod) ? "Waits"
    : lacksFor(mod).length ? `Needs ${named(lacksFor(mod).map(nameOf))}`
    : other ? "Off" : "Ready to load";
  return el("li", other ? "" : "got", icon(other ? "warn" : "tick"),
    el("span", "", mod.name, about && el("small", "", about)), el("span", "muted", state), ...(other ? openButton(item) : []));
}

// Several names in one sentence. A list can have hundreds.
const few = (names) => (names.length > 5 ? `${names.slice(0, 4).join(", ")} and ${names.length - 4} more` : named(names));
const areFew = (names, one, many) => `${few(names)} ${names.length === 1 ? one : many}`;

function gameText() {
  const left = toGet().length;
  const ready = toLoad().length;
  const closed = toGet().filter((i) => getting.closed.has(i.page)).map((i) => i.name);
  const other = getting.list.filter((i) => copyOf(i) && isOther(i, copyOf(i)) && !waitingFor(i) && !isChosen(i));
  const stays = toSwapClosed();
  const closing = stays.map((i) => i.name);
  const swap = otherOn().filter((i) => !isChosen(i) && !stays.includes(i));
  const there = swap.filter(waitingFor).map((i) => i.name);
  const wrong = swap.filter((i) => !waitingFor(i)).map((i) => i.name);
  const later = atClose().map((i) => i.name);
  const soon = queue.filter((q) => !q.closed);
  const restart = toRestart().map((i) => i.name);
  const mixed = places.fixed.map(([name]) => name);
  const extra = notListed().map((m) => m.name);
  // As long as pages have to be opened, nothing else is said, or nobody reads any of it. The rows and
  // buttons show the rest.
  const next = nextToGet();
  const atEnd = !next || getting.opened.has(next.id);
  return [
    view.live_problem && `Mods can't be loaded into this game. ${view.live_problem}`,
    left > closed.length && (view.adding ? howToGet()
      : view.live_problem ? "Close Defilade to add downloads."
      : "Downloads can't be added to this game, because this window was closed since you pressed Play. You can add them once Defilade is closed."),
    atEnd && closed.length && `${areFew(closed, "can't", "can't")} be downloaded any more. You can go on without ${closed.length === 1 ? "it" : "them"}, or ask the host to turn ${closed.length === 1 ? "it" : "them"} off.`,
    other.some((i) => !swap.includes(i)) && "In a lobby, everybody needs the same version of a mod. Earlier ones are often under Old files on its Files page. If yours is newer, the others can also update theirs.",
    there.length && (view.live_busy ? `The right ${there.length === 1 ? "version" : "versions"} of ${few(there)} can be added now, and ${there.length === 1 ? "goes" : "go"} in a little later. ${view.live_busy}`
      : `The right ${there.length === 1 ? "version" : "versions"} of ${few(there)} can go into the running game now, without a restart.`),
    wrong.length && `${areFew(wrong, "is", "are")} on, but not as in the list. Add the right ${wrong.length === 1 ? "one" : "ones"} here, and Defilade changes over without a restart. Earlier versions are often under Old files on a mod's Files page. If yours is newer, the others can also update theirs.`,
    view.live_busy && (soon.length || wrong.length) && !there.length && !ready && `That has to wait a moment. ${view.live_busy}`,
    closing.length && `${areFew(closing, "runs", "run")} already, so close Defilade before you add the right ${closing.length === 1 ? "one" : "ones"}.`,
    !atEnd ? "" : ready && view.live_busy ? `${count(ready, "mod")} can be loaded into the running game, but not right now. ${view.live_busy}`
      : ready && !loadsOther() && `${count(ready, "mod")} can be loaded into the running game now.`,
    soon.length && `${someOf(soon.map((q) => q.name))} ${soon.length === 1 ? "waits" : "wait"} for that.`,
    later.length && `${few(later)} can only be replaced once Defilade is closed. The new ${later.length === 1 ? "version goes" : "versions go"} in by ${later.length === 1 ? "itself" : "themselves"} then.`,
    !getting.list.length ? "No mods are on in this preset."
      : !left && !ready && !restart.length && !other.length && !there.length && !later.length && !soon.length && "All of them are on in the running game. Go back to Defilade.",
    atEnd && getting.unnamed && `The list isn't complete: ${count(getting.unnamed, "more mod is", "more mods are")} on for the others. Ask whoever leads the lobby for their own list: Preset, Copy for Discord.`,
    restart.length && `${areFew(restart, "needs", "need")} a restart: close Defilade, then come back to this window.`,
    atEnd && mixed.length && `${areFew(mixed, "changes", "change")} the same things as another mod. Restart before the match, so that they load in the same order as for the others.`,
    atEnd && places.to_start.length && `${few(places.to_start)} run in another order than for the others. Close this window and choose Put in order.`,
    atEnd && view.remains.length && `${few(view.remains)} left something behind in the game. Restart before the match.`,
    // One thing after the other.
    !canGet().length && lookedForAll() && !waitingFiles().length && extra.length && `You also have ${someOf(extra)} on, which ${extra.length === 1 ? "isn't" : "aren't"} on the list.`,
  ].filter(Boolean);
}

// Browsers can hold a file back until somebody says that they want to keep it.
const ASKS_MS = 60000;
// Nothing has come for a while, although a page is open.
const mayBeElsewhere = () => getting.opening > 0 && !getting.unfinished && !getting.tried.size && !getting.waiting.length && Date.now() / 1000 - getting.opening > 90;
const mayAsk = () => getting.unfinished > 0 && Date.now() - getting.since > ASKS_MS;
const howToGet = () => [
  "Choose the manual download on each mod's page. The file shows up here when it is in your Downloads folder, or drop it on this window.",
  getting.unfinished && `${count(getting.unfinished, "download is", "downloads are")} still running.`,
  // Only what came after a page was opened. Others have nothing to do with the list.
  getting.opening && getting.noMod?.saved >= getting.opening && `\nThere is no mod in ${getting.noMod.name}, or it is damaged. Try another file on the mod's page, or download it again.`,
  mayBeElsewhere() && "Has your browser saved it somewhere else? Press Choose files, and the manager looks in that folder, too, from then on.",
  mayAsk() && "If it doesn't get any further, look at the downloads in your browser. It may be asking whether to keep the file.",
].filter(Boolean).join(" ");

// Once exactly its mods run, that preset is the one in use. Otherwise Save would write them into the
// one before. Unsaved changes of that one stay where they are.
async function adoptIfAllRuns() {
  if (!getting.clean || !getting.preset || isInUse() || notListed().length || getting.list.some((i) => !copyOf(i)?.enabled)) return "";
  try {
    if (!(await invoke("preset_adopt", { name: getting.preset }))) return "";
    await refresh();
    const now = `${getting.preset} is the preset in use now.`;
    getting.note = `${getting.note} ${now}`.trim();
    return now;
  } catch {
    return ""; // Everything runs, and it can still be switched once the game is closed.
  }
}

// Ids of mods that went into or out of the game for a list, while the preset was as it was saved.
// The preset counts as changed since, but the player never meant to change it.
// With whether they were turned on. The player can still say no, so only what happened counts.
const borrowed = new Map();
const borrow = (mods, on) => { if (borrowed.size || !view.presets?.edited) for (const m of mods) borrowed.set(m.id, on); };
const isBorrowed = () => Boolean(view.presets?.edited) && view.mods.some((m) => borrowed.get(m.id) === m.enabled);
// Those that are still on, once the game is closed.
const stillOn = () => (isBorrowed() && !view.running ? view.mods.filter((m) => m.enabled && borrowed.get(m.id)) : []);

// Takes out what the list doesn't name.
async function takeOutOthers() {
  $("missing").close();
  borrow(notListed(), false);
  if (view.live_busy) await putInQueue(notListed(), false);
  else {
    const mods = await sureToTakeOut(notListed());
    if (mods.length) await inWindow(() => takeOutEach(mods));
    await adoptIfAllRuns();
  }
  showMissing();
}

async function inWindow(action) {
  let said = { text: "" };
  await run(async () => { said = await action(); });
  const text = said.text || $("message-text").textContent;
  // The order of the list only counts from then on.
  const inUse = await adoptIfAllRuns();
  let order = "";
  if (view.live && !view.live_busy) await run(async () => { order = await putInOrder(); });
  getting.note = [text, inUse, order].filter(Boolean).join(" ");
}

// The next one whose page wasn't opened yet, or the first again.
const nextToGet = () => {
  const get = new Set(canGet());
  const left = getting.shown.filter((i) => get.has(i));
  const wrong = getting.shown.find((i) => copyOf(i) && isOther(i, copyOf(i)) && !getting.closed.has(i.page) && !getting.opened.has(i.id) && !waitingFor(i) && !isChosen(i));
  // Those that are downloaded already come last.
  return left.find((i) => !getting.opened.has(i.id) && !waitingFor(i)) ?? wrong ?? left.find((i) => !waitingFor(i)) ?? left[0];
};
// Everything has been looked for. Until then, a restart or taking mods out would only distract.
const lookedForAll = () => [...canGet(), ...otherOn()].every((i) => getting.opened.has(i.id) || isChosen(i));
const isInUse = () => view.presets?.list.find((p) => p.current)?.name === getting.preset;

function listText() {
  const loads = view.extender === "installed";
  const left = toGet().length;
  const closed = toGet().filter((i) => getting.closed.has(i.page)).map((i) => i.name);
  const other = getting.list.some((i) => copyOf(i) && isOther(i, copyOf(i)));
  return [
    left > closed.length && howToGet(),
    closed.length && `${areFew(closed, "can't", "can't")} be downloaded any more. The rest works without ${closed.length === 1 ? "it" : "them"}, or ask whoever made the list for another one.`,
    other && "Some are here in another version than on the list. To play with others you need the same one. Nexus Mods often keeps earlier ones under Old files on the mod's Files page. If yours is newer, the others can also update theirs.",
    !left && !other && (getting.preset ? (isInUse() && loads ? "All of them are here. Press Play when you're ready." : "All of them are here.")
      : toTurnOn().length ? "All of them are here. New mods start off, so turn them on when you're ready." : "All of them are here and on."),
    !loads && !canGet().length && "Mods only load with DefiladeSE, which isn't ready yet. Close this window, then choose Get DefiladeSE.",
    getting.unnamed && `The list isn't complete: ${count(getting.unnamed, "more mod is", "more mods are")} on for the others.`,
    getting.preset && !isInUse() && `Defilade is closed now, so you can switch to ${getting.preset}. That turns off every mod that isn't on the list.`,
  ].filter(Boolean);
}

function drawMissing() {
  addNeeded();
  const left = canGet().length;
  const live = forRunning();
  const off = live ? toLoad().length : getting.preset ? 0 : toTurnOn().length;
  const files = waitingFiles();
  $("missing-title").textContent = plain(getting.title);
  $("missing-about").textContent = (live ? gameText() : listText()).map(plain).join("\n");
  $("missing-list").replaceChildren(...getting.shown.map(missingRow));
  $("missing-note").textContent = plain(getting.note);
  // Another version of a mod can be added too.
  const lacks = getting.list.some((i) => !copyOf(i) || (isOther(i, copyOf(i)) && !(live && copyOf(i).enabled && !canSwap())));
  $("missing-add").hidden = !lacks || !canAddNow();
  $("missing-found").hidden = !files.length;
  $("missing-found").textContent = `Add ${count(files.length, "download")}`;
  $("missing-use").hidden = view.running || !getting.preset || !view.presets || isInUse();
  $("missing-use").classList.toggle("primary", !left && !files.length);
  // Nothing left to press for what already waits.
  const allWait = (mods) => live && view.live_busy && mods.every(queued);
  $("missing-on").hidden = !off || allWait(toLoad());
  $("missing-on").disabled = view.running && !live;
  $("missing-on").textContent = live ? `Load ${count(off, "mod")}${view.live_busy ? " when possible" : loadsOther() ? " anyway" : " into the game"}` : `Turn on ${count(off, "mod")}`;
  // A page that was opened needs no second look, so what else can be done comes first then.
  const next = nextToGet();
  const fresh = Boolean(next) && !getting.opened.has(next.id);
  $("missing-on").classList.toggle("primary", !fresh && !files.length && !(live && loadsOther()));
  $("missing-out").hidden = !live || !view.live || Boolean(view.live_problem) || Boolean(left) || Boolean(files.length) || !lookedForAll() || !notListed().length || allWait(notListed());
  $("missing-out").textContent = `Take out ${count(notListed().length, "mod")} not on the list${view.live_busy ? " when possible" : ""}`;
  $("missing-next").hidden = !next;
  if (next) $("missing-next").textContent = !next.page ? "Search Nexus Mods" : getting.opened.has(next.id) ? "Open the page again" : getting.opened.size ? "Open next page" : "Open first page";
  $("missing-next").classList.toggle("primary", fresh && !files.length && !$("missing-on").matches(".primary:not([hidden])") && !$("missing-use").matches(".primary:not([hidden])"));
  $("missing-close").textContent = left ? "Later" : "Close";
  drawResume();
  dispatchEvent(new Event("missing-drawn"));
}

// Whoever uses only Enter gets to the button that comes next, instead of staying on one that has done
// its part. Never to the restart, which isn't among these.
let moved = 0;
function redrawMissing() {
  keepFocus(drawMissing);
  const at = document.activeElement;
  const next = document.querySelector("#missing .actions .primary:not([hidden])");
  if (!next || !["missing-next", "missing-found", "missing-on"].includes(at?.id) || at.matches(".primary")) return;
  next.focus();
  moved = Date.now();
}

// The way back into the window after Later, Escape or a wrong click.
function drawResume() {
  // One that runs in another version is still to get, too.
  const left = getting.list.length ? toGet().length + (forRunning() ? otherOn().filter((i) => !isChosen(i)).length : 0) : 0;
  const more = !left && getting.preset && (view.running ? toLoad().length : !isInUse());
  const busy = !left && !more ? "" : left ? `Get mods: ${left} left` : view.running ? `Load ${count(toLoad().length, "mod")}` : `Switch to ${getting.preset}`;
  $("get-link").hidden = !busy;
  $("get-link").textContent = plain(busy);
}

// The usual way of adding asks its questions in windows of its own, so this one steps aside.
async function addToMissing(getPaths) {
  $("missing").close();
  say("");
  const added = (await addMods(getPaths, pickListed, (mod) => otherOn().some((i) => i.id === mod.id))) ?? [];
  for (const m of added) {
    getting.otherFiles.delete(m.id);
    getting.tried.set(m.path, Date.now() / 1000);
  }
  const extra = added.filter((m) => !getting.list.some((i) => i.id === m.id)).map((m) => m.name);
  // The link in a list can be wrong, and a page can have files of several mods.
  const from = (name) => view.mods.find((m) => m.name === name)?.source?.mod_id;
  const misled = toGet().filter((i) => i.page && extra.some((name) => from(name) === i.page));
  for (const i of misled) getting.misled.add(i.id);
  // What the usual way says about turning mods on doesn't fit here, but its problems do.
  const failed = $("message").classList.contains("error") && $("message-text").textContent;
  getting.note = [
    failed,
    !failed && added.length && `Added ${someOf(added.map((m) => m.name))}.`,
    extra.length && `${areFew(extra, "isn't", "aren't")} on the list, so ${extra.length === 1 ? "it stays" : "they stay"} off.`,
    misled.length && `The page for ${few(misled.map((i) => i.name))} gave another mod. Look for another file there, or search for the name.`,
  ].filter(Boolean).join(" ");
  say("");
  getting.mark = ""; // Some files may not count any more.
  showMissing();
}

// Of several copies, the one in the list's version is what is needed, also if it is older than a
// copy that is here.
function pickListed(mods) {
  for (const { id, version } of getting.list) {
    const right = version && mods.find((m) => m.id === id && plainVersion(m.version) === plainVersion(version));
    const wrong = getting.otherFiles.has(id);
    if (right && (right.state !== "same" || wrong)) for (const m of mods) if (m.id === id) m.pick = m === right;
  }
}

// The host's list, once Defilade is closed.
async function usePreset() {
  $("missing").close();
  await checkFiles();
  const wanted = getting.list.map(copyOf).filter((m) => m && !m.enabled);
  if (!(await sureAbout(wanted, "Turn on"))) return showMissing();
  await run(async () => {
    for (const mod of wanted) if (unasked(checkOf(mod)).length) await trust(mod);
  });
  if ($("message").classList.contains("error")) return;
  await switchPreset(getting.preset);
  drawResume();
}

async function loadListed() {
  $("missing").close();
  await checkFiles();
  borrow(withNeeds(toLoad()).filter((m) => !m.enabled), true);
  if (view.live_busy) {
    await putInQueue(toLoad(), true);
    return showMissing();
  }
  const mods = withNeeds(toLoad()).filter((m) => !m.enabled);
  if (await sureAbout(mods, "Load")) await inWindow(() => loadEach(mods, false));
  await adoptIfAllRuns();
  showMissing();
}

$("missing-next").onclick = () => openToGet(nextToGet());
$("missing-found").onclick = () => {
  const paths = waitingFiles();
  addToMissing(async () => paths);
};
$("missing-use").onclick = usePreset;
$("get-link").onclick = showMissing;
$("missing-add").onclick = () => addToMissing(() => invoke("choose_mods", { folder: false }));
$("missing-on").onclick = async () => {
  if (forRunning()) return loadListed();
  $("missing").close();
  say("");
  await setMany(toTurnOn(), true);
  getting.note = $("message").classList.contains("error") ? $("message-text").textContent : "";
  if (toGet().length || toTurnOn().length) showMissing();
};
$("missing-out").onclick = takeOutOthers;
$("missing-close").onclick = () => $("missing").close();
$("missing").addEventListener("close", drawResume);
