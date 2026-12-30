// The way to modded lobbies from here. The list of them is in the game's main menu, and nothing else
// in this window says so. It is added to the page from here, like the switch in toggle.js.
addEventListener("DOMContentLoaded", () => {
  const note = document.getElementById("steam-note");
  if (!note) return; // The picture shown while the game starts.
  const link = Object.assign(document.createElement("button"), { id: "modded-lobbies", className: "link", textContent: "Modded lobbies" });
  note.parentElement.before(link);
  const about = "Modded Multiplayer is a menu in Defilade for lobbies that are played with mods. It shows which mods each lobby has and which of them you don't have yet. You can also host your own. It is experimental: it hasn't been tried with other players yet.";
  // Found during a game (fresh.rs). The game says then to press the button for the update, so it has to be here.
  window.__TAURI__.event.listen("manager-newer", async ({ payload }) => {
    // The window's own check may be under way, and may get no answer.
    while (manager.state === "checking") await new Promise((done) => setTimeout(done, 200));
    manager = { state: "done", ...payload };
    drawOptions();
    drawIssues();
  });
  const open = "Leave the manager open while you play, because modded lobbies need it.";
  link.onclick = async () => {
    if (!view.game || view.extender !== "installed") return void (await ask(`${about}\n\nIt needs DefiladeSE, like all mods. Install that first.`, "OK"));
    if (!(await invoke("multiplayer_mods"))) {
      if (!(await ask(`${about}\n\nIt is turned off at the moment. Once it's on, everybody in a lobby is asked whether mods may be on, and mods that hold back online run in full if everyone agrees. Everybody in a lobby with you can see which mods you have on. You can turn it off again under Options.`, "Turn it on"))) return;
      await run(async () => {
        await invoke("set_multiplayer_mods", { on: true });
        document.getElementById("lobby-mods").checked = true;
      });
      if (!(await invoke("multiplayer_mods"))) return; // The message says why.
    }
    if (!view.check_updates) {
      if (!(await ask("Modded lobbies only open while the manager knows that it's the newest version, because it decides for everybody which mods run. So it has to look for updates by itself. That is turned off at the moment.", "Turn it on"))) return;
      await run(() => invoke("set_check_updates", { on: true }));
      if (!view.check_updates) return;
    }
    if (manager.newer?.length) return void (await ask(`${managerNews()} Update it first. Modded lobbies only open with the newest one, because it decides for everybody which mods run.`, "OK"));
    if (view.running) return void (await ask(`${about}\n\nLook for it in Defilade's main menu. If it isn't there, close Defilade and press Play here: it only comes with a game that starts after it was turned on. ${open}`, "OK"));
    if (await ask(`${about}\n\nPress Play, then choose Modded Multiplayer in Defilade's main menu. ${open}`, "Play")) document.getElementById("play").click();
  };
});
