// The page for The Scenario Box: scenarios with what they need, and the lobbies the game saw last.
// Loaded after main.js and pages.js, which it builds on.

const BOX = "scenario_box";
let scenes = { list: [], seen: null, error: "" };
let scenesDrawn = "";
let looking = 0; // When the game was asked to look for lobbies, until it has.

const boxMod = () => view.mods.find((m) => m.id === BOX && m.enabled) ?? view.mods.find((m) => m.id === BOX && !m.problem);
const canAskGame = () => view.running && view.guarded && Boolean(boxMod()?.enabled);

async function readScenes() {
  try {
    const [list, seen] = await Promise.all([invoke("scenario_list"), invoke("lobby_list")]);
    Object.assign(scenes, { list, seen, error: "" });
  } catch (e) {
    scenes.error = String(e);
  }
  drawScenes();
}

async function readLobbies() {
  if (openTab !== "scenarios" || document.hidden || scenes.error) return;
  try {
    const seen = await invoke("lobby_list");
    if (looking && (seen && seen.age < (Date.now() - looking) / 1000 + 1 || Date.now() - looking > 15000)) {
      if (!(seen && seen.age < 20)) say("Defilade didn't look for lobbies. It only does at the main menu, with no window of The Scenario Box open.", true);
      looking = 0;
    }
    scenes.seen = seen;
  } catch {
    return; // Reading the page again says why.
  }
  drawScenes();
}
setInterval(readLobbies, 2000);

const fits = (...texts) => texts.join(" ").toLowerCase().includes($("scenes-find").value.trim().toLowerCase());

// ---- What a scenario needs ----

const modOf = (need) => need.key && view.mods.find((m) => sameKey(m, need.key));
const isOff = (need) => Boolean(need.key) && !need.on;
const missingOf = (needs) => needs.filter((n) => !n.key);
const off = (needs) => needs.filter(isOff).map(modOf).filter(Boolean);

// Turns on what is off, after the usual questions. True if all of it is on then.
async function turnOn(needs) {
  const mods = off(needs);
  if (mods.length) await setAllEnabled(mods, true, `Turned on ${named(mods.map((m) => m.name))}`);
  await readScenes();
  return mods.every((m) => view.mods.some((o) => o.id === m.id && o.enabled));
}

async function playScene(scene) {
  if (!(await turnOn(scene.needs))) return;
  const wish = { what: "scenario", pack: scene.pack, scenario: scene.scenario };
  await inGame(wish, `Go to Defilade's main menu. ${scene.title} is chosen there.`);
}

// In the game that runs, or in a new one.
async function inGame(wish, done) {
  const ask = () => invoke("scenario_wish", { wish });
  if (canAskGame()) await run(ask, done);
  else await start(ask);
}

const openLobbies = async () => {
  const box = boxMod();
  if (!box.enabled) await setAllEnabled([box], true);
  if (boxMod()?.enabled) await inGame({ what: "lobbies" }, "Go to Defilade's main menu. The list opens there.");
};

const findLobbies = () => run(async () => {
  await invoke("scenario_wish", { wish: { what: "find" } });
  looking = Date.now();
}, "Defilade is looking for lobbies…");

function needRow(need, where) {
  const [text, className] = need.on ? ["On", "muted"] : need.key ? ["Off", "warn"] : ["Not installed", "warn"];
  const more = !need.key && button(`page ${where} ${need.id}`, "link",
    () => (need.page ? run(() => invoke("open_need_page", { page: need.page })) : openPage("mods")), need.page ? "Nexus page" : "Find it");
  if (more) more.setAttribute("aria-label", need.page ? `Open the Nexus Mods page for ${need.name}` : `Find ${need.name} on Nexus Mods`);
  return el("li", "", el("span", "", need.name), more, el("span", className, text));
}

function needList(needs, where) {
  return needs.length > 0 && el("ul", "needs", ...needs.map((n) => needRow(n, where)));
}

// ---- Scenarios ----

const minutes = (n) => (n ? `about ${count(n, "minute")}` : "");
const dotted = (parts) => parts.filter(Boolean).join(" · ");

function sceneCard(scene) {
  const id = `${scene.pack}/${scene.scenario}`;
  const missing = missingOf(scene.needs);
  const others = scene.needs.filter((n) => n.id !== BOX && n.id !== scene.pack);
  const n = off(scene.needs).length;
  const label = canAskGame() ? "Show in Defilade" : n ? `Turn on ${n === 1 ? "1 mod" : `${n} mods`} and play` : "Play";
  const play = button(`play ${id}`, "primary", () => playScene(scene), label);
  play.setAttribute("aria-label", `${label}: ${scene.title}`);
  play.disabled = missing.length > 0 || scene.unfinished || (view.running && (!canAskGame() || n > 0));
  const why = scene.unfinished ? "Its map isn't chosen yet, so it can't be played."
    : missing.length ? `Needs ${named(missing.map((m) => m.name))}, which you don't have.`
      : view.running && n > 0 ? "Close Defilade to turn on what it needs." : "";
  const get = missing.length > 0 && button(`get ${id}`, "", () => getNeeds(scene.title, scene.needs), missing.length === 1 ? "Get it" : `Get these ${missing.length}`);
  return el("section", "scene",
    el("div", "scene-top", el("div", "", el("h3", "", scene.title),
      el("p", "muted", dotted([scene.group, minutes(scene.minutes), scene.seats > 1 && `1 to ${scene.seats} players`]))), play),
    scene.about && el("p", "scene-about", scene.about),
    needList(others, id),
    why && el("p", "warn", why), get);
}

// ---- Lobbies ----

const STATES = { open: "waiting", starting: "starting", ready: "starting", playing: "playing" };

function ago(seconds) {
  if (seconds < 60) return "just now";
  if (seconds < 3600) return `${count(Math.floor(seconds / 60), "minute")} ago`;
  if (seconds < 86400) return `${count(Math.floor(seconds / 3600), "hour")} ago`;
  return `${count(Math.floor(seconds / 86400), "day")} ago`;
}

// Scenarios that more than one lobby plays, those with the most players first.
function popular(lobbies) {
  const all = new Map();
  for (const l of lobbies) {
    const one = all.get(l.title) ?? { title: l.title, lobbies: 0, people: 0 };
    one.lobbies += 1;
    one.people += l.people;
    all.set(l.title, one);
  }
  return [...all.values()].filter((o) => o.lobbies > 1).sort((a, b) => b.people - a.people).slice(0, 3);
}

function lobbyCard(lobby, i) {
  const id = `lobby ${i}`;
  const mods = off(lobby.needs);
  const turn = mods.length > 0 && button(`on ${id}`, "", () => turnOn(lobby.needs), mods.length === 1 ? "Turn it on" : `Turn on these ${mods.length}`);
  if (turn) turn.disabled = view.running;
  const missing = missingOf(lobby.needs).length;
  const get = missing > 0 && button(`get ${id}`, "", () => getNeeds(lobby.title, lobby.needs), missing === 1 ? "Get the missing mod" : `Get the ${missing} missing mods`);
  return el("section", "scene",
    el("h3", "", lobby.title),
    el("p", "muted", dotted([`${lobby.people} of ${Math.max(lobby.seats, lobby.people)} players`, lobby.versus ? "against each other" : "together", minutes(lobby.minutes), STATES[lobby.state] ?? "", lobby.locked && "password"])),
    lobby.about && el("p", "scene-about", lobby.about),
    lobby.needs.length > 0 && el("p", "muted", "Needs these mods:"),
    needList(lobby.needs, id),
    (turn || get) && el("div", "buttons wrap", turn, get),
    !lobby.same_game && el("p", "warn", "The host has another version of Defilade."),
    lobby.have && el("p", "muted", "You have this scenario."));
}

function drawLobbies() {
  const { seen } = scenes;
  const lobbies = (seen?.lobbies ?? []).filter((l) => fits(l.title, l.about)).sort((a, b) => b.people - a.people);
  const top = popular(seen?.lobbies ?? []);
  const find = button("find-lobbies", "", findLobbies, icon("refresh"), looking ? "Looking…" : "Look again");
  find.disabled = !canAskGame() || Boolean(looking);
  const about = !seen ? "No list yet. When you look for lobbies in the game, they show up here too."
    : `${seen.lobbies.length ? count(seen.lobbies.length, "lobby", "lobbies") : "No lobbies"}, seen ${ago(seen.age)}.${seen.age > 900 ? " Some may have closed since." : ""}${seen.lobbies.length ? " You join them in the game." : ""}`;
  return [
    el("div", "scenes-head", el("h2", "", "Open lobbies"), find,
      button("open-lobbies", "", openLobbies, view.running ? "Show in Defilade" : "Open in Defilade")),
    el("p", "muted", `${about}${canAskGame() ? "" : " Only the game can look for new ones."}`),
    top.length > 0 && el("p", "", `Popular now: ${top.map((t) => `${t.title} (${t.lobbies} lobbies, ${count(t.people, "player")})`).join(", ")}`),
    ...lobbies.map(lobbyCard),
  ].filter(Boolean);
}

// ---- Drawing ----

function drawScenes() {
  const there = Boolean(boxMod());
  $("tab-scenarios").hidden = !there;
  if (!there && openTab === "scenarios") showTab("mods");
  if (openTab !== "scenarios") return;
  const { seen, error } = scenes;
  const list = scenes.list.filter((s) => fits(s.title, s.group, s.about));
  // The age only counts in the way it is shown.
  const now = JSON.stringify([list, seen?.lobbies, seen && ago(seen.age), error, looking, $("scenes-find").value, view.running, view.guarded, view.mods.map((m) => m.enabled)]);
  if (now === scenesDrawn) return;
  scenesDrawn = now;
  keepFocus(() => {
    $("scenes-list").replaceChildren(
      ...(error ? [el("p", "warn", error)] : list.length ? list.map(sceneCard) : [el("p", "muted", scenes.list.length ? "No scenario fits the filter." : "No scenarios yet. Drag a scenario's file onto this window to add it.")]));
    $("lobby-list").replaceChildren(...drawLobbies());
  });
}

$("scenes-find").oninput = drawScenes;
