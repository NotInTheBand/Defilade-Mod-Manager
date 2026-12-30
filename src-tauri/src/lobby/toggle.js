// The switch "Allow Multiplayer Mods" under Options. It is added to the page from here, so that a
// build without the feature has nothing of it.
addEventListener("DOMContentLoaded", async () => {
  const before = document.getElementById("choose")?.previousElementSibling?.previousElementSibling;
  if (!before) return; // The picture shown while the game starts.
  const { invoke } = window.__TAURI__.core;
  const make = (tag, props, ...children) => {
    const node = Object.assign(document.createElement(tag), props);
    node.append(...children);
    return node;
  };
  const box = make("input", { type: "checkbox", id: "lobby-mods" });
  const note = make("small", { textContent: "Adds Modded Multiplayer to Defilade's main menu, where you find and host lobbies with mods. In every lobby, everyone is asked whether mods may be on. If all agree, mods that hold back online run in full. Everybody in a lobby with you can see which mods you have on and their versions. Counts from the next Play." });
  const more = make("small", { textContent: "Leave the manager open while you play. Modded lobbies only open if it's the newest version, so \"Look for updates by itself\" has to be on, too." });
  // Which of the player's own unfinished mods nobody else hears of. Read when it is opened, because mods come and go.
  const list = make("div", {});
  const keep = make("details", {},
    make("summary", { textContent: "Mods I'm building, only for me" }),
    make("p", { textContent: "Nobody in a lobby is told that these run, and nobody votes on them. They run whatever others answer, so use this only for your own mods that run on your PC alone. The change counts at once, except in a match that has begun." }),
    list,
  );
  keep.style.marginBottom = "12px";
  keep.ontoggle = async () => {
    if (!keep.open) return;
    try {
      const mods = await invoke("private_mods");
      list.replaceChildren(...mods.map(([id, name, on]) => {
        const one = make("input", { type: "checkbox", checked: on });
        const wrong = make("small", {});
        one.onchange = async () => {
          try {
            await invoke("set_private_mod", { id, on: one.checked });
            wrong.textContent = "";
          } catch (e) {
            one.checked = !one.checked;
            wrong.textContent = String(e);
          }
        };
        return make("label", { className: "switch" }, one, make("span", {}, name, wrong));
      }));
      if (!mods.length) list.textContent = "No mods are on.";
    } catch (e) {
      list.textContent = String(e);
    }
  };
  before.before(
    make("h2", { textContent: "Modded lobbies (experimental)" }),
    make("p", { textContent: "New, and so far mostly tried by one person alone, hardly with other players. Mods can behave oddly online or end a match early. If something goes wrong, turn this off and tell us." }),
    make("label", { className: "switch" }, box, make("span", {}, "Allow Multiplayer Mods", note, more)),
    ...((await invoke("can_keep_mods")) ? [keep] : []),
  );
  box.onchange = async () => {
    try {
      await invoke("set_multiplayer_mods", { on: box.checked });
    } catch (e) {
      box.checked = !box.checked;
      note.textContent = String(e);
    }
  };
  box.checked = await invoke("multiplayer_mods");
});
