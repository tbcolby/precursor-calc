//! Solving, slopes, areas, and derivatives as formulas.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::big::Rat;
use crate::complex;
use crate::eval::{Answer, Names, Num, Root, Value};
use crate::expr::{Compare, Known, Node};
use crate::format::format_decimal;
use crate::functions::{AngleMode, CalcError, Func, Op};
use crate::grid::Grid;
use crate::stats;

fn bin(op: Op, a: Node, b: Node) -> Node { Node::Bin(op, Box::new(a), Box::new(b)) }
fn fun(f: Func, a: Node) -> Node { Node::Fun(f, Box::new(a)) }
fn mul(a: Node, b: Node) -> Node { bin(Op::Mul, a, b) }
fn pow(a: Node, b: Node) -> Node { bin(Op::Pow, a, b) }

/// Put in what every name but `x` stands for, and open up the user's own functions.
pub fn expand(names: &Names, node: &Node, x: &str, depth: usize) -> Result<Node, CalcError> { expand_all(names, node, &[x], depth) }

pub fn expand_all(names: &Names, node: &Node, keep: &[&str], depth: usize) -> Result<Node, CalcError> {
    if depth > 24 {
        return Err(CalcError::Domain("That goes round in circles"));
    }
    let settled = |n: &Node| {
        let v = names.value(n)?;
        if v.is_plain() { Ok(Node::from(v.num)) } else { Err(CalcError::Domain("That needs a number without a unit")) }
    };
    match node {
        Node::Name(n) if keep.contains(&n.as_str()) => Ok(node.clone()),
        Node::Name(_) | Node::With(..) => settled(node),
        Node::Percent(a) => Ok(bin(Op::Div, expand_all(names, a, keep, depth)?, Node::num(100))),
        Node::Bin(op @ (Op::Add | Op::Sub), a, b) if matches!(**b, Node::Percent(_)) => {
            let (a, b) = (expand_all(names, a, keep, depth)?, expand_all(names, b, keep, depth)?);
            Ok(mul(a, bin(*op, Node::num(1), b)))
        }
        Node::Call(name, args) => {
            if let Some(f) = names.functions.iter().find(|f| f.name == *name) {
                if f.params.len() != args.len() {
                    return Err(CalcError::Say(format!("{name} takes {}", f.params.join(", "))));
                }
                if names.calls_itself(name) {
                    // It would never be written out in full.
                    return if keep.iter().any(|x| node.has(x)) { Err(CalcError::Domain("A function that calls itself can't be followed as x changes")) } else { settled(node) };
                }
                let args = args.iter().map(|a| expand_all(names, a, keep, depth)).collect::<Result<Vec<_>, _>>()?;
                return expand_all(names, &put_in(&f.body, &f.params, &args)?, keep, depth + 1);
            }
            if !keep.iter().any(|x| node.has(x)) {
                return settled(node);
            }
            node.map(&mut |n| expand_all(names, n, keep, depth))
        }
        _ => node.map(&mut |n| expand_all(names, n, keep, depth)),
    }
}

pub fn put_in(node: &Node, params: &[String], args: &[Node]) -> Result<Node, CalcError> {
    match node {
        Node::Name(n) => Ok(params.iter().position(|p| p == n).map_or_else(|| node.clone(), |i| args[i].clone())),
        _ => node.map(&mut |n| put_in(n, params, args)),
    }
}

/// An expression ready to be worked out hundreds of times, in rounded numbers.
#[derive(Clone, Debug)]
pub struct Quick {
    node: Fast,
    angle: AngleMode,
}

#[derive(Clone, Debug)]
enum Fast {
    Is(f64),
    /// Which of the unknowns.
    Of(usize),
    Neg(Box<Fast>),
    Bin(Op, Box<Fast>, Box<Fast>),
    Fun(Func, Box<Fast>),
    Two(Pair, Box<Fast>, Box<Fast>),
    Compare(Compare, Box<Fast>, Box<Fast>),
    /// A chance, such as `normpdf`.
    Chance(&'static str, Vec<Fast>),
    /// A question and what follows, over and over, and what is left.
    When(Vec<Fast>),
}

#[derive(Clone, Copy, Debug)]
enum Pair {
    Min,
    Max,
    Mod,
    Root,
    And,
    Or,
    Xor,
}

impl Quick {
    pub fn new(names: &Names, node: &Node, x: &str, angle: AngleMode) -> Result<Quick, CalcError> { Quick::of(names, node, &[x], angle) }

    /// With several unknowns, given in this order later.
    pub fn of(names: &Names, node: &Node, unknown: &[&str], angle: AngleMode) -> Result<Quick, CalcError> {
        fn ready(n: &Node, unknown: &[&str]) -> Result<Fast, CalcError> {
            let go = |n: &Node| ready(n, unknown).map(Box::new);
            let made = match n {
                Node::Num(r) => Fast::Is(r.to_f64()),
                Node::Real(v) => Fast::Is(*v),
                Node::Fun(f, _) if f.is_constant() => Fast::Is(f.evaluate(0.0, AngleMode::Radians)?),
                Node::Name(n) => Fast::Of(unknown.iter().position(|u| u == n).ok_or_else(|| CalcError::Unknown(n.clone()))?),
                Node::Neg(a) => Fast::Neg(go(a)?),
                Node::Bin(op, a, b) => Fast::Bin(*op, go(a)?, go(b)?),
                Node::Fun(f, a) => Fast::Fun(*f, go(a)?),
                Node::Compare(c, a, b) => Fast::Compare(*c, go(a)?, go(b)?),
                Node::Call(name, args) => match (name.as_str(), &args[..]) {
                    ("min" | "max", [first, rest @ ..]) => {
                        let which = if name == "min" { Pair::Min } else { Pair::Max };
                        rest.iter().try_fold(ready(first, unknown)?, |a, b| Ok(Fast::Two(which, Box::new(a), go(b)?)))?
                    }
                    ("mod", [a, b]) => Fast::Two(Pair::Mod, go(a)?, go(b)?),
                    ("root", [a, b]) => Fast::Two(Pair::Root, go(a)?, go(b)?),
                    ("and", [a, b]) => Fast::Two(Pair::And, go(a)?, go(b)?),
                    ("or", [a, b]) => Fast::Two(Pair::Or, go(a)?, go(b)?),
                    ("xor", [a, b]) => Fast::Two(Pair::Xor, go(a)?, go(b)?),
                    ("when", all) if all.len() % 2 == 1 => Fast::When(all.iter().map(|n| ready(n, unknown)).collect::<Result<_, _>>()?),
                    (name, all) => match stats::CHANCES.iter().find(|c| **c == name) {
                        Some(c) => Fast::Chance(c, all.iter().map(|n| ready(n, unknown)).collect::<Result<_, _>>()?),
                        None => return Err(CalcError::Domain("That can't be followed as x changes")),
                    },
                },
                _ => return Err(CalcError::Domain("That can't be followed as x changes")),
            };
            Ok(made)
        }
        Ok(Quick { node: ready(&expand_all(names, node, unknown, 0)?, unknown)?.settle(angle), angle })
    }

    /// Not a number wherever there is no answer.
    pub fn at(&self, x: f64) -> f64 { self.node.run(&[x], self.angle) }

    pub fn at_all(&self, x: &[f64]) -> f64 { self.node.run(x, self.angle) }

    /// The same with every unknown from number `from` on given its value.
    pub fn with(&self, from: usize, values: &[f64]) -> Quick {
        fn put(n: &Fast, from: usize, v: &[f64]) -> Fast {
            let go = |a: &Fast| Box::new(put(a, from, v));
            match n {
                Fast::Of(i) if *i >= from => Fast::Is(v[*i - from]),
                Fast::Is(_) | Fast::Of(_) => n.clone(),
                Fast::Neg(a) => Fast::Neg(go(a)),
                Fast::Fun(f, a) => Fast::Fun(*f, go(a)),
                Fast::Bin(op, a, b) => Fast::Bin(*op, go(a), go(b)),
                Fast::Two(p, a, b) => Fast::Two(*p, go(a), go(b)),
                Fast::Compare(c, a, b) => Fast::Compare(*c, go(a), go(b)),
                Fast::Chance(c, all) => Fast::Chance(c, all.iter().map(|a| put(a, from, v)).collect()),
                Fast::When(all) => Fast::When(all.iter().map(|a| put(a, from, v)).collect()),
            }
        }
        Quick { node: put(&self.node, from, values).settle(self.angle), angle: self.angle }
    }
}

impl Fast {
    fn is_fixed(&self) -> bool { matches!(self, Fast::Is(_)) }

    /// Work out once whatever doesn't change.
    fn settle(self, angle: AngleMode) -> Fast {
        let go = |a: Box<Fast>| Box::new(a.settle(angle));
        let n = match self {
            Fast::Neg(a) => Fast::Neg(go(a)),
            Fast::Fun(f, a) => Fast::Fun(f, go(a)),
            Fast::Bin(op, a, b) => Fast::Bin(op, go(a), go(b)),
            Fast::Compare(c, a, b) => Fast::Compare(c, go(a), go(b)),
            Fast::Two(p, a, b) => Fast::Two(p, go(a), go(b)),
            Fast::Chance(c, all) => Fast::Chance(c, all.into_iter().map(|a| a.settle(angle)).collect()),
            Fast::When(all) => Fast::When(all.into_iter().map(|a| a.settle(angle)).collect()),
            n => return n,
        };
        let fixed = match &n {
            Fast::Neg(a) | Fast::Fun(_, a) => a.is_fixed(),
            Fast::Bin(_, a, b) | Fast::Two(_, a, b) | Fast::Compare(_, a, b) => a.is_fixed() && b.is_fixed(),
            Fast::Chance(_, all) | Fast::When(all) => all.iter().all(Fast::is_fixed),
            _ => false,
        };
        if fixed { Fast::Is(n.run(&[], angle)) } else { n }
    }

    fn run(&self, x: &[f64], angle: AngleMode) -> f64 {
        match self {
            Fast::Is(v) => *v,
            Fast::Of(i) => x[*i],
            Fast::Neg(a) => -a.run(x, angle),
            Fast::Bin(op, a, b) => {
                let (p, q) = (a.run(x, angle), b.run(x, angle));
                match op {
                    Op::Add => p + q,
                    Op::Sub => p - q,
                    Op::Mul => p * q,
                    Op::Pow if q == 2.0 => p * p,
                    Op::Pow if q == 3.0 => p * p * p,
                    op => op.evaluate(p, q).unwrap_or(f64::NAN),
                }
            }
            Fast::Fun(f, a) => f.evaluate(a.run(x, angle), angle).unwrap_or(f64::NAN),
            Fast::Compare(c, a, b) => order(a.run(x, angle), b.run(x, angle)).map_or(f64::NAN, |o| c.holds(o) as u8 as f64),
            Fast::Chance(name, all) => {
                let mut v = [0.0; 4];
                if all.len() > 4 {
                    return f64::NAN;
                }
                v.iter_mut().zip(all).for_each(|(v, a)| *v = a.run(x, angle));
                stats::chance(name, &v[..all.len()]).and_then(Result::ok).unwrap_or(f64::NAN)
            }
            Fast::When(all) => {
                for pair in all.chunks(2) {
                    let [test, then] = pair else { return pair[0].run(x, angle) };
                    let t = test.run(x, angle);
                    if t.is_nan() || t != 0.0 {
                        return if t.is_nan() { t } else { then.run(x, angle) };
                    }
                }
                f64::NAN
            }
            Fast::Two(which, a, b) => {
                let (p, q) = (a.run(x, angle), b.run(x, angle));
                match which {
                    _ if p.is_nan() || q.is_nan() => f64::NAN,
                    Pair::And | Pair::Or | Pair::Xor if p.fract() != 0.0 || q.fract() != 0.0 => f64::NAN,
                    Pair::And => (p as i64 & q as i64) as f64,
                    Pair::Or => (p as i64 | q as i64) as f64,
                    Pair::Xor => (p as i64 ^ q as i64) as f64,
                    Pair::Min => p.min(q),
                    Pair::Max => p.max(q),
                    Pair::Mod if q == 0.0 => f64::NAN,
                    Pair::Mod => p - q * (p / q).floor(),
                    // The third root of -8 is -2.
                    Pair::Root if p < 0.0 && q % 2.0 != 0.0 && q == q.trunc() => -(-p).powf(1.0 / q),
                    Pair::Root => p.powf(1.0 / q),
                }
            }
        }
    }
}

// ---- formulas ----

/// Tidy a formula: like terms together, numbers in front, nothing times one.
pub fn simplify(node: &Node) -> Node {
    match node {
        Node::Neg(_) | Node::Bin(Op::Add | Op::Sub, ..) => {
            let mut terms: Vec<(Rat, Node)> = Vec::new();
            if gather_sum(node, &Rat::one(), &mut terms).is_none() {
                return node.clone();
            }
            terms.retain(|t| !t.0.is_zero());
            // What is taken away goes last, so that nothing starts with a minus for no reason.
            if let Some(i) = terms.iter().position(|t| !t.0.is_negative()) {
                if terms[0].0.is_negative() {
                    let t = terms.remove(i);
                    terms.insert(0, t);
                }
            }
            let mut out: Option<Node> = None;
            for (k, body) in terms {
                out = Some(match out {
                    None => scale(k, body),
                    Some(o) if k.is_negative() => bin(Op::Sub, o, scale(k.neg(), body)),
                    Some(o) => bin(Op::Add, o, scale(k, body)),
                });
            }
            out.unwrap_or(Node::num(0))
        }
        Node::Bin(Op::Mul | Op::Div | Op::Pow, ..) => {
            let mut k = Rat::one();
            let mut parts: Vec<(Node, Node)> = Vec::new();
            if gather_product(node, &Node::num(1), &mut k, &mut parts).is_none() {
                return node.clone();
            }
            if k.is_zero() {
                return Node::num(0);
            }
            build_product(k, parts)
        }
        Node::Fun(f, a) => {
            let a = simplify(a);
            // sin(-x) is -sin(x), and cos(-x) is cos(x).
            if let Some(p) = without_minus(&a) {
                match f {
                    Func::Sin | Func::Tan | Func::Asin | Func::Atan | Func::Sinh | Func::Tanh | Func::Asinh | Func::Atanh | Func::Cbrt => return simplify(&Node::Neg(Box::new(fun(*f, p)))),
                    Func::Cos | Func::Cosh | Func::Abs => return simplify(&fun(*f, p)),
                    _ => {}
                }
            }
            match (f, &a) {
                (Func::Ln, Node::Bin(Op::Pow, e, x)) if matches!(**e, Node::Fun(Func::E, _)) => (**x).clone(),
                (Func::Ln, Node::Fun(Func::E, _)) => Node::num(1),
                (Func::Ln, Node::Num(r)) if r.is_one() => Node::num(0),
                (Func::Exp, Node::Num(r)) if r.is_zero() => Node::num(1),
                (Func::Square, _) => simplify(&pow(a, Node::num(2))),
                (Func::Cube, _) => simplify(&pow(a, Node::num(3))),
                (Func::Reciprocal, _) => simplify(&pow(a, Node::num(-1))),
                (Func::Negate, _) => simplify(&Node::Neg(Box::new(a))),
                (Func::Sqrt, Node::Num(r)) => r.sqrt().map_or_else(|| fun(Func::Sqrt, a.clone()), Node::Num),
                _ => fun(*f, a),
            }
        }
        _ => node.clone(),
    }
}

/// The same with the other sign, if it starts with a minus.
fn without_minus(n: &Node) -> Option<Node> {
    match n {
        Node::Neg(a) => Some(simplify(a)),
        Node::Num(r) if r.is_negative() => Some(Node::Num(r.neg())),
        Node::Bin(op @ (Op::Mul | Op::Div), a, b) => without_minus(a).map(|a| simplify(&bin(*op, a, (**b).clone()))),
        _ => None,
    }
}

fn scale(k: Rat, body: Node) -> Node {
    if matches!(&body, Node::Num(r) if r.is_one()) {
        return Node::Num(k);
    }
    let mut parts = Vec::new();
    let mut c = k.clone();
    match gather_product(&body, &Node::num(1), &mut c, &mut parts) {
        Some(()) => build_product(c, parts),
        None => mul(Node::Num(k), body),
    }
}

fn gather_sum(n: &Node, sign: &Rat, out: &mut Vec<(Rat, Node)>) -> Option<()> {
    match n {
        Node::Neg(a) => gather_sum(a, &sign.neg(), out),
        Node::Bin(op @ (Op::Add | Op::Sub), a, b) => {
            gather_sum(a, sign, out)?;
            gather_sum(b, &if *op == Op::Add { sign.clone() } else { sign.neg() }, out)
        }
        _ => {
            let s = simplify(n);
            if matches!(s, Node::Neg(_) | Node::Bin(Op::Add | Op::Sub, ..)) {
                return gather_sum(&s, sign, out);
            }
            let (mut k, mut parts) = (sign.clone(), Vec::new());
            gather_product(&s, &Node::num(1), &mut k, &mut parts)?;
            let body = build_product(Rat::one(), parts);
            match out.iter_mut().find(|t| t.1 == body) {
                Some(t) => t.0 = t.0.add(&k)?,
                None => out.push((k, body)),
            }
            Some(())
        }
    }
}

/// Take a product apart into a number and things raised to powers.
fn gather_product(n: &Node, e: &Node, k: &mut Rat, out: &mut Vec<(Node, Node)>) -> Option<()> {
    let whole = |e: &Node| if let Node::Num(r) = e { r.to_i64() } else { None };
    let times = |a: &Node, b: &Node| match (a, b) {
        (Node::Num(x), Node::Num(y)) => x.mul(y).map(Node::Num),
        (Node::Num(x), b) if x.is_one() => Some(b.clone()),
        (a, Node::Num(y)) if y.is_one() => Some(a.clone()),
        _ => Some(simplify(&mul(a.clone(), b.clone()))),
    };
    match n {
        Node::Bin(Op::Mul, a, b) => {
            gather_product(a, e, k, out)?;
            gather_product(b, e, k, out)
        }
        Node::Bin(Op::Div, a, b) => {
            gather_product(a, e, k, out)?;
            gather_product(b, &times(e, &Node::num(-1))?, k, out)
        }
        Node::Neg(a) if whole(e).is_some() => {
            if whole(e)? % 2 != 0 {
                *k = k.neg();
            }
            gather_product(a, e, k, out)
        }
        // (x^2)^(1/2) is |x|, so powers only join when the outer one is whole.
        Node::Bin(Op::Pow, a, b) if whole(e).is_some() => gather_product(a, &times(&simplify(b), e)?, k, out),
        Node::Num(r) if whole(e).is_some() => {
            let p = r.pow(whole(e)?)?;
            *k = k.mul(&p)?;
            Some(())
        }
        _ => {
            let base = simplify(n);
            if base != *n {
                return gather_product(&base, e, k, out);
            }
            match out.iter_mut().find(|p| p.0 == base) {
                Some(p) => p.1 = simplify(&bin(Op::Add, p.1.clone(), e.clone())),
                None => out.push((base, e.clone())),
            }
            Some(())
        }
    }
}

fn build_product(k: Rat, parts: Vec<(Node, Node)>) -> Node {
    let (mut top, mut bottom): (Option<Node>, Option<Node>) = (None, None);
    let join = |side: &mut Option<Node>, n: Node| *side = Some(side.take().map_or(n.clone(), |s| mul(s, n)));
    if !k.top().is_one() {
        if let Some(n) = Rat::new(false, k.top().clone(), crate::big::Nat::one()) {
            join(&mut top, Node::Num(n));
        }
    }
    if !k.bottom().is_one() {
        if let Some(n) = Rat::new(false, k.bottom().clone(), crate::big::Nat::one()) {
            join(&mut bottom, Node::Num(n));
        }
    }
    for (base, e) in parts {
        match e {
            Node::Num(r) if r.is_zero() => {}
            Node::Num(r) => {
                let up = r.abs();
                let n = if up.is_one() { base } else { pow(base, Node::Num(up)) };
                join(if r.is_negative() { &mut bottom } else { &mut top }, n);
            }
            e => join(&mut top, pow(base, e)),
        }
    }
    let one = || Node::num(1);
    let out = match (top, bottom) {
        (t, None) => t.unwrap_or_else(one),
        (t, Some(b)) => match (t.unwrap_or_else(one), b) {
            (Node::Num(a), Node::Num(b)) if a.div(&b).is_some() => Node::Num(a.div(&b).unwrap_or(a)),
            (t, b) => bin(Op::Div, t, b),
        },
    };
    match out {
        Node::Num(r) if k.is_negative() => Node::Num(r.neg()),
        n if k.is_negative() => Node::Neg(Box::new(n)),
        n => n,
    }
}

/// d/dx, with angles in radians. Each rule used is written down.
pub fn differentiate(n: &Node, x: &str, steps: &mut Vec<(&'static str, String)>) -> Result<Node, CalcError> {
    if !n.has(x) {
        return Ok(Node::num(0));
    }
    let one = Node::num(1);
    let (rule, d) = match n {
        Node::Name(_) => return Ok(one),
        // Flat on both sides of where it changes.
        Node::Compare(..) => return Ok(Node::num(0)),
        Node::Neg(a) => return Ok(simplify(&Node::Neg(Box::new(differentiate(a, x, steps)?)))),
        Node::Bin(op @ (Op::Add | Op::Sub), a, b) => {
            let (p, q) = (differentiate(a, x, steps)?, differentiate(b, x, steps)?);
            ("Term by term", bin(*op, p, q))
        }
        Node::Bin(Op::Mul, a, b) if !a.has(x) => ("A number in front stays", mul((**a).clone(), differentiate(b, x, steps)?)),
        Node::Bin(Op::Mul, a, b) if !b.has(x) => ("A number in front stays", mul((**b).clone(), differentiate(a, x, steps)?)),
        Node::Bin(Op::Mul, a, b) => {
            let (p, q) = (differentiate(a, x, steps)?, differentiate(b, x, steps)?);
            ("Product rule", bin(Op::Add, mul(p, (**b).clone()), mul((**a).clone(), q)))
        }
        Node::Bin(Op::Div, a, b) if !b.has(x) => ("A number below stays", bin(Op::Div, differentiate(a, x, steps)?, (**b).clone())),
        Node::Bin(Op::Div, a, b) => {
            let (p, q) = (differentiate(a, x, steps)?, differentiate(b, x, steps)?);
            ("Quotient rule", bin(Op::Div, bin(Op::Sub, mul(p, (**b).clone()), mul((**a).clone(), q)), pow((**b).clone(), Node::num(2))))
        }
        Node::Bin(Op::Pow, a, b) if !b.has(x) => {
            let inner = differentiate(a, x, steps)?;
            let less = simplify(&bin(Op::Sub, (**b).clone(), one));
            let rule = if matches!(**a, Node::Name(_)) { "Power rule" } else { "Power rule, then what is inside" };
            (rule, mul(mul((**b).clone(), pow((**a).clone(), less)), inner))
        }
        Node::Bin(Op::Pow, a, b) if !a.has(x) => {
            let inner = differentiate(b, x, steps)?;
            ("A power of a number", mul(mul(n.clone(), fun(Func::Ln, (**a).clone())), inner))
        }
        Node::Bin(Op::Pow, a, b) => {
            // a^b is e^(b ln a)
            let inside = mul((**b).clone(), fun(Func::Ln, (**a).clone()));
            let d = differentiate(&inside, x, steps)?;
            ("Take logs first", mul(n.clone(), d))
        }
        Node::Fun(f, a) => {
            let (u, u2) = (|| (**a).clone(), || pow((**a).clone(), Node::num(2)));
            let recip = |n: Node| bin(Op::Div, Node::num(1), n);
            let ln_of = |v: i64| fun(Func::Ln, Node::num(v));
            let outer = match f {
                Func::Sin => fun(Func::Cos, u()),
                Func::Cos => Node::Neg(Box::new(fun(Func::Sin, u()))),
                Func::Tan => recip(pow(fun(Func::Cos, u()), Node::num(2))),
                Func::Asin => recip(fun(Func::Sqrt, bin(Op::Sub, one, u2()))),
                Func::Acos => Node::Neg(Box::new(recip(fun(Func::Sqrt, bin(Op::Sub, one, u2()))))),
                Func::Atan => recip(bin(Op::Add, u2(), one)),
                Func::Sinh => fun(Func::Cosh, u()),
                Func::Cosh => fun(Func::Sinh, u()),
                Func::Tanh => recip(pow(fun(Func::Cosh, u()), Node::num(2))),
                Func::Asinh => recip(fun(Func::Sqrt, bin(Op::Add, u2(), one))),
                Func::Acosh => recip(fun(Func::Sqrt, bin(Op::Sub, u2(), one))),
                Func::Atanh => recip(bin(Op::Sub, one, u2())),
                Func::Ln => recip(u()),
                Func::Log => recip(mul(u(), ln_of(10))),
                Func::Log2 => recip(mul(u(), ln_of(2))),
                Func::Exp => n.clone(),
                Func::Exp10 => mul(n.clone(), ln_of(10)),
                Func::Sqrt => recip(mul(Node::num(2), n.clone())),
                Func::Cbrt => recip(mul(Node::num(3), pow(n.clone(), Node::num(2)))),
                Func::Abs => bin(Op::Div, u(), n.clone()),
                Func::Square => mul(Node::num(2), u()),
                Func::Cube => mul(Node::num(3), u2()),
                Func::Reciprocal => Node::Neg(Box::new(pow(u(), Node::num(-2)))),
                Func::Negate => Node::num(-1),
                Func::Floor | Func::Ceil | Func::Round | Func::Factorial | Func::Pi | Func::E => return Err(CalcError::Domain("I don't have a rule for that one")),
            };
            let inner = differentiate(a, x, steps)?;
            (if matches!(**a, Node::Name(_)) { "By the table" } else { "Chain rule" }, mul(outer, inner))
        }
        _ => return Err(CalcError::Domain("I don't have a rule for that one")),
    };
    let d = simplify(&d);
    let line = format!("{} -> {}", n.text(), d.text());
    if steps.last().is_none_or(|s| s.1 != line) {
        steps.push((rule, line));
    }
    Ok(d)
}

pub const RADIANS: &str = "Angles are in radians.";

/// `diff(…, at)` and `int(…, from, to)`.
pub fn at_point(names: &Names, which: &str, node: &Node, x: &str, args: usize, arg: &dyn Fn(usize) -> Result<Num, CalcError>) -> Result<Value, CalcError> {
    let mut radians = names.clone();
    radians.angle = AngleMode::Radians;
    if which == "diff" {
        if args != 2 {
            return Err(CalcError::Domain("As in diff(x^2,3)"));
        }
        let mut steps = Vec::new();
        let d = differentiate(&expand(names, node, x, 0)?, x, &mut steps)?;
        return radians.eval(&d, &[(x.into(), Value::from_num(arg(1)?))], 0);
    }
    if args != 3 {
        return Err(CalcError::Domain("As in int(x^2,0,1)"));
    }
    let (a, b) = (arg(1)?, arg(2)?);
    // Polynomials have an exact area.
    if let (Some(p), Some(from), Some(to)) = (polynomial(&expand(names, node, x, 0)?, x), a.exact(), b.exact()) {
        let area = || {
            let mut sum = Rat::zero();
            for (i, c) in p.iter().enumerate() {
                let k = i as i64 + 1;
                sum = sum.add(&c.div(&Rat::from(k))?.mul(&to.pow(k)?.sub(&from.pow(k)?)?)?)?;
            }
            Some(sum)
        };
        if let Some(v) = area() {
            return Ok(Value::from(v));
        }
    }
    integrate(&Quick::new(names, node, x, AngleMode::Radians)?, a.to_f64(), b.to_f64()).map(Value::from)
}

/// The area under `f`, by Gauss and Legendre's seven points and Kronrod's
/// fifteen, halving wherever the two don't agree.
pub fn integrate(f: &Quick, a: f64, b: f64) -> Result<f64, CalcError> {
    #[allow(clippy::excessive_precision)]
    const K: [(f64, f64, f64); 8] = [
        (0.991_455_371_120_812_639_2, 0.022_935_322_010_529_224_96, 0.0),
        (0.949_107_912_342_758_524_5, 0.063_092_092_629_978_553_29, 0.129_484_966_168_869_693_3),
        (0.864_864_423_359_769_072_8, 0.104_790_010_322_250_183_8, 0.0),
        (0.741_531_185_599_394_439_9, 0.140_653_259_715_525_918_7, 0.279_705_391_489_276_667_9),
        (0.586_087_235_467_691_130_3, 0.169_004_726_639_267_902_8, 0.0),
        (0.405_845_151_377_397_166_9, 0.190_350_578_064_785_409_9, 0.381_830_050_505_118_944_9),
        (0.207_784_955_007_898_467_6, 0.204_432_940_075_298_892_4, 0.0),
        (0.0, 0.209_482_141_084_727_828_0, 0.417_959_183_673_469_387_8),
    ];
    let panel = |a: f64, b: f64| {
        let (mid, half) = ((a + b) / 2.0, (b - a) / 2.0);
        let (mut k, mut g) = (0.0, 0.0);
        for (x, wk, wg) in K {
            let v = if x == 0.0 { f.at(mid) } else { f.at(mid - half * x) + f.at(mid + half * x) };
            k += wk * v;
            g += wg * v;
        }
        (k * half, (k - g).abs() * half.abs())
    };
    if a == b {
        return Ok(0.0);
    }
    let mut todo = alloc::vec![(a, b, panel(a, b))];
    for _ in 0..160 {
        let total: f64 = todo.iter().map(|t| t.2 .0).sum();
        let doubt: f64 = todo.iter().map(|t| t.2 .1).sum();
        if doubt <= 1e-12 * total.abs().max(1e-3) {
            return crate::functions::finite(total);
        }
        let worst = (0..todo.len()).max_by(|&i, &j| todo[i].2 .1.total_cmp(&todo[j].2 .1)).unwrap_or(0);
        let (a, b, _) = todo.swap_remove(worst);
        let mid = (a + b) / 2.0;
        todo.push((a, mid, panel(a, mid)));
        todo.push((mid, b, panel(mid, b)));
    }
    let total: f64 = todo.iter().map(|t| t.2 .0).sum();
    let doubt: f64 = todo.iter().map(|t| t.2 .1).sum();
    if doubt <= 1e-7 * total.abs().max(1e-2) { crate::functions::finite(total) } else { Err(CalcError::Domain("That area doesn't settle")) }
}

// ---- solving ----

/// The numbers in front of 1, x, x^2 and so on, if that is all there is and they are exact.
pub fn polynomial(n: &Node, x: &str) -> Option<Vec<Rat>> { coefficients(n, x)?.iter().map(|c| c.exact().cloned()).collect() }

/// The same, whatever sort of numbers they are.
pub fn coefficients(n: &Node, x: &str) -> Option<Vec<Num>> {
    const MOST: usize = 12;
    let zero = || Num::Exact(Rat::zero());
    let one = || Num::Exact(Rat::one());
    let trim = |mut v: Vec<Num>| {
        while v.len() > 1 && v.last().is_some_and(|c| c.size() == 0.0) {
            v.pop();
        }
        v
    };
    let times = |a: &[Num], b: &[Num]| {
        if a.len() + b.len() - 1 > MOST + 1 {
            return None;
        }
        let mut out = alloc::vec![zero(); a.len() + b.len() - 1];
        for (i, p) in a.iter().enumerate() {
            for (j, q) in b.iter().enumerate() {
                out[i + j] = Num::op(Op::Add, &out[i + j], &Num::op(Op::Mul, p, q).ok()?).ok()?;
            }
        }
        Some(trim(out))
    };
    match n {
        Node::Num(r) => Some(alloc::vec![Num::Exact(r.clone())]),
        Node::Real(v) => Some(alloc::vec![Num::Real(*v)]),
        Node::Name(m) if m == x => Some(alloc::vec![zero(), one()]),
        Node::Name(m) if m == "i" => Some(alloc::vec![complex::make(zero(), one())]),
        Node::Neg(a) | Node::Fun(Func::Negate, a) => coefficients(a, x)?.iter().map(|c| Num::op(Op::Sub, &zero(), c).ok()).collect(),
        Node::Fun(f @ (Func::Square | Func::Cube), a) => coefficients(&pow((**a).clone(), Node::num(if *f == Func::Square { 2 } else { 3 })), x),
        // A function of a plain number is a plain number. Angles are left to the search.
        Node::Fun(f, a) if !n.has(x) && !n.has_angle() => match &coefficients(a, x)?[..] {
            [c] => Some(alloc::vec![Num::func(*f, c, AngleMode::Radians).ok()?]),
            _ => None,
        },
        Node::Bin(op @ (Op::Add | Op::Sub), a, b) => {
            let (a, b) = (coefficients(a, x)?, coefficients(b, x)?);
            let at = |v: &[Num], i: usize| v.get(i).cloned().unwrap_or(zero());
            let sum = (0..a.len().max(b.len())).map(|i| Num::op(*op, &at(&a, i), &at(&b, i)).ok());
            Some(trim(sum.collect::<Option<Vec<_>>>()?))
        }
        Node::Bin(Op::Mul, a, b) => times(&coefficients(a, x)?, &coefficients(b, x)?),
        Node::Bin(Op::Div, a, b) => match &coefficients(b, x)?[..] {
            [d] if d.size() != 0.0 => coefficients(a, x)?.iter().map(|c| Num::op(Op::Div, c, d).ok()).collect(),
            _ => None,
        },
        Node::Bin(Op::Pow, a, b) => {
            let k = match &coefficients(b, x)?[..] {
                [k] => k.clone(),
                _ => return None,
            };
            let base = coefficients(a, x)?;
            if let [c] = &base[..] {
                return Some(alloc::vec![Num::op(Op::Pow, c, &k).ok()?]);
            }
            let k = k.exact()?.to_i64().filter(|k| (0..=MOST as i64).contains(k))?;
            let mut out = alloc::vec![one()];
            for _ in 0..k {
                out = times(&out, &base)?;
            }
            Some(out)
        }
        _ => None,
    }
}

fn value_at(p: &[Rat], x: &Rat) -> Option<Rat> {
    let mut v = Rat::zero();
    for c in p.iter().rev() {
        v = v.mul(x)?.add(c)?;
    }
    Some(v)
}

/// A fraction that makes `p` nothing, found by the rational root theorem.
fn neat_root(p: &[Rat]) -> Option<Rat> {
    if p[0].is_zero() {
        return Some(Rat::zero());
    }
    // Clear the fractions first.
    let mut l = crate::big::Nat::one();
    for c in p {
        l = l.mul(c.bottom()).divrem(&l.gcd(c.bottom())).0;
    }
    let l = Rat::new(false, l, crate::big::Nat::one())?;
    let whole = |c: &Rat| c.mul(&l)?.abs().to_i64().filter(|&v| v <= 1_000_000);
    let divisors = |n: i64| (1..=n).take_while(|d| d * d <= n).filter(|d| n % d == 0).flat_map(|d| [d, n / d]).collect::<Vec<_>>();
    let (first, last) = (divisors(whole(&p[0])?), divisors(whole(p.last()?)?));
    if first.len() * last.len() > 600 {
        return None;
    }
    for &a in &first {
        for &b in &last {
            for a in [a, -a] {
                let r = Rat::ratio(a, b as u64);
                if value_at(p, &r)?.is_zero() {
                    return Some(r);
                }
            }
        }
    }
    None
}

/// `a + b*sqrt(r)`, as it is written by hand.
fn surd(p: &Rat, q: &Rat, r: u64, imaginary: bool) -> String {
    let mut tail = String::new();
    let up = q.abs();
    if !up.top().is_one() || (r == 1 && !imaginary) {
        tail.push_str(&up.top().text());
    }
    if r != 1 {
        tail.push_str(&format!("sqrt({r})"));
    }
    if imaginary {
        tail.push('i');
    }
    if !up.is_whole() {
        tail.push_str(&format!("/{}", up.bottom().text()));
    }
    let sign = if q.is_negative() { "-" } else { "+" };
    if p.is_zero() { format!("{}{tail}", if q.is_negative() { "-" } else { "" }) } else { format!("{} {sign} {tail}", p.text()) }
}

/// Both answers to a quadratic, exactly.
fn quadratic(p: &[Rat]) -> Option<Vec<Root>> {
    let (c, b, a) = (&p[0], &p[1], &p[2]);
    let two_a = a.add(a)?;
    let disc = b.mul(b)?.sub(&a.mul(c)?.mul(&Rat::from(4))?)?;
    let mid = b.neg().div(&two_a)?;
    if disc.is_zero() {
        return Some(alloc::vec![neat(&mid)]);
    }
    // sqrt(n/d) = sqrt(n*d)/d; take the squares out of n*d.
    let under = disc.top().mul(disc.bottom()).to_u64()?;
    let (mut out, mut left) = (1u64, 1u64);
    for (q, k) in crate::eval::factors(under) {
        out = out.checked_mul(q.checked_pow(k / 2)?)?;
        left *= if k % 2 == 1 { q } else { 1 };
    }
    let part = Rat::new(false, crate::big::Nat::from(out), disc.bottom().clone())?.div(&two_a)?.abs();
    let far = disc.is_negative();
    let both = [part.neg(), part].map(|q| {
        if left == 1 && !far {
            return neat(&mid.add(&q).unwrap_or(Rat::zero()));
        }
        let away = q.to_f64() * (left as f64).sqrt();
        let text = surd(&mid, &q, left, far);
        if far { Root { text, re: mid.to_f64(), im: away } } else { Root { text, re: mid.to_f64() + away, im: 0.0 } }
    });
    Some(both.to_vec())
}

fn neat(r: &Rat) -> Root { Root { text: r.text(), re: r.to_f64(), im: 0.0 } }

impl Root {
    pub fn is_real(&self) -> bool { self.im == 0.0 }

    pub fn from_pair((re, im): (f64, f64)) -> Root {
        let n = complex::make(Num::Real(re), Num::Real(im));
        Root { text: Value::from_num(n).text(crate::functions::NumberBase::Decimal), re, im }
    }
}

/// Every root of a polynomial: written down exactly if that can be done.
fn poly_roots(p: &[Num]) -> Result<(Vec<Root>, &'static str), CalcError> {
    let mut roots = Vec::new();
    if let Some(mut p) = p.iter().map(|c| c.exact().cloned()).collect::<Option<Vec<Rat>>>() {
        let twice = "Some of them count twice.";
        let whole = p.len() - 1;
        // Take the neat answers out one at a time; what is left may be a quadratic.
        while p.len() > 3 {
            let Some(r) = neat_root(&p) else { break };
            roots.push(neat(&r));
            let mut q = alloc::vec![Rat::zero(); p.len() - 1];
            let mut carry = Rat::zero();
            for i in (1..p.len()).rev() {
                carry = p[i].add(&carry.mul(&r).ok_or(CalcError::Overflow)?).ok_or(CalcError::Overflow)?;
                q[i - 1] = carry.clone();
            }
            p = q;
        }
        let rest = match p.len() {
            2 => p[0].neg().div(&p[1]).map(|r| alloc::vec![neat(&r)]),
            3 => quadratic(&p),
            _ => None,
        };
        if let Some(rest) = rest {
            roots.extend(rest);
            return Ok(tidy(roots, whole, "", twice));
        }
        let left: Vec<Num> = p.into_iter().map(Num::Exact).collect();
        roots.extend(complex::all_roots(&left).ok_or(CalcError::Overflow)?.into_iter().map(Root::from_pair));
        return Ok(tidy(roots, whole, "Rounded: these can't be written with roots of fractions.", twice));
    }
    roots.extend(complex::all_roots(p).ok_or(CalcError::Overflow)?.into_iter().map(Root::from_pair));
    Ok(tidy(roots, 0, "Rounded.", "Rounded."))
}

/// Plain ones first, smallest first; each of them once.
fn tidy(mut roots: Vec<Root>, whole: usize, note: &'static str, twice: &'static str) -> (Vec<Root>, &'static str) {
    roots.sort_by(|a, b| b.is_real().cmp(&a.is_real()).then(a.re.total_cmp(&b.re)).then(a.im.total_cmp(&b.im)));
    roots.dedup_by(|a, b| a.text == b.text);
    let less = roots.len() < whole;
    (roots, if less { twice } else { note })
}

/// The numbers a grid only stretches by, and the directions they go with.
pub fn eigen(g: &Grid) -> Result<Answer, CalcError> {
    let (roots, _) = poly_roots(&g.characteristic()?)?;
    let note = "Vectors are given where the number is a fraction.";
    let mut out: Vec<Vec<(String, String)>> = Vec::new();
    for Root { text, .. } in roots {
        let mut one = alloc::vec![("value".into(), text.clone())];
        if let Some(k) = fraction(&text) {
            let less = Num::op(Op::Mul, &Num::Grid(Box::new(Grid::identity(g.rows))), &Num::Exact(k))?;
            if let Num::Grid(d) = Num::op(Op::Sub, &Num::Grid(Box::new(g.clone())), &less)? {
                one.extend(d.null_space()?.iter().map(|v| ("vector".into(), v.text(Num::short))));
            }
        }
        out.push(one);
    }
    Ok(Answer::Together { solutions: out, steps: Vec::new(), note })
}

/// `3` or `-1/2`, as [`Rat::text`] writes them.
pub fn fraction(text: &str) -> Option<Rat> {
    let (a, b) = text.split_once('/').unwrap_or((text, "1"));
    Rat::parse(a)?.div(&Rat::parse(b)?)
}

/// Several equations at once.
pub fn together(names: &Names, all: &[(Node, Node)]) -> Result<Answer, CalcError> {
    let mut unknown = Vec::new();
    for (a, b) in all {
        a.names(&mut unknown);
        b.names(&mut unknown);
    }
    unknown.retain(|n| names.known(n) == Known::No);
    let n = unknown.len();
    if n == 0 {
        return Err(CalcError::Domain("There is no unknown in that"));
    }
    if n > 12 || all.len() > 12 {
        return Err(CalcError::Domain("At most 12 by 12"));
    }
    let gaps: Vec<Node> = all.iter().map(|(a, b)| bin(Op::Sub, a.clone(), b.clone())).collect();
    let at = |point: &[Rat]| -> Result<Vec<Num>, CalcError> {
        let local: Vec<(String, Value)> = unknown.iter().cloned().zip(point.iter().cloned().map(Value::from)).collect();
        gaps.iter().map(|g| names.eval(g, &local, 0).and_then(|v| if v.is_plain() { Ok(v.num) } else { Err(CalcError::Domain("Units can't be used here yet")) })).collect()
    };
    match straight(&at, n, all.len()) {
        Some(g) => linear(g?, &unknown),
        None => curved(names, &gaps, &unknown),
    }
}

/// The equations as rows of numbers, if all of them are straight lines.
#[allow(clippy::type_complexity)]
fn straight(at: &dyn Fn(&[Rat]) -> Result<Vec<Num>, CalcError>, n: usize, rows: usize) -> Option<Result<Grid, CalcError>> {
    let mut point = alloc::vec![Rat::zero(); n];
    let base = at(&point).ok()?;
    let mut columns = Vec::new();
    for i in 0..n {
        point[i] = Rat::one();
        let v = at(&point).ok()?;
        point[i] = Rat::zero();
        columns.push(v.iter().zip(&base).map(|(a, b)| Num::op(Op::Sub, a, b)).collect::<Result<Vec<_>, _>>().ok()?);
    }
    // Two far-off places tell a line from anything else.
    for seed in [7i64, -11] {
        let far: Vec<Rat> = (0..n as i64).map(|i| Rat::from(seed + i * 5 + i * i)).collect();
        let real = at(&far).ok()?;
        for (r, v) in real.iter().enumerate() {
            let row: Vec<Num> = columns.iter().map(|c| c[r].clone()).collect();
            let want = Num::op(Op::Add, &base[r], &Grid::dot(&row, &far.iter().cloned().map(Num::Exact).collect::<Vec<_>>()).ok()?).ok()?;
            if (want.to_f64() - v.to_f64()).abs() > 1e-10 * v.size().max(1.0) || (want.is_exact() && v.is_exact() && want != *v) {
                return None;
            }
        }
    }
    let minus = |v: &Num| Num::op(Op::Sub, &Num::Exact(Rat::zero()), v);
    let mut cells = Vec::new();
    for r in 0..rows {
        cells.extend(columns.iter().map(|c| c[r].clone()));
        cells.push(minus(&base[r]).ok()?);
    }
    Some(Grid::new(rows, n + 1, cells))
}

fn linear(g: Grid, unknown: &[String]) -> Result<Answer, CalcError> {
    let n = unknown.len();
    let mut steps = alloc::vec![(format!("As a grid: {}, then the numbers", unknown.join(", ")), g.lines())];
    let (r, pivots) = g.rref(&mut steps)?;
    if pivots.contains(&n) {
        return Ok(Answer::Words(String::from("No answer: they contradict each other")));
    }
    let mut out = Vec::new();
    for (row, &p) in pivots.iter().enumerate() {
        let mut text = r.at(row, n).short();
        for free in (p + 1..n).filter(|c| !pivots.contains(c)) {
            let k = r.at(row, free);
            if k.size() == 0.0 {
                continue;
            }
            let minus = Num::op(Op::Sub, &Num::Exact(Rat::zero()), k)?;
            let node = simplify(&bin(Op::Add, if text == "0" { Node::num(0) } else { Node::Name(text) }, mul(Node::from(minus), Node::Name(unknown[free].clone()))));
            text = node.text();
        }
        out.push((unknown[p].clone(), text));
    }
    let note = if pivots.len() < n { "Many answers: the rest can be anything." } else { "" };
    Ok(Answer::Together { solutions: alloc::vec![out], steps, note })
}

/// Newton's method from many places. As many equations as unknowns, at most 3.
fn curved(names: &Names, gaps: &[Node], unknown: &[String]) -> Result<Answer, CalcError> {
    let n = unknown.len();
    if gaps.len() != n {
        return Err(CalcError::Say(format!("{n} unknowns need {n} equations")));
    }
    if n > 3 {
        return Err(CalcError::Domain("At most 3 unknowns when they curve"));
    }
    let keep: Vec<&str> = unknown.iter().map(String::as_str).collect();
    let f = gaps.iter().map(|g| Quick::of(names, g, &keep, names.angle)).collect::<Result<Vec<_>, _>>()?;
    let all = |x: &[f64]| f.iter().map(|q| q.at_all(x)).collect::<Vec<f64>>();
    let mut found: Vec<Vec<f64>> = Vec::new();
    for start in 0..72 {
        // Spread evenly without a pattern, near nothing first.
        let reach = [2.0, 6.0, 25.0][start % 3];
        let mut x: Vec<f64> = (0..n).map(|i| (((start * [29, 17, 43][i] + i * 7 + 3) % 72) as f64 / 36.0 - 1.0) * reach).collect();
        for _ in 0..40 {
            let y = all(&x);
            if y.iter().any(|v| !v.is_finite()) {
                break;
            }
            let mut m: Vec<f64> = Vec::new();
            let mut slopes = Vec::new();
            for i in 0..n {
                let h = 1e-6 * x[i].abs().max(1.0);
                let (mut p, mut q) = (x.clone(), x.clone());
                p[i] += h;
                q[i] -= h;
                slopes.push(all(&p).iter().zip(all(&q)).map(|(a, b)| (a - b) / (2.0 * h)).collect::<Vec<_>>());
            }
            for r in 0..n {
                m.extend(slopes.iter().map(|s| s[r]));
                m.push(y[r]);
            }
            let Some(step) = small_solve(&mut m, n) else { break };
            x.iter_mut().zip(&step).for_each(|(x, s)| *x -= s);
            let moved = step.iter().zip(&x).map(|(s, x)| s.abs() / x.abs().max(1.0)).fold(0.0, f64::max);
            if moved < 1e-13 {
                break;
            }
        }
        let neat: Vec<f64> = x.iter().map(|v| (v * 1e9).round() / 1e9).collect();
        let miss = |x: &[f64]| all(x).iter().map(|v| v.abs()).fold(0.0, f64::max);
        let x = if miss(&neat) <= miss(&x) { neat } else { x };
        let size = x.iter().map(|v| v.abs()).fold(1.0, f64::max);
        if miss(&x) < 1e-10 * size && x.iter().all(|v| v.is_finite()) && !found.iter().any(|o| o.iter().zip(&x).all(|(a, b)| (a - b).abs() < 1e-6 * size)) {
            found.push(x);
        }
    }
    if found.is_empty() {
        return Err(CalcError::Domain("I couldn't find an answer"));
    }
    found.sort_by(|a, b| a.iter().zip(b).map(|(p, q)| p.total_cmp(q)).find(|o| o.is_ne()).unwrap_or(core::cmp::Ordering::Equal));
    found.truncate(12);
    let solutions = found.iter().map(|x| unknown.iter().cloned().zip(x.iter().map(|v| format_decimal(*v))).collect()).collect();
    Ok(Answer::Together { solutions, steps: Vec::new(), note: "Found by searching, so there may be others." })
}

/// `n` equations as rows of `n + 1` numbers.
fn small_solve(m: &mut [f64], n: usize) -> Option<Vec<f64>> {
    let w = n + 1;
    for c in 0..n {
        let p = (c..n).max_by(|&a, &b| m[a * w + c].abs().total_cmp(&m[b * w + c].abs()))?;
        if m[p * w + c].abs() < 1e-300 || !m[p * w + c].is_finite() {
            return None;
        }
        for k in 0..w {
            m.swap(p * w + k, c * w + k);
        }
        for r in (0..n).filter(|r| *r != c) {
            let k = m[r * w + c] / m[c * w + c];
            for j in c..w {
                m[r * w + j] -= k * m[c * w + j];
            }
        }
    }
    Some((0..n).map(|r| m[r * w + n] / m[r * w + r]).collect())
}

pub fn solve(names: &Names, a: &Node, b: &Node, x: &str) -> Result<Answer, CalcError> {
    if names.known(x) == Known::Number {
        return Err(CalcError::Say(format!("{x} already has a value")));
    }
    let node = expand(names, &bin(Op::Sub, a.clone(), b.clone()), x, 0)?;
    let done = |roots, note| Ok(Answer::Roots { name: x.into(), roots, note });
    if let Some(p) = coefficients(&node, x) {
        if p.len() == 1 {
            return Ok(Answer::Words(String::from(if p[0].size() == 0.0 { "Always true" } else { "Never true" })));
        }
        let (roots, note) = poly_roots(&p)?;
        return done(roots, note);
    }
    let f = Quick::new(names, &node, x, names.angle)?;
    let found = search(&f);
    if found.is_empty() {
        return Err(CalcError::Domain("No answer between -1000000 and 1000000"));
    }
    let many = found.len() > 8;
    let note = if many { "There are more: these are the nearest to 0." } else { "Found by searching, so there may be others." };
    let mut found = found;
    found.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
    found.truncate(8);
    found.sort_by(f64::total_cmp);
    done(found.iter().map(|&v| found_root(names, &node, x, v)).collect(), note)
}

/// Where `f` crosses nothing between `a` and `b`, which it is known to do.
pub fn narrow(f: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
    let low = f(a) < 0.0;
    for _ in 0..80 {
        let mid = (a + b) / 2.0;
        if mid == a || mid == b {
            break;
        }
        let v = f(mid);
        if v == 0.0 {
            return mid;
        }
        if (v < 0.0) == low { a = mid } else { b = mid }
    }
    if f(a).abs() <= f(b).abs() { a } else { b }
}

/// Look for answers near nothing first and further apart as it goes.
fn search(f: &Quick) -> Vec<f64> {
    let mut at: Vec<f64> = (0..=400).map(|i| i as f64 * 0.05).collect();
    while at[at.len() - 1] < 1e6 {
        let last = at[at.len() - 1];
        at.push(last * 1.03);
    }
    let mut grid: Vec<f64> = at.iter().skip(1).rev().map(|v| -v).collect();
    grid.extend(at);
    let mut out: Vec<f64> = Vec::new();
    let mut add = |v: f64| {
        // 1.9999999999999998 is 2.
        let near = (v * 1e9).round() / 1e9;
        let v = if f.at(near) == 0.0 || (near - v).abs() <= 1e-14 * v.abs() { near } else { v };
        if !out.iter().any(|o| (o - v).abs() <= 1e-7 * v.abs().max(1.0)) {
            out.push(v);
        }
    };
    let ys: Vec<f64> = grid.iter().map(|&x| f.at(x)).collect();
    for i in 0..grid.len() {
        if ys[i] == 0.0 {
            add(grid[i]);
        } else if i > 0 && ys[i - 1] * ys[i] < 0.0 {
            let v = narrow(&|x| f.at(x), grid[i - 1], grid[i]);
            // A jump over nothing, as 1/x makes, is not an answer.
            if f.at(v).abs() < ys[i].abs().min(ys[i - 1].abs()) {
                add(v);
            }
        } else if i > 1 && ys[i - 1].abs() < ys[i].abs() && ys[i - 1].abs() < ys[i - 2].abs() && ys[i - 1] * ys[i - 2] > 0.0 {
            // It comes close and turns back: it may just touch.
            let v = lowest(&|x| f.at(x).abs(), grid[i - 2], grid[i]);
            if f.at(v).abs() < 1e-12 * ys[i].abs().max(1.0) {
                add(v);
            }
        }
    }
    out
}

/// Which comes first, counting what differs only by rounding as the same.
pub fn order(a: f64, b: f64) -> Option<core::cmp::Ordering> {
    if (a - b).abs() <= 1e-12 * a.abs().max(b.abs()) { Some(core::cmp::Ordering::Equal) } else { a.partial_cmp(&b) }
}

/// A root that was searched for: as a fraction, if a simple one fits exactly.
fn found_root(names: &Names, node: &Node, x: &str, v: f64) -> Root {
    for d in 1..=60i64 {
        let n = (v * d as f64).round();
        if (v * d as f64 - n).abs() > 1e-9 || n.abs() > 1e9 {
            continue;
        }
        let r = Rat::ratio(n as i64, d as u64);
        let there = names.eval(node, &[(x.into(), Value::from(r.clone()))], 0);
        if there.is_ok_and(|v| v.num.exact().is_some_and(Rat::is_zero)) {
            return neat(&r);
        }
        break;
    }
    Root::from_pair((v, 0.0))
}

/// Where a question about `x` is answered yes: `-2 < x < 2`.
pub fn when_true(names: &Names, node: &Node, x: &str) -> Result<Answer, CalcError> {
    // It can only change where two sides meet, or where something has no answer.
    fn edges(n: &Node, x: &str, out: &mut Vec<Node>) {
        match n {
            Node::Compare(_, a, b) => out.push(bin(Op::Sub, (**a).clone(), (**b).clone())),
            Node::Bin(Op::Div, _, b) if b.has(x) => out.push((**b).clone()),
            Node::Fun(Func::Sqrt | Func::Ln | Func::Log | Func::Log2 | Func::Reciprocal, a) => out.push((**a).clone()),
            Node::Fun(Func::Asin | Func::Acos, a) => out.extend([1, -1].map(|k| bin(Op::Sub, (**a).clone(), Node::num(k)))),
            _ => {}
        }
        n.parts().iter().for_each(|p| edges(p, x, out));
    }
    let node = expand(names, node, x, 0)?;
    let mut sides = Vec::new();
    edges(&node, x, &mut sides);
    let mut at: Vec<Root> = Vec::new();
    let mut searched = false;
    for s in sides.iter().filter(|s| s.has(x)) {
        match coefficients(s, x) {
            Some(p) if p.len() > 1 => at.extend(poly_roots(&p)?.0.into_iter().filter(Root::is_real)),
            Some(_) => {}
            None => {
                searched = true;
                at.extend(search(&Quick::new(names, s, x, names.angle)?).into_iter().map(|v| found_root(names, s, x, v)));
            }
        }
    }
    at.sort_by(|a, b| a.re.total_cmp(&b.re));
    // The one with the shorter name stays: 1/3, not 0.333333333333.
    at.dedup_by(|b, a| {
        let same = (a.re - b.re).abs() <= 1e-9 * a.re.abs().max(1.0);
        if same && b.text.len() < a.text.len() {
            a.text.clone_from(&b.text);
        }
        same
    });
    if at.len() > 12 {
        return Err(CalcError::Domain("It changes too often to list: F2 draws it"));
    }
    let q = Quick::new(names, &node, x, names.angle)?;
    let yes = |v: f64| q.at(v) > 0.0;
    if at.is_empty() {
        return Ok(Answer::Words(String::from(if yes(0.37) { "Always true" } else { "Never true" })));
    }
    let n = at.len();
    let inside = |i: usize| match i {
        0 => at[0].re - at[0].re.abs().max(1.0),
        i if i == n => at[n - 1].re + at[n - 1].re.abs().max(1.0),
        i => (at[i - 1].re + at[i].re) / 2.0,
    };
    // Between and on the edges, in turn: open, point, open, point, open.
    let so: Vec<bool> = (0..=2 * n).map(|k| yes(if k % 2 == 0 { inside(k / 2) } else { at[k / 2].re })).collect();
    let mut out: Vec<String> = Vec::new();
    let name = |k: usize| at[k / 2].text.as_str();
    // All but a point or two reads better the other way.
    let gaps: Vec<usize> = (0..=2 * n).filter(|&k| !so[k]).collect();
    if gaps.is_empty() {
        return Ok(Answer::Words("Always true".into()));
    }
    if gaps.iter().all(|k| k % 2 == 1) {
        return Ok(Answer::Words(gaps.iter().map(|&k| format!("{x} <> {}", name(k))).collect::<Vec<_>>().join(" and ")));
    }
    let mut k = 0;
    while k <= 2 * n {
        if !so[k] {
            k += 1;
            continue;
        }
        let from = k;
        while k < 2 * n && so[k + 1] {
            k += 1;
        }
        // An odd end is a point, and belongs to it.
        let low = (from > 0).then(|| if from % 2 == 1 { (name(from), "<=") } else { (name(from - 1), "<") });
        let high = (k < 2 * n).then(|| if k % 2 == 1 { ("<=", name(k)) } else { ("<", name(k + 1)) });
        out.push(match (low, high) {
            _ if from == k && k % 2 == 1 => format!("{x} = {}", name(k)),
            (Some((a, s)), Some((t, b))) => format!("{a} {s} {x} {t} {b}"),
            (Some((a, s)), None) => format!("{x} {} {a}", if s == "<" { ">" } else { ">=" }),
            (None, Some((t, b))) => format!("{x} {t} {b}"),
            (None, None) => "Always true".into(),
        });
        k += 1;
    }
    if out.is_empty() {
        return Ok(Answer::Words("Never true".into()));
    }
    let text = out.join(" or ");
    Ok(Answer::Words(if searched && n > 6 { format!("{text}, and maybe more") } else { text }))
}

/// The lowest point of `f` between `a` and `b`, by golden section.
pub fn lowest(f: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
    const G: f64 = 0.618_033_988_749_894_9;
    for _ in 0..70 {
        let (p, q) = (b - G * (b - a), a + G * (b - a));
        if f(p) < f(q) { b = q } else { a = p }
    }
    (a + b) / 2.0
}
