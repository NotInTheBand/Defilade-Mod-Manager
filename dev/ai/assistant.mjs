// Prototype. A small server that gives any AI assistant with MCP support the manager's
// tools for one mod. It runs on this computer, talks over stdin and stdout only, needs no
// account, and takes no paths or commands from the assistant.
//
//   node assistant.mjs <mod folder> <DefiladeSE folder> <Godot editor> <release template> [reference.json]
import { execFile } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import readline from 'node:readline';
import { facts } from './facts.mjs';

const [mod, se, godot, template, reference] = process.argv.slice(2);
const here = import.meta.dirname;
const MOST = 60;

function watched() {
  return new Promise((done) => {
    execFile(path.join(here, 'test/run.sh'), [godot, template, se, mod], { timeout: 60_000 }, (error, out) => {
      const [log, found = ''] = out.split('---- watch.jsonl\n');
      const entries = found.split('\n').filter(Boolean).map((l) => JSON.parse(l));
      const say = (level) => entries.filter((e) => e.level === level).slice(0, MOST).map((e) => `${e.file}:${e.line} ${e.text}`);
      const crash = /Exit code (\d+)/.exec(log);
      done([
        'This ran in a small stand-in for the game, not in Defilade.',
        crash ? `It stopped early with exit code ${crash[1]}. Look at the last mistake below first.` : 'It ran to the end.',
        `\nMistakes (${say('error').length}):`, ...say('error'),
        '\nNames that gave null:', ...say('warn'),
        '\nNever ran:', ...say('info'),
        '\nLog:', ...log.split('\n').filter((l) => /\[(INFO|WARN|ERROR)\]|SCRIPT ERROR|Parse Error/.test(l)).slice(-MOST),
        error && !crash ? `\nThe run itself failed: ${error.message.split('\n')[0]}` : '',
      ].join('\n'));
    });
  });
}

function names({ text = '' }) {
  if (!reference || !fs.existsSync(reference)) return 'There is no list of the game\'s names on this computer yet.';
  const word = String(text).toLowerCase(), found = [];
  for (const [file, s] of Object.entries(JSON.parse(fs.readFileSync(reference, 'utf8')).scripts)) {
    for (const v of s.vars ?? []) if (v.name.toLowerCase().includes(word)) found.push(`${file}: var ${v.name}: ${v.type}`);
    for (const m of s.methods ?? []) {
      if (m.name.toLowerCase().includes(word)) found.push(`${file}: func ${m.name}(${m.args.map((a) => `${a.name}: ${a.type}`).join(', ')})`);
    }
    for (const n of s.signals ?? []) if ((n.name ?? n).toLowerCase().includes(word)) found.push(`${file}: signal ${n.name ?? n}`);
  }
  return found.length ? found.slice(0, MOST).join('\n') : `The game has nothing with "${text}" in its name.`;
}

const none = { type: 'object', properties: {} };
const TOOLS = {
  guide: { description: 'How Defilade mods work and what goes wrong in them. Read this first.', inputSchema: none, run: () => facts(se) },
  watched_run: { description: 'Runs the mod and lists mistakes the game would hide, with file and line, and functions that never ran. Use after every change.', inputSchema: none, run: watched },
  find_name: { description: 'Looks up real properties, functions and signals of the game. Use before you write one.', inputSchema: { type: 'object', properties: { text: { type: 'string' } }, required: ['text'] }, run: names },
};

const send = (id, result) => process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id, ...result }) + '\n');
readline.createInterface({ input: process.stdin }).on('line', async (line) => {
  let ask;
  try { ask = JSON.parse(line); } catch { return; }
  const { id, method, params } = ask;
  if (id === undefined) return;
  if (method === 'initialize') {
    send(id, { result: { protocolVersion: params?.protocolVersion ?? '2025-06-18', capabilities: { tools: {} }, serverInfo: { name: 'defilade-mods', version: '0.0.1' } } });
  } else if (method === 'ping') send(id, { result: {} });
  else if (method === 'tools/list') {
    send(id, { result: { tools: Object.entries(TOOLS).map(([name, { run, ...t }]) => ({ name, ...t })) } });
  } else if (method === 'tools/call' && Object.hasOwn(TOOLS, params?.name)) {
    const text = await TOOLS[params.name].run(params.arguments ?? {});
    send(id, { result: { content: [{ type: 'text', text }] } });
  } else send(id, { error: { code: -32601, message: 'Unknown' } });
});
