// Developer mode: the log at the bottom, checking scripts, and starting or linking a mod.
// What mods log is untrusted, like everything else about them, so it is only set as text.

const MAX_LINES = 3000;
let log = []; // Messages from the game and results of checks, oldest first.
let position = {}; // How far the log of the game has been read.
let reading = false;
let logOpen = localStorage.getItem("log-closed") === null;

const working = () => view.mods.filter((m) => view.developer?.mods.includes(m.id));
const linkOf = (mod) => view.developer?.links.find((l) => sameKey(l, mod))?.folder;
const clock = () => new Date().toTimeString().slice(0, 8);

// ---- The log ----

// DefiladeSE reports about itself and passes on what mods log. The helper is ours.
const sourceName = (id) => (id === "" ? "Defilade" : id === "dmm_developer" ? "Developer mode" : nameOf(id));

function wanted(entry) {
  if ($("dev-problems").checked && entry.level === "info") return false;
  const from = $("dev-from").value;
  if (entry.check) return from !== "game" && (!from.startsWith("mod ") || !entry.mod || from === `mod ${entry.mod}`);
  if (from === "game") return !entry.mod;
  if (from.startsWith("mod ")) return from === `mod ${entry.mod}`;
  return Boolean(entry.mod);
}

const openFile = (id, file) => run(() => invoke("developer_open", { id, file }));

function placeOfLine(id, file, line) {
  const text = line ? `${file}:${line}` : file;
  if (!file || !view.mods.some((m) => m.id === id)) return el("span", "muted", text);
  const node = button(`file ${id} ${text}`, "link", () => openFile(id, file), text);
  node.title = `Open ${file} from ${nameOf(id)}`;
  return node;
}

function lineOf(entry) {
  const text = el("span", "said", entry.text);
  if (entry.skipped) text.append(el("small", "", `The same message came ${entry.skipped} more times before this.`));
  // The first place is already shown, and how DefiladeSE got there says nothing.
  const calls = (entry.trace ?? []).filter((f) => f.mod !== "DefiladeSE").slice(1);
  for (const f of calls) text.append(el("small", "", `from ${f.function}, `, placeOfLine(f.mod, f.file, f.line)));
  const place = entry.mod === "DefiladeSE" ? "" : placeOfLine(entry.mod, entry.file ?? "", entry.line);
  const source = entry.check && !entry.mod ? "Check" : sourceName(entry.mod);
  const who = el("span", "who", source, entry.battle && " (battle)");
  who.title = source;
  return el("div", `line ${entry.level}`, el("time", "", entry.time), who, text, place);
}

const atEnd = () => $("dev-log").scrollHeight - $("dev-log").scrollTop - $("dev-log").clientHeight < 30;

function drawLog() {
  const lines = log.filter(wanted).map(lineOf);
  const { running, developer } = view;
  const hint = running ? "Nothing logged yet. If this stays empty, start the game with Play here."
    : developer?.mods.length ? "What your mods log shows up here while you play. Start with Play."
    : "What mods log shows up here while you play. To start on a mod of your own, choose Add mods.";
  $("dev-log").replaceChildren(...(lines.length ? lines : [el("p", "muted", log.length ? "Nothing to show with this filter." : hint)]));
  $("dev-log").scrollTop = $("dev-log").scrollHeight;
}

function addLines(entries) {
  if (!entries.length) return;
  log.push(...entries);
  const shownNow = entries.filter(wanted);
  if (log.length > MAX_LINES) {
    log = log.slice(-MAX_LINES);
    if (!document.getSelection().toString()) return drawLog();
  }
  if (!shownNow.length) return;
  const follow = atEnd();
  const box = $("dev-log");
  if (box.querySelector(":scope > p")) box.replaceChildren();
  box.append(...shownNow.map(lineOf));
  if (follow) box.scrollTop = box.scrollHeight;
}

async function readLog() {
  if (reading || !view.developer || document.hidden) return;
  reading = true;
  try {
    let next;
    do {
      next = await invoke("developer_log", { position });
      if (next.fresh) {
        log = log.filter((e) => e.check);
        drawLog();
      }
      position = next.position;
      addLines(next.entries);
    } while (next.more);
  } catch {
    // Tried again in a second. The window already shows what is wrong with the game folder.
  }
  reading = false;
}
setInterval(readLog, 1000);

function logText() {
  return log.filter(wanted).map((e) => {
    const place = e.file ? ` (${e.file}${e.line ? `:${e.line}` : ""})` : "";
    const calls = (e.trace ?? []).slice(1).map((f) => `\n    from ${f.function} (${f.mod ? `${f.mod}/` : ""}${f.file}:${f.line})`);
    return `${e.time} ${e.level} ${e.check && !e.mod ? "Check" : sourceName(e.mod)}: ${e.text}${place}${calls.join("")}`;
  }).join("\n");
}

$("dev-copy").onclick = async () => {
  try {
    await navigator.clipboard.writeText(logText());
    say("Copied the log");
  } catch {
    say("Couldn't copy the log. Select the text and copy it instead.", true);
  }
};
$("dev-clear").onclick = () => {
  log = [];
  drawLog();
};
$("dev-problems").onchange = $("dev-from").onchange = drawLog;
$("dev-toggle").onclick = () => {
  logOpen = !logOpen;
  if (logOpen) localStorage.removeItem("log-closed");
  else localStorage.setItem("log-closed", "yes");
  drawDeveloper();
  $("dev-log").scrollTop = $("dev-log").scrollHeight;
};

// ---- Checking ----

// Shows the results in the log and returns how many are certain.
async function check() {
  const { mistakes, scripts, with_godot, note } = await invoke("developer_check");
  const time = clock();
  const names = working().map((m) => m.name).join(", ");
  const found = mistakes.length ? `Found ${count(mistakes.length, "thing")} to look at` : "Found no mistakes";
  const how = with_godot ? "" : "This was the basic check. Choose Godot in the options of the log to find more.";
  addLines([
    ...mistakes.map((m) => ({ check: true, time, level: m.sure ? "error" : "warn", mod: m.mod, text: m.sure ? m.text : `Maybe: ${m.text}`, file: m.file, line: m.line })),
    { check: true, time, level: note ? "warn" : "info", mod: "", text: `${found} in ${count(scripts, "script")} of ${names}. ${note ?? how}`.trim() },
  ]);
  return mistakes.filter((m) => m.sure).length;
}

// Saves the zip where the person chooses, and lists in the log what they should look at.
const pack = (mod) => run(async () => {
  const packed = await invoke("developer_pack", { key: keyOf(mod) });
  if (!packed) return "";
  const { path, files, left_out, mistakes } = packed;
  logOpen = true;
  const time = clock();
  const without = left_out.length ? ` Left out: ${left_out.slice(0, 10).join(", ")}${left_out.length > 10 ? ` and ${left_out.length - 10} more` : ""}.` : "";
  addLines([
    ...mistakes.map((m) => ({ check: true, time, level: m.sure ? "error" : "warn", mod: m.mod, text: m.text, file: m.file, line: m.line })),
    { check: true, time, level: "info", mod: "", text: `Packed ${count(files, "file")} of ${mod.name} into ${path}. The zip installs correctly.${without}` },
  ]);
  const name = path.split(/[\\/]/).pop();
  return mistakes.length ? `Saved ${name}. Before you upload it, look at the ${count(mistakes.length, "thing")} in the log.` : `Saved ${name}`;
}, (text) => text);

$("dev-check").onclick = () => run(async () => {
  logOpen = true;
  say("Checking…");
  await check();
});

$("dev-reload").onclick = () => run(() => invoke("developer_reload"), "Asked the game to reload your mods");

// Before a game starts, so a slip doesn't cost a whole start of the game.
async function checkedToPlay() {
  if (!working().some((m) => m.enabled)) return true;
  let found = 0;
  await run(async () => {
    say("Checking your mods…");
    found = await check();
  });
  return !found || ask(`The check found ${count(found, "mistake")} in your mods. See the log at the bottom. Start Defilade anyway?`, "Start anyway");
}

// ---- Looking up names in the game ----

let lookups = 0;

async function lookUp() {
  const turn = ++lookups;
  const show = $("names-show").value;
  let found;
  try {
    found = await invoke("developer_names", { query: $("names-query").value, show });
  } catch (e) {
    $("names-count").textContent = String(e);
    return;
  }
  if (turn !== lookups) return; // Replaced by a newer search.
  const { made, updated, total, hits } = found;
  $("names-about").textContent = made
    ? `What mods can use in Defilade, as of ${dateOf(made)}. The code itself can't be seen. The manager makes a new list when you play with mods after an update.`
    : "Play one game with mods from here. At the main menu, the manager then writes down what mods can use in Defilade.";
  $("names-ask").hidden = $("names-list").hidden = !made;
  const nodes = [];
  let script;
  for (const h of hits) {
    if (h.script !== script) nodes.push(el("h3", "", shortScript(h.script)));
    script = h.script;
    const what = h.what && el("small", h.what === "gone" ? "warn" : "", { gone: "Gone", changed: "Changed", new: "New" }[h.what]);
    const text = h.text || "The whole script";
    nodes.push(el("p", "", what, el("code", "", h.class ? `${h.class}: ${text}` : text), h.before && el("code", "muted", `Was ${h.before}`)));
  }
  $("names-list").replaceChildren(...nodes);
  $("names-list").scrollTop = 0;
  $("names-count").textContent = !made ? ""
    : show === "update" && !updated ? "Nothing to compare yet. This fills after the next update of Defilade."
    : total > hits.length ? `Showing ${hits.length} of ${total}. Type more to narrow it down.`
    : `${total} found`;
}

$("dev-names").onclick = () => {
  $("names").showModal();
  $("names-query").select();
  lookUp();
};
$("names-query").oninput = $("names-show").onchange = lookUp;
$("names-close").onclick = () => $("names").close();

// ---- Starting and linking a mod ----

function showNew(id) {
  const mod = view.mods.find((m) => m.id === id);
  if (!mod) return;
  picked = keyOf(mod);
  $("filter").value = "";
  draw();
  document.querySelector("tr.picked")?.scrollIntoView({ block: "nearest" });
}

$("new-mod").onclick = () => {
  closeMenus();
  $("new-mod-form").reset();
  $("new-mod-problem").hidden = true;
  // Most likely the same person as last time.
  $("new-mod-author").value = working().map((m) => m.author).find(Boolean) ?? "";
  $("new-mod-dialog").showModal();
};
$("new-mod-close").onclick = () => $("new-mod-dialog").close();
$("new-mod-form").onsubmit = async (e) => {
  e.preventDefault();
  const name = $("new-mod-name").value.trim();
  let id;
  try {
    id = await invoke("developer_new_mod", { name, author: $("new-mod-author").value, notes: $("new-mod-notes").checked });
  } catch (error) {
    $("new-mod-problem").textContent = String(error);
    $("new-mod-problem").hidden = false;
    return;
  }
  $("new-mod-dialog").close();
  await run(async () => {}, () => `Made ${name}. Choose Open folder to change its files.`);
  showNew(id);
};

$("link-mod").onclick = async () => {
  closeMenus();
  let found;
  await run(async () => (found = await invoke("developer_look")));
  if (!found) return;
  const asks = found.findings.filter((f) => f.asks);
  if (asks.length) {
    const what = asks.map((f) => `it ${lowerFirst(canDo(f))} (${f.places.join("; ")})`).join("; ");
    if (!(await ask(`Link ${found.name}? The check found that ${what}. Only link it if you wrote it or trust whoever did.`, "Link"))) return;
  }
  let linked = false;
  await run(async () => {
    await invoke("developer_link", { path: found.path, accepted: { [found.id]: asks.map((f) => f.kind) } });
    linked = true;
  }, "Linked. The game now loads this mod from your own folder.");
  if (linked) showNew(found.id);
};

// In the details of a mod.
function developerSection(mod) {
  if (!view.developer) return null;
  const box = el("input");
  box.type = "checkbox";
  box.checked = view.developer.mods.includes(mod.id);
  box.dataset.focus = "work on";
  box.onchange = () => run(() => invoke("developer_work_on", { key: keyOf(mod), on: box.checked }));
  const about = el("span", "", "I'm working on this mod", el("small", "", "Checks its scripts, and reloads it when you save one"));
  const folder = linkOf(mod);
  const notes = el("button", "", "Add notes for an AI assistant");
  notes.dataset.focus = "notes";
  notes.className = "after";
  notes.title = "Puts AGENTS.md and DEFILADE.md in the mod's folder, with how Defilade and its mods work and what often goes wrong";
  notes.onclick = () => run(() => invoke("developer_notes", { key: keyOf(mod) }), "Added AGENTS.md and DEFILADE.md to the mod's folder");
  const zip = box.checked && button("pack", "", () => pack(mod), "Pack for Nexus Mods");
  if (zip) zip.title = "Makes a zip to upload yourself, and checks it first";
  return el("section", "", el("h3", "", "Developer"), el("label", "setting", about, box), box.checked && notes, zip, folder && el("p", "note", `Loaded from ${folder}`));
}

// ---- Options ----

$("dev-on").onchange = () => run(() => invoke("developer_mode", { on: $("dev-on").checked }));
$("dev-reload-on-save").onchange = () => run(() => invoke("developer_reload_on_save", { on: $("dev-reload-on-save").checked }));
$("dev-find-mistakes").onchange = () => run(() => invoke("developer_find_mistakes", { on: $("dev-find-mistakes").checked }), view.running ? "Choose Reload in game to start with this" : undefined);
$("dev-choose-godot").onclick = () => run(() => invoke("developer_choose_godot"));
// Fetched before it's needed, because a Mac only lets a page copy right at the click.
let guide = "";
$("dev-guide").onclick = async () => {
  try {
    await navigator.clipboard.writeText(guide);
    say("Copied the guide. Paste it into your chat with the AI.");
  } catch {
    say("Couldn't copy the guide. Add the notes for an AI assistant to a mod instead, and take DEFILADE.md from its folder.", true);
  }
};
$("dev-get-godot").onclick = () => openPage("godot");

function drawDeveloper() {
  const { developer, game, running } = view;
  const on = Boolean(developer);
  $("dev-on").checked = on;
  onlyWhenClosed($("dev-on"), running, !game);
  $("new-mod").hidden = $("link-mod").hidden = !on;
  $("dev").hidden = !on;
  if (!on) return;
  $("dev-reload-on-save").checked = developer.reload;
  $("dev-find-mistakes").checked = developer.find_mistakes;
  $("dev-godot").textContent = developer.godot
    ? `Scripts are checked with ${developer.godot.split(/[\\/]/).pop()}.`
    : "With Godot itself, the check finds many more mistakes in scripts. It never runs them.";
  if (!guide) invoke("developer_guide").then((text) => { guide = text; });
  $("dev-get-godot").hidden = Boolean(developer.godot);
  $("dev-check").disabled = !working().length;
  $("dev-check").title = working().length ? "" : "Open a mod and tick \"I'm working on this mod\" first";
  $("dev-reload").disabled = !running;
  $("dev-toggle").setAttribute("aria-expanded", logOpen);
  $("dev").classList.toggle("closed", !logOpen);
  drawSources();
  if (!log.length) drawLog();
}

function drawSources() {
  const select = $("dev-from");
  const mods = view.mods.filter((m) => m.enabled || view.developer.mods.includes(m.id));
  mods.sort((a, b) => view.developer.mods.includes(b.id) - view.developer.mods.includes(a.id));
  const options = [["mods", "All mods"], ...mods.map((m) => [`mod ${m.id}`, m.name]), ["game", "Defilade itself"]];
  const now = JSON.stringify(options);
  if (select.dataset.shown === now) return;
  const before = select.value;
  select.dataset.shown = now;
  select.replaceChildren(...options.map(([value, name]) => new Option(name, value)));
  select.value = options.some(([value]) => value === before) ? before : "mods";
}
