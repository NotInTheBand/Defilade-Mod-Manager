// Prototype. Writes the facts an AI assistant needs to get a Defilade mod right, read from
// the DefiladeSE that is installed, as AGENTS.md (most assistants read that by themselves)
// and a CLAUDE.md that points to it. Existing files are left alone.
//
//   node facts.mjs <DefiladeSE folder> [mod folder]     without a mod folder it only prints
import fs from 'node:fs';
import path from 'node:path';

export function facts(se) {
  const api = fs.readFileSync(path.join(se, 'core/DefiladeAPI.gd'), 'utf8').replace(/\r/g, '');
  const version = /SE_VERSION := "([^"]+)"/.exec(fs.readFileSync(path.join(se, 'core/DefiladeSE.gd'), 'utf8'))?.[1];
  const functions = [...api.matchAll(/^func ([a-z]\w*\(.*\)(?: -> [\w\[\]]+)?):/gm)].map((m) => `- \`${m[1]}\``);
  const events = [...api.matchAll(/^#\s+"(\w+)"\s+\((.*)\)/gm)].map((m) => m[1]);
  return `# Making this Defilade mod

This folder is a mod for the Steam game Defilade: Godot 4.7.1, GDScript, loaded by DefiladeSE ${version}.
The mod is \`mod.json\` and the script it names. There is no Godot project and nothing to build.

## The game hides your mistakes

A release build of Godot skips a bad call, a missing property or a null without a message, and goes on.
**"No errors in the log" does not mean that it works.** After every change:

1. Run the script check. It finds what doesn't compile.
2. Do a watched run. It lists missing names, nulls and freed objects with file and line, and the functions that never ran.
3. Fix those before anything else. If a function never ran, find out why before you call it done.

Never invent the name of a property or function of the game. Look it up. If you can't, say so and
ask for a watched run.

## What DefiladeSE offers

\`_mod_init(api)\` gets an object with exactly these functions:

${functions.join('\n')}

Events for \`api.on\`: ${events.map((e) => `\`${e}\``).join(', ')}. Any other name is accepted without a word, and never fires unless a mod emits it.

## Things that go wrong

- An event passes one value. \`setting_changed\` passes one Dictionary with \`mod_id\`, \`key\` and \`value\`, although
  a comment in DefiladeSE shows three values. A function with three parameters is never called.
- \`get_prop\`, \`set_prop\`, \`has_prop\` and \`scale_prop\` go through every property of the object, each time.
  Five of them for each of 60 soldiers took 25 ms, against 0.03 ms for plain \`soldier.hp\`.
  Don't use them in \`tick\`, \`_process\` or a loop over units. To ask whether a name exists, use \`"hp" in soldier\`.
- \`get_prop\` and \`get\` give null or your default for a name that doesn't exist, so they hide a wrong name.
- Soldiers and vehicles are freed during a battle. Ask \`is_instance_valid(it)\` before you use one you kept.
  In this build a freed object also equals null.
- \`_mod_unload\` is not called when the game closes. Free nodes you keep outside the scene in \`_exit_tree\` too,
  or the game can crash while it closes.
- Undo in \`_mod_unload\` what you changed. Reload Mods and switching the mod off depend on it.
- No \`class_name\`. Load your other scripts with \`api.load_script("file.gd")\`.
- Do nothing that changes the game while \`api.is_online_mp()\` is true.

## Limits

- Change only files in this folder. Don't touch \`Defilade.exe\`, \`Defilade.pck\`, saves or other mods.
- Don't start programs, use the internet, or read files outside the mod. Players are warned about mods that can.
- Don't copy code or files from another mod unless its licence allows it.
- When you are done, tell the person in plain words what the mod changes, and what they should try in the game.
`;
}

if (process.argv[1]?.endsWith('facts.mjs')) {
  const [se, mod] = process.argv.slice(2);
  const text = facts(se);
  if (!mod) process.stdout.write(text);
  else for (const [name, body] of [['AGENTS.md', text], ['CLAUDE.md', '@AGENTS.md\n']]) {
    const file = path.join(mod, name);
    if (fs.existsSync(file)) console.log(`${name} is already there, so it was left alone`);
    else fs.writeFileSync(file, body);
  }
}
