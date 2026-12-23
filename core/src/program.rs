//! Programs, written and run on the device. A program is turned into a flat list
//! of steps first, so that running it needs no deep stack and can stop at any step.

use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::big::Rat;
use crate::eval::{Names, Num, Own, Value};
use crate::expr::{Compare, Known, Line, Node};
use crate::functions::{AngleMode, CalcError, Func, NumberBase, Op};
use crate::grid::Grid;
use crate::solid::Picture;

/// The picture, in dots.
pub const WIDE: usize = 320;
pub const HIGH: usize = 300;
/// Lines of words that are kept.
const LINES: usize = 200;
/// Procedures inside one another.
const DEEPEST: usize = 200;
pub const LONGEST: usize = 4000;
/// One moment of a running program, in ms.
pub const MOMENT: u32 = 40;
/// Steps in a moment.
const STEPS: usize = 400;
/// Moments between one empty picture and the next: three a second at most, or it would flash.
const CALM: u32 = 9;
/// Words written on the picture.
const LABELS: usize = 60;

#[derive(Clone, Debug)]
enum Part {
    Text(String),
    Of(Node),
}

#[derive(Clone, Debug)]
enum Step {
    Let(String, Node),
    /// `a[3]=…` or `a[2,1]=…`
    Put(String, Vec<Node>, Node),
    Print(Vec<Part>),
    Ask(String, String),
    /// Go on if it is true, or to that step.
    Unless(Node, usize),
    Jump(usize),
    /// Start counting: the letter, from, to, by.
    Count(Box<(String, Node, Node, Node)>, usize),
    /// Back to the start of it, one further on.
    Again(usize),
    /// Leaving a loop early.
    Leave(usize),
    Call(usize, Vec<Node>),
    Back,
    Stop,
    Wait(Node),
    Clear,
    Pen(bool),
    /// Which, and one to four numbers.
    Draw(&'static str, Vec<Node>),
    /// Words where the pen is.
    Write(Vec<Part>),
}

#[derive(Clone, Debug)]
struct Procedure {
    name: String,
    params: Vec<String>,
    at: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trouble {
    /// Counted from 0.
    pub line: usize,
    pub what: String,
}

#[derive(Clone, Debug)]
struct Loop {
    letter: String,
    now: Value,
    to: Value,
    by: Value,
}

#[derive(Clone, Debug, Default)]
struct Frame {
    own: Vec<(String, Value)>,
    loops: Vec<Loop>,
    back: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Running,
    /// What is asked, and for which name.
    Asking(String, String),
    Done,
    Failed(Trouble),
}

#[derive(Clone, Debug)]
pub struct Machine {
    pub title: String,
    steps: Rc<[Step]>,
    /// Which line each step came from.
    lines: Vec<usize>,
    procedures: Vec<Procedure>,
    /// Names that stand for lists and grids.
    lists: Vec<String>,
    /// The calculator's, and on top of them the program's own.
    names: Names,
    frames: Vec<Frame>,
    at: usize,
    pub state: State,
    pub said: Vec<String>,
    /// Typed so far, for a question.
    pub typed: String,
    pub picture: Option<Box<Picture>>,
    /// Words on the picture, and where.
    pub labels: Vec<(i32, i32, String)>,
    /// Across and up from the middle, and which way it faces, in degrees from the right.
    turtle: (f64, f64, f64),
    pen: bool,
    /// Moments still to wait.
    wait: u32,
    /// Moments since the picture was last wiped.
    wiped: u32,
}

/// Something that starts with a word and goes on with a space, or nothing.
fn after<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(word)?;
    (rest.is_empty() || rest.starts_with(|c: char| !c.is_ascii_alphanumeric())).then(|| rest.trim())
}

/// At commas that aren't inside brackets or quotes.
fn commas(text: &str) -> Vec<&str> {
    let (mut out, mut from, mut deep, mut quoted) = (Vec::new(), 0, 0, false);
    for (i, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' | '[' if !quoted => deep += 1,
            ')' | ']' if !quoted => deep -= 1,
            ',' if !quoted && deep == 0 => {
                out.push(text[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(text[from..].trim());
    out
}

/// Without a remark at its end.
fn bare(line: &str) -> &str {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '#' if !quoted => return line[..i].trim(),
            _ => {}
        }
    }
    line.trim()
}

/// `name=` at the start, where the rest isn't a comparison.
fn assigned(line: &str) -> Option<(&str, &str)> {
    let i = line.find('=')?;
    let (left, right) = (line[..i].trim(), &line[i + 1..]);
    let simple = left.split('[').next()?.trim();
    (!right.starts_with('=') && !simple.is_empty() && simple.chars().all(|c| c.is_ascii_alphanumeric()) && simple.starts_with(|c: char| c.is_ascii_alphabetic()) && (left == simple || left.ends_with(']'))).then(|| (left, right.trim()))
}

fn is_word(w: &str) -> bool { w.starts_with(|c: char| c.is_ascii_lowercase()) && w.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()) }

struct Reader {
    names: Names,
    /// Every name the program gives a value to, and whether it is a grid.
    vars: Vec<(String, bool)>,
}

impl Reader {
    fn known(&self, w: &str) -> Known {
        match self.vars.iter().find(|v| v.0 == w) {
            Some(v) if v.1 => Known::Grid,
            Some(_) => Known::Number,
            None => self.names.known(w),
        }
    }

    fn sum(&self, text: &str) -> Result<Node, CalcError> {
        if text.is_empty() {
            return Err(CalcError::Domain("Something is missing here"));
        }
        match crate::expr::parse(text, &|w| self.known(w))? {
            Line::Sum(n) => Ok(n),
            // One equals sign asks, inside a condition.
            Line::Equation(a, b) => Ok(Node::Compare(Compare::Same, Box::new(a), Box::new(b))),
            Line::Name(n, b) => Ok(Node::Compare(Compare::Same, Box::new(Node::Name(n)), Box::new(b))),
            _ => Err(CalcError::Syntax),
        }
    }

    /// A condition, where `x=1` asks and never sets.
    fn question(&self, text: &str) -> Result<Node, CalcError> {
        let c: Vec<char> = text.chars().collect();
        let mut out = String::new();
        for (i, k) in c.iter().enumerate() {
            out.push(*k);
            let beside = |j: Option<usize>| j.and_then(|j| c.get(j)).is_some_and(|c| "<>=!".contains(*c));
            if *k == '=' && !beside(i.checked_sub(1)) && !beside(Some(i + 1)) {
                out.push('=');
            }
        }
        self.sum(&out)
    }

    fn parts(&self, text: &str) -> Result<Vec<Part>, CalcError> {
        let part = |t: &str| match t.strip_prefix('"') {
            Some(q) => Ok(Part::Text(q.strip_suffix('"').ok_or(CalcError::Domain("Close the quotes"))?.into())),
            None => self.sum(t).map(Part::Of),
        };
        if text.is_empty() { Ok(Vec::new()) } else { commas(text).into_iter().map(part).collect() }
    }

    fn sums(&self, text: &str) -> Result<Vec<Node>, CalcError> { if text.is_empty() { Ok(Vec::new()) } else { commas(text).into_iter().map(|t| self.sum(t)).collect() } }
}

enum Open {
    /// The step to mend when it is not true, and the jumps to its end.
    If(Option<usize>, Vec<usize>),
    While(usize, usize, Vec<usize>),
    For(usize, Vec<usize>),
    To(usize),
}

/// How far in each line stands.
pub fn indents(lines: &[String]) -> Vec<usize> {
    let mut deep = 0usize;
    lines.iter().map(|l| {
        let l = bare(l);
        let closes = l == "end" || after(l, "else").is_some();
        let here = if closes { deep.saturating_sub(1) } else { deep };
        deep = if l == "end" { here } else if closes || ["if", "while", "for", "repeat", "to"].iter().any(|w| after(l, w).is_some_and(|r| !r.is_empty() && !r.starts_with('='))) { here + 1 } else { here };
        here
    }).collect()
}

pub fn title(source: &str) -> String {
    let first = source.lines().next().unwrap_or("").trim();
    let t = first.strip_prefix('#').unwrap_or(first).trim();
    if t.is_empty() { "No name yet".into() } else { crate::format::ellipsize(t, 30) }
}

const DRAWING: [(&str, usize); 8] = [("dot", 2), ("line", 4), ("circle", 3), ("disc", 3), ("go", 1), ("turn", 1), ("move", 2), ("face", 1)];

impl Machine {
    pub fn new(source: &str, names: &Names) -> Result<Machine, Trouble> {
        let mut reader = Reader { names: names.clone(), vars: Vec::new() };
        let text: Vec<&str> = source.lines().map(bare).collect();
        let trouble = |line: usize, what: &str| Trouble { line, what: what.to_string() };
        let mut procedures: Vec<Procedure> = Vec::new();
        // First every name, so that nothing depends on the order.
        for (i, l) in text.iter().enumerate() {
            let mut give: Vec<(&str, bool)> = Vec::new();
            if let Some(rest) = after(l, "for") {
                give.extend(assigned(rest).map(|a| (a.0, false)));
            } else if let Some(rest) = after(l, "ask") {
                give.push((commas(rest).last().unwrap_or(&""), false));
            } else if let Some(rest) = after(l, "to").filter(|r| !r.starts_with('=')) {
                let (name, params) = rest.split_once('(').map_or((rest, ""), |(n, p)| (n, p.trim_end_matches(')')));
                let name = name.trim();
                if !is_word(name) || crate::expr::reserved(name) {
                    return Err(trouble(i, "Give it a name, as in to tree(n)"));
                }
                let params: Vec<&str> = params.split(',').map(str::trim).filter(|p| !p.is_empty()).collect();
                give.extend(params.iter().map(|p| (*p, false)));
                procedures.push(Procedure { name: name.into(), params: params.iter().map(|p| p.to_string()).collect(), at: 0 });
            } else if let Some((n, v)) = assigned(l) {
                let plain = n.split('[').next().unwrap_or(n).trim();
                give.push((plain, n != plain || v.starts_with('[')));
            }
            for (n, grid) in give {
                if crate::expr::reserved(n) {
                    return Err(Trouble { line: i, what: format!("{n} already means something") });
                }
                if !is_word(n) {
                    return Err(trouble(i, "A name is letters, and no spaces"));
                }
                match reader.vars.iter_mut().find(|v| v.0 == n) {
                    Some(v) => v.1 |= grid,
                    None => reader.vars.push((n.into(), grid)),
                }
            }
        }
        // A name used as `a[` anywhere is a grid.
        for v in &mut reader.vars {
            let uses = |l: &&str| l.match_indices(v.0.as_str()).any(|(i, w)| l[i + w.len()..].starts_with('[') && !l[..i].ends_with(|c: char| c.is_ascii_alphanumeric()));
            v.1 |= text.iter().any(uses);
        }
        let mut steps: Vec<Step> = Vec::new();
        let mut lines: Vec<usize> = Vec::new();
        let mut open: Vec<(usize, Open)> = Vec::new();
        let mut made = 0;
        for (i, l) in text.iter().enumerate() {
            let bad = |e: CalcError| Trouble { line: i, what: e.message() };
            let before = steps.len();
            if l.is_empty() {
                continue;
            }
            let sets = assigned(l);
            if let Some(rest) = after(l, "print") {
                steps.push(Step::Print(reader.parts(rest).map_err(bad)?));
            } else if let Some(rest) = after(l, "write").filter(|_| sets.is_none()) {
                steps.push(Step::Write(reader.parts(rest).map_err(bad)?));
            } else if let Some(rest) = after(l, "ask") {
                let parts = commas(rest);
                let name = parts.last().copied().unwrap_or("");
                if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric()) || crate::expr::reserved(name) {
                    return Err(trouble(i, "As in ask \"How many?\", n"));
                }
                let words = if parts.len() > 1 { parts[0].trim_matches('"').to_string() } else { format!("{name} =") };
                steps.push(Step::Ask(words, name.into()));
            } else if let Some(rest) = after(l, "if") {
                steps.push(Step::Unless(reader.question(rest.strip_suffix(" then").unwrap_or(rest)).map_err(bad)?, 0));
                open.push((i, Open::If(Some(before), Vec::new())));
            } else if let Some(rest) = after(l, "else") {
                let Some((_, Open::If(test, ends))) = open.last_mut() else { return Err(trouble(i, "There is no if for this else")) };
                let Some(t) = test.take() else { return Err(trouble(i, "Nothing can follow else but end")) };
                ends.push(steps.len());
                steps.push(Step::Jump(0));
                let here = steps.len();
                if let Step::Unless(_, to) = &mut steps[t] {
                    *to = here;
                }
                if let Some(q) = after(rest, "if") {
                    *test = Some(here);
                    steps.push(Step::Unless(reader.question(q).map_err(bad)?, 0));
                } else if !rest.is_empty() {
                    return Err(trouble(i, "Put that on the next line"));
                }
            } else if let Some(rest) = after(l, "while") {
                steps.push(Step::Unless(reader.question(rest).map_err(bad)?, 0));
                open.push((i, Open::While(before, before, Vec::new())));
            } else if let Some(rest) = after(l, "repeat").filter(|_| sets.is_none()) {
                steps.push(Step::Count(Box::new((String::new(), Node::num(1), reader.sum(rest).map_err(bad)?, Node::num(1))), 0));
                open.push((i, Open::For(before, Vec::new())));
            } else if let Some(rest) = after(l, "for") {
                let shape = || trouble(i, "As in for k=1 to 10");
                let (n, range) = assigned(rest).ok_or_else(shape)?;
                let (from, to) = range.split_once(" to ").ok_or_else(shape)?;
                let (to, by) = to.split_once(" step ").unwrap_or((to, "1"));
                steps.push(Step::Count(Box::new((n.into(), reader.sum(from).map_err(bad)?, reader.sum(to).map_err(bad)?, reader.sum(by).map_err(bad)?)), 0));
                open.push((i, Open::For(before, Vec::new())));
            } else if after(l, "to").is_some_and(|r| !r.starts_with('=')) {
                if !open.is_empty() {
                    return Err(trouble(i, "This can't stand inside something else"));
                }
                // Walked round, unless it is called.
                steps.push(Step::Jump(0));
                procedures[made].at = steps.len();
                made += 1;
                open.push((i, Open::To(before)));
            } else if *l == "end" {
                match open.pop() {
                    None => return Err(trouble(i, "There is nothing for this to end")),
                    Some((_, Open::If(test, ends))) => {
                        let here = steps.len();
                        for s in test.into_iter().chain(ends) {
                            if let Step::Unless(_, to) | Step::Jump(to) = &mut steps[s] {
                                *to = here;
                            }
                        }
                    }
                    Some((_, Open::While(start, test, leaves))) => {
                        steps.push(Step::Jump(start));
                        let here = steps.len();
                        for s in leaves.into_iter().chain([test]) {
                            if let Step::Unless(_, to) | Step::Jump(to) = &mut steps[s] {
                                *to = here;
                            }
                        }
                    }
                    Some((_, Open::For(start, leaves))) => {
                        steps.push(Step::Again(start + 1));
                        let here = steps.len();
                        for s in leaves.into_iter().chain([start]) {
                            if let Step::Count(.., to) | Step::Leave(to) = &mut steps[s] {
                                *to = here;
                            }
                        }
                    }
                    Some((_, Open::To(start))) => {
                        steps.push(Step::Back);
                        let here = steps.len();
                        steps[start] = Step::Jump(here);
                    }
                }
            } else if *l == "break" {
                // Out of the nearest loop; the ifs in between don't count.
                match open.iter_mut().rev().find(|o| matches!(o.1, Open::While(..) | Open::For(..))) {
                    Some((_, Open::While(_, _, leaves))) => {
                        leaves.push(before);
                        steps.push(Step::Jump(0));
                    }
                    Some((_, Open::For(_, leaves))) => {
                        leaves.push(before);
                        steps.push(Step::Leave(0));
                    }
                    _ => return Err(trouble(i, "There is no loop to break out of")),
                }
            } else if *l == "stop" {
                steps.push(Step::Stop);
            } else if *l == "return" {
                steps.push(Step::Back);
            } else if *l == "clear" {
                steps.push(Step::Clear);
            } else if *l == "up" || *l == "down" {
                steps.push(Step::Pen(*l == "down"));
            } else if let Some(rest) = after(l, "wait").filter(|_| sets.is_none()) {
                steps.push(Step::Wait(reader.sum(rest).map_err(bad)?));
            } else if let Some((name, rest, n)) = DRAWING.iter().filter(|_| sets.is_none()).find_map(|(d, n)| after(l, d).map(|r| (*d, r, *n))) {
                let all = reader.sums(rest).map_err(bad)?;
                if all.len() != n {
                    return Err(Trouble { line: i, what: format!("{name} takes {n} number{}", if n == 1 { "" } else { "s" }) });
                }
                steps.push(Step::Draw(name, all));
            } else if let Some(p) = procedures.iter().position(|p| after(l, &p.name).is_some_and(|r| r.is_empty() || r.starts_with('('))) {
                let rest = after(l, &procedures[p].name).unwrap_or("");
                let inside = if rest.is_empty() { "" } else { rest.strip_prefix('(').and_then(|r| r.strip_suffix(')')).ok_or_else(|| trouble(i, "Close the bracket"))? };
                let all = reader.sums(inside).map_err(bad)?;
                if all.len() != procedures[p].params.len() {
                    return Err(Trouble { line: i, what: format!("{} takes {}", procedures[p].name, if procedures[p].params.is_empty() { "nothing".into() } else { procedures[p].params.join(", ") }) });
                }
                steps.push(Step::Call(p, all));
            } else if let Some((n, v)) = sets {
                match n.split_once('[') {
                    Some((g, at)) => {
                        let at = reader.sums(at.trim_end_matches(']')).map_err(bad)?;
                        if !matches!(at.len(), 1 | 2) {
                            return Err(trouble(i, "As in a[2]=5 or a[1,2]=5"));
                        }
                        steps.push(Step::Put(g.trim().into(), at, reader.sum(v).map_err(bad)?));
                    }
                    None => steps.push(Step::Let(n.into(), reader.sum(v).map_err(bad)?)),
                }
            } else if let Ok(Line::Function(name, params, body)) = crate::expr::parse(l, &|w| reader.known(w)) {
                let mut used = Vec::new();
                body.names(&mut used);
                if let Some(n) = used.iter().find(|n| !params.contains(n) && reader.known(n) == Known::No) {
                    return Err(bad(CalcError::Unknown(n.clone())));
                }
                reader.names.numbers.retain(|n| n.0 != name);
                reader.names.functions.retain(|f| f.name != name);
                reader.names.functions.push(Own { name, params, body });
            } else {
                let word: String = l.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                return Err(Trouble { line: i, what: if word.is_empty() { "I can't read this line".into() } else { format!("I don't know how to {word}") } });
            }
            lines.resize(steps.len(), i);
        }
        if let Some((i, _)) = open.last() {
            return Err(trouble(*i, "This needs an end"));
        }
        steps.push(Step::Stop);
        lines.push(text.len().saturating_sub(1));
        Ok(Machine {
            title: title(source),
            steps: steps.into(),
            lines,
            procedures,
            lists: reader.vars.iter().filter(|v| v.1).map(|v| v.0.clone()).collect(),
            names: reader.names,
            frames: alloc::vec![Frame::default()],
            at: 0,
            state: State::Running,
            said: Vec::new(),
            typed: String::new(),
            picture: None,
            labels: Vec::new(),
            turtle: (0.0, 0.0, 90.0),
            pen: true,
            wait: 0,
            wiped: 99,
        })
    }

    pub fn running(&self) -> bool { self.state == State::Running }

    fn own(&self) -> &[(String, Value)] { self.frames.last().map_or(&[], |f| &f.own) }

    fn work(&self, n: &Node) -> Result<Value, CalcError> { self.names.eval(n, self.own(), 0) }

    /// What a name stands for here, to change it.
    fn place(&mut self, name: &str) -> Option<&mut Value> {
        let own = self.frames.last_mut().and_then(|f| f.own.iter_mut().find(|o| o.0 == name));
        own.or_else(|| self.names.numbers.iter_mut().find(|o| o.0 == name)).map(|o| &mut o.1)
    }

    fn number(&self, n: &Node) -> Result<f64, CalcError> {
        let v = self.work(n)?;
        let f = v.num.to_f64();
        if v.num.grid().is_some() || !f.is_finite() { Err(CalcError::Domain("That needs an ordinary number")) } else { Ok(f) }
    }

    fn set(&mut self, name: &str, v: Value) {
        // Fractions that grow without end are rounded, so that a loop stays quick.
        let v = match &v.num {
            Num::Exact(r) if !r.is_whole() && r.bottom().to_u64().is_none_or(|b| b > 1_000_000_000_000) => Value { num: Num::Real(r.to_f64()), ..v },
            _ => v,
        };
        let inside = self.frames.len() > 1;
        match self.place(name) {
            Some(p) => *p = v,
            None if inside => self.frames.last_mut().expect("there is always one").own.push((name.into(), v)),
            None => self.names.numbers.push((name.into(), v)),
        }
    }

    /// Up to this many steps, or until something has to be waited for.
    pub fn tick(&mut self) { self.run(STEPS); }

    fn run(&mut self, most: usize) {
        self.wiped = self.wiped.saturating_add(1);
        if self.wait > 0 {
            self.wait -= 1;
            return;
        }
        for _ in 0..most {
            if self.state != State::Running || self.wait > 0 {
                return;
            }
            if let Err(e) = self.step() {
                self.state = State::Failed(Trouble { line: self.lines[self.at.min(self.lines.len() - 1)], what: e.message() });
            }
        }
    }

    fn step(&mut self) -> Result<(), CalcError> {
        let steps = self.steps.clone();
        let mut next = self.at + 1;
        match &steps[self.at] {
            Step::Let(n, v) => {
                let mut v = self.work(v)?;
                if v.num.grid().is_none() && v.is_plain() && self.lists.contains(n) {
                    // a=[7] is a list of one here, not the number.
                    v = Value::from_num(Num::Grid(Box::new(Grid::row(alloc::vec![v.num])?)));
                }
                self.set(n, v);
            }
            Step::Put(n, at, v) => {
                const NOWHERE: CalcError = CalcError::Domain("There is no such place in it");
                const FIRST: CalcError = CalcError::Domain("Start it off first, as in a=[0,0]");
                let v = self.work(v)?;
                if !v.is_plain() || v.num.grid().is_some() {
                    return Err(CalcError::Domain("A list holds plain numbers"));
                }
                let at = at.iter().map(|a| self.work(a)?.num.exact().and_then(Rat::to_i64).filter(|i| (1..=400).contains(i)).map(|i| i as usize - 1).ok_or(NOWHERE)).collect::<Result<Vec<_>, _>>()?;
                let old = self.place(n).ok_or(FIRST)?;
                let Num::Grid(g) = &mut old.num else { return Err(FIRST) };
                let i = match at[..] {
                    [i] if g.is_list() => i,
                    [r, c] if r < g.rows && c < g.cols => r * g.cols + c,
                    _ => return Err(NOWHERE),
                };
                if i < g.cells.len() {
                    g.cells[i] = v.num;
                } else if i == g.cells.len() && g.rows == 1 && i < crate::grid::MOST_CELLS {
                    // One past the end makes it longer.
                    g.cells.push(v.num);
                    g.cols += 1;
                } else {
                    return Err(NOWHERE);
                }
            }
            Step::Print(parts) => {
                let line = self.spell(parts)?;
                self.say(line);
            }
            Step::Write(parts) => {
                let line = crate::format::ellipsize(&self.spell(parts)?, 40);
                if self.labels.len() < LABELS {
                    let at = on_picture(self.turtle.0, self.turtle.1);
                    self.labels.push((at.0, at.1, line));
                }
                self.picture.get_or_insert_with(|| Box::new(Picture::new(WIDE, HIGH)));
            }
            Step::Ask(words, name) => {
                self.typed.clear();
                self.state = State::Asking(words.clone(), name.clone());
            }
            Step::Unless(q, to) => {
                if self.number(q)? == 0.0 {
                    next = *to;
                }
            }
            Step::Jump(to) => next = *to,
            Step::Count(all, end) => {
                let (letter, from, to, by) = &**all;
                let (from, to, by) = (self.work(from)?, self.work(to)?, self.work(by)?);
                if by.num.to_f64() == 0.0 {
                    return Err(CalcError::Domain("A step of 0 never gets there"));
                }
                if past(&from, &to, &by) {
                    next = *end;
                } else {
                    if !letter.is_empty() {
                        self.set(letter, from.clone());
                    }
                    self.frames.last_mut().expect("there is always one").loops.push(Loop { letter: letter.clone(), now: from, to, by });
                }
            }
            Step::Again(start) => {
                let l = self.frames.last_mut().and_then(|f| f.loops.pop()).ok_or(CalcError::Syntax)?;
                // Its own count, whatever the program did with the letter.
                let now = Value { num: Num::op(Op::Add, &l.now.num, &l.by.num)?, ..l.now };
                if !past(&now, &l.to, &l.by) {
                    if !l.letter.is_empty() {
                        self.set(&l.letter, now.clone());
                    }
                    self.frames.last_mut().expect("there is always one").loops.push(Loop { now, ..l });
                    next = *start;
                }
            }
            Step::Leave(to) => {
                self.frames.last_mut().expect("there is always one").loops.pop();
                next = *to;
            }
            Step::Call(p, args) => {
                if self.frames.len() > DEEPEST {
                    return Err(CalcError::Domain("It calls itself without end"));
                }
                let vals = args.iter().map(|a| self.work(a)).collect::<Result<Vec<_>, _>>()?;
                let p = &self.procedures[*p];
                self.frames.push(Frame { own: p.params.iter().cloned().zip(vals).collect(), loops: Vec::new(), back: next });
                next = p.at;
            }
            Step::Back => {
                if self.frames.len() == 1 {
                    self.state = State::Done;
                    return Ok(());
                }
                next = self.frames.pop().map_or(next, |f| f.back);
            }
            Step::Stop => {
                self.state = State::Done;
                return Ok(());
            }
            Step::Wait(n) => self.wait = (self.number(n)?.clamp(0.0, 60.0) * 1000.0 / MOMENT as f64).round() as u32,
            Step::Clear => {
                if self.wiped < CALM {
                    self.wait = CALM - self.wiped;
                    return Ok(());
                }
                self.wiped = 0;
                self.picture = Some(Box::new(Picture::new(WIDE, HIGH)));
                self.labels.clear();
                self.said.clear();
            }
            Step::Pen(down) => self.pen = *down,
            Step::Draw(what, all) => {
                let n = all.iter().map(|a| self.number(a)).collect::<Result<Vec<_>, _>>()?;
                self.draw(what, &n)?;
            }
        }
        self.at = next;
        Ok(())
    }

    fn spell(&self, parts: &[Part]) -> Result<String, CalcError> {
        let mut line = String::new();
        for p in parts {
            match p {
                Part::Text(t) => line.push_str(t),
                Part::Of(n) => line.push_str(&self.work(n)?.text(NumberBase::Decimal)),
            }
        }
        Ok(line)
    }

    fn say(&mut self, line: String) {
        self.said.push(crate::format::ellipsize(&line, 600));
        if self.said.len() > LINES {
            self.said.remove(0);
        }
    }

    fn draw(&mut self, what: &str, n: &[f64]) -> Result<(), CalcError> {
        if n.iter().any(|v| v.abs() > 1e5) {
            return Err(CalcError::Domain("That is far off the picture"));
        }
        let pic = self.picture.get_or_insert_with(|| Box::new(Picture::new(WIDE, HIGH)));
        let at = on_picture;
        match what {
            "dot" => {
                let (x, y) = at(n[0], n[1]);
                pic.span(y, x, x, true);
            }
            "line" => pic.line_cut(at(n[0], n[1]), at(n[2], n[3])),
            "circle" | "disc" => {
                let ((x, y), r) = (at(n[0], n[1]), (n[2].abs().round() as i32).min(2000));
                pic.round(x, y, r, what == "disc");
            }
            "turn" => self.turtle.2 = (self.turtle.2 - n[0]).rem_euclid(360.0),
            "face" => self.turtle.2 = n[0].rem_euclid(360.0),
            "move" => (self.turtle.0, self.turtle.1) = (n[0], n[1]),
            _ => {
                let (s, c) = (Func::Sin.evaluate(self.turtle.2, AngleMode::Degrees)?, Func::Cos.evaluate(self.turtle.2, AngleMode::Degrees)?);
                let to = (self.turtle.0 + n[0] * c, self.turtle.1 + n[0] * s);
                if to.0.abs().max(to.1.abs()) > 1e6 {
                    return Err(CalcError::Domain("That is far off the picture"));
                }
                if self.pen {
                    pic.line_cut(at(self.turtle.0, self.turtle.1), at(to.0, to.1));
                }
                (self.turtle.0, self.turtle.1) = to;
            }
        }
        Ok(())
    }

    /// The answer to a question, as typed.
    pub fn reply(&mut self) -> Result<(), CalcError> {
        let State::Asking(words, name) = self.state.clone() else { return Ok(()) };
        let n = self.names.parse(&self.typed)?;
        let Line::Sum(n) = n else { return Err(CalcError::Domain("A number, please")) };
        let v = self.work(&n)?;
        self.say(format!("{words} {}", self.typed));
        self.typed.clear();
        self.set(&name, v);
        self.state = State::Running;
        Ok(())
    }

    #[cfg(test)]
    fn finish(mut self) -> Machine {
        for _ in 0..3000 {
            if !self.running() {
                break;
            }
            self.run(400);
        }
        self
    }
}

/// Up is up, and the middle is 0, 0.
fn on_picture(x: f64, y: f64) -> (i32, i32) { ((WIDE as f64 / 2.0 + x).round() as i32, (HIGH as f64 / 2.0 - y).round() as i32) }

/// Whether a count has gone beyond its end.
fn past(now: &Value, to: &Value, by: &Value) -> bool {
    let up = by.num.to_f64() > 0.0;
    match (now.num.exact(), to.num.exact()) {
        (Some(a), Some(b)) => b.sub(a).is_none_or(|d| if up { d.is_negative() } else { !d.is_negative() && !d.is_zero() }),
        _ => {
            let (a, b) = (now.num.to_f64(), to.num.to_f64());
            let near = 1e-9 * by.num.to_f64().abs();
            !a.is_finite() || if up { a > b + near } else { a < b - near }
        }
    }
}

// ---- writing one ----

/// A page of lines with a cursor.
#[derive(Clone, Debug, Default)]
pub struct Pad {
    pub lines: Vec<String>,
    pub row: usize,
    /// In letters.
    pub col: usize,
    /// The list of words, when it is open, and which is marked.
    pub words: Option<usize>,
    pub trouble: Option<Trouble>,
    /// Which of the kept programs this is.
    pub which: Option<usize>,
}

/// What F1 offers while writing: what goes in, and what it is for.
pub const WORDS: [(&str, &str); 25] = [
    ("print \"\"", "say something, or a value"),
    ("ask \"\", n", "ask for a number"),
    ("if x>0", "only when it is true"),
    ("else", "and when it isn't"),
    ("else if x<0", "another case"),
    ("for k=1 to 10", "count along"),
    ("repeat 4", "a number of times"),
    ("while x<100", "as long as it is true"),
    ("break", "out of the loop"),
    ("end", "ends if, for, repeat, while, to"),
    ("to name(n)", "a piece you can call"),
    ("return", "back from it, early"),
    ("a=[0,0]", "a list. a[3]=5 makes it longer"),
    ("randint(1,6)", "a die"),
    ("go 50", "the pen walks that far"),
    ("turn 90", "to its right"),
    ("up", "lift the pen"),
    ("down", "put it down"),
    ("move 0,0", "to a place. The middle is 0,0"),
    ("line 0,0,50,80", "between two places"),
    ("circle 0,0,40", "or disc, filled in"),
    ("dot 10,20", "one dot"),
    ("write \"\"", "words where the pen is"),
    ("clear", "an empty picture"),
    ("wait 1", "so many seconds"),
];

impl Pad {
    pub fn new(source: &str, which: Option<usize>) -> Pad {
        let mut lines: Vec<String> = source.lines().map(|l| l.trim_start().to_string()).collect();
        if lines.is_empty() {
            lines.push(String::new());
        }
        Pad { lines, which, ..Pad::default() }
    }

    pub fn source(&self) -> String { self.lines.join("\n") }

    fn cut(&self) -> usize { self.lines[self.row].char_indices().nth(self.col).map_or(self.lines[self.row].len(), |c| c.0) }

    fn width(&self, row: usize) -> usize { self.lines[row].chars().count() }

    fn room(&self) -> bool { self.lines.iter().map(|l| l.len() + 1).sum::<usize>() < LONGEST }

    pub fn insert(&mut self, c: char) {
        // The space in front of a line is put there for you.
        if (c == ' ' && self.col == 0) || !self.room() || self.width(self.row) >= 100 {
            return;
        }
        let at = self.cut();
        self.lines[self.row].insert(at, c);
        self.col += 1;
        self.trouble = None;
    }

    pub fn enter(&mut self) {
        if !self.room() {
            return;
        }
        let at = self.cut();
        let rest = self.lines[self.row].split_off(at);
        self.row += 1;
        self.lines.insert(self.row, rest.trim_start().into());
        self.col = 0;
        self.trouble = None;
    }

    pub fn backspace(&mut self) {
        self.trouble = None;
        if self.col > 0 {
            self.col -= 1;
            let at = self.cut();
            self.lines[self.row].remove(at);
        } else if self.row > 0 {
            let line = self.lines.remove(self.row);
            self.row -= 1;
            self.col = self.width(self.row);
            self.lines[self.row].push_str(&line);
        }
    }

    pub fn go(&mut self, down: i32, right: i32) {
        if right < 0 && self.col == 0 && self.row > 0 {
            self.row -= 1;
            self.col = self.width(self.row);
        } else if right > 0 && self.col == self.width(self.row) && self.row + 1 < self.lines.len() {
            self.row += 1;
            self.col = 0;
        } else {
            self.row = self.row.saturating_add_signed(down as isize).min(self.lines.len() - 1);
            self.col = self.col.saturating_add_signed(right as isize).min(self.width(self.row));
        }
    }

    /// Show what is wrong, with the cursor there.
    pub fn blame(&mut self, t: Trouble) {
        self.row = t.line.min(self.lines.len() - 1);
        self.col = self.width(self.row);
        self.trouble = Some(t);
    }

    /// Take the line out; on an empty line, put back the one that was taken last.
    pub fn take(&mut self, held: &mut String) {
        self.trouble = None;
        if self.lines[self.row].is_empty() && !held.is_empty() {
            if self.room() {
                self.lines[self.row] = held.clone();
            }
        } else {
            *held = self.lines.remove(self.row);
            if self.lines.is_empty() {
                self.lines.push(String::new());
            }
            self.row = self.row.min(self.lines.len() - 1);
        }
        self.col = self.width(self.row);
    }

    /// Put one of the words in: on a line of its own, or here if this one is begun.
    pub fn word(&mut self, i: usize) {
        let text = WORDS[i].0;
        if !self.room() {
            return;
        }
        let at = self.cut();
        self.lines[self.row].insert_str(at, text);
        // Between the quotes, if there are any.
        self.col += text.find("\"\"").map_or(text.chars().count(), |q| q + 1);
        self.trouble = None;
    }
}

/// Where in the programs screen we are.
#[derive(Clone, Debug)]
pub enum Desk {
    /// Which one is marked, and whether X has been pressed once.
    List(usize, bool),
    Write(Pad),
    Run(Box<Run>),
}

#[derive(Clone, Debug)]
pub struct Run {
    pub machine: Machine,
    /// To run it again.
    pub source: String,
    /// What to go back to.
    pub from: Desk,
    /// What was wrong with the last reply.
    pub note: String,
    /// How many lines back we are reading.
    pub back: usize,
}

impl Run {
    /// The last lines of what it said that fit, `wide` letters each, less those we have gone back.
    pub fn words(&self, wide: usize, rows: usize) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for line in &self.machine.said {
            let mut rest: Vec<char> = line.chars().collect();
            while rest.len() > wide {
                let at = rest[..=wide].iter().rposition(|c| *c == ' ').filter(|p| *p > wide / 2).unwrap_or(wide);
                out.push(rest[..at].iter().collect());
                rest = rest[at..].iter().copied().skip_while(|c| *c == ' ').collect();
            }
            out.push(rest.into_iter().collect());
        }
        let end = out.len() - self.back.min(out.len().saturating_sub(rows));
        out.truncate(end);
        out.split_off(end.saturating_sub(rows))
    }
}

/// Programs that come with it.
pub const SAMPLES: [&str; 9] = [
    "# Guess my number\nn=randint(1,100)\nt=0\ng=0\nprint \"I have a number, 1 to 100.\"\nwhile g<>n\nask \"Your guess?\", g\nt=t+1\nif g<n\nprint \"Higher.\"\nelse if g>n\nprint \"Lower.\"\nend\nend\nprint \"Yes! It took you \", t, \".\"",
    "# A tree\nto tree(n)\nif n<5\nreturn\nend\ngo n\nturn 28\ntree(n*0.76)\nturn -56\ntree(n*0.76)\nturn 28\nup\ngo -n\ndown\nend\nmove 0,-140\ntree(66)",
    "# A dragon\n# Fold a strip of paper ten times, then open every fold to a right angle.\nto left(n)\nif n=0\ngo 6\nreturn\nend\nleft(n-1)\nturn 90\nright(n-1)\nend\nto right(n)\nif n=0\ngo 6\nreturn\nend\nleft(n-1)\nturn -90\nright(n-1)\nend\nmove -80,-34\nleft(10)",
    "# Three corners\n# Go half way to a corner, any corner, and make a dot. Again.\nx=0\ny=0\nfor k=1 to 6000\nc=randint(1,3)\nif c=1\nx=x/2-75\ny=y/2-65\nelse if c=2\nx=x/2+75\ny=y/2-65\nelse\nx=x/2\ny=y/2+70\nend\ndot x,y\nend",
    "# Up and down to 1\n# Halve it, or triple it and add 1. Nobody has proved that it always ends.\nask \"Start from?\", n\ns=0\nm=n\nwhile n<>1\nif mod(n,2)=0\nn=n/2\nelse\nn=3n+1\nend\ns=s+1\nm=max(m,n)\nend\nprint \"Down to 1 in \", s, \" steps.\"\nprint \"It went as high as \", m, \".\"",
    "# Primes\nfor n=2 to 200\nif prime(n)\nprint n\nend\nend",
    "# Pi by throwing darts\nask \"How many darts?\", n\nh=0\nfor k=1 to n\nx=2*rand()-1\ny=2*rand()-1\nif x^2+y^2<1\nh=h+1\ndot 140x,140y\nend\nend\nprint \"In the circle: \", h\nprint \"Pi is about \", 4h/n",
    "# Star\nmove 0,-100\nfor k=1 to 36\ngo 200\nturn 170\nend",
    "# A clock hand\nfor k=0 to 60\nclear\ncircle 0,0,130\nmove 0,0\nface 90-6k\ngo 120\nwait 1\nend",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn run(source: &str) -> Machine { Machine::new(source, &Names::default()).unwrap_or_else(|t| panic!("line {}: {}", t.line, t.what)).finish() }
    fn says(source: &str) -> String { let m = run(source); assert_eq!(m.state, State::Done, "{source}"); m.said.join("|") }

    #[test]
    fn it_counts_chooses_and_repeats() {
        assert_eq!(says("for k=1 to 3\nprint k\nend"), "1|2|3");
        assert_eq!(says("for k=10 to 1 step -4\nprint k\nend"), "10|6|2");
        assert_eq!(says("for x=0 to 1 step 0.1\ns=x\nend\nprint s"), "1");
        assert_eq!(says("for k=3 to 1\nprint k\nend\nprint \"no\""), "no");
        assert_eq!(says("x=5\nif x=5\nprint \"yes\"\nelse\nprint \"no\"\nend"), "yes");
        assert_eq!(says("x=2\nif x>3\nprint 1\nelse if x>1\nprint 2\nelse\nprint 3\nend"), "2");
        assert_eq!(says("x=1\nwhile x<100\nx=2x\nend\nprint x"), "128");
        assert_eq!(says("t=0\nrepeat 5\nt=t+1\nif t=3\nbreak\nend\nend\nprint t"), "3");
        assert_eq!(says("for a=1 to 3\nfor b=1 to 3\nif b=2\nbreak\nend\nprint a,\" \",b\nend\nend"), "1 1|2 1|3 1");
        assert_eq!(says("x=4\nif (x>1) and (x<5)\nprint \"in\"\nend"), "in");
        assert_eq!(says("print \"a, b # c\" # said\nprint"), "a, b # c|");
    }

    #[test]
    fn it_keeps_things_apart() {
        // A letter given inside a procedure is its own, one from outside is shared.
        assert_eq!(says("n=0\nto add(k)\nn=n+k\nz=9\nend\nadd(2)\nadd(3)\nprint n"), "5");
        assert_eq!(says("to down(n)\nif n=0\nreturn\nend\nprint n\ndown(n-1)\nprint n\nend\ndown(2)"), "2|1|1|2");
        assert_eq!(says("a=[1]\nfor k=2 to 6\na[k]=k*a[k-1]\nend\nprint a[6]\nprint sum(a[k],k,1,6)"), "720|873");
        assert_eq!(says("g=[1,2;3,4]\ng[2,1]=9\nprint g[2,1]+g[1,1]"), "10");
        assert_eq!(says("f(x)=x^2+1\nprint f(3)"), "10");
        assert_eq!(says("fib(n)=when(n<2,n,fib(n-1)+fib(n-2))\nprint fib(50)"), "12586269025");
        assert_eq!(says("x=1/3\nprint 3x"), "1");
        // A loop that would make a longer and longer fraction.
        assert_eq!(says("x=1\nrepeat 40\nx=x/2+1/x\nend\nprint x"), "1.41421356237");
    }

    #[test]
    fn mistakes_have_a_line_and_a_sentence() {
        let t = |s: &str| Machine::new(s, &Names::default()).map(|m| m.finish()).map_or_else(|t| (t.line, t.what), |m| if let State::Failed(t) = m.state { (t.line, t.what) } else { panic!("{s}") });
        assert_eq!(t("x=1\nif x\nprint 2"), (1, "This needs an end".into()));
        assert_eq!(t("end"), (0, "There is nothing for this to end".into()));
        assert_eq!(t("else"), (0, "There is no if for this else".into()));
        assert_eq!(t("dance"), (0, "I don't know how to dance".into()));
        assert_eq!(t("line 1,2"), (0, "line takes 4 numbers".into()));
        assert_eq!(t("x=3\nprint x/0"), (1, "Can't divide by zero".into()));
        assert_eq!(t("to a(n)\na(n+1)\nend\na(1)"), (1, "It calls itself without end".into()));
        assert_eq!(t("a[1]=2"), (0, "Start it off first, as in a=[0,0]".into()));
        assert_eq!(t("a=[1,2]\na[9]=1"), (1, "There is no such place in it".into()));
        assert_eq!(t("print \"open"), (0, "Close the quotes".into()));
        assert_eq!(t("for k=1 to 5 step 0\nend").0, 0);
        assert_eq!(t("break"), (0, "There is no loop to break out of".into()));
    }

    /// The endless one goes on without harm, and never wipes more than three times a second.
    #[test]
    fn endless_programs_can_be_left() {
        let mut m = Machine::new("while 1\nclear\ndisc 0,0,100\nend", &Names::default()).unwrap();
        let mut wiped = 0;
        for _ in 0..600 {
            let before = m.wiped;
            m.run(400);
            wiped += (before > 0 && m.wiped == 0) as u32;
        }
        assert!(m.running() && (50..=600 / CALM + 1).contains(&wiped), "{wiped}");
    }

    #[test]
    fn the_pen_goes_where_it_is_told() {
        let m = run("repeat 4\ngo 50\nturn 90\nend");
        let p = m.picture.unwrap();
        // Up first, then to the right: a square with its corner in the middle.
        for (x, y, on) in [(160, 125, true), (185, 100, true), (210, 125, true), (185, 150, true), (185, 125, false), (135, 150, false)] {
            assert_eq!(p.get(x, y), on, "{x} {y}");
        }
        let p = run("disc 0,0,30\ncircle 0,0,100").picture.unwrap();
        assert!(p.get(160, 150) && p.get(185, 150) && !p.get(200, 150) && p.get(260, 150) && p.get(160, 50));
        let n: usize = p.runs().filter(|r| r.0.abs_diff(150) <= 30).map(|(_, a, b)| b - a + 1).sum();
        assert!((2800..3100).contains(&n), "{n}");
    }

    #[test]
    fn every_sample_works() {
        for s in SAMPLES {
            let mut m = Machine::new(s, &Names::default()).unwrap_or_else(|t| panic!("{}: {}", t.line, t.what));
            let mut asked = 0;
            for _ in 0..4000 {
                m.run(400);
                if matches!(m.state, State::Asking(..)) {
                    asked += 1;
                    m.typed = if s.contains("Guess") { asked.to_string() } else { "27".into() };
                    m.reply().unwrap();
                }
            }
            assert_eq!(m.state, State::Done, "{}", m.title);
            assert!(m.picture.is_some() || !m.said.is_empty());
        }
        assert!(run(SAMPLES[5]).said.len() == 46);
    }

    /// Lines thrown together never do harm.
    #[test]
    fn nonsense_does_no_harm() {
        let bits = ["x=1", "x=x+1", "if x>3", "else", "else if x=2", "end", "end", "end", "for k=1 to 9", "repeat 3", "while x<9", "break", "return", "stop", "to p(a)", "p(x)", "p(3)", "print x, k", "go x", "turn x*9", "clear", "a=[1,2]", "a[x]=k", "print a[2]", "ask x", "wait 0", "disc x,x,x", "line x,2,3,4", "x=1/0", "x=-x", "f(x)=x+k", "print f(2)", "x=", "to", "for", "[", "\"", "write x", "x[1]=x", "print \"", "k=3 m", "x=99999^99"];
        let mut seed = 5u64;
        let mut roll = |n: usize| { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 33) as usize % n };
        let mut ran = 0;
        for _ in 0..6000 {
            let text = (0..1 + roll(12)).map(|_| bits[roll(bits.len())]).collect::<Vec<_>>().join("\n");
            if let Ok(mut m) = Machine::new(&text, &Names::default()) {
                ran += 1;
                for _ in 0..4 {
                    m.run(100);
                    if matches!(m.state, State::Asking(..)) { m.typed = "2".into(); let _ = m.reply(); }
                }
                assert!(m.frames.len() <= DEEPEST + 1 && m.said.len() <= LINES);
            }
            let mut p = Pad::new(&text, None);
            for _ in 0..30 {
                match roll(8) { 0 => p.enter(), 1 | 2 => p.backspace(), 3 => p.insert('é'), 4 => p.word(roll(WORDS.len())), 5 => p.go(roll(3) as i32 - 1, 0), 6 => p.go(0, roll(3) as i32 - 1), _ => p.insert(' ') }
                assert_eq!(indents(&p.lines).len(), p.lines.len());
            }
        }
        assert!(ran > 200, "{ran}");
    }
}
