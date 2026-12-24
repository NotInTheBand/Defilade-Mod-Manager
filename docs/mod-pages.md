# Give your mod a page in Defilade Mod Management

Your mod can have its own page in the manager's **Mod pages** tab. The page can show texts, numbers, tables, buttons and your settings, before the game starts and while it runs.

You write one file, `manager_page.json`, and put it beside your `mod.json`. The manager draws the page from it. Players do nothing extra: they drag your mod's zip into the manager as always, and the page comes with it. If they remove the mod, the page goes too.

Your mod keeps working for everyone without the manager, because DefiladeSE ignores this file.

**You may not need one.** Every setting you register with DefiladeSE shows up in the tab by itself, and so do your action buttons.

This guide is for page format **1**. The format is new (December 2026) and has been tried with DefiladeSE 1.1.3 in a stand-in for the game, not in the real game yet.

## Start with the smallest page

```json
{
  "format": 1,
  "title": "My mod",
  "text": "One line about it.",
  "parts": [
    { "type": "settings" },
    { "type": "text", "look": "note", "text": "Thanks for playing with it." }
  ]
}
```

[`example_page_mod`](example_page_mod) is a complete small mod with every important part. Copy that folder to start your own.

## Try it and check it

1. In the manager, turn on **Developer mode** under Options.
2. Choose **Add mods**, **Link my mod's folder**, and turn the mod on.
3. Open **Mod pages**. The file is read again each time you come back to the manager's window.
4. Press **Check my mods** in the log. It names each mistake in the page and the part it is in, such as `Tab 2, part 1: "txt" isn't known here`.

A mistake in one part doesn't take the page away. The manager leaves that part out, or shows it empty, and draws the rest.

When you're done, **Pack for Nexus Mods** makes the zip with everything in it. If you make the zip yourself, put the file at `mods/your_mod/manager_page.json`.

## The page

| Name | What it is |
| --- | --- |
| `format` | Always `1`. Needed. |
| `title` | The heading. Without it, your mod's name is used. |
| `text` | One line below the heading. |
| `parts` | What is on the page, from top to bottom. |
| `tabs` | Instead of `parts`, for a page with several tabs: `[{ "title": "Overview", "parts": [ … ] }]` |

## The parts

Each part has a `type`. All texts are plain: HTML, BBCode and Markdown show up as they are written.

| `type` | Shows | Names in it |
| --- | --- | --- |
| `heading` | A small heading | `text` |
| `text` | A paragraph. `\n` starts a new line. | `text`, and `look`: `normal`, `note` or `warning`. A warning says "From the mod" above it. |
| `values` | Numbers or short texts in boxes | `items`: `[{ "label": …, "value": … }]` |
| `progress` | A bar | `label`, `value`, and `max` (100 without it) |
| `list` | Lines with a dot | `items`, and `empty`: what to say when there are none |
| `table` | Rows and columns | `columns`, `rows`, `button`, `empty` |
| `settings` | Your settings, ready to change | `keys`: which ones, in your order. Without it: all that no other part names. |
| `buttons` | Buttons in a row | `items`: `[{ "label": …, "press": …, "confirm": … }]` |

A table says which name of a row goes in which column:

```json
{
  "type": "table",
  "columns": [
    { "title": "Mission", "from": "name" },
    { "title": "Best result", "from": "best" }
  ],
  "rows": { "file": "missions.json", "at": "all" },
  "button": { "label": "Start", "press": "start" },
  "empty": "No missions yet."
}
```

With a `button`, every row gets one, and every row needs an `id`.

## Where values come from

Wherever a part shows a value or a list, you can write it in place, or say where to get it:

| Written as | Means |
| --- | --- |
| `"Snow"`, `12`, `true` | Exactly that. `true` and `false` show as Yes and No. |
| `{ "file": "times.json", "at": "best" }` | From a `.json` file in your mod's folder. Works while the game is closed too. `at` leads into the file: `"waves.0.name"` is the name of the first entry of `waves`. |
| `{ "live": "men" }` | What your script sent last. Only there while the game runs. |

Add `"else"` for what to show when there is nothing yet: `{ "live": "men", "else": "Not running" }`.

This works for `value` in `values` and `progress`, for `max`, for `text` in a `text` part, for `items` in a `list` and for `rows` in a `table`. Labels, titles and buttons are always written in place.

## While the game runs

This needs the player to have started Defilade with **Play** in the manager. Everything goes through DefiladeSE's own events, so without the manager nobody hears them and nothing breaks.

**Send values to the page:**

```gdscript
_api.emit("manager_show", {"mod": _api.mod_id, "values": {"men": 312, "state": "Working"}})
```

Send only what changed if you like: the rest stays. Once a second is enough, because the page doesn't look more often. Don't send anything in every frame.

**Hear a button:**

```gdscript
func _mod_init(api) -> void:
	_api = api
	_api.on("manager_pressed", _on_pressed)

func _on_pressed(pressed: Dictionary) -> void:
	# Every mod hears every button, so look whose it is first.
	if pressed.mod != _api.mod_id:
		return
	match pressed.button:
		"restart": _restart()
		"start": _start_mission(pressed.row) # The id of the row, as a text.
```

- Buttons are off while the game is closed.
- A button can be pressed at any time: in the menu, in a battle or in an online match. Look with `_api.is_in_match()` and `_api.is_online_mp()` whether it fits, and send a value that says why if it doesn't.
- Give buttons that lose something a `confirm`, a question the manager asks first.
- Defilade can run a battle in a second process. Mods there can't talk to the page.

**Settings** go the same way as from the F9 menu: DefiladeSE saves the new value, calls your `callback` and sends `setting_changed`. Give a setting a `callback` if it can count at once. For one without, the page says that it may only count from the next battle or start.

## What a page can't do

The manager is also there to protect players, so a page only ever holds data.

- No scripts, HTML, styles, pictures or links. To lead to a website, write its address in a text.
- No files outside your mod's folder, no links to other folders, and only `.json`.
- No text fields apart from your settings.
- No name that looks like a part of the manager. A question from `confirm` always says which mod asks it.

If you need more than this, open an issue and describe what for.

## Limits

| | At most |
| --- | --- |
| `manager_page.json`, and each data file | 1 MB |
| Different data files | 12 |
| Tabs | 12 |
| Parts on a tab, and entries in `items` or `keys` | 60 |
| Columns | 8 |
| Rows in a table or list | 500, and 2,000 on the whole page |
| Labels and titles | 80 characters |
| Values and other lines | 300 characters |
| A paragraph | 4,000 characters |
| What all mods together show live | 1,000,000 characters |

## Later versions

- What works in format 1 keeps working.
- New types of parts can come without a new format. An older manager leaves out a part it doesn't know and tells the player so.
- The format number only goes up for something an older manager would show wrongly. It then says that it needs an update, and shows your settings instead.

## For AI assistants

To add a page to a mod:

1. Read the mod's scripts. List its `register_setting` keys, the `.json` files it saves with `save_json`, and what a player would want to see or press.
2. Write `manager_page.json` with only the names in this guide. Use only setting keys and file contents that exist.
3. For each `live` name, send it with `manager_show`. For each `press`, handle it in `manager_pressed`.
4. Change nothing else in how the mod works, and don't make it depend on the manager.
5. Ask the person to press **Check my mods** and give you what it says. It can't tell whether a button does the right thing, so tell them what to try in the game.
