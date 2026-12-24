// The window that lists mods to download, for a preset, a scenario or a lobby, and ticks them off
// as they are added. Loaded after main.js, which it builds on.

// `list` holds { id, name, version, linked, open }, as it was when the window opened.
// `preset` is the name of a preset kept for later, if the list was pasted while the game ran.
let getting = { title: "", list: [], opened: new Set(), note: "", preset: "" };

const gotten = (item) => view.mods.find((m) => m.id === item.id && !m.problem);
const toGet = () => getting.list.filter((i) => !gotten(i));
const toTurnOn = () => canTurnOn(getting.list.map(gotten).filter(Boolean));

function getMissing(title, list, preset = "") {
  closeMenus();
  getting = { title, list, opened: new Set(), note: "", preset };
  showMissing();
}

function getForPreset() {
  const list = gone().map((g) => ({ id: g.id, name: g.name, version: g.version, linked: g.mod_id != null,
    open: () => (g.mod_id != null ? invoke("open_gone_page", { id: g.id }) : invoke("open_page", { page: "mods" })) }));
  getMissing(`Get the mods for ${$("preset-name").textContent}`, list);
}

// What a scenario or a lobby needs. A page number from a lobby can be wrong, so it says nothing
// more than which page to look at.
function getNeeds(title, needs) {
  const list = missingOf(needs).map((n) => ({ id: n.id, name: n.name, version: "", linked: Boolean(n.page),
    open: () => (n.page ? invoke("open_need_page", { page: n.page }) : invoke("open_page", { page: "mods" })) }));
  getMissing(`Get the mods for ${title}`, list);
}

// A list pasted while the game runs, such as the one of a lobby's host. The preset waits until the
// game is closed, and what is on the list can be loaded into the game.
function getForGame(preset, mods) {
  const list = mods.map((m) => ({ id: m.id, name: m.name, version: m.version, linked: m.mod_id != null,
    open: () => (m.mod_id != null ? invoke("open_need_page", { page: m.mod_id }) : invoke("open_page", { page: "mods" })) }));
  getMissing(`Get the mods for ${preset}`, list, preset);
}

const forRunning = () => Boolean(getting.preset) && view.running;
const plainVersion = (v) => v.trim().toLowerCase().replace(/^v+/, "");
const isOther = (item, mod) => Boolean(item.version) && plainVersion(item.version) !== plainVersion(mod.version);
// Two copies of a mod can be there. The one that is on counts.
const copyOf = (item) => view.mods.find((m) => m.id === item.id && !m.problem && m.enabled) ?? gotten(item);
const toLoad = () => (view.live_problem ? [] : getting.list.map(copyOf).filter((m) => m && !m.enabled));
// Runs in another version, or only partly. A running game can't change that. Or nothing can be loaded into it.
const toRestart = () => getting.list.filter((i) => copyOf(i)
  && (copyOf(i).enabled ? isOther(i, copyOf(i)) || view.partly.includes(i.id) : view.live_problem));
const notListed = () => view.mods.filter((m) => m.enabled && !getting.list.some((i) => i.id === m.id));

function showMissing() {
  drawMissing();
  if (!$("missing").open) $("missing").showModal();
  $("missing-next").focus();
}

async function openToGet(item) {
  getting.note = "";
  try {
    await item.open();
    getting.opened.add(item.id);
  } catch (e) {
    getting.note = String(e);
  }
  keepFocus(drawMissing);
}

function missingRow(item) {
  const mod = copyOf(item);
  if (mod && getting.preset) return gameRow(item, mod);
  const about = [mod ? versionOf(mod) : item.version, !mod && !item.linked && "no link known", !mod && getting.opened.has(item.id) && "page opened"].filter(Boolean).join(", ");
  const open = !mod && button(`get ${item.id}`, "", () => openToGet(item), item.linked ? "Open its page" : "Search Nexus Mods");
  if (open) open.setAttribute("aria-label", `${open.textContent}: ${item.name}`);
  return el("li", mod ? "got" : "", icon(mod ? "tick" : "get"),
    el("span", "", mod?.name ?? item.name, about && el("small", "", about)),
    open || el("span", "muted", mod.enabled ? "Added, on" : "Added, off"));
}

function gameRow(item, mod) {
  const other = isOther(item, mod);
  const about = other ? `You have ${mod.version || "another version"}, the list has ${item.version}` : versionOf(mod);
  const state = mod.enabled && view.partly.includes(item.id) ? "Partly on until a restart"
    : !view.running ? "Added"
    : mod.enabled ? (other ? "Needs a restart" : "On")
    : view.live_problem ? "Needs a restart" : "Ready to load";
  const open = other && button(`get ${item.id}`, "", () => openToGet(item), item.linked ? "Open its page" : "Search Nexus Mods");
  if (open) open.setAttribute("aria-label", `${open.textContent}: ${item.name}`);
  return el("li", other ? "" : "got", icon(other ? "warn" : "tick"),
    el("span", "", mod.name, about && el("small", "", about)), el("span", "muted", state), open);
}

function gameText(left, ready) {
  const restart = toRestart().map((i) => i.name);
  const mixed = outOfOrder().map((m) => m.name);
  const extra = notListed().map((m) => m.name);
  return [
    view.live_problem && `Mods can't be loaded into this game. ${view.live_problem}`,
    left && (view.adding ? "Download each mod from its page, then drop all the files on this window."
      : view.live_problem ? "Close Defilade to add downloads."
      : "Downloads can't be added to this game, because this window was closed since you pressed Play. You can add them once Defilade is closed."),
    ready && (view.live_busy ? `${count(ready, "mod")} can be loaded into the running game, but not right now. ${view.live_busy}`
      : `${count(ready, "mod")} can be loaded into the running game now.`),
    queue.length && `${someOf(queue.map((q) => q.name))} ${queue.length === 1 ? "waits" : "wait"} for that. Keep the manager open.`,
    !left && !ready && !restart.length && "All of them are on in the running game.",
    restart.length && `${named(restart)} ${restart.length === 1 ? "needs" : "need"} a restart: close Defilade, choose the preset ${getting.preset} and press Play.`,
    mixed.length && `${named(mixed)} ${mixed.length === 1 ? "changes" : "change"} the same things as another mod. Restart before the match, so that they load in the same order as for the others.`,
    view.remains.length && `${named(view.remains)} left something behind in the game. Restart before the match.`,
    extra.length && `You also have ${someOf(extra)} on, which ${extra.length === 1 ? "isn't" : "aren't"} on the list.`,
  ].filter(Boolean);
}

// Takes out what the list doesn't name.
async function takeOutOthers() {
  $("missing").close();
  if (view.live_busy) await putInQueue(notListed(), false);
  else {
    const mods = await sureToTakeOut(notListed());
    if (mods.length) await inWindow(() => takeOutEach(mods));
  }
  showMissing();
}

async function inWindow(action) {
  let said = { text: "" };
  await run(async () => { said = await action(); });
  getting.note = said.text || $("message-text").textContent;
}

// The next one whose page wasn't opened yet, or the first again.
const nextToGet = () => toGet().find((i) => !getting.opened.has(i.id)) ?? toGet()[0];

function drawMissing() {
  const left = toGet().length;
  const live = forRunning();
  const off = live ? toLoad().length : getting.preset ? 0 : toTurnOn().length;
  $("missing-title").textContent = plain(getting.title);
  $("missing-about").textContent = live ? gameText(left, off).map(plain).join("\n")
    : getting.preset && !left ? plain(`All of them are here. Choose the preset ${getting.preset} to use them.`)
    : left
    ? "Download each mod from its page, then drop all the files on this window. They are ticked off as they are added."
    : off ? "All of them are here. New mods start off, so turn them on when you're ready." : "All of them are here and on.";
  $("missing-list").replaceChildren(...getting.list.map(missingRow));
  $("missing-note").textContent = plain(getting.note);
  // Another version of a mod that is off can be added too.
  $("missing-add").hidden = live ? !view.adding || (!left && !toLoad().length) : !left;
  $("missing-add").disabled = view.running && !view.adding;
  // Nothing left to press for what already waits.
  const allWait = (mods) => live && view.live_busy && mods.every(queued);
  $("missing-on").hidden = !off || allWait(toLoad());
  $("missing-on").disabled = view.running && !live;
  $("missing-on").textContent = live ? `Load ${count(off, "mod")} ${view.live_busy ? "when possible" : "into the game"}` : `Turn on ${count(off, "mod")}`;
  $("missing-on").classList.toggle("primary", !left);
  $("missing-out").hidden = !live || !view.live || Boolean(view.live_problem) || !notListed().length || allWait(notListed());
  $("missing-out").textContent = `Take out ${count(notListed().length, "mod")} not on the list${view.live_busy ? " when possible" : ""}`;
  $("missing-next").hidden = !left;
  $("missing-next").textContent = getting.opened.size ? "Open next page" : "Open first page";
  $("missing-close").textContent = left ? "Later" : "Close";
  dispatchEvent(new Event("missing-drawn"));
}

// The usual way of adding asks its questions in windows of its own, so this one steps aside.
async function addToMissing(getPaths) {
  $("missing").close();
  say("");
  await addMods(getPaths);
  getting.note = $("message-text").textContent;
  showMissing();
}

async function loadListed() {
  $("missing").close();
  await checkFiles();
  if (view.live_busy) {
    await putInQueue(toLoad(), true);
    return showMissing();
  }
  const mods = withNeeds(toLoad()).filter((m) => !m.enabled);
  if (await sureAbout(mods, "Load")) await inWindow(() => loadEach(mods));
  showMissing();
}

$("missing-next").onclick = () => openToGet(nextToGet());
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
