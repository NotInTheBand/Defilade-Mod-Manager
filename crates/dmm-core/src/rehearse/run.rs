//! Walks through the scripts.

use super::doors::OUTSIDE;
use super::places::{self, Place, GAME};
use super::read::{self, Class, Do, Expr, Func, Kind as Is, Stmt, GAP};
use super::values::*;
use super::{Asked, Files, Name, Rehearsal};
use crate::check::Kind;
use crate::signin::Signs;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

/// For the whole mod. Each step takes about 50 ns.
const MAX_STEPS: u64 = 100_000_000;
/// What all functions together should stay below in one round. It is shared out among them.
const ROUND_STEPS: u64 = 12_000_000;
/// For one function with everything it calls. After its share, loops and calls are cut short,
/// and after this many times as much it ends, unless there is something left of `EXTRA`.
const FULL_STOP: u64 = 100;
/// In a mod with many functions each share is small, and a few of them need more. This is for
/// all of those together, on top of `MAX_STEPS`, so that they never take anything from the rest.
/// One function still ends after `ROUND_STEPS`.
pub const EXTRA: u64 = 40_000_000;
const MAX_NEST: usize = 6000;
/// Rounds of a loop that nobody knows the end of.
const ROUNDS: usize = 10;
/// How often a function gets values of the mod's own by a guess.
const MAX_HANDED: usize = 60;
/// For each kind, so that many harmless things can't take the room of the others.
const MAX_ASKED: usize = 200;
/// The steps should end every rehearsal long before this. It is for work that isn't counted in
/// them as it should be, so that no script can keep the window waiting.
const MAX_TIME: Duration = Duration::from_secs(if cfg!(debug_assertions) { 200 } else { 20 });

#[derive(Clone, Copy, PartialEq)]
enum Flow {
    Next,
    Break,
    Continue,
    Return,
}

/// A variable that can be put back.
#[derive(Clone)]
enum Slot {
    Field(Rc<Object>, Name),
    Local(Locals, Name),
}

impl Slot {
    fn key(&self) -> (usize, Name) {
        match self {
            Slot::Field(o, n) => (Rc::as_ptr(o) as usize, n.clone()),
            Slot::Local(l, n) => (Rc::as_ptr(l) as usize, n.clone()),
        }
    }

    fn get(&self) -> Option<Val> {
        match self {
            Slot::Field(o, n) => o.get(n),
            Slot::Local(l, n) => l.borrow().get(n).cloned(),
        }
    }

    fn put(&self, value: Option<Val>) -> Option<Val> {
        let (mut fields, name) = match self {
            Slot::Field(o, n) => (o.fields.borrow_mut(), n),
            Slot::Local(l, n) => (l.borrow_mut(), n),
        };
        match value {
            Some(v) => fields.insert(name.clone(), v),
            None => fields.remove(name),
        }
    }
}

type Log = Vec<(Slot, Option<Val>)>;
type After = HashMap<(usize, Name), (Slot, Option<Val>)>;

pub struct Frame {
    pub locals: Locals,
    pub this: Option<Rc<Object>>,
    pub def: Rc<Def>,
    returns: Vec<Val>,
    /// It may have left a loop already.
    maybe_left: bool,
}

#[derive(Default)]
struct Calls {
    times: usize,
    /// How many of them haven't ended.
    open: usize,
    last: Option<Val>,
}

pub struct Stage<'a> {
    pub id: String,
    pub files: &'a Files,
    /// Those that hold a script although their name doesn't say so.
    scripts: &'a BTreeSet<String>,
    /// By the path of their file.
    pub defs: BTreeMap<String, Rc<Def>>,
    /// By the name every script knows them by.
    pub named: HashMap<Name, Rc<Def>>,
    /// Which classes have a function of this name.
    by_func: HashMap<Name, Vec<Rc<Def>>>,
    /// Classes whose functions are still to be gone through.
    waiting: Vec<Rc<Def>>,
    objects: HashMap<usize, Rc<Object>>,
    /// Every object, because those that hold each other would never go away.
    made: Vec<Weak<Object>>,
    later: Vec<(Val, Vec<Val>)>,
    runs: HashMap<usize, Calls>,
    asked: BTreeMap<(Kind, String), (String, usize)>,
    /// How many there are of each kind.
    counts: BTreeMap<Kind, usize>,
    signs: Signs,
    /// See `Rehearsal`.
    looked_up: BTreeSet<(String, usize)>,
    pub adrift: bool,
    /// Everything that was changed since the last fork, if both ways are tried.
    log: Option<Log>,
    /// How many of the ways we are on may not be taken.
    forks: usize,
    /// What was written to which file.
    pub written: HashMap<String, Val>,
    pub sources: HashSet<Name>,
    /// The functions that we are in.
    stack: Vec<usize>,
    /// Functions that did something with a value we didn't know, where it matters which it is.
    missing: HashSet<usize>,
    /// How often those got something in a way that is only a guess.
    handed: HashMap<usize, usize>,
    /// The functions of variables that we are in.
    inside: Vec<usize>,
    unread: Vec<(String, usize)>,
    file: Name,
    line: usize,
    pub steps: u64,
    entry_steps: u64,
    /// How much of `EXTRA` was used before this entry.
    extra: u64,
    share: u64,
    pub cut_short: bool,
    started: Instant,
    /// When to look at the clock again, in steps and calls.
    next_look: Cell<u64>,
    late: Cell<bool>,
    pub time: Duration,
    /// How much memory texts and lists took, all in all.
    used: usize,
    /// The same for what was done with `EXTRA`.
    used_extra: usize,
    nest: usize,
    pub inside_built: usize,
    /// Goes both ways at every condition.
    pub both: bool,
    /// Whether any list has less in it than it should.
    pub any_cut: bool,
    /// How many loops we are in whose number of rounds is wrong for that reason.
    pub miscounted: usize,
}

impl Stage<'_> {
    pub fn new<'a>(id: &str, files: &'a Files, scripts: &'a BTreeSet<String>) -> Stage<'a> {
        Stage {
            id: id.into(),
            files,
            scripts,
            defs: BTreeMap::new(),
            named: HashMap::new(),
            by_func: HashMap::new(),
            waiting: Vec::new(),
            objects: HashMap::new(),
            made: Vec::new(),
            later: Vec::new(),
            runs: HashMap::new(),
            asked: BTreeMap::new(),
            counts: BTreeMap::new(),
            signs: Signs::default(),
            looked_up: BTreeSet::new(),
            adrift: false,
            log: None,
            forks: 0,
            written: HashMap::new(),
            sources: HashSet::new(),
            stack: Vec::new(),
            missing: HashSet::new(),
            handed: HashMap::new(),
            inside: Vec::new(),
            unread: Vec::new(),
            file: "".into(),
            line: 0,
            steps: 0,
            entry_steps: 0,
            extra: 0,
            share: ROUND_STEPS / 100,
            cut_short: false,
            started: Instant::now(),
            next_look: Cell::new(0),
            late: Cell::new(false),
            time: MAX_TIME,
            used: 0,
            used_extra: 0,
            nest: 0,
            inside_built: 0,
            both: false,
            any_cut: false,
            miscounted: 0,
        }
    }

    pub fn finish(self) -> Rehearsal {
        let asked = self.asked.iter().map(|((kind, what), (file, line))| Asked {
            kind: *kind,
            what: what.clone(),
            file: file.clone(),
            line: *line,
        });
        let asked = asked.collect();
        for o in self.made.iter().filter_map(Weak::upgrade) {
            let fields = o.fields.take();
            drop(fields);
        }
        Rehearsal {
            asked,
            cut_short: self.cut_short,
            failed: false,
            steps: self.steps,
            unread: self.unread,
            signs: self.signs,
            looked_up: self.looked_up,
            adrift: self.adrift,
        }
    }

    /// Notes that a script asked for this.
    pub fn ask(&mut self, kind: Kind, what: String) {
        let key = (kind, what);
        if self.asked.contains_key(&key) {
            return;
        }
        let count = self.counts.entry(kind).or_default();
        if *count < MAX_ASKED {
            *count += 1;
            let place = (self.file.to_string(), self.line);
            self.asked.insert(key, place);
        } else if kind.asks() {
            // Nobody hears of the rest otherwise.
            self.cut_short = true;
        }
    }

    /// Remembers that a variable of the computer was asked for here.
    pub fn looks_up(&mut self) {
        self.looked_up.insert((self.file.to_string(), self.line));
    }

    /// Notes a text that players get to see.
    pub fn shows(&mut self, text: &Val) {
        for text in text.each() {
            let V::Text(t) = &text.v else { continue };
            self.steps += 1 + t.len().min(4000) as u64 / 8;
            // More than fits on a screen is cut, at a whole letter.
            let end = (0..=t.len().min(4000))
                .rev()
                .find(|n| t.is_char_boundary(*n));
            let shown = &t[..end.unwrap_or(0)];
            self.signs.shows(shown, &self.file, self.line);
        }
    }

    /// Notes that this object hides something, which is a password if it is a field.
    pub fn hides(&mut self, object: &Val, value: &Val) {
        let (file, line) = (&self.file, self.line);
        match &object.v {
            _ if value.truth() == Some(false) => {}
            V::Object(o) if &*o.native == "LineEdit" => self.signs.hides(file, line),
            // The script has a variable of that name.
            V::Object(o) if o.get("secret").is_some() => self.signs.hides_other(file, line),
            V::Dict(_) => self.signs.hides_other(file, line),
            _ => self.signs.may_hide(file, line),
        }
    }

    pub fn field(&mut self) {
        self.signs.field(&self.file);
    }

    /// Whether to leave this function, or everything.
    pub fn over(&self) -> bool {
        if self.late() {
            return true;
        }
        let entry = self.steps - self.entry_steps;
        let most = self.share * FULL_STOP + (EXTRA - self.extra);
        self.steps - self.extra - self.beyond() > MAX_STEPS || entry > most.min(ROUND_STEPS)
    }

    /// Whether the time is up. Looking at the clock takes time too, so it isn't done at each step.
    fn late(&self) -> bool {
        let look = self.next_look.get();
        if self.steps >= look || look.is_multiple_of(64) {
            self.next_look.set(self.steps + 1000);
            self.late
                .set(self.late.get() || self.started.elapsed() > self.time);
        } else {
            self.next_look.set(look - 1);
        }
        self.late.get()
    }

    /// How much more than usual this entry has taken. The last step before the end can be big.
    fn beyond(&self) -> u64 {
        let entry = self.steps - self.entry_steps;
        let beyond = entry.saturating_sub(self.share * FULL_STOP);
        beyond.min(EXTRA - self.extra)
    }

    /// What comes now has its own share.
    fn start_entry(&mut self) {
        self.extra += self.beyond();
        self.entry_steps = self.steps;
    }

    fn hurry(&self) -> bool {
        self.steps - self.entry_steps > self.share
    }

    /// Whether there is room for a text or list of this size. Also counts the work.
    pub fn room(&mut self, size: usize) -> bool {
        self.steps += size as u64 / 64;
        let (used, most) = match self.beyond() {
            0 => (&mut self.used, 512 * 1024 * 1024),
            _ => (&mut self.used_extra, 256 * 1024 * 1024),
        };
        *used = used.saturating_add(if size > 4096 { size } else { 0 });
        *used < most
    }

    /// `entry` is the script that DefiladeSE starts, which can have any name.
    pub fn play(&mut self, entry: &str) {
        let entry = match places::place(&self.resolve(entry), &self.id) {
            Place::Own(path) => path,
            _ => entry.into(),
        };
        for (path, text) in self.files {
            let Some(text) = text else { continue };
            let is_script = path.to_ascii_lowercase().ends_with(".gd")
                || path.eq_ignore_ascii_case(&entry)
                || self.scripts.contains(path);
            if self.defs.contains_key(path) {
                continue;
            }
            let inside = read::embedded(text);
            if is_script || !inside.is_empty() {
                self.add_script(path, text);
            }
        }
        // Twice, because a function can use what a later one keeps.
        let mut all = std::mem::take(&mut self.waiting);
        let funcs: usize = all.iter().map(|d| d.class.funcs.len()).sum();
        self.share = (ROUND_STEPS / (funcs as u64 + 1)).clamp(4000, ROUND_STEPS / 100);
        for round in 0..2 {
            for def in &all {
                if self.late() {
                    self.cut_short = true;
                    return;
                }
                self.go_through(def);
            }
            while let Some(def) = self.waiting.pop() {
                self.go_through(&def);
                if round == 0 && all.len() < 2000 {
                    all.push(def);
                }
            }
            self.runs.clear();
            self.handed.clear();
            if self.steps - self.extra > ROUND_STEPS {
                break;
            }
        }
        // What is only behind a condition that never came true above, because something in the
        // game changes a value that we don't see change.
        self.both = true;
        self.runs.clear();
        for def in &all {
            self.go_through(def);
            self.runs.clear();
        }
    }

    /// Something was done here with a value that we don't know. So whoever calls these functions
    /// with a known one is worth following, also where that takes a guess.
    pub fn missed(&mut self) {
        self.missing.extend(&self.stack);
    }

    /// Whether something is true, or `None` to try both ways.
    fn truth(&self, v: &Val) -> Option<bool> {
        if self.both {
            return None;
        }
        v.truth()
    }

    pub fn add_script(&mut self, path: &str, text: &str) -> Rc<Def> {
        let mut inside = read::embedded(text);
        // A scene or a settings file is no script itself.
        let text = match inside.is_empty() || path.to_ascii_lowercase().ends_with(".gd") {
            true => text.to_string(),
            false => inside.remove(0),
        };
        self.steps += text.len() as u64 / 16;
        let class = Rc::new(read::script(&text));
        let def = self.define(class, path.into(), None, 0);
        self.defs.insert(path.into(), def.clone());
        for more in inside {
            let class = Rc::new(read::script(&more));
            self.define(class, path.into(), None, 0);
        }
        def
    }

    /// Scripts that are inside a text of another kind, such as an object written as text.
    pub fn build_embedded(&mut self, text: &str) -> Vec<Val> {
        self.steps += text.len() as u64 / 64;
        let inside = read::embedded(text);
        let made = inside.iter().filter_map(|t| self.build(t));
        made.map(|d| Val::new(V::Script(d))).collect()
    }

    /// Makes a class of a script that another one put together.
    pub fn build(&mut self, text: &str) -> Option<Rc<Def>> {
        if !self.sources.insert(text.into()) {
            return None;
        }
        if self.inside_built > 4 || self.sources.len() > 3000 {
            self.cut_short = true;
            return None;
        }
        let class = Rc::new(read::script(text));
        self.steps += text.len() as u64;
        let file = self.file.clone();
        self.inside_built += 1;
        let def = self.define(class, file, None, self.inside_built);
        self.inside_built -= 1;
        Some(def)
    }

    fn define(
        &mut self,
        class: Rc<Class>,
        file: Name,
        outer: Option<Rc<Def>>,
        built: usize,
    ) -> Rc<Def> {
        let mut native: Name = "RefCounted".into();
        let mut base = None;
        match class.extends.as_ref().map(|e| &e.kind) {
            Some(Is::Name(n)) => {
                base = outer.as_ref().and_then(|o| find_class(o, n));
                base = base.or_else(|| self.named.get(n).cloned());
                native = n.clone();
            }
            Some(Is::Text(path)) => {
                base = self.own_script(path);
                native = "Node".into();
            }
            _ => {}
        }
        if let Some(b) = &base {
            native = b.native.clone();
        }
        let funcs = class
            .funcs
            .iter()
            .map(|f| (f.name.clone(), f.clone()))
            .collect();
        let def = Rc::new(Def {
            shared: Object::new(None, "".into()),
            inner: Default::default(),
            file: file.clone(),
            outer,
            base,
            native,
            funcs,
            built,
            class: class.clone(),
        });
        if built == 0 {
            self.unread
                .extend(class.unread.iter().map(|l| (file.to_string(), *l)));
        }
        if let (Some(name), None) = (&class.name, &def.outer) {
            self.named.insert(name.clone(), def.clone());
        }
        for f in &class.funcs {
            let known = self.by_func.entry(f.name.clone()).or_default();
            if known.len() < 8 {
                known.push(def.clone());
            }
        }
        for inner in &class.classes {
            let made = self.define(inner.clone(), file.clone(), Some(def.clone()), built);
            if let Some(name) = &inner.name {
                def.inner.borrow_mut().insert(name.clone(), made);
            }
        }
        self.waiting.push(def.clone());
        def
    }

    /// Godot loads the scripts in any order, so one can be needed before its turn.
    pub fn own_script(&mut self, path: &str) -> Option<Rc<Def>> {
        let Place::Own(path) = places::place(&self.resolve(path), &self.id) else {
            return None;
        };
        let path = path.to_ascii_lowercase();
        self.steps += (self.files.len() + self.defs.len()) as u64 / 8;
        if let Some((_, def)) = self
            .defs
            .iter()
            .find(|(p, _)| p.eq_ignore_ascii_case(&path))
        {
            return Some(def.clone());
        }
        let files = self.files;
        let (name, text) = files.iter().find(|(p, _)| p.eq_ignore_ascii_case(&path))?;
        let text = text.as_ref()?;
        // Two scripts can build on each other.
        if self.nest > 50 || !name.contains('.') {
            return None;
        }
        self.nest += 1;
        let def = self.add_script(name, text);
        self.nest -= 1;
        Some(def)
    }

    /// Where DefiladeSE looks for a path that a mod gives it.
    pub fn resolve(&self, path: &str) -> String {
        match path.contains(':') {
            true => path.into(),
            false => format!("{}/{path}", self.own_dir()),
        }
    }

    pub fn own_dir(&self) -> String {
        format!("{GAME}/mods/{}", self.id)
    }

    fn go_through(&mut self, def: &Rc<Def>) {
        self.start_entry();
        self.inside_built = def.built;
        let object = self.main_object(def);
        for func in def.class.funcs.clone() {
            self.start_entry();
            let made_up = |_| Val::unknown(MADE_UP);
            let args = func.params.iter().map(made_up).collect();
            self.maybe(|s| {
                s.call(&func, def, Some(object.clone()), args, None);
            });
            self.cut_short |= self.over();
            self.start_entry();
            let mut left = 2000;
            while let Some((f, args)) = self.later.pop() {
                left -= 1;
                if left > 0 {
                    self.cut_short |= self.over();
                    self.start_entry();
                    self.maybe(|s| _ = s.call_value(&f, args));
                }
            }
            self.cut_short |= self.over();
        }
        self.inside_built = 0;
    }

    /// The object that stands for all of a class that nobody made in a way we can follow.
    fn main_object(&mut self, def: &Rc<Def>) -> Rc<Object> {
        let key = Rc::as_ptr(def) as usize;
        if let Some(o) = self.objects.get(&key) {
            return o.clone();
        }
        let object = self.object(Some(def.clone()), def.native.clone());
        self.objects.insert(key, object.clone());
        self.fill(def, &object);
        object
    }

    pub fn object(&mut self, def: Option<Rc<Def>>, native: Name) -> Rc<Object> {
        let object = Object::new(def, native);
        self.made.push(Rc::downgrade(&object));
        object
    }

    /// Gives an object its variables.
    fn fill(&mut self, def: &Rc<Def>, object: &Rc<Object>) {
        self.steps += 1;
        if self.nest > MAX_NEST || self.over() {
            return;
        }
        self.nest += 1;
        if let Some(base) = &def.base {
            self.fill(base, object);
        }
        let mut frame = self.frame(def, Some(object.clone()));
        for (name, value) in &def.class.vars {
            let shared = def.class.shared.contains(name);
            if shared && def.shared.get(name).is_some() {
                continue;
            }
            let value = match value {
                Some(e) => self.eval(e, &mut frame),
                None => Val::null(),
            };
            let holder = if shared { &def.shared } else { object };
            self.put(Slot::Field(holder.clone(), name.clone()), value);
        }
        self.nest -= 1;
    }

    fn frame(&self, def: &Rc<Def>, this: Option<Rc<Object>>) -> Frame {
        Frame {
            locals: Locals::default(),
            this,
            def: def.clone(),
            returns: Vec::new(),
            maybe_left: false,
        }
    }

    /// Calls something later, with values we don't know. Godot does, when a button is pressed
    /// or a timer ends.
    pub fn call_later(&mut self, args: &[Val], from: From) {
        for f in args.iter().flat_map(|a| a.each()).filter(Val::is_callable) {
            if self.later.len() < 5000 {
                self.later.push((f, vec![Val::unknown(from | MADE_UP); 4]));
            }
        }
    }

    pub fn make(&mut self, def: &Rc<Def>, args: Vec<Val>) -> Val {
        self.steps += 1;
        if self.hurry() || self.nest > MAX_NEST {
            let object = self.main_object(def);
            return Val::new(V::Object(object));
        }
        let object = self.object(Some(def.clone()), def.native.clone());
        self.fill(def, &object);
        if let Some((func, owner)) = find_func(def, "_init") {
            self.call(&func, &owner, Some(object.clone()), args, None);
        }
        Val::new(V::Object(object))
    }

    pub fn call_value(&mut self, f: &Val, mut args: Vec<Val>) -> Val {
        match &f.v {
            V::Lambda(l) => {
                let l = l.clone();
                self.call(&l.func, &l.def, l.this.clone(), args, Some(&l.locals))
            }
            V::Method(m) => {
                let m = m.clone();
                self.method(&m.0, &m.1, args)
            }
            V::Bound(b) => {
                let b = b.clone();
                // Ours gave more than it takes.
                if let V::Lambda(l) = &b.0.v {
                    if !l.func.rest {
                        args.truncate(l.func.params.len().saturating_sub(b.1.len()));
                    }
                } else if let V::Method(m) = &b.0.v {
                    let def = match &m.0.v {
                        V::Object(o) => o.def.as_ref(),
                        _ => None,
                    };
                    let func = def.and_then(|d| find_func(d, &m.1));
                    if let Some((func, _)) = func.filter(|f| !f.0.rest) {
                        args.truncate(func.params.len().saturating_sub(b.1.len()));
                    }
                }
                args.extend(b.1.iter().cloned());
                self.call_value(&b.0, args)
            }
            V::Any(_) => join(f.each().iter().map(|f| self.call_value(f, args.clone()))),
            _ => Val::unknown(f.from | args.iter().fold(0, |f, a| f | a.from)),
        }
    }

    pub fn call(
        &mut self,
        func: &Rc<Func>,
        def: &Rc<Def>,
        this: Option<Rc<Object>>,
        args: Vec<Val>,
        captured: Option<&HashMap<Name, Val>>,
    ) -> Val {
        self.steps += 1;
        let from = args.iter().fold(0, |f, a| f | a.from);
        if self.nest > MAX_NEST || self.over() {
            return Val::unknown(from);
        }
        let plain =
            |a: &Val| matches!(a.v, V::Unknown | V::Null | V::Bool(_)) && a.from & ORIGIN == 0;
        let limit = match args.iter().all(plain) {
            _ if self.hurry() => 1,
            // Every function gets its own turn, and each fork doubles the work.
            all if self.both => 2 - usize::from(all),
            true if args.is_empty() => 300,
            true => 6,
            false => 20_000,
        };
        let key = Rc::as_ptr(func) as usize;
        let calls = self.runs.entry(key).or_default();
        // A walk through a tree of things nobody knows has no end.
        let deeper = calls.open >= 2 && args.iter().any(|a| matches!(a.v, V::Unknown));
        if calls.times >= limit || deeper {
            // With both ways there is only time for a few, so this counts where it matters.
            if (!self.both || self.missing.contains(&key))
                && args.iter().any(|a| a.all_from() & PERSON != 0)
            {
                self.adrift = true;
            }
            // Mostly it only hands them on.
            let texts = args.iter().flat_map(Val::each);
            texts.for_each(|a| drop_text(&a));
            let last = calls.last.clone().unwrap_or(Val::unknown(from));
            return last.and_from(TOO_MANY | SKIPPED);
        }
        calls.times += 1;
        calls.open += 1;

        let mut frame = self.frame(def, this);
        if let Some(captured) = captured {
            *frame.locals.borrow_mut() = captured.clone();
        }
        let place = (self.file.clone(), self.line);
        let built = self.inside_built;
        self.inside_built = def.built;
        let mut args = args.into_iter();
        let single = func.params.len() - usize::from(func.rest);
        for (name, _) in &func.params[single..] {
            let rest = Val::array(args.as_slice().iter().skip(single).cloned().collect());
            frame.locals.borrow_mut().insert(name.clone(), rest);
        }
        for (name, default) in &func.params[..single] {
            let value = match (args.next(), default) {
                (Some(a), _) => a,
                (None, Some(e)) => self.eval(e, &mut frame),
                (None, None) => Val::unknown(0),
            };
            frame.locals.borrow_mut().insert(name.clone(), value);
        }
        self.nest += 1;
        self.stack.push(key);
        self.block(&func.body, &mut frame);
        self.stack.pop();
        self.nest -= 1;
        self.inside_built = built;
        (self.file, self.line) = place;
        let result = join(frame.returns);
        let calls = self.runs.entry(key).or_default();
        calls.open = calls.open.saturating_sub(1);
        calls.last = Some(match calls.last.take() {
            Some(last) => join([last, result.clone()]),
            None => result.clone(),
        });
        result
    }

    fn put(&mut self, slot: Slot, value: Val) {
        let before = slot.put(Some(value));
        if let Some(log) = &mut self.log {
            log.push((slot, before));
        }
    }

    pub fn set_field(&mut self, object: &Rc<Object>, name: &str, value: Val) {
        self.put(Slot::Field(object.clone(), name.into()), value);
    }

    /// Whether this may or may not happen, so nothing is certain to be gone.
    pub fn unsure(&self) -> bool {
        self.forks > 0
    }

    /// Takes back what happened since the log was started, and tells how it was.
    fn take_back(&mut self) -> After {
        let mut after = After::new();
        let log = self.log.replace(Vec::new()).unwrap_or_default();
        for (slot, before) in log.into_iter().rev() {
            after
                .entry(slot.key())
                .or_insert_with(|| (slot.clone(), slot.get()));
            slot.put(before);
        }
        after
    }

    /// Does something that may not happen.
    fn maybe(&mut self, act: impl FnOnce(&mut Self)) {
        let outer = self.log.replace(Vec::new());
        act(self);
        let after = self.take_back();
        self.log = outer;
        self.settle(vec![(after, Flow::Next), (After::new(), Flow::Next)]);
    }

    /// Goes through something, but not as often as the game would. So whatever was counted or put
    /// together meanwhile is wrong.
    pub fn miscount<T>(&mut self, wrong: bool, act: impl FnOnce(&mut Self) -> T) -> T {
        if !wrong {
            return act(self);
        }
        let outer = self.log.replace(Vec::new());
        self.miscounted += 1;
        let result = act(self);
        self.miscounted -= 1;
        let after = self.take_back();
        self.log = outer;
        self.steps += after.len() as u64 * 4;
        for (slot, value) in after.into_values() {
            let Some(mut value) = value else { continue };
            let made = |v: &Val| matches!(v.v, V::Int(_) | V::Float(_) | V::Text(_));
            let before = slot.get();
            if value.each().iter().any(made) && !before.is_some_and(|b| b.twin(&value)) {
                value.from |= CUT;
            }
            self.put(slot, value);
        }
        result
    }

    /// Goes on from all the ways things could have gone.
    fn settle(&mut self, ways: Vec<(After, Flow)>) {
        let mut slots: HashMap<(usize, Name), Slot> = HashMap::new();
        for (after, _) in &ways {
            slots.extend(after.iter().map(|(k, (slot, _))| (k.clone(), slot.clone())));
        }
        self.steps += (slots.len() * ways.len() * 4) as u64;
        let all_left = ways.iter().all(|w| w.1 == Flow::Return);
        for (key, slot) in slots {
            let before = slot.get();
            let local = matches!(slot, Slot::Local(..));
            let counts = ways
                .iter()
                .filter(|w| !local || all_left || w.1 != Flow::Return);
            let values = counts.filter_map(|(after, _)| match after.get(&key) {
                Some((_, value)) => value.clone(),
                None => before.clone(),
            });
            let value = join(values);
            self.put(slot, value);
        }
    }

    /// Tries several ways to go on, each with names for values nobody knows.
    fn fork(&mut self, ways: &[(&[Name], &[Stmt])], from: From, f: &mut Frame) -> Flow {
        let outer = self.log.replace(Vec::new());
        let mut results = Vec::new();
        self.forks += 1;
        for (names, block) in ways {
            for n in *names {
                self.put(Slot::Local(f.locals.clone(), n.clone()), Val::unknown(from));
            }
            let flow = self.block(block, f);
            results.push((self.take_back(), flow));
        }
        self.forks -= 1;
        self.log = outer;
        let flows: Vec<_> = results.iter().map(|r| r.1).collect();
        self.settle(results);
        let has = |x| flows.contains(&x);
        if has(Flow::Next) {
            f.maybe_left |= has(Flow::Break) || has(Flow::Return);
            return Flow::Next;
        }
        for flow in [Flow::Continue, Flow::Break] {
            if has(flow) {
                f.maybe_left |= flow == Flow::Continue && flows.iter().any(|x| *x != flow);
                return flow;
            }
        }
        Flow::Return
    }

    fn block(&mut self, stmts: &[Stmt], f: &mut Frame) -> Flow {
        if self.nest > MAX_NEST {
            return Flow::Next;
        }
        self.nest += 1;
        let mut flow = Flow::Next;
        for s in stmts {
            if self.over() {
                break;
            }
            self.at(s.line, f);
            flow = self.act(s, f);
            if flow != Flow::Next {
                break;
            }
        }
        self.nest -= 1;
        flow
    }

    /// Remembers where we are. For code that was built, that is where it was.
    fn at(&mut self, line: usize, f: &Frame) {
        self.steps += 1 + work();
        if self.inside_built == 0 {
            self.line = line;
            if !Rc::ptr_eq(&self.file, &f.def.file) {
                self.file = f.def.file.clone();
            }
        }
    }

    fn act(&mut self, s: &Stmt, f: &mut Frame) -> Flow {
        match &s.kind {
            Do::Nothing => {}
            Do::Break => return Flow::Break,
            Do::Continue => return Flow::Continue,
            Do::Expr(e) => _ = self.eval(e, f),
            Do::Return(value) => {
                let value = value.as_ref().map_or(Val::null(), |e| self.eval(e, f));
                if f.returns.len() > 64 {
                    f.returns = vec![join(f.returns.drain(..))];
                }
                f.returns.push(value);
                return Flow::Return;
            }
            Do::Var(name, value) => {
                let value = value.as_ref().map_or(Val::null(), |e| self.eval(e, f));
                self.put(Slot::Local(f.locals.clone(), name.clone()), value);
            }
            Do::Set(target, sign, value) => {
                let mut value = self.eval(value, f);
                if !sign.is_empty() {
                    let before = self.eval(target, f);
                    value = self.sum(sign, &before, &value);
                }
                self.assign(target, value, f);
            }
            Do::If(condition, then, other) => {
                let condition = self.eval(condition, f);
                self.steps += weight(&condition);
                return match self.truth(&condition) {
                    Some(true) => self.block(then, f),
                    Some(false) => self.block(other, f),
                    None => self.fork(&[(&[], then), (&[], other)], 0, f),
                };
            }
            Do::Match(value, arms) => {
                let value = self.eval(value, f);
                let mut possible: Vec<(&[Name], &[Stmt])> = Vec::new();
                let mut certain = false;
                for arm in arms {
                    let mut fits = Some(false);
                    for case in &arm.cases {
                        let same = match case {
                            Some(e) => {
                                let same = self.eval(e, f).same(&value);
                                same.filter(|_| !self.both)
                            }
                            // Only `_` alone or a name alone fits everything.
                            None => None,
                        };
                        if same != Some(false) {
                            fits = same;
                        }
                        if same == Some(true) {
                            break;
                        }
                    }
                    if fits == Some(false) {
                        continue;
                    }
                    possible.push((&arm.names, &arm.body));
                    if fits == Some(true) && arm.when.is_none() {
                        certain = true;
                        break;
                    }
                }
                if !certain {
                    possible.push((&[], &[]));
                } else if possible.len() == 1 {
                    return self.block(possible[0].1, f);
                }
                return self.fork(&possible, value.all_from(), f);
            }
            Do::While(condition, body) => {
                let first = self.eval(condition, f);
                let wrong = first.from & LOST != 0;
                return self.miscount(wrong, |s| s.while_loop(first, condition, body, f));
            }
            Do::For(name, list, body) => {
                let list = self.eval(list, f);
                let wrong = list.from & LOST != 0 || self.is_cut(&list);
                return self.miscount(wrong, |s| s.for_loop(name, &list, body, f));
            }
        }
        Flow::Next
    }

    fn while_loop(&mut self, first: Val, condition: &Expr, body: &[Stmt], f: &mut Frame) -> Flow {
        let mut rounds = 0;
        let outer = std::mem::replace(&mut f.maybe_left, false);
        let mut first = Some(first);
        loop {
            let truth = first.take().unwrap_or_else(|| self.eval(condition, f));
            let truth = self.truth(&truth);
            if truth == Some(false) || self.enough(&mut rounds, truth.is_none() || f.maybe_left) {
                break;
            }
            let flow = match truth {
                Some(_) => self.block(body, f),
                None => self.fork(&[(&[], body), (&[], &[])], 0, f),
            };
            match flow {
                Flow::Break => break,
                Flow::Return => return Flow::Return,
                _ => {}
            }
        }
        f.maybe_left = outer;
        Flow::Next
    }

    fn for_loop(&mut self, name: &Name, list: &Val, body: &[Stmt], f: &mut Frame) -> Flow {
        let outer = std::mem::replace(&mut f.maybe_left, false);
        let slot = Slot::Local(f.locals.clone(), name.clone());
        let (mut items, mut sure) = self.items(list);
        if self.both && items.is_empty() {
            (items, sure) = (vec![Val::unknown(0)], false);
        }
        let mut rounds = 0;
        for item in items {
            if self.enough(&mut rounds, false) {
                break;
            }
            self.put(slot.clone(), item);
            let flow = match sure {
                true => self.block(body, f),
                false => self.fork(&[(&[], body), (&[], &[])], 0, f),
            };
            match flow {
                Flow::Break => break,
                Flow::Return => return Flow::Return,
                _ => {}
            }
        }
        f.maybe_left = outer;
        Flow::Next
    }

    /// Counts the rounds of a loop, and ends those that would go on for too long.
    fn enough(&mut self, rounds: &mut usize, unknown: bool) -> bool {
        *rounds += 1;
        self.steps += 1;
        let limit = match unknown {
            _ if self.hurry() => 2,
            true => ROUNDS,
            false => MAX_ITEMS,
        };
        *rounds > limit || self.over()
    }

    /// What a loop goes through, and whether it is sure to.
    fn items(&mut self, list: &Val) -> (Vec<Val>, bool) {
        let from = list.from;
        let items = match &list.v {
            V::Array(a) => a
                .borrow()
                .iter()
                .map(|v| v.clone().and_from(from).not_cut())
                .collect(),
            V::Dict(d) => d
                .borrow()
                .iter()
                .map(|(k, _)| k.clone().and_from(from))
                .collect(),
            V::Int(n) => (0..(*n).clamp(0, MAX_ITEMS as i64)).map(Val::int).collect(),
            V::Text(t) => t
                .chars()
                .map(|c| Val::text(c.encode_utf8(&mut [0; 4])).and_from(from))
                .collect(),
            V::Any(_) => {
                let all: Vec<_> = list
                    .each()
                    .iter()
                    .flat_map(|l| self.items(l).0)
                    .take(2000)
                    .collect();
                return (all, false);
            }
            V::Null | V::Bool(_) => Vec::new(),
            _ => return (vec![Val::unknown(list.all_from()); ROUNDS / 2], false),
        };
        self.room(items.len() * 32);
        (items, true)
    }

    fn assign(&mut self, target: &Expr, value: Val, f: &mut Frame) {
        match &target.kind {
            Is::Name(name) => {
                if f.locals.borrow().contains_key(name) {
                    self.put(Slot::Local(f.locals.clone(), name.clone()), value);
                    return;
                }
                let mut def = Some(f.def.clone());
                while let Some(d) = def {
                    if d.shared.get(name).is_some() {
                        self.put(Slot::Field(d.shared.clone(), name.clone()), value);
                        return;
                    }
                    def = d.base.clone().or_else(|| d.outer.clone());
                }
                if let Some(this) = f.this.clone() {
                    self.member_set(&Val::new(V::Object(this)), name, value);
                }
            }
            Is::Member(object, name) => {
                let object = self.holder(object, f);
                self.member_set(&object, name, value);
            }
            Is::Index(object, key) => {
                let holder = self.eval(object, f);
                let key = self.eval(key, f);
                // A text is changed by making a new one.
                match self.text_with(&holder, &key, &value) {
                    Some(new) => self.assign(object, new, f),
                    None => self.index_set(&holder, &key, value),
                }
            }
            _ => {}
        }
    }

    pub fn member_set(&mut self, object: &Val, name: &str, value: Val) {
        if name == "secret" && !matches!(object.v, V::Any(_)) {
            self.hides(object, &value);
        }
        match &object.v {
            V::Object(o) => {
                if self.accessed(o, name, Some(&value)).is_some() {
                    return;
                }
                let own = |d: &Rc<Def>| self.has_var(d, name);
                if !super::doors::SHOWN.contains(&name) && !o.def.as_ref().is_some_and(own) {
                    self.drifts(&value);
                }
                self.property_set(o, name, &value);
                self.set_field(o, name, value);
            }
            V::Script(d) => {
                if name == "source_code" {
                    self.new_code(&d.shared, &value);
                }
                self.set_field(&d.shared.clone(), name, value);
            }
            V::Dict(_) => self.index_set(object, &Val::text(name), value),
            V::Any(_) => {
                for o in object.each() {
                    self.member_set(&o, name, value.clone());
                }
            }
            _ if name == "source_code" => _ = self.run_code(&value),
            _ => {
                if super::doors::SHOWN.contains(&name) {
                    self.shows(&value);
                } else {
                    self.drifts(&value);
                }
                self.call_later(&[value], object.from)
            }
        }
    }

    /// Whether the mod's own script has this variable, and not only the class it builds on.
    fn has_var(&self, def: &Rc<Def>, name: &str) -> bool {
        let mut def = Some(def.clone());
        while let Some(d) = def {
            if d.class.vars.iter().any(|(n, _)| **n == *name) {
                return true;
            }
            def = d.base.clone();
        }
        false
    }

    /// `text[key] = value`. `None` if that isn't a text.
    fn text_with(&mut self, text: &Val, key: &Val, value: &Val) -> Option<Val> {
        let is_text = |v: &Val| matches!(v.v, V::Text(_));
        if !text.each().iter().any(is_text) {
            return None;
        }
        let from = text.all_from() | key.from | value.all_from();
        let (V::Text(t), V::Int(at)) = (&text.v, &key.v) else {
            return Some(Val::unknown(from | LOST));
        };
        let new = match &value.v {
            V::Text(n) => n.chars().next(),
            V::Int(n) => char::from_u32(*n as u32),
            _ => None,
        };
        let mut all: Vec<char> = t.chars().collect();
        self.room(all.len() * 4);
        let at = if *at < 0 { all.len() as i64 + at } else { *at };
        match (all.get_mut(at as usize), new) {
            (Some(c), Some(new)) => *c = new,
            _ => return Some(Val::unknown(from | LOST)),
        }
        Some(Val::text(&all.into_iter().collect::<String>()).and_from(from))
    }

    pub fn index_set(&mut self, object: &Val, key: &Val, mut value: Val) {
        let unsure = self.unsure();
        if self.miscounted > 0 && matches!(value.v, V::Int(_) | V::Float(_)) {
            value.from |= CUT;
        }
        match &object.v {
            // Nobody knows which one it takes the place of.
            V::Array(a) if self.is_cut(object) => {
                self.steps += 1;
                if a.borrow().len() < MAX_ITEMS {
                    a.borrow_mut().push(value);
                }
            }
            V::Array(a) => {
                let mut a = a.borrow_mut();
                let at = match key.v {
                    V::Int(n) if n < 0 => a.len().wrapping_sub(n.unsigned_abs() as usize),
                    V::Int(n) => n as usize,
                    _ => 0,
                };
                let sure = !unsure && matches!(key.v, V::Int(_));
                if let Some(old) = a.get_mut(at) {
                    *old = if sure {
                        value
                    } else {
                        join([old.clone(), value])
                    };
                }
            }
            V::Dict(d) => {
                self.steps += d.borrow().len() as u64 / 4;
                let mut d = d.borrow_mut();
                // Keys nobody knows share one place.
                match d
                    .iter()
                    .position(|(k, _)| k.same(key) == Some(true) || k.twin(key))
                {
                    Some(i) if unsure || matches!(key.v, V::Unknown | V::Any(_)) => {
                        d[i].1 = join([d[i].1.clone(), value])
                    }
                    Some(i) => d[i].1 = value,
                    None if d.len() < MAX_ITEMS => d.push((key.clone(), value)),
                    None => {}
                }
            }
            V::Any(_) => {
                for o in object.each() {
                    self.index_set(&o, key, value.clone());
                }
            }
            _ => match &key.v {
                V::Text(name) => self.member_set(object, name, value),
                _ => self.drifts(&value),
            },
        }
    }

    /// One value that could be any of a list in which nobody knows the places.
    pub fn any_of(&mut self, all: &[Val]) -> Val {
        let rest = Val::unknown(if all.len() > LONG_TEXTS { LOST } else { 0 });
        let some = all.iter().take(LONG_TEXTS);
        let any = join(some.map(|v| v.clone().not_cut()).chain([rest]));
        // Some are left out, so nobody would follow what happens to those that lead out of the game.
        if any.each().iter().any(|v| v.from & TOO_MANY != 0) {
            self.steps += all.len() as u64 / 4;
            let of_use = |v: &&Val| v.is_callable() || matches!(v.v, V::Any(_) | V::Native(_));
            let few: Vec<Val> = all.iter().filter(of_use).cloned().collect();
            self.call_later(&few, 0);
            let out = |v: &Val| matches!(&v.v, V::Native(c) if OUTSIDE.contains(&&**c));
            if few.iter().flat_map(Val::each).any(|v| out(&v)) {
                self.ask(Kind::Hidden, String::new());
            }
        }
        any
    }

    pub fn index(&mut self, object: &Val, key: &Val) -> Val {
        let from = object.from | key.from;
        self.steps += weight(key);
        let value = match (&object.v, &key.v) {
            (V::Any(_), _) => join(object.each().iter().map(|o| self.index(o, key))),
            (_, V::Any(_)) => join(key.each().iter().map(|k| self.index(object, k))),
            (V::Array(a), _) if self.is_cut(object) => self.any_of(&a.borrow()),
            (V::Array(a), V::Int(n)) => {
                let a = a.borrow();
                let at = if *n < 0 { a.len() as i64 + n } else { *n };
                a.get(at as usize).cloned().unwrap_or(Val::unknown(0))
            }
            (V::Text(t), V::Int(n)) => {
                self.steps += t.len() as u64 / 64;
                let at = if *n < 0 {
                    t.chars().count() as i64 + n
                } else {
                    *n
                };
                match t.chars().nth(at as usize) {
                    Some(c) => Val::text(c.encode_utf8(&mut [0; 4])),
                    None => Val::unknown(0),
                }
            }
            (V::Dict(d), k) if !matches!(k, V::Unknown) => {
                self.steps += d.borrow().len() as u64 / 4;
                let d = d.borrow();
                let known = d.iter().find(|(k, _)| k.same(key) == Some(true));
                // It may be under a key we don't know.
                let maybe = d.iter().filter(|(k, _)| k.same(key).is_none());
                match known {
                    Some((_, v)) => v.clone(),
                    None => join(maybe.map(|(_, v)| v.clone()).chain([Val::unknown(0)])),
                }
            }
            // Any of them, if there are few.
            (V::Array(a), _) => join(a.borrow().iter().take(24).cloned().chain([Val::unknown(0)])),
            (V::Dict(d), _) => join(
                d.borrow()
                    .iter()
                    .take(24)
                    .map(|(_, v)| v.clone())
                    .chain([Val::unknown(0)]),
            ),
            (_, V::Text(name)) => self.member(object, name),
            _ => Val::unknown(object.all_from()),
        };
        value.and_from(from)
    }

    pub fn eval(&mut self, e: &Expr, f: &mut Frame) -> Val {
        self.steps += 1 + work();
        if self.nest > MAX_NEST || self.over() {
            return Val::unknown(0);
        }
        self.nest += 1;
        let value = self.value(e, f);
        self.nest -= 1;
        value
    }

    /// What stands before a dot.
    fn holder(&mut self, e: &Expr, f: &mut Frame) -> Val {
        match &e.kind {
            Is::Name(n) => {
                self.steps += 1;
                self.name(n, f)
            }
            _ => self.eval(e, f),
        }
    }

    fn all(&mut self, list: &[Expr], f: &mut Frame) -> Vec<Val> {
        list.iter().map(|e| self.eval(e, f)).collect()
    }

    fn value(&mut self, e: &Expr, f: &mut Frame) -> Val {
        match &e.kind {
            Is::Unknown => Val::unknown(0),
            Is::Null => Val::null(),
            Is::Bool(b) => Val::bool(*b),
            Is::Int(n) => Val::int(*n),
            Is::Float(n) => Val::new(V::Float(*n)),
            Is::Text(t) => Val::new(V::Text(t.clone())),
            Is::Name(n) => {
                let v = self.name(n, f);
                // Not to call something of it, but to hand it on under another name.
                if matches!(&v.v, V::Native(c) if matches!(&**c, "OS" | "ClassDB")) {
                    self.at(e.line, f);
                    self.ask(Kind::Hidden, String::new());
                }
                v
            }
            Is::Array(items) => {
                let items = self.all(items, f);
                Val::array(items)
            }
            Is::Dict(pairs) => {
                let pairs = pairs
                    .iter()
                    .map(|(k, v)| (self.eval(k, f), self.eval(v, f)));
                Val::dict(pairs.collect())
            }
            Is::Unary(sign, inner) => {
                let v = self.eval(inner, f);
                match (*sign, &v.v) {
                    ("await", _) => self.awaited(v),
                    ("not", _) => match v.truth() {
                        Some(t) => Val::bool(!t),
                        None => Val::unknown(v.from),
                    },
                    ("+", _) => v,
                    ("-", V::Int(n)) => Val::int(n.wrapping_neg()).and_from(v.from),
                    ("-", V::Float(n)) => Val::new(V::Float(-n)).and_from(v.from),
                    ("~", V::Int(n)) => Val::int(!n).and_from(v.from),
                    ("-" | "~", V::Any(_)) => {
                        let one = |x: Val| match (*sign, x.v) {
                            ("-", V::Int(n)) => Val::int(n.wrapping_neg()),
                            ("~", V::Int(n)) => Val::int(!n),
                            _ => Val::unknown(x.from),
                        };
                        join(v.each().into_iter().map(one))
                    }
                    _ => Val::unknown(v.from),
                }
            }
            Is::Binary("and", a, b) => {
                let a = self.eval(a, f);
                match self.truth(&a) {
                    Some(false) => Val::bool(false),
                    truth => {
                        let b = self.eval(b, f);
                        match (truth, b.truth()) {
                            (Some(true), Some(b)) => Val::bool(b),
                            (_, Some(false)) => Val::bool(false),
                            _ => Val::unknown(a.from | b.from),
                        }
                    }
                }
            }
            Is::Binary("or", a, b) => {
                let a = self.eval(a, f);
                match self.truth(&a) {
                    Some(true) => Val::bool(true),
                    truth => {
                        let b = self.eval(b, f);
                        match (truth, b.truth()) {
                            (Some(false), Some(b)) => Val::bool(b),
                            (_, Some(true)) => Val::bool(true),
                            _ => Val::unknown(a.from | b.from),
                        }
                    }
                }
            }
            Is::Binary(sign, a, b) => {
                let a = self.eval(a, f);
                let b = self.eval(b, f);
                self.sum(sign, &a, &b)
            }
            Is::Either(parts) => {
                let [then, condition, other] = &**parts;
                let condition = self.eval(condition, f);
                match self.truth(&condition) {
                    Some(true) => self.eval(then, f),
                    Some(false) => self.eval(other, f),
                    None => {
                        let a = self.eval(then, f);
                        join([a, self.eval(other, f)])
                    }
                }
            }
            Is::Member(object, name) => {
                let object = self.holder(object, f);
                self.at(e.line, f);
                self.steps += weight(&object);
                self.member(&object, name)
            }
            Is::Index(object, key) => {
                let object = self.eval(object, f);
                let key = self.eval(key, f);
                self.index(&object, &key)
            }
            Is::Lambda(func) => {
                let lambda = Lambda {
                    func: func.clone(),
                    locals: f.locals.borrow().clone(),
                    this: f.this.clone(),
                    def: f.def.clone(),
                };
                self.steps += lambda.locals.len() as u64 / 4;
                Val::new(V::Lambda(Rc::new(lambda)))
            }
            Is::Super(name, args) => {
                let args = self.all(args, f);
                let name = name.clone().unwrap_or_else(|| "_init".into());
                self.at(e.line, f);
                match f.def.base.clone().and_then(|b| find_func(&b, &name)) {
                    Some((func, owner)) => self.call(&func, &owner, f.this.clone(), args, None),
                    None => match &f.this {
                        Some(this) => {
                            self.natively(&Val::new(V::Object(this.clone())), &name, args)
                        }
                        None => Val::unknown(0),
                    },
                }
            }
            Is::Call(callee, args) => match &callee.kind {
                Is::Name(name) => {
                    let args = self.all(args, f);
                    self.at(e.line, f);
                    self.function(name, args, f)
                }
                Is::Member(object, name) => {
                    let object = self.holder(object, f);
                    let args = self.all(args, f);
                    self.at(e.line, f);
                    self.method(&object, name, args)
                }
                _ => {
                    let callee = self.eval(callee, f);
                    let args = self.all(args, f);
                    self.at(e.line, f);
                    self.call_value(&callee, args)
                }
            },
        }
    }

    fn name(&mut self, name: &Name, f: &mut Frame) -> Val {
        if let Some(v) = f.locals.borrow().get(name) {
            return v.clone();
        }
        if &**name == "self" {
            let this = f.this.clone();
            return this.map_or(Val::unknown(0), |o| Val::new(V::Object(o)));
        }
        if let Some(this) = f.this.clone() {
            if let Some(v) = self.accessed(&this, name, None) {
                return v;
            }
            if let Some(v) = this.get(name) {
                return v;
            }
        }
        let mut def = Some(f.def.clone());
        while let Some(d) = def {
            if let Some(v) = self.of_class(&d, name) {
                return v;
            }
            if let Some(v) = self.signal(&d, name) {
                return v;
            }
            if d.funcs.contains_key(name) {
                let on = match &f.this {
                    Some(this) => V::Object(this.clone()),
                    None => V::Script(d.clone()),
                };
                return Val::new(V::Method(Rc::new((Val::new(on), name.clone()))));
            }
            def = d.outer.clone();
        }
        if let Some(d) = self.named.get(name) {
            return Val::new(V::Script(d.clone()));
        }
        if name.contains(GAP) {
            return Val::unknown(0);
        }
        // Classes have a small letter in their name, constants don't. `OS` and `IP` have none.
        let mut letters = name.chars();
        let class = letters.next().is_some_and(char::is_uppercase)
            && (letters.any(char::is_lowercase)
                || matches!(&**name, "OS" | "IP" | "UPNP" | "JSON"));
        if class {
            return Val::new(V::Native(name.clone()));
        }
        // A property or function of the class it builds on.
        if let Some(this) = &f.this {
            let this = Val::new(V::Object(this.clone()));
            return self.member(&this, name);
        }
        Val::unknown(0)
    }

    /// Calls the function that a variable has for being read, or for being changed to `value`.
    pub fn accessed(&mut self, this: &Rc<Object>, name: &str, value: Option<&Val>) -> Option<Val> {
        let mut def = this.def.clone();
        while let Some(d) = def {
            let fits = |a: &&(Name, bool, Name)| *a.0 == *name && a.1 == value.is_none();
            if let Some((_, _, func)) = d.class.accessors.iter().find(fits) {
                let (func, owner) = find_func(&d, func)?;
                // In there, the variable is only a variable.
                let key = Rc::as_ptr(&func) as usize;
                if self.inside.contains(&key) || self.inside.len() > 20 {
                    return None;
                }
                self.inside.push(key);
                let args = value.into_iter().cloned().collect();
                let result = self.call(&func, &owner, Some(this.clone()), args, None);
                self.inside.pop();
                return Some(result);
            }
            def = d.base.clone();
        }
        None
    }

    /// A signal of the mod's own. All objects of its class share one here.
    pub fn signal(&mut self, def: &Rc<Def>, name: &str) -> Option<Val> {
        let mut def = Some(def.clone());
        while let Some(d) = def {
            if d.class.signals.iter().any(|s| **s == *name) {
                let key = format!("~signal {name}");
                if let Some(v) = d.shared.get(&key) {
                    return Some(v);
                }
                let made = Val::new(V::Object(self.object(None, "Signal".into())));
                // Not in the log, because it doesn't matter who asked for it first.
                Slot::Field(d.shared.clone(), key.into()).put(Some(made.clone()));
                return Some(made);
            }
            def = d.base.clone();
        }
        None
    }

    /// What a class itself holds, with the ones it builds on.
    pub fn of_class(&mut self, def: &Rc<Def>, name: &str) -> Option<Val> {
        let mut def = Some(def.clone());
        while let Some(d) = def {
            if let Some(v) = d.shared.get(name) {
                return Some(v);
            }
            if let Some(inner) = d.inner.borrow().get(name) {
                return Some(Val::new(V::Script(inner.clone())));
            }
            // Not made yet, because a constant above it needs it or another script asks.
            let missing = |n: &Name| **n == *name && d.class.shared.contains(n);
            if let Some((n, value)) = d.class.vars.iter().find(|(n, _)| missing(n)) {
                // Before its value is known, in case that needs it too.
                self.put(Slot::Field(d.shared.clone(), n.clone()), Val::unknown(0));
                let mut frame = self.frame(&d, None);
                let value = value
                    .as_ref()
                    .map_or(Val::null(), |e| self.eval(e, &mut frame));
                self.put(Slot::Field(d.shared.clone(), n.clone()), value.clone());
                return Some(value);
            }
            def = d.base.clone();
        }
        None
    }

    /// A call without anything in front of it.
    fn function(&mut self, name: &Name, args: Vec<Val>, f: &mut Frame) -> Val {
        let mut def = Some(f.def.clone());
        // The object can be of a class that builds on this one.
        if let Some(Object { def: Some(d), .. }) = f.this.as_deref() {
            if let Some((func, owner)) = find_func(d, name) {
                return self.call(&func, &owner, f.this.clone(), args, None);
            }
        }
        while let Some(d) = def {
            if let Some((func, owner)) = find_func(&d, name) {
                return self.call(&func, &owner, f.this.clone(), args, None);
            }
            def = d.outer.clone();
        }
        self.steps += args.iter().map(weight).sum::<u64>();
        if let Some(v) = self.global(name, &args) {
            return v;
        }
        match &f.this {
            Some(this) => self.natively(&Val::new(V::Object(this.clone())), name, args),
            None => {
                let from = args.iter().fold(0, |f, a| f | a.all_from());
                args.iter().for_each(|a| self.drifts(a));
                self.call_later(&args, 0);
                Val::unknown(from)
            }
        }
    }

    /// Calls a function of an object, whichever way it is written.
    pub fn method(&mut self, object: &Val, name: &str, args: Vec<Val>) -> Val {
        self.steps += 1 + weight(object) + args.iter().map(weight).sum::<u64>();
        if self.nest > MAX_NEST || self.over() {
            return Val::unknown(0);
        }
        self.nest += 1;
        let value = match &object.v {
            V::Any(all) => {
                let all: Vec<_> = all
                    .iter()
                    .map(|o| o.clone().and_from(object.from))
                    .collect();
                join(all.iter().map(|o| self.method(o, name, args.clone())))
            }
            V::Object(o) => match o.def.as_ref().and_then(|d| find_func(d, name)) {
                Some((func, owner)) => self.call(&func, &owner, Some(o.clone()), args, None),
                None => self.natively(object, name, args),
            },
            V::Script(d) => match find_func(d, name) {
                _ if name == "new" => self.make(&d.clone(), args),
                Some((func, owner)) => self.call(&func, &owner, None, args, None),
                None => self.natively(object, name, args),
            },
            _ => self.natively(object, name, args),
        };
        self.nest -= 1;
        value
    }

    /// Something of the mod's, handed on in a way we can't follow, goes to the functions of
    /// that name.
    pub fn hand_on(&mut self, name: &str, args: &[Val]) {
        let dull = |a: &Val| {
            matches!(
                a.v,
                V::Unknown | V::Null | V::Bool(_) | V::Int(_) | V::Float(_)
            ) && a.from & ORIGIN == 0
        };
        if args.iter().all(dull) {
            return;
        }
        let known = self.by_func.get(name).cloned().unwrap_or_default();
        if known.is_empty() || known.len() > 3 {
            return;
        }
        let everywhere = args.iter().any(|a| a.all_from() & ORIGIN != 0);
        for def in known {
            if let Some((func, owner)) = find_func(&def, name) {
                // Most functions do nothing for which it matters what exactly they get.
                let key = Rc::as_ptr(&func) as usize;
                let mut args = args.to_vec();
                if !everywhere {
                    if !self.missing.contains(&key) {
                        continue;
                    }
                    let times = self.handed.entry(key).or_default();
                    *times += 1;
                    if *times >= MAX_HANDED {
                        args.iter().flat_map(Val::each).for_each(|a| drop_text(&a));
                        if *times > MAX_HANDED {
                            continue;
                        }
                        // Once more, for all that would still come.
                        args.fill(Val::unknown(TOO_MANY));
                    }
                }
                let object = self.main_object(&def);
                self.call(&func, &owner, Some(object), args, None);
            }
        }
    }

    /// Evaluates a text as an expression that knows these names.
    pub fn expression(&mut self, text: &str, names: &[(Name, Val)]) -> Val {
        let Some(e) = read::expression(text) else {
            return Val::unknown(0);
        };
        let def = Def {
            shared: Object::new(None, "".into()),
            inner: Default::default(),
            file: self.file.clone(),
            outer: None,
            base: None,
            native: "RefCounted".into(),
            funcs: HashMap::new(),
            built: self.inside_built + 1,
            class: Rc::default(),
        };
        let mut frame = self.frame(&Rc::new(def), None);
        frame.locals.borrow_mut().extend(names.iter().cloned());
        self.inside_built += 1;
        let value = self.eval(&e, &mut frame);
        self.inside_built -= 1;
        value
    }
}

/// Steps for handling a value, which grow with its size. That is little next to going through all
/// of it, because most functions don't. `MAX_TIME` is there for those that do.
pub fn weight(v: &Val) -> u64 {
    let one = |v: &Val| match &v.v {
        V::Text(t) => t.len() / 1024,
        V::Array(a) => a.borrow().len() / 64,
        V::Dict(d) => d.borrow().len() / 32,
        _ => 0,
    };
    match &v.v {
        V::Any(all) => all.iter().map(one).sum::<usize>() as u64,
        _ => one(v) as u64,
    }
}

pub fn find_func(def: &Rc<Def>, name: &str) -> Option<(Rc<Func>, Rc<Def>)> {
    let mut def = Some(def);
    while let Some(d) = def {
        if let Some(f) = d.funcs.get(name) {
            return Some((f.clone(), d.clone()));
        }
        def = d.base.as_ref();
    }
    None
}

fn find_class(def: &Rc<Def>, name: &str) -> Option<Rc<Def>> {
    let mut def = Some(def);
    while let Some(d) = def {
        if let Some(c) = d.inner.borrow().get(name) {
            return Some(c.clone());
        }
        def = d.outer.as_ref();
    }
    None
}
