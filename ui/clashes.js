// The panel with mods that change the same thing. Loaded after main.js, which it builds on.

let clashes = { open: false, found: null, error: "" };
let clashCheck = "none"; // Or "running", or "again" if something changed since it started.

// The rest are values two mods both set, which is often fine.
const isLoud = (clash) => clash.level !== "order";
const loudClashes = () => (clashes.found?.clashes ?? []).filter(isLoud);
// A mod that was moved to a key with another use, when that key was still on offer.
const usedKeys = () => {
  const { keys = [], settings = [], used = {} } = clashes.found?.changes ?? {};
  return [...keys.filter((k) => used[k.to]), ...settings.filter((s) => used[s.after])];
};
const clashesOf = (mod) => loudClashes().filter((c) => c.parts.some((p) => sameKey(p.key, keyOf(mod))));
const hasClash = (mod) => clashesOf(mod).length > 0;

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
    return `${owner} ${(Object.hasOwn(VALUES, value) ? VALUES[value] : value).replace(/^shader:/, "")}`.replaceAll("_", " ").trim();
  });
  const shown = names.length > 3 ? `${names.slice(0, 3).join(", ")} and ${names.length - 3} more` : names.join(", ");
  return shown ? shown[0].toUpperCase() + shown.slice(1) : "One value";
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
  select.append(...[hotkey.now, ...hotkey.free.filter((k) => k !== hotkey.now)].map((k) => new Option(plain(k), k)));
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
  if (!rows.length) rows.push(
    el("p", "muted", "Neither mod has a setting for this. If something doesn't work, turn off one of the mods."),
    el("div", "buttons wrap after", ...clash.parts.map(offButton)));
  const card = el("section", isLoud(clash) ? "clash loud" : "clash",
    el("h3", "", icon(isLoud(clash) ? "warn" : "info"), clashTitle(clash)), el("p", "", clashText(clash)), ...rows);
  card.dataset.what = clash.what[0];
  return card;
}

function offButton({ key, name }) {
  const off = button(`off ${key.entry}`, "", () => {
    const mod = view.mods.find((m) => sameKey(m, key));
    if (mod) setAllEnabled([mod], false, `Turned off ${name}`);
  }, `Turn off ${name}`);
  off.disabled = view.running;
  return off;
}

function undoRow(name, text, id, command, args) {
  const undo = button(`undo ${id}`, "link", () => run(() => invoke(command, args), "Changed back"), "Undo");
  undo.disabled = view.running;
  undo.setAttribute("aria-label", `Undo: ${name}, ${text}`);
  return el("div", "setting", el("span", "", text, el("small", "", name)), undo);
}

const keyUndo = (k) => undoRow(k.mod_name, `${k.label || "Key"}: ${k.from} to ${k.to}`, `key ${k.mod_id} ${k.action}`, "undo_key", { modId: k.mod_id, action: k.action });
const settingUndo = (s) => undoRow(s.mod_name, s.after === false ? `${s.label}: turned off` : `${s.label}: ${s.shown ?? "default"} to ${s.after}`, `setting ${s.mod_id} ${s.setting}`, "undo_part", { modId: s.mod_id, setting: s.setting });

function usedKeyCard(change) {
  const key = change.to ?? change.after;
  return el("section", "clash loud",
    el("h3", "", icon("warn"), `${key} key`),
    el("p", "", `You moved ${change.mod_name} to ${key}, which ${clashes.found.changes.used[key]}. The key may then do only one of the two. To pick another key, undo this first.`),
    change.to ? keyUndo(change) : settingUndo(change));
}

function drawClashes() {
  if (picked) clashes.open = false;
  const { open, found, error } = clashes;
  const any = Boolean(view.game) && view.mods.some((m) => m.enabled);
  const loud = loudClashes().length;
  const used = usedKeys();
  const quiet = (found?.clashes.length ?? 0) - loud;
  $("clash-link").hidden = !any && !found?.changes.settings.length && !found?.changes.keys.length;
  $("clash-link").textContent = error ? "Couldn't check for clashes" : !found ? "Checking for clashes…"
    : loud ? count(loud, "clash", "clashes") : used.length ? count(used.length, "moved key to check", "moved keys to check") : quiet ? count(quiet, "possible overlap") : "No clashes found";
  $("clash-link").setAttribute("aria-expanded", open);
  $("clashes").hidden = !open;
  $("table").classList.toggle("narrow", open || !$("details").hidden);
  if (!open) return;

  const scroll = $("clashes").querySelector(".body")?.scrollTop ?? 0;
  const body = el("div", "body",
    el("div", "head", el("div", "", el("h2", "", "Mods that clash"),
      found && el("p", "", loud ? "Each choice changes only that part. The rest of the mod stays on." : used.length ? "A key you chose has another use." : "Nothing needs a choice.")),
    iconButton("close clashes", "close", "Close", () => toggleClashes(false))));
  if (error) body.append(el("p", "", error));
  if (found) {
    if (view.running) body.append(el("p", "muted", "Close Defilade to change these."));
    body.append(...found.clashes.filter(isLoud).map(clashCard));
    body.append(...used.map(usedKeyCard));
    const [settings, keys] = [found.changes.settings, found.changes.keys].map((all) => all.filter((c) => !used.includes(c)));
    if (settings.length || keys.length)
      body.append(el("section", "", el("h3", "", "Changed here"),
        ...keys.map(keyUndo),
        ...settings.map(settingUndo),
        keys.length > 0 && el("p", "note", "A mod's own text can still name its old key.")));
    if (quiet) body.append(el("h3", "", "May overlap, often fine as it is"), ...found.clashes.filter((c) => !isLoud(c)).map(clashCard));
    const unread = [...new Set(found.unread.map((u) => u.name))];
    body.append(el("section", "", el("h3", "", "This can miss clashes"),
      el("p", "muted", "The mods' scripts are read without running them, and many changes can't be seen that way. It also doesn't point out a mod that uses one of the game's own keys, and can't see keys you changed in the game's options."),
      unread.length > 0 && el("p", "muted", `Packed files weren't checked in: ${unread.join(", ")}.`)));
  }
  $("clashes").replaceChildren(body);
  body.scrollTop = scroll;
}

// `clash` is the one to scroll to.
function toggleClashes(open, clash = null) {
  clashes.open = open;
  if (openTab !== "mods") showTab("mods");
  if (open) picked = null;
  draw();
  (open ? document.querySelector('[data-focus="close clashes"]') : $("clash-link")).focus();
  if (clash) document.querySelector(`#clashes [data-what="${CSS.escape(clash.what[0])}"]`)?.scrollIntoView({ block: "nearest" });
}

// Runs in the background, because reading every script takes a moment.
async function checkClashes() {
  // One at a time, because with many mods it can take longer than the time between two refreshes.
  if (clashCheck !== "none") return void (clashCheck = "again");
  clashCheck = "running";
  let next;
  try {
    next = { found: view.game && (await invoke("find_clashes")), error: "" };
  } catch (e) {
    next = { found: null, error: String(e) };
  }
  const again = clashCheck === "again";
  clashCheck = "none";
  if (again) return checkClashes();
  const same = JSON.stringify([clashes.found, clashes.error]) === JSON.stringify([next.found, next.error]);
  Object.assign(clashes, next);
  if (same || document.body.classList.contains("dragging")) return;
  const inPanel = $("clashes").contains(document.activeElement);
  keepFocus(() => {
    drawTable();
    drawDetails();
    drawIssues();
    drawClashes();
    if ($("missing").open) drawMissing();
  });
  // What had the focus can be gone, now that it is settled.
  if (inPanel && clashes.open && document.activeElement === document.body) document.querySelector('[data-focus="close clashes"]').focus();
}

$("clash-link").onclick = () => toggleClashes(openTab !== "mods" || !clashes.open);
