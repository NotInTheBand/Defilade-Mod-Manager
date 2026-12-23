// dmm-lobby-mods-not-for-release
//
// In the window with a lobby's mods (ui/missing.js): closes the game and comes back to the same
// lobby with the host's preset, for what can't be loaded into a running game.
addEventListener("DOMContentLoaded", () => {
  if (!document.getElementById("missing")) return; // The picture shown while the game starts.
  const act = Object.assign(document.createElement("button"), { id: "missing-back" });
  const about = Object.assign(document.createElement("span"), { className: "muted" });
  const row = Object.assign(document.createElement("div"), { hidden: true });
  row.append(about, act);
  document.getElementById("missing-note").before(row);

  const turnedOn = () => withNeeds(getting.list.map(copyOf).filter((m) => m && !m.enabled));
  // Written down only now, because that isn't always possible while the game runs.
  const accept = async () => {
    for (const mod of turnedOn()) if (unasked(checkOf(mod)).length) await trust(mod);
  };

  const leave = async () => {
    say("Closing Defilade. This takes a few seconds…");
    await invoke("lobby_leave");
  };

  const back = async () => {
    await invoke("lobby_return", { preset: getting.preset });
  };

  // Each step can fail by itself, so the window comes back and says where it stands.
  const go = async (steps, done) => {
    $("missing").close();
    let good = false;
    await run(async () => {
      for (const step of steps) await step();
      good = true;
    }, done);
    if (good && steps.includes(back)) return;
    getting.note = $("message-text").textContent;
    showMissing();
  };

  const start = async () => {
    const steps = view.running ? [leave, accept, back] : [accept, back];
    $("missing").close();
    await checkFiles();
    // Turning on what is on the list needs the same yes as everywhere else.
    if (await sureAbout(turnedOn(), "Turn on")) return go(steps, "Defilade is starting and goes back to the lobby");
    showMissing();
  };

  let turn = 0;
  addEventListener("missing-drawn", async () => {
    const now = ++turn;
    let where = { open: false, left: false };
    if (getting.preset) where = await invoke("lobby_here").catch(() => where);
    if (now !== turn) return; // Drawn again since.
    const left = toGet().length;
    const needed = toRestart().length + outOfOrder().length + notListed().length + getting.remains.size;
    const close = where.open && left && !view.adding;
    const restart = where.open && !left && needed;
    const shown = Boolean(close || restart || where.left);
    row.hidden = !shown;
    row.style.cssText = shown ? "display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-top: 12px; font-size: 13px" : "";
    act.style.flex = "none";
    act.classList.toggle("primary", Boolean(where.left ? !left : restart && !toLoad().length));
    act.textContent = where.left ? "Go back to the lobby" : close ? "Close Defilade to add them" : "Restart into the lobby";
    about.textContent = where.left ? `Defilade starts with exactly the mods of ${plain(getting.preset)} and joins the lobby again, if it is still open and has a place.`
      : close ? "You leave the lobby for that, and can go back to it from here afterwards."
      : "A restart takes you out of the lobby and back in, with exactly the mods on the list. You may get another seat.";
    act.onclick = close ? () => go([leave], "Defilade is closed. Add the mods, then go back to the lobby.") : start;
  });
});
