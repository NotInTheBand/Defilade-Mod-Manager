const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

const EXTENDER = {
  missing: "Most mods need Defilade Script Extender (DefiladeSE). Download its .zip from Nexus Mods, then install it here like any mod.",
  needs_reinstall: "DefiladeSE is switched off, which usually follows a game update. Install its .zip again to turn mods back on.",
};
const EXTENDER_MAC = "Most mods need Defilade Script Extender (DefiladeSE). On Mac it has to be installed by hand for now. Its Nexus Mods page has the Mac version.";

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
  const { game, mods, extender } = await invoke("load");
  $("path").textContent = game ? game.dir : "Defilade wasn't found.";
  $("choose").textContent = game ? "Change folder" : "Choose folder";
  for (const id of ["play", "open", "install"]) $(id).disabled = !game;

  $("extender").hidden = !game || extender === "installed";
  $("extender-text").textContent = game?.build === "mac" ? EXTENDER_MAC : EXTENDER[extender] ?? "";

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
$("refresh").onclick = () => run(async () => {});
$("open").onclick = () => run(() => invoke("open_mods"));
$("play").onclick = () => run(() => invoke("play"), "Starting Defilade through Steam");
$("extender-page").onclick = () => run(() => invoke("open_extender_page"));
run(async () => {});
