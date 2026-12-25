//! With made-up units and numbers only. The real ones never belong in here.

use super::*;
use crate::mods::tests::game;

fn book() -> Value {
    json!({
        "format": 1, "game": "0.0.9", "when": "menu",
        "sheets": [{
            "id": "vehicles", "group": "Units", "title": "Vehicles", "about": "Made up.",
            "columns": [{"name": "id", "from": "", "first": true}, {"name": "speed", "from": "a/car.gd: SPEED", "first": true},
                {"name": "horn", "from": "", "first": false}],
            "rows": [["CART", 4.0, "=1+1"], ["SLED", 7.5, "a \"b\", c"]],
        }],
        "curves": [{"id": "drop", "group": "Bullets", "title": "Drop", "about": "", "x": "metres", "y": "metres", "from": "a/b.gd: drop()",
            "ours": "", "lines": [{"name": "pea", "points": [[0.0, 0.0], [10.0, 1.0], [20.0, 4.0]]}, {"name": "nut", "points": [[10.0, 2.0], [20.0, 8.0]]}]}],
        "values": {"a/car.gd": {"constants": {"SPEED": [4.0, 7.5], "WHEELS": 4}, "variables": {"now": 1.0}}},
        "prints": {"a/car.gd": "aaaa"}, "missing": [],
    })
}

fn reading(book: Value) -> Reading {
    let book = serde_json::from_value(book).unwrap();
    Reading::from(
        book,
        When::Menu,
        &json!({"mods": ["Mud 1.0"]}),
        "7".into(),
        5,
    )
    .unwrap()
}

/// As the helper and the guard leave it after a game.
fn after_a_game(g: &Game, book: &Value, build: &str) {
    let dir = folder(g).unwrap();
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("main.gd"), SCRIPT).unwrap();
    fs::write(dir.join("reader.gd"), READER).unwrap();
    fs::write(dir.join("mod.json"), manifest().to_string()).unwrap();
    fs::write(dir.join(WITH), r#"{"mods": ["Mud 1.0"]}"#).unwrap();
    fs::write(dir.join("menu.json"), book.to_string()).unwrap();
    assert!(is_ours(&dir));
    played(g, Some(build)).unwrap();
}

#[test]
fn keeps_what_the_helper_wrote_and_tells_what_an_update_changed() {
    let t = tempfile::tempdir().unwrap();
    let (g, store) = (game(t.path()), t.path().join("numbers"));
    assert!(read(Some(&g), &store, When::Menu).is_err());

    after_a_game(&g, &book(), "7");
    // Already there while the game runs.
    assert_eq!(read(Some(&g), &store, When::Menu).unwrap().build, "");
    collect(&g, &store).unwrap();
    assert!(!folder(&g).unwrap().exists());
    let kept = read(Some(&g), &store, When::Menu).unwrap();
    assert_eq!((kept.game.as_str(), kept.build.as_str()), ("0.0.9", "7"));
    assert_eq!(kept.mods, ["Mud 1.0"]);
    assert!(matches!(
        have(Some(&g), &store)[..],
        [Kept {
            when: When::Menu,
            ..
        }]
    ));
    assert!(changes(Some(&g), &store, When::Menu, Against::Update).is_err());

    let mut new = book();
    new["game"] = "0.1.0".into();
    new["sheets"][0]["rows"][0][1] = 5.0.into();
    new["sheets"][0]["rows"][1][0] = "BARGE".into();
    new["values"]["a/car.gd"]["constants"] = json!({"SPEED": [5.0, 7.5], "WHEELS": 6});
    new["prints"]["a/car.gd"] = "bbbb".into();
    after_a_game(&g, &new, "8");
    // The same answer during that game and after it.
    let during = changes(Some(&g), &store, When::Menu, Against::Update).unwrap();
    collect(&g, &store).unwrap();
    let c = changes(Some(&g), &store, When::Menu, Against::Update).unwrap();
    assert_eq!(during.changes, c.changes);
    let told: Vec<_> = c
        .changes
        .iter()
        .map(|c| format!("{}: {}", c.place, c.what))
        .collect();
    // SPEED is a column of the sheet, so it isn't named twice.
    assert_eq!(
        told,
        [
            "Vehicles: CART, speed",
            "Vehicles: BARGE",
            "Vehicles: SLED",
            "a/car.gd: WHEELS"
        ]
    );
    assert_eq!(
        (words(&c.changes[0].before), words(&c.changes[0].after)),
        ("4".into(), "5".into())
    );
    assert_eq!(c.scripts, ["a/car.gd"]);
    assert!(c.curves.is_empty());

    // Another game without an update leaves that comparison as it is.
    after_a_game(&g, &new, "8");
    collect(&g, &store).unwrap();
    assert_eq!(
        changes(Some(&g), &store, When::Menu, Against::Update)
            .unwrap()
            .changes,
        c.changes
    );
    assert!(changes(Some(&g), &store, When::Menu, Against::Last)
        .unwrap()
        .changes
        .is_empty());
}

#[test]
fn leaves_alone_what_isnt_ours() {
    let t = tempfile::tempdir().unwrap();
    let g = game(t.path());
    after_a_game(&g, &book(), "7");
    let dir = folder(&g).unwrap();
    fs::write(dir.join("else.txt"), "mine").unwrap();
    assert!(!is_ours(&dir));
    collect(&g, &t.path().join("numbers")).unwrap();
    assert!(dir.join("else.txt").exists());
}

#[test]
fn copes_with_a_list_that_a_mod_changed() {
    let mut odd = book();
    odd["sheets"][0]["rows"] = json!([[], ["X", {"a": "x".repeat(9_000)}, "\u{202e}x", 1, 2, 3]]);
    let mut bad = odd["sheets"][0].clone();
    bad["id"] = "../up".into();
    odd["sheets"].as_array_mut().unwrap().push(bad);
    let r = reading(odd);
    assert_eq!(r.sheets.len(), 1);
    assert!(r.sheets[0].rows.iter().all(|row| row.len() == 3));
    assert!(words(&r.sheets[0].rows[1][1]).chars().count() <= MAX_CELL);
    assert_eq!(r.sheets[0].rows[1][2], "x");
    let empty = serde_json::from_value(json!({"format": 1})).unwrap();
    assert!(Reading::from(empty, When::Menu, &Value::Null, String::new(), 0).is_err());
}

#[test]
fn notes_say_whether_they_still_fit() {
    let t = tempfile::tempdir().unwrap();
    let note = notes().remove(0);
    let mut then = reading(book());
    then.game = note.version.clone();
    then.prints = note
        .scripts
        .iter()
        .map(|s| (s.clone(), "a".into()))
        .collect();
    let fit = |r: &Reading| told(t.path(), r).remove(0).fit;
    assert_eq!(fit(&then), Fit::Same);
    let mut now = then.clone();
    now.game = "9.9".into();
    assert_eq!(fit(&now), Fit::Unknown);
    keep(t.path(), &then).unwrap();
    assert_eq!(fit(&now), Fit::Same);
    now.prints.insert(note.scripts[0].clone(), "b".into());
    assert_eq!(fit(&now), Fit::Changed(vec![note.scripts[0].clone()]));
}

#[test]
fn notes_are_complete() {
    let all = notes();
    let ids: HashSet<_> = all.iter().map(|n| &n.id).collect();
    assert_eq!(ids.len(), all.len());
    for n in &all {
        assert!(!n.scripts.is_empty() && n.text.len() > 40, "{}", n.id);
        assert!(n.values.iter().all(|v| v.contains(".gd: ")), "{}", n.id);
    }
    // The note a curve of ours leans on.
    for part in READER.split("harm, \"").skip(1) {
        let id = part.split('"').next().unwrap().to_string();
        assert!(ids.contains(&id), "{id}");
    }
}

#[test]
fn exports_tables_that_spreadsheets_dont_run() {
    let t = tempfile::tempdir().unwrap();
    let r = reading(book());
    let file = t.path().join("a.csv");
    write_sheet(&r, "vehicles", &file).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert_eq!(
        text,
        "id,speed,horn\r\nCART,4,'=1+1\r\nSLED,7.5,\"a \"\"b\"\", c\"\r\n"
    );
    write_sheet(&r, "drop", &file).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert_eq!(text, "metres,pea,nut\r\n0,0,\r\n10,1,2\r\n20,4,8\r\n");
    assert!(write_sheet(&r, "nothing", &file).is_err());

    let dir = write_all(&r, &told(t.path(), &r), t.path()).unwrap();
    assert!(dir.join("vehicles.csv").exists() && dir.join("values.csv").exists());
    let about = fs::read_to_string(dir.join("read me.txt")).unwrap();
    assert!(about.contains("0.0.9") && about.contains("Mud 1.0"));
    assert_ne!(write_all(&r, &[], t.path()).unwrap(), dir);
}

#[test]
fn the_page_cant_be_broken_out_of() {
    let t = tempfile::tempdir().unwrap();
    let mut b = book();
    b["sheets"][0]["rows"][0][2] = "</script><script>alert(1)</script>".into();
    let file = t.path().join("a.html");
    write_page(&reading(b), &[], None, &file).unwrap();
    let page = fs::read_to_string(&file).unwrap();
    assert!(!page.contains("<script>alert"));
    assert_eq!(page.matches("</script>").count(), 2);
}

#[test]
fn answers_programs() {
    let t = tempfile::tempdir().unwrap();
    let store = t.path();
    keep(store, &reading(book())).unwrap();
    let ask = |tool: &str, with: Value| answer(None, store, tool, &with);
    let all = ask("list", json!({})).unwrap();
    assert_eq!(
        (&all["game"], &all["sheets"][0]["id"]),
        (&json!("0.0.9"), &json!("vehicles"))
    );
    let s = ask("sheet", json!({"id": "vehicles", "rows": ["sled"]})).unwrap();
    assert_eq!(s["rows"], json!([{"id": "SLED", "speed": 7.5}]));
    assert_eq!(s["other_columns"], json!(["horn"]));
    let c = ask(
        "curve",
        json!({"id": "drop", "at": [15, 99], "lines": ["pea"]}),
    )
    .unwrap();
    assert_eq!(c["lines"][0]["points"], json!([[15.0, 2.5], [99.0, null]]));
    let f = ask("find", json!({"text": "car wheels"})).unwrap();
    assert_eq!(f["found"][0]["value"], 4);
    assert_eq!(
        ask("notes", json!({})).unwrap()["notes"]
            .as_array()
            .unwrap()
            .len(),
        notes().len()
    );
    assert!(ask("sheet", json!({"id": "x"}))
        .unwrap_err()
        .contains("vehicles"));
    for (tool, with) in [
        ("else", json!({})),
        ("find", json!({})),
        ("list", json!({"when": "x"})),
        ("changes", json!({})),
    ] {
        assert!(ask(tool, with).is_err());
    }
    // Every tool that is offered is known.
    for tool in tools().as_array().unwrap() {
        let said = ask(
            tool["name"].as_str().unwrap(),
            json!({"id": "vehicles", "text": "a", "against": "last"}),
        );
        assert!(!said
            .err()
            .unwrap_or_default()
            .contains("There is no \"list"));
    }
}
