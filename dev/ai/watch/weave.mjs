// Adds checks to a copy of a mod's scripts, so that mistakes the released game passes over in
// silence are written down with their file and line. Prototype, not part of the app.
//
//   node weave.mjs <mod folder>... > woven.json
//
// Each check goes in front of a statement, on the same line, so line numbers stay the same:
//   `g.monney += 5` becomes `__w.at(12, g, []); g.monney += 5`
// It only looks at things that can be looked at twice without harm: names, properties,
// `x[i]`, and a few getters. The statement itself is left as it was.
import fs from 'node:fs';
import path from 'node:path';

const PURE = new Set(['get_game', 'get_tree', 'get_root', 'get_se', 'get_camera', 'get_parent', 'get_viewport']);
const WORDS = new Set('if elif else for while match when return and or not in is as var const func class extends static await pass break continue self super true false null signal enum breakpoint assert preload load void'.split(' '));
// Their second argument, or their first, is the name of something in the game.
const BY_NAME = { get: 'get', set: 'set', call: 'call', call_deferred: 'call', set_deferred: 'set' };
const API = { get_prop: 'get', set_prop: 'set', scale_prop: 'set' };
const API_GAME = { get_game_prop: 'get', set_game_prop: 'set' };

const WATCH = 'static var __w = Engine.get_meta(&"dmm_watch")';

/** The same text with strings and comments blanked, so brackets and names in them don't count. */
export function blank(text) {
  let out = '', i = 0;
  while (i < text.length) {
    const c = text[i];
    if (c === '#') {
      while (i < text.length && text[i] !== '\n') { out += ' '; i++; }
    } else if (c === '"' || c === "'") {
      const long = text.startsWith(c.repeat(3), i), q = long ? c.repeat(3) : c;
      out += q; i += q.length;
      while (i < text.length && !text.startsWith(q, i)) {
        if (text[i] === '\\' && i + 1 < text.length) { out += ' '; i++; }
        out += text[i] === '\n' ? '\n' : ' '; i++;
      }
      out += text.slice(i, i + q.length); i += q.length;
    } else { out += c; i++; }
  }
  return out;
}

const closing = (s, at) => {
  let d = 0;
  for (let i = at; i < s.length; i++) {
    if ('([{'.includes(s[i])) d++;
    else if (')]}'.includes(s[i]) && --d === 0) return i;
  }
  return -1;
};

const countArgs = (code, from, to) => {
  let d = 0, n = 0, any = false;
  for (let i = from; i < to; i++) {
    if ('([{'.includes(code[i])) d++;
    else if (')]}'.includes(code[i])) d--;
    else if (code[i] === ',' && d === 0) { n++; any = false; continue; }
    if (/\S/.test(code[i])) any = true;
  }
  return n + (any ? 1 : 0);
};

/** The checks for one statement. `code` is blanked, `text` is as written. */
function chains(code, text, whole) {
  // Names made in this statement don't exist yet in front of it.
  const fresh = new Set();
  for (const m of code.matchAll(/\b(?:for|var)\s+(\w+)/g)) fresh.add(m[1]);
  for (const m of code.matchAll(/\bfunc\s*\w*\s*\(/g)) {
    const end = closing(code, m.index + m[0].length - 1);
    for (const p of code.slice(m.index + m[0].length, end).split(',')) fresh.add(p.trim().split(/[\s:=]/)[0]);
  }
  const guarded = /\b(and|or|if|else|while|is_instance_valid|has_method|has_signal|is)\b|&&|\|\|/.test(code);
  const found = [];
  for (const m of code.matchAll(/[A-Za-z_]\w*/g)) {
    const root = m[0], before = code.slice(0, m.index);
    if (WORDS.has(root) || /^[A-Z]/.test(root) || fresh.has(root) || /[.\w$%@&^]$/.test(before)) continue;
    let i = m.index + root.length;
    const steps = [], values = [];
    let last = null;
    for (;;) {
      if (code[i] === '[') {
        const end = closing(code, i);
        const key = end < 0 ? '' : text.slice(i + 1, end).trim();
        const simple = /^([a-z_]\w*|\d+|"[^"\\]*")$/.test(key) && !fresh.has(key);
        if (!simple || WORDS.has(key)) break;
        last = ['index', key];
        const after = code.slice(end + 1);
        // Setting a new key in a dictionary is fine.
        if (/^\s*=(?!=)/.test(after)) { last = null; break; }
        steps.push(['index', values.length, key]); values.push(key); i = end + 1;
        continue;
      }
      const next = /^\.([A-Za-z_]\w*)/.exec(code.slice(i));
      if (!next) break;
      const name = next[1];
      let end = i + next[0].length;
      if (code[end] === '(') {
        const close = closing(code, end);
        if (close < 0) break;
        const args = text.slice(end + 1, close), count = countArgs(code, end + 1, close);
        last = ['call', name, count];
        const literal = /^\s*&?"(\w+)"/.exec(args);
        if (BY_NAME[name] && literal) {
          last = [BY_NAME[name] + '_named', literal[1], BY_NAME[name] === 'call' ? count - 1 : 0];
        }
        const other = API[name] && /^\s*([a-z_]\w*)\s*,\s*"(\w+)"/.exec(args);
        if (other && !fresh.has(other[1]) && !WORDS.has(other[1])) {
          found.push({ root: other[1], steps: [], values: [], last: [API[name] + '_named', other[2], 0], guarded });
        }
        if (API_GAME[name] && literal) last = [API_GAME[name] + '_game', literal[1], 0];
        if (PURE.has(name) && args.trim() === '' && /^\s*[.]/.test(code.slice(close + 1))) {
          steps.push(['call', name]); i = close + 1; last = null;
          continue;
        }
        break;
      }
      last = ['prop', name];
      steps.push(['prop', name]);
      i = end;
    }
    if (!last && !steps.length) continue;
    if (last && (last[0] === 'prop' || last[0] === 'index')) steps.pop();
    if (last && last[0] === 'index') last = ['index', values.length - 1, last[1]];
    // Good mods ask first whether something is there.
    const name = last && last[0] !== 'index' ? last[1] : '';
    const asked = name && (whole.includes(`has_method("${name}")`) || whole.includes(`"${name}" in `) || new RegExp(`has_(prop|signal)\\([^)]*"${name}"\\)`).test(whole));
    found.push({ root, steps, values, last, guarded, asked: !!asked });
  }
  const seen = new Set();
  return found.filter((f) => {
    const key = JSON.stringify([f.root, f.steps, f.last]);
    return !seen.has(key) && seen.add(key);
  });
}

/** Returns the script with checks, and what each check is about. */
export function weave(source, first = 0) {
  const text = source.replace(/\r\n/g, '\n'), code = blank(text);
  const lines = code.split('\n'), raw = text.split('\n');
  const sites = [], out = [...raw];
  // Blocks that are open: how far they are indented, and how deep in brackets.
  let blocks = [{ kind: 'class', indent: -1, depth: 0 }];
  let depth = 0, joined = false, inString = false;
  const starts = [];
  let offset = 0;
  const offsets = lines.map((l) => { const o = offset; offset += l.length + 1; return o; });
  for (let n = 0; n < lines.length; n++) {
    const line = lines[n];
    const startsInside = joined || inString;
    const quotes = (line.match(/"""|'''/g) || []).length;
    const wasDepth = depth;
    for (const c of line) if ('([{'.includes(c)) depth++; else if (')]}'.includes(c)) depth--;
    const continues = /\\\s*$/.test(line);
    if (!startsInside && line.trim()) {
      const indent = /^\s*/.exec(line)[0].length;
      while (blocks.length > 1 && (blocks.at(-1).indent >= indent || blocks.at(-1).depth > wasDepth)) blocks.pop();
      const top = blocks.at(-1);
      const statement = top.depth === wasDepth;
      if (statement) starts.push({ n, indent, top });
      const words = line.trim();
      const kind = /^(static\s+)?func\b/.test(words) ? 'func' : /^class\b/.test(words) ? 'class' : /^match\b/.test(words) ? 'match' : 'block';
      if (/:\s*$/.test(line)) {
        const lambda = /\bfunc\s*\w*\s*\([^()]*\)\s*(->\s*\w+\s*)?:\s*$/.test(line);
        if (lambda && kind !== 'func') blocks.push({ kind: 'func', name: 'function', indent, depth, line: n });
        else if (statement) blocks.push({ kind, indent, depth, name: /func\s+(\w+)/.exec(words)?.[1], line: n });
      }
    }
    joined = continues;
    if (quotes % 2) inString = !inString;
  }
  const functions = new Set(), classes = new Set();
  starts.forEach(({ n, indent, top }, at) => {
    if (top.kind === 'class' && top.line !== undefined && !classes.has(top)) {
      // A class inside a script doesn't see the script's own variable.
      classes.add(top);
      if (!/^(extends|@|"|')/.test(lines[n].trim())) {
        out[n] = raw[n].slice(0, indent) + `${WATCH}; ` + raw[n].slice(indent);
        if (/^(static|func|class|enum|signal|const|var|pass)/.test(lines[n].trim())) return;
      } else classes.delete(top);
    }
    if (top.kind === 'class' || top.kind === 'match') return;
    const words = lines[n].trim();
    if (/^(elif|else|@|func\b|class\b|static\b|enum\b|signal\b|const\b)/.test(words) || /^[)\]}]/.test(words)) return;
    let added = '';
    if (top.kind === 'func' && !functions.has(top)) {
      functions.add(top);
      sites.push({ line: top.line + 1, ran: top.name || 'function' });
      added += `__w.ran(${first + sites.length - 1}); `;
    }
    // A statement goes on until the next one starts, but a block inside it is not part of it.
    const end = at + 1 < starts.length ? starts[at + 1].n : lines.length;
    const a = offsets[n], b = end < lines.length ? offsets[end] : code.length;
    for (const c of chains(code.slice(a, b), text.slice(a, b), text)) {
      const { root, values, ...rest } = c;
      sites.push({ line: n + 1, root, ...rest });
      added += `__w.at(${first + sites.length - 1}, ${root}, [${values.join(', ')}]); `;
    }
    if (added) out[n] = raw[n].slice(0, indent) + added + raw[n].slice(indent);
  });
  return { text: out.join('\n') + `\n${WATCH}\n`, sites };
}

function scripts(dir, sub = '') {
  return fs.readdirSync(path.join(dir, sub), { withFileTypes: true }).flatMap((e) => {
    const name = path.posix.join(sub, e.name);
    if (e.isDirectory()) return scripts(dir, name);
    return e.name.endsWith('.gd') ? [name] : [];
  });
}

if (process.argv[1] && import.meta.url === new URL(`file://${path.resolve(process.argv[1])}`).href) {
  const out = { mods: {}, sites: [] };
  for (const dir of process.argv.slice(2)) {
    const id = JSON.parse(fs.readFileSync(path.join(dir, 'mod.json'), 'utf8')).id ?? path.basename(dir);
    out.mods[id] = {};
    for (const file of scripts(dir)) {
      const { text, sites } = weave(fs.readFileSync(path.join(dir, file), 'utf8'), out.sites.length);
      for (const s of sites) out.sites.push({ mod: id, file, ...s });
      out.mods[id][file] = text;
    }
  }
  process.stdout.write(JSON.stringify(out));
}
