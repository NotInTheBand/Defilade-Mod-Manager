// Marks beside the names of mods. The program sends them, texts included, and decides whether
// there are any. A build without them has no such command, so nothing is shown.

let marks = new Map(); // By the mod's place in the list.
let tipFor = ""; // Which mark's explanation is open.

const markOf = (mod) => marks.get(placeOf(mod));
const MARK_ICONS = { single: "single", unknown: "unknown" };
const markIcon = (mark) => icon(MARK_ICONS[mark.look] ?? "info");

async function checkMarks() {
  const found = await invoke("mod_marks").catch(() => []);
  const next = new Map(found.map((m) => [placeOf(m), m]));
  if (JSON.stringify([...next]) === JSON.stringify([...marks])) return;
  marks = next;
  if (document.body.classList.contains("dragging")) return; // Drawn when the row is dropped.
  keepFocus(() => {
    drawTable();
    drawDetails();
  });
}

// A click goes on to the row, which opens the details with the same text.
function markButton(mod) {
  const mark = markOf(mod);
  if (!mark) return "";
  const node = button(`mark ${placeOf(mod)}`, `mark ${mark.look}`, null, markIcon(mark), el("span", "", mark.label));
  node.setAttribute("aria-label", `${mark.label}: ${mod.name}`);
  node.setAttribute("aria-description", mark.text);
  node.onpointerenter = () => showTip(node, mark);
  node.onpointerleave = (e) => { if (!$("tip").contains(e.relatedTarget)) hideTip(); };
  node.onfocus = () => { if (node.matches(":focus-visible")) showTip(node, mark); };
  node.onblur = hideTip;
  return node;
}

function markSection(mod) {
  const mark = markOf(mod);
  return mark ? el("section", "", el("h3", "", "Online"), el("div", `online ${mark.look}`, markIcon(mark), el("span", "", el("b", "", mark.label), el("small", "", mark.text)))) : "";
}

function showTip(node, mark) {
  const tip = $("tip");
  tip.replaceChildren(el("b", "", mark.label), el("span", "", mark.text));
  tip.hidden = false;
  tipFor = node.dataset.focus;
  const at = node.getBoundingClientRect();
  const { width, height } = tip.getBoundingClientRect();
  const below = at.bottom + height + 8 < innerHeight;
  // It touches the mark, so that the pointer can move onto it to read or copy the text.
  tip.style.top = `${below ? at.bottom : at.top - height}px`;
  tip.style.left = `${Math.max(8, Math.min(at.left, innerWidth - width - 8))}px`;
}

function hideTip() {
  $("tip").hidden = true;
  tipFor = "";
}

// The list was drawn again, so the mark is another one, or gone.
function keepTip() {
  if (!tipFor) return;
  const node = document.querySelector(`[data-focus="${CSS.escape(tipFor)}"]`);
  const mod = node && view.mods.find((m) => `mark ${placeOf(m)}` === tipFor);
  if (mod && (node.matches(":hover") || node === document.activeElement || $("tip").matches(":hover"))) showTip(node, markOf(mod));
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
