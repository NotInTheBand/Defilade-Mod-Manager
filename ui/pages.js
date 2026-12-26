// The tab with a page for each mod. Loaded after main.js, which it builds on.
//
// What a page shows is worked out in pages.rs. Here it is only drawn, and every word of it goes
// through `el`, so a mod can never put anything but plain text into this window.

const pages = {
  list: [], // The mods that are on, with their settings.
  at: null, // Key of the mod whose page is shown.
  tab: 0,
  page: null,
  problem: "",
  drawn: "",
  preset: "", // The preset with settings of its own that is in use.
  before: new Map(), // What settings were when they were last changed here, until the window closes.
};
const LOOK_AGAIN_MS = 1000;
const TABS = { mods: "mods-side", pages: "pages", scenarios: "scenarios", data: "data" }; // And what each one shows.
let openTab = "mods";

const isListening = () => view.running && view.live;
const pageOf = (entry) => view.mods.find((m) => sameKey(m, entry));
const settingName = (key, setting) => `${key.root}/${key.entry}/${setting}`;
const withPage = () => pages.list.filter((e) => e.page && pageOf(e));
const withSettings = () => pages.list.filter((e) => !e.page && e.settings.length && pageOf(e));
const currentEntry = () => pages.list.find((e) => pages.at && sameKey(e, pages.at) && pageOf(e));

function showTab(name) {
  openTab = name;
  closeMenus();
  drawTabs();
  if (name === "pages") loadPages();
  if (name === "scenarios") readScenes();
  if (name === "data") loadNumbers();
}

function drawTabs() {
  for (const [name, part] of Object.entries(TABS)) {
    const on = name === openTab;
    $(`tab-${name}`).setAttribute("aria-selected", on);
    $(`tab-${name}`).tabIndex = on ? 0 : -1;
    $(part).hidden = !on;
  }
  $("mods-tools").hidden = openTab !== "mods";
}

let pageLoads = 0;

// Reads everything again. `quiet` keeps what is being typed.
async function loadPages() {
  const turn = ++pageLoads;
  let list = [];
  let problem = "";
  try {
    if (view.game) list = await invoke("mod_pages");
  } catch (e) {
    problem = String(e);
  }
  if (turn !== pageLoads) return;
  // These are other settings then, and Undo would put in what belongs to the ones before.
  const preset = ownSettings() ?? "";
  if (preset !== pages.preset) pages.before.clear();
  Object.assign(pages, { list, problem, preset });
  if (!currentEntry()) {
    pages.at = null;
    const first = withPage()[0] ?? withSettings()[0];
    if (first) openPageOf(first, false);
  }
  await loadPage(turn);
}

async function loadPage(turn = ++pageLoads) {
  const entry = currentEntry();
  let page = null;
  let problem = pages.problem;
  if (entry?.page) {
    try {
      page = await invoke("mod_page", { key: keyOf(entry) });
    } catch (e) {
      problem = String(e);
    }
  }
  if (turn !== pageLoads) return; // Another page was opened since.
  pages.page = page;
  drawPages(problem);
}

function openPageOf(entry, now = true) {
  pages.at = keyOf(entry);
  pages.tab = 0;
  pages.page = null;
  if (now) loadPage();
}

// From the list of mods, and back.
function showPageOf(mod) {
  $("pages-find").value = "";
  openPageOf(mod, false);
  showTab("pages");
  $("tab-pages").focus();
}

function showInMods(mod) {
  picked = keyOf(mod);
  $("filter").value = "";
  showTab("mods");
  draw();
  document.querySelector("tr.picked")?.scrollIntoView({ block: "nearest" });
  focusName(mod);
}

function drawPages(problem = "") {
  if (openTab !== "pages" || unsaved(document.activeElement)) return;
  const words = $("pages-find").value.trim().toLowerCase();
  const now = JSON.stringify([pages.list, pages.at, pages.tab, pages.page, problem, words, view.running, view.live, [...pages.before], view.mods.map((m) => m.name), ownSettings(), view.presets?.edited]);
  // Drawn anew only when something changed, so an open list or a text being read stays.
  if (now === pages.drawn) return;
  pages.drawn = now;
  const scroll = $("page").scrollTop;
  const of = $("page").dataset.of;
  keepFocus(() => {
    drawPageList(words);
    putParts(words ? foundSettings(words) : pageBody(problem));
  });
  $("page").dataset.of = words ? "" : JSON.stringify([pages.at, pages.tab]);
  if ($("page").dataset.of === of) $("page").scrollTop = scroll;
}

// Values can change every second. Only what differs is replaced, so a list that is open, or a
// field that is being used, stays as it is.
let parts = [];
function putParts(next) {
  const same = parts.length === next.length && next.every((p, i) => p.kind === parts[i].kind);
  parts = next.map(({ kind, of, make }, i) => {
    if (same && parts[i].of === of) return parts[i];
    const node = make();
    if (same) parts[i].node.replaceWith(node);
    return { kind, of, node };
  });
  if (!same) $("page").replaceChildren(...parts.map((p) => p.node));
}
// `from` is everything that the part is drawn from.
const piece = (kind, from, make) => ({ kind, of: JSON.stringify([pages.at, view.running, view.live, from]), make });

function drawPageList(words) {
  const item = (entry) => {
    const mod = pageOf(entry);
    const on = !words && pages.at && sameKey(entry, pages.at);
    const changed = entry.settings.filter((s) => s.changed).length;
    const row = button(`page of ${placeOf(entry)}`, on ? "on" : "", () => {
      $("pages-find").value = "";
      openPageOf(entry);
    }, el("span", "", mod.name), changed > 0 && el("small", "", `${changed} changed`));
    if (on) row.setAttribute("aria-current", "page");
    return el("li", "", row);
  };
  const group = (title, entries) => entries.length ? [el("h3", "", title), el("ul", "", ...entries.map(item))] : [];
  $("pages-mods").replaceChildren(...group("Own page", withPage()), ...group("Settings only", withSettings()));
}

// ---- One page ----

function pageBody(problem) {
  const entry = currentEntry();
  const tell = (text) => piece("tell", text, () => el("p", "muted", text));
  if (!entry) {
    return [tell(problem || (!view.game ? "Defilade wasn't found. Choose its folder in the Mods tab, under Options."
      : pages.list.length ? "None of the mods that are on have a page or settings."
      : "No mods are on. Turn some on in the Mods tab, and their pages and settings show up here."))];
  }
  const mod = pageOf(entry);
  const { page } = pages;
  const settings = new Map(entry.settings.map((s) => [s.key, s]));
  const title = page?.title || mod.name;
  const text = page ? page.text : mod.description;
  const out = [piece("head", [title, text, Boolean(page)], () => el("div", "page-head",
    el("div", "", el("h2", "", title), button("to mods", "link", () => showInMods(pageOf(entry)), "Show in Mods")), page && fromMod(), text && el("p", "muted about long", text)))];
  const alert = (kind, text) => out.push(piece("alert", text, () => el("div", `alert ${kind}`, icon(kind || "warn"), el("span", "", text))));
  if (problem) alert("", `This mod's own page can't be shown. ${problem}`);
  if (view.running && !view.live) alert("info", "This game wasn't started with Play here, so nothing can be changed until you close it.");
  else if (page?.live && !isListening()) alert("info", "Some of this only works while Defilade runs. Start it with Play.");
  if (page?.left_out) alert("info", "A part of this page is left out, because this version of the manager doesn't know it.");
  const before = [...pages.before];
  if (page) {
    pages.tab = Math.min(pages.tab, Math.max(0, page.tabs.length - 1));
    if (page.tabs.length > 1) out.push(piece("tabs", [page.tabs.map((t) => t.title), pages.tab], () => pageTabs(page.tabs)));
    (page.tabs[pages.tab]?.parts ?? []).forEach((part, i) => {
      const uses = part.type === "settings" && [part.keys.map((k) => settings.get(k)), before];
      out.push(piece(`${pages.tab} ${i} ${part.type}`, [part, uses], () => drawPart(entry, part, i, settings)));
    });
  } else {
    out.push(piece("settings", [entry.settings, before], () => settingsPart(entry, entry.settings)));
  }
  const shows = page ? page.tabs[pages.tab]?.parts.some((p) => p.type === "settings" && p.keys.length) : entry.settings.length;
  if (shows) out.push(piece("foot", [entry.settings, ownSettings(), view.presets?.edited], () => pageFoot(entry, mod)));
  return out;
}

// So that nobody takes what a mod says for something the manager found.
const fromMod = () => el("small", "from-mod", "From the mod");

function pageTabs(tabs) {
  const nav = el("div", "page-tabs", ...tabs.map((tab, i) => {
    const node = button(`page tab ${i}`, "", () => {
      pages.tab = i;
      drawPages();
    }, tab.title || `Part ${i + 1}`);
    node.setAttribute("role", "tab");
    node.setAttribute("aria-selected", i === pages.tab);
    node.tabIndex = i === pages.tab ? 0 : -1;
    return node;
  }));
  nav.setAttribute("role", "tablist");
  nav.onkeydown = arrows;
  return nav;
}

// Tabs are reached once with Tab, and then with the arrows.
function arrows(e) {
  const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
  if (!step) return;
  e.preventDefault();
  const all = [...e.currentTarget.querySelectorAll("[role=tab]:not([hidden])")];
  const next = all[(all.indexOf(document.activeElement) + step + all.length) % all.length];
  next.focus();
  next.click();
}

const spoken = (value) => value === true ? "Yes" : value === false ? "No"
  : typeof value === "number" ? value.toLocaleString(undefined, { maximumFractionDigits: 2 })
  : value ?? "–";

function drawPart(entry, part, at, settings) {
  switch (part.type) {
    case "heading": return el("h3", "page-title", part.text);
    case "text": return part.look === "warning"
      ? el("div", "alert", icon("warn"), el("span", "", fromMod(), part.text))
      : el("p", part.look === "note" ? "page-text note" : "page-text", part.text);
    case "values": return el("dl", "page-values", ...part.items.map((i) => el("div", "", el("dt", "", i.label), el("dd", "", spoken(i.value)))));
    case "progress": {
      const bar = el("progress");
      bar.max = part.max > 0 ? part.max : 1;
      // Without a value the browser would show it as busy.
      bar.value = part.value ?? 0;
      return el("label", "page-progress", el("span", "", part.label, el("b", "", part.value == null ? "–" : `${spoken(part.value)} of ${spoken(part.max)}`)), bar);
    }
    case "list": return part.items.length ? el("ul", "page-list", ...part.items.map((i) => el("li", "", spoken(i)))) : el("p", "muted", part.empty || "Nothing here yet.");
    case "table": return pageTable(entry, part, at);
    case "settings": return settingsPart(entry, part.keys.map((k) => settings.get(k)).filter(Boolean));
    case "buttons": return el("div", "buttons wrap", ...part.items.map((b, i) => pageButton(entry, b, `press ${at} ${i}`)));
  }
}

function pageTable(entry, { columns, rows, button: press, empty }, at) {
  if (!rows.length) return el("p", "muted", empty || "Nothing here yet.");
  const head = (title) => {
    const th = el("th", "", title);
    th.scope = "col";
    return th;
  };
  const last = press && el("th", "", el("span", "unseen", press.label));
  return el("div", "page-table", el("table", "",
    el("thead", "", el("tr", "", ...columns.map(head), last)),
    el("tbody", "", ...rows.map((row, i) => el("tr", "",
      ...row.cells.map((c) => el("td", typeof c === "number" ? "number" : "", spoken(c))),
      press && el("td", "end", row.id && pageButton(entry, press, `press ${at} row ${i}`, row)))))));
}

function pageButton(entry, { label, press, confirm }, id, row = null) {
  const node = button(id, "", async () => {
    // Says whose question it is, because the mod wrote it.
    if (confirm && !(await ask(`${pageOf(entry).name} asks: ${confirm}`, label))) return;
    sendPress(entry, { button: press, row: row?.id ?? null, setting: false });
  }, label);
  node.disabled = !isListening();
  if (node.disabled) node.title = "Works while Defilade runs";
  if (row) node.setAttribute("aria-label", `${label}: ${spoken(row.cells[0])}`);
  return node;
}

async function sendPress(entry, what) {
  try {
    await invoke("press_button", { key: keyOf(entry), ...what });
    say("");
  } catch (e) {
    say(String(e), true);
  }
  loadPage();
}

// ---- Settings on a page ----

function settingsPart(entry, list) {
  const mod = pageOf(entry);
  return el("div", "page-settings", ...list.map((s) => {
    if (s.kind === "action") return actionRow(entry, s);
    const row = settingRow(mod, s, null, (value) => changed(entry, s, value));
    const place = settingName(entry, s.key);
    const undo = pages.before.has(place);
    if ((undo || s.changed) && s.kind !== "in_game") {
      const back = button(`back ${s.key}`, "link", (e) => {
        e.preventDefault(); // It is inside the label, which would switch the setting.
        putBackSetting(entry, s, undo);
      }, undo ? "Undo" : "Default");
      back.disabled = view.running && !view.live;
      back.title = undo ? `Back to ${settingText(pages.before.get(place))}` : `Back to ${settingText(s.default)}, the mod's own default`;
      back.setAttribute("aria-label", `${back.title}: ${s.label}`);
      row.insertBefore(back, row.lastChild);
    }
    if (isListening() && !s.at_once && s.kind !== "in_game")
      row.firstChild.append(el("small", "", "May only count from the next battle or start"));
    return row;
  }));
}

const settingText = (value) => value === true ? "on" : value === false ? "off" : value === "" ? "empty" : String(value);

function changed(entry, setting, value) {
  const place = settingName(entry, setting.key);
  // Undo goes back to how it was before the first change made here.
  if (!pages.before.has(place) && setting.value != null) pages.before.set(place, setting.value);
  if (pages.before.get(place) === value) pages.before.delete(place);
  loadPages();
}

async function putBackSetting(entry, setting, undo) {
  const place = settingName(entry, setting.key);
  try {
    if (undo) await invoke("change_setting", { key: keyOf(entry), setting: setting.key, value: pages.before.get(place) });
    else await invoke("reset_settings", { key: keyOf(entry), setting: setting.key });
    if (undo) pages.before.delete(place);
    else pages.before.set(place, setting.value);
    say("");
    settingsChanged();
  } catch (e) {
    say(String(e), true);
  }
  loadPages();
}

function actionRow(entry, setting) {
  const press = button(`action ${setting.key}`, "", () => sendPress(entry, { button: setting.key, row: null, setting: true }), setting.label);
  press.disabled = !isListening();
  return el("div", "setting", el("span", "", setting.description || (press.disabled ? "Works while Defilade runs" : "")), press);
}

function pageFoot(entry, mod) {
  const some = entry.settings.filter((s) => s.changed);
  const all = button("all defaults", "link", async () => {
    if (!(await ask(`Put ${count(some.length, "setting")} of ${mod.name} back to the mod's own ${some.length === 1 ? "default" : "defaults"}? You can undo each of them here until you close the manager.`, "Put back"))) return;
    try {
      await invoke("reset_settings", { key: keyOf(entry), setting: null });
      for (const s of some) if (!pages.before.has(settingName(entry, s.key))) pages.before.set(settingName(entry, s.key), s.value);
      say("");
      settingsChanged();
    } catch (e) {
      say(String(e), true);
    }
    loadPages();
  }, "Back to the mod's defaults");
  all.disabled = view.running && !view.live;
  const preset = ownSettings();
  const save = preset && view.presets.edited && button("save from page", "link", () => run(() => invoke("preset_save"), `Saved ${preset}`), `Save ${preset}`);
  return el("div", "page-foot", el("p", "note", `The same settings as in the game's F9 menu.${preset ? ` The preset ${preset} keeps its own.` : ""}`), save, some.length > 0 && all);
}

// Every setting with these words in it, from all mods.
function foundSettings(words) {
  const has = (...texts) => texts.some((t) => t.toLowerCase().includes(words));
  const hits = pages.list.filter(pageOf).map((entry) => {
    const { name } = pageOf(entry);
    const hit = entry.settings.filter((s) => has(name, s.label, s.description));
    return hit.length ? piece("found", [placeOf(entry), hit, [...pages.before]], () => el("section", "", el("h3", "page-title", name), settingsPart(entry, hit))) : null;
  }).filter(Boolean);
  return hits.length ? hits : [piece("tell", "none", () => el("p", "muted", "No mod or setting has that in its name."))];
}

for (const name of Object.keys(TABS)) $(`tab-${name}`).onclick = () => showTab(name);
$("tabs").onkeydown = arrows;
$("pages-find").oninput = () => drawPages();

// Only while someone can see it, and only while the game can have something new to say.
setInterval(() => {
  if (openTab === "pages" && pages.page?.live && isListening() && document.visibilityState === "visible" && !occupied()) loadPage();
}, LOOK_AGAIN_MS);
