// Battle snapshots in developer mode: battles to start straight into, and taking new ones.

let shots = { list: [], state: null };
let shotsProblem = ""; // Why the last thing asked for here didn't work.
let shotsBusy = false;
let shotsDrawn = "";

const megabytes = (bytes) => `${Math.max(1, Math.round(bytes / 1e6))} MB`;
const ENDED = ["", "done", "failed"];

async function readSnapshots() {
  if (!$("snapshots").open || shotsBusy) return;
  try {
    shots = await invoke("snapshot_list");
  } catch (e) {
    shotsProblem = String(e);
  }
  drawSnapshots();
}
setInterval(readSnapshots, 1000);

// Shows what went wrong here, because the message bar is behind this window.
async function askSnapshot(action) {
  if (shotsBusy) return;
  shotsBusy = true;
  shotsProblem = "";
  drawSnapshots();
  try {
    await action();
    await refresh();
  } catch (e) {
    shotsProblem = String(e);
  }
  shotsBusy = false;
  await readSnapshots();
}

async function startSnapshot(shot) {
  if (!view.running && !(await checkedToPlay())) return;
  await askSnapshot(() => invoke("snapshot_ask", { ask: { do: "load", id: shot.id, seconds: 0 } }));
}

async function deleteSnapshot(shot) {
  if (await ask(`Delete the snapshot ${shot.name}? This can't be undone.`, "Delete")) await askSnapshot(() => invoke("snapshot_delete", { id: shot.id }));
}

function rowOf(shot) {
  const about = [`${count(shot.men, "man", "men")}${shot.vehicles ? `, ${count(shot.vehicles, "vehicle")}` : ""}`, momentOf(shot.made), megabytes(shot.size)];
  const warnings = [shot.modded && leftOut(shot.modded), shot.other_game && "Taken with another version of Defilade, so it may not load.", shot.other_mods && "Taken with other mods on than now."].filter(Boolean);
  const start = button(`start ${shot.id}`, "", () => startSnapshot(shot), "Start");
  start.setAttribute("aria-label", `Start ${shot.name}`);
  start.disabled = shotsBusy || gameIsBusy();
  return el("li", "",
    el("span", "", shot.name, el("small", "", about.join(" · ")), warnings.length > 0 && el("small", "", warnings.join(" "))),
    start, iconButton(`delete ${shot.id}`, "bin", `Delete ${shot.name}`, () => deleteSnapshot(shot)));
}

const leftOut = (n) => `A mod changed ${count(n, "soldier, squad or vehicle", "soldiers, squads or vehicles")}. Defilade may have left ${n === 1 ? "it" : "them"} out.`;

// What was in the battle when it was saved, but didn't come back.
function lostText({ missing_men: men, missing_vehicles: vehicles, missing_squads: squads }) {
  const lost = [men && count(men, "man", "men"), vehicles && count(vehicles, "vehicle"), squads && count(squads, "squad")].filter(Boolean);
  return lost.length ? ` Not everything came back. Missing: ${lost.join(", ")}.` : "";
}

// The game is doing something that was asked for.
const gameIsBusy = () => Boolean(shots.state && !ENDED.includes(shots.state.stage));

function stateText({ stage, text, men, want, in_battle }) {
  switch (stage) {
    case "waiting": return in_battle ? `Waiting for ${count(want, "man", "men")}. There are ${men} now.` : "Waiting for a battle to start.";
    case "menu": return "Waiting for the main menu.";
    case "making": return "Starting a battle.";
    case "saving": return "Saving. The game can stand still for a moment.";
    case "loading": return "Loading the battle. This takes as long as loading its map.";
    case "failed": return `That didn't work. ${text}.`;
    case "done": return in_battle ? `Done. ${count(men, "man", "men")} in the battle.` : "Done.";
    default: return in_battle ? `${count(men, "man", "men")} in the battle now.` : "Defilade is open. Start a battle to take a snapshot of it.";
  }
}

function drawSnapshots() {
  const { list, state } = shots;
  const { running } = view;
  const now = JSON.stringify([list, state?.stage, shotsBusy, running]);
  if (now !== shotsDrawn) {
    shotsDrawn = now;
    keepFocus(() => $("snapshot-list").replaceChildren(...(list.length ? list.map(rowOf) : [el("li", "muted", "No snapshots yet.")])));
  }
  $("snapshot-new").textContent = running ? "Take one of the battle you're in" : "Make one";
  $("snapshot-men-label").textContent = running ? "Wait for this many men" : "Number of men";
  $("snapshot-men").placeholder = running ? "Now" : "";
  $("snapshot-men").required = !running;
  $("snapshot-take").textContent = running ? "Take snapshot" : "Make snapshot";
  $("snapshot-take").disabled = shotsBusy || gameIsBusy();
  $("snapshot-about").textContent = running
    ? "Leave the number empty to save the battle as it is right now."
    : "Starts Defilade with a battle of two lines of riflemen and saves it. For any other battle, choose Play, start it yourself, and come back here.";
  $("snapshot-stop").hidden = state?.stage !== "waiting";
  const problem = shotsProblem || (running && !state && "The game was started without developer mode, so it can't take snapshots.");
  let text = problem || (shotsBusy ? "One moment…" : state ? stateText(state) : "");
  if (!problem && state?.testing) text += " This game doesn't touch your campaign. Start Defilade again before you play on in it.";
  const lost = !problem && state ? lostText(state) || (state.modded ? ` ${leftOut(state.modded)}` : "") : "";
  text += lost;
  $("snapshot-state").textContent = plain(text);
  $("snapshot-state").classList.toggle("warn", Boolean(problem || lost) || state?.stage === "failed");
}

$("dev-snapshots").onclick = () => {
  shotsProblem = "";
  $("snapshots").showModal();
  drawSnapshots();
  readSnapshots();
};
$("snapshots-close").onclick = () => $("snapshots").close();
$("snapshot-stop").onclick = () => askSnapshot(() => invoke("snapshot_ask", { ask: { do: "stop" } }));
$("snapshot-form").onsubmit = (e) => {
  e.preventDefault();
  const what = view.running ? "take" : "make";
  askSnapshot(() => invoke("snapshot_ask", { ask: { do: what, name: $("snapshot-name").value, men: $("snapshot-men").valueAsNumber || 0 } }));
};
