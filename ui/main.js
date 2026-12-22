const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

const EXTENDER = {
  missing: "Most mods need Defilade Script Extender (DefiladeSE). Download its .zip from Nexus Mods, then install it here like any mod.",
  needs_reinstall: "Part of DefiladeSE is missing, so mods won't load. Install its .zip again to fix it.",
};
const EXTENDER_MAC = "Most mods need Defilade Script Extender (DefiladeSE). On Mac it has to be installed by hand for now. Its Nexus Mods page has the Mac version.";

let update = { state: "checking" };
let checkedVersion;

function showExtender({ game, extender, extender_version: version }) {
  const outdated = update.state === "outdated" && extender === "installed";
  $("extender").hidden = !game || (extender === "installed" && !outdated);
  if (outdated) {
    const date = new Date(update.published * 1000).toLocaleDateString(undefined, { dateStyle: "long" });
    $("extender-text").textContent = `A newer DefiladeSE came out on ${date}. ${
      game.build === "mac" ? "Its Nexus Mods page has the Mac version." : "Download its .zip, then install it here. Your settings are kept."
    }`;
  } else {
    $("extender-text").textContent = game?.build === "mac" ? EXTENDER_MAC : EXTENDER[extender] ?? "";
  }
  $("se").hidden = !game || extender === "missing";
  $("se-text").textContent = `DefiladeSE ${version ?? ""}: ${
    { checking: "checking for updates…", current: "up to date.", outdated: "update available.", unknown: "can't tell if it's up to date, because its files don't match a published version.", failed: "couldn't check for updates." }[update.state]
  }`;
}

// Runs in the background, so being offline never holds up the rest of the app.
async function checkExtender(view) {
  update = { state: "checking" };
  showExtender(view);
  const version = (checkedVersion = view.extender_version ?? "");
  let result;
  try {
    result = await invoke("check_extender");
  } catch (e) {
    console.warn(e);
    result = { state: "failed" };
  }
  if (version !== checkedVersion) return; // Replaced by a newer check.
  update = result;
  showExtender(await invoke("load"));
}

function say(text, error = false) {
  $("message").textContent = text;
  $("message").hidden = !text;
  $("message").classList.toggle("error", error);
}

// Mod details come from other people's files, so they are only ever set as text.
function el(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text) node.textContent = text;
  return node;
}

function row(mod) {
  const li = el("li", mod.enabled ? "" : "off");
  const toggle = el("input");
  toggle.type = "checkbox";
  toggle.checked = mod.enabled;
  toggle.disabled = Boolean(mod.problem);
  toggle.setAttribute("aria-label", `Turn on ${mod.name}`);
  toggle.onchange = () =>
    run(() => invoke("set_enabled", { root: mod.root, entry: mod.entry, activeFolder: mod.active_folder, enabled: !mod.enabled }));

  const info = el("div", "info");
  info.append(el("h3", "", mod.name));
  const meta = [mod.version && `Version ${mod.version}`, mod.author && `by ${mod.author}`];
  if (meta.some(Boolean)) info.append(el("p", "meta", meta.filter(Boolean).join(" ")));
  if (mod.description) {
    const about = el("p", "about", mod.description);
    about.title = mod.description;
    info.append(about);
  }
  if (mod.problem) info.append(el("p", "warn", mod.problem));
  if (mod.enabled && mod.missing.length)
    info.append(el("p", "warn", `Needs a mod that is off or not installed: ${mod.missing.join(", ")}`));

  const remove = el("button", "", "Remove");
  remove.setAttribute("aria-label", `Remove ${mod.name}`);
  remove.onclick = () => {
    $("confirm-text").textContent = `Remove ${mod.name}? Its files move to the mods_removed folder, so you can get them back.`;
    $("confirm").returnValue = "no";
    $("confirm").onclose = () => {
      if ($("confirm").returnValue === "yes")
        run(() => invoke("remove", { root: mod.root, entry: mod.entry, activeFolder: mod.active_folder }), `Removed ${mod.name}`);
    };
    $("confirm").showModal();
  };
  li.append(toggle, info, remove);
  return li;
}

async function refresh() {
  const view = await invoke("load");
  const { game, mods, extender } = view;
  $("problem").hidden = !view.problem;
  $("problem-text").textContent = view.problem ?? "";
  const modded = extender === "installed" && game.build === "windows";
  $("play").textContent = modded ? "Play with mods" : "Play";
  $("path").textContent = game ? game.dir : "Defilade wasn't found.";
  $("choose").textContent = game ? "Change folder" : "Choose folder";
  for (const id of ["play", "open", "install"]) $(id).disabled = !game;

  showExtender(view);
  if (game && extender !== "missing" && checkedVersion !== (view.extender_version ?? "")) checkExtender(view);

  const on = mods.filter((m) => m.enabled).length;
  $("count").textContent = mods.length ? `${mods.length} installed, ${on} on` : "Mods";
  $("mods").replaceChildren(...mods.map(row));
  $("empty").hidden = !game || mods.length > 0;
}

// Runs an action, shows how it went, then redraws from what is really on disk.
async function run(action, done = "") {
  say("");
  document.body.inert = true;
  try {
    const result = await action();
    say(typeof done === "function" ? done(result) : done);
  } catch (e) {
    say(String(e), true);
  }
  try {
    await refresh();
  } catch (e) {
    say(String(e), true);
  }
  document.body.inert = false;
}

$("choose").onclick = () => run(() => invoke("choose_game"));
$("install").onclick = () =>
  run(() => invoke("install_mods"), (names) => (names.length ? `Installed ${names.join(", ")}` : ""));
$("se-check").onclick = async () => checkExtender(await invoke("load"));
$("refresh").onclick = () => run(async () => {});
$("open").onclick = () => run(() => invoke("open_mods"));
$("play").onclick = () => {
  const modded = $("play").textContent !== "Play";
  run(() => invoke("play"), modded ? "Starting Defilade with mods. Starting it from Steam runs it without them." : "Starting Defilade");
};
$("extender-page").onclick = () => run(() => invoke("open_extender_page"));
run(async () => {});
// Show what changed on disk while the window was in the background.
window.addEventListener("focus", () => { if (!document.body.inert) refresh().catch((e) => say(String(e), true)); });
