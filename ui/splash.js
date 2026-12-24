// The picture shown until Defilade opens. src-tauri/src/splash.rs opens and closes its window.
const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

// ---- Smoke ----

// Picture, left, top, size, how far it drifts sideways and up, how far it turns and from where,
// how many seconds it takes, and where in that it begins.
const SMOKE = [
  ["puff1", 327, 38, 249, -372, -218, -30, 21, 14.0, -0.2],
  ["puff2", 347, 56, 214, -370, -224, 21, 45, 13.1, -0.7],
  ["puff3", 337, 41, 244, -336, -196, -65, 309, 14.9, -1.4],
  ["puff4", 337, 49, 228, -290, -236, -6, 230, 13.4, -1.9],
  ["puff1", 344, 56, 213, -357, -211, -23, 113, 14.6, -2.7],
  ["puff2", 324, 34, 257, -303, -233, -7, 189, 14.4, -3.4],
  ["puff3", 319, 29, 268, -367, -224, 13, 55, 15.2, -4.0],
  ["puff4", 329, 36, 255, -317, -201, -35, 250, 13.1, -4.1],
  ["puff1", 325, 33, 260, -276, -221, 3, 22, 14.7, -5.2],
  ["puff2", 330, 34, 259, -349, -226, 4, 8, 14.9, -5.8],
  ["puff3", 345, 56, 213, -295, -239, -43, 141, 13.5, -6.0],
  ["puff4", 333, 42, 242, -283, -204, 25, 100, 13.2, -6.3],
  ["puff1", 325, 30, 267, -363, -236, -44, 84, 14.1, -7.3],
  ["puff2", 348, 58, 210, -334, -227, -8, 343, 14.8, -8.3],
  ["puff3", 331, 38, 250, -374, -200, 16, 315, 14.5, -8.8],
  ["puff4", 346, 55, 216, -310, -242, -63, 75, 14.2, -9.0],
  ["puff1", 346, 58, 210, -363, -240, -30, 9, 14.0, -9.7],
  ["puff2", 339, 50, 225, -342, -227, -56, 306, 14.8, -10.9],
  ["puff3", 347, 56, 215, -369, -228, -41, 298, 14.4, -10.9],
  ["puff4", 339, 42, 241, -364, -218, -67, 190, 13.1, -10.7],
  ["puff1", 344, 50, 225, -340, -237, 15, 192, 15.6, -13.4],
  ["puff2", 323, 34, 258, -272, -202, 19, 295, 14.0, -12.6],
  ["puff3", 340, 48, 231, -377, -244, -39, 93, 13.7, -12.8],
  ["puff4", 321, 30, 266, -271, -197, -30, 79, 15.9, -15.4],
  ["wisp1", 424, 92, 142, -113, -114, 20, 74, 9.6, -0.6],
  ["wisp2", 413, 81, 164, -145, -124, 25, 95, 11.0, -2.8],
  ["wisp3", 419, 87, 152, -139, -118, -10, 96, 11.3, -5.2],
  ["wisp4", 420, 88, 149, -126, -112, 13, 52, 11.9, -7.9],
  ["wisp1", 425, 93, 140, -96, -118, -21, 98, 9.4, -8.1],
  ["wisp2", 275, 109, 138, -129, -128, -22, 41, 11.9, -0.9],
  ["wisp3", 275, 109, 138, -118, -113, -4, 101, 11.9, -3.9],
  ["wisp4", 282, 116, 123, -135, -138, -16, 81, 11.5, -6.6],
  ["wisp1", 279, 113, 130, -142, -114, -9, 72, 9.8, -8.1],
];
const PUFF = { sideways: 1.55, small: .07, opacity: [[0, 0], [.05, .9], [.35, .75], [.7, .35], [1, 0]] };
const WISP = { sideways: 1.4, small: .12, opacity: [[0, 0], [.1, .75], [.5, .45], [1, 0]] };
const STEPS = 12;

function between(points, t) {
  const i = Math.max(1, points.findIndex(([at]) => t <= at));
  const [[a, from], [b, to]] = [points[i - 1], points[i]];
  return from + (to - from) * (t - a) / (b - a);
}

// Only moves, turns, scales and fades, which the graphics card does by itself.
const animations = SMOKE.map(([picture, left, top, size, dx, dy, turn, angle, seconds, delay]) => {
  const kind = picture.startsWith("puff") ? PUFF : WISP;
  const node = document.createElement("div");
  Object.assign(node.style, { left: `${left}px`, top: `${top}px`, width: `${size}px`, height: `${size}px`, backgroundImage: `url(splash/${picture}.webp)` });
  $("smoke").append(node);
  const frames = Array.from({ length: STEPS + 1 }, (_, i) => {
    const t = i / STEPS;
    return {
      transform: `translate(${dx * t ** kind.sideways}px, ${dy * t ** .9}px) rotate(${angle + turn * t}deg) scale(${kind.small + (1 - kind.small) * t ** .8})`,
      opacity: between(kind.opacity, t),
    };
  });
  return node.animate(frames, { duration: seconds * 1000, delay: delay * 1000, iterations: Infinity });
});
animations.push($("ember").animate(
  [{ opacity: .35 }, { opacity: .9, offset: .4 }, { opacity: .55, offset: .65 }, { opacity: .35 }],
  { duration: 4500, iterations: Infinity, easing: "ease-in-out" }));

const still = matchMedia("(prefers-reduced-motion: reduce)");
const move = () => animations.forEach((a) => (still.matches ? a.pause() : a.play()));
still.onchange = move;
move();

// ---- Text ----

const clock = (seconds) => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;

// Setting the same text again would make a screen reader read it again.
function say(id, text) {
  if ($(id).textContent !== text) $(id).textContent = text;
}

function modsText(mods) {
  if (!mods) return "Without mods";
  const on = `${mods.on} ${mods.on === 1 ? "mod" : "mods"} on`;
  return mods.preset ? `${mods.preset} preset, ${on}` : on;
}

function draw({ seconds, mods, updating, failed, lasted, report }) {
  const long = seconds >= 45;
  if (failed) {
    say("title", "Defilade didn't open");
    say("line", lasted === null ? "Steam hasn't started it. It may be asking you something. You can press Play again." : `It closed again after ${clock(lasted)}.`);
  } else if (updating) {
    say("title", "Waiting for Steam");
    say("line", "It updates Defilade first.");
  } else {
    say("title", long ? "Still starting Defilade" : "Starting Defilade");
    say("line", long ? "This can take a minute or two." : modsText(mods));
  }
  say("clock", clock(seconds));
  say("close", failed ? "Close" : "Hide");
  $("clock").hidden = failed;
  $("report").hidden = !(failed && report);
  // It slowly gets light while you wait.
  $("night").style.opacity = failed ? .5 : Math.max(0, .5 - seconds / 180);
}

async function look() {
  const state = await invoke("splash_state");
  if (state) draw(state);
}

$("close").onclick = () => invoke("splash_close");
$("report").onclick = () => invoke("splash_report");
look();
setInterval(look, 500);
