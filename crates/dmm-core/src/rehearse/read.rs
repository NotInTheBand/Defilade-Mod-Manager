//! Reads GDScript into a tree that the rehearsal can walk through. Scripts come from
//! strangers, so nothing here may take long or go deep without a limit.

use std::rc::Rc;

/// Stands for a part of a text that isn't known. It counts as a letter, so that a script with
/// a gap in it can still be read.
pub const GAP: char = '\u{E000}';
/// How deep brackets and blocks may go.
const MAX_DEPTH: usize = 120;
/// How many parts one sum or chain of calls may have.
const MAX_CHAIN: usize = 1500;

pub type Name = Rc<str>;

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Name(Name),
    Text(Name),
    Int(i64),
    Float(f64),
    Sign(&'static str),
}

struct Token {
    tok: Tok,
    line: usize,
    column: usize,
    /// The first in its line, until a statement begins with it. Not if the line before
    /// carries on.
    first: bool,
}

#[derive(Debug)]
pub struct Expr {
    pub line: usize,
    pub kind: Kind,
}

#[derive(Debug)]
pub enum Kind {
    /// Godot knows it, we don't look at it.
    Unknown,
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(Name),
    Name(Name),
    Array(Vec<Expr>),
    Dict(Vec<(Expr, Expr)>),
    Unary(&'static str, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    /// (then, condition, else)
    Either(Box<[Expr; 3]>),
    Call(Box<Expr>, Vec<Expr>),
    /// `super(...)`, or `super.name(...)`.
    Super(Option<Name>, Vec<Expr>),
    Member(Box<Expr>, Name),
    Index(Box<Expr>, Box<Expr>),
    Lambda(Rc<Func>),
}

type Params = Vec<(Name, Option<Expr>)>;

#[derive(Debug)]
pub struct Func {
    pub name: Name,
    pub params: Params,
    /// The last one takes everything that is left, as in `...rest`.
    pub rest: bool,
    pub body: Vec<Stmt>,
}

#[derive(Debug)]
pub struct Stmt {
    pub line: usize,
    pub kind: Do,
}

#[derive(Debug)]
pub enum Do {
    Nothing,
    Expr(Expr),
    Var(Name, Option<Expr>),
    /// The sign is empty for a plain `=`.
    Set(Expr, &'static str, Expr),
    Return(Option<Expr>),
    Break,
    Continue,
    If(Expr, Vec<Stmt>, Vec<Stmt>),
    While(Expr, Vec<Stmt>),
    For(Name, Expr, Vec<Stmt>),
    Match(Expr, Vec<Arm>),
}

#[derive(Debug)]
pub struct Arm {
    /// Values to compare with. `None` fits anything we don't look into.
    pub cases: Vec<Option<Expr>>,
    /// Names the patterns give to parts of the value.
    pub names: Vec<Name>,
    pub when: Option<Expr>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Default)]
pub struct Class {
    pub name: Option<Name>,
    /// A class or the path of a script.
    pub extends: Option<Expr>,
    pub vars: Vec<(Name, Option<Expr>)>,
    pub funcs: Vec<Rc<Func>>,
    pub classes: Vec<Rc<Class>>,
    /// The variables that all objects of the class share, constants among them.
    pub shared: Vec<Name>,
    /// Lines nobody could make sense of.
    pub unread: Vec<usize>,
}

const SIGNS: [&str; 47] = [
    "**=", "<<=", ">>=", "...", "**", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "+=", "-=",
    "*=", "/=", "%=", "&=", "|=", "^=", "->", ":=", "..", "+", "-", "*", "/", "%", "<", ">", "=",
    "!", "&", "|", "^", "~", "(", ")", "[", "]", "{", "}", ",", ":", ";", ".",
];

fn is_word(c: char) -> bool {
    c == '_' || c == GAP || c.is_alphanumeric()
}

fn tokens(text: &str) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    let (mut at, mut line, mut column, mut first) = (0, 1, 0, true);
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        let mut add = |tok, first: &mut bool| {
            out.push(Token {
                tok,
                line,
                column,
                first: *first,
            });
            *first = false;
        };
        match c {
            '\n' => {
                (line, column, first) = (line + 1, 0, true);
                at += 1;
            }
            ' ' => (at, column) = (at + 1, column + usize::from(first)),
            '\t' => (at, column) = (at + 1, column + 4 * usize::from(first)),
            '#' => at += rest.find('\n').unwrap_or(rest.len()),
            '\\' => {
                let after = rest[1..].trim_start_matches([' ', '\t', '\r']);
                at = text.len() - after.len();
                if after.starts_with('\n') {
                    (at, line) = (at + 1, line + 1);
                }
            }
            '"' | '\'' => {
                let (text, used) = quoted(rest, c, false);
                add(Tok::Text(text.into()), &mut first);
                line += rest[..used].matches('\n').count();
                at += used;
            }
            'r' if rest[1..].starts_with(['"', '\'']) => {
                let quote = rest[1..].chars().next().unwrap_or('"');
                let (text, used) = quoted(&rest[1..], quote, true);
                add(Tok::Text(text.into()), &mut first);
                line += rest[1..1 + used].matches('\n').count();
                at += 1 + used;
            }
            '0'..='9' => {
                let (tok, used) = number(rest);
                add(tok, &mut first);
                at += used;
            }
            '.' if rest[1..].starts_with(|c: char| c.is_ascii_digit()) => {
                let (tok, used) = number(rest);
                add(tok, &mut first);
                at += used;
            }
            // A node by its path, as in `$Panel/Label` or `%Label`.
            '$' => {
                let body = &rest[1..];
                if !body.starts_with(['"', '\'']) {
                    at += body
                        .find(|c| !is_word(c) && !"/%".contains(c))
                        .unwrap_or(body.len());
                } else {
                    let quote = body.chars().next().unwrap_or('"');
                    at += quoted(body, quote, false).1;
                }
                at += 1;
                add(Tok::Sign("$"), &mut first);
            }
            '@' => {
                let end = rest[1..].find(|c| !is_word(c));
                at += 1 + end.unwrap_or(rest.len() - 1);
                add(Tok::Sign("@"), &mut first);
            }
            c if is_word(c) => {
                let end = rest.find(|c| !is_word(c)).unwrap_or(rest.len());
                add(Tok::Name(rest[..end].into()), &mut first);
                at += end;
            }
            _ => match SIGNS.iter().find(|s| rest.starts_with(**s)) {
                Some(sign) => {
                    add(Tok::Sign(sign), &mut first);
                    at += sign.len();
                }
                None => at += c.len_utf8(),
            },
        }
    }
    out
}

/// A text in quotes that starts here, and how much of `rest` it takes up.
fn quoted(rest: &str, quote: char, raw: bool) -> (String, usize) {
    let three: String = [quote; 3].iter().collect();
    let close = if rest.starts_with(&three) { 3 } else { 1 };
    let close = &three[..close];
    let mut out = String::new();
    let mut at = close.len();
    while let Some(c) = rest[at..].chars().next() {
        if rest[at..].starts_with(close) {
            return (out, at + close.len());
        }
        at += c.len_utf8();
        if c != '\\' {
            out.push(c);
            continue;
        }
        let Some(next) = rest[at..].chars().next() else {
            break;
        };
        at += next.len_utf8();
        if raw {
            out.extend([c, next]);
            continue;
        }
        let digits = match next {
            'u' => 4,
            'U' => 6,
            '\n' => continue,
            _ => {
                out.push(escaped(next));
                continue;
            }
        };
        let code = rest.get(at..at + digits);
        if let Some(c) = code.and_then(|h| char::from_u32(u32::from_str_radix(h, 16).ok()?)) {
            out.push(c);
            at += digits;
        }
    }
    (out, rest.len())
}

pub fn escaped(c: char) -> char {
    match c {
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        'a' => '\x07',
        'b' => '\x08',
        'f' => '\x0C',
        'v' => '\x0B',
        other => other,
    }
}

fn number(rest: &str) -> (Tok, usize) {
    for (start, base) in [("0x", 16), ("0X", 16), ("0b", 2), ("0B", 2)] {
        if let Some(digits) = rest.strip_prefix(start) {
            let end = digits.find(|c: char| !c.is_ascii_hexdigit() && c != '_');
            let digits = &digits[..end.unwrap_or(digits.len())];
            let value = u64::from_str_radix(&digits.replace('_', ""), base).unwrap_or(0);
            return (Tok::Int(value as i64), 2 + digits.len());
        }
    }
    let mut end = 0;
    let mut float = false;
    let bytes = rest.as_bytes();
    while let Some(&b) = bytes.get(end) {
        let next = bytes.get(end + 1);
        match b {
            b'0'..=b'9' | b'_' => {}
            b'.' if !float && next != Some(&b'.') => float = true,
            b'e' | b'E' if next.is_some_and(|n| n.is_ascii_digit() || b"+-".contains(n)) => {
                float = true;
                end += 1;
            }
            _ => break,
        }
        end += 1;
    }
    let digits = rest[..end].replace('_', "");
    match float {
        false => (Tok::Int(digits.parse().unwrap_or(i64::MAX)), end),
        true => (Tok::Float(digits.parse().unwrap_or(0.0)), end),
    }
}

/// Nothing sensible stands here. The reader goes on with the next line.
struct Lost;
type Read<T> = Result<T, Lost>;

struct Reader {
    tokens: Vec<Token>,
    at: usize,
    /// Inside brackets a new line means nothing.
    open: bool,
    depth: usize,
    /// Where the line of the current statement begins.
    column: usize,
    unread: Vec<usize>,
}

/// Reads a whole script.
pub fn script(text: &str) -> Class {
    let mut r = Reader::new(text);
    let mut class = Class::default();
    r.members(&mut class, 0);
    class.unread = r.unread;
    class
}

/// The scripts inside a scene, a resource, a settings file or an object written as text. They
/// stand there as a property with this name.
pub fn embedded(text: &str) -> Vec<String> {
    const NAME: &str = "script/source";
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(NAME) {
        rest = &rest[at + NAME.len()..];
        let value = rest.trim_start_matches('"').trim_start();
        let Some(value) = value.strip_prefix([':', '=']) else {
            continue;
        };
        let value = value.trim_start().trim_start_matches('&');
        if value.starts_with('"') {
            let (script, used) = quoted(value, '"', false);
            out.push(script);
            rest = &value[used..];
        }
    }
    out
}

/// Reads a single expression, as Godot's `Expression` does.
pub fn expression(text: &str) -> Option<Expr> {
    let mut r = Reader::new(text);
    r.open = true;
    r.expr().ok()
}

impl Reader {
    fn new(text: &str) -> Reader {
        Reader {
            tokens: tokens(text),
            at: 0,
            open: false,
            depth: 0,
            column: 0,
            unread: Vec::new(),
        }
    }

    fn line(&self) -> usize {
        let at = self.at.min(self.tokens.len().saturating_sub(1));
        self.tokens.get(at).map_or(1, |t| t.line)
    }

    /// What comes next in this statement.
    fn peek(&self) -> Option<&Tok> {
        let t = self.tokens.get(self.at)?;
        (self.open || !t.first).then_some(&t.tok)
    }

    fn is(&self, sign: &str) -> bool {
        matches!(self.peek(), Some(Tok::Sign(s)) if *s == sign)
    }

    fn is_name(&self, name: &str) -> bool {
        matches!(self.peek(), Some(Tok::Name(n)) if **n == *name)
    }

    fn eat(&mut self, sign: &str) -> bool {
        let found = self.is(sign);
        self.at += usize::from(found);
        found
    }

    fn eat_name(&mut self, name: &str) -> bool {
        let found = self.is_name(name);
        self.at += usize::from(found);
        found
    }

    fn want(&mut self, sign: &str) -> Read<()> {
        self.eat(sign).then_some(()).ok_or(Lost)
    }

    fn name(&mut self) -> Read<Name> {
        let Some(Tok::Name(n)) = self.peek() else {
            return Err(Lost);
        };
        let n = n.clone();
        self.at += 1;
        Ok(n)
    }

    /// The column of the next line, if a new one starts here.
    fn new_line(&self) -> Option<usize> {
        self.tokens
            .get(self.at)
            .filter(|t| t.first)
            .map(|t| t.column)
    }

    fn skip_line(&mut self) {
        self.at += 1;
        while self.tokens.get(self.at).is_some_and(|t| !t.first) {
            self.at += 1;
        }
    }

    /// Reads with brackets open or closed, and puts that back.
    fn with<T>(&mut self, open: bool, read: impl FnOnce(&mut Reader) -> Read<T>) -> Read<T> {
        let before = std::mem::replace(&mut self.open, open);
        self.depth += 1;
        let result = match self.depth > MAX_DEPTH {
            true => Err(Lost),
            false => read(self),
        };
        self.depth -= 1;
        self.open = before;
        result
    }

    /// Lets a line start here, for the words that begin a statement.
    fn start<T>(&mut self, read: impl FnOnce(&mut Reader) -> Read<T>) -> Read<T> {
        let before = self.column;
        if let Some(t) = self.tokens.get_mut(self.at) {
            if t.first {
                self.column = t.column;
            }
            t.first = false;
        }
        let result = read(self);
        self.column = before;
        result
    }

    /// The members of a class that stand in lines at this column or further in.
    fn members(&mut self, class: &mut Class, column: usize) {
        while let Some(t) = self.tokens.get(self.at) {
            if t.first && t.column < column {
                return;
            }
            let (at, line) = (self.at, t.line);
            if self.start(|r| r.member(class, column)).is_err() {
                self.unread.push(line);
                self.at = self.at.max(at);
                self.skip_line();
            } else if self.at == at {
                self.skip_line();
            }
        }
    }

    fn member(&mut self, class: &mut Class, column: usize) -> Read<()> {
        while self.eat("@") {
            if self.eat("(") {
                self.with(true, |r| r.list(")"))?;
            }
            // On a line of its own.
            if self.new_line().is_some() {
                return Ok(());
            }
        }
        if self.eat(";") {
            return Ok(());
        }
        // Text that nobody uses, often a longer comment.
        if matches!(self.peek(), Some(Tok::Text(_))) {
            self.at += 1;
            return Ok(());
        }
        let word = self.name()?;
        match &*word {
            "static" => {
                let word = self.name()?;
                self.declared(class, &word, true)
            }
            "extends" => {
                class.extends = Some(self.expr()?);
                Ok(())
            }
            "class_name" => {
                class.name = Some(self.name()?);
                if self.eat_name("extends") {
                    class.extends = Some(self.expr()?);
                }
                Ok(())
            }
            "class" => {
                let mut inner = Class {
                    name: Some(self.name()?),
                    ..Class::default()
                };
                if self.eat_name("extends") {
                    inner.extends = Some(self.expr()?);
                }
                self.want(":")?;
                match self.new_line() {
                    Some(c) if c > column => {
                        self.with(false, |r| {
                            r.members(&mut inner, c);
                            Ok(())
                        })?;
                    }
                    Some(_) => {}
                    None => self.member(&mut inner, column + 1)?,
                }
                class.classes.push(Rc::new(inner));
                Ok(())
            }
            "signal" => {
                self.name()?;
                if self.eat("(") {
                    self.with(true, |r| {
                        while !r.eat(")") {
                            if r.at >= r.tokens.len() {
                                return Err(Lost);
                            }
                            r.at += 1;
                        }
                        Ok(())
                    })?;
                }
                Ok(())
            }
            "enum" => self.enumeration(class),
            "pass" => Ok(()),
            _ => self.declared(class, &word, false),
        }
    }

    fn enumeration(&mut self, class: &mut Class) -> Read<()> {
        let name = self.name().ok();
        self.want("{")?;
        let line = self.line();
        let entries = self.with(true, |r| {
            let mut entries: Vec<(Name, Expr)> = Vec::new();
            let mut next = 0;
            while !r.eat("}") {
                let entry = r.name()?;
                let mut value = Expr {
                    line,
                    kind: Kind::Int(next),
                };
                if r.eat("=") {
                    value = r.expr()?;
                }
                next = match value.kind {
                    Kind::Int(n) => n.wrapping_add(1),
                    _ => next + 1,
                };
                entries.push((entry, value));
                if !r.eat(",") && !r.is("}") {
                    return Err(Lost);
                }
            }
            Ok(entries)
        })?;
        class.shared.extend(match &name {
            None => entries.iter().map(|(n, _)| n.clone()).collect(),
            Some(name) => vec![name.clone()],
        });
        match name {
            None => class
                .vars
                .extend(entries.into_iter().map(|(n, v)| (n, Some(v)))),
            Some(name) => {
                let entry = |(n, v)| {
                    (
                        Expr {
                            line,
                            kind: Kind::Text(n),
                        },
                        v,
                    )
                };
                let all = entries.into_iter().map(entry).collect();
                class.vars.push((
                    name,
                    Some(Expr {
                        line,
                        kind: Kind::Dict(all),
                    }),
                ));
            }
        }
        Ok(())
    }

    /// A function, variable or constant.
    fn declared(&mut self, class: &mut Class, word: &str, shared: bool) -> Read<()> {
        match word {
            "func" => {
                let name = self.name()?;
                let func = self.function(name)?;
                class.funcs.push(Rc::new(func));
            }
            "var" | "const" => {
                let (name, value) = self.variable()?;
                if shared || word == "const" {
                    class.shared.push(name.clone());
                }
                class.vars.push((name.clone(), value));
                self.accessors(class, &name)?;
            }
            _ => {
                self.at -= 1;
                return Err(Lost);
            }
        }
        Ok(())
    }

    /// `name: Type = value`, up to where `set` and `get` could follow.
    fn variable(&mut self) -> Read<(Name, Option<Expr>)> {
        let name = self.name()?;
        let mut value = None;
        if self.eat(":=") {
            value = Some(self.expr()?);
        } else {
            if self.is(":") && !self.accessor_follows() {
                self.at += 1;
                // `: =` is the same as `:=`.
                if !self.is("=") {
                    self.kind_of()?;
                }
            }
            if self.eat("=") {
                value = Some(self.expr()?);
            }
        }
        Ok((name, value))
    }

    fn accessor_follows(&self) -> bool {
        match self.tokens.get(self.at + 1) {
            None => false,
            Some(t) if t.first => true,
            Some(t) => {
                let after = self.tokens.get(self.at + 2).map(|t| &t.tok);
                matches!(&t.tok, Tok::Name(n) if matches!(&**n, "set" | "get"))
                    && matches!(after, Some(Tok::Sign("(" | ":" | "=")))
            }
        }
    }

    /// `set` and `get` of a variable, which are functions without a name.
    fn accessors(&mut self, class: &mut Class, var: &Name) -> Read<()> {
        if !self.eat(":") {
            return Ok(());
        }
        let block = self.new_line();
        let mut more = false;
        loop {
            if block.is_some() && self.new_line() != block && !more {
                return Ok(());
            }
            let which = self.start(|r| r.name())?;
            if !matches!(&*which, "set" | "get") {
                return Err(Lost);
            }
            if self.eat("=") {
                self.name()?;
            } else {
                let (mut params, mut rest) = (Vec::new(), false);
                if self.eat("(") {
                    (params, rest) = self.with(true, |r| r.params())?;
                }
                self.want(":")?;
                let body = self.block()?;
                let name = format!("{var}.{which}").into();
                class.funcs.push(Rc::new(Func {
                    name,
                    params,
                    rest,
                    body,
                }));
            }
            // The next one can stand in the same line.
            more = self.eat(",");
            if block.is_none() && self.peek().is_none() {
                return Ok(());
            }
            if self.at >= self.tokens.len() {
                return Ok(());
            }
        }
    }

    /// A type, which doesn't matter here.
    fn kind_of(&mut self) -> Read<()> {
        self.name()?;
        while self.eat(".") {
            self.name()?;
        }
        if self.eat("[") {
            self.with(true, |r| {
                r.kind_of()?;
                while r.eat(",") {
                    r.kind_of()?;
                }
                r.want("]")
            })?;
        }
        Ok(())
    }

    fn function(&mut self, name: Name) -> Read<Func> {
        self.want("(")?;
        let (params, rest) = self.with(true, |r| r.params())?;
        if self.eat("->") {
            self.kind_of()?;
        }
        // Functions that a subclass has to write have no body.
        let body = match self.eat(":") {
            true => self.block()?,
            false => Vec::new(),
        };
        Ok(Func {
            name,
            params,
            rest,
            body,
        })
    }

    fn params(&mut self) -> Read<(Params, bool)> {
        let (mut out, mut rest) = (Vec::new(), false);
        while !self.eat(")") {
            rest = self.eat("...");
            out.push(self.variable()?);
            if !self.eat(",") && !self.is(")") {
                return Err(Lost);
            }
        }
        Ok((out, rest))
    }

    /// What follows a colon: the rest of the line, or the lines further in.
    fn block(&mut self) -> Read<Vec<Stmt>> {
        // The line this belongs to.
        let outer = self.column;
        self.with(false, |r| {
            let mut out = Vec::new();
            match r.new_line() {
                Some(column) if column > outer => {
                    while r.new_line() == Some(column) {
                        r.statement(&mut out);
                        r.rest_of_line(&mut out);
                    }
                }
                Some(_) => {}
                None if r.at >= r.tokens.len() => {}
                None => {
                    r.statement(&mut out);
                    r.rest_of_line(&mut out);
                }
            }
            Ok(out)
        })
    }

    fn rest_of_line(&mut self, out: &mut Vec<Stmt>) {
        while self.eat(";") {
            if self.peek().is_some() {
                self.statement(out);
            }
        }
    }

    fn statement(&mut self, out: &mut Vec<Stmt>) {
        let (at, line) = (self.at, self.line());
        match self.start(|r| r.action()) {
            Ok(kind) => out.push(Stmt { line, kind }),
            Err(Lost) => {
                self.unread.push(line);
                self.at = self.at.max(at);
                if self.at == at || self.new_line().is_none() {
                    self.skip_line();
                }
            }
        }
    }

    fn action(&mut self) -> Read<Do> {
        while self.eat("@") {
            if self.eat("(") {
                self.with(true, |r| r.list(")"))?;
            }
            if self.new_line().is_some() {
                return Ok(Do::Nothing);
            }
        }
        let word = match self.peek() {
            Some(Tok::Name(n)) => n.to_string(),
            _ => String::new(),
        };
        self.at += 1;
        Ok(match word.as_str() {
            "pass" | "breakpoint" => Do::Nothing,
            "break" => Do::Break,
            "continue" => Do::Continue,
            "return" => match self.peek() {
                None | Some(Tok::Sign(";" | ")" | "]" | "}" | ",")) => Do::Return(None),
                _ => Do::Return(Some(self.expr()?)),
            },
            "var" | "const" => {
                let (name, value) = self.variable()?;
                Do::Var(name, value)
            }
            "if" => self.condition()?,
            "while" => {
                let condition = self.expr()?;
                self.want(":")?;
                Do::While(condition, self.block()?)
            }
            "for" => {
                let name = self.name()?;
                if self.eat(":") {
                    self.kind_of()?;
                }
                if !self.eat_name("in") {
                    return Err(Lost);
                }
                let list = self.expr()?;
                self.want(":")?;
                Do::For(name, list, self.block()?)
            }
            // Also a name one may use.
            "match" if !matches!(self.peek(), Some(Tok::Sign("." | "=" | ":="))) => {
                let value = self.expr()?;
                self.want(":")?;
                Do::Match(value, self.arms()?)
            }
            _ => {
                self.at -= 1;
                let target = self.expr()?;
                match self.peek() {
                    Some(&Tok::Sign(sign)) if sign == "=" || is_set(sign) => {
                        self.at += 1;
                        let value = self.expr()?;
                        Do::Set(target, sign.trim_end_matches('='), value)
                    }
                    _ => Do::Expr(target),
                }
            }
        })
    }

    fn condition(&mut self) -> Read<Do> {
        let condition = self.expr()?;
        self.want(":")?;
        let column = self.column;
        let then = self.block()?;
        let next = self.tokens.get(self.at);
        let follows = next.is_some_and(|t| t.first && t.column == column);
        let word = match next.map(|t| &t.tok) {
            Some(Tok::Name(n)) if follows => n.to_string(),
            _ => String::new(),
        };
        let line = self.line();
        let other = match word.as_str() {
            "elif" => {
                self.tokens[self.at].first = false;
                self.at += 1;
                self.depth += 1;
                let deep = self.depth > MAX_DEPTH;
                let more = if deep { Err(Lost) } else { self.condition() };
                self.depth -= 1;
                vec![Stmt { line, kind: more? }]
            }
            "else" => {
                self.tokens[self.at].first = false;
                self.at += 1;
                self.want(":")?;
                self.block()?
            }
            _ => Vec::new(),
        };
        Ok(Do::If(condition, then, other))
    }

    fn arms(&mut self) -> Read<Vec<Arm>> {
        let Some(column) = self.new_line() else {
            return Err(Lost);
        };
        let mut arms = Vec::new();
        while self.new_line() == Some(column) {
            let arm = self.start(|r| {
                let mut arm = Arm {
                    cases: vec![],
                    names: vec![],
                    when: None,
                    body: vec![],
                };
                loop {
                    let case = r.pattern(&mut arm.names)?;
                    arm.cases.push(case);
                    if !r.eat(",") {
                        break;
                    }
                }
                if r.eat_name("when") {
                    arm.when = Some(r.expr()?);
                }
                r.want(":")?;
                arm.body = r.block()?;
                Ok(arm)
            })?;
            arms.push(arm);
        }
        Ok(arms)
    }

    /// `None` where it isn't a plain value.
    fn pattern(&mut self, names: &mut Vec<Name>) -> Read<Option<Expr>> {
        if self.eat_name("var") {
            names.push(self.name()?);
            return Ok(None);
        }
        if self.eat_name("_") || self.eat("..") {
            return Ok(None);
        }
        let close = if self.eat("[") {
            "]"
        } else if self.eat("{") {
            "}"
        } else {
            return self.expr().map(Some);
        };
        self.with(true, |r| {
            while !r.eat(close) {
                r.pattern(names)?;
                if r.eat(":") {
                    r.pattern(names)?;
                }
                if !r.eat(",") && !r.is(close) {
                    return Err(Lost);
                }
            }
            Ok(None)
        })
    }

    fn list(&mut self, close: &str) -> Read<Vec<Expr>> {
        let mut out = Vec::new();
        while !self.eat(close) {
            out.push(self.expr()?);
            if !self.eat(",") && !self.is(close) {
                return Err(Lost);
            }
        }
        Ok(out)
    }

    fn expr(&mut self) -> Read<Expr> {
        self.depth += 1;
        let result = match self.depth > MAX_DEPTH {
            true => Err(Lost),
            false => self.either(),
        };
        self.depth -= 1;
        result
    }

    fn either(&mut self) -> Read<Expr> {
        let line = self.line();
        let then = self.binary(0)?;
        if !self.eat_name("if") {
            return Ok(then);
        }
        let condition = self.binary(0)?;
        if !self.eat_name("else") {
            return Err(Lost);
        }
        let other = self.expr()?;
        Ok(Expr {
            line,
            kind: Kind::Either(Box::new([then, condition, other])),
        })
    }

    /// The sign between two values here, and how tightly it binds.
    fn sign(&self) -> Option<(&'static str, usize, usize)> {
        let one = |s, level| Some((s, level, 1));
        match self.peek()? {
            Tok::Name(n) => match &**n {
                "or" => one("or", 1),
                "and" => one("and", 2),
                "in" => one("in", 4),
                "not" => {
                    let next = self.tokens.get(self.at + 1).map(|t| &t.tok);
                    matches!(next, Some(Tok::Name(n)) if &**n == "in").then_some(("not in", 4, 2))
                }
                "is" => one("is", 13),
                "as" => one("as", 0),
                _ => None,
            },
            Tok::Sign(s) => match *s {
                "||" => one("or", 1),
                "&&" => one("and", 2),
                "==" | "!=" | "<" | ">" | "<=" | ">=" => one(s, 5),
                "|" => one(s, 6),
                "^" => one(s, 7),
                "&" => one(s, 8),
                "<<" | ">>" => one(s, 9),
                "+" | "-" => one(s, 10),
                "*" | "/" | "%" => one(s, 11),
                "**" => one(s, 14),
                _ => None,
            },
            _ => None,
        }
    }

    fn binary(&mut self, least: usize) -> Read<Expr> {
        let line = self.line();
        let mut left = self.unary()?;
        let mut parts = 0;
        while let Some((sign, level, length)) = self.sign() {
            if level < least {
                break;
            }
            parts += 1;
            if parts > MAX_CHAIN {
                return Err(Lost);
            }
            self.at += length;
            let kind = match sign {
                "as" => {
                    self.kind_of()?;
                    continue;
                }
                "is" => {
                    self.eat_name("not");
                    self.kind_of()?;
                    // Evaluated, but the answer isn't known.
                    Kind::Unary("is", Box::new(left))
                }
                _ => {
                    self.depth += 1;
                    let deep = self.depth > MAX_DEPTH;
                    let right = if deep {
                        Err(Lost)
                    } else {
                        self.binary(level + 1)
                    };
                    self.depth -= 1;
                    Kind::Binary(sign, Box::new(left), Box::new(right?))
                }
            };
            left = Expr { line, kind };
        }
        Ok(left)
    }

    fn unary(&mut self) -> Read<Expr> {
        let line = self.line();
        let (sign, level) = match self.peek() {
            Some(Tok::Sign("-")) => ("-", 12),
            Some(Tok::Sign("+")) => ("+", 12),
            Some(Tok::Sign("~")) => ("~", 12),
            Some(Tok::Sign("!")) => ("not", 3),
            Some(Tok::Name(n)) if &**n == "not" => ("not", 3),
            Some(Tok::Name(n)) if &**n == "await" => ("await", 13),
            _ => return self.value(),
        };
        self.at += 1;
        self.depth += 1;
        let deep = self.depth > MAX_DEPTH;
        let inner = if deep { Err(Lost) } else { self.binary(level) };
        self.depth -= 1;
        Ok(Expr {
            line,
            kind: Kind::Unary(sign, Box::new(inner?)),
        })
    }

    fn value(&mut self) -> Read<Expr> {
        let line = self.line();
        let tok = self.peek().ok_or(Lost)?.clone();
        self.at += 1;
        let kind = match tok {
            Tok::Text(t) => Kind::Text(t),
            Tok::Int(n) => Kind::Int(n),
            Tok::Float(n) => Kind::Float(n),
            Tok::Sign("(") => {
                self.with(true, |r| {
                    let inner = r.expr()?;
                    r.want(")")?;
                    Ok(inner)
                })?
                .kind
            }
            Tok::Sign("[") => Kind::Array(self.with(true, |r| r.list("]"))?),
            Tok::Sign("{") => Kind::Dict(self.with(true, |r| r.dict())?),
            Tok::Sign("$") => Kind::Unknown,
            // `&"name"` and `^"path"`.
            Tok::Sign("&" | "^") => match self.peek() {
                Some(Tok::Text(t)) => {
                    let t = t.clone();
                    self.at += 1;
                    Kind::Text(t)
                }
                _ => return Err(Lost),
            },
            Tok::Sign("%") => match self.peek() {
                Some(Tok::Text(_) | Tok::Name(_)) => {
                    self.at += 1;
                    Kind::Unknown
                }
                _ => return Err(Lost),
            },
            Tok::Name(n) => match &*n {
                "null" => Kind::Null,
                "true" => Kind::Bool(true),
                "false" => Kind::Bool(false),
                "func" => {
                    let name = self.name().unwrap_or_else(|_| "".into());
                    Kind::Lambda(Rc::new(self.function(name)?))
                }
                "super" => {
                    let name = match self.eat(".") {
                        true => Some(self.name()?),
                        false => None,
                    };
                    self.want("(")?;
                    Kind::Super(name, self.with(true, |r| r.list(")"))?)
                }
                "if" | "else" | "for" | "while" | "in" | "and" | "or" | "return" | "var" => {
                    self.at -= 1;
                    return Err(Lost);
                }
                _ => Kind::Name(n),
            },
            Tok::Sign(_) => {
                self.at -= 1;
                return Err(Lost);
            }
        };
        let mut value = Expr { line, kind };
        for _ in 0..MAX_CHAIN {
            let line = self.line();
            let kind = if self.eat(".") {
                Kind::Member(Box::new(value), self.name()?)
            } else if self.eat("(") {
                Kind::Call(Box::new(value), self.with(true, |r| r.list(")"))?)
            } else if self.eat("[") {
                let index = self.with(true, |r| {
                    let index = r.expr()?;
                    r.want("]")?;
                    Ok(index)
                })?;
                Kind::Index(Box::new(value), Box::new(index))
            } else {
                return Ok(value);
            };
            value = Expr { line, kind };
        }
        Err(Lost)
    }

    fn dict(&mut self) -> Read<Vec<(Expr, Expr)>> {
        let mut out = Vec::new();
        while !self.eat("}") {
            let mut key = self.expr()?;
            if self.eat("=") {
                // `name = value`, where the name is the key.
                if let Kind::Name(n) = &key.kind {
                    key.kind = Kind::Text(n.clone());
                }
            } else {
                self.want(":")?;
            }
            out.push((key, self.expr()?));
            if !self.eat(",") && !self.is("}") {
                return Err(Lost);
            }
        }
        Ok(out)
    }
}

/// `+=` and the like, but not `==`.
fn is_set(sign: &str) -> bool {
    sign.ends_with('=') && !matches!(sign, "==" | "!=" | "<=" | ">=" | ":=")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_mods_write() {
        let text = r#"
extends Node
class_name Thing
@export var a: int = 3
@onready var b := $Panel/Label
const C = {"x": 1, y = 2}
enum { ONE, TWO = 5, THREE }
enum Mode { OFF, ON }
signal done(what: int)
var p: int:
	set(v):
		p = v
	get:
		return p
var q := 1: set = _set_q
var o: int:
	set = _set_q, get = _get_q

static func s(a: Array[int], b := 2, ...rest) -> Dictionary[String, int]: return {}
func _ready() -> void:
	if a > 1 and not b: pass
	elif a is Node: return
	else:
		for i: int in range(3): print(i); print(2)
	button.pressed.connect(func():
		if x:
			y = 1
		z(2)
	)
	var f = func(k): return k + 1
	var w = {
		"on": func(v): a = v,
		"off": func() -> void:
			a = 1
			b = 2,
	}
	match a:
		1, 2: pass
		[var one, ..]: pass
		{"k": var v}: pass
		_ when b:
			pass
	while true: break
	var long = 1 + \
		2
	var t = a if b else c
	x[1].y += -2 ** 3 % 4
	if a not in b: pass
	await get_tree().process_frame
	if (a
			or b):
		pass
	super._ready()
	var r = """a
# b""" % [1]
	var u: = 1
	match.x = 2
	match [a, 1]:
		[1, _]: pass

class Inner extends Node:
	var z = 1
	func g(): pass
func last(): pass
"#;
        let class = script(text);
        assert_eq!(class.unread, [] as [usize; 0]);
        let names: Vec<_> = class.funcs.iter().map(|f| f.name.to_string()).collect();
        assert_eq!(names, ["p.set", "p.get", "s", "_ready", "last"]);
        assert_eq!(class.funcs[3].body.len(), 17);
        assert!(class.funcs[2].rest && !class.funcs[3].rest);
        assert_eq!(class.classes[0].funcs.len(), 1);
        assert_eq!(class.vars.len(), 10);
    }

    #[test]
    fn finds_scripts_in_other_files() {
        let scene = "[sub_resource type=\"GDScript\" id=\"1\"]\nscript/source = \"extends Node\nvar a = \\\"b\\\"\n\"\n";
        let object = "Object(GDScript,\"script/source\": \"pass\",\"script\":null)";
        assert_eq!(embedded(scene), ["extends Node\nvar a = \"b\"\n"]);
        assert_eq!(embedded(object), ["pass"]);
        assert_eq!(embedded("script/source, script/source ="), [""; 0]);
    }

    #[test]
    fn survives_what_is_not_a_script() {
        for text in [
            "(".repeat(100_000),
            "- ".repeat(100_000),
            format!("var a = {}1", "a + ".repeat(100_000)),
            format!("var a = b{}", ".c()".repeat(100_000)),
            format!(
                "func f():\n{}",
                (1..5000)
                    .map(|n| format!("{}if a:\n", " ".repeat(n)))
                    .collect::<String>()
            ),
            format!("func f():\n if a: b\n{}", " elif a: b\n".repeat(50_000)),
            "func f(:\n\tx = = 3\n\t\\".into(),
            "\"\"\"never closed".into(),
            "func\nvar\nclass\nenum {\n@".into(),
        ] {
            script(&text);
        }
    }
}
