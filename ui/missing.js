// The window that lists mods to download, for a preset, a scenario or a lobby, and ticks them off
// as they are added. Loaded after main.js, which it builds on.

// `list` holds { id, name, version, linked, open }, as it was when the window opened.
let getting = { title: "", list: [], opened: new Set(), note: "" };

const gotten = (item) => view.mods.find((m) => m.id === item.id && !m.problem);
const toGet = () => getting.list.filter((i) => !gotten(i));
const toTurnOn = () => canTurnOn(getting.list.map(gotten).filter(Boolean));

function getMissing(title, list) {
  closeMenus();
  getting = { title, list, opened: new Set(), note: "" };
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
  const mod = gotten(item);
  const about = [mod ? versionOf(mod) : item.version, !mod && !item.linked && "no link known", !mod && getting.opened.has(item.id) && "page opened"].filter(Boolean).join(", ");
  const open = !mod && button(`get ${item.id}`, "", () => openToGet(item), item.linked ? "Open its page" : "Search Nexus Mods");
  if (open) open.setAttribute("aria-label", `${open.textContent}: ${item.name}`);
  return el("li", mod ? "got" : "", icon(mod ? "tick" : "get"),
    el("span", "", mod?.name ?? item.name, about && el("small", "", about)),
    open || el("span", "muted", mod.enabled ? "Added, on" : "Added, off"));
}

// The next one whose page wasn't opened yet, or the first again.
const nextToGet = () => toGet().find((i) => !getting.opened.has(i.id)) ?? toGet()[0];

function drawMissing() {
  const left = toGet().length;
  const off = toTurnOn().length;
  $("missing-title").textContent = plain(getting.title);
  $("missing-about").textContent = left
    ? "Download each mod from its page, then drop all the files on this window. They are ticked off as they are added."
    : off ? "All of them are here. New mods start off, so turn them on when you're ready." : "All of them are here and on.";
  $("missing-list").replaceChildren(...getting.list.map(missingRow));
  $("missing-note").textContent = plain(getting.note);
  $("missing-add").hidden = !left;
  $("missing-add").disabled = view.running;
  $("missing-on").hidden = !off;
  $("missing-on").disabled = view.running;
  $("missing-on").textContent = `Turn on ${count(off, "mod")}`;
  $("missing-on").classList.toggle("primary", !left);
  $("missing-next").hidden = !left;
  $("missing-next").textContent = getting.opened.size ? "Open next page" : "Open first page";
  $("missing-close").textContent = left ? "Later" : "Close";
}

// The usual way of adding asks its questions in windows of its own, so this one steps aside.
async function addToMissing(getPaths) {
  $("missing").close();
  say("");
  await addMods(getPaths);
  getting.note = $("message-text").textContent;
  showMissing();
}

$("missing-next").onclick = () => openToGet(nextToGet());
$("missing-add").onclick = () => addToMissing(() => invoke("choose_mods", { folder: false }));
$("missing-on").onclick = async () => {
  $("missing").close();
  say("");
  await setMany(toTurnOn(), true);
  getting.note = $("message").classList.contains("error") ? $("message-text").textContent : "";
  if (toGet().length || toTurnOn().length) showMissing();
};
$("missing-close").onclick = () => $("missing").close();
