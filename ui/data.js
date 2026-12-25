// The tab with the game's numbers. Loaded after main.js and sheets.js, which it builds on.
//
// The numbers are read by a helper in the running game, see numbers in dmm-core. sheets.js draws
// them. This file is what goes around it: turning it on, waiting for the game, and saving.

const numbers = {
  state: null, // { on, have: [{ when, made }] }
  when: "menu",
  data: null, // { reading, notes }
  shown: "",
  problem: "",
};
const LOOK_FOR_NUMBERS_MS = 3000;

async function loadNumbers() {
  try {
    const state = await invoke("numbers_state");
    const there = (when) => state.have.find((h) => h.when === when);
    if (state.have.length && !there(numbers.when)) numbers.when = state.have[0].when;
    const now = there(numbers.when);
    const shown = now ? `${now.when} ${now.made} ${now.build}` : "";
    if (shown !== numbers.shown) numbers.data = now ? await invoke("numbers", { when: numbers.when }) : null;
    Object.assign(numbers, { state, shown, problem: "" });
  } catch (e) {
    Object.assign(numbers, { problem: String(e), shown: "" });
  }
  drawNumbers();
}

let numbersDrawn = "";
function drawNumbers() {
  if (openTab !== "data") return;
  // Drawn anew only when something changed, so a table being read stays where it is.
  const now = JSON.stringify([numbers.state, numbers.shown, numbers.problem, view.running, view.guarded, view.extender, Boolean(view.game)]);
  if (now === numbersDrawn) return;
  numbersDrawn = now;
  const { data } = numbers;
  $("sheets").hidden = !data;
  $("data-start").hidden = Boolean(data);
  if (data) return Sheets.show($("sheets"), data, { compare: (against) => invoke("numbers_changes", { when: numbers.when, against }), extra: numbersBar });
  $("data-start").replaceChildren(...startNumbers());
}

// Before there is anything to show.
function startNumbers() {
  const on = numbers.state?.on;
  const about = [
    el("h2", "", "The numbers behind Defilade"),
    el("p", "", "Every soldier, vehicle, gun, shell and price, how far everything reaches, and every value in the game's scripts. It is read from your own game while it runs, so it is right for your version and the mods you have on."),
    el("p", "muted", "Reading takes a few seconds at the main menu, and once more in your first battle against the computer. It does nothing in matches with other players, changes nothing in the game, and everything stays on this PC."),
  ];
  if (numbers.problem) about.push(el("p", "warn", numbers.problem));
  if (!view.game) return [...about, el("p", "", "Choose the Defilade folder under Mods first.")];
  if (view.extender !== "installed") return [...about, el("p", "", "This needs DefiladeSE. Add it under Mods first.")];
  if (view.running) return [...about, el("p", "", on ? "Defilade is open. The numbers appear here a few seconds after its main menu." : "Defilade is open. Close it first, then start it from here.")];
  return [...about, button("numbers-play", "primary", async () => {
    await run(() => invoke("set_numbers", { on: true }));
    await loadNumbers();
    $("play").click();
  }, on ? "Play and read the numbers" : "Turn on and play")];
}

function numbersBar() {
  const { have, on } = numbers.state;
  const choice = el("select");
  choice.id = "numbers-when";
  choice.setAttribute("aria-label", "When the numbers were read");
  for (const when of ["menu", "match"]) {
    const there = have.some((h) => h.when === when);
    const option = el("option", "", there ? Sheets.WHEN[when] : `${Sheets.WHEN[when]} (not read yet)`);
    Object.assign(option, { value: when, disabled: !there, selected: when === numbers.when });
    choice.append(option);
  }
  choice.onchange = () => {
    numbers.when = choice.value;
    loadNumbers().then(() => $("numbers-when")?.focus());
  };
  const again = el("input");
  Object.assign(again, { type: "checkbox", checked: on, id: "numbers-again" });
  again.onchange = async () => {
    await run(() => invoke("set_numbers", { on: again.checked }));
    await loadNumbers();
    $("numbers-again")?.focus();
  };
  const save = (kind) => run(() => invoke("export_numbers", { when: numbers.when, kind }), (path) => (path ? `Saved as ${path}` : ""));
  return el("div", "data-bar",
    choice,
    button("numbers-page", "", () => save("page"), "Save as web page"),
    button("numbers-csv", "", () => save("csv"), "Save as CSV"),
    button("numbers-ai", "", showNumbersForAi, "Use with AI"),
    el("label", "tick", again, "Read again with every Play"));
}

async function showNumbersForAi() {
  const setup = await invoke("numbers_setup");
  $("ai-command").value = setup.command;
  $("ai-config").value = setup.config;
  $("ai-copied").textContent = "";
  $("ai").showModal();
}

for (const [from, id] of [["ai-command-copy", "ai-command"], ["ai-config-copy", "ai-config"]]) {
  $(from).onclick = async () => {
    try {
      await navigator.clipboard.writeText($(id).value);
      $("ai-copied").textContent = "Copied";
    } catch {
      $(id).select();
      $("ai-copied").textContent = "Press Ctrl+C to copy it";
    }
  };
}
$("ai-close").onclick = () => $("ai").close();

setInterval(() => {
  if (openTab === "data" && view.running && !document.hidden && !occupied()) loadNumbers();
}, LOOK_FOR_NUMBERS_MS);
