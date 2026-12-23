//! Solving, slopes, areas, and derivatives as formulas.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::big::Rat;
use crate::eval::{Answer, Names, Num, Value};
use crate::expr::{Known, Node};
use crate::format::format_decimal;
use crate::functions::{AngleMode, CalcError, Func, Op};

fn bin(op: Op, a: Node, b: Node) -> Node { Node::Bin(op, Box::new(a), Box::new(b)) }
fn fun(f: Func, a: Node) -> Node { Node::Fun(f, Box::new(a)) }
fn mul(a: Node, b: Node) -> Node { bin(Op::Mul, a, b) }
fn pow(a: Node, b: Node) -> Node { bin(Op::Pow, a, b) }

/// Put in what every name but `x` stands for, and open up the user's own functions.
pub fn expand(names: &Names, node: &Node, x: &str, depth: usize) -> Result<Node, CalcError> {
    if depth > 24 {
        return Err(CalcError::Domain("That goes round in circles"));
    }
    let go = |n: &Node| expand(names, n, x, depth);
    Ok(match node {
        Node::Name(n) if n == x => node.clone(),
        Node::Name(_) | Node::With(..) => match names.value(node)? {
            Value { num, .. } if names.value(node)?.is_plain() => match num {
                Num::Exact(r) => Node::Num(r),
                Num::Real(v) => Node::Real(v),
            },
            _ => return Err(CalcError::Domain("That needs a number without a unit")),
        },
        Node::Num(_) | Node::Real(_) => node.clone(),
        Node::Neg(a) => Node::Neg(Box::new(go(a)?)),
        Node::Percent(a) => bin(Op::Div, go(a)?, Node::num(100)),
        Node::Bin(op @ (Op::Add | Op::Sub), a, b) if matches!(**b, Node::Percent(_)) => {
            let a = go(a)?;
            mul(a, bin(*op, Node::num(1), go(b)?))
        }
        Node::Bin(op, a, b) => bin(*op, go(a)?, go(b)?),
        Node::Fun(f, a) => fun(*f, go(a)?),
        Node::Equal(a, b) => Node::Equal(Box::new(go(a)?), Box::new(go(b)?)),
        Node::Call(name, args) => {
            if let Some(f) = names.functions.iter().find(|f| f.name == *name) {
                if f.params.len() != args.len() {
                    return Err(CalcError::Say(format!("{name} takes {}", f.params.join(", "))));
                }
                let args = args.iter().map(go).collect::<Result<Vec<_>, _>>()?;
                let body = put_in(&f.body, &f.params, &args);
                return expand_body(names, &body, x, depth + 1);
            }
            if !node.has(x) {
                return match names.value(node)?.num {
                    Num::Exact(r) => Ok(Node::Num(r)),
                    Num::Real(v) => Ok(Node::Real(v)),
                };
            }
            Node::Call(name.clone(), args.iter().map(go).collect::<Result<Vec<_>, _>>()?)
        }
    })
}

/// The body of a function, whose own names are already filled in.
fn expand_body(names: &Names, node: &Node, x: &str, depth: usize) -> Result<Node, CalcError> { expand(names, node, x, depth) }

fn put_in(node: &Node, params: &[String], args: &[Node]) -> Node {
    let go = |n: &Node| Box::new(put_in(n, params, args));
    match node {
        Node::Name(n) => params.iter().position(|p| p == n).map_or_else(|| node.clone(), |i| args[i].clone()),
        Node::Num(_) | Node::Real(_) => node.clone(),
        Node::Neg(a) => Node::Neg(go(a)),
        Node::Percent(a) => Node::Percent(go(a)),
        Node::With(a, u) => Node::With(go(a), u.clone()),
        Node::Bin(op, a, b) => Node::Bin(*op, go(a), go(b)),
        Node::Fun(f, a) => Node::Fun(*f, go(a)),
        Node::Equal(a, b) => Node::Equal(go(a), go(b)),
        Node::Call(n, a) => Node::Call(n.clone(), a.iter().map(|a| put_in(a, params, args)).collect()),
    }
}

/// An expression ready to be worked out hundreds of times, in rounded numbers.
#[derive(Clone, Debug)]
pub struct Quick {
    node: Node,
    angle: AngleMode,
}

impl Quick {
    pub fn new(names: &Names, node: &Node, x: &str, angle: AngleMode) -> Result<Quick, CalcError> {
        fn round(n: Node) -> Result<Node, CalcError> {
            Ok(match n {
                Node::Num(r) => Node::Real(r.to_f64()),
                Node::Fun(f, _) if f.is_constant() => Node::Real(f.evaluate(0.0, AngleMode::Radians)?),
                Node::Neg(a) => Node::Neg(Box::new(round(*a)?)),
                Node::Bin(op, a, b) => bin(op, round(*a)?, round(*b)?),
                Node::Fun(f, a) => fun(f, round(*a)?),
                Node::Real(_) | Node::Name(_) => n,
                _ => return Err(CalcError::Domain("That can't be followed as x changes")),
            })
        }
        Ok(Quick { node: round(expand(names, node, x, 0)?)?, angle })
    }

    /// Not a number wherever there is no answer.
    pub fn at(&self, x: f64) -> f64 { Self::run(&self.node, x, self.angle) }

    fn run(n: &Node, x: f64, angle: AngleMode) -> f64 {
        match n {
            Node::Real(v) => *v,
            Node::Name(_) => x,
            Node::Neg(a) => -Self::run(a, x, angle),
            Node::Bin(op, a, b) => {
                let (p, q) = (Self::run(a, x, angle), Self::run(b, x, angle));
                match op {
                    Op::Add => p + q,
                    Op::Sub => p - q,
                    Op::Mul => p * q,
                    Op::Pow if q == 2.0 => p * p,
                    Op::Pow if q == 3.0 => p * p * p,
                    op => op.evaluate(p, q).unwrap_or(f64::NAN),
                }
            }
            Node::Fun(f, a) => f.evaluate(Self::run(a, x, angle), angle).unwrap_or(f64::NAN),
            _ => f64::NAN,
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
            match (f, &a) {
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

const RADIANS: &str = "Angles are in radians.";

pub fn derivative(names: &Names, node: &Node, x: &str) -> Result<Answer, CalcError> {
    let n = expand(names, node, x, 0)?;
    let mut steps = Vec::new();
    let d = differentiate(&n, x, &mut steps)?;
    Ok(Answer::Formula { node: d, steps, note: if n.has_angle() { RADIANS } else { "" } })
}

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

/// The numbers in front of 1, x, x^2… if that is all there is.
pub fn polynomial(n: &Node, x: &str) -> Option<Vec<Rat>> {
    const MOST: usize = 12;
    let trim = |mut v: Vec<Rat>| {
        while v.len() > 1 && v.last().is_some_and(Rat::is_zero) {
            v.pop();
        }
        v
    };
    let times = |a: &[Rat], b: &[Rat]| {
        if a.len() + b.len() - 1 > MOST + 1 {
            return None;
        }
        let mut out = alloc::vec![Rat::zero(); a.len() + b.len() - 1];
        for (i, p) in a.iter().enumerate() {
            for (j, q) in b.iter().enumerate() {
                out[i + j] = out[i + j].add(&p.mul(q)?)?;
            }
        }
        Some(trim(out))
    };
    match n {
        Node::Num(r) => Some(alloc::vec![r.clone()]),
        Node::Name(m) if m == x => Some(alloc::vec![Rat::zero(), Rat::one()]),
        Node::Neg(a) | Node::Fun(Func::Negate, a) => Some(polynomial(a, x)?.iter().map(Rat::neg).collect()),
        Node::Fun(f @ (Func::Square | Func::Cube), a) => polynomial(&pow((**a).clone(), Node::num(if *f == Func::Square { 2 } else { 3 })), x),
        Node::Fun(Func::Sqrt, a) => match &polynomial(a, x)?[..] {
            [c] => Some(alloc::vec![c.sqrt()?]),
            _ => None,
        },
        Node::Bin(op @ (Op::Add | Op::Sub), a, b) => {
            let (a, b) = (polynomial(a, x)?, polynomial(b, x)?);
            let at = |v: &[Rat], i: usize| v.get(i).cloned().unwrap_or(Rat::zero());
            let sum = (0..a.len().max(b.len())).map(|i| if *op == Op::Add { at(&a, i).add(&at(&b, i)) } else { at(&a, i).sub(&at(&b, i)) });
            Some(trim(sum.collect::<Option<Vec<_>>>()?))
        }
        Node::Bin(Op::Mul, a, b) => times(&polynomial(a, x)?, &polynomial(b, x)?),
        Node::Bin(Op::Div, a, b) => match &polynomial(b, x)?[..] {
            [d] if !d.is_zero() => polynomial(a, x)?.iter().map(|c| c.div(d)).collect(),
            _ => None,
        },
        Node::Bin(Op::Pow, a, b) => {
            let Node::Num(k) = simplify(b) else { return None };
            let k = k.to_i64()?;
            let base = polynomial(a, x)?;
            if let ([c], true) = (&base[..], k < 0) {
                return Some(alloc::vec![c.pow(k)?]);
            }
            if !(0..=MOST as i64).contains(&k) {
                return if base.len() == 1 { Some(alloc::vec![base[0].pow(k)?]) } else { None };
            }
            let mut out = alloc::vec![Rat::one()];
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
fn quadratic(p: &[Rat]) -> Option<(Vec<(String, f64)>, &'static str)> {
    let (c, b, a) = (&p[0], &p[1], &p[2]);
    let two_a = a.add(a)?;
    let disc = b.mul(b)?.sub(&a.mul(c)?.mul(&Rat::from(4))?)?;
    let mid = b.neg().div(&two_a)?;
    if disc.is_zero() {
        return Some((alloc::vec![(mid.text(), mid.to_f64())], "Both answers are the same."));
    }
    // sqrt(n/d) = sqrt(n*d)/d; take the squares out of n*d.
    let under = disc.top().mul(disc.bottom()).to_u64()?;
    let (mut out, mut left) = (1u64, 1u64);
    for (q, k) in crate::eval::factors(under) {
        out = out.checked_mul(q.checked_pow(k / 2)?)?;
        left *= if k % 2 == 1 { q } else { 1 };
    }
    let part = Rat::new(false, crate::big::Nat::from(out), disc.bottom().clone())?.div(&two_a)?.abs();
    if disc.is_negative() {
        let both = [part.neg(), part].map(|q| (surd(&mid, &q, left, true), f64::NAN));
        return Some((both.to_vec(), "No real answers. These are complex."));
    }
    let both = [part.neg(), part].map(|q| {
        if left == 1 {
            let v = mid.add(&q).unwrap_or(Rat::zero());
            (v.text(), v.to_f64())
        } else {
            (surd(&mid, &q, left, false), mid.to_f64() + q.to_f64() * (left as f64).sqrt())
        }
    });
    Some((both.to_vec(), ""))
}

pub fn solve(names: &Names, a: &Node, b: &Node, x: &str) -> Result<Answer, CalcError> {
    if names.known(x) == Known::Number {
        return Err(CalcError::Say(format!("{x} already has a value")));
    }
    let node = expand(names, &bin(Op::Sub, a.clone(), b.clone()), x, 0)?;
    let done = |mut roots: Vec<(String, f64)>, note| {
        roots.sort_by(|p, q| p.1.total_cmp(&q.1));
        roots.dedup_by(|p, q| p.0 == q.0);
        Ok(Answer::Roots { name: x.into(), roots, note })
    };
    if let Some(mut p) = polynomial(&node, x) {
        let mut roots = Vec::new();
        if p.len() == 1 {
            return Ok(Answer::Words(String::from(if p[0].is_zero() { "Always true" } else { "Never true" })));
        }
        // Take the neat answers out one at a time; what is left may be a quadratic.
        while p.len() > 3 {
            let Some(r) = neat_root(&p) else { break };
            roots.push((r.text(), r.to_f64()));
            let mut q = alloc::vec![Rat::zero(); p.len() - 1];
            let mut carry = Rat::zero();
            for i in (1..p.len()).rev() {
                carry = p[i].add(&carry.mul(&r).ok_or(CalcError::Overflow)?).ok_or(CalcError::Overflow)?;
                q[i - 1] = carry.clone();
            }
            p = q;
        }
        if p.len() == 2 {
            if let Some(r) = p[0].neg().div(&p[1]) {
                roots.push((r.text(), r.to_f64()));
                return done(roots, "");
            }
        } else if p.len() == 3 {
            if let Some((more, note)) = quadratic(&p) {
                let real = !roots.is_empty();
                roots.extend(more.into_iter().filter(|r| !real || !r.1.is_nan()));
                return done(roots, if real { "" } else { note });
            }
        }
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
    done(found.iter().map(|&v| (format_decimal(v), v)).collect(), note)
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

/// The lowest point of `f` between `a` and `b`, by golden section.
pub fn lowest(f: &dyn Fn(f64) -> f64, mut a: f64, mut b: f64) -> f64 {
    const G: f64 = 0.618_033_988_749_894_9;
    for _ in 0..70 {
        let (p, q) = (b - G * (b - a), a + G * (b - a));
        if f(p) < f(q) { b = q } else { a = p }
    }
    (a + b) / 2.0
}
