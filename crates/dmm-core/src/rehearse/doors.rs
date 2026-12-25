//! What Godot and DefiladeSE offer to scripts. Whatever leads out of the game is only noted.

use super::places::{self, Place, GAME, HOME, USER};
use super::read::{embedded, escaped, GAP};
use super::run::{weight, Stage};
use super::values::*;
use super::Name;
use crate::check::{self, Kind};
use crate::signin::FIELDS;
use std::rc::Rc;

/// Longest text shown for one thing a script asked for.
const MAX_SHOWN: usize = 70;

/// Where a text goes that players then see.
pub const SHOWN: [&str; 6] = [
    "text",
    "placeholder_text",
    "title",
    "dialog_text",
    "tooltip_text",
    "ok_button_text",
];
/// Functions that show a text.
const SHOW: [&str; 11] = [
    "set_text",
    "set_placeholder",
    "set_title",
    "add_text",
    "append_text",
    "parse_bbcode",
    "add_item",
    "add_button",
    "draw_string",
    "draw_multiline_string",
    "register_setting",
];

fn shown(text: &str) -> String {
    let text = text.replace(GAP, "…");
    crate::text::one_line(&text, MAX_SHOWN)
}

fn text_of(v: &Val) -> Option<&str> {
    match &v.v {
        V::Text(t) => Some(t),
        _ => None,
    }
}

fn bytes_of(v: &Val) -> Option<Vec<u8>> {
    let V::Array(a) = &v.v else { return None };
    let byte = |v: &Val| match v.v {
        V::Int(n) => Some(n as u8),
        _ => None,
    };
    a.borrow().iter().map(byte).collect()
}

fn bytes(b: &[u8]) -> Val {
    match b.len() > MAX_ITEMS {
        true => Val::unknown(0),
        false => Val::array(b.iter().map(|b| Val::int((*b).into())).collect()),
    }
}

/// A text that is known from start to end.
fn known(v: &Val) -> Option<&str> {
    text_of(v).filter(|t| !t.contains(GAP))
}

/// Not even a part of it is known.
fn is_blank(v: &Val) -> bool {
    match &v.v {
        V::Unknown => true,
        V::Text(t) => !t.is_empty() && t.chars().all(|c| c == GAP || c.is_whitespace()),
        _ => false,
    }
}

fn is_net(class: &str) -> bool {
    check::INTERNET.contains(&class)
}

impl Stage<'_> {
    fn new_text(&mut self, text: String, from: From) -> Val {
        if text.len() > MAX_TEXT || !self.room(text.len()) {
            return Val::unknown(from);
        }
        Val::text(&text).and_from(from)
    }

    /// How Godot writes a value as text.
    fn written_out(&self, v: &Val, out: &mut String, depth: usize) {
        if out.len() > MAX_TEXT || depth > 8 {
            return;
        }
        match &v.v {
            V::Text(t) => out.push_str(t),
            V::Int(n) => out.push_str(&n.to_string()),
            V::Float(n) if n.fract() == 0.0 && n.abs() < 1e15 => out.push_str(&format!("{n:.1}")),
            V::Float(n) => out.push_str(&n.to_string()),
            V::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            V::Null => out.push_str("<null>"),
            V::Array(a) => {
                out.push('[');
                for (i, v) in a.borrow().iter().enumerate() {
                    out.push_str(if i > 0 { ", " } else { "" });
                    self.written_out(v, out, depth + 1);
                }
                out.push(']');
            }
            V::Dict(d) => {
                out.push('{');
                for (i, (k, v)) in d.borrow().iter().enumerate() {
                    out.push_str(if i > 0 { ", \"" } else { " \"" });
                    self.written_out(k, out, depth + 1);
                    out.push_str("\": ");
                    self.written_out(v, out, depth + 1);
                }
                out.push_str(" }");
            }
            _ => out.push(GAP),
        }
    }

    fn as_text(&mut self, v: &Val) -> Val {
        if let V::Any(_) = v.v {
            let all: Vec<_> = v.each().iter().map(|v| self.as_text(v)).collect();
            return join(all);
        }
        if let V::Text(_) = v.v {
            return v.clone();
        }
        let mut out = String::new();
        self.written_out(v, &mut out, 0);
        self.new_text(out, v.all_from())
    }

    pub fn sum(&mut self, sign: &str, a: &Val, b: &Val) -> Val {
        if matches!(a.v, V::Any(_)) || matches!(b.v, V::Any(_)) {
            let (left, right) = (a.each(), b.each());
            let mut all = Vec::new();
            for a in &left {
                all.extend(right.iter().map(|b| self.sum(sign, a, b)));
            }
            return join(all);
        }
        let from = a.from | b.from;
        let unknown = Val::unknown(from);
        self.steps_for(64 * (weight(a) + weight(b)) as usize);
        let value = match (sign, &a.v, &b.v) {
            ("==", ..) => return a.same(b).map_or(unknown, Val::bool),
            ("!=", ..) => return a.same(b).map_or(unknown, |s| Val::bool(!s)),
            ("+", V::Text(_), _) | ("+", _, V::Text(_)) => {
                let (x, y) = (self.as_text(a), self.as_text(b));
                match (text_of(&x), text_of(&y)) {
                    (Some(x), Some(y)) if x.len() + y.len() <= MAX_TEXT => {
                        self.new_text(format!("{x}{y}"), from)
                    }
                    _ => unknown,
                }
            }
            ("+", V::Array(x), V::Array(y)) => {
                let size = x.borrow().len() + y.borrow().len();
                if size > MAX_ITEMS || !self.room(size * 32) {
                    return unknown;
                }
                let all = x
                    .borrow()
                    .iter()
                    .chain(y.borrow().iter())
                    .cloned()
                    .collect();
                Val::array(all)
            }
            ("%", V::Text(t), _) => {
                let values = match &b.v {
                    V::Array(items) => items.borrow().clone(),
                    _ => vec![b.clone()],
                };
                return self.fill_in(t, &values).and_from(from);
            }
            ("in" | "not in", ..) => {
                let found = self.is_in(a, b);
                return found.map_or(unknown, |f| Val::bool(f == (sign == "in")));
            }
            (_, V::Int(x), V::Int(y)) => whole(sign, *x, *y),
            (_, V::Int(x), V::Float(y)) => fraction(sign, *x as f64, *y),
            (_, V::Float(x), V::Int(y)) => fraction(sign, *x, *y as f64),
            (_, V::Float(x), V::Float(y)) => fraction(sign, *x, *y),
            ("<", V::Text(x), V::Text(y)) if known(a).is_some() && known(b).is_some() => {
                Val::bool(x < y)
            }
            (">", V::Text(x), V::Text(y)) if known(a).is_some() && known(b).is_some() => {
                Val::bool(x > y)
            }
            _ => Val::unknown(a.all_from() | b.all_from()),
        };
        value.and_from(from)
    }

    fn is_in(&mut self, a: &Val, b: &Val) -> Option<bool> {
        match (&a.v, &b.v) {
            (_, V::Array(items)) => {
                self.steps_for(items.borrow().len());
                one_of(items.borrow().iter().map(|i| i.same(a)))
            }
            (_, V::Dict(pairs)) => {
                self.steps_for(pairs.borrow().len());
                one_of(pairs.borrow().iter().map(|(k, _)| k.same(a)))
            }
            (V::Text(_), V::Text(_)) => Some(known(b)?.contains(known(a)?)),
            _ => None,
        }
    }

    fn steps_for(&mut self, size: usize) {
        self.room(size.min(4096 * 64));
    }

    /// `"%s and %d" % [a, b]`
    fn fill_in(&mut self, pattern: &str, values: &[Val]) -> Val {
        let mut out = String::new();
        let mut from = 0;
        let mut values = values.iter();
        let mut rest = pattern;
        while let Some(i) = rest.find('%') {
            out.push_str(&rest[..i]);
            rest = &rest[i + 1..];
            let end = rest.find(|c: char| !"0123456789.+-*v".contains(c));
            let Some(kind) = end.and_then(|e| rest[e..].chars().next()) else {
                break;
            };
            let options = &rest[..end.unwrap_or(0)];
            rest = &rest[options.len() + kind.len_utf8()..];
            if kind == '%' {
                out.push('%');
                continue;
            }
            if options.contains('*') {
                values.next();
            }
            let value = values.next().cloned().unwrap_or(Val::unknown(0));
            from |= value.all_from();
            let part = match (kind, &value.v) {
                ('c', V::Int(n)) => char::from_u32(*n as u32).map(String::from),
                ('x', V::Int(n)) => Some(format!("{n:x}")),
                ('X', V::Int(n)) => Some(format!("{n:X}")),
                ('d', V::Float(n)) => Some(format!("{}", *n as i64)),
                _ => None,
            };
            let mut part = part.unwrap_or_else(|| {
                let v = value.each().into_iter().next().unwrap_or(Val::unknown(0));
                let mut text = String::new();
                // It could be several, and one text can't hold that.
                match value.v {
                    V::Any(_) => text.push(GAP),
                    _ => self.written_out(&v, &mut text, 0),
                }
                text
            });
            let zero = options.starts_with('0');
            let width: usize = options
                .trim_start_matches(['0', '+', '-'])
                .parse()
                .unwrap_or(0);
            while part.len() < width.min(200) {
                part.insert(0, if zero { '0' } else { ' ' });
            }
            out.push_str(&part);
            if out.len() > MAX_TEXT {
                break;
            }
        }
        out.push_str(rest);
        self.new_text(out, from)
    }

    /// Godot's functions that need no object. `None` if it isn't one we know.
    pub fn global(&mut self, name: &str, args: &[Val]) -> Option<Val> {
        let from = args.iter().fold(0, |f, a| f | a.from);
        if args.iter().any(|a| matches!(a.v, V::Any(_))) && !matches!(name, "str" | "print") {
            let ways = ways(args);
            let mut all = Vec::new();
            for args in ways {
                all.push(self.global(name, &args)?);
            }
            return Some(join(all));
        }
        let first = args.first();
        let value = match name {
            "str" | "String" | "StringName" | "NodePath" => {
                let mut out = String::new();
                for a in args {
                    match a.v {
                        V::Any(_) if args.len() == 1 => return Some(self.as_text(a)),
                        V::Any(_) => out.push(GAP),
                        _ => self.written_out(a, &mut out, 0),
                    }
                }
                let from = args.iter().fold(0, |f, a| f | a.all_from());
                self.new_text(out, from)
            }
            "int" => match &first?.v {
                V::Int(n) => Val::int(*n),
                V::Float(n) => Val::int(*n as i64),
                V::Bool(b) => Val::int((*b).into()),
                V::Text(_) if known(first?).is_some() => Val::int(to_int(known(first?)?)),
                _ => Val::unknown(0),
            },
            "float" => match &first?.v {
                V::Int(n) => Val::new(V::Float(*n as f64)),
                V::Float(n) => Val::new(V::Float(*n)),
                _ => Val::unknown(0),
            },
            "len" => self.method(first?, "size", vec![]),
            "char" => match &first?.v {
                V::Int(n) => match char::from_u32(*n as u32) {
                    Some(c) => Val::text(&c.to_string()),
                    None => Val::unknown(0),
                },
                _ => Val::text(&GAP.to_string()),
            },
            "ord" => match known(first?).and_then(|t| t.chars().next()) {
                Some(c) => Val::int(c as i64),
                None => Val::unknown(0),
            },
            "absi" | "abs" => match &first?.v {
                V::Int(n) => Val::int(n.wrapping_abs()),
                _ => Val::unknown(0),
            },
            "posmod" | "wrapi" => match (name, args) {
                ("posmod", [Val { v: V::Int(a), .. }, Val { v: V::Int(b), .. }]) if *b != 0 => {
                    Val::int(a.wrapping_rem_euclid(*b))
                }
                _ => Val::unknown(0),
            },
            "mini" | "min" | "maxi" | "max" => {
                let numbers: Option<Vec<i64>> = args.iter().map(int).collect();
                match numbers {
                    Some(n) if name.starts_with("min") => Val::int(*n.iter().min()?),
                    Some(n) => Val::int(*n.iter().max()?),
                    None => Val::unknown(0),
                }
            }
            "range" => {
                let numbers: Option<Vec<i64>> = args.iter().map(int).collect();
                let (start, end, step) = match numbers.as_deref() {
                    Some([end]) => (0, *end, 1),
                    Some([start, end]) => (*start, *end, 1),
                    Some([start, end, step]) if *step != 0 => (*start, *end, *step),
                    _ => return Some(Val::unknown(from)),
                };
                let mut all = Vec::new();
                let mut n = start;
                while (if step > 0 { n < end } else { n > end }) && all.len() <= MAX_ITEMS {
                    all.push(Val::int(n));
                    n = n.saturating_add(step);
                }
                self.room(all.len() * 32);
                all.truncate(MAX_ITEMS);
                Val::array(all)
            }
            "load" | "preload" => self.load(first?),
            "str_to_var" => match known(first?) {
                Some(t) => self.read_value(t),
                None => Val::unknown(first?.from),
            },
            // It leads back to the object, see `get_instance_id`.
            "instance_from_id" => first?.clone(),
            "bytes_to_var_with_objects" => Val::unknown(first?.all_from()),
            "Callable" => match args {
                [object, name] if known(name).is_some() => {
                    let name = known(name)?.into();
                    Val::new(V::Method(Rc::new((object.clone(), name))))
                }
                [Val { v: V::Unknown, .. }] | [_, _] => {
                    self.reaches(&args[0], None);
                    Val::unknown(0)
                }
                _ => first?.clone(),
            },
            "Array" | "PackedByteArray" | "PackedStringArray" | "PackedInt32Array"
            | "PackedInt64Array" | "PackedFloat32Array" => match first.map(|v| &v.v) {
                None => Val::array(vec![]),
                Some(V::Array(a)) => Val::array(a.borrow().clone()),
                _ => Val::unknown(0),
            },
            "Dictionary" => first.cloned().unwrap_or_else(|| Val::dict(vec![])),
            "print" | "prints" | "printt" | "push_error" | "push_warning" | "printerr"
            | "is_instance_valid" | "typeof" => Val::unknown(0),
            _ => return None,
        };
        Some(value.and_from(from))
    }

    /// A function was asked for by a name we don't know. That matters where it could be one that
    /// leads out of the game.
    fn reaches(&mut self, object: &Val, name: Option<&Val>) {
        for o in object.each() {
            let class = match &o.v {
                V::Native(c) => c.clone(),
                V::Object(o) => o.native.clone(),
                _ => continue,
            };
            let partly = || name.and_then(text_of).map(shown).unwrap_or_default();
            if matches!(&*class, "OS" | "ClassDB" | "Engine") {
                self.ask(Kind::Hidden, partly());
            }
        }
    }

    /// What an object has under this name.
    pub fn member(&mut self, object: &Val, name: &str) -> Val {
        match &object.v {
            V::Any(_) => join(object.each().iter().map(|o| self.member(o, name))),
            V::Object(o) => {
                if let Some(v) = o.get(name) {
                    return v.and_from(object.from);
                }
                if let Some(def) = &o.def {
                    if let Some(v) = self.of_class(def, name) {
                        return v;
                    }
                    if super::run::find_func(def, name).is_some() {
                        return method_value(object, name);
                    }
                }
                native_member(object, &o.native, name)
            }
            V::Script(d) => match self.of_class(d, name) {
                Some(v) => v,
                None if name == "resource_path" => {
                    Val::text(&format!("{}/{}", self.own_dir(), d.file))
                }
                None => method_value(object, name),
            },
            V::Native(class) => match (&**class, name) {
                ("FileAccess", "READ") => Val::int(1),
                ("FileAccess", "WRITE") => Val::int(2),
                ("FileAccess", "READ_WRITE") => Val::int(3),
                ("FileAccess", "WRITE_READ") => Val::int(7),
                _ => native_member(object, class, name),
            },
            V::Dict(d) => {
                let d = d.borrow();
                let key = Val::text(name);
                let found = d.iter().find(|(k, _)| k.same(&key) == Some(true));
                match found {
                    Some((_, v)) => v.clone(),
                    None => {
                        drop(d);
                        method_value(object, name)
                    }
                }
            }
            V::Unknown | V::Null if name == "mod_dir" => Val::text(&self.own_dir()),
            V::Unknown if name == "mod_id" => Val::text(&self.id),
            V::Unknown | V::Null => Val::unknown(object.from),
            _ => method_value(object, name),
        }
    }

    /// Some doors open when a value is set.
    pub fn property_set(&mut self, object: &Rc<Object>, name: &str, value: &Val) {
        match (&*object.native, name) {
            ("HTTPRequest", "download_file") => self.touch(value, Way::Write, NET),
            (_, "source_code") if object.native.contains("Script") => {}
            // A click on it opens this like `OS.shell_open` does.
            ("LinkButton", "uri") => self.opens(value),
            (_, name) if SHOWN.contains(&name) => self.shows(value),
            _ => self.call_later(std::slice::from_ref(value), 0),
        }
    }

    pub fn awaited(&mut self, v: Val) -> Val {
        match &v.v {
            V::Method(m) => Val::unknown(m.0.from | came_from(&m.0)),
            _ => v,
        }
    }

    /// What Godot makes of a value written as text, which can be an object with a script.
    fn read_value(&mut self, text: &str) -> Val {
        let made = self.build_embedded(text);
        match made.is_empty() {
            true => self.expression(text, &[]),
            false => join(made),
        }
    }

    /// Reads a value that may hold objects, and so scripts, in a form nobody here can read.
    fn with_objects(&mut self, allowed: Option<&Val>) {
        if allowed.is_some_and(|a| a.truth() != Some(false)) {
            self.ask(Kind::Hidden, String::new());
        }
    }

    /// Code is started that came from where nobody can look before the mod is added.
    fn unseen_code(&mut self, from: From) {
        if from & NET != 0 {
            self.ask(Kind::Fetches, String::new());
        }
        if from & SEALED != 0 {
            self.ask(Kind::Hidden, String::new());
        }
    }

    /// Starts a script that was put together while running.
    fn run_code(&mut self, code: &Val) -> Val {
        let mut made = Vec::new();
        for code in code.each() {
            self.unseen_code(code.from);
            // Good mods do this too in ways that can't be followed, so it isn't asked about.
            if is_blank(&code) {
                continue;
            }
            if let Some(text) = text_of(&code) {
                // A scene or a resource, which only holds scripts.
                if !embedded(text).is_empty() {
                    made.extend(self.build_embedded(text));
                    continue;
                }
                if let Some(def) = self.build(text) {
                    made.push(Val::new(V::Script(def)));
                }
            }
        }
        made.push(Val::unknown(0));
        join(made)
    }

    /// `load`, and what DefiladeSE has for it.
    fn load(&mut self, path: &Val) -> Val {
        let mut all = Vec::new();
        for path in path.each() {
            let Some(p) = text_of(&path).map(str::to_string) else {
                all.push(Val::unknown(0));
                continue;
            };
            if let Some(def) = self.own_script(&p) {
                all.push(Val::new(V::Script(def)));
                continue;
            }
            let written = places::whole(&p).and_then(|p| self.written.get(&p).cloned());
            if let Some(code) = written {
                let is_script = matches!(places::extension(&p).as_str(), "gd" | "tscn" | "tres");
                let runs = ["pck", "zip", "gdc", "scn", "res"].contains(&&*places::extension(&p));
                if is_script {
                    all.push(self.run_code(&code));
                } else if runs && code.all_from() & NET != 0 {
                    self.ask(Kind::Fetches, String::new());
                }
                continue;
            }
            if let Place::Outside(place) = places::place(&p, &self.id) {
                self.ask(Kind::Outside, format!("reads {}", shown(&place)));
            }
            all.push(Val::unknown(0));
        }
        join(all)
    }

    /// Something is done with a file or folder. `from` is where its new content comes from.
    fn touch(&mut self, path: &Val, way: Way, from: From) {
        for path in path.each() {
            let Some(p) = text_of(&path).map(str::to_string) else {
                continue;
            };
            if way == Way::Write {
                if let Some(whole) = places::whole(&p) {
                    let before = self.written.get(&whole).cloned();
                    let new = Val::unknown(from);
                    let joined = before.map_or(new.clone(), |b| join([b, new]));
                    if from != 0 {
                        self.written.insert(whole, joined);
                    }
                }
            }
            let program = check::is_program(&places::extension(&p), &[]);
            if way == Way::Write && program {
                self.ask(
                    Kind::Drops,
                    shown(p.rsplit(['/', '\\']).next().unwrap_or(&p)),
                );
            }
            let place = places::place(&p, &self.id);
            match (place, way) {
                (Place::Outside(place), _) => {
                    self.ask(Kind::Outside, format!("{} {}", way.word(), shown(&place)));
                }
                (Place::Mod(name), Way::Write | Way::Delete) => {
                    let name = if name.contains(GAP) {
                        String::new()
                    } else {
                        shown(&name)
                    };
                    self.ask(Kind::Mods, name);
                }
                (Place::Game(p), Way::Write) if p.eq_ignore_ascii_case("override.cfg") => {
                    self.ask(Kind::Startup, String::new());
                }
                (Place::Game(p) | Place::User(p), Way::Delete) => {
                    self.ask(Kind::Deletes, shown(&p));
                }
                _ => {}
            }
        }
    }

    fn has_pack(&self) -> bool {
        let packs = ["pck", "zip", "pcz"];
        let mut names = self.files.keys();
        names.any(|n| packs.contains(&&*places::extension(n)))
    }

    /// What a file holds, as text or bytes.
    fn content(&mut self, path: &Val) -> Val {
        self.touch(path, Way::Read, 0);
        let mut all = Vec::new();
        for path in path.each() {
            let Some(p) = text_of(&path).map(str::to_string) else {
                all.push(Val::unknown(path.from));
                continue;
            };
            let whole = places::whole(&p).unwrap_or_default();
            if let Some(v) = self.written.get(&whole) {
                all.push(v.clone());
            }
            all.push(match places::place(&p, &self.id) {
                Place::Own(own) => {
                    let files = self.files;
                    self.steps_for(files.len() * 8);
                    let file = files.iter().find(|(n, _)| n.eq_ignore_ascii_case(&own));
                    match file.and_then(|(_, text)| text.as_deref()) {
                        Some(t) if t.len() <= MAX_TEXT && self.room(t.len()) => Val::text(t),
                        _ if file.is_some() => Val::unknown(SEALED),
                        _ => Val::unknown(0),
                    }
                }
                Place::Outside(_) => Val::unknown(FILES),
                // The files of a pack turn up among those of the game.
                Place::Harmless | Place::Game(_) if self.has_pack() => Val::unknown(SEALED),
                _ => Val::unknown(0),
            });
        }
        join(all)
    }

    /// A program is started, or a file opened with the program that belongs to it.
    fn starts(&mut self, args: &[Val]) {
        for program in args.first().map(Val::each).unwrap_or_default() {
            let mut line = String::new();
            self.written_out(&program, &mut line, 0);
            if let Some(V::Array(list)) = args.get(1).map(|a| &a.v) {
                for part in list.borrow().iter().take(20) {
                    line.push(' ');
                    self.written_out(part, &mut line, 0);
                }
            }
            let blank = line.chars().all(|c| c == GAP || c == ' ');
            self.ask(
                Kind::Programs,
                if blank { String::new() } else { shown(&line) },
            );
        }
    }

    /// Opens a web page, or anything else that this computer has a program for.
    fn opens(&mut self, what: &Val) {
        const WEB: [&str; 3] = ["http://", "https://", "steam://"];
        for what in what.each() {
            match text_of(&what) {
                Some(t) if WEB.iter().any(|s| t.starts_with(s)) => {
                    let host = places::host(t).map(|h| shown(&h)).unwrap_or_default();
                    self.ask(Kind::Links, host);
                    self.sends(std::slice::from_ref(&what), Some(what.clone()));
                }
                _ => self.starts(std::slice::from_ref(&what)),
            }
        }
    }

    fn connects(&mut self, address: Option<&Val>) {
        for a in address.map(Val::each).unwrap_or_default() {
            let host = text_of(&a).and_then(places::host);
            self.ask(Kind::Internet, host.map(|h| shown(&h)).unwrap_or_default());
        }
    }

    /// Something from this computer goes to the internet.
    fn sends(&mut self, args: &[Val], host: Option<Val>) {
        let from = args.iter().fold(0, |f, a| f | a.all_from());
        let what: Vec<_> = [
            (FILES, "files from outside the game"),
            (CLIPBOARD, "what you copied"),
            (SCREEN, "pictures of your screen"),
            (PERSON, "names from your computer"),
        ]
        .into_iter()
        .filter(|(bit, _)| from & bit != 0)
        .map(|(_, name)| name)
        .collect();
        if what.is_empty() {
            return;
        }
        let host = host.as_ref().and_then(text_of).and_then(places::host);
        let to = host
            .map(|h| format!(" to {}", shown(&h)))
            .unwrap_or_default();
        self.ask(Kind::Sends, what.join(" and ") + &to);
    }

    /// A function that isn't the mod's own.
    pub fn natively(&mut self, object: &Val, name: &str, args: Vec<Val>) -> Val {
        // One call for each way it could be, if there are few.
        let several = |v: &Val| matches!(v.v, V::Any(_));
        let whole = matches!(
            name,
            "append" | "push_back" | "append_array" | "connect" | "store_string" | "bind"
        );
        if args.iter().any(several) && !whole && !matches!(object.v, V::Unknown) {
            let ways = ways(&args);
            return join(ways.into_iter().map(|a| self.natively(object, name, a)));
        }
        if let Some(v) = self.any_object(object, name, &args) {
            return v;
        }
        let on_screen = matches!(object.v, V::Object(_) | V::Unknown);
        if on_screen && SHOW.contains(&name) {
            for arg in &args {
                self.shows(arg);
                // A setting is described by a dictionary.
                let V::Dict(d) = &arg.v else { continue };
                let inside: Vec<_> = d.borrow().iter().take(50).map(|p| p.1.clone()).collect();
                inside.iter().for_each(|v| self.shows(v));
            }
        } else if on_screen && name == "set_secret" {
            self.hides(object, args.first().unwrap_or(&Val::null()));
        }
        let from = object.from;
        match &object.v {
            V::Text(t) => {
                let t = t.clone();
                self.text_method(&t, from, name, &args)
            }
            V::Array(a) => {
                let a = a.clone();
                self.array_method(object, &a, name, &args)
            }
            V::Dict(d) => {
                let d = d.clone();
                self.dict_method(object, &d, name, &args)
            }
            V::Native(class) => {
                let class = class.clone();
                self.class_method(object, &class, None, name, &args)
            }
            V::Object(o) => {
                let o = o.clone();
                self.class_method(object, &o.native, Some(&o), name, &args)
            }
            V::Unknown | V::Null => self.on_unknown(object, name, &args),
            _ => Val::unknown(from),
        }
    }

    /// What every object can do, and callables too.
    fn any_object(&mut self, object: &Val, name: &str, args: &[Val]) -> Option<Val> {
        let callable = object.is_callable();
        let object_like = matches!(
            object.v,
            V::Native(_) | V::Object(_) | V::Script(_) | V::Unknown
        );
        let rest = || args.iter().skip(1).cloned().collect::<Vec<_>>();
        Some(match name {
            "get_object" | "get_object_id" if callable => match &object.v {
                V::Method(m) => m.0.clone(),
                V::Lambda(l) => match &l.this {
                    Some(this) => Val::new(V::Object(this.clone())),
                    None => Val::unknown(0),
                },
                V::Bound(b) => self.method(&b.0, name, vec![]),
                _ => Val::unknown(0),
            },
            // The number stands for the object, which `instance_from_id` finds again.
            "get_instance_id" if object_like => object.clone(),
            "call" | "call_deferred" | "rpc" if callable => self.call_value(object, args.to_vec()),
            "callv" if callable => match args.first().map(|a| &a.v) {
                Some(V::Array(a)) => {
                    let args = a.borrow().clone();
                    self.call_value(object, args)
                }
                _ => self.call_value(object, vec![Val::unknown(0); 4]),
            },
            "bind" | "unbind" | "bindv" if callable => {
                let more = match (name, args.first().map(|a| &a.v)) {
                    ("bind", _) => args.to_vec(),
                    ("bindv", Some(V::Array(a))) => a.borrow().clone(),
                    _ => vec![],
                };
                Val::new(V::Bound(Rc::new((object.clone(), more))))
            }
            // A signal, such as that of an answer from the internet.
            "connect" => {
                let from = came_from(object);
                self.call_later(args, from | object.from);
                Val::unknown(0)
            }
            "call" | "call_deferred" | "call_thread_safe" | "callv" if object_like => {
                let method = args.first()?;
                let args = match (name, args.get(1).map(|a| &a.v)) {
                    ("callv", Some(V::Array(a))) => a.borrow().clone(),
                    ("callv", _) => vec![Val::unknown(0); 4],
                    _ => rest(),
                };
                let Some(m) = known(method).map(str::to_string) else {
                    self.reaches(object, Some(method));
                    self.call_later(&args, 0);
                    return Some(Val::unknown(0));
                };
                self.method(object, &m, args)
            }
            "get" | "get_indexed" if object_like && args.len() == 1 => match known(&args[0]) {
                Some(n) => self.member(object, n),
                None => {
                    self.reaches(object, args.first());
                    Val::unknown(object.from)
                }
            },
            "set" | "set_deferred" | "set_indexed" if object_like && args.len() == 2 => {
                if let Some(n) = known(&args[0]) {
                    self.member_set(object, n, args[1].clone());
                }
                Val::null()
            }
            "get_script" => match &object.v {
                V::Object(o) => match &o.def {
                    Some(d) => Val::new(V::Script(d.clone())),
                    None => Val::unknown(0),
                },
                _ => Val::unknown(0),
            },
            "has_method" => match &object.v {
                V::Object(o) if o.def.is_some() => {
                    let has = known(args.first()?).is_some_and(|n| {
                        o.def
                            .as_ref()
                            .is_some_and(|d| super::run::find_func(d, n).is_some())
                    });
                    if has {
                        Val::bool(true)
                    } else {
                        Val::unknown(0)
                    }
                }
                _ => Val::unknown(0),
            },
            _ => return None,
        })
    }

    /// Mostly DefiladeSE, which hands mods an object of its own, and the game.
    fn on_unknown(&mut self, object: &Val, name: &str, args: &[Val]) -> Val {
        let path = |s: &Self| {
            let resolved = args.first().map(Val::each).unwrap_or_default().into_iter();
            join(resolved.map(|a| match text_of(&a) {
                Some(t) => Val::text(&s.resolve(t)).and_from(a.from),
                None => a,
            }))
        };
        // Somebody got hold of one of Godot's own objects in a way that can't be followed. What
        // they are asked for gives them away.
        let text = |i: usize| args.get(i).is_some_and(|a| matches!(a.v, V::Text(_)));
        let list = args.get(1).is_some_and(|a| matches!(a.v, V::Array(_)));
        match name {
            "execute" | "create_process" | "execute_with_pipe" | "open_with_program"
                if text(0) && list =>
            {
                self.starts(args);
            }
            "shell_open" if text(0) => self.opens(&args[0]),
            "get_singleton" if text(0) => {
                return Val::new(V::Native(text_of(&args[0]).unwrap_or_default().into()));
            }
            "instantiate" if known(args.first().unwrap_or(&Val::null())).is_some() => {
                return self.native(known(&args[0]).unwrap_or_default());
            }
            "get_var" => self.with_objects(args.first()),
            _ => {}
        }
        match name {
            "resolve_path" => path(self),
            "load_script" | "compile_script_file" | "mount_pack" => {
                let p = path(self);
                self.load(&p)
            }
            "load_json" => {
                let p = path(self);
                let text = self.content(&p);
                join(text.each().iter().map(|t| self.parse_json(t)))
            }
            "save_json" => {
                let p = path(self);
                let text = args.get(1).map_or(Val::null(), |v| self.as_text(v));
                self.touch(&p, Way::Write, text.from);
                Val::unknown(0)
            }
            "load_texture" | "load_audio" | "load_gltf" => {
                let p = path(self);
                self.touch(&p, Way::Read, 0);
                Val::unknown(0)
            }
            "set_script" => {
                self.call_later(args, 0);
                Val::null()
            }
            _ => {
                self.hand_on(name, args);
                self.call_later(args, object.from);
                let from = args.iter().fold(object.from, |f, a| f | a.all_from());
                Val::unknown(from)
            }
        }
    }

    fn parse_json(&mut self, text: &Val) -> Val {
        fn made(v: serde_json::Value, from: From) -> Val {
            use serde_json::Value as J;
            let v = match v {
                J::Null => Val::null(),
                J::Bool(b) => Val::bool(b),
                J::Number(n) => match n.as_f64() {
                    Some(f) => Val::new(V::Float(f)),
                    None => Val::unknown(0),
                },
                J::String(s) => Val::text(&s),
                J::Array(a) => Val::array(a.into_iter().map(|v| made(v, from)).collect()),
                J::Object(o) => {
                    let pair = |(k, v): (String, J)| (Val::text(&k), made(v, from));
                    Val::dict(o.into_iter().map(pair).collect())
                }
            };
            v.and_from(from)
        }
        let Some(t) = known(text) else {
            return Val::unknown(text.from);
        };
        if !self.room(t.len() * 16) {
            return Val::unknown(text.from);
        }
        match serde_json::from_str(t.trim_start_matches('\u{feff}')) {
            Ok(v) => made(v, text.from),
            Err(_) => Val::unknown(text.from),
        }
    }

    fn native(&mut self, class: &str) -> Val {
        if is_net(class) {
            self.ask(Kind::Internet, String::new());
        }
        if check::NATIVE.contains(&class) {
            self.ask(Kind::Native, String::new());
        }
        if FIELDS.contains(&class) {
            self.field();
        }
        Val::new(V::Object(self.object(None, class.into())))
    }

    /// A function of one of Godot's classes.
    fn class_method(
        &mut self,
        this: &Val,
        class: &str,
        object: Option<&Rc<Object>>,
        name: &str,
        args: &[Val],
    ) -> Val {
        let unknown = Val::unknown(0);
        let first = args.first().cloned().unwrap_or(Val::unknown(0));
        let env_folder = |rest: &str| Val::text(&format!("{HOME}{rest}")).and_from(0);
        match (class, name) {
            (_, "new") if object.is_none() => return self.native(class),
            ("OS", "execute" | "create_process" | "execute_with_pipe") => {
                self.starts(args);
                // What it prints ends up in the third.
                if let Some(V::Array(out)) = args.get(2).map(|a| &a.v) {
                    out.borrow_mut().push(Val::unknown(FILES));
                }
            }
            ("OS", "open_with_program") => self.starts(args),
            ("OS", "create_instance" | "set_restart_on_exit" | "kill") => {
                self.ask(Kind::Programs, String::new());
            }
            ("OS", "shell_show_in_file_manager") => self.ask(Kind::Programs, String::new()),
            ("OS", "shell_open") => self.opens(&first),
            ("JSON", "to_native") => self.with_objects(args.get(1)),
            ("Marshalls", "base64_to_variant") => self.with_objects(args.get(1)),
            (_, "get_var") => {
                self.with_objects(args.first());
                if is_net(class) {
                    return Val::unknown(NET);
                }
            }
            ("OS", "get_environment") => {
                let Some(n) = known(&first) else {
                    return Val::unknown(PERSON);
                };
                return match n.to_ascii_uppercase().as_str() {
                    "APPDATA" => env_folder("/AppData/Roaming"),
                    "LOCALAPPDATA" => env_folder("/AppData/Local"),
                    "USERPROFILE" | "HOME" => env_folder(""),
                    "TEMP" | "TMP" => env_folder("/AppData/Local/Temp"),
                    "XDG_CONFIG_HOME" => env_folder("/.config"),
                    "PROGRAMFILES" => Val::text("C:/Program Files"),
                    "PROGRAMDATA" => Val::text("C:/ProgramData"),
                    "WINDIR" | "SYSTEMROOT" => Val::text("C:/Windows"),
                    _ => Val::unknown(PERSON),
                };
            }
            ("OS", "get_data_dir" | "get_config_dir") => return env_folder("/AppData/Roaming"),
            ("OS", "get_cache_dir") => return env_folder("/AppData/Local"),
            ("OS", "get_temp_dir") => return env_folder("/AppData/Local/Temp"),
            ("OS", "get_system_dir") => return env_folder("/Documents"),
            ("OS", "get_user_data_dir") => return Val::text(USER),
            ("OS", "get_executable_path") => return Val::text(&format!("{GAME}/Defilade.exe")),
            ("OS", "move_to_trash") => self.touch(&first, Way::Delete, 0),
            ("OS" | "DisplayServer", "clipboard_get") => return Val::unknown(CLIPBOARD),
            (
                "DisplayServer",
                "screen_get_image" | "screen_get_image_rect" | "screen_get_pixel",
            ) => {
                return Val::unknown(SCREEN);
            }
            ("Engine", "get_singleton") => match known(&first) {
                Some(n) => return Val::new(V::Native(n.into())),
                None => self.ask(Kind::Hidden, String::new()),
            },
            ("ClassDB", "instantiate") => match known(&first) {
                Some(n) => return self.native(n),
                None => self.ask(Kind::Hidden, String::new()),
            },
            ("ClassDB", "class_call_static") => {
                let (class, method) = (known(&first), args.get(1).and_then(known));
                let (Some(class), Some(method)) = (class, method) else {
                    self.ask(Kind::Hidden, String::new());
                    return unknown;
                };
                let class = Val::new(V::Native(class.into()));
                return self.method(&class, method, args[2..].to_vec());
            }
            (
                "IP",
                "resolve_hostname" | "resolve_hostname_queue_item" | "resolve_hostname_addresses",
            ) => {
                self.connects(Some(&first));
                self.sends(args, None);
            }
            (_, "parse") if class == "Expression" => {
                if let Some(o) = object {
                    self.set_field(o, "~code", first);
                    let names = args.get(1).cloned().unwrap_or(Val::null());
                    self.set_field(o, "~names", names);
                }
            }
            (_, "execute") if class == "Expression" => {
                let code = object.and_then(|o| o.get("~code")).unwrap_or(unknown);
                self.unseen_code(code.from);
                let names = object.and_then(|o| o.get("~names"));
                let mut inputs: Vec<(Name, Val)> = Vec::new();
                if let Some(V::Array(names)) = names.map(|n| n.v) {
                    for (i, name) in names.borrow().iter().take(50).enumerate() {
                        let value = self.index(&first, &Val::int(i as i64));
                        inputs.extend(known(name).map(|n| (n.into(), value)));
                    }
                }
                let all = code.each();
                return join(all.iter().map(|c| match known(c) {
                    Some(t) => self.expression(t, &inputs),
                    None => Val::unknown(0),
                }));
            }
            ("GDScript", "reload") => {
                if let Some(code) = object.and_then(|o| o.get("source_code")) {
                    let made = self.run_code(&code);
                    if let Some(o) = object {
                        self.set_field(o, "~made", made);
                    }
                }
            }
            ("ConfigFile", "parse") => {
                let mut made = Vec::new();
                for text in first.each() {
                    if let Some(t) = known(&text) {
                        made.extend(self.build_embedded(t));
                    }
                }
                self.keep_made(object, made);
            }
            ("ConfigFile", "load") => {
                let text = self.content(&first);
                let mut made = Vec::new();
                for text in text.each() {
                    if let Some(t) = known(&text) {
                        made.extend(self.build_embedded(t));
                    }
                }
                self.keep_made(object, made);
                return Val::unknown(text.all_from());
            }
            ("ConfigFile", "get_value") => {
                if let Some(made) = object.and_then(|o| o.get("~made")) {
                    return made;
                }
            }
            ("GDScript", "new") => {
                let made = object.and_then(|o| o.get("~made")).unwrap_or(unknown);
                return self.method(&made, "new", args.to_vec());
            }
            ("ResourceLoader", "load" | "load_threaded_request") => return self.load(&first),
            ("ResourceLoader" | "FileAccess", "exists" | "file_exists") => return unknown,
            ("ProjectSettings", "load_resource_pack") => return self.load(&first),
            ("ProjectSettings", "save_custom") => self.touch(&first, Way::Write, 0),
            ("ProjectSettings", "globalize_path") => {
                let Some(p) = text_of(&first) else {
                    return first;
                };
                return match p.strip_prefix("res://") {
                    Some(rest) => Val::text(&format!("{GAME}/{rest}")),
                    None => Val::text(&places::whole(p).unwrap_or_else(|| p.into()))
                        .and_from(first.from),
                };
            }
            ("ResourceSaver", "save") => {
                let path = args.get(1).cloned().unwrap_or(unknown.clone());
                self.touch(&path, Way::Write, first.all_from());
            }
            ("JSON", "parse_string") => return self.parse_json(&first),
            ("JSON", "parse") => {
                if let Some(o) = object {
                    let data = self.parse_json(&first);
                    self.set_field(o, "data", data);
                }
                return unknown;
            }
            ("JSON", "get_data") => {
                return object.and_then(|o| o.get("data")).unwrap_or(unknown);
            }
            ("JSON", "stringify") => return self.as_text(&first),
            ("Marshalls", "base64_to_utf8" | "base64_to_raw") => {
                let Some(raw) = known(&first).and_then(from_base64) else {
                    return Val::unknown(first.from);
                };
                self.room(raw.len());
                return match name {
                    "base64_to_raw" => bytes(&raw),
                    _ => Val::text(&String::from_utf8_lossy(&raw)),
                }
                .and_from(first.from);
            }
            ("Callable", "create") => return self.global("Callable", args).unwrap_or(unknown),
            ("String", _) if object.is_none() => {
                if let Some(v) = self.global(name, args) {
                    return v;
                }
            }
            ("FileAccess", _) => return self.file_method(object, name, args),
            ("DirAccess", _) => return self.folder_method(object, name, args),
            (
                "ConfigFile"
                | "Image"
                | "ImageTexture"
                | "AudioStreamWAV"
                | "GLTFDocument"
                | "FontFile"
                | "ZIPReader"
                | "ZIPPacker"
                | "PCKPacker"
                | "AudioStreamOggVorbis"
                | "AudioStreamMP3"
                | "X509Certificate"
                | "CryptoKey"
                | "PackedData",
                _,
            ) => {
                // Given as a value, not as a file.
                let file = !name.ends_with("_buffer") && !name.ends_with("_string");
                let writes = name.starts_with("save")
                    || (class.ends_with("Packer") && name.contains("start"))
                    || (class == "ZIPPacker" && name == "open")
                    || name == "write_to_filesystem";
                let from = object.map_or(0, |o| o.get("~from").map_or(0, |v| v.from));
                if writes && file {
                    for p in args {
                        self.touch(p, Way::Write, from | this.from);
                    }
                } else if file
                    && ["load", "open", "append_from"]
                        .iter()
                        .any(|s| name.starts_with(s))
                {
                    let read = self.content(&first);
                    if let Some(o) = object {
                        self.set_field(o, "~from", Val::unknown(read.all_from()));
                    }
                    return Val::unknown(read.all_from());
                } else if name.starts_with("set") || name.starts_with("write") {
                    let given = args.iter().fold(from, |f, a| f | a.all_from());
                    if let (Some(o), true) = (object, given != 0) {
                        self.set_field(o, "~from", Val::unknown(given));
                    }
                }
                return Val::unknown(from | this.from);
            }
            _ if is_net(class) => return self.net_method(object, name, args),
            _ => {}
        }
        self.call_later(args, 0);
        // Pictures of the screen and the like stay what they are.
        let from = args.iter().fold(this.from, |f, a| f | a.all_from());
        Val::unknown(from)
    }

    /// Remembers the scripts that came with a settings file.
    fn keep_made(&mut self, object: Option<&Rc<Object>>, made: Vec<Val>) {
        if let (Some(o), false) = (object, made.is_empty()) {
            self.set_field(o, "~made", join(made));
        }
    }

    fn file_method(&mut self, object: Option<&Rc<Object>>, name: &str, args: &[Val]) -> Val {
        let path = args.first().cloned().unwrap_or(Val::unknown(0));
        let held = object
            .and_then(|o| o.get("~path"))
            .unwrap_or(Val::unknown(0));
        match name {
            _ if name.starts_with("open") => {
                let mode = args.get(1).and_then(int);
                if mode != Some(1) {
                    self.touch(&path, Way::Write, 0);
                }
                if mode != Some(2) {
                    self.touch(&path, Way::Read, 0);
                }
                let file = self.object(None, "FileAccess".into());
                self.set_field(&file, "~path", path);
                return Val::new(V::Object(file));
            }
            "get_file_as_string" => return self.content(&path),
            "get_file_as_bytes" => {
                let text = self.content(&path);
                return self.method(&text, "to_utf8_buffer", vec![]);
            }
            "get_as_text" => return self.content(&held),
            "get_buffer" => {
                let text = self.content(&held);
                return self.method(&text, "to_utf8_buffer", vec![]);
            }
            "get_path" | "get_path_absolute" => return held,
            _ if name.starts_with("store") => {
                let from = args.iter().fold(0, |f, a| f | a.all_from());
                self.touch(&held, Way::Write, from);
                if let (Some(p), true) = (text_of(&held), name == "store_string") {
                    if let Some(whole) = places::whole(p) {
                        let content = args.first().map_or(Val::null(), |a| self.as_text(a));
                        self.written.insert(whole, content);
                    }
                }
            }
            "get_var" => {
                self.with_objects(args.first());
                let from = self.content(&held).all_from();
                return Val::unknown(from);
            }
            _ if name.starts_with("get_") && object.is_some() => {
                let from = self.content(&held).all_from();
                return Val::unknown(from);
            }
            _ => {}
        }
        Val::unknown(0)
    }

    fn folder_method(&mut self, object: Option<&Rc<Object>>, name: &str, args: &[Val]) -> Val {
        let held = object.and_then(|o| o.get("~path"));
        // In an open folder, paths start there.
        let path = |s: &mut Self, i: usize| {
            let path = args.get(i).cloned().unwrap_or(Val::unknown(0));
            match &held {
                Some(dir)
                    if !text_of(&path).is_some_and(|p| p.contains(':') || p.starts_with('/')) =>
                {
                    s.method(dir, "path_join", vec![path])
                }
                _ => path,
            }
        };
        match name {
            "open" => {
                let dir = args.first().cloned().unwrap_or(Val::unknown(0));
                self.touch(&dir, Way::Read, 0);
                let folder = self.object(None, "DirAccess".into());
                self.set_field(&folder, "~path", dir);
                return Val::new(V::Object(folder));
            }
            "get_files_at" | "get_directories_at" => {
                let dir = args.first().cloned().unwrap_or(Val::unknown(0));
                self.touch(&dir, Way::Read, 0);
                return self.names_in(Some(&dir));
            }
            "get_files" | "get_directories" => return self.names_in(held.as_ref()),
            "get_next" => {
                let names = self.names_in(held.as_ref());
                let all = match &names.v {
                    V::Array(a) => a.borrow().clone(),
                    _ => vec![names],
                };
                return join(all.into_iter().chain([Val::text("")]));
            }
            "get_current_dir" => return held.unwrap_or(Val::unknown(0)),
            "change_dir" => {
                let to = path(self, 0);
                if let Some(o) = object {
                    self.touch(&to, Way::Read, 0);
                    self.set_field(o, "~path", to);
                }
            }
            "remove" | "remove_absolute" => {
                let p = path(self, 0);
                self.touch(&p, Way::Delete, 0);
            }
            "rename" | "rename_absolute" | "copy" | "copy_absolute" | "create_link" => {
                let (from, to) = (path(self, 0), path(self, 1));
                let content = self.content(&from).all_from();
                if name.starts_with("rename") {
                    self.touch(&from, Way::Delete, 0);
                }
                self.touch(&to, Way::Write, content);
            }
            _ if name.starts_with("make_dir") => {
                let p = path(self, 0);
                self.touch(&p, Way::Write, 0);
            }
            _ => {}
        }
        Val::unknown(0)
    }

    /// The names of what is in a folder, which are only known for the mod's own.
    fn names_in(&mut self, dir: Option<&Val>) -> Val {
        let own = dir
            .and_then(text_of)
            .map(|d| places::place(&format!("{d}/x"), &self.id));
        let Some(Place::Own(inside)) = own else {
            let away = matches!(own, Some(Place::Outside(_)));
            return Val::unknown(if away { FILES } else { 0 });
        };
        let inside = inside.strip_suffix('x').unwrap_or_default().to_lowercase();
        let mut names: Vec<&str> = Vec::new();
        self.steps_for(self.files.len() * 16);
        for path in self.files.keys() {
            let Some(rest) = path.get(inside.len()..) else {
                continue;
            };
            if !path.to_lowercase().starts_with(&inside) {
                continue;
            }
            let name = rest.split('/').next().unwrap_or_default();
            if names.last() != Some(&name) {
                names.push(name);
            }
        }
        Val::array(names.into_iter().map(Val::text).collect())
    }

    fn net_method(&mut self, object: Option<&Rc<Object>>, name: &str, args: &[Val]) -> Val {
        let held = object.and_then(|o| o.get("~host"));
        match name {
            "request" if held.is_none() => {
                self.connects(args.first());
                self.sends(args, args.first().cloned());
            }
            "request_raw" if held.is_none() => {
                self.connects(args.first());
                self.sends(args, args.first().cloned());
            }
            _ if name.starts_with("connect_to")
                || name == "create_client"
                || name == "set_dest_address" =>
            {
                self.connects(args.first());
                self.sends(args, args.first().cloned());
                if let (Some(o), Some(host)) = (object, args.first()) {
                    self.set_field(o, "~host", host.clone());
                }
            }
            "set_download_file" => {
                if let Some(p) = args.first() {
                    self.touch(p, Way::Write, NET);
                }
            }
            "get_var" => {
                self.with_objects(args.first());
                return Val::unknown(NET);
            }
            _ if name.starts_with("get_") || name.starts_with("read_") => return Val::unknown(NET),
            _ => {
                self.sends(args, held);
                self.call_later(args, NET);
                return Val::unknown(NET);
            }
        }
        Val::unknown(0)
    }

    fn text_method(&mut self, t: &str, from: From, name: &str, args: &[Val]) -> Val {
        self.steps_for(t.len());
        let from = args.iter().fold(from, |f, a| f | a.from);
        let gaps = t.contains(GAP);
        let arg = |i: usize| {
            args.get(i)
                .and_then(text_of)
                .unwrap_or_default()
                .to_string()
        };
        let number = |i: usize| args.get(i).and_then(int);
        let missing = args.iter().any(|a| matches!(a.v, V::Unknown));
        let text = |s: &mut Self, t: String| s.new_text(t, from);
        // These work with gaps too.
        match name {
            "path_join" => {
                let more = match args.first() {
                    Some(a) => self.as_text(a),
                    None => return Val::unknown(from),
                };
                let more = text_of(&more).unwrap_or("\u{E000}").to_string();
                let joined = match t.is_empty() || t.ends_with('/') || more.starts_with('/') {
                    true => format!("{t}{more}"),
                    false => format!("{t}/{more}"),
                };
                return text(self, joined);
            }
            "get_base_dir" => return text(self, places::base_dir(t).into()),
            "get_file" => {
                return text(
                    self,
                    t.rsplit(['/', '\\']).next().unwrap_or_default().into(),
                )
            }
            "get_extension" => {
                let file = t.rsplit('/').next().unwrap_or_default();
                return text(self, file.rsplit_once('.').map_or("", |e| e.1).into());
            }
            "get_basename" => {
                let end = t
                    .rfind('.')
                    .filter(|i| !t[*i..].contains('/'))
                    .unwrap_or(t.len());
                return text(self, t[..end].into());
            }
            "simplify_path" => return text(self, places::whole(t).unwrap_or_else(|| t.into())),
            "to_lower" => return text(self, t.to_lowercase()),
            "to_upper" => return text(self, t.to_uppercase()),
            "strip_edges" => return text(self, t.trim().into()),
            "strip_escapes" => return text(self, t.replace(|c| c < ' ', "")),
            "replace" | "replacen" if !missing => {
                let (what, with) = (arg(0), arg(1));
                if what.is_empty() {
                    return text(self, t.into());
                }
                let times = t.matches(&what).count();
                if t.len() + times.saturating_mul(with.len()) > MAX_TEXT {
                    return Val::unknown(from);
                }
                return text(self, t.replace(&what, &with));
            }
            "trim_prefix" => return text(self, t.strip_prefix(&arg(0)).unwrap_or(t).into()),
            "trim_suffix" => return text(self, t.strip_suffix(&arg(0)).unwrap_or(t).into()),
            "split" | "rsplit" if !missing => {
                let by = arg(0);
                let skip = args.get(1).is_some_and(|a| a.truth() == Some(false));
                if !self.room(t.len() * 16) {
                    return Val::unknown(from);
                }
                let part = |p: &str| Val::text(p).and_from(from);
                let parts: Vec<_> = match by.is_empty() {
                    true => t.chars().map(|c| part(&c.to_string())).collect(),
                    false => t
                        .split(&by)
                        .filter(|p| !skip || !p.is_empty())
                        .map(part)
                        .collect(),
                };
                return Val::array(parts);
            }
            "format" => {
                let mut out = t.to_string();
                let pairs: Vec<(Val, Val)> = match args.first().map(|a| &a.v) {
                    Some(V::Dict(d)) => d.borrow().clone(),
                    Some(V::Array(a)) => {
                        let a = a.borrow();
                        a.iter()
                            .enumerate()
                            .map(|(i, v)| (Val::int(i as i64), v.clone()))
                            .collect()
                    }
                    _ => return Val::unknown(from),
                };
                let mut from = from;
                for (k, v) in pairs.iter().take(200) {
                    let (mut key, mut value) = (String::new(), String::new());
                    self.written_out(k, &mut key, 0);
                    self.written_out(v, &mut value, 0);
                    from |= v.all_from();
                    let key = format!("{{{key}}}");
                    if out.len() + out.matches(&key).count().saturating_mul(value.len()) > MAX_TEXT
                    {
                        return Val::unknown(from);
                    }
                    out = out.replace(&key, &value);
                }
                return self.new_text(out, from);
            }
            "to_utf8_buffer" | "to_ascii_buffer" if !gaps => {
                self.room(t.len() * 32);
                return bytes(t.as_bytes()).and_from(from);
            }
            "join" => {
                let Some(V::Array(items)) = args.first().map(|a| &a.v) else {
                    return Val::unknown(from | args.first().map_or(0, Val::all_from));
                };
                let mut out = String::new();
                let mut from = from;
                for (i, item) in items.borrow().iter().enumerate() {
                    out.push_str(if i > 0 { t } else { "" });
                    from |= item.all_from();
                    match item.v {
                        V::Any(_) => out.push(GAP),
                        _ => self.written_out(item, &mut out, 0),
                    }
                    if out.len() > MAX_TEXT {
                        return Val::unknown(from);
                    }
                }
                return self.new_text(out, from);
            }
            "begins_with" if !missing => {
                let what = arg(0);
                let start = &t[..t.find(GAP).unwrap_or(t.len())];
                if start.len() >= what.len() || !gaps {
                    return Val::bool(t.starts_with(&what));
                }
                return Val::unknown(from);
            }
            "is_empty" if gaps => return Val::unknown(from),
            _ => {}
        }
        if gaps || missing {
            return match name {
                "substr" | "left" | "right" | "insert" | "erase" | "reverse" | "repeat"
                | "lpad" | "rpad" | "replace" | "c_unescape" | "c_escape" | "uri_encode"
                | "uri_decode" | "validate_filename" | "get_slice" | "capitalize" => {
                    Val::text(&GAP.to_string()).and_from(from)
                }
                _ => Val::unknown(from),
            };
        }
        // From here on it is known from start to end.
        let count = t.chars().count() as i64;
        let part = |start: i64, length: i64| -> String {
            let start = start.clamp(0, count) as usize;
            t.chars().skip(start).take(length.max(0) as usize).collect()
        };
        let value = match name {
            "length" | "size" => Val::int(count),
            "is_empty" => Val::bool(t.is_empty()),
            "reverse" => return text(self, t.chars().rev().collect()),
            "substr" => match (number(0), args.get(1)) {
                (Some(start), None) => return text(self, part(start, i64::MAX)),
                (Some(start), Some(_)) => {
                    let length = number(1).unwrap_or(i64::MAX);
                    return text(
                        self,
                        part(start, if length < 0 { i64::MAX } else { length }),
                    );
                }
                _ => Val::unknown(0),
            },
            "left" => {
                let n = number(0).unwrap_or(count);
                return text(self, part(0, if n < 0 { count + n } else { n }));
            }
            "right" => {
                let n = number(0).unwrap_or(count);
                let n = if n < 0 { count + n } else { n };
                return text(self, part(count - n, i64::MAX));
            }
            "get_slice" => {
                let by = arg(0);
                let n = number(1).unwrap_or(0).max(0) as usize;
                match by.is_empty() {
                    true => Val::unknown(0),
                    false => Val::text(t.split(&by).nth(n).unwrap_or_default()),
                }
            }
            "repeat" => {
                let n = number(0).unwrap_or(0).max(0) as usize;
                if n.saturating_mul(t.len()) > MAX_TEXT {
                    return Val::unknown(from);
                }
                return text(self, t.repeat(n));
            }
            "insert" => {
                let at = number(0).unwrap_or(0);
                return text(self, part(0, at) + &arg(1) + &part(at, i64::MAX));
            }
            "erase" => {
                let at = number(0).unwrap_or(0);
                let n = number(1).unwrap_or(1);
                return text(self, part(0, at) + &part(at.saturating_add(n), i64::MAX));
            }
            "contains" | "containsn" => Val::bool(t.contains(&arg(0))),
            "ends_with" => Val::bool(t.ends_with(&arg(0))),
            "find" => match t.find(&arg(0)) {
                Some(i) => Val::int(t[..i].chars().count() as i64),
                None => Val::int(-1),
            },
            "rfind" => match t.rfind(&arg(0)) {
                Some(i) => Val::int(t[..i].chars().count() as i64),
                None => Val::int(-1),
            },
            "count" => Val::int(match arg(0) {
                w if w.is_empty() => 0,
                w => t.matches(&w).count() as i64,
            }),
            "unicode_at" => match number(0).and_then(|n| t.chars().nth(n.max(0) as usize)) {
                Some(c) => Val::int(c as i64),
                None => Val::unknown(0),
            },
            "to_int" => Val::int(to_int(t)),
            "hex_to_int" => {
                let digits = t.trim_start_matches("0x");
                i64::from_str_radix(digits, 16).map_or(Val::unknown(0), Val::int)
            }
            "bin_to_int" => {
                let digits = t.trim_start_matches("0b");
                i64::from_str_radix(digits, 2).map_or(Val::unknown(0), Val::int)
            }
            "to_float" => t
                .trim()
                .parse()
                .map_or(Val::unknown(0), |f| Val::new(V::Float(f))),
            "is_valid_int" => Val::bool(t.parse::<i64>().is_ok()),
            "hex_decode" => {
                let pairs: Vec<char> = t.chars().collect();
                let pair = |p: &[char]| {
                    let text: String = p.iter().collect();
                    u8::from_str_radix(&text, 16).ok()
                };
                let raw: Option<Vec<u8>> = pairs.chunks(2).map(pair).collect();
                self.room(t.len() * 16);
                raw.map_or(Val::unknown(0), |r| bytes(&r))
            }
            "c_unescape" => {
                let mut out = String::new();
                let mut chars = t.chars();
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => out.extend(chars.next().map(escaped)),
                        c => out.push(c),
                    }
                }
                return text(self, out);
            }
            "uri_decode" => {
                let mut out = Vec::new();
                let raw = t.as_bytes();
                let mut i = 0;
                while i < raw.len() {
                    let code = t
                        .get(i + 1..i + 3)
                        .and_then(|h| u8::from_str_radix(h, 16).ok());
                    match (raw[i], code) {
                        (b'%', Some(b)) => {
                            out.push(b);
                            i += 3;
                        }
                        (b, _) => {
                            out.push(b);
                            i += 1;
                        }
                    }
                }
                return text(self, String::from_utf8_lossy(&out).into());
            }
            "capitalize" | "to_pascal_case" | "to_camel_case" | "to_snake_case" => {
                let mut out = String::new();
                let mut up = name != "to_camel_case";
                for c in t.chars() {
                    match c {
                        '_' | ' ' | '-' => {
                            up = true;
                            out.push_str(match name {
                                "capitalize" => " ",
                                "to_snake_case" => "_",
                                _ => "",
                            });
                        }
                        c if name == "to_snake_case" => {
                            if c.is_uppercase() && !out.is_empty() && !out.ends_with('_') {
                                out.push('_');
                            }
                            out.extend(c.to_lowercase());
                        }
                        c if up => {
                            out.extend(c.to_uppercase());
                            up = false;
                        }
                        c => out.push(c),
                    }
                }
                return text(self, out);
            }
            _ => {
                self.call_later(args, 0);
                Val::unknown(0)
            }
        };
        value.and_from(from)
    }

    fn array_method(&mut self, whole: &Val, a: &Items, name: &str, args: &[Val]) -> Val {
        let from = whole.from;
        let first = args.first().cloned().unwrap_or(Val::unknown(0));
        let size = a.borrow().len();
        let copy = |s: &mut Self, v: Vec<Val>| match s.room(v.len() * 32) {
            true => Val::array(v).and_from(from),
            false => Val::unknown(from),
        };
        // What may not happen takes nothing away.
        let sure = !self.unsure();
        match name {
            "size" => return Val::int(size as i64),
            "is_empty" => return Val::bool(size == 0),
            "append" | "push_back" | "push_front" | "insert" => {
                // Long lists of things nobody knows only take time.
                let dull = size > 256 && args.last().is_some_and(|a| a.twin(&Val::unknown(0)));
                if size < MAX_ITEMS && !dull {
                    let (at, what) = match (name, args) {
                        ("insert", [at, what, ..]) => (
                            int(at).unwrap_or(0).clamp(0, size as i64) as usize,
                            what.clone(),
                        ),
                        ("push_front", _) => (0, first),
                        _ => (size, first),
                    };
                    if at < size {
                        self.steps_for(size);
                    }
                    a.borrow_mut().insert(at, what);
                }
            }
            "append_array" => {
                for more in first.each() {
                    let V::Array(b) = &more.v else {
                        self.array_method(whole, a, "append", &[Val::unknown(more.from)]);
                        continue;
                    };
                    let more = b.borrow().clone();
                    if a.borrow().len() + more.len() <= MAX_ITEMS && self.room(more.len() * 64) {
                        a.borrow_mut().extend(more);
                    }
                }
            }
            "pop_back" => return a.borrow_mut().pop().unwrap_or(Val::null()),
            "pop_front" | "pop_at" | "remove_at" => {
                self.steps_for(size);
                let at = if name == "pop_front" {
                    0
                } else {
                    int(&first).unwrap_or(0).max(0)
                };
                if size == 0 {
                    return Val::null();
                }
                if (at as usize) < size {
                    return a.borrow_mut().remove(at as usize);
                }
            }
            "clear" if sure => a.borrow_mut().clear(),
            "resize" => {
                let n = int(&first).unwrap_or(0).clamp(0, MAX_ITEMS as i64) as usize;
                if (n > size || sure) && self.room(n * 32) {
                    a.borrow_mut().resize(n, Val::null());
                }
            }
            "fill" => a.borrow_mut().iter_mut().for_each(|v| *v = first.clone()),
            "front" => return self.index(whole, &Val::int(0)),
            "back" => return self.index(whole, &Val::int(-1)),
            "get" | "decode_u8" => return self.index(whole, &first),
            "set" | "encode_u8" if args.len() == 2 => {
                self.index_set(whole, &first, args[1].clone())
            }
            "reverse" => a.borrow_mut().reverse(),
            "duplicate" => {
                let all = a.borrow().clone();
                return copy(self, all);
            }
            "has" => return self.is_in(&first, whole).map_or(Val::unknown(0), Val::bool),
            "find" => {
                self.steps_for(size);
                let at = a.borrow().iter().position(|v| v.same(&first) == Some(true));
                return match at {
                    Some(i) => Val::int(i as i64),
                    None => Val::unknown(0),
                };
            }
            "slice" => {
                let end = args.get(1).map_or(Some(size as i64), int);
                let (Some(start), Some(end)) = (int(&first), end) else {
                    return Val::unknown(from);
                };
                let at = |n: i64| {
                    (if n < 0 { size as i64 + n } else { n }).clamp(0, size as i64) as usize
                };
                let (start, end) = (at(start), at(end));
                let part = a.borrow()[start..end.max(start)].to_vec();
                return copy(self, part);
            }
            "map" | "filter" | "all" | "any" => {
                let items = a.borrow().clone();
                let mut out = Vec::new();
                for item in items {
                    let v = self.call_value(&first, vec![item.clone()]);
                    match name {
                        "map" => out.push(v),
                        "filter" if v.truth() != Some(false) => out.push(item),
                        _ => {}
                    }
                }
                if matches!(name, "map" | "filter") {
                    return copy(self, out);
                }
            }
            "reduce" => {
                let items = a.borrow().clone();
                let mut items = items.into_iter();
                let start = args.get(1).cloned().or_else(|| items.next());
                let mut sum = start.unwrap_or(Val::null());
                for item in items {
                    sum = self.call_value(&first, vec![sum, item]);
                }
                return sum;
            }
            "sort" => {
                self.steps_for(size * 16);
                let mut items = a.borrow_mut();
                if items.iter().all(|v| known(v).is_some()) {
                    items.sort_by(|a, b| known(a).cmp(&known(b)));
                } else if items.iter().all(|v| int(v).is_some()) {
                    items.sort_by_key(int);
                }
            }
            "sort_custom" => self.call_later(args, 0),
            "pick_random" => return join(a.borrow().iter().take(64).cloned()).and_from(from),
            "get_string_from_utf8" | "get_string_from_ascii" | "get_string_from_utf16" => {
                self.room(size);
                let from = whole.all_from();
                return match bytes_of(whole) {
                    Some(raw) => {
                        let text = String::from_utf8_lossy(&raw).into_owned();
                        self.new_text(text, from)
                    }
                    None => Val::unknown(from),
                };
            }
            "hex_encode" => {
                let raw = bytes_of(whole).unwrap_or_default();
                let text = raw.iter().map(|b| format!("{b:02x}")).collect();
                return self.new_text(text, whole.all_from());
            }
            _ => {
                self.call_later(args, 0);
                return Val::unknown(whole.all_from());
            }
        }
        Val::null()
    }

    fn dict_method(&mut self, whole: &Val, d: &Pairs, name: &str, args: &[Val]) -> Val {
        let from = whole.from;
        self.steps_for(d.borrow().len());
        let first = args.first().cloned().unwrap_or(Val::unknown(0));
        match name {
            "size" => Val::int(d.borrow().len() as i64),
            "is_empty" => Val::bool(d.borrow().is_empty()),
            "has" => self.is_in(&first, whole).map_or(Val::unknown(0), Val::bool),
            "get" | "get_or_add" => {
                let other = args.get(1).cloned().unwrap_or(Val::null());
                match self.is_in(&first, whole) {
                    Some(true) => self.index(whole, &first),
                    Some(false) => other,
                    None => join([self.index(whole, &first), other]),
                }
            }
            "set" if args.len() == 2 => {
                self.index_set(whole, &first, args[1].clone());
                Val::null()
            }
            "keys" => {
                Val::array(d.borrow().iter().map(|(k, _)| k.clone()).collect()).and_from(from)
            }
            "values" => {
                Val::array(d.borrow().iter().map(|(_, v)| v.clone()).collect()).and_from(from)
            }
            "duplicate" => Val::dict(d.borrow().clone()).and_from(from),
            "merge" | "merged" => {
                if let V::Dict(more) = &first.v {
                    let empty = d.borrow().is_empty();
                    let more = more.borrow().clone();
                    self.steps_for(more.len() * 64);
                    if empty {
                        *d.borrow_mut() = more;
                        return whole.clone();
                    }
                    for (k, v) in more {
                        self.index_set(whole, &k, v);
                    }
                }
                whole.clone()
            }
            "clear" if !self.unsure() => {
                d.borrow_mut().clear();
                Val::null()
            }
            "erase" if !self.unsure() => {
                d.borrow_mut().retain(|(k, _)| k.same(&first) != Some(true));
                Val::unknown(0)
            }
            _ => {
                let held = d.borrow();
                let key = Val::text(name);
                let held = held
                    .iter()
                    .find(|(k, _)| k.same(&key) == Some(true))
                    .map(|h| h.1.clone());
                match held {
                    Some(f) if f.is_callable() => self.call_value(&f, args.to_vec()),
                    _ => Val::unknown(whole.all_from()),
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Read,
    Write,
    Delete,
}

impl Way {
    fn word(self) -> &'static str {
        match self {
            Way::Read => "reads",
            Way::Write => "changes",
            Way::Delete => "deletes",
        }
    }
}

/// Every way the values could be, up to a point.
fn ways(args: &[Val]) -> Vec<Vec<Val>> {
    let mut all: Vec<Vec<Val>> = vec![vec![]];
    for a in args {
        let each = a.each();
        let few = each.len() * all.len() <= 32;
        let each = if few {
            each
        } else {
            vec![Val::unknown(a.all_from())]
        };
        let longer = |w: &Vec<Val>| -> Vec<Vec<Val>> {
            let one = |v: &Val| w.iter().cloned().chain([v.clone()]).collect();
            each.iter().map(one).collect()
        };
        all = all.iter().flat_map(longer).collect();
    }
    all
}

fn method_value(object: &Val, name: &str) -> Val {
    let from = object.from;
    Val::new(V::Method(Rc::new((object.clone(), name.into())))).and_from(from)
}

/// Functions as values matter where they lead out. Other properties aren't known.
fn native_member(object: &Val, class: &str, name: &str) -> Val {
    const DOORS: [&str; 6] = ["OS", "Engine", "ClassDB", "FileAccess", "DirAccess", "IP"];
    if is_net(class) || DOORS.contains(&class) {
        return method_value(object, name);
    }
    Val::unknown(object.from)
}

/// Where the values come from that a signal of this object brings.
fn came_from(object: &Val) -> From {
    let class = |v: &Val| match &v.v {
        V::Object(o) => Some(o.native.clone()),
        _ => None,
    };
    let class: Option<Name> = match &object.v {
        V::Method(m) => class(&m.0),
        _ => class(object),
    };
    if class.is_some_and(|c| is_net(&c)) {
        NET
    } else {
        0
    }
}

fn one_of(all: impl Iterator<Item = Option<bool>>) -> Option<bool> {
    let mut result = Some(false);
    for a in all {
        match a {
            Some(true) => return Some(true),
            None => result = None,
            _ => {}
        }
    }
    result
}

fn int(v: &Val) -> Option<i64> {
    match v.v {
        V::Int(n) => Some(n),
        V::Float(n) => Some(n as i64),
        _ => None,
    }
}

/// Godot takes the digits and leaves out the rest.
fn to_int(t: &str) -> i64 {
    let digits: String = t
        .split('.')
        .next()
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let n = digits.parse().unwrap_or(0);
    if t.trim_start().starts_with('-') {
        -n
    } else {
        n
    }
}

fn whole(sign: &str, x: i64, y: i64) -> Val {
    Val::int(match sign {
        "+" => x.wrapping_add(y),
        "-" => x.wrapping_sub(y),
        "*" => x.wrapping_mul(y),
        "/" if y != 0 => x.wrapping_div(y),
        "%" if y != 0 => x.wrapping_rem(y),
        "**" => x.wrapping_pow(y.clamp(0, 64) as u32),
        "&" => x & y,
        "|" => x | y,
        "^" => x ^ y,
        "<<" => x.wrapping_shl(y as u32),
        ">>" => x.wrapping_shr(y as u32),
        "<" => return Val::bool(x < y),
        ">" => return Val::bool(x > y),
        "<=" => return Val::bool(x <= y),
        ">=" => return Val::bool(x >= y),
        _ => return Val::unknown(0),
    })
}

fn fraction(sign: &str, x: f64, y: f64) -> Val {
    Val::new(V::Float(match sign {
        "+" => x + y,
        "-" => x - y,
        "*" => x * y,
        "/" => x / y,
        "<" => return Val::bool(x < y),
        ">" => return Val::bool(x > y),
        "<=" => return Val::bool(x <= y),
        ">=" => return Val::bool(x >= y),
        _ => return Val::unknown(0),
    }))
}

fn from_base64(t: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(t.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0);
    for c in t.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let n = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(n);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(out)
}
