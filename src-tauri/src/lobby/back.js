// dmm-lobby-mods-not-for-release
//
// Closes the game and comes back to the same lobby with the host's preset, for what can't be
// loaded into a running game. A row in the window with a lobby's mods (ui/missing.js) begins it.
// From then on a bar in the main window says where the player stands and what they can do, until
// they are back or give it up. It is there again after the manager was closed.
addEventListener("DOMContentLoaded", () => {
  if (!document.getElementById("missing")) return; // The picture shown while the game starts.
  const make = (tag, props = {}, ...children) => {
    const node = Object.assign(document.createElement(tag), props);
    node.append(...children);
    return node;
  };
  const act = make("button", { id: "missing-back" });
  const about = make("span", { className: "muted" });
  const row = make("div", { hidden: true }, about, act);
  $("missing-note").before(row);
  const text = make("p");
  const does = make("div");
  const bar = make("div", { id: "lobby-back", hidden: true }, text, does);
  bar.setAttribute("role", "status");
  $("message").after(bar);

  let where = { open: false, alone: false, own: false, back: null };
  let busy = false;
  const BACK = ["You're back in the lobby.", "You're back. The match has already begun."];
  // What is still to do once a game that closes slowly is gone.
  let onward = { steps: [], until: 0 };

  // What the preset turns on that is off now, for the same question as everywhere else.
  const turnedOn = (mods) => withNeeds((mods ?? getting.list).map(copyOf).filter((m) => m && !m.enabled));
  // Written down only once the game is closed, because that isn't always possible before.
  const accept = (mods) => async () => {
    for (const mod of mods) if (unasked(checkOf(mod)).length) await trust(mod);
  };
  const leave = async () => {
    say("Closing Defilade. This takes a few seconds…");
    await invoke("lobby_leave", { preset: getting.preset });
    held.clear();
  };
  let copy = true; // Of the saves, before the start.
  const back = () => invoke("lobby_return", { copy });

  // Each step can fail by itself. The bar then says where the player stands.
  const go = async (steps, done = "") => {
    busy = true;
    $("missing").close();
    let good = false;
    await run(async () => {
      for (const step of steps) await step();
      good = true;
    }, done);
    busy = false;
    await look();
    const problem = $("message-text").textContent;
    if (!good && steps.includes(back) && problem.startsWith(NOT_COPIED) && (await askWithoutCopy(problem))) {
      copy = false;
      good = await go([back], done);
      copy = true;
      return good;
    }
    if (where.back?.step === "closing") {
      say(""); // The bar says it.
      onward = { steps: steps.slice(1), until: Date.now() + 300000 };
    }
    return good;
  };

  const start = async (mods, first = []) => {
    if (busy) return;
    const wasOpen = $("missing").open;
    $("missing").close();
    await checkFiles();
    const on = turnedOn(mods);
    if (await sureAbout(on, "Turn on")) {
      if (await go([...first, accept(on), back]) || !where.open) return;
      getting.note = $("message-text").textContent; // Still in the lobby, so nothing has changed.
    }
    if (wasOpen) showMissing();
  };

  const close = async () => {
    if (!(await go([leave])) && where.open) getting.note = $("message-text").textContent;
    showMissing();
  };

  const retry = () => go([back]);
  // What the window knew stays, if it had this list before.
  const seeMods = () => (getting.preset === where.back.preset ? showMissing() : getForGame({ name: where.back.preset, made: false }, where.back.mods));
  const forget = () => run(() => invoke("lobby_forget")).then(look);
  const putBack = async () => {
    const { was } = where.back;
    if (view.presets.edited) return switchPreset(was); // It asks about the changes first.
    await go([() => invoke("preset_switch", { name: was }), () => invoke("lobby_forget")], `Back to ${was}`);
  };

  // ---- The bar ----

  // [text, [button, what it does], ...]. The first button is the one that most people want.
  function says(b) {
    const list = plain(b.preset);
    const missing = (b.mods ?? []).filter((m) => !copyOf(m));
    const get = missing.length > 0 && [missing.length === 1 ? "Get the missing mod" : `Get the ${missing.length} missing mods`, seeMods];
    const again = [b.open ? "Go back to the lobby" : "Start Defilade", () => start(b.mods)];
    const never = ["Forget it", forget];
    // Only while the lobby's preset is still in use.
    const own = b.was && inUse() === b.preset && [`Back to ${plain(b.was)}`, putBack];
    const updated = b.updated ? " Steam has updated Defilade since, so the others need the new version too." : "";
    const without = missing.length ? `, without ${named(missing.map((m) => m.name))}` : "";
    const starts = b.open ? "Going back starts Defilade" : "Defilade starts";
    const mods = b.mods ? ` ${starts} with the mods of ${list}${without}.` : ` The preset for it is gone. ${starts} with the mods that are on now.`;
    const how = b.open ? `${b.own ? " Somebody else leads the lobby now, and you come back as a player." : ""}${mods}`
      : ` Nobody else was in it, so it has closed, and you can open a new one.${mods}`;
    switch (b.step) {
      case "closing": return ["Defilade is still closing. If it doesn't, press Stop game. The way back to the lobby is kept."];
      case "left": return [`You left the lobby to change mods.${how}${updated}`, ...(get ? [get] : []), again, own || never];
      case "again": return [`Defilade closed again before you were in the lobby.${how}${updated}`, again, ...(get ? [get] : []), own || never];
      case "coming": return ["Going back to the lobby. This can take a minute."];
      case "slow": return ["Steam hasn't started Defilade yet. It may be updating it, or asking you something in its own window.", ["Ask Steam again", retry]];
      case "missed": return [`Defilade is running, but you aren't in the lobby. ${b.why || "It may be full, closed or already playing."}${updated}`, ["Try again", retry], never];
      case "vanilla": return b.open ? ["Defilade is running without mods, because it was started from Steam. Close it, then you can go back to the lobby from here.", never] : null;
      case "elsewhere": return view.running && b.open ? ["Defilade is running, but you aren't back in the lobby.", ["Go there now", retry], never] : null;
      case "after": {
        if (!own && !b.open) return null;
        return [b.open ? "Defilade closed while you were in the lobby." : `Your mods are still those of ${list}.`,
          ...(b.open ? [["Go back to the lobby", () => start(b.mods)]] : []), ...(own ? [own] : []), [b.open ? "Forget it" : "Keep them", forget]];
      }
      default: return null;
    }
  }

  let drawn = "";
  function drawBar() {
    const said = where.back && !busy ? says(where.back) : null;
    const now = JSON.stringify(said);
    bar.hidden = !said;
    // Play would lead to the main menu, with the mods from before. So only one button stands out.
    $("play").classList.toggle("primary", !said || !where.back.open || !["left", "again", "after"].includes(where.back.step));
    bar.style.cssText = said ? "flex: none; display: flex; align-items: center; gap: 12px; padding: 8px 14px; border-bottom: 1px solid var(--line); background: var(--picked)" : "";
    if (!said || now === drawn) return drawn = now;
    drawn = now;
    const [line, ...buttons] = said;
    text.style.cssText = "flex: 1; min-width: 0; overflow-wrap: anywhere";
    text.textContent = line;
    // Names of presets can be long.
    does.style.cssText = "flex: none; max-width: 65%; display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px";
    keepFocus(() => does.replaceChildren(...buttons.map(([name, action], i) => {
      const node = make("button", { textContent: name, onclick: action, className: i || name === "Forget it" ? "" : "primary" });
      node.dataset.focus = `lobby-back ${name}`;
      node.style.cssText = "display: inline-block; max-width: 220px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap";
      node.title = name;
      return node;
    })));
  }

  // ---- The row in the window with the mods ----

  const needed = () => toRestart().length + outOfOrder().length + notListed().length + view.remains.length;

  // Two who restart at the same time would both come back to a lobby that is gone.
  const alone = (text) => (where.away ? `${plain(where.away)} is restarting and will be back here. Wait for that, because the lobby closes if you leave it now.` : text);

  function drawRow() {
    // One without a link may be nowhere to be found, and that shouldn't keep anybody here.
    const left = canGet().filter((i) => i.page).length;
    // Coming back with the same wrong version would help nobody.
    const other = toSwapClosed().length + atClose().length;
    const step = where.back?.step;
    const gone = Boolean(getting.preset) && where.back?.preset === getting.preset && (step === "left" || step === "again");
    const open = Boolean(getting.preset) && where.open;
    const toClose = open && ((left && !view.adding) || other);
    const restart = open && !toClose && !waitingFiles().length && lookedForAll() && needed(); // One thing after the other.
    const shown = Boolean(toClose || restart || gone);
    row.hidden = !shown;
    row.style.cssText = shown ? "display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-top: 12px; font-size: 13px" : "";
    if (!shown) return;
    act.style.flex = "none";
    // A mod that only this player has keeps nobody from playing, so that restart is an offer.
    const must = needed() > notListed().length;
    // Once this window was closed, no download can be added before Defilade is closed.
    const first = toClose && !view.adding && !toLoad().length;
    const blocked = where.alone && where.away;
    act.classList.toggle("primary", !blocked && Boolean(gone ? !left && !["missing-next", "missing-found", view.running && "missing-on"].some((id) => $(id)?.matches(".primary:not([hidden])"))
      : first || (must && restart && !canGet().length && !otherOn().length && !toLoad().length)));
    if (first && !blocked) $("missing-next").classList.remove("primary");
    // It switches to the preset as well.
    if (act.classList.contains("primary")) for (const id of ["missing-use", "missing-on"]) $(id).classList.remove("primary");
    const come = where.own ? "Somebody else leads the lobby from then on, and you come back as a player." : "Your seat may be taken by then.";
    if (gone) {
      const back = where.back.open;
      act.textContent = back ? "Go back to the lobby" : "Start Defilade";
      about.textContent = `Defilade starts with exactly the mods of ${plain(getting.preset)}${left ? " that you have" : ""}${back ? " and joins the lobby again, if it is still open and has a place." : ". The lobby has closed, because nobody else was in it."}`;
      act.onclick = () => start(where.back.mods);
    } else if (toClose) {
      act.textContent = `Close Defilade to add ${left + other === 1 ? "it" : "them"}`;
      about.textContent = where.alone ? alone("You are alone in the lobby, so it closes too. Open a new one afterwards.")
        : `You leave the lobby for that, and can go back to it from here. ${come}`;
      act.onclick = close;
    } else {
      act.textContent = where.alone ? "Restart Defilade" : "Restart into the lobby";
      about.textContent = where.alone ? alone("You are alone in the lobby, so a restart closes it. Open a new one afterwards.")
        : `A restart takes you out of the lobby and back in, with exactly the mods on the list${left ? " that you have" : ""}${getting.unnamed ? ", so without those it doesn't name" : ""}.${otherOn().length ? ` ${named(otherOn().map((i) => i.name))} would still be the wrong one.` : ""} ${come}`;
      act.onclick = () => start(null, [leave]);
    }
  }

  // ---- Looking ----

  let turn = 0;
  const inUse = () => view.presets?.list.find((p) => p.current)?.name ?? "";
  let used = "";
  // The last switch by hand. The way back may turn up a moment later than the switch.
  let switched = null;
  // The player can also switch to the lobby's preset themselves, before they go back.
  async function noticeSwitch() {
    const [was, preset] = [used, inUse()];
    if (busy) return;
    used = preset;
    if (was && was !== preset) switched = { was, preset, at: Date.now() };
    if (switched && (switched.preset !== preset || Date.now() - switched.at > 10000)) switched = null;
    if (switched && where.back?.preset === preset && !where.back.was) {
      const from = switched.was;
      switched = null;
      await invoke("lobby_use", { preset, was: from }).then(look, () => {});
    }
  }
  async function look() {
    if (!view.game) return; // Nothing has been read yet.
    const now = ++turn;
    // Someone who reads that a restart is needed may well close the game themselves.
    const waits = view.running && getting.preset && (toGet().length || otherOn().length || needed());
    const next = await invoke("lobby_here", { preset: waits ? getting.preset : "" }).catch(() => null);
    if (now !== turn || !next) return;
    // The window doesn't look by itself while the game is closed.
    if (next.running !== view.running && !busy) refresh().catch(() => {});
    const came = next.back?.step === "arrived" && where.back && where.back.step !== "arrived";
    where = next;
    // The game knows which files others have, and the list only their versions.
    const others = new Set(where.open ? where.other_files : []);
    if ([...others].join() !== [...getting.otherFiles].join()) {
      getting.otherFiles = others;
      if ($("missing").open) redrawMissing(); // This looks again.
    }
    if (came && next.back.open) say(BACK[Number(Boolean(where.begun))]);
    // Old news once the game has closed again.
    else if (next.back?.step !== "arrived" && BACK.includes($("message-text").textContent)) say("");
    drawBar();
    drawRow();
    if (next.back?.step === "left" && onward.until && !busy) {
      const { steps, until } = onward;
      onward = { steps: [], until: 0 };
      if (steps.length && Date.now() < until) go(steps);
    }
  }
  // ---- What the player asked for in the game ----

  // "Get missing mods" in the game does here what pasting its list would do. Nothing is downloaded
  // or loaded by that. If something else is open here, it waits until that is done.
  let asked = 0;
  let taking = false;
  async function take() {
    const other = document.querySelector("dialog[open]:not(#missing)");
    if (taking || busy || !where.open || !view.running || !view.live || !view.presets || other || document.body.inert) return;
    taking = true;
    try {
      const [number, list, known] = await invoke("lobby_wanted", { seen: asked }) ?? [];
      if (number && !document.querySelector("dialog[open]:not(#missing)") && !document.body.inert) {
        asked = number; // Whatever is wrong with it stays wrong, and Ctrl+V tells what.
        const read = await invoke("read_list", { text: list });
        // This window was closed and opened again. If everything is on, there is nothing to show.
        const on = (m) => view.mods.some((v) => v.id === m.id && v.enabled);
        if (known && read.mods.every(on)) return;
        const again = replaces() && read.name.startsWith(getting.preset);
        const kept = await invoke("preset_keep_list", { text: list, name: again ? getting.preset : read.name, instead: replaces() });
        await refresh();
        getForGame(kept, read.mods, read.lost + read.unnamed);
        await invoke("lobby_opened", { number });
      }
    } catch (e) {
      if (!$("missing").open) say(String(e), true);
    } finally {
      taking = false;
    }
  }
  setInterval(take, 1000);

  setInterval(noticeSwitch, 300); // Before they can switch once more.
  // At once with what is known, or two buttons would light up until the answer is there.
  addEventListener("missing-drawn", () => {
    if (view.game) drawRow();
    look();
  });
  // The host may send a newer list while the game is closed. The way back then leads there with it.
  let before = "";
  $("paste-form").addEventListener("submit", () => {
    const own = switched?.preset === inUse() ? switched.was : inUse();
    before = where.back && !view.running ? own : "";
  }, true);
  $("paste").addEventListener("close", async () => {
    const [was, preset] = [before, $("paste-name").value.trim()];
    before = "";
    if (!was || was === preset) return;
    await invoke("lobby_use", { preset, was }).catch(() => {});
    look();
  });
  const first = setInterval(() => {
    if (!view.game) return;
    clearInterval(first);
    look();
  }, 200);
  setInterval(() => {
    if (!busy && (view.running || view.guarded || where.open || where.back)) look();
  }, 3000);
});
