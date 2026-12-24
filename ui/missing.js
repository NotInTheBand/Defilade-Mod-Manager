// The window that lists mods to download, for a preset, a scenario or a lobby, and ticks them off
// as they are added. Loaded after main.js, which it builds on.

// `list` holds { id, name, version, page }, as it was when the window opened. `preset` is the name
// of a preset kept for later, if the list was pasted while the game ran, and `made` says whether
// that paste made it. `unnamed` is how many mods should be on the list but aren't.
const nothingToGet = () => ({ title: "", list: [], shown: [], opened: new Set(), note: "", preset: "", made: false, unnamed: 0,
  partly: new Set(), remains: new Set(),
  otherFiles: new Set(), // Ids of mods whose version is right and files aren't, if the game says so.
  stuck: new Set(), // Ids of mods that the game didn't let go.
  tried: new Set(), // Files that were added already.
  misled: new Set(), // Ids of mods whose page gave another mod.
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

function getMissing(title, list, preset = "", made = false, unnamed = 0) {
  closeMenus();
  const before = getting;
  getting = { ...nothingToGet(), title, list, preset, made, unnamed };
  // The next list of the same lobby: what is known about the running game still holds.
  if (preset && before.preset) for (const what of ["opened", "partly", "remains", "closed"]) getting[what] = before[what];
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
  if (!e.repeat && Date.now() - begun > 400) return;
  if (what === "keydown" && !["Enter", " "].includes(e.key)) return;
  e.preventDefault();
  e.stopPropagation();
}, true);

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
function getForGame({ name, made }, mods, unnamed = 0) {
  getMissing(`Get the mods for ${name}`,
    mods.map((m) => ({ id: m.id, name: m.name, version: m.version, page: m.mod_id })), name, made, unnamed);
}

const forRunning = () => Boolean(getting.preset) && view.running;
const plainVersion = (v) => v.trim().toLowerCase().replace(/^v+/, "");
const isOther = (item, mod) => (Boolean(item.version) && plainVersion(item.version) !== plainVersion(mod.version)) || getting.otherFiles.has(item.id);
// Runs, but not as on the list. That needs another download.
const otherOn = () => getting.list.filter((i) => copyOf(i)?.enabled && isOther(i, copyOf(i)));
// The game lets go of the wrong one, and loads the right one in its place.
const canSwap = () => forRunning() && view.adding && view.live && !view.live_problem;
// Those that only a closed game lets go.
const toSwapClosed = () => otherOn().filter((i) => !canSwap() || getting.stuck.has(i.id));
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
// Nobody can say that of a list with something missing.
const notListed = () => (getting.unnamed ? [] : view.mods).filter((m) => m.enabled && !getting.list.some((i) => i.id === m.id));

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
  const wanted = mine.list.filter((i) => !copyOf(i) || isOther(i, copyOf(i))).map(({ id, version }) => ({ id, version, other_files: mine.otherFiles.has(id) }));
  if (!wanted.length) return;
  watching = true;
  try {
    const { mark, files, unfinished } = await invoke("listed_downloads", { wanted, seen: mine.mark });
    const same = unfinished === mine.unfinished && (files === null || JSON.stringify(files) === JSON.stringify(mine.waiting));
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
  if (mod && (!isOther(item, mod) || (view.running && mod.enabled && !canSwap()))) return null;
  const file = getting.waiting.find((f) => f.id === item.id && !getting.tried.has(f.path));
  // One wrong version for another would be no help.
  return file && !(mod && item.version && plainVersion(file.version) !== plainVersion(item.version)) ? file : null;
};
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
  if (search || !getting.misled.has(item.id)) return [open];
  const find = button(`find ${item.id}`, "", () => openToGet(item, true), "Search");
  find.setAttribute("aria-label", `Search Nexus Mods: ${item.name}`);
  return [find, open];
}

function missingRow(item) {
  const mod = copyOf(item);
  if (mod) return hereRow(item, mod);
  const file = waitingFor(item);
  const about = [item.version, !item.page && "no link known", CLOSED[getting.closed.get(item.page)],
    file ? (item.version && plainVersion(file.version) !== plainVersion(item.version) ? `${file.version || "another version"} is downloaded` : "downloaded")
      : getting.opened.has(item.id) && "page opened"].filter(Boolean).join(", ");
  return el("li", "", icon(getting.closed.has(item.page) ? "warn" : "get"),
    el("span", "", item.name, about && el("small", "", about)), ...openButton(item));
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
    el("span", "", mod.name, about && el("small", "", about)), el("span", "muted", state), ...(other ? openButton(item) : []));
}

// Several names in one sentence.
const areFew = (names, one, many) => `${named(names)} ${names.length === 1 ? one : many}`;

function gameText() {
  const left = toGet().length;
  const ready = toLoad().length;
  const closed = toGet().filter((i) => getting.closed.has(i.page)).map((i) => i.name);
  const other = getting.list.filter((i) => copyOf(i) && isOther(i, copyOf(i)) && !waitingFor(i));
  const closing = toSwapClosed().map((i) => i.name);
  const swap = otherOn().filter((i) => !toSwapClosed().includes(i));
  const there = swap.filter(waitingFor).map((i) => i.name);
  const wrong = swap.filter((i) => !waitingFor(i)).map((i) => i.name);
  const restart = toRestart().map((i) => i.name);
  const mixed = outOfOrder().map((m) => m.name);
  const extra = notListed().map((m) => m.name);
  return [
    view.live_problem && `Mods can't be loaded into this game. ${view.live_problem}`,
    left > closed.length && (view.adding ? howToGet()
      : view.live_problem ? "Close Defilade to add downloads."
      : "Downloads can't be added to this game, because this window was closed since you pressed Play. You can add them once Defilade is closed."),
    closed.length && `${areFew(closed, "can't", "can't")} be downloaded any more. You can go on without ${closed.length === 1 ? "it" : "them"}, or ask the host to turn ${closed.length === 1 ? "it" : "them"} off.`,
    other.length && "In a lobby, everybody needs the same version of a mod. Earlier ones are often under Old files on its Files page.",
    there.length && `The other ${there.length === 1 ? "version" : "versions"} of ${named(there)} can go into the running game now, without a restart.`,
    wrong.length && `${areFew(wrong, "is", "are")} on, but not as in the list. Once you add the right ${wrong.length === 1 ? "one" : "ones"} here, Defilade changes over without a restart.`,
    closing.length && `${areFew(closing, "runs", "run")} already, so close Defilade before you add the right ${closing.length === 1 ? "one" : "ones"}.`,
    ready && !loadsOther() && `${count(ready, "mod")} can be loaded into the running game now.`,
    !left && !ready && !restart.length && !other.length && !there.length && "All of them are on in the running game. Go back to Defilade.",
    getting.unnamed && `The list isn't complete: ${count(getting.unnamed, "more mod is", "more mods are")} on for the others. Ask whoever leads the lobby for their own list: Preset, Copy for Discord.`,
    restart.length && `${areFew(restart, "needs", "need")} a restart: close Defilade, then come back to this window.`,
    mixed.length && `${areFew(mixed, "changes", "change")} the same things as another mod. Restart before the match, so that they load in the same order as for the others.`,
    getting.remains.size && `${named([...getting.remains])} left something behind in the game. Restart before the match.`,
    // One thing after the other.
    !canGet().length && lookedForAll() && !waitingFiles().length && extra.length && `You also have ${someOf(extra)} on, which ${extra.length === 1 ? "isn't" : "aren't"} on the list.`,
  ].filter(Boolean);
}

const howToGet = () => [
  "Download each mod from its page. It shows up here when it is in your Downloads folder, or drop the files on this window.",
  getting.unfinished && `${count(getting.unfinished, "download is", "downloads are")} still running.`,
].filter(Boolean).join(" ");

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
  getting.note = [done && `Took ${count(done, "mod")} out of the game.`, ...failed].filter(Boolean).join(" ");
  showMissing();
}

// The next one whose page wasn't opened yet, or the first again.
const nextToGet = () => {
  const left = getting.shown.filter((i) => canGet().includes(i));
  const wrong = getting.shown.find((i) => copyOf(i) && isOther(i, copyOf(i)) && !getting.closed.has(i.page) && !getting.opened.has(i.id) && !waitingFor(i));
  // Those that are downloaded already come last.
  return left.find((i) => !getting.opened.has(i.id) && !waitingFor(i)) ?? wrong ?? left.find((i) => !waitingFor(i)) ?? left[0];
};
// Everything has been looked for. Until then, a restart or taking mods out would only distract.
const lookedForAll = () => [...canGet(), ...otherOn()].every((i) => getting.opened.has(i.id));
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
    getting.unnamed && `The list isn't complete: ${count(getting.unnamed, "more mod is", "more mods are")} on for the others.`,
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
  $("missing-list").replaceChildren(...getting.shown.map(missingRow));
  $("missing-note").textContent = plain(getting.note);
  // Another version of a mod can be added too.
  const lacks = getting.list.some((i) => !copyOf(i) || (isOther(i, copyOf(i)) && !(live && copyOf(i).enabled && !canSwap())));
  $("missing-add").hidden = !lacks || !canAddNow();
  $("missing-found").hidden = !files.length;
  $("missing-found").textContent = `Add ${count(files.length, "download")}`;
  $("missing-use").hidden = view.running || !getting.preset || !view.presets || isInUse();
  $("missing-use").classList.toggle("primary", !left && !files.length);
  $("missing-on").hidden = !off;
  $("missing-on").disabled = view.running && !live;
  $("missing-on").textContent = live ? `Load ${count(off, "mod")}${loadsOther() ? " anyway" : " into the game"}` : `Turn on ${count(off, "mod")}`;
  $("missing-on").classList.toggle("primary", !left && !files.length && !(live && loadsOther()));
  $("missing-out").hidden = !live || !view.live || Boolean(view.live_problem) || Boolean(left) || Boolean(files.length) || !lookedForAll() || !notListed().length;
  $("missing-out").textContent = `Take out ${count(notListed().length, "mod")} not on the list`;
  const next = nextToGet();
  $("missing-next").hidden = !next;
  if (next) $("missing-next").textContent = !next.page ? "Search Nexus Mods" : getting.opened.has(next.id) ? "Open the page again" : getting.opened.size ? "Open next page" : "Open first page";
  $("missing-next").classList.toggle("primary", Boolean(next) && !getting.opened.has(next.id) && !files.length && !$("missing-on").matches(".primary:not([hidden])") && !$("missing-use").matches(".primary:not([hidden])"));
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
  const out = [];
  const added = (await addMods(getPaths, pickListed, (picks) => letGo(picks, out))) ?? [];
  for (const m of added) {
    getting.otherFiles.delete(m.id);
    getting.tried.add(m.path);
  }
  const extra = added.filter((m) => !getting.list.some((i) => i.id === m.id)).map((m) => m.name);
  // The link in a list can be wrong, and a page can have files of several mods.
  const from = (name) => view.mods.find((m) => m.name === name)?.source?.mod_id;
  const misled = toGet().filter((i) => i.page && extra.some((name) => from(name) === i.page));
  for (const i of misled) getting.misled.add(i.id);
  // What the usual way says about turning mods on doesn't fit here, but its problems do.
  const failed = $("message").classList.contains("error") && $("message-text").textContent;
  // Also the old one, if the new one couldn't be added.
  const stays = await putIn(out);
  getting.note = [
    failed, ...stays,
    failed && out.length > 0 && !stays.length && `${areFew(out.map((id) => view.mods.find((m) => m.id === id)?.name ?? id), "is", "are")} on again as before.`,
    !failed && added.length && `Added ${someOf(added.map((m) => m.name))}.`,
    extra.length && `${areFew(extra, "isn't", "aren't")} on the list, so ${extra.length === 1 ? "it stays" : "they stay"} off.`,
    misled.length && `The page for ${named(misled.map((i) => i.name))} gave another mod. Look for another file there, or search for the name.`,
  ].filter(Boolean).join(" ");
  say("");
  getting.mark = ""; // Some files may not count any more.
  showMissing();
}

// The game can't use a mod whose files are being replaced, so it lets go of those first. `out`
// gets what it let go.
async function letGo(picks, out) {
  const runs = view.mods.filter((m) => m.enabled && picks.some((p) => p.id === m.id));
  if (!runs.length || !canSwap()) return true;
  let good = false;
  await run(async () => {
    for (const mod of runs) {
      say(`Taking out ${mod.name}…`);
      getting.stuck.add(mod.id);
      if ((await invoke("take_out", { key: keyOf(mod) })).length) getting.remains.add(mod.name);
      getting.stuck.delete(mod.id);
      out.push(mod.id);
    }
    good = true;
  });
  return good;
}

// They were on before, so nobody has to press anything to get them back.
async function putIn(ids) {
  const failed = [];
  if (!ids.length) return failed;
  await run(async () => {
    for (const mod of ids.map((id) => view.mods.find((m) => m.id === id && !m.enabled)).filter(Boolean)) {
      say(`Loading ${mod.name}…`);
      try {
        if (await invoke("load_now", { key: keyOf(mod) })) getting.partly.add(mod.id);
        late.add(mod.id);
      } catch (e) {
        failed.push(String(e));
      }
    }
  });
  return failed;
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
  getting.note = [done && `Loaded ${count(done, "mod")} into the game.`, ...failed].filter(Boolean).join(" ");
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
