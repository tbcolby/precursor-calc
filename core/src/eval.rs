//! Working a line out: exactly where it can be, rounded where it can't.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::algebra;
use crate::big::{Nat, Rat};
use crate::calculus;
use crate::complex;
use crate::expr::{self, Compare, Known, Line, Node, Target};
use crate::format::{format_decimal, format_number};
use crate::grid::{Grid, Steps};
use crate::functions::{AngleMode, CalcError, Func, NumberBase, Op};
use crate::stats;
use crate::units::{base_label, kind_name, Dim, Unit, NONE};

/// Functions inside functions. More goes round in circles.
const DEEPEST: usize = 16;

#[derive(Clone, Debug, PartialEq)]
pub enum Num {
    Exact(Rat),
    Real(f64),
    /// With an `i`: neither part is a grid, and the second is never exactly 0.
    Complex(Box<(Num, Num)>),
    Grid(Box<Grid>),
}

impl Num {
    pub fn to_f64(&self) -> f64 {
        match self {
            Num::Exact(r) => r.to_f64(),
            Num::Real(v) => *v,
            Num::Grid(_) | Num::Complex(_) => f64::NAN,
        }
    }

    pub fn grid(&self) -> Option<&Grid> { if let Num::Grid(g) = self { Some(g) } else { None } }

    pub fn is_exact(&self) -> bool { matches!(self, Num::Exact(_)) }

    /// Exact in every part.
    pub fn is_exact_all(&self) -> bool {
        match self {
            Num::Complex(p) => p.0.is_exact() && p.1.is_exact(),
            n => n.is_exact(),
        }
    }

    /// How far from nothing.
    pub fn size(&self) -> f64 {
        match self {
            Num::Exact(r) if r.is_zero() => 0.0,
            Num::Exact(r) => r.to_f64().abs().max(f64::MIN_POSITIVE),
            Num::Complex(p) => p.0.size().hypot(p.1.size()),
            n => n.to_f64().abs(),
        }
    }

    /// What dividing by it does to the numbers around it: least for 1 and for short fractions.
    pub fn cost(&self) -> f64 {
        match self {
            Num::Exact(r) => (r.top().bits() + r.bottom().bits()) as f64,
            n => -n.size(),
        }
    }

    /// For a cell: a fraction, or a few digits.
    pub fn short(&self) -> String {
        match self {
            Num::Exact(r) if r.top().bits() + r.bottom().bits() < 40 => r.text(),
            Num::Grid(g) => g.text(Num::short),
            Num::Complex(_) => complex::text(self, Num::short),
            n => {
                let v = n.to_f64();
                format_decimal(format!("{v:.5e}").parse().unwrap_or(v))
            }
        }
    }

    /// Something to type that gives this back, all of it.
    pub fn typed(&self) -> String {
        match self {
            Num::Exact(r) => r.text(),
            Num::Real(0.0) => String::from("0"),
            // With so many digits that it reads back as rounded, not as exactly 9/10.
            Num::Real(v) => {
                let s = crate::format::format_exact(*v);
                let digits = s.split('e').next().unwrap_or("").trim_start_matches(['-', '0', '.']).bytes().filter(u8::is_ascii_digit).count();
                if s.contains('.') && digits > 15 { s } else { format!("{v:.16e}") }
            }
            Num::Grid(g) => g.text(Num::typed),
            Num::Complex(_) => complex::text(self, Num::typed),
        }
    }

    pub fn exact(&self) -> Option<&Rat> { if let Num::Exact(r) = self { Some(r) } else { None } }

    /// The answer where it is exact, or else its rounded self.
    fn or(exact: Option<Rat>, rounded: impl FnOnce() -> Result<f64, CalcError>) -> Result<Num, CalcError> {
        match exact {
            Some(r) => Ok(Num::Exact(r)),
            None => rounded().map(Num::Real),
        }
    }

    pub fn op(op: Op, a: &Num, b: &Num) -> Result<Num, CalcError> {
        if a.grid().is_some() || b.grid().is_some() {
            return Grid::op(op, a, b);
        }
        if matches!(a, Num::Complex(_)) || matches!(b, Num::Complex(_)) {
            return complex::op(op, a, b);
        }
        let rounded = || op.evaluate(a.to_f64(), b.to_f64());
        // A power of something below nothing has an i in it.
        let turned = op == Op::Pow && a.to_f64() < 0.0 && !b.is_whole();
        let (Num::Exact(x), Num::Exact(y)) = (a, b) else { return if turned { complex::op(op, a, b) } else { rounded().map(Num::Real) } };
        if y.is_zero() && matches!(op, Op::Div | Op::Mod) {
            return Err(CalcError::DivideByZero);
        }
        if turned && y.bottom().to_u64() != Some(2) {
            return complex::op(op, a, b);
        }
        if turned {
            return Num::op(Op::Pow, &Num::func(Func::Sqrt, a, AngleMode::Radians)?, &Num::Exact(y.mul(&Rat::from(2)).ok_or(CalcError::Overflow)?));
        }
        Num::or(
            match op {
                Op::Add => x.add(y),
                Op::Sub => x.sub(y),
                Op::Mul => x.mul(y),
                Op::Div => x.div(y),
                Op::Mod => x.div(y).and_then(|q| x.sub(&q.trunc().mul(y)?)),
                Op::Pow if x.is_zero() && y.is_negative() => return Err(CalcError::DivideByZero),
                Op::Pow => match y.to_i64() {
                    Some(k) => x.pow(k),
                    // 4^(3/2)
                    None if y.bottom().to_u64() == Some(2) => x.sqrt().and_then(|r| r.pow(y.mul(&Rat::from(2))?.to_i64()?)),
                    None => None,
                },
            },
            rounded,
        )
    }

    pub fn func(f: Func, a: &Num, angle: AngleMode) -> Result<Num, CalcError> {
        if let Num::Grid(g) = a {
            return Ok(Num::Grid(Box::new(g.map(|c| Num::func(f, c, angle))?)));
        }
        let x = a.to_f64();
        let beyond = match f {
            _ if matches!(a, Num::Complex(_)) => true,
            Func::Sqrt | Func::Ln | Func::Log | Func::Log2 => x < 0.0,
            Func::Asin | Func::Acos => x.abs() > 1.0,
            Func::Acosh => x < 1.0,
            Func::Atanh => x.abs() > 1.0,
            _ => false,
        };
        if beyond {
            return complex::func(f, a, angle);
        }
        let rounded = || f.evaluate(a.to_f64(), angle);
        let Num::Exact(x) = a else { return rounded().map(Num::Real) };
        let exact = match f {
            Func::Sqrt => x.sqrt(),
            Func::Square => x.pow(2),
            Func::Cube => x.pow(3),
            Func::Abs => Some(x.abs()),
            Func::Floor => Some(x.floor()),
            Func::Ceil => Some(x.neg().floor().neg()),
            // Halves go away from zero, as they do in f64.
            Func::Round => x.abs().add(&Rat::ratio(1, 2)).map(|v| if x.is_negative() { v.floor().neg() } else { v.floor() }),
            Func::Negate => Some(x.neg()),
            Func::Reciprocal if x.is_zero() => return Err(CalcError::DivideByZero),
            Func::Reciprocal => x.pow(-1),
            Func::Exp10 => x.to_i64().and_then(|k| Rat::from(10).pow(k)),
            Func::Factorial if x.is_whole() && !x.is_negative() => return factorial(x).map(Num::Exact),
            // sin(30) is a half and tan(45) is one, not merely close.
            Func::Sin | Func::Cos | Func::Tan if angle != AngleMode::Radians => {
                let v = rounded()?;
                return Ok(if [0.0, 0.5, 1.0].contains(&v.abs()) { Num::Exact(Rat::ratio((v * 2.0) as i64, 2)) } else { Num::Real(v) });
            }
            Func::Exp | Func::Cosh if x.is_zero() => Some(Rat::one()),
            _ => None,
        };
        Num::or(exact, rounded)
    }

    pub fn fraction(&self) -> Option<String> {
        if let Num::Complex(p) = self {
            let any = p.0.fraction().is_some() || p.1.fraction().is_some();
            return (any && self.is_exact_all()).then(|| self.short());
        }
        let r = self.exact()?;
        (!r.is_whole() && r.bottom().bits() <= 40 && r.top().bits() <= 60 && r.decimal(8).is_none()).then(|| r.text())
    }

    pub fn is_whole(&self) -> bool {
        match self {
            Num::Exact(r) => r.is_whole(),
            Num::Real(v) => *v == v.trunc(),
            Num::Grid(_) | Num::Complex(_) => false,
        }
    }
}

fn factorial(x: &Rat) -> Result<Rat, CalcError> {
    let mut out = Nat::one();
    for i in 2..=x.to_i64().filter(|&n| n < 100_000).ok_or(CalcError::Overflow)? {
        out.mul_add_small(i as u32, 0);
        if out.limbs() > crate::big::MAX_LIMBS {
            return Err(CalcError::Overflow);
        }
    }
    Rat::new(false, out, Nat::one()).ok_or(CalcError::Overflow)
}

/// A number, what it measures, and the unit to show it in.
#[derive(Clone, Debug, PartialEq)]
pub struct Value {
    /// In base units.
    pub num: Num,
    pub dim: Dim,
    /// The unit it was given in or asked for in.
    pub shown: Option<Unit>,
}

impl From<f64> for Value {
    fn from(v: f64) -> Self { Value { num: Num::Real(v), dim: NONE, shown: None } }
}

impl From<Rat> for Value {
    fn from(v: Rat) -> Self { Value { num: Num::Exact(v), dim: NONE, shown: None } }
}

impl Value {
    pub fn is_plain(&self) -> bool { self.dim == NONE }

    /// The number as it is shown: in its own unit.
    pub fn shown_num(&self) -> Num {
        let Some(u) = self.shown.as_ref().filter(|_| self.num.grid().is_none()) else { return self.num.clone() };
        let less = Num::op(Op::Sub, &self.num, &Num::Exact(u.offset.clone()));
        less.and_then(|n| Num::op(Op::Div, &n, &Num::Exact(u.factor.clone()))).unwrap_or_else(|_| self.num.clone())
    }

    pub fn unit_label(&self) -> String {
        match &self.shown {
            Some(u) => u.label.clone(),
            None => base_label(self.dim),
        }
    }

    /// Short enough for the big display.
    pub fn text(&self, base: NumberBase) -> String {
        let n = self.shown_num();
        if let Num::Grid(g) = &n {
            return g.text(|c| c.fraction().filter(|_| base == NumberBase::Decimal).unwrap_or(Value::from_num(c.clone()).text(base)));
        }
        if let Num::Complex(_) = &n {
            let s = complex::text(&n, |c| Value::from_num(c.clone()).text(base));
            return if self.is_plain() { s } else { format!("({s}) {}", self.unit_label()) };
        }
        let s = match (&n, base) {
            (Num::Exact(r), NumberBase::Decimal) if r.is_whole() && r.top().bits() <= 66 && r.text().len() <= 20 => r.text(),
            _ => format_number(n.to_f64(), base),
        };
        // Too big for an ordinary number: its first digits and how many there are.
        let s = match &n {
            Num::Exact(r) if s.ends_with("inf") || (s == "0" && !r.is_zero()) => far(r),
            _ => s,
        };
        if self.is_plain() { s } else { format!("{s} {}", self.unit_label()) }
    }

    /// The same as a fraction, when that says more than the decimal does.
    pub fn fraction(&self) -> Option<String> {
        let f = self.shown_num().fraction()?;
        Some(if self.is_plain() { f } else { format!("{f} {}", self.unit_label()) })
    }

    /// Something to type that gives this back, all of it.
    pub fn typed(&self) -> String {
        let n = self.shown_num().typed();
        let label = self.unit_label();
        match label.strip_prefix("1/") {
            _ if self.is_plain() => n,
            Some(below) => format!("({n})/(1 {})", below.replace('/', "*")),
            None => format!("({n}) {label}"),
        }
    }
}

/// `9.33262154439e157` for a number no f64 can hold.
fn far(r: &Rat) -> String {
    let digits = |n: &Nat| (n.bits() as f64 * core::f64::consts::LOG10_2) as i64;
    let mut e = digits(r.top()) - digits(r.bottom());
    let one = |e: i64| Rat::from(10).pow(-e).and_then(|p| r.mul(&p)).map(|v| v.to_f64());
    for _ in 0..3 {
        match one(e) {
            Some(v) if v.abs() >= 10.0 => e += 1,
            Some(v) if v.abs() < 1.0 => e -= 1,
            Some(v) => return format!("{}e{e}", format_decimal(v)),
            None => break,
        }
    }
    String::from(if r.is_negative() { "-huge" } else { "huge" })
}

/// A function of the user's own.
#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    pub name: String,
    pub params: Vec<String>,
    pub body: Node,
}

/// Calls of the user's functions for one answer.
const MOST_CALLS: u32 = 20_000;
/// Answers a function that calls itself can look back at.
const REMEMBERED: usize = 256;
const ROUND: CalcError = CalcError::Domain("That goes round in circles");

/// What a function that calls itself has already worked out, for one answer.
#[derive(Clone, Debug, Default)]
pub struct Memo {
    calls: u32,
    on: bool,
    seen: alloc::collections::VecDeque<(String, Vec<Value>, Value)>,
}

/// Everything that a name can stand for.
#[derive(Clone, Debug)]
pub struct Names {
    pub ans: Value,
    pub numbers: Vec<(String, Value)>,
    pub functions: Vec<Own>,
    pub angle: AngleMode,
    /// Where the dice are. Set it from something nobody can guess.
    pub dice: core::cell::Cell<u64>,
    pub memo: core::cell::RefCell<Memo>,
}

impl Default for Names {
    fn default() -> Self { Names { ans: Value::from(Rat::zero()), numbers: Vec::new(), functions: Vec::new(), angle: AngleMode::Degrees, dice: core::cell::Cell::new(1), memo: Default::default() } }
}

/// One answer: as written by hand, and as a rounded number.
#[derive(Clone, Debug, PartialEq)]
pub struct Root {
    pub text: String,
    pub re: f64,
    pub im: f64,
}

/// What a line came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Value(Value),
    /// Shown in this base whatever the display is set to.
    InBase(Value, NumberBase),
    /// The name, each answer as text and as a number, and anything there is to add.
    Roots { name: String, roots: Vec<Root>, note: &'static str },
    /// A formula and how it was reached: the rule, and what it gave.
    Formula { node: Node, steps: Vec<(&'static str, String)>, note: &'static str },
    /// Plain words: `true`, `2^3*5`.
    Words(String),
    /// A number, and how it was reached.
    Worked { value: Value, steps: Steps },
    /// Each way to do it: every name and what it is.
    Together { solutions: Vec<Vec<(String, String)>>, steps: Steps, note: &'static str },
    Named(String, Value),
    Function(String),
}

fn plain(v: Value) -> Result<Num, CalcError> { if v.is_plain() { Ok(v.num) } else { Err(CalcError::Domain("That needs a number without a unit")) } }

fn whole(v: Value) -> Result<Rat, CalcError> {
    match plain(v)? {
        Num::Exact(r) if r.is_whole() => Ok(r),
        Num::Real(v) if v == v.trunc() && v.abs() < 9e15 => Ok(Rat::from(v as i64)),
        _ => Err(CalcError::Domain("That needs whole numbers")),
    }
}

impl Names {
    pub fn known(&self, name: &str) -> Known {
        if let Some(v) = self.number(name) {
            if v.num.grid().is_some() { Known::Grid } else { Known::Number }
        } else if self.functions.iter().any(|f| f.name == name) {
            Known::Function
        } else if name == "i" || crate::guide::nature(name).is_some() {
            Known::Number
        } else {
            Known::No
        }
    }

    pub fn number(&self, name: &str) -> Option<&Value> { if name == "ans" { Some(&self.ans) } else { self.numbers.iter().find(|n| n.0 == name).map(|n| &n.1) } }

    pub fn parse(&self, input: &str) -> Result<Line, CalcError> { expr::parse(input, &|n| self.known(n)) }

    /// Work a line out without changing anything.
    pub fn answer(&self, input: &str) -> Result<Answer, CalcError> {
        match self.parse(input)? {
            Line::Sum(node) if node.is_question() => {
                let mut names = Vec::new();
                node.names(&mut names);
                names.retain(|n| self.known(n) == Known::No);
                match &names[..] {
                    [] => Ok(Answer::Words(String::from(if self.value(&node)?.num.size() != 0.0 { "true" } else { "false" }))),
                    [x] => calculus::when_true(self, &node, x),
                    _ => Err(CalcError::Domain("F2 draws where that is so")),
                }
            }
            Line::Sum(node) => self.sum(&node),
            Line::Convert(node, Target::Base(b)) => {
                let v = self.value(&node)?;
                if !v.is_plain() {
                    return Err(CalcError::Domain("That needs a number without a unit"));
                }
                Ok(Answer::InBase(v, b))
            }
            Line::Convert(node, Target::Unit(u)) => {
                let v = self.value(&node)?;
                if v.dim != u.dim {
                    return Err(match (kind_name(v.dim), kind_name(u.dim)) {
                        _ if v.is_plain() => CalcError::Domain("Give it a unit first, as in 5 km in mi"),
                        (Some(a), Some(b)) => CalcError::Say(format!("{a} can't become {}", b.to_lowercase())),
                        _ => CalcError::Domain("Those don't measure the same thing"),
                    });
                }
                Ok(Answer::Value(Value { shown: Some(u), ..v }))
            }
            Line::Equation(a, b) => {
                let mut names = Vec::new();
                a.names(&mut names);
                b.names(&mut names);
                names.retain(|n| self.known(n) == Known::No);
                match &names[..] {
                    [] => {
                        let (a, b) = (self.value(&a)?, self.value(&b)?);
                        if a.dim != b.dim {
                            return Err(CalcError::Domain("Those don't measure the same thing"));
                        }
                        let same = match (&a.num, &b.num) {
                            (Num::Exact(x), Num::Exact(y)) => x == y,
                            (Num::Grid(x), Num::Grid(y)) => x == y,
                            (x, y) => Op::Sub.evaluate(x.to_f64(), y.to_f64())? == 0.0,
                        };
                        Ok(Answer::Words(String::from(if same { "true" } else { "false" })))
                    }
                    [x] => calculus::solve(self, &a, &b, x),
                    _ => Err(CalcError::Say(format!("Only one unknown at a time: {}", names.join(", ")))),
                }
            }
            Line::Together(all) => calculus::together(self, &all),
            Line::Name(name, node) => {
                if node.has(&name) && self.known(&name) == Known::No {
                    let x = Node::Name(name.clone());
                    return calculus::solve(self, &x, &node, &name);
                }
                Ok(Answer::Named(name, self.value(&node)?))
            }
            Line::Function(name, params, body) => {
                let mut names = Vec::new();
                body.names(&mut names);
                if let Some(n) = names.iter().find(|n| !params.contains(n) && self.known(n) == Known::No) {
                    return Err(CalcError::Unknown(n.clone()));
                }
                Ok(Answer::Function(format!("{name}({})={}", params.join(","), body.text())))
            }
        }
    }

    /// Work a line out and keep what it names.
    pub fn enter(&mut self, input: &str) -> Result<Answer, CalcError> {
        let answer = self.answer(input)?;
        match &answer {
            Answer::Value(v) | Answer::InBase(v, _) | Answer::Worked { value: v, .. } => self.ans = v.clone(),
            Answer::Roots { roots, .. } => {
                if let Some(r) = roots.first() {
                    self.ans = calculus::fraction(&r.text).map_or_else(|| Value::from_num(complex::make(Num::Real(r.re), Num::Real(r.im))), Value::from);
                }
            }
            Answer::Named(name, v) => {
                self.functions.retain(|f| f.name != *name);
                self.ans = v.clone();
                match self.numbers.iter_mut().find(|n| n.0 == *name) {
                    Some(n) => n.1 = v.clone(),
                    None => self.numbers.push((name.clone(), v.clone())),
                }
            }
            Answer::Function(_) => {
                if let Line::Function(name, params, body) = self.parse(input)? {
                    self.numbers.retain(|n| n.0 != name);
                    self.functions.retain(|f| f.name != name);
                    self.functions.push(Own { name, params, body });
                }
            }
            Answer::Formula { .. } | Answer::Words(_) | Answer::Together { .. } => {}
        }
        Ok(answer)
    }

    fn sum(&self, node: &Node) -> Result<Answer, CalcError> {
        let Node::Call(name, args) = node else { return self.value(node).map(Answer::Value) };
        if self.known(name) == Known::Function {
            return self.value(node).map(Answer::Value);
        }
        match (name.as_str(), &args[..]) {
            ("solve", [Node::Equal(a, b)]) => calculus::solve(self, a, b, &self.unknown(node)?),
            ("solve", [Node::Equal(a, b), Node::Name(x)]) => calculus::solve(self, a, b, x),
            ("solve", [a]) => calculus::solve(self, a, &Node::num(0), &self.unknown(node)?),
            ("diff", [a]) => algebra::derivative(self, a, None),
            ("diff", [a, x @ Node::Name(n)]) if self.known(n) == Known::No => algebra::derivative(self, a, Some(x)),
            ("int", [a]) => algebra::integral(self, a, None),
            ("int", [a, x @ Node::Name(n)]) if self.known(n) == Known::No => algebra::integral(self, a, Some(x)),
            ("int", [f, a, b]) => Ok(algebra::area(self, f, a, b, self.value(node)?)),
            ("expand", [a]) => algebra::expand(self, a),
            ("apart", [a]) => algebra::apart(self, a),
            ("simplify", [a]) => algebra::shorten(self, a),
            ("taylor", [a, rest @ ..]) if rest.len() < 3 => {
                let nums = rest.iter().map(|n| plain(self.value(n)?)).collect::<Result<Vec<_>, _>>()?;
                // One number is how far; two are where, and how far.
                let (about, most) = match &nums[..] {
                    [] => (None, 5),
                    [n] => (None, n.exact().and_then(Rat::to_i64).unwrap_or(-1)),
                    [a, n, ..] => (Some(a.clone()), n.exact().and_then(Rat::to_i64).unwrap_or(-1)),
                };
                if !(0..=20).contains(&most) {
                    return Err(CalcError::Domain("As in taylor(sin(x),7) or taylor(ln(x),1,4)"));
                }
                algebra::taylor(self, a, about, most as usize)
            }
            ("limit", [a, rest @ ..]) if matches!(rest.len(), 1 | 2) => {
                let (x, to) = if let [x, to] = rest { (Some(x), to) } else { (None, &rest[0]) };
                match to {
                    Node::Name(n) if n == "inf" => algebra::limit(self, a, x, None, 1.0),
                    Node::Neg(n) if matches!(&**n, Node::Name(n) if n == "inf") => algebra::limit(self, a, x, None, -1.0),
                    to => algebra::limit(self, a, x, Some(plain(self.value(to)?)?), 0.0),
                }
            }
            ("factor", [a]) if { let mut all = Vec::new(); a.names(&mut all); all.iter().any(|n| self.known(n) == Known::No) } => algebra::factor(self, a),
            ("det" | "inv" | "rref", [a]) => {
                let v = plain(self.value(a)?)?;
                let g = v.grid().ok_or(CalcError::Domain("That needs a grid, as in [1,2;3,4]"))?;
                let mut steps = alloc::vec![("Start with".into(), g.lines())];
                let boxed = |g: Grid| Num::Grid(Box::new(g));
                let num = match name.as_str() {
                    "det" => g.det(&mut steps)?,
                    "inv" => {
                        steps[0].0 = "Put 1s at its side, and reduce".into();
                        boxed(g.inverse(&mut steps)?)
                    }
                    _ => boxed(g.rref(&mut steps)?.0),
                };
                Ok(Answer::Worked { value: Value::from_num(num), steps })
            }
            ("ttest" | "chitest" | "tint", _) => {
                let (value, steps) = self.test(name, args, &[], 0)?;
                Ok(Answer::Worked { value, steps })
            }
            ("eig", [a]) => calculus::eigen(plain(self.value(a)?)?.grid().ok_or(CalcError::Domain("That needs a grid, as in [1,2;3,4]"))?),
            ("factor", [a]) => {
                let n = whole(self.value(a)?)?;
                let v = n.top().to_u64().filter(|&v| v > 0).ok_or(CalcError::Domain("Too big to take apart"))?;
                let parts: Vec<String> = factors(v).iter().map(|&(p, k)| if k == 1 { p.to_string() } else { format!("{p}^{k}") }).collect();
                Ok(Answer::Words(format!("{}{}", if n.is_negative() { "-" } else { "" }, if parts.is_empty() { "1".into() } else { parts.join(" * ") })))
            }
            ("prime", [a]) => {
                let n = whole(self.value(a)?)?;
                let v = n.top().to_u64().ok_or(CalcError::Domain("Too big to be sure"))?;
                Ok(Answer::Words(String::from(if !n.is_negative() && is_prime(v) { "Yes, prime" } else { "No, not prime" })))
            }
            _ => self.value(node).map(Answer::Value),
        }
    }

    /// The one name that means nothing yet.
    fn unknown(&self, node: &Node) -> Result<String, CalcError> {
        let mut names = Vec::new();
        node.names(&mut names);
        names.retain(|n| self.known(n) == Known::No);
        match names.len() {
            0 => Err(CalcError::Domain("There is no unknown in that")),
            1 => Ok(names.swap_remove(0)),
            _ => Err(CalcError::Say(format!("Only one unknown at a time: {}", names.join(", ")))),
        }
    }

    pub fn value(&self, node: &Node) -> Result<Value, CalcError> { self.eval(node, &[], 0) }

    /// Small on purpose, like the pieces it calls: functions that call themselves go
    /// through here again and again, and the device gives an app 128 KB of stack.
    pub fn eval(&self, node: &Node, local: &[(String, Value)], depth: usize) -> Result<Value, CalcError> {
        match node {
            Node::Num(_) | Node::Real(_) | Node::Name(_) => self.leaf(node, local),
            Node::Bin(..) => self.two(node, local, depth),
            Node::Call(name, args) => self.call(name, args, local, depth),
            Node::Compare(..) => self.compared(node, local, depth),
            Node::Fun(..) => self.one(node, local, depth),
            Node::Equal(..) => Err(CalcError::Syntax),
            Node::Neg(_) => self.less(node, local, depth),
            Node::Percent(_) | Node::With(..) | Node::Grid(..) => self.other(node, local, depth),
        }
    }

    #[inline(never)]
    fn leaf(&self, node: &Node, local: &[(String, Value)]) -> Result<Value, CalcError> {
        match node {
            Node::Num(r) => Ok(Value::from(r.clone())),
            Node::Real(v) => Ok(Value::from(*v)),
            Node::Name(n) => match local.iter().rev().find(|l| l.0 == *n).map(|l| &l.1).or_else(|| self.number(n)) {
                Some(v) => Ok(v.clone()),
                None if n == "i" => Ok(Value::from_num(complex::make(Num::Exact(Rat::zero()), Num::Exact(Rat::one())))),
                None => match crate::guide::nature(n) {
                    Some(line) => self.nature(&line),
                    None => Err(CalcError::Unknown(n.clone())),
                },
            },
            _ => Err(CalcError::Syntax),
        }
    }

    /// Something nature decided.
    #[inline(never)]
    fn nature(&self, line: &str) -> Result<Value, CalcError> {
        match expr::parse(line, &|_| Known::No)? {
            Line::Sum(n) => {
                let v = self.eval(&n, &[], 0)?;
                Ok(Value { shown: v.shown.filter(|u| u.factor.is_one()), ..v })
            }
            _ => Err(CalcError::Syntax),
        }
    }

    #[inline(never)]
    fn less(&self, node: &Node, local: &[(String, Value)], depth: usize) -> Result<Value, CalcError> {
        let go = |n: &Node| self.eval(n, local, depth);
        match node {
            Node::Neg(a) => {
                let v = go(a)?;
                if is_reading(&v) && matches!(**a, Node::With(..)) {
                    // -40 f is a temperature below zero, not one taken away.
                    if let Node::With(n, u) = &**a {
                        return go(&Node::With(Box::new(Node::Neg(n.clone())), u.clone()));
                    }
                }
                Ok(Value { num: Num::func(Func::Negate, &v.num, self.angle)?, ..v })
            }
            _ => Err(CalcError::Syntax),
        }
    }

    #[inline(never)]
    fn two(&self, node: &Node, local: &[(String, Value)], depth: usize) -> Result<Value, CalcError> {
        let go = |n: &Node| self.eval(n, local, depth);
        match node {
            Node::Bin(op, a, b) => {
                let x = go(a)?;
                // 80+15% is 92.
                if let (Op::Add | Op::Sub, Node::Percent(_)) = (op, &**b) {
                    let part = Num::op(Op::Mul, &x.num, &go(b)?.num)?;
                    return Ok(Value { num: Num::op(*op, &x.num, &part)?, ..x });
                }
                binary(*op, x, go(b)?)
            }
            _ => Err(CalcError::Syntax),
        }
    }

    #[inline(never)]
    fn one(&self, node: &Node, local: &[(String, Value)], depth: usize) -> Result<Value, CalcError> {
        let go = |n: &Node| self.eval(n, local, depth);
        match node {
            Node::Fun(f, a) => {
                let v = go(a)?;
                let twice = |k: i8| v.dim.map(|d| d.saturating_mul(k));
                let (dim, shown) = match f {
                    _ if v.is_plain() => (NONE, None),
                    Func::Abs | Func::Negate => (v.dim, v.shown.clone()),
                    Func::Round | Func::Floor | Func::Ceil => {
                        // To a whole number of what is on the screen.
                        let u = v.shown.clone().unwrap_or(Unit { label: base_label(v.dim), dim: v.dim, factor: Rat::one(), offset: Rat::zero() });
                        let n = Num::func(*f, &v.shown_num(), self.angle)?;
                        let n = Num::op(Op::Add, &Num::op(Op::Mul, &n, &Num::Exact(u.factor.clone()))?, &Num::Exact(u.offset.clone()))?;
                        return Ok(Value { num: n, dim: v.dim, shown: Some(u) });
                    }
                    Func::Square => (twice(2), None),
                    Func::Cube => (twice(3), None),
                    Func::Reciprocal => (twice(-1), None),
                    Func::Sqrt if v.dim.iter().all(|d| d % 2 == 0) => (v.dim.map(|d| d / 2), None),
                    _ => return Err(CalcError::Domain("That needs a number without a unit")),
                };
                Ok(Value { num: Num::func(*f, &v.num, self.angle)?, dim, shown })
            }
            _ => Err(CalcError::Syntax),
        }
    }

    #[inline(never)]
    fn compared(&self, node: &Node, local: &[(String, Value)], depth: usize) -> Result<Value, CalcError> {
        let go = |n: &Node| self.eval(n, local, depth);
        match node {
            Node::Compare(c, a, b) => {
                let (a, b) = (go(a)?, go(b)?);
                if a.dim != b.dim {
                    return Err(CalcError::Domain("Those don't measure the same thing"));
                }
                let order = match (&a.num, &b.num) {
                    (Num::Exact(x), Num::Exact(y)) => x.compare(y),
                    (x, y) if matches!(c, Compare::Same | Compare::Differ) && x == y => core::cmp::Ordering::Equal,
                    (Num::Grid(_) | Num::Complex(_), _) | (_, Num::Grid(_) | Num::Complex(_)) => {
                        if !matches!(c, Compare::Same | Compare::Differ) {
                            return Err(CalcError::Domain("Only plain numbers have an order"));
                        }
                        core::cmp::Ordering::Less
                    }
                    (x, y) => crate::calculus::order(x.to_f64(), y.to_f64()).ok_or(CalcError::Overflow)?,
                };
                Ok(Value::from(Rat::from(c.holds(order) as i64)))
            }
            _ => Err(CalcError::Syntax),
        }
    }

    #[inline(never)]
    fn other(&self, node: &Node, local: &[(String, Value)], depth: usize) -> Result<Value, CalcError> {
        let go = |n: &Node| self.eval(n, local, depth);
        match node {
            Node::Percent(a) => Ok(Value::from_num(Num::op(Op::Div, &plain(go(a)?)?, &Num::Exact(Rat::from(100)))?)),
            Node::With(a, u) => {
                let n = plain(go(a)?)?;
                let n = Num::op(Op::Mul, &n, &Num::Exact(u.factor.clone()))?;
                Ok(Value { num: Num::op(Op::Add, &n, &Num::Exact(u.offset.clone()))?, dim: u.dim, shown: Some(u.clone()) })
            }
            Node::Grid(rows, cells) => {
                let cells = cells.iter().map(|c| plain(go(c)?)).collect::<Result<Vec<_>, _>>()?;
                Ok(Value::from_num(Num::Grid(Box::new(Grid::new(*rows, cells.len() / rows, cells)?))))
            }
            _ => Err(CalcError::Syntax),
        }
    }

    /// A test, and how it was done.
    fn test(&self, name: &str, args: &[Node], local: &[(String, Value)], depth: usize) -> Result<(Value, Steps), CalcError> {
        let mut steps = Steps::new();
        let all = args.iter().map(|a| plain(self.eval(a, local, depth)?)).collect::<Result<Vec<_>, _>>()?;
        let v = match (name, &all[..]) {
            ("ttest", [Num::Grid(a), Num::Grid(b)]) => Value::from(stats::t_two(&a.cells, &b.cells, &mut steps)?),
            ("ttest", [Num::Grid(a), m]) if m.to_f64().is_finite() => Value::from(stats::t_one(&a.cells, m.to_f64(), &mut steps)?),
            ("chitest", [Num::Grid(g)]) => Value::from(stats::chi_test(g, &mut steps)?),
            ("tint", [Num::Grid(a), rest @ ..]) => {
                let (low, high) = stats::interval(&a.cells, rest.first().map_or(0.95, Num::to_f64), &mut steps)?;
                Value::from_num(Num::Grid(Box::new(Grid::row(alloc::vec![Num::Real(low), Num::Real(high)])?)))
            }
            ("ttest", _) => return Err(CalcError::Domain("As in ttest(a,b) or ttest(a,5), a being a list")),
            ("chitest", _) => return Err(CalcError::Domain("As in chitest([10,20;30,25])")),
            _ => return Err(CalcError::Domain("As in tint([4,5,6],95%)")),
        };
        if !v.num.grid().map_or(v.num.size().is_finite(), |g| g.cells.iter().all(|c| c.size().is_finite())) {
            return Err(CalcError::Domain("That needs a list of plain numbers"));
        }
        Ok((v, steps))
    }

    /// Whether working out `name` comes to a call that `is` what we look for.
    pub fn reaches(&self, name: &str, is: &dyn Fn(&str) -> bool) -> bool {
        fn calls(n: &Node, out: &mut Vec<String>) {
            if let Node::Call(c, _) = n {
                if !out.contains(c) {
                    out.push(c.clone());
                }
            }
            n.parts().iter().for_each(|p| calls(p, out));
        }
        let mut all = Vec::new();
        let body = |n: &str| self.functions.iter().find(|f| f.name == n).map(|f| &f.body);
        if let Some(b) = body(name) {
            calls(b, &mut all);
        }
        let mut i = 0;
        while i < all.len() {
            if is(&all[i]) {
                return true;
            }
            if let Some(b) = body(&all[i]) {
                calls(b, &mut all);
            }
            i += 1;
        }
        false
    }

    pub fn calls_itself(&self, name: &str) -> bool { self.reaches(name, &|n| n == name) }

    /// One of the user's functions, looked up if it was worked out a moment ago.
    fn own(&self, f: &Own, given: Vec<Value>, depth: usize) -> Result<Value, CalcError> {
        let on = {
            let mut m = self.memo.borrow_mut();
            m.calls += 1;
            if m.calls > MOST_CALLS {
                return Err(CalcError::Say("That takes too many steps".into()));
            }
            if let Some(s) = m.seen.iter().rev().find(|s| m.on && s.1 == given && s.0 == f.name) {
                return Ok(s.2.clone());
            }
            m.on
        };
        let inner: Vec<(String, Value)> = f.params.iter().cloned().zip(given.iter().cloned()).collect();
        let v = self.eval(&f.body, &inner, depth + 1)?;
        if on {
            let mut m = self.memo.borrow_mut();
            if m.seen.len() >= REMEMBERED {
                m.seen.pop_front();
            }
            m.seen.push_back((f.name.clone(), given, v.clone()));
        }
        Ok(v)
    }

    fn call(&self, name: &str, args: &[Node], local: &[(String, Value)], depth: usize) -> Result<Value, CalcError> {
        if let Some(f) = self.functions.iter().find(|f| f.name == name) {
            if depth >= DEEPEST {
                return Err(ROUND);
            }
            if f.params.len() != args.len() {
                return Err(CalcError::Say(format!("{name} takes {}", f.params.join(", "))));
            }
            return self.own_call(f, args, local, depth);
        }
        if name == "when" {
            // Only the one that counts is worked out, or nothing could ever call itself.
            if args.len() < 3 || args.len() % 2 == 0 {
                return Err(CalcError::Domain("As in when(x<0,-x,x)"));
            }
            for pair in args.chunks(2) {
                let [test, then] = pair else { return self.eval(&pair[0], local, depth) };
                if plain(self.eval(test, local, depth)?)?.size() != 0.0 {
                    return self.eval(then, local, depth);
                }
            }
        }
        self.built_in(name, args, local, depth)
    }

    #[inline(never)]
    fn own_call(&self, f: &Own, args: &[Node], local: &[(String, Value)], depth: usize) -> Result<Value, CalcError> {
        let given = args.iter().map(|a| self.eval(a, local, depth)).collect::<Result<Vec<_>, _>>()?;
        if depth > 0 {
            return self.own(f, given, depth);
        }
        let on = self.reaches(&f.name, &|n| n == f.name) && !self.reaches(&f.name, &|n| n.starts_with("rand"));
        *self.memo.borrow_mut() = Memo { on, ..Memo::default() };
        let out = match (self.own(f, given.clone(), 0), &given[..]) {
            // Too far down in one go: from the bottom up, each a step from the last.
            (Err(e), [Value { num: Num::Exact(n), .. }]) if on && e == ROUND && n.is_whole() => match n.to_i64().filter(|n| (1..=1000).contains(n)) {
                Some(most) => {
                    for k in 0..most {
                        if let Err(e @ CalcError::Say(_)) = self.own(f, alloc::vec![Value::from(Rat::from(k))], 0) {
                            return Err(e);
                        }
                    }
                    self.own(f, given, 0)
                }
                None => Err(e),
            },
            (out, _) => out,
        };
        self.memo.borrow_mut().seen.clear();
        out
    }

    #[inline(never)]
    fn built_in(&self, name: &str, args: &[Node], local: &[(String, Value)], depth: usize) -> Result<Value, CalcError> {
        let go = |i: usize| -> Result<Value, CalcError> { self.eval(args.get(i).ok_or(CalcError::Domain("Something is missing in the brackets"))?, local, depth) };
        let grid = |i: usize| -> Result<Grid, CalcError> { plain(go(i)?)?.grid().cloned().ok_or(CalcError::Domain("That needs a grid, as in [1,2;3,4]")) };
        let whole_grid = |g: Grid| Value::from_num(Num::Grid(Box::new(g)));
        match name {
            "mean" | "median" | "mode" | "sd" | "sdp" | "var" | "varp" | "quart" | "count" | "sort" => {
                // A list, or the numbers one after the other.
                let list = match plain(go(0)?)? {
                    Num::Grid(g) => g.cells,
                    _ if name == "quart" => return Err(CalcError::Domain("As in quart([1,2,3,4],1)")),
                    _ => (0..args.len()).map(|i| plain(go(i)?)).collect::<Result<Vec<_>, _>>()?,
                };
                Ok(match name {
                    "mean" => Value::from_num(stats::mean(&list)?),
                    "median" => Value::from_num(stats::quartile(&list, 2)?),
                    "sd" | "sdp" => Value::from_num(stats::spread(&list, name == "sd")?),
                    "var" | "varp" => Value::from_num(stats::variance(&list, name == "var")?),
                    "quart" => Value::from_num(stats::quartile(&list, whole(go(1)?)?.to_i64().unwrap_or(0).clamp(0, 9) as usize)?),
                    "count" => Value::from(Rat::from(list.len() as i64)),
                    "sort" => whole_grid(Grid::row(stats::sorted(&list)?)?),
                    _ => {
                        let mut most = stats::most_common(&list)?;
                        if most.len() == 1 { Value::from_num(most.remove(0)) } else { whole_grid(Grid::row(most)?) }
                    }
                })
            }
            "corr" => stats::correlation(&grid(0)?.cells, &grid(1)?.cells).map(Value::from_num),
            "ttest" | "chitest" | "tint" => self.test(name, args, local, depth).map(|v| v.0),
            "rand" | "randint" | "randnorm" => {
                let all = (0..args.len()).map(|i| Ok(plain(go(i)?)?.to_f64())).collect::<Result<Vec<f64>, CalcError>>()?;
                // One, or as many as the last number says.
                let (one, many): (Box<dyn Fn() -> Num + '_>, Option<f64>) = match (name, &all[..]) {
                    ("rand", rest @ ([] | [_])) => (Box::new(|| Num::Real(stats::roll(&self.dice))), rest.first().copied()),
                    ("randint", &[a, b, ref rest @ ..]) if rest.len() < 2 && a <= b && a.fract() == 0.0 && b.fract() == 0.0 && b - a < 1e15 => (Box::new(move || Num::Exact(Rat::from((a + (stats::roll(&self.dice) * (b - a + 1.0)).floor()) as i64))), rest.first().copied()),
                    ("randnorm", &[m, s, ref rest @ ..]) if rest.len() < 2 && s > 0.0 => (Box::new(move || {
                        // Box and Muller: two flat ones make a round one.
                        let (u, v) = (1.0 - stats::roll(&self.dice), stats::roll(&self.dice));
                        Num::Real(m + s * (-2.0 * u.ln()).sqrt() * (2.0 * core::f64::consts::PI * v).cos())
                    }), rest.first().copied()),
                    ("rand", _) => return Err(CalcError::Domain("As in rand() or rand(10)")),
                    ("randint", _) => return Err(CalcError::Domain("As in randint(1,6) or randint(1,6,10)")),
                    _ => return Err(CalcError::Domain("As in randnorm(100,15) or randnorm(100,15,30)")),
                };
                match many {
                    None => Ok(Value::from_num(one())),
                    Some(n) if n >= 1.0 && n <= crate::grid::MOST_CELLS as f64 => Ok(whole_grid(Grid::row((0..n as usize).map(|_| one()).collect())?)),
                    Some(_) => Err(CalcError::Domain("From 1 to 400 of them")),
                }
            }
            _ if stats::CHANCES.contains(&name) => {
                let all = (0..args.len()).map(|i| plain(go(i)?)).collect::<Result<Vec<_>, _>>()?;
                if let ("binompdf", [Num::Exact(n), Num::Exact(p), Num::Exact(k)]) = (name, &all[..]) {
                    if let Some(r) = stats::binomial(n, p, k) {
                        return Ok(Value::from(r));
                    }
                }
                if all.iter().any(|n| matches!(n, Num::Grid(_) | Num::Complex(_))) {
                    return Err(CalcError::Domain("That needs plain numbers"));
                }
                let all: Vec<f64> = all.iter().map(Num::to_f64).collect();
                stats::chance(name, &all).unwrap_or(Err(CalcError::Syntax)).map(Value::from)
            }
            "det" => grid(0)?.det(&mut Vec::new()).map(Value::from_num),
            "inv" => match plain(go(0)?)? {
                Num::Grid(g) => g.inverse(&mut Vec::new()).map(whole_grid),
                n => Num::op(Op::Div, &Num::Exact(Rat::one()), &n).map(Value::from_num),
            },
            "tr" => Ok(whole_grid(grid(0)?.transpose())),
            "rref" => Ok(whole_grid(grid(0)?.rref(&mut Vec::new())?.0)),
            "rank" => Ok(Value::from(Rat::from(grid(0)?.rref(&mut Vec::new())?.1.len() as i64))),
            "trace" => grid(0)?.trace().map(Value::from_num),
            "id" => match whole(go(0)?)?.to_i64() {
                Some(n @ 1..=12) => Ok(whole_grid(Grid::identity(n as usize))),
                _ => Err(CalcError::Domain("At most 12 by 12")),
            },
            "dot" | "cross" | "norm" => {
                let a = grid(0)?;
                let b = if name == "norm" { a.clone() } else { grid(1)? };
                if a.cells.len() != b.cells.len() {
                    return Err(CalcError::Domain("They aren't the same length"));
                }
                match (name, &a.cells[..], &b.cells[..]) {
                    ("cross", [p, q, r], [x, y, z]) => {
                        let part = |a: &Num, b: &Num, c: &Num, d: &Num| Num::op(Op::Sub, &Num::op(Op::Mul, a, b)?, &Num::op(Op::Mul, c, d)?);
                        let cells = alloc::vec![part(q, z, r, y)?, part(r, x, p, z)?, part(p, y, q, x)?];
                        Ok(whole_grid(Grid { cells, ..a }))
                    }
                    ("cross", ..) => Err(CalcError::Domain("cross needs three numbers each")),
                    ("norm", ..) => Num::func(Func::Sqrt, &Grid::dot(&a.cells, &b.cells)?, self.angle).map(Value::from_num),
                    _ => Grid::dot(&a.cells, &b.cells).map(Value::from_num),
                }
            }
            "pick" => {
                // Where it stands, without copying all of it.
                let here = if let Some(Node::Name(n)) = args.first() { local.iter().rev().find(|l| l.0 == *n).map(|l| &l.1).or_else(|| self.number(n)).and_then(|v| v.num.grid()) } else { None };
                let made;
                let g = match here {
                    Some(g) => g,
                    None => {
                        made = grid(0)?;
                        &made
                    }
                };
                let at = |i: usize, most: usize| -> Result<usize, CalcError> { whole(go(i)?)?.to_i64().filter(|k| (1..=most as i64).contains(k)).map(|k| k as usize - 1).ok_or(CalcError::Domain("There is nothing at that place")) };
                let i = match args.len() {
                    // One number: along the list, or a whole row.
                    2 if g.is_list() => at(1, g.cells.len())?,
                    2 => {
                        let r = at(1, g.rows)?;
                        return Ok(whole_grid(Grid::row(g.cells[r * g.cols..][..g.cols].to_vec())?));
                    }
                    _ => at(1, g.rows)? * g.cols + at(2, g.cols)?,
                };
                Ok(Value::from_num(g.cells[i].clone()))
            }
            "eig" => Err(CalcError::Domain("That has to stand on its own")),
            "min" | "max" => {
                // The numbers in a list count as if each had been given.
                if let (1, Some(g)) = (args.len(), go(0)?.num.grid()) {
                    let better = |a: &Num, b: &Num| (a.to_f64() < b.to_f64()) == (name == "min");
                    return Ok(Value::from_num(g.cells.iter().fold(g.cells[0].clone(), |m, c| if better(c, &m) { c.clone() } else { m })));
                }
                let mut best = go(0)?;
                for i in 1..args.len() {
                    let v = go(i)?;
                    if v.dim != best.dim {
                        return Err(CalcError::Domain("Those don't measure the same thing"));
                    }
                    if (v.num.to_f64() < best.num.to_f64()) == (name == "min") {
                        best = v;
                    }
                }
                Ok(best)
            }
            "gcd" | "lcm" => {
                let mut out = whole(go(0)?)?.top().clone();
                for i in 1..args.len() {
                    let v = whole(go(i)?)?.top().clone();
                    let g = out.gcd(&v);
                    out = if name == "gcd" || g.is_zero() { g } else { out.mul(&v).divrem(&g).0 };
                }
                Rat::new(false, out, Nat::one()).map(Value::from).ok_or(CalcError::Overflow)
            }
            "ncr" | "npr" => {
                let (n, r) = (whole(go(0)?)?, whole(go(1)?)?);
                let (n, r) = (n.to_i64().filter(|n| (0..100_000).contains(n)), r.to_i64().filter(|&r| r >= 0));
                let (Some(n), Some(r)) = (n, r) else { return Err(CalcError::Domain("Those are too big, or below zero")) };
                if r > n {
                    return Ok(Value::from(Rat::zero()));
                }
                let k = if name == "ncr" { r.min(n - r) } else { r };
                let mut out = Nat::one();
                for i in 0..k {
                    out.mul_add_small((n - i) as u32, 0);
                    if name == "ncr" {
                        out.div_small(i as u32 + 1);
                    }
                    if out.limbs() > crate::big::MAX_LIMBS {
                        return Err(CalcError::Overflow);
                    }
                }
                Rat::new(false, out, Nat::one()).map(Value::from).ok_or(CalcError::Overflow)
            }
            // The remainder that is never negative, as clocks have it.
            "mod" => {
                let (a, b) = (plain(go(0)?)?, plain(go(1)?)?);
                let r = Num::op(Op::Mod, &a, &b)?;
                let wrong = r.to_f64() != 0.0 && (r.to_f64() < 0.0) != (b.to_f64() < 0.0);
                Ok(Value::from_num(if wrong { Num::op(Op::Add, &r, &b)? } else { r }))
            }
            "and" | "or" | "xor" => {
                let get = |i: usize| whole(go(i)?)?.to_i64().ok_or(CalcError::Domain("That needs 64 bits or fewer"));
                let mut out = get(0)?;
                for i in 1..args.len().max(2) {
                    let v = get(i)?;
                    out = match name {
                        "and" => out & v,
                        "or" => out | v,
                        _ => out ^ v,
                    };
                }
                Ok(Value::from(Rat::from(out)))
            }
            "re" | "im" | "conj" | "arg" | "cis" => {
                let part = |a: &Num| match name {
                    "re" => Ok(complex::parts(a).0),
                    "im" => Ok(complex::parts(a).1),
                    "conj" => complex::conj(a),
                    "arg" => complex::arg(a, self.angle),
                    _ => Ok(complex::make(Num::func(Func::Cos, a, self.angle)?, Num::func(Func::Sin, a, self.angle)?)),
                };
                match plain(go(0)?)? {
                    Num::Grid(g) => g.map(part).map(whole_grid),
                    n => part(&n).map(Value::from_num),
                }
            }
            "root" => {
                let (a, n) = (plain(go(0)?)?, plain(go(1)?)?);
                let k = n.exact().and_then(Rat::to_i64).filter(|k| *k != 0).ok_or(CalcError::Domain("Which root? As in root(8,3)"))?;
                let x = a.to_f64();
                if x < 0.0 && k % 2 == 0 {
                    return Err(CalcError::Domain("An even root needs x>=0"));
                }
                let guess = crate::functions::finite(x.abs().powf(1.0 / k as f64).copysign(x))?;
                // The third root of 27 is 3, exactly.
                let near = Rat::from(if guess.abs() < 1e15 { guess.round() as i64 } else { 0 });
                if a.exact().is_some() && near.pow(k).as_ref() == a.exact() {
                    return Ok(Value::from(near));
                }
                Ok(Value::from(guess))
            }
            "logb" => {
                let (x, b) = (plain(go(0)?)?.to_f64(), plain(go(1)?)?.to_f64());
                if x <= 0.0 || b <= 0.0 || b == 1.0 {
                    return Err(CalcError::Domain("log needs x>0"));
                }
                let v = x.ln() / b.ln();
                let near = v.round();
                Ok(Value::from(if (v - near).abs() < 1e-13 * v.abs().max(1.0) && b.powf(near) == x { near } else { v }))
            }
            "sum" | "prod" if args.len() == 1 => {
                let op = if name == "sum" { Op::Add } else { Op::Mul };
                let g = grid(0)?;
                g.cells[1..].iter().try_fold(g.cells[0].clone(), |s, c| Num::op(op, &s, c)).map(Value::from_num)
            }
            "sum" | "prod" => {
                let name_of = |i: usize| if let Some(Node::Name(n)) = args.get(i) { Ok(n.clone()) } else { Err(CalcError::Domain("As in sum(k^2,k,1,10)")) };
                let var = name_of(1)?;
                let (from, to) = (whole(go(2)?)?.to_i64(), whole(go(3)?)?.to_i64());
                let (Some(from), Some(to)) = (from, to) else { return Err(CalcError::Overflow) };
                if to.saturating_sub(from) >= 5000 {
                    return Err(CalcError::Domain("At most 5000 terms"));
                }
                let op = if name == "sum" { Op::Add } else { Op::Mul };
                let mut inner = local.to_vec();
                inner.push((var, Value::from(Rat::zero())));
                let last = inner.len() - 1;
                let mut out: Option<Value> = None;
                for k in from..=to {
                    inner[last].1 = Value::from(Rat::from(k));
                    let v = self.eval(&args[0], &inner, depth)?;
                    out = Some(match out {
                        Some(o) => binary(op, o, v)?,
                        None => v,
                    });
                }
                Ok(out.unwrap_or(Value::from(Rat::from((name == "prod") as i64))))
            }
            // diff(x^2,3) is the slope there; int(x^2,0,1) the area under it.
            "diff" | "int" => {
                let node = args.first().ok_or(CalcError::Syntax)?;
                let mut names = Vec::new();
                node.names(&mut names);
                names.retain(|n| self.known(n) == Known::No && !local.iter().any(|l| l.0 == *n));
                let x = match names.len() {
                    0 => "x".into(),
                    1 => names.swap_remove(0),
                    _ => return Err(CalcError::Domain("Only one unknown at a time")),
                };
                calculus::at_point(self, name, node, &x, args.len(), &|i| plain(go(i)?))
            }
            "prime" => {
                let n = whole(go(0)?)?;
                let v = n.top().to_u64().ok_or(CalcError::Domain("Too big to be sure"))?;
                Ok(Value::from(Rat::from((!n.is_negative() && is_prime(v)) as i64)))
            }
            "payment" | "grow" => {
                let all = (0..args.len()).map(|i| plain(go(i)?)).collect::<Result<Vec<_>, _>>()?;
                if name == "payment" {
                    return crate::money::payment(&all.iter().map(Num::to_f64).collect::<Vec<_>>()).map(Value::from);
                }
                match &all[..] {
                    [amount, rate, years] if rate.to_f64().abs() < 1.0 => {
                        let g = Num::op(Op::Pow, &Num::op(Op::Add, &Num::Exact(Rat::one()), rate)?, years)?;
                        Num::op(Op::Mul, amount, &g).map(Value::from_num)
                    }
                    [_, _, _] => Err(CalcError::Domain("Write the rate as 5%")),
                    _ => Err(CalcError::Domain("As in grow(1000,5%,10)")),
                }
            }
            "npv" => crate::money::worth(plain(go(0)?)?.to_f64(), &grid(1)?.cells).map(Value::from),
            "irr" => crate::money::even(&grid(0)?.cells).map(Value::from),
            "solve" | "factor" | "expand" | "apart" | "simplify" | "taylor" | "limit" => Err(CalcError::Domain("That has to stand on its own")),
            _ if crate::expr::CALLS.contains(&name) => Err(CalcError::Syntax),
            _ => Err(CalcError::Unknown(name.into())),
        }
    }
}

/// A temperature as read off a thermometer, which can't be added to another.
fn is_reading(v: &Value) -> bool { v.shown.as_ref().is_some_and(|u| !u.offset.is_zero()) }

impl Value {
    pub fn from_num(num: Num) -> Value { Value { num, dim: NONE, shown: None } }
}

fn binary(op: Op, a: Value, b: Value) -> Result<Value, CalcError> {
    let num = |a: &Value, b: &Value| Num::op(op, &a.num, &b.num);
    match op {
        Op::Add | Op::Sub | Op::Mod => {
            if a.dim != b.dim {
                return Err(match (kind_name(a.dim), kind_name(b.dim)) {
                    (Some(x), Some(y)) => CalcError::Say(format!("{x} and {} don't mix", y.to_lowercase())),
                    _ => CalcError::Domain("Those don't measure the same thing"),
                });
            }
            if is_reading(&a) && is_reading(&b) {
                if op != Op::Sub {
                    return Err(CalcError::Domain("Two temperatures don't add up"));
                }
                // The difference between two readings is a number of degrees.
                let mut unit = a.shown.clone();
                if let Some(u) = &mut unit {
                    u.offset = Rat::zero();
                }
                return Ok(Value { num: num(&a, &b)?, dim: a.dim, shown: unit });
            }
            let shown = if is_reading(&b) { b.shown.clone() } else { a.shown.clone().or(b.shown.clone()) };
            Ok(Value { num: num(&a, &b)?, dim: a.dim, shown })
        }
        Op::Mul | Op::Div => {
            if (is_reading(&a) || is_reading(&b)) && !(a.is_plain() && b.is_plain()) {
                return Err(CalcError::Domain("A temperature can't be multiplied"));
            }
            let mut dim = a.dim;
            for (d, e) in dim.iter_mut().zip(b.dim) {
                *d = if op == Op::Mul { d.saturating_add(e) } else { d.saturating_sub(e) };
            }
            // Twice 3 ft is 6 ft; 60 km/h for 2 h is in metres.
            let shown = if b.is_plain() { a.shown.clone() } else if a.is_plain() && op == Op::Mul { b.shown.clone() } else { None };
            Ok(Value { num: num(&a, &b)?, dim, shown: shown.filter(|_| dim != NONE) })
        }
        Op::Pow => {
            if !b.is_plain() {
                return Err(CalcError::Domain("That needs a number without a unit"));
            }
            if a.is_plain() {
                return Ok(Value::from_num(num(&a, &b)?));
            }
            let k = b.num.exact().and_then(Rat::to_i64).filter(|k| k.abs() <= 9).ok_or(CalcError::Domain("Units take whole powers"))?;
            Ok(Value { num: num(&a, &b)?, dim: a.dim.map(|d| d.saturating_mul(k as i8)), shown: None })
        }
    }
}

fn mul_mod(a: u64, b: u64, m: u64) -> u64 { (a as u128 * b as u128 % m as u128) as u64 }

fn pow_mod(mut a: u64, mut e: u64, m: u64) -> u64 {
    let mut out = 1 % m;
    a %= m;
    while e > 0 {
        if e & 1 == 1 {
            out = mul_mod(out, a, m);
        }
        a = mul_mod(a, a, m);
        e >>= 1;
    }
    out
}

/// Certain for every 64-bit number: these twelve bases are known to be enough.
pub fn is_prime(n: u64) -> bool {
    const P: [u64; 12] = [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];
    if n < 2 || P.iter().any(|&p| n % p == 0) {
        return P.contains(&n);
    }
    let s = (n - 1).trailing_zeros();
    P.iter().all(|&p| {
        let mut x = pow_mod(p, (n - 1) >> s, n);
        x == 1
            || (0..s).any(|_| {
                let hit = x == n - 1;
                x = mul_mod(x, x, n);
                hit
            })
    })
}

/// The primes in `n`, smallest first, and how many of each.
pub fn factors(mut n: u64) -> Vec<(u64, u32)> {
    let mut found = Vec::new();
    for p in core::iter::once(2).chain((3..1000).step_by(2)) {
        while n % p == 0 {
            found.push(p);
            n /= p;
        }
    }
    let mut todo = Vec::new();
    if n > 1 {
        todo.push(n);
    }
    while let Some(m) = todo.pop() {
        if is_prime(m) {
            found.push(m);
            continue;
        }
        // Pollard's rho, with another start whenever one goes round for nothing.
        let part = (1..).find_map(|c| {
            let step = |x: u64| ((x as u128 * x as u128 + c as u128) % m as u128) as u64;
            let (mut slow, mut fast) = (2, 2);
            loop {
                slow = step(slow);
                fast = step(step(fast));
                let (mut a, mut b) = (slow.abs_diff(fast), m);
                while b != 0 {
                    (a, b) = (b, a % b);
                }
                if a == m {
                    return None;
                }
                if a > 1 {
                    return Some(a);
                }
            }
        });
        if let Some(p) = part {
            todo.push(p);
            todo.push(m / p);
        }
    }
    found.sort_unstable();
    let mut out: Vec<(u64, u32)> = Vec::new();
    for p in found {
        match out.last_mut() {
            Some(l) if l.0 == p => l.1 += 1,
            _ => out.push((p, 1)),
        }
    }
    out
}
