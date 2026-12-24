// Presses, pastes and downloads at random around the window with mods to get, and looks for what may
// never happen: errors, two main buttons, nothing to press, odd text or a window that stays locked.
// What it says at the end shows how far the runs got. Needs Playwright:
//   node dev/missing/random.mjs [number of a run]...
import { spawn } from "node:child_process";
import { createRequire } from "node:module";

const { chromium } = createRequire(import.meta.url)("playwright");
const seeds = process.argv.length > 2 ? process.argv.slice(2).map(Number) : [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
const server = spawn("node", [new URL("../preview.mjs", import.meta.url).pathname]);
await new Promise((done) => server.stdout.once("data", done));
const line = (n, id, name, v, p) => `${n}. ${name} | ${v} | ${id} | ${p ? `nexusmods.com/defilade/mods/${p}` : "no link"}`;
const M = [
  ["sight", "Longer Sight Ranges", "0.9.1", 5],
  ["roads", "Better Roads", "2.0", 57],
  ["fog", "Thick Fog", "1.3", 61],
  ["winter", "Winter Camouflage", "1.1.0", 6],
  ["night", "Night Battles", "0.3.0", 7],
  ["taken", "Taken Down", "1.0", 66],
  ["home", "Homemade", "1.0", null],
  ["maps", "Bigger Maps", "", null],
  ["radio", "Quiet Radio Chatter", "1.2.0", 4],
];
const b = await chromium.launch();
const said = new Map();
let bad = 0;
await Promise.all(
  seeds.map(async (seed) => {
    let s = seed * 7919 + 1;
    const r = (n) => {
      s = (s * 1103515245 + 12345) & 0x7fffffff;
      return (s >> 8) % n;
    };
    const states = ["lobby", "lobbylater", "running", "lobbyalone", "lobbystuck", "lobbyfull", "", "risky", "twice", "lobbyrisky"];
    const p = await b.newPage({ viewport: { width: 1000, height: 680 } });
    p.setDefaultTimeout(1500);
    const errs = [];
    const log = [];
    p.on("pageerror", (e) => errs.push(String(e)));
    p.on("dialog", (d) => d.dismiss());
    await p.goto(`http://127.0.0.1:5178/?state=${states[seed % states.length]}`);
    await p.waitForFunction(() => view?.mods?.length && !document.body.inert);
    // Mods with warnings that nobody accepted may only run if they did from the start.
    await p.evaluate(async () => { await fileCheck; window.first = new Set(view.mods.filter((m) => m.enabled).map(placeOf)); });
    const list = () => {
      const ms = M.filter(() => r(2));
      if (!ms.length) ms.push(M[1]);
      return (
        "```\n" +
        `Defilade mod list "Lobby of ${["Ann", "Bo"][r(2)]}": ${ms.length} mods, in load order\n` +
        ms.map((m, i) => line(i + 1, ...m)).join("\n") +
        "\n```"
      );
    };
    for (let i = 0; i < 60; i++) {
      const a = r(26);
      try {
        if ((a < 4 && i % 4 == 0) || i == 0) {
          log.push("paste");
          const text = list();
          await p.evaluate((t) => {
            const d = new DataTransfer();
            d.setData("text/plain", t);
            document.activeElement.dispatchEvent(new ClipboardEvent("paste", { clipboardData: d, bubbles: true, cancelable: true }));
          }, text);
        } else if (a < 6) {
          const f = M.filter(() => r(3) == 0).map((m) => ({
            id: m[0],
            version: r(4) ? m[2] : "9.9",
            saved: Date.now() / 1000,
            path: `C:\\Users\\Sam\\Downloads\\${m[0]}@${r(4) ? m[2] || "1" : "9.9"}.zip`,
          }));
          log.push("arrive " + f.map((x) => x.path.split("\\").pop()));
          await p.evaluate((f) => {
            inDownloads = f;
          }, f);
          await p.waitForTimeout(300);
        } else if (a == 6) {
          log.push("esc");
          await p.keyboard.press("Escape");
        } else if (a == 7 && r(3) == 0) {
          log.push("closegame");
          await p.evaluate(() => closeGame());
        } else if (a == 8) {
          log.push("otherfiles");
          await p.evaluate(
            (x) => {
              otherFiles = x;
            },
            r(2) ? ["sight"] : [],
          );
        } else if (a == 9) {
          log.push("stuck");
          await p.evaluate(
            (x) => {
              stuckMods = x;
            },
            r(2) ? ["winter"] : [],
          );
        } else if (a == 10) {
          const what = ["startBattle", "endBattle", "startGame"][r(3)];
          log.push(what);
          await p.evaluate((what) => window[what](), what);
        } else if (a == 23) {
          log.push("asked in the game");
          await p.evaluate(([n, text]) => { window.wished = [n, text, false]; }, [i + 1, list()]);
          await p.waitForTimeout(r(2) ? 1200 : 100);
        } else if (a == 24) {
          log.push("switch");
          await p.evaluate((n) => {
            const free = !document.querySelector("dialog[open]") && !document.body.inert && !view.running;
            if (free) void switchPreset(view.presets.list[n % view.presets.list.length].name);
          }, r(9));
        } else if (a == 25) {
          log.push("restart of the check");
          await p.evaluate(() => { checks.asked = ""; checks.mods = new Map(); });
        } else if (a == 11) {
          const what = ["load_now", "take_out", "install_mods", "listed_downloads", "preset_keep_list"][r(8)];
          log.push(`failing ${what}`);
          await p.evaluate((what) => {
            failing = what ? { [what]: "It didn't work." } : {};
          }, what);
        } else {
          const names = await p.evaluate(() => {
            const all = [...document.querySelectorAll("dialog[open]")];
            const d = all.find((x) => x.id == "paste") ?? all.pop();
            const root = d ?? document;
            return [...root.querySelectorAll(d ? "button" : "#get-link,#lobby-back button,#play,#stop")]
              .filter((n) => !n.disabled && n.offsetParent)
              .map((n, i) => {
                n.dataset.mk = i;
                return n.textContent.trim();
              });
          });
          if (names.length) {
            const pr = await p.evaluate(() => {
              const n = [...document.querySelectorAll("[data-mk].primary")].pop();
              return n ? Number(n.dataset.mk) : -1;
            });
            const k = pr >= 0 && r(5) < 3 ? pr : r(names.length);
            log.push("press " + names[k]);
            const n = p.locator(`[data-mk="${k}"]:visible`).last();
            await n[r(5) ? "click" : "dblclick"]({ timeout: 800 }).catch(() => {});
            await p.evaluate(() => document.querySelectorAll("[data-mk]").forEach((n) => delete n.dataset.mk));
          }
        }
        await p.waitForTimeout(r(3) ? 60 : 700);
        const v = await p.evaluate(() => {
          const d = document.getElementById("missing");
          return {
            inert: document.body.inert,
            unasked: view.mods.filter((m) => m.enabled && !first.has(placeOf(m)) && unasked(checkOf(m)).length).map((m) => m.name),
            open: d.open,
            many: [...document.querySelectorAll("dialog[open]")].map((x) => x.id),
            t: d.open ? d.innerText : "",
            btn: [...d.querySelectorAll("button")].filter((n) => n.offsetParent && !n.disabled).length,
            prim: d.open ? [...d.querySelectorAll("button.primary")].filter((n) => n.offsetParent).map((n) => n.textContent) : [],
            bar: document.getElementById("lobby-back")?.innerText ?? "",
            over: d.open && d.scrollWidth > d.clientWidth,
            msg: document.getElementById("message-text").textContent,
            note: document.getElementById("missing-note").textContent,
          };
        });
        const F = (w) => {
          bad++;
          console.log(`seed ${seed} step ${i}: ${w}\n   ${log.slice(-9).join(" > ")}\n   ${v.t.replace(/\n+/g, " / ").slice(0, 350)}`);
        };
        if (/undefined|null|NaN|\[object|  /.test(v.t + v.bar + v.msg)) F("odd text " + v.bar + v.msg);
        if (v.prim.length > 1) F("primaries " + v.prim);
        if (v.open && !v.btn) F("no button");
        if (v.over) F("overflow");
        if (v.unasked.length) F("on without a question: " + v.unasked);
        if (v.many.length > 1 && !["paste,missing", "paste,confirm", "missing,confirm", "paste,missing,confirm"].includes(v.many.join())) F("dialogs " + v.many);
        if (errs.length) {
          F("ERR " + errs.join(";"));
          errs.length = 0;
        }
        for (const m of [v.msg, v.note]) if (m) said.set(m, (said.get(m) ?? 0) + 1);
      } catch (e) {
        log.push("X" + String(e).slice(0, 80));
      }
    }
    await p.waitForTimeout(6000);
    if (await p.evaluate(() => document.body.inert)) {
      bad++;
      console.log(`seed ${seed} stuck inert: ${log.slice(-6)}`);
    }
    await p.close();
  }),
);
await b.close();
server.kill();
console.log(`${bad} problems`);
for (const [m, n] of said) console.log(n, m.replace(/\n/g, " / ").slice(0, 220));
process.exit(bad ? 1 : 0);
