//! What the variables of a rehearsal can hold.

use super::read::{Class, Func, GAP};
use super::Name;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// Where something came from, one bit each.
pub type From = u8;
pub const FILES: From = 1;
pub const NET: From = 2;
pub const CLIPBOARD: From = 4;
pub const SCREEN: From = 8;
pub const PERSON: From = 16;
/// A file of the mod's own that nobody here can read, such as a picture.
pub const SEALED: From = 32;

/// How many different values are kept for one variable.
const MAX_CHOICES: usize = 12;
pub const MAX_TEXT: usize = 2 * 1024 * 1024;
pub const MAX_ITEMS: usize = 200_000;

#[derive(Clone)]
pub struct Val {
    pub v: V,
    pub from: From,
}

pub type Items = Rc<RefCell<Vec<Val>>>;
pub type Pairs = Rc<RefCell<Vec<(Val, Val)>>>;

#[derive(Clone)]
pub enum V {
    Unknown,
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(Name),
    /// Also stands for packed ones, such as bytes.
    Array(Items),
    Dict(Pairs),
    /// One of Godot's classes, or the only object of it, such as `OS`.
    Native(Name),
    Script(Rc<Def>),
    Object(Rc<Object>),
    /// A function of an object, as a value.
    Method(Rc<(Val, Name)>),
    Lambda(Rc<Lambda>),
    /// A callable with more values for the end of its call.
    Bound(Rc<(Val, Vec<Val>)>),
    /// One of these. Never nested.
    Any(Rc<Vec<Val>>),
}

/// A class from a script.
pub struct Def {
    pub class: Rc<Class>,
    pub file: Name,
    pub outer: Option<Rc<Def>>,
    pub base: Option<Rc<Def>>,
    /// The class of Godot's that it builds on.
    pub native: Name,
    pub funcs: HashMap<Name, Rc<Func>>,
    /// Holds the variables that all its objects share.
    pub shared: Rc<Object>,
    pub inner: RefCell<HashMap<Name, Rc<Def>>>,
    /// How often code built code to get here.
    pub built: usize,
}

pub struct Object {
    pub def: Option<Rc<Def>>,
    pub native: Name,
    pub fields: RefCell<HashMap<Name, Val>>,
}

pub type Locals = Rc<RefCell<HashMap<Name, Val>>>;

pub struct Lambda {
    pub func: Rc<Func>,
    pub locals: HashMap<Name, Val>,
    pub this: Option<Rc<Object>>,
    pub def: Rc<Def>,
}

impl Object {
    pub fn new(def: Option<Rc<Def>>, native: Name) -> Rc<Object> {
        Rc::new(Object {
            def,
            native,
            fields: RefCell::default(),
        })
    }

    pub fn get(&self, name: &str) -> Option<Val> {
        self.fields.borrow().get(name).cloned()
    }
}

impl Val {
    pub fn new(v: V) -> Val {
        Val { v, from: 0 }
    }

    pub fn unknown(from: From) -> Val {
        Val {
            v: V::Unknown,
            from,
        }
    }

    pub fn null() -> Val {
        Val::new(V::Null)
    }

    pub fn int(n: i64) -> Val {
        Val::new(V::Int(n))
    }

    pub fn bool(b: bool) -> Val {
        Val::new(V::Bool(b))
    }

    pub fn text(t: &str) -> Val {
        Val::new(V::Text(t.into()))
    }

    pub fn array(items: Vec<Val>) -> Val {
        match items.len() > MAX_ITEMS {
            true => Val::unknown(items.iter().fold(0, |f, v| f | v.from)),
            false => Val::new(V::Array(Rc::new(RefCell::new(items)))),
        }
    }

    pub fn dict(pairs: Vec<(Val, Val)>) -> Val {
        Val::new(V::Dict(Rc::new(RefCell::new(pairs))))
    }

    pub fn and_from(mut self, from: From) -> Val {
        self.from |= from;
        self
    }

    /// Everything this could be.
    pub fn each(&self) -> Vec<Val> {
        match &self.v {
            V::Any(all) => all.iter().map(|v| v.clone().and_from(self.from)).collect(),
            _ => vec![self.clone()],
        }
    }

    fn ways(&self) -> &[Val] {
        match &self.v {
            V::Any(all) => all,
            _ => std::slice::from_ref(self),
        }
    }

    pub fn is_callable(&self) -> bool {
        matches!(self.v, V::Method(_) | V::Lambda(_) | V::Bound(_))
    }

    /// Where this and everything in it came from.
    pub fn all_from(&self) -> From {
        let mut left: u64 = 5000;
        fn go(v: &Val, depth: usize, left: &mut u64) -> From {
            if depth > 8 || *left == 0 {
                return v.from;
            }
            *left -= 1;
            v.from
                | match &v.v {
                    V::Array(a) => a.borrow().iter().fold(0, |f, v| f | go(v, depth + 1, left)),
                    V::Dict(d) => d.borrow().iter().fold(0, |f, (k, v)| {
                        f | go(k, depth + 1, left) | go(v, depth + 1, left)
                    }),
                    V::Any(all) => all.iter().fold(0, |f, v| f | go(v, depth + 1, left)),
                    V::Bound(b) => b.1.iter().fold(0, |f, v| f | go(v, depth + 1, left)),
                    _ => 0,
                }
        }
        let from = go(self, 0, &mut left);
        WORK.set(WORK.get() + (5000 - left) / 4);
        from
    }

    /// `None` if it could be either.
    pub fn truth(&self) -> Option<bool> {
        Some(match &self.v {
            V::Unknown | V::Native(_) => return None,
            V::Null => false,
            V::Bool(b) => *b,
            V::Int(n) => *n != 0,
            V::Float(n) => *n != 0.0,
            V::Text(t) if t.contains(GAP) => return None,
            V::Text(t) => !t.is_empty(),
            V::Array(a) => !a.borrow().is_empty(),
            V::Dict(d) => !d.borrow().is_empty(),
            V::Any(all) => {
                let mut truths = all.iter().map(Val::truth);
                let first = truths.next()??;
                return truths.all(|t| t == Some(first)).then_some(first);
            }
            // Things from the game may be missing.
            V::Script(_) | V::Lambda(_) | V::Method(_) | V::Bound(_) => true,
            V::Object(_) => return None,
        })
    }

    /// Whether two values are the same. `None` if nobody can tell.
    pub fn same(&self, other: &Val) -> Option<bool> {
        Some(match (&self.v, &other.v) {
            (V::Any(_), _) | (_, V::Any(_)) => {
                let (a, b) = (self.ways(), other.ways());
                WORK.set(WORK.get() + (a.len() * b.len()) as u64);
                let possible = a.iter().any(|a| b.iter().any(|b| a.same(b) != Some(false)));
                return if possible { None } else { Some(false) };
            }
            (V::Null, V::Null) => true,
            (V::Bool(a), V::Bool(b)) => a == b,
            (V::Int(a), V::Int(b)) => a == b,
            (V::Float(a), V::Float(b)) => a == b,
            (V::Int(a), V::Float(b)) | (V::Float(b), V::Int(a)) => *a as f64 == *b,
            (V::Text(a), V::Text(b)) if !a.contains(GAP) && !b.contains(GAP) => a == b,
            (V::Null, V::Text(_) | V::Int(_) | V::Bool(_) | V::Array(_) | V::Dict(_))
            | (V::Text(_) | V::Int(_) | V::Bool(_) | V::Array(_) | V::Dict(_), V::Null)
            | (V::Text(_), V::Int(_))
            | (V::Int(_), V::Text(_)) => false,
            _ => return None,
        })
    }

    /// Whether both are the very same thing, so that one is enough.
    pub fn twin(&self, other: &Val) -> bool {
        self.from == other.from
            && match (&self.v, &other.v) {
                (V::Unknown, V::Unknown) => true,
                (V::Any(a), V::Any(b)) => Rc::ptr_eq(a, b),
                (V::Text(a), V::Text(b)) => a == b,
                (V::Array(a), V::Array(b)) => Rc::ptr_eq(a, b),
                (V::Dict(a), V::Dict(b)) => Rc::ptr_eq(a, b),
                (V::Native(a), V::Native(b)) => a == b,
                (V::Script(a), V::Script(b)) => Rc::ptr_eq(a, b),
                (V::Object(a), V::Object(b)) => Rc::ptr_eq(a, b),
                (V::Lambda(a), V::Lambda(b)) => Rc::ptr_eq(&a.func, &b.func),
                (V::Method(a), V::Method(b)) => a.1 == b.1 && plain_twin(&a.0, &b.0),
                (V::Null | V::Bool(_) | V::Int(_) | V::Float(_), _) => {
                    std::mem::discriminant(&self.v) == std::mem::discriminant(&other.v)
                        && self.same(other) == Some(true)
                }
                _ => false,
            }
    }
}

/// Functions of functions could go on forever, so those are only the same if they are one.
fn plain_twin(a: &Val, b: &Val) -> bool {
    match (&a.v, &b.v) {
        (V::Method(a), V::Method(b)) => Rc::ptr_eq(a, b),
        _ => a.twin(b),
    }
}

thread_local! {
    /// How much was compared to join values, which counts as work too.
    static WORK: Cell<u64> = const { Cell::new(0) };
}

pub fn work() -> u64 {
    WORK.take()
}

/// One value that could be any of these.
pub fn join(all: impl IntoIterator<Item = Val>) -> Val {
    let mut all = all.into_iter().peekable();
    // Mostly they are all the same one.
    let Some(first) = all.next() else {
        return Val::null();
    };
    while all.next_if(|v| v.twin(&first)).is_some() {}
    if all.peek().is_none() {
        return first;
    }
    let all = [first].into_iter().chain(all);
    let mut out: Vec<Val> = Vec::new();
    let mut dropped = None;
    for v in all.into_iter().flat_map(|v| v.each()) {
        WORK.set(WORK.get() + 1 + out.len() as u64 / 4);
        if out.iter().any(|o| o.twin(&v)) {
            continue;
        }
        match out.len() < MAX_CHOICES {
            true => out.push(v),
            false => dropped = Some(dropped.unwrap_or(0) | v.from),
        }
    }
    if let Some(from) = dropped {
        let last = out.len() - 1;
        out[last] = Val::unknown(from | out[last].from);
    }
    match out.len() {
        0 => Val::null(),
        1 => out.remove(0),
        _ => Val::new(V::Any(Rc::new(out))),
    }
}
