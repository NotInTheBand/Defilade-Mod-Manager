//! The numbers for programs: what an AI assistant gets through MCP, and a script from the
//! command line. It only reads.

use super::{
    changes, find, have, read, told, words, About, Against, Column, Curve, Fit, Kept, Reading,
    Sheet, When,
};
use crate::{game::Game, Result};
use serde_json::{json, Map, Value};
use std::path::Path;

/// An answer has to fit in what an assistant can keep in mind.
const MOST_ROWS: usize = 150;
const MOST_CHANGES: usize = 300;
const MOST_POINTS: usize = 40;

/// What can be asked, as MCP describes it.
pub fn tools() -> Value {
    let when = json!({"type": "string", "enum": ["menu", "match"],
        "description": "Numbers read at the main menu (the default) or in a battle, where the mode can change prices, reach and damage"});
    let list =
        |about: &str| json!({"type": "array", "items": {"type": "string"}, "description": about});
    let tool = |name: &str, about: &str, mut has: Value, needs: &[&str]| {
        has["when"] = when.clone();
        json!({
            "name": name,
            "description": about,
            "inputSchema": {"type": "object", "properties": has, "required": needs, "additionalProperties": false},
            "annotations": {"readOnlyHint": true, "openWorldHint": false},
        })
    };
    json!([
        tool("list", "Start here. The version of Defilade the numbers come from, the mods that were on, and every table and curve with its id", json!({}), &[]),
        tool("sheet", "Read one table, such as vehicles, soldiers, explosions, artillery or shop",
            json!({
                "id": {"type": "string", "description": "From list"},
                "rows": list("Only rows whose name has one of these words"),
                "columns": list("Only columns whose name has one of these words. Without this, only the most important ones come"),
                "all_columns": {"type": "boolean"},
            }), &["id"]),
        tool("curve", "Read one curve: what the game's own functions answer over a range, such as hit chance by distance",
            json!({
                "id": {"type": "string", "description": "From list"},
                "lines": list("Only lines whose name has one of these words"),
                "at": {"type": "array", "items": {"type": "number"}, "description": "Answers for exactly these places, worked out between the two nearest points"},
            }), &["id"]),
        tool("find", "Search every constant and static variable of every script of the game by words in the script's path or the name",
            json!({"text": {"type": "string", "description": "All words have to be there, such as 'grenade lethal'"}}), &["text"]),
        tool("notes", "How the game puts its numbers together, explained in words. Each says whether the scripts it is about have changed since it was written", json!({}), &[]),
        tool("changes", "What is different from an earlier reading: after the last update of Defilade, since the time before (for example without a mod), or in a battle compared with the main menu",
            json!({"against": {"type": "string", "enum": ["update", "last", "menu"]}}), &["against"]),
    ])
}

fn text<'a>(with: &'a Value, name: &str) -> Result<&'a str> {
    let text = with[name].as_str().filter(|t| !t.trim().is_empty());
    text.ok_or_else(|| format!("This needs \"{name}\""))
}

/// The words in a list, or one alone.
fn some(with: &Value, name: &str) -> Vec<String> {
    let all = with[name].as_array().cloned();
    let all = all.unwrap_or_else(|| vec![with[name].clone()]);
    let all = all.iter().filter_map(|w| Some(w.as_str()?.to_lowercase()));
    all.filter(|w| !w.is_empty()).take(50).collect()
}

fn wanted(name: &str, words: &[String]) -> bool {
    let name = name.to_lowercase();
    words.is_empty() || words.iter().any(|w| name.contains(w.as_str()))
}

/// Answers one of `tools`.
pub fn answer(game: Option<&Game>, store: &Path, tool: &str, with: &Value) -> Result<Value> {
    let when = match with["when"].as_str() {
        None | Some("menu") => When::Menu,
        Some("match") => When::Match,
        _ => return Err("\"when\" is either \"menu\" or \"match\"".into()),
    };
    if tool == "changes" {
        let against = match text(with, "against")? {
            "update" => Against::Update,
            "last" => Against::Last,
            "menu" => Against::Menu,
            _ => return Err("\"against\" is \"update\", \"last\" or \"menu\"".into()),
        };
        let when = if against == Against::Menu {
            When::Match
        } else {
            when
        };
        let mut found = changes(game, store, when, against)?;
        found.left_out += found.changes.len().saturating_sub(MOST_CHANGES);
        found.changes.truncate(MOST_CHANGES);
        return Ok(json!(found));
    }
    let now = read(game, store, when)?;
    let mut out = match tool {
        "list" => list(&now, have(game, store)),
        "sheet" => {
            let id = text(with, "id")?;
            let found = now.sheets.iter().find(|s| s.id == id);
            sheet(found.ok_or_else(|| no_such(&now, id))?, with)
        }
        "curve" => {
            let id = text(with, "id")?;
            let found = now.curves.iter().find(|c| c.id == id);
            curve(found.ok_or_else(|| no_such(&now, id))?, with)
        }
        "find" => json!(find(&now, text(with, "text")?)),
        "notes" => {
            let all = told(store, &now).into_iter().map(|n| {
                let mut out = json!(n);
                out["fit"] = n.fit.words().into();
                if let Fit::Changed(scripts) = n.fit {
                    out["changed"] = json!(scripts);
                }
                out["values"] = n.values.into_iter().collect::<Map<_, _>>().into();
                out
            });
            json!({"notes": all.collect::<Vec<_>>()})
        }
        _ => return Err(format!("There is no \"{tool}\"")),
    };
    out["game"] = json!(now.game);
    out["when"] = json!(now.when);
    Ok(out)
}

fn no_such(now: &Reading, id: &str) -> String {
    let sheets = now.sheets.iter().map(|s| s.id.as_str());
    let all: Vec<_> = sheets
        .chain(now.curves.iter().map(|c| c.id.as_str()))
        .collect();
    format!("There is no \"{id}\". There are: {}", all.join(", "))
}

fn list(now: &Reading, have: Vec<Kept>) -> Value {
    let sheets = now.sheets.iter().map(|s| {
        json!({"id": s.id, "title": s.title, "about": s.about, "rows": s.rows.len(), "columns": s.columns.len()})
    });
    let curves = now.curves.iter().map(|c| {
        json!({"id": c.id, "title": c.title, "about": c.about, "x": c.x, "y": c.y, "lines": c.lines.len()})
    });
    json!({
        "read": About::from(now),
        "readings": have.iter().map(|k| k.when).collect::<Vec<_>>(),
        "sheets": sheets.collect::<Vec<_>>(),
        "curves": curves.collect::<Vec<_>>(),
        "scripts_with_values": now.values.len(),
        "missing": now.missing,
    })
}

fn sheet(s: &Sheet, with: &Value) -> Value {
    let (rows, columns) = (some(with, "rows"), some(with, "columns"));
    let all = with["all_columns"] == true;
    let shown = |i: usize, c: &Column| {
        i == 0
            || if columns.is_empty() {
                all || c.first
            } else {
                wanted(&c.name, &columns)
            }
    };
    let places: Vec<_> = (0..s.columns.len())
        .filter(|i| shown(*i, &s.columns[*i]))
        .collect();
    let picked: Vec<_> = s
        .rows
        .iter()
        .filter(|r| wanted(&words(&r[0]), &rows))
        .collect();
    let out = picked.iter().take(MOST_ROWS).map(|row| {
        let cells = places.iter().filter(|i| !row[**i].is_null());
        cells
            .map(|i| (s.columns[*i].name.clone(), row[*i].clone()))
            .collect::<Map<_, _>>()
    });
    let from = places
        .iter()
        .map(|i| &s.columns[*i])
        .filter(|c| !c.from.is_empty());
    let from: Map<_, _> = from
        .map(|c| (c.name.clone(), c.from.clone().into()))
        .collect();
    let hidden = s
        .columns
        .iter()
        .enumerate()
        .filter(|(i, _)| !places.contains(i));
    json!({
        "title": s.title,
        "about": s.about,
        "rows": out.collect::<Vec<_>>(),
        "rows_left_out": picked.len().saturating_sub(MOST_ROWS),
        "from": from,
        "other_columns": hidden.map(|(_, c)| &c.name).collect::<Vec<_>>(),
    })
}

fn curve(c: &Curve, with: &Value) -> Value {
    let lines = some(with, "lines");
    let at: Vec<f64> = with["at"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_f64)
        .take(200)
        .collect();
    let out = c.lines.iter().filter(|l| wanted(&l.name, &lines)).map(|l| {
        let points: Vec<_> = if at.is_empty() {
            let last = l.points.len().saturating_sub(1);
            // Evenly, with both ends.
            let every = last.div_ceil(MOST_POINTS).max(1);
            let some = l
                .points
                .iter()
                .enumerate()
                .filter(|(i, _)| i % every == 0 || *i == last);
            some.map(|(_, p)| json!(p)).collect()
        } else {
            at.iter()
                .map(|x| json!([x, between(&l.points, *x)]))
                .collect()
        };
        json!({"name": l.name, "points": points})
    });
    json!({
        "title": c.title, "about": c.about, "x": c.x, "y": c.y, "from": c.from,
        "lines": out.collect::<Vec<_>>(),
    })
}

/// Nothing outside of what the game was asked for.
fn between(points: &[[f64; 2]], x: f64) -> Option<f64> {
    points.windows(2).find_map(|p| {
        let ([a, from], [b, to]) = (p[0], p[1]);
        let (low, high) = (a.min(b), a.max(b));
        if !(low..=high).contains(&x) {
            return None;
        }
        Some(if a == b {
            from
        } else {
            from + (to - from) * (x - a) / (b - a)
        })
    })
}
