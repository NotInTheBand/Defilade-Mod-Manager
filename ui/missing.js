// The window that lists mods to download, for a preset, a scenario or a lobby, and ticks them off
// as they are added. Loaded after main.js, which it builds on.

// `list` holds { id, name, version, page }, as it was when the window opened. `preset` is the name
// of a preset kept for later, if the list was pasted while the game ran, and `made` says whether
// that paste made it.
const nothingToGet = () => ({ title: "", list: [], opened: new Set(), note: "", preset: "", made: false,
  clean: false, // Whether the preset in use had no unsaved changes when this one was opened.
  partly: new Set(), remains: new Set(),
  otherFiles: new Set(), // Ids of mods whose version is right and files aren't, if the game says so.
  closed: new Map(), // Page numbers to why Nexus Mods doesn't offer them any more.
  waiting: [], unfinished: 0, mark: "" }); // What was found in the downloads folder.
let getting = nothingToGet();

// Two copies of a mod can be there. The one that is on counts.
const copyOf = (item) => view.mods.find((m) => m.id === item.id && !m.problem && m.enabled)
  ?? view.mods.find((m) => m.id === item.id && !m.problem);
const toGet = () => getting.list.filter((i) => !copyOf(i));
// What can still be downloaded, as far as anybody knows.
const canGet = () => toGet().filter((i) => !getting.closed.has(i.page));
const toTurnOn = () => canTurnOn(getting.list.map(copyOf).filter(Boolean));

function getMissing(title, list, preset = "", made = false) {
  closeMenus();
  const before = getting;
  getting = { ...nothingToGet(), title, list, preset, made, clean: !view.presets?.edited };
  // The next list of the same lobby: what is known about the running game still holds.
  if (preset && before.preset) for (const what of ["opened", "partly", "remains", "closed"]) getting[what] = before[what];
  showMissing();
  lookAtPages();
}

function getForPreset() {
  getMissing(`Get the mods for ${$("preset-name").textContent}`,
    gone().map((g) => ({ id: g.id, name: g.name, version: g.version, page: g.mod_id })));
}

// What a scenario or a lobby needs. A page number from a lobby can be wrong, so it says nothing
// more than which page to look at.
function getNeeds(title, needs) {
  getMissing(`Get the mods for ${title}`,
    missingOf(needs).map((n) => ({ id: n.id, name: n.name, version: "", page: n.page })));
}

// A list pasted while the game runs, such as the one of a lobby's host. The preset waits until the
// game is closed, and what is on the list can be loaded into the game.
function getForGame({ name, made }, mods) {
  getMissing(`Get the mods for ${name}`,
    mods.map((m) => ({ id: m.id, name: m.name, version: m.version, page: m.mod_id })), name, made);
}

// Another preset while the game runs, such as in a lobby. Its settings and its order wait until the game is closed.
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
  getMissing(`Use ${name} in the running game`, mods.map((m) => ({ id: m.id, name: m.name, version: m.version, page: m.mod_id })), name);
  getting.clean = clean;
  if (own_settings) getting.note = `${name} keeps settings of its own. They only come with it once Defilade is closed and you switch to it.`;
  drawMissing();
}

const forRunning = () => Boolean(getting.preset) && view.running;
const plainVersion = (v) => v.trim().toLowerCase().replace(/^v+/, "");
const isOther = (item, mod) => (Boolean(item.version) && plainVersion(item.version) !== plainVersion(mod.version)) || getting.otherFiles.has(item.id);
// Runs, but not as on the list. That needs another download, and Defilade closed.
const otherOn = () => getting.list.filter((i) => copyOf(i)?.enabled && isOther(i, copyOf(i)));
const toLoad = () => {
  if (view.live_problem) return [];
  const off = getting.list.filter((i) => copyOf(i) && !copyOf(i).enabled);
  const right = off.filter((i) => !isOther(i, copyOf(i)));
  // Another version doesn't count for the others, but whoever wants it can have it.
  return (right.length ? right : off).map(copyOf);
};
const loadsOther = () => toLoad().some((m) => getting.list.some((i) => i.id === m.id && isOther(i, m)));
// Runs only partly, which a running game can't change. Or nothing can be loaded into it.
const toRestart = () => getting.list.filter((i) => copyOf(i)
  && (copyOf(i).enabled ? getting.partly.has(i.id) : view.live_problem));
const notListed = () => view.mods.filter((m) => m.enabled && !getting.list.some((i) => i.id === m.id));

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
  if ($("missing").open) keepFocus(drawMissing);
}

// Downloads show up by themselves, ready to be added with one press.
let watching = false;
async function lookForDownloads() {
  if (watching || !$("missing").open || document.body.inert || document.querySelectorAll("dialog[open]").length > 1 || !canAddNow()) return;
  const mine = getting;
  const wanted = mine.list.filter((i) => !copyOf(i) || isOther(i, copyOf(i))).map(({ id, version }) => ({ id, version }));
  if (!wanted.length) return;
  watching = true;
  try {
    const { mark, files, unfinished } = await invoke("listed_downloads", { wanted, seen: mine.mark });
    const same = files === null && unfinished === mine.unfinished;
    Object.assign(mine, { mark, unfinished, waiting: files ?? mine.waiting });
    if (mine === getting && !same && $("missing").open) keepFocus(drawMissing);
  } catch {
    // Nobody asked for this, and files can still be dropped on the window.
  }
  watching = false;
}
setInterval(lookForDownloads, 3000);

// Only what still helps: the file may have been added since it was found.
const waitingFor = (item) => {
  const mod = copyOf(item);
  if (mod && (!isOther(item, mod) || (view.running && mod.enabled))) return null;
  return getting.waiting.find((f) => f.id === item.id) ?? null;
};
const waitingFiles = () => (canAddNow() ? [...new Set(getting.list.map(waitingFor).filter(Boolean).map((f) => f.path))] : []);

let opening = 0;
async function openToGet(item) {
  // A second click of an impatient double click would open the next page.
  if (Date.now() - opening < 700) return;
  opening = Date.now();
  getting.note = "";
  const search = !item.page || getting.closed.has(item.page);
  try {
    await (search ? invoke("find_on_nexus", { name: item.name }) : invoke("open_need_page", { page: item.page, files: true }));
    getting.opened.add(item.id);
  } catch (e) {
    getting.note = String(e);
  }
  keepFocus(drawMissing);
}

const CLOSED = { staff: "Nexus Mods staff removed its page", review: "Nexus Mods staff closed its page while they look into it", gone: "its author closed its page" };

function openButton(item) {
  const search = !item.page || getting.closed.has(item.page);
  const open = button(`get ${item.id}`, "", () => openToGet(item), search ? "Search Nexus Mods" : "Open its page");
  open.setAttribute("aria-label", `${open.textContent}: ${item.name}`);
  return open;
}

function missingRow(item) {
  const mod = copyOf(item);
  if (mod) return hereRow(item, mod);
  const file = waitingFor(item);
  const about = [item.version, !item.page && "no link known", CLOSED[getting.closed.get(item.page)],
    file ? (item.version && plainVersion(file.version) !== plainVersion(item.version) ? `${file.version || "another version"} is downloaded` : "downloaded")
      : getting.opened.has(item.id) && "page opened"].filter(Boolean).join(", ");
  return el("li", "", icon(getting.closed.has(item.page) ? "warn" : "get"),
    el("span", "", item.name, about && el("small", "", about)), openButton(item));
}

function hereRow(item, mod) {
  const other = isOther(item, mod);
  const file = waitingFor(item);
  const about = !other ? versionOf(mod)
    : [getting.otherFiles.has(item.id) ? `You have ${mod.version || "it"}, too, but with other files than the others in the lobby`
      : `You have ${mod.version || "another version"}, the list has ${item.version}`, file && "downloaded"].filter(Boolean).join(", ");
  const state = getting.partly.has(item.id) ? "Partly on until a restart"
    : !getting.preset ? (mod.enabled ? "Added, on" : "Added, off")
    : !view.running ? "Added"
    : mod.enabled ? "On"
    : view.live_problem ? "Needs a restart"
    : other ? "Off" : "Ready to load";
  return el("li", other ? "" : "got", icon(other ? "warn" : "tick"),
    el("span", "", mod.name, about && el("small", "", about)), el("span", "muted", state), other && openButton(item));
}

// Several names in one sentence.
const areFew = (names, one, many) => `${named(names)} ${names.length === 1 ? one : many}`;

function gameText() {
  const left = toGet().length;
  const ready = toLoad().length;
  const closed = toGet().filter((i) => getting.closed.has(i.page)).map((i) => i.name);
  const other = getting.list.filter((i) => copyOf(i) && isOther(i, copyOf(i)));
  const running = otherOn().map((i) => i.name);
  const restart = toRestart().map((i) => i.name);
  const mixed = outOfOrder().map((m) => m.name);
  const extra = notListed().map((m) => m.name);
  return [
    view.live_problem && `Mods can't be loaded into this game. ${view.live_problem}`,
    left > closed.length && (view.adding ? howToGet()
      : view.live_problem ? "Close Defilade to add downloads."
      : "Downloads can't be added to this game, because this window was closed since you pressed Play. You can add them once Defilade is closed."),
    closed.length && `${areFew(closed, "can't", "can't")} be downloaded any more. You can go on without ${closed.length === 1 ? "it" : "them"}, or ask the host to turn ${closed.length === 1 ? "it" : "them"} off.`,
    other.length && "In a lobby, everybody needs the same version of a mod. Nexus Mods often keeps earlier ones under Old files on the mod's Files page.",
    running.length && `${areFew(running, "runs", "run")} already, so close Defilade before you add the right one.`,
    ready && !loadsOther() && `${count(ready, "mod")} can be loaded into the running game now.`,
    !getting.list.length ? "No mods are on in this preset."
      : !left && !ready && !restart.length && !other.length && "All of them are on in the running game. Go back to Defilade.",
    restart.length && `${areFew(restart, "needs", "need")} a restart: close Defilade, then come back to this window.`,
    mixed.length && `${areFew(mixed, "changes", "change")} the same things as another mod. Restart before the match, so that they load in the same order as for the others.`,
    getting.remains.size && `${named([...getting.remains])} left something behind in the game. Restart before the match.`,
    // One thing after the other.
    !canGet().length && extra.length && `You also have ${someOf(extra)} on, which ${extra.length === 1 ? "isn't" : "aren't"} on the list.`,
  ].filter(Boolean);
}

const howToGet = () => [
  "Download each mod from its page. It shows up here when it is in your Downloads folder, or drop the files on this window.",
  getting.unfinished && `${count(getting.unfinished, "download is", "downloads are")} still running.`,
].filter(Boolean).join(" ");

// Once exactly its mods run, that preset is the one in use. Otherwise Save would write them into the
// one before. Unsaved changes of that one stay where they are.
async function adopted() {
  if (!getting.clean || !forRunning() || isInUse() || notListed().length || getting.list.some((i) => !copyOf(i)?.enabled)) return "";
  try {
    if (!(await invoke("preset_adopt", { name: getting.preset }))) return "";
    await refresh();
    return `${getting.preset} is the preset in use now.`;
  } catch {
    return ""; // Everything runs, and it can still be switched once the game is closed.
  }
}

// Takes out what the list doesn't name. The game refuses a mod that another one still needs, so
// those get another try once the other one is out.
async function takeOutOthers() {
  $("missing").close();
  let waiting = notListed();
  let failed = [];
  let done = 0;
  await run(async () => {
    for (let before = -1; waiting.length && done > before;) {
      before = done;
      failed = [];
      const again = [];
      for (const mod of waiting) {
        say(`Taking out ${mod.name}…`);
        try {
          if ((await invoke("take_out", { key: keyOf(mod) })).length) getting.remains.add(mod.name);
          done++;
        } catch (e) {
          failed.push(String(e));
          again.push(mod);
        }
      }
      waiting = again;
    }
  });
  getting.note = [done && `Took ${count(done, "mod")} out of the game.`, ...failed, await adopted()].filter(Boolean).join(" ");
  showMissing();
}

// The next one whose page wasn't opened yet, or the first again.
const nextToGet = () => canGet().find((i) => !getting.opened.has(i.id)) ?? canGet()[0];
const isInUse = () => view.presets?.list.find((p) => p.current)?.name === getting.preset;

function listText() {
  const left = toGet().length;
  const closed = toGet().filter((i) => getting.closed.has(i.page)).map((i) => i.name);
  const other = getting.list.some((i) => copyOf(i) && isOther(i, copyOf(i)));
  return [
    left > closed.length && howToGet(),
    closed.length && `${areFew(closed, "can't", "can't")} be downloaded any more. The rest works without ${closed.length === 1 ? "it" : "them"}, or ask whoever made the list for another one.`,
    other && "Some are here in another version than on the list. To play with others you need the same one. Nexus Mods often keeps earlier ones under Old files on the mod's Files page.",
    !left && !other && (getting.preset ? (isInUse() ? "All of them are here. Press Play when you're ready." : "All of them are here.")
      : toTurnOn().length ? "All of them are here. New mods start off, so turn them on when you're ready." : "All of them are here and on."),
    getting.preset && !isInUse() && `Defilade is closed now, so you can switch to ${getting.preset}. That turns off every mod that isn't on the list.`,
  ].filter(Boolean);
}

function drawMissing() {
  const left = canGet().length;
  const live = forRunning();
  const off = live ? toLoad().length : getting.preset ? 0 : toTurnOn().length;
  const files = waitingFiles();
  $("missing-title").textContent = plain(getting.title);
  $("missing-about").textContent = (live ? gameText() : listText()).map(plain).join("\n");
  $("missing-list").replaceChildren(...getting.list.map(missingRow));
  $("missing-note").textContent = plain(getting.note);
  // Another version of a mod can be added too.
  const lacks = getting.list.some((i) => !copyOf(i) || (isOther(i, copyOf(i)) && !(live && copyOf(i).enabled)));
  $("missing-add").hidden = !lacks || !canAddNow();
  $("missing-found").hidden = !files.length;
  $("missing-found").textContent = `Add ${count(files.length, "download")}`;
  $("missing-use").hidden = view.running || !getting.preset || !view.presets || isInUse();
  $("missing-use").classList.toggle("primary", !left && !files.length);
  $("missing-on").hidden = !off;
  $("missing-on").disabled = view.running && !live;
  $("missing-on").textContent = live ? `Load ${count(off, "mod")}${loadsOther() ? " anyway" : " into the game"}` : `Turn on ${count(off, "mod")}`;
  // A page that was opened needs no second look, so what else can be done comes first then.
  const fresh = canGet().some((i) => !getting.opened.has(i.id));
  $("missing-on").classList.toggle("primary", !fresh && !files.length && !(live && loadsOther()));
  $("missing-out").hidden = !live || !view.live || Boolean(view.live_problem) || Boolean(left) || !notListed().length;
  $("missing-out").textContent = `Take out ${count(notListed().length, "mod")} not on the list`;
  $("missing-next").hidden = !left;
  $("missing-next").textContent = !fresh ? "Open a page again" : getting.opened.size ? "Open next page" : "Open first page";
  $("missing-next").classList.toggle("primary", fresh && !files.length);
  $("missing-close").textContent = left ? "Later" : "Close";
  drawResume();
  dispatchEvent(new Event("missing-drawn"));
}

// The way back into the window after Later, Escape or a wrong click.
function drawResume() {
  const left = getting.list.length ? toGet().length : 0;
  const more = !left && getting.preset && (view.running ? toLoad().length : !isInUse());
  const busy = !left && !more ? "" : left ? `Get mods: ${left} left` : view.running ? `Load ${count(toLoad().length, "mod")}` : `Switch to ${getting.preset}`;
  $("get-link").hidden = !busy;
  $("get-link").textContent = plain(busy);
}

// The usual way of adding asks its questions in windows of its own, so this one steps aside.
async function addToMissing(getPaths) {
  $("missing").close();
  say("");
  const added = (await addMods(getPaths, pickListed)) ?? [];
  for (const m of added) getting.otherFiles.delete(m.id);
  const extra = added.filter((m) => !getting.list.some((i) => i.id === m.id)).map((m) => m.name);
  // What the usual way says about turning mods on doesn't fit here, but its problems do.
  const failed = $("message").classList.contains("error") && $("message-text").textContent;
  getting.note = [
    failed,
    !failed && added.length && `Added ${someOf(added.map((m) => m.name))}.`,
    extra.length && `${areFew(extra, "isn't", "aren't")} on the list, so ${extra.length === 1 ? "it stays" : "they stay"} off.`,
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
    if (right && right.state !== "same") for (const m of mods) if (m.id === id) m.pick = m === right;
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

// One after the other, and what a mod needs before the mod itself.
async function loadListed() {
  $("missing").close();
  await checkFiles();
  let waiting = withNeeds(toLoad()).filter((m) => !m.enabled);
  if (!(await sureAbout(waiting, "Load"))) return showMissing();
  const failed = [];
  let done = 0;
  await run(async () => {
    while (waiting.length) {
      const next = waiting.find((m) => !m.missing.some((id) => waiting.some((o) => o.id === id && o !== m))) ?? waiting[0];
      waiting = waiting.filter((m) => m !== next);
      say(`Loading ${next.name}…`);
      try {
        if (unasked(checkOf(next)).length) await trust(next);
        if (await invoke("load_now", { key: keyOf(next) })) getting.partly.add(next.id);
        late.add(next.id);
        done++;
      } catch (e) {
        failed.push(String(e));
      }
    }
  });
  getting.note = [done && `Loaded ${count(done, "mod")} into the game.`, ...failed, await adopted()].filter(Boolean).join(" ");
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
