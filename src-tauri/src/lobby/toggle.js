// dmm-lobby-mods-not-for-release
//
// The switch "Allow Multiplayer Mods" under Options. Not in `ui`, because everything there goes
// into the programs for players. A development build adds this to the page itself.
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
  const note = make("small", { textContent: "In a match where everyone agreed, mods that hold back online run as in single player. Everyone is asked in the game's lobby. Two copies on this PC count as agreed. Counts from the next Play. If you host, turn your mods on before you open the lobby: some only start with the game, and a lobby closes if you leave it while nobody else is in it." });
  before.before(
    make("h2", { textContent: "Development build" }),
    make("p", { textContent: "Not for players. Don't share this version." }),
    make("label", { className: "switch" }, box, make("span", {}, "Allow Multiplayer Mods", note)),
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
