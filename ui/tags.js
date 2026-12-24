// Tags beside the names of mods: how a mod is limited online and in solo battles. The program
// sends them, texts included. A dashed one means that nobody has said.

let tags = new Map(); // By the mod's place in the list.
let tipFor = ""; // Which tag's explanation is open.

const tagsOf = (mod) => tags.get(placeOf(mod)) ?? [];
const TAG_ICONS = { online: "globe", battle: "process" };
const tagIcon = (tag) => icon(TAG_ICONS[tag.about] ?? "info");
const tagClass = (tag) => `${tag.about in TAG_ICONS ? tag.about : ""} ${tag.sure ? "" : "unsure"}`;
const tagId = (mod, tag) => `tag ${tag.about} ${placeOf(mod)}`;
// The whole name of a tag in the filter lists the mods that have it. Parts of one don't count,
// or a search for a mod would bring up others.
const hasTag = (mod, text) => tagsOf(mod).some((t) => t.label.toLowerCase() === text.trim().toLowerCase());

async function checkTags() {
  const found = await invoke("mod_tags").catch(() => []);
  const next = new Map(found.map((m) => [placeOf(m), m.tags]));
  if (JSON.stringify([...next]) === JSON.stringify([...tags])) return;
  tags = next;
  if (document.body.classList.contains("dragging")) return; // Drawn when the row is dropped.
  keepFocus(() => {
    drawTable();
    drawDetails();
  });
}

// What can be done about a limit, if anything.
const tagMore = (tag) => tag.more && el("span", "more-about", icon(tag.more.open ? "unlocked" : "locked"), el("span", "", el("b", "", tag.more.title), tag.more.text));

// A click goes on to the row, which opens the details with the same text.
function tagButtons(mod) {
  const shown = tagsOf(mod).filter((t) => t.listed);
  return shown.length ? el("span", "tags", ...shown.map((tag) => {
    const node = button(tagId(mod, tag), `tag ${tagClass(tag)}`, null, tagIcon(tag), el("span", "", tag.label));
    node.setAttribute("aria-label", `${tag.label}: ${mod.name}`);
    node.setAttribute("aria-description", [tag.text, tag.more && `${tag.more.title}: ${tag.more.text}`].filter(Boolean).join(" "));
    node.onpointerenter = () => showTip(node, tag);
    node.onpointerleave = (e) => { if (!$("tip").contains(e.relatedTarget)) hideTip(); };
    node.onfocus = () => { if (node.matches(":focus-visible")) showTip(node, tag); };
    node.onblur = hideTip;
    return node;
  })) : "";
}

function tagSection(mod) {
  if (!tagsOf(mod).length) return "";
  return el("section", "", el("h3", "", "How it runs"), ...tagsOf(mod).map((tag) => {
    const label = tag.label.toLowerCase();
    const others = view.mods.filter((m) => hasTag(m, label)).length;
    const same = others > 1 && button(`same ${tag.about}`, "link", () => {
      $("filter").value = tag.label;
      draw();
    }, `Show all ${others}`);
    return el("div", `runs ${tagClass(tag)}`, tagIcon(tag), el("div", "",
      el("div", "runs-name", el("b", "", tag.label), same), el("small", "", tag.text), tagMore(tag)));
  }));
}

function showTip(node, tag) {
  const tip = $("tip");
  tip.replaceChildren(el("b", "", tag.label), el("span", "", tag.text), tagMore(tag) || "");
  tip.hidden = false;
  tipFor = node.dataset.focus;
  const at = node.getBoundingClientRect();
  const { width, height } = tip.getBoundingClientRect();
  const below = at.bottom + height + 8 < innerHeight;
  // It touches the tag, so that the pointer can move onto it to read or copy the text.
  tip.style.top = `${below ? at.bottom : at.top - height}px`;
  tip.style.left = `${Math.max(8, Math.min(at.left, innerWidth - width - 8))}px`;
}

function hideTip() {
  $("tip").hidden = true;
  tipFor = "";
}

// The list was drawn again, so the tag is another one, or gone.
function keepTip() {
  if (!tipFor) return;
  const node = document.querySelector(`[data-focus="${CSS.escape(tipFor)}"]`);
  const [mod, tag] = view.mods.flatMap((m) => tagsOf(m).map((t) => [m, t])).find(([m, t]) => tagId(m, t) === tipFor) ?? [];
  if (node && mod && (node.matches(":hover") || node === document.activeElement || $("tip").matches(":hover"))) showTip(node, tag);
  else hideTip();
}

$("tip").onpointerleave = hideTip;
$("scroll").addEventListener("scroll", hideTip);
window.addEventListener("resize", hideTip);
// Before anything else that Escape closes.
window.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || !tipFor) return;
  e.stopPropagation();
  hideTip();
}, true);
