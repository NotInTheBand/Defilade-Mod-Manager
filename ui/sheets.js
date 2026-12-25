// Draws the game's numbers: tables, curves, notes, every value, and what changed. The window's
// Game data tab uses it, and so does the web page that people export, which holds a copy of it.
// So nothing in here may need main.js or the rest of the app.
//
// Every word can come from a mod. Text only ever goes in as text, never as HTML.

const Sheets = (() => {
  const COLOURS = 8; // How many lines of a chart have one. sheets.css has them, chosen to be told apart.
  const MOST = 300; // Rows at a time where there can be thousands.
  const WHEN = { menu: "Main menu", match: "In a battle" };
  const FIT = {
    same: "",
    unknown: "Written for another version of Defilade, so it may not fit this one.",
  };
  const AGAINST = { update: "Since the last update of Defilade", last: "Since the time before", menu: "Battle compared with the main menu" };

  const calm = (text) => String(text).replace(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u200b-\u200f\u202a-\u202e\u2060-\u206f\ufeff]/g, "");
  function el(tag, className, ...children) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    node.append(...children.filter((c) => c !== "" && c != null && c !== false).map((c) => (c instanceof Node ? c : calm(c))));
    return node;
  }
  function button(className, onclick, ...children) {
    const node = el("button", className, ...children);
    node.type = "button";
    node.onclick = onclick;
    return node;
  }
  function svg(tag, attributes, ...children) {
    const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
    for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
    node.append(...children);
    return node;
  }

  const number = (n) => (Number.isInteger(n) ? String(n) : String(Number(n.toPrecision(5))));
  function words(value) {
    if (value == null) return "";
    if (typeof value === "number") return number(value);
    if (typeof value === "boolean") return value ? "yes" : "no";
    if (Array.isArray(value)) return `[${value.map(words).join(", ")}]`;
    if (typeof value === "object") return `{${Object.entries(value).map(([k, v]) => `${k}: ${words(v)}`).join(", ")}}`;
    return String(value);
  }
  function order(a, b) {
    if (a == null || b == null) return (a == null) - (b == null);
    if (typeof a === "number" && typeof b === "number") return a - b;
    return words(a).localeCompare(words(b), "en", { numeric: true });
  }

  // `root` is filled and kept up to date by calling this again with new `data`:
  // { reading, notes, changes }. `more` can hold `compare(against)`, which gives a promise of
  // changes, and `extra`, a function that gives what stands above everything.
  function show(root, data, more = {}) {
    const state = (root.sheetsState ??= { at: "", find: "", sort: {}, all: false, lines: {}, against: more.compare ? "update" : "", changes: null, row: null });
    const { reading, notes } = data;
    const pages = [
      ...reading.sheets.map((s) => ({ id: s.id, group: s.group, title: s.title, draw: () => sheetPage(s) })),
      ...reading.curves.map((c) => ({ id: `curve-${c.id}`, group: c.group, title: c.title, curve: true, draw: () => curvePage(c) })),
    ];
    const extra = [
      { id: "notes", title: "How it works", draw: notesPage },
      { id: "values", title: "All values", draw: valuesPage },
      ...(more.compare || data.changes ? [{ id: "changes", title: "What changed", draw: changesPage }] : []),
    ];
    if (![...pages, ...extra].some((p) => p.id === state.at)) state.at = pages[0]?.id ?? "values";

    const find = el("input");
    Object.assign(find, { type: "search", id: "sheets-find", placeholder: "Find a unit or value", value: state.find });
    find.setAttribute("aria-label", "Find a unit or value");
    const list = el("div", "sheets-list");
    const body = el("div", "sheets-body");
    body.tabIndex = -1;
    find.oninput = () => {
      state.find = find.value;
      draw();
    };
    // Typing goes on where it was if the numbers are read anew meanwhile.
    const typing = document.activeElement?.id === "sheets-find";
    const scroll = root.querySelector(".sheets-body")?.scrollTop ?? 0;
    root.replaceChildren(el("nav", "sheets-side", find, list), body);

    function open(id, row = null) {
      Object.assign(state, { at: id, row, find: "" });
      find.value = "";
      draw();
      body.scrollTop = 0;
    }

    function draw() {
      const groups = [...new Set(pages.map((p) => p.group))];
      const entry = (p) => {
        const node = button(p.id === state.at && !state.find ? "on" : "", () => open(p.id), el("span", "", p.title), p.curve && el("small", "", "curve"));
        if (p.id === state.at && !state.find) node.setAttribute("aria-current", "page");
        return node;
      };
      const focused = list.contains(document.activeElement);
      list.replaceChildren(
        el("h3", "", "About the game"), ...extra.map(entry),
        ...groups.flatMap((g) => [el("h3", "", g), ...pages.filter((p) => p.group === g).map(entry)]),
      );
      if (focused) list.querySelector(".on")?.focus();
      const parts = state.find.trim() ? foundPage(state.find) : [...pages, ...extra].find((p) => p.id === state.at).draw();
      body.replaceChildren(...[more.extra?.(), head(), ...parts].filter(Boolean));
    }

    function head() {
      const mods = reading.mods.length;
      const line = el("p", "sheets-from", `Defilade ${reading.game}, ${WHEN[reading.when].toLowerCase()}, read ${new Date(reading.made * 1000).toLocaleString([], { dateStyle: "medium", timeStyle: "short" })}, ${mods ? `with ${mods} ${mods === 1 ? "mod" : "mods"} on` : "without mods"}`);
      if (mods) line.title = reading.mods.join("\n");
      return line;
    }

    const title = (text, about) => el("div", "sheets-title", el("h2", "", text), about && el("p", "", about));

    // ---- Tables ----

    function table(columns, rows, { id, cell = (v) => words(v), onRow } = {}) {
      const sort = state.sort[id];
      if (sort) {
        const i = columns.findIndex((c) => c.name === sort.name);
        // An empty cell stays at the end, whichever way round.
        if (i >= 0) rows = [...rows].sort((a, b) => (a[i] == null || b[i] == null ? order(a[i], b[i]) : order(a[i], b[i]) * (sort.down ? -1 : 1)));
      }
      // Only a column of numbers stands to the right. Mixed ones are easier to read from the left.
      const numeric = (i) => rows.some((r) => r[i] != null) && rows.every((r) => r[i] == null || typeof r[i] === "number");
      const heads = columns.map((c) => {
        const on = sort?.name === c.name;
        const sorts = button("", () => {
          // Largest first is what people look for in numbers.
          state.sort[id] = on && !sort.down ? undefined : { name: c.name, down: !on };
          const left = body.querySelector(".sheets-table")?.scrollLeft ?? 0;
          draw();
          body.querySelector(".sheets-table").scrollLeft = left;
          [...body.querySelectorAll("th button")].find((b) => b.dataset.name === c.name)?.focus();
        }, c.name === "id" ? "Name" : c.name, on && el("span", "", sort.down ? " ▼" : " ▲"));
        sorts.dataset.name = c.name;
        if (c.from) sorts.title = c.from;
        const th = el("th", numeric(columns.indexOf(c)) ? "n" : "", sorts);
        th.scope = "col";
        if (on) th.setAttribute("aria-sort", sort.down ? "descending" : "ascending");
        return th;
      });
      const lines = rows.slice(0, MOST).map((row) => {
        const tr = el("tr", "", ...row.map((v, i) => {
          if (!i) {
            const th = el("th", "", onRow ? button("link", () => onRow(row), words(v)) : words(v));
            th.scope = "row";
            return th;
          }
          const text = cell(v, i);
          const td = el("td", numeric(i) ? "n" : "", text);
          if (typeof text === "string" && text.length > 40) td.title = calm(text.slice(0, 1000));
          return td;
        }));
        return tr;
      });
      const wrap = el("div", "sheets-table", el("table", "", el("thead", "", el("tr", "", ...heads)), el("tbody", "", ...lines)));
      wrap.tabIndex = 0;
      wrap.setAttribute("role", "region");
      wrap.setAttribute("aria-label", "Table");
      const left = rows.length - MOST;
      return left > 0 ? el("div", "", wrap, el("p", "quiet", `${left} more. Search to see fewer.`)) : wrap;
    }

    function sheetPage(s) {
      const row = state.row && s.rows.find((r) => words(r[0]) === state.row);
      if (row) return cardPage(s, row);
      const hidden = s.columns.filter((c) => !c.first).length;
      const at = s.columns.map((_, i) => i).filter((i) => state.all || s.columns[i].first);
      const tick = el("input");
      tick.type = "checkbox";
      tick.checked = state.all;
      tick.onchange = () => {
        state.all = tick.checked;
        draw();
        body.querySelector("input[type=checkbox]")?.focus();
      };
      return [
        title(s.title, s.about),
        hidden ? el("label", "sheets-all", tick, `Show ${hidden} more ${hidden === 1 ? "column" : "columns"}`) : null,
        table(at.map((i) => s.columns[i]), s.rows.map((r) => at.map((i) => r[i])), { id: s.id, onRow: (r) => open(s.id, words(r[0])) }),
        el("p", "quiet", "Click a name for everything about it, or a column to sort by it. Hold the mouse over a column to see where in the game it is."),
        ...related(s.group),
      ].filter(Boolean);
    }

    // Everything about one unit, below each other.
    function cardPage(s, row) {
      const list = s.columns.map((c, i) => [c.name, row[i], c.from]).slice(1).filter((r) => r[1] != null);
      return [
        button("link back", () => open(s.id), `Back to ${s.title}`),
        title(words(row[0]), `${s.title}. ${list.length} values.`),
        table([{ name: "Name" }, { name: "Value" }, { name: "Where in the game" }], list, { id: "card" }),
      ];
    }

    // ---- Curves ----

    function curvePage(c) {
      const all = c.lines.map((l) => l.name);
      const chosen = (state.lines[c.id] ??= new Map(all.slice(0, all.length > COLOURS ? 5 : COLOURS).map((name, i) => [name, i])));
      // A line keeps its colour while others come and go.
      const toggle = (name) => {
        if (chosen.has(name)) chosen.delete(name);
        else {
          const free = [...Array(COLOURS).keys()].find((i) => ![...chosen.values()].includes(i));
          if (free == null) return;
          chosen.set(name, free);
        }
        draw();
        [...body.querySelectorAll(".sheets-legend button")].find((b) => b.dataset.name === name)?.focus();
      };
      const keys = all.length < 2 ? [] : [el("div", "sheets-legend", ...all.map((name) => {
        const slot = chosen.get(name);
        const key = button(slot == null ? "" : `on s${slot}`, () => toggle(name), el("i"), name);
        key.dataset.name = name;
        key.setAttribute("aria-pressed", slot != null);
        key.disabled = slot == null && chosen.size >= COLOURS;
        return key;
      }))];
      const lines = c.lines.filter((l) => chosen.has(l.name));
      const places = [...new Set(lines.flatMap((l) => l.points.map((p) => p[0])))].sort((a, b) => a - b);
      const looked = lines.map((l) => new Map(l.points));
      const details = el("details", "", el("summary", "", "As a table"));
      details.ontoggle = () => {
        if (details.open && details.childElementCount < 2) details.append(table([{ name: c.x }, ...lines.map((l) => ({ name: l.name }))], places.map((x) => [x, ...looked.map((m) => m.get(x) ?? null)]), { id: `table-${c.id}` }));
      };
      return [
        title(c.title, c.about),
        ...keys,
        all.length > COLOURS && el("p", "quiet", `Up to ${COLOURS} lines at a time.`),
        lines.length ? chart(c, lines, chosen) : el("p", "", "Choose a line above."),
        lines.length > 0 && details,
        el("p", "quiet", `${c.ours ? "Worked out by us from" : "Asked from the game's own"} ${c.ours ? c.from.replace("worked out here from ", "") : `function in ${c.from}`}`),
        ...related(c.group),
      ].filter(Boolean);
    }

    function steps(from, to, count) {
      const rough = (to - from) / count || 1;
      const ten = 10 ** Math.floor(Math.log10(rough));
      const step = [1, 2, 5, 10].map((n) => n * ten).find((s) => s >= rough);
      const out = [];
      for (let v = Math.ceil(from / step) * step; v <= to + step * 1e-6; v += step) out.push(Number(v.toPrecision(10)));
      return out;
    }

    function chart(c, lines, chosen) {
      const [W, H, L, R, T, B] = [720, 340, 56, 16, 26, 44];
      const xs = lines.flatMap((l) => l.points.map((p) => p[0]));
      const ys = lines.flatMap((l) => l.points.map((p) => p[1]));
      const [x0, x1] = [Math.min(...xs), Math.max(...xs)];
      let [y0, y1] = [Math.min(0, ...ys), Math.max(...ys)];
      if (y1 <= y0) y1 = y0 + 1;
      const marks = steps(y0, y1, 5);
      y1 = Math.max(y1, marks.at(-1));
      const X = (x) => L + ((x - x0) / (x1 - x0 || 1)) * (W - L - R);
      const Y = (y) => H - B - ((y - y0) / (y1 - y0)) * (H - T - B);
      const text = (x, y, anchor, words) => svg("text", { x, y, "text-anchor": anchor }, calm(words));
      const picture = svg("svg", { viewBox: `0 0 ${W} ${H}`, role: "img", "aria-label": `${c.title}: ${c.y} by ${c.x}`, tabindex: 0 });
      for (const y of marks) picture.append(svg("line", { class: y === 0 ? "axis" : "grid", x1: L, x2: W - R, y1: Y(y), y2: Y(y) }), text(L - 8, Y(y) + 4, "end", number(y)));
      for (const x of steps(x0, x1, 8)) picture.append(text(X(x), H - B + 18, "middle", number(x)));
      picture.append(text(L - 40, 14, "start", c.y), text((L + W - R) / 2, H - 6, "middle", c.x));
      for (const l of lines) picture.append(svg("path", { class: `line s${chosen.get(l.name)}`, d: l.points.map(([x, y], i) => `${i ? "L" : "M"}${X(x).toFixed(1)} ${Y(y).toFixed(1)}`).join("") }));

      const cross = svg("line", { class: "cross", y1: T, y2: H - B, visibility: "hidden" });
      const dots = lines.map((l) => svg("circle", { class: `dot s${chosen.get(l.name)}`, r: 4, visibility: "hidden" }));
      picture.append(cross, ...dots);
      const note = el("div", "sheets-tip");
      const rest = `Move over the chart to read it${lines.length > 1 ? ", line by line" : ""}.`;
      note.append(rest);
      const places = [...new Set(xs)].sort((a, b) => a - b);
      const looked = lines.map((l) => new Map(l.points));
      let at = -1;
      const point = (i) => {
        at = Math.max(0, Math.min(places.length - 1, i));
        const x = places[at];
        cross.setAttribute("x1", X(x));
        cross.setAttribute("x2", X(x));
        cross.setAttribute("visibility", "visible");
        const said = lines.map((l, n) => {
          const y = looked[n].get(x);
          dots[n].setAttribute("visibility", y == null ? "hidden" : "visible");
          if (y == null) return null;
          dots[n].setAttribute("cx", X(x));
          dots[n].setAttribute("cy", Y(y));
          return [y, el("span", `s${chosen.get(l.name)}`, el("i"), `${lines.length > 1 ? `${l.name} ` : ""}`, el("b", "", number(y)))];
        });
        note.replaceChildren(el("span", "", `${number(x)} ${c.x}`), ...said.filter(Boolean).sort((a, b) => b[0] - a[0]).map((s) => s[1]));
      };
      const clear = () => {
        for (const mark of [cross, ...dots]) mark.setAttribute("visibility", "hidden");
        note.replaceChildren(rest);
        at = -1;
      };
      picture.onpointermove = (e) => {
        const box = picture.getBoundingClientRect();
        const x = x0 + (((e.clientX - box.left) / box.width) * W - L) / (W - L - R) * (x1 - x0);
        let near = 0;
        places.forEach((p, i) => { if (Math.abs(p - x) < Math.abs(places[near] - x)) near = i; });
        point(near);
      };
      picture.onpointerleave = clear;
      picture.onblur = clear;
      picture.onkeydown = (e) => {
        const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
        if (!by) return;
        e.preventDefault();
        point(at < 0 ? 0 : at + by);
      };
      return el("figure", "sheets-chart", picture, note);
    }

    // ---- Notes ----

    function note(n) {
      const changed = typeof n.fit === "object" ? n.fit.changed : null;
      const warn = changed ? `Check again. Changed since this was written: ${changed.join(", ")}` : FIT[n.fit];
      return el("article", "sheets-note",
        el("h3", "", n.title),
        warn && el("p", "warn", warn),
        el("p", "", n.text),
        n.values.length > 0 && el("p", "sheets-now", "Now: ", n.values.map(([place, v]) => `${place.split(": ")[1]} ${words(v)}`).join(", ")),
        el("p", "quiet", `Read in version ${n.version}. About ${n.scripts.join(", ")}`));
    }

    function related(group) {
      const all = notes.filter((n) => n.group === group);
      return all.length ? [el("h2", "sheets-more", "How it works"), ...all.map(note)] : [];
    }

    function notesPage() {
      const groups = [...new Set(notes.map((n) => n.group))];
      return [
        title("How it works", "How the game puts its numbers together, in our own words. The tables and curves come from your game and follow every update. These texts can't, so each says when a script it is about has changed."),
        ...groups.flatMap((g) => [el("h2", "sheets-more", g), ...notes.filter((n) => n.group === g).map(note)]),
      ];
    }

    // ---- Every value, and searching ----

    let everything = null;
    function valuesOf(query) {
      everything ??= Object.entries(reading.values).flatMap(([script, { constants, variables }]) => [
        ...Object.entries(constants).map(([name, v]) => [name, v, "constant", script]),
        ...Object.entries(variables).map(([name, v]) => [name, v, "variable", script]),
      ]).map((row) => [row, `${row[3]} ${row[0]}`.toLowerCase()]);
      const wanted = query.toLowerCase().split(/\s+/).filter(Boolean);
      return everything.filter(([, text]) => wanted.every((w) => text.includes(w))).map(([row]) => row);
    }
    const valueTable = (rows) => table([{ name: "Name" }, { name: "Value" }, { name: "Kind" }, { name: "Script" }], rows, { id: "values" });

    function valuesPage() {
      const rows = valuesOf("");
      return [title("All values", `${rows.length} values in ${Object.keys(reading.values).length} scripts. A constant is always the same in this version of the game. A variable is what the script had when it was read. Use the search on the left, such as "grenade lethal".`), valueTable(rows)];
    }

    function foundPage(query) {
      const wanted = query.toLowerCase().split(/\s+/).filter(Boolean);
      const has = (...texts) => wanted.every((w) => texts.join(" ").toLowerCase().includes(w));
      const units = reading.sheets.flatMap((s) => s.rows.filter((r) => has(s.title, r[0], typeof r[1] === "string" ? r[1] : "")).slice(0, 12).map((r) => [s, words(r[0])]));
      const titles = pages.filter((p) => has(p.title));
      const values = valuesOf(query);
      const told = notes.filter((n) => has(n.title, n.text));
      if (!units.length && !titles.length && !values.length && !told.length) return [el("p", "", "Nothing found. Fewer or shorter words find more.")];
      return [
        ...(titles.length || units.length ? [title("Tables and curves"), el("div", "sheets-found", ...titles.map((p) => button("", () => open(p.id), p.title)), ...units.slice(0, 60).map(([s, name]) => button("", () => open(s.id, name), name, el("small", "", s.title))))] : []),
        ...(values.length ? [title("Values"), valueTable(values)] : []),
        ...(told.length ? [title("How it works"), ...told.map(note)] : []),
      ];
    }

    // ---- What changed ----

    function changesPage() {
      const top = title("What changed", "");
      const parts = [top];
      if (more.compare) {
        const choice = el("div", "sheets-choice", ...Object.entries(AGAINST).filter(([id]) => id !== "menu" || reading.when === "match").map(([id, text]) => {
          const b = button(state.against === id ? "on" : "", () => {
            state.against = id;
            draw();
          }, text);
          b.setAttribute("aria-pressed", state.against === id);
          return b;
        }));
        parts.push(choice);
        const asked = `${state.against} ${reading.when} ${reading.made}`;
        if (state.changes?.asked !== asked) {
          state.changes = { asked };
          more.compare(state.against).then((found) => (state.changes = { asked, found }), (e) => (state.changes = { asked, problem: String(e) })).then(() => {
            if (state.at === "changes" && !state.find && state.changes.asked === asked && root.contains(body)) draw();
          });
        }
        const { found, problem } = state.changes;
        if (problem) return [...parts, el("p", "", problem)];
        if (!found) return [...parts, el("p", "quiet", "Comparing")];
        return [...parts, ...changesOf(found)];
      }
      return [...parts, ...changesOf(data.changes)];
    }

    function changesOf(c) {
      const from = (r) => `${r.game}${r.when === "match" ? " in a battle" : ""}`;
      const parts = [el("p", "", `From ${from(c.before)} to ${from(c.after)}: ${c.changes.length + c.left_out} values are different.`)];
      if (c.before.mods.join("\n") !== c.after.mods.join("\n")) {
        const added = c.after.mods.filter((m) => !c.before.mods.includes(m));
        const gone = c.before.mods.filter((m) => !c.after.mods.includes(m));
        parts.push(el("p", "warn", `Other mods were on, so not every difference comes from the game.${added.length ? ` New: ${added.join(", ")}.` : ""}${gone.length ? ` Not on any more: ${gone.join(", ")}.` : ""}`));
      }
      if (c.curves.length) parts.push(el("p", "", `Curves that run differently: ${c.curves.join(", ")}`));
      if (c.changes.length) parts.push(table([{ name: "Where" }, { name: "What" }, { name: "Before" }, { name: "Now" }], c.changes.map((x) => [x.place, x.what, x.before, x.after]), { id: "changes" }));
      if (c.scripts.length) {
        const list = el("details", "", el("summary", "", `${c.scripts.length} scripts were changed`), el("p", "sheets-scripts", c.scripts.join("\n")));
        parts.push(list);
      }
      return parts;
    }

    if (typing) find.focus();
    draw();
    body.scrollTop = scroll;
  }

  return { show, words, WHEN };
})();
