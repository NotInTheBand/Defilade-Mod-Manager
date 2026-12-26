//! Exports: tables as .csv, and everything as one web page that works without this app.

use super::{words, Changes, Curve, Reading, Told, When};
use crate::{ctx, files, Result};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

// The window shows the numbers with the same two files.
const VIEW: &str = include_str!("../../../../ui/sheets.js");
const STYLE: &str = include_str!("../../../../ui/sheets.css");

/// Such as "Defilade 0.1.300 at the main menu".
pub fn file_name(now: &Reading) -> String {
    let fine = |c: char| c.is_ascii_alphanumeric() || c == '.';
    let game: String = now.game.chars().filter(|c| fine(*c)).collect();
    let place = match now.when {
        When::Menu => "at the main menu",
        When::Match => "in a battle",
    };
    format!("Defilade {} {place}", game.trim_matches('.'))
}

/// One line of a table. Spreadsheets run a text that begins like a formula, so it gets a quote.
fn line(out: &mut String, cells: impl IntoIterator<Item = Value>) {
    for (i, cell) in cells.into_iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let mut text = words(&cell);
        if !cell.is_number() && text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
            text.insert(0, '\'');
        }
        if text.contains(['"', ',', '\n', '\r']) {
            text = format!("\"{}\"", text.replace('"', "\"\""));
        }
        out.push_str(&text);
    }
    out.push_str("\r\n");
}

fn curve(c: &Curve) -> String {
    let mut out = String::new();
    let names = c.lines.iter().map(|l| l.name.clone().into());
    line(&mut out, [c.x.clone().into()].into_iter().chain(names));
    let mut all: Vec<f64> = c
        .lines
        .iter()
        .flat_map(|l| &l.points)
        .map(|p| p[0])
        .collect();
    all.sort_by(f64::total_cmp);
    all.dedup();
    for x in all {
        let at = |l: &super::Line| {
            let point = l.points.iter().find(|p| p[0] == x);
            point.map_or(Value::Null, |p| json!(p[1]))
        };
        line(
            &mut out,
            [json!(x)].into_iter().chain(c.lines.iter().map(at)),
        );
    }
    out
}

/// The table or curve with this id.
fn csv(now: &Reading, id: &str) -> Option<String> {
    let mut out = String::new();
    if let Some(sheet) = now.sheets.iter().find(|s| s.id == id) {
        line(
            &mut out,
            sheet.columns.iter().map(|c| c.name.clone().into()),
        );
        for row in &sheet.rows {
            line(&mut out, row.iter().cloned());
        }
        return Some(out);
    }
    if id == "values" {
        line(
            &mut out,
            ["script", "name", "kind", "value"].map(Value::from),
        );
        for (path, script) in &now.values {
            for (kind, all) in [
                ("constant", &script.constants),
                ("variable", &script.variables),
            ] {
                for (name, value) in all {
                    let start = [path.as_str(), name, kind].map(Value::from);
                    line(&mut out, start.into_iter().chain([value.clone()]));
                }
            }
        }
        return Some(out);
    }
    now.curves.iter().find(|c| c.id == id).map(curve)
}

fn put(path: &Path, text: &str) -> Result<()> {
    let tmp = files::unfinished(path);
    let written = files::replace_through(tmp, path, |file| file.write_all(text.as_bytes()));
    ctx(written, format!("Could not write {}", path.display()))
}

/// One table or curve, or `values` for every value of every script.
pub fn write_sheet(now: &Reading, id: &str, file: &Path) -> Result<()> {
    put(file, &csv(now, id).ok_or("There is no such table")?)
}

/// Every table and curve as a file of its own, in a new folder inside `into`.
pub fn write_all(now: &Reading, told: &[Told], into: &Path) -> Result<PathBuf> {
    let name = format!("{} (CSV)", file_name(now));
    let free = (1..1000).map(|n| match n {
        1 => into.join(&name),
        n => into.join(format!("{name} {n}")),
    });
    let mut free = free.filter(|p| !p.exists());
    let dir = free
        .next()
        .ok_or("There are too many exports in this folder")?;
    ctx(
        fs::create_dir(&dir),
        "Could not make a folder for the export",
    )?;
    let mut about = format!(
        "{}\r\nRead from the running game by Defilade Mod Management. Steam build {}.\r\nMods that were on: {}\r\n\r\n",
        file_name(now),
        if now.build.is_empty() { "unknown" } else { &now.build },
        if now.mods.is_empty() { "none".into() } else { now.mods.join(", ") },
    );
    let sheets = now.sheets.iter().map(|s| (&s.id, &s.title, &s.about));
    let curves = now.curves.iter().map(|c| (&c.id, &c.title, &c.about));
    for (id, title, text) in sheets.chain(curves) {
        put(
            &dir.join(format!("{id}.csv")),
            &csv(now, id).unwrap_or_default(),
        )?;
        about += &format!("{id}.csv: {title}. {text}\r\n");
    }
    put(
        &dir.join("values.csv"),
        &csv(now, "values").unwrap_or_default(),
    )?;
    about += "values.csv: Every value of every script.\r\n\r\n";
    for note in told {
        about += &format!(
            "{} ({}, read in {})\r\n{}\r\n\r\n",
            note.title,
            note.fit.words(),
            note.version,
            note.text
        );
    }
    put(&dir.join("read me.txt"), &about)?;
    Ok(dir)
}

/// Everything as one web page, with search and charts. It loads nothing from anywhere.
pub fn write_page(
    now: &Reading,
    told: &[Told],
    changes: Option<&Changes>,
    file: &Path,
) -> Result<()> {
    let data = json!({"reading": now, "notes": told, "changes": changes});
    // Nothing in a text may end the script it stands in.
    let data = data.to_string().replace('<', "\\u003c");
    let title = file_name(now);
    let page = format!(
        r#"<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'">
<title>{title}</title>
<style>{STYLE}</style>
<body class="sheets-page">
<main id="sheets"></main>
<script type="application/json" id="data">{data}</script>
<script>{VIEW}
Sheets.show(document.getElementById("sheets"), JSON.parse(document.getElementById("data").textContent));
</script>
</html>
"#
    );
    put(file, &page)
}
