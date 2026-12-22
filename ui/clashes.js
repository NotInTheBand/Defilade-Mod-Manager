// The panel with mods that change the same thing. Loaded after main.js, which it builds on.

let clashes = { open: false, found: null, error: "" };
let clashChecks = 0;

// The rest are values two mods both set, which is often fine.
const isLoud = (clash) => clash.level !== "order";
const loudClashes = () => (clashes.found?.clashes ?? []).filter(isLoud);
const hasClash = (mod) => loudClashes().some((c) => c.parts.some((p) => sameKey(p.key, keyOf(mod))));

const VALUES = {
  hp: "health", max_hp: "most health", spare_mags: "spare magazines", move_speed: "speed", burn: "fire",
};

// "soldier.hp" becomes "Soldier health".
function clashTitle(clash) {
  const script = clash.what.find((w) => w.startsWith("res://"));
  if (script) return `Game script ${script.split("/").pop().replace(/\.\w+$/, "")}`;
  const names = clash.what.map((what) => {
    if (what.startsWith("key ")) return `${clash.parts.find((p) => p.hotkey)?.hotkey.now ?? what.slice(4)} key`;
    const [owner, ...rest] = what.split(".");
    const value = rest.pop() ?? "";
    return `${owner} ${VALUES[value] ?? value.replace(/^shader:/, "")}`.replaceAll("_", " ").trim();
  });
  const shown = names.length > 3 ? `${names.slice(0, 3).join(", ")} and ${names.length - 3} more` : names.join(", ");
  return shown[0].toUpperCase() + shown.slice(1);
}

function clashText({ level, winner, order_decides: byOrder, parts, what }) {
  const [first, second] = parts.map((p) => p.name);
  const [wins, loses] = winner === "second" ? [second, first] : [first, second];
  if (what[0].startsWith("key ")) return `${first} and ${second} both use it, and only ${wins} gets it.`;
  if (level === "merge") return `${first} and ${second} each replace this script, but different parts of it. The game only keeps one, so something in the other can stop working.`;
  if (level === "choose") return `${first} and ${second} both replace this script, so only one of them can fully work.`;
  if (winner === "unclear") return `${first} and ${second} both set this. Which one counts depends on the match.`;
  return `${first} and ${second} both set this. ${wins} most likely has the last word, because it ${byOrder ? "loads later" : `keeps setting it and ${loses} doesn't`}.`;
}

function hotkeyRow({ key, name, hotkey }) {
  const id = JSON.stringify(hotkey.by);
  const select = el("select");
  select.append(...[hotkey.now, ...hotkey.free.filter((k) => k !== hotkey.now)].map((k) => new Option(k, k)));
  select.value = hotkey.now;
  select.disabled = view.running || select.options.length === 1;
  select.dataset.focus = `hotkey ${key.entry} ${id}`;
  select.onchange = () => run(() => invoke("move_key", { key, by: hotkey.by, to: select.value }), `${name} now uses ${select.value}`);
  return el("label", "setting", el("span", "", name, hotkey.label && el("small", "", hotkey.label)), select);
}

function switchRow({ key, name }, setting) {
  const off = button(`part ${key.entry} ${setting.key}`, "", () =>
    run(() => invoke("turn_off_part", { key, setting: setting.key }), `Turned off ${setting.label}`), "Turn off");
  off.disabled = view.running;
  off.setAttribute("aria-label", `Turn off ${setting.label}`);
  return el("div", "setting", el("span", "", setting.label, el("small", "", `Part of ${name}`)), off);
}

function clashCard(clash) {
  const isKey = clash.what[0].startsWith("key ");
  const rows = clash.parts.flatMap((p) => [
    p.hotkey ? hotkeyRow(p) : isKey && el("p", "muted", `${p.name} listens for this key itself, so it can't be changed here.`),
    ...p.switches.map((s) => switchRow(p, s)),
  ]).filter(Boolean);
  if (!rows.length) rows.push(el("p", "muted", "Neither mod has a setting for this. If something doesn't work, turn off one of the mods."));
  return el("section", isLoud(clash) ? "clash loud" : "clash",
    el("h3", "", icon(isLoud(clash) ? "warn" : "info"), clashTitle(clash)), el("p", "", clashText(clash)), ...rows);
}

function undoRow(name, text, id, command, args) {
  const undo = button(`undo ${id}`, "link", () => run(() => invoke(command, args), "Changed back"), "Undo");
  undo.disabled = view.running;
  undo.setAttribute("aria-label", `Undo: ${name}, ${text}`);
  return el("div", "setting", el("span", "", text, el("small", "", name)), undo);
}

function drawClashes() {
  if (picked) clashes.open = false;
  const { open, found, error } = clashes;
  const any = Boolean(view.game) && view.mods.some((m) => m.enabled);
  const loud = loudClashes().length;
  const quiet = (found?.clashes.length ?? 0) - loud;
  $("clash-link").hidden = !any && !found?.changes.settings.length && !found?.changes.keys.length;
  $("clash-link").textContent = error ? "Couldn't check for clashes" : !found ? "Checking for clashes…"
    : loud ? count(loud, "clash", "clashes") : quiet ? count(quiet, "possible overlap") : "No clashes found";
  $("clash-link").setAttribute("aria-expanded", open);
  $("clashes").hidden = !open;
  $("table").classList.toggle("narrow", open || !$("details").hidden);
  if (!open) return;

  const scroll = $("clashes").querySelector(".body")?.scrollTop ?? 0;
  const body = el("div", "body",
    el("div", "head", el("div", "", el("h2", "", "Mods that clash"),
      found && el("p", "", loud ? "Each choice changes only that part. The rest of the mod stays on." : "Nothing needs a choice.")),
    iconButton("close clashes", "close", "Close", () => toggleClashes(false))));
  if (error) body.append(el("p", "", error));
  if (found) {
    if (view.running) body.append(el("p", "muted", "Close Defilade to change these."));
    body.append(...found.clashes.filter(isLoud).map(clashCard));
    const { settings, keys } = found.changes;
    if (settings.length || keys.length)
      body.append(el("section", "", el("h3", "", "Changed here"),
        ...keys.map((k) => undoRow(k.mod_name, `${k.label || "Key"}: ${k.from} to ${k.to}`, `key ${k.mod_id} ${k.action}`, "undo_key", { modId: k.mod_id, action: k.action })),
        ...settings.map((s) => undoRow(s.mod_name, s.after === false ? `${s.label}: turned off` : `${s.label}: ${s.shown ?? "default"} to ${s.after}`, `setting ${s.mod_id} ${s.setting}`, "undo_part", { modId: s.mod_id, setting: s.setting })),
        keys.length > 0 && el("p", "note", "A mod's own text can still name its old key.")));
    if (quiet) body.append(el("h3", "", "May overlap, often fine as it is"), ...found.clashes.filter((c) => !isLoud(c)).map(clashCard));
    const unread = [...new Set(found.unread.map((u) => u.name))];
    body.append(el("section", "", el("h3", "", "This can miss clashes"),
      el("p", "muted", "The mods' scripts are read without running them, and many changes can't be seen that way. It also doesn't know which keys the game uses itself."),
      unread.length > 0 && el("p", "muted", `Packed files weren't checked in: ${unread.join(", ")}.`)));
  }
  $("clashes").replaceChildren(body);
  body.scrollTop = scroll;
}

function toggleClashes(open) {
  clashes.open = open;
  if (open) picked = null;
  draw();
  (open ? document.querySelector('[data-focus="close clashes"]') : $("clash-link")).focus();
}

// Runs in the background, because reading every script takes a moment.
async function checkClashes() {
  const turn = ++clashChecks;
  let next;
  try {
    next = { found: view.game && (await invoke("find_clashes")), error: "" };
  } catch (e) {
    next = { found: null, error: String(e) };
  }
  if (turn !== clashChecks) return; // Replaced by a newer check.
  const same = JSON.stringify([clashes.found, clashes.error]) === JSON.stringify([next.found, next.error]);
  Object.assign(clashes, next);
  if (same || document.body.classList.contains("dragging")) return;
  const inPanel = $("clashes").contains(document.activeElement);
  keepFocus(() => {
    drawTable();
    drawIssues();
    drawClashes();
  });
  // What had the focus can be gone, now that it is settled.
  if (inPanel && clashes.open && document.activeElement === document.body) document.querySelector('[data-focus="close clashes"]').focus();
}

$("clash-link").onclick = () => toggleClashes(!clashes.open);
