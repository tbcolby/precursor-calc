//! Formulas in, formulas out: multiplying out, factoring, simple fractions,
//! integrals, series and limits. An integral is only shown once its slope has
//! been compared with what was asked.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::big::{Nat, Rat};
use crate::calculus::{differentiate, expand_all, polynomial, put_in, simplify, Quick};
use crate::eval::{Answer, Names, Num, Value};
use crate::expr::{Known, Node};
use crate::functions::{AngleMode, CalcError, Func, Op};
use crate::grid::Grid;

fn bin(op: Op, a: Node, b: Node) -> Node { Node::Bin(op, Box::new(a), Box::new(b)) }
fn fun(f: Func, a: Node) -> Node { Node::Fun(f, Box::new(a)) }
fn mul(a: Node, b: Node) -> Node { bin(Op::Mul, a, b) }
fn div(a: Node, b: Node) -> Node { bin(Op::Div, a, b) }
fn add(a: Node, b: Node) -> Node { bin(Op::Add, a, b) }
fn sub(a: Node, b: Node) -> Node { bin(Op::Sub, a, b) }
fn pow(a: Node, b: Node) -> Node { bin(Op::Pow, a, b) }
fn num(n: i64) -> Node { Node::num(n) }
fn rat(n: i64, d: u64) -> Node { Node::Num(Rat::ratio(n, d)) }
fn neg(a: Node) -> Node { Node::Neg(Box::new(a)) }
fn e_to(u: Node) -> Node { pow(fun(Func::E, num(0)), u) }
fn ln_abs(u: Node) -> Node { fun(Func::Ln, fun(Func::Abs, u)) }

// ---- polynomials with fractions in front, constant first ----

type Poly = Vec<Rat>;

fn trim(mut p: Poly) -> Poly {
    while p.len() > 1 && p.last().is_some_and(Rat::is_zero) {
        p.pop();
    }
    p
}

fn is_nothing(p: &[Rat]) -> bool { p.iter().all(Rat::is_zero) }

fn times(a: &[Rat], b: &[Rat]) -> Option<Poly> {
    let mut out = alloc::vec![Rat::zero(); a.len() + b.len() - 1];
    if out.len() > 40 {
        return None;
    }
    for (i, p) in a.iter().enumerate() {
        for (j, q) in b.iter().enumerate() {
            out[i + j] = out[i + j].add(&p.mul(q)?)?;
        }
    }
    Some(trim(out))
}

fn plus(a: &[Rat], b: &[Rat], k: &Rat) -> Option<Poly> {
    let at = |v: &[Rat], i: usize| v.get(i).cloned().unwrap_or(Rat::zero());
    (0..a.len().max(b.len())).map(|i| at(a, i).add(&at(b, i).mul(k)?)).collect::<Option<Vec<_>>>().map(trim)
}

/// How often `b` goes into `a`, and what is left.
fn divide(a: &[Rat], b: &[Rat]) -> Option<(Poly, Poly)> {
    let mut left = trim(a.to_vec());
    let top = b.last()?;
    if left.len() < b.len() {
        return Some((alloc::vec![Rat::zero()], left));
    }
    let mut out = alloc::vec![Rat::zero(); left.len() - b.len() + 1];
    for i in (0..out.len()).rev() {
        let k = left[i + b.len() - 1].div(top)?;
        for (j, c) in b.iter().enumerate() {
            left[i + j] = left[i + j].sub(&k.mul(c)?)?;
        }
        out[i] = k;
    }
    left.truncate((b.len() - 1).max(1));
    if b.len() == 1 {
        left = alloc::vec![Rat::zero()];
    }
    Some((trim(out), trim(left)))
}

fn monic(p: &[Rat]) -> Option<Poly> { p.iter().map(|c| c.div(p.last()?)).collect() }

fn common(a: &[Rat], b: &[Rat]) -> Option<Poly> {
    let (mut a, mut b) = (trim(a.to_vec()), trim(b.to_vec()));
    while !is_nothing(&b) {
        // Kept with a 1 in front, or the fractions grow without end.
        let r = divide(&a, &b)?.1;
        a = b;
        b = if is_nothing(&r) { r } else { monic(&r)? };
    }
    monic(&a)
}

fn slope(p: &[Rat]) -> Option<Poly> {
    if p.len() == 1 {
        return Some(alloc::vec![Rat::zero()]);
    }
    p.iter().enumerate().skip(1).map(|(i, c)| c.mul(&Rat::from(i as i64))).collect::<Option<_>>()
}

/// With whole numbers in front that share nothing, and the number taken out.
fn primitive(p: &[Rat]) -> Option<(Rat, Poly)> {
    let mut below = Nat::one();
    let mut above = Nat::from(0u64);
    for c in p.iter().filter(|c| !c.is_zero()) {
        below = below.mul(c.bottom()).divrem(&below.gcd(c.bottom())).0;
        above = if above.is_zero() { c.top().clone() } else { above.gcd(c.top()) };
    }
    // The shared top only counts once the bottoms are gone.
    let mut k = Rat::new(p.last()?.is_negative(), Nat::one(), below)?;
    let q: Poly = p.iter().map(|c| c.div(&k)).collect::<Option<_>>()?;
    let mut shared = Nat::from(0u64);
    for c in q.iter().filter(|c| !c.is_zero()) {
        shared = if shared.is_zero() { c.top().clone() } else { shared.gcd(c.top()) };
    }
    let shared = Rat::new(false, shared, Nat::one())?;
    k = k.mul(&shared)?;
    Some((k, q.iter().map(|c| c.div(&shared)).collect::<Option<_>>()?))
}

/// Into parts that can't be taken apart any further with fractions, each with
/// how often it counts, and the number in front.
pub fn factors_of(p: &[Rat]) -> Option<(Rat, Vec<(Poly, u32)>)> {
    let (k, p) = primitive(&trim(p.to_vec()))?;
    let mut out: Vec<(Poly, u32)> = Vec::new();
    // Yun's way: first by how often a part counts.
    let d = slope(&p)?;
    let g = common(&p, &d)?;
    let mut b = divide(&p, &g)?.0;
    let mut c = plus(&divide(&d, &g)?.0, &slope(&b)?, &Rat::from(-1))?;
    let mut often = 1;
    while b.len() > 1 {
        let a = common(&b, &c)?;
        if a.len() > 1 {
            for f in pieces(&primitive(&a)?.1)? {
                out.push((f, often));
            }
        }
        b = divide(&b, &a)?.0;
        c = plus(&divide(&c, &a)?.0, &slope(&b)?, &Rat::from(-1))?;
        often += 1;
        if often > 40 {
            return None;
        }
    }
    out.sort_by(|a, b| a.0.len().cmp(&b.0.len()).then_with(|| b.0.iter().map(Rat::to_f64).sum::<f64>().total_cmp(&a.0.iter().map(Rat::to_f64).sum())));
    // What rounding down to whole numbers left over.
    let mut all = alloc::vec![Rat::one()];
    for (f, n) in &out {
        for _ in 0..*n {
            all = times(&all, f)?;
        }
    }
    let k = k.mul(&p.last()?.div(all.last()?)?)?;
    Some((k, out))
}

/// The parts of a polynomial without repeats. Its roots are found first; any set
/// of them that multiplies out to whole numbers is tried by dividing exactly.
fn pieces(p: &[Rat]) -> Option<Vec<Poly>> {
    let mut left = p.to_vec();
    let mut out = Vec::new();
    'again: while left.len() > 2 {
        let nums: Vec<Num> = left.iter().cloned().map(Num::Exact).collect();
        let roots = crate::complex::all_roots(&nums)?;
        let n = roots.len();
        // Too many ways to try them.
        if n > 16 {
            return None;
        }
        let lead = left.last()?.to_f64();
        for size in 1..=n / 2 {
            for set in (1u32..1 << n).filter(|s| s.count_ones() as usize == size) {
                // The sum of the roots alone rules most of them out.
                let sum = (0..n).filter(|i| set >> i & 1 == 1).fold((0.0, 0.0), |s, i| (s.0 + roots[i].0, s.1 + roots[i].1));
                let near = |v: f64| (v - v.round()).abs() < 1e-5 * v.abs().max(1.0);
                if sum.1.abs() > 1e-5 * (1.0 + sum.0.abs()) || !near(sum.0 * lead) {
                    continue;
                }
                let mut q = alloc::vec![(lead, 0.0)];
                for r in (0..n).filter(|i| set >> i & 1 == 1).map(|i| roots[i]) {
                    let mut next = alloc::vec![(0.0, 0.0); q.len() + 1];
                    for (i, c) in q.iter().enumerate() {
                        next[i + 1] = (next[i + 1].0 + c.0, next[i + 1].1 + c.1);
                        next[i] = (next[i].0 - c.0 * r.0 + c.1 * r.1, next[i].1 - c.0 * r.1 - c.1 * r.0);
                    }
                    q = next;
                }
                if q.iter().any(|c| !near(c.0) || c.0.abs() > 1e15) {
                    continue;
                }
                let guess: Poly = q.iter().map(|c| Rat::from(c.0.round() as i64)).collect();
                let guess = primitive(&guess)?.1;
                let (part, rest) = divide(&left, &guess)?;
                if is_nothing(&rest) {
                    out.push(guess);
                    left = primitive(&part)?.1;
                    continue 'again;
                }
            }
        }
        break;
    }
    if left.len() > 1 {
        out.push(left);
    }
    Some(out)
}

/// Highest power first, as it would be written.
fn write(p: &[Rat], x: &str) -> Node {
    let x = || Node::Name(x.into());
    let terms = p.iter().enumerate().rev().filter(|c| !c.1.is_zero()).map(|(i, c)| match i {
        0 => Node::Num(c.clone()),
        1 => mul(Node::Num(c.clone()), x()),
        _ => mul(Node::Num(c.clone()), pow(x(), num(i as i64))),
    });
    terms.reduce(add).map_or(num(0), |n| simplify(&n))
}

/// As one polynomial over another, sharing nothing.
fn ratio(n: &Node, x: &str) -> Option<(Poly, Poly)> {
    let one = || alloc::vec![Rat::one()];
    let (p, q) = match n {
        Node::Bin(op @ (Op::Add | Op::Sub), a, b) => {
            let ((a, b), (c, d)) = (ratio(a, x)?, ratio(b, x)?);
            (plus(&times(&a, &d)?, &times(&c, &b)?, &Rat::from(if *op == Op::Add { 1 } else { -1 }))?, times(&b, &d)?)
        }
        Node::Bin(Op::Mul, a, b) => {
            let ((a, b), (c, d)) = (ratio(a, x)?, ratio(b, x)?);
            (times(&a, &c)?, times(&b, &d)?)
        }
        Node::Bin(Op::Div, a, b) => {
            let ((a, b), (c, d)) = (ratio(a, x)?, ratio(b, x)?);
            (times(&a, &d)?, times(&b, &c)?)
        }
        Node::Bin(Op::Pow, a, k) => {
            let Node::Num(k) = simplify(k) else { return None };
            let k = k.to_i64().filter(|k| k.abs() <= 12)?;
            let (a, b) = ratio(a, x)?;
            let (a, b) = if k < 0 { (b, a) } else { (a, b) };
            let (mut p, mut q) = (one(), one());
            for _ in 0..k.abs() {
                (p, q) = (times(&p, &a)?, times(&q, &b)?);
            }
            (p, q)
        }
        Node::Neg(a) => {
            let (a, b) = ratio(a, x)?;
            (times(&a, &[Rat::from(-1)])?, b)
        }
        n => (polynomial(n, x)?, one()),
    };
    if is_nothing(&q) {
        return None;
    }
    let g = common(&p, &q)?;
    Some((divide(&p, &g)?.0, divide(&q, &g)?.0))
}

/// One piece of a sum of simple fractions: above, below, and to which power.
type Piece = (Poly, Poly, u32);

/// A whole part, and simple fractions that add up to the rest.
fn split(p: &[Rat], q: &[Rat]) -> Option<(Poly, Vec<Piece>)> {
    let (whole, rest) = divide(p, q)?;
    let (_, parts) = factors_of(q)?;
    // What stands above is found by asking that every power of x comes out right.
    let n = q.len() - 1;
    let mut columns: Vec<Poly> = Vec::new();
    let mut shape = Vec::new();
    for (f, often) in &parts {
        let mut below = alloc::vec![Rat::one()];
        for k in 1..=*often {
            below = times(&below, f)?;
            let other = divide(q, &below)?.0;
            for i in 0..f.len() - 1 {
                let mut x = alloc::vec![Rat::zero(); i + 1];
                x[i] = Rat::one();
                columns.push(times(&other, &x)?);
            }
            shape.push((f.clone(), k));
        }
    }
    let at = |p: &Poly, i: usize| Num::Exact(p.get(i).cloned().unwrap_or(Rat::zero()));
    let cells = (0..n).flat_map(|r| columns.iter().map(|c| at(c, r)).chain(core::iter::once(at(&rest, r))).collect::<Vec<_>>()).collect();
    let (g, pivots) = Grid::new(n, n + 1, cells).ok()?.rref(&mut Vec::new()).ok()?;
    if pivots.len() != n || pivots.contains(&n) {
        return None;
    }
    let found: Vec<Rat> = (0..n).map(|r| g.at(r, n).exact().cloned()).collect::<Option<_>>()?;
    let mut i = 0;
    let mut out = Vec::new();
    for (f, k) in shape {
        let above = trim(found[i..i + f.len() - 1].to_vec());
        i += f.len() - 1;
        if !is_nothing(&above) {
            out.push((above, f, k));
        }
    }
    Some((whole, out))
}

fn piece_node((above, below, k): &Piece, x: &str) -> Node {
    let b = write(below, x);
    // 3/(2(x-1)) rather than 3/2/(x-1)
    let Some((c, a)) = primitive(above) else { return num(0) };
    let bottom = if *k > 1 { pow(b, num(*k as i64)) } else { b };
    let down = Rat::new(false, c.bottom().clone(), Nat::one()).unwrap_or(Rat::one());
    let up = c.mul(&down).unwrap_or(Rat::one());
    div(simplify(&mul(Node::Num(up), write(&a, x))), if down.is_one() { bottom } else { mul(Node::Num(down), bottom) })
}

/// Added up without being tidied, so that what was worked out stays as it is.
fn sum_of(mut all: Vec<Node>) -> Node {
    let minus = |n: &Node| n.text().starts_with('-');
    if let Some(i) = all.iter().position(|n| !minus(n)) {
        let n = all.remove(i);
        all.insert(0, n);
    }
    all.into_iter().reduce(|a, b| {
        // Take a minus into the sign.
        match b {
            Node::Neg(b) => sub(a, *b),
            Node::Bin(Op::Div, p, q) => match *p {
                Node::Num(r) if r.is_negative() => sub(a, div(Node::Num(r.neg()), *q)),
                Node::Neg(p) => sub(a, div(*p, *q)),
                p => add(a, div(p, *q)),
            },
            b => add(a, b),
        }
    }).unwrap_or(num(0))
}

// ---- products of anything ----

/// What is multiplied together: each thing, and its power.
fn factor_list(n: &Node, e: &Node, out: &mut Vec<(Node, Node)>) {
    match n {
        Node::Bin(Op::Mul, a, b) => {
            factor_list(a, e, out);
            factor_list(b, e, out);
        }
        Node::Bin(Op::Div, a, b) => {
            factor_list(a, e, out);
            factor_list(b, &simplify(&neg(e.clone())), out);
        }
        Node::Neg(a) => {
            out.push((num(-1), e.clone()));
            factor_list(a, e, out);
        }
        // e^x stays whole: what is above matters more than what is below.
        Node::Bin(Op::Pow, a, k) if matches!(**k, Node::Num(_)) => factor_list(a, &simplify(&mul((**k).clone(), e.clone())), out),
        Node::Fun(Func::Sqrt, a) => factor_list(a, &simplify(&div(e.clone(), num(2))), out),
        Node::Fun(Func::Exp, a) => out.push((e_to((**a).clone()), e.clone())),
        n => out.push((n.clone(), e.clone())),
    }
}

fn product(all: &[(Node, Node)]) -> Node {
    let one = |(b, e): &(Node, Node)| if *e == num(1) { b.clone() } else { pow(b.clone(), e.clone()) };
    all.iter().map(one).reduce(mul).unwrap_or(num(1))
}

/// A number in front, and things with whole powers.
type Term = (Rat, Vec<(Node, i64)>);

/// Multiplied out into a sum of products.
fn terms(n: &Node) -> Option<Vec<Term>> {
    const MOST: usize = 160;
    let join = |a: &[Term], b: &[Term]| -> Option<Vec<Term>> {
        let mut out: Vec<Term> = Vec::new();
        for (j, p) in a {
            for (k, q) in b {
                let mut all = p.clone();
                for (n, e) in q {
                    match all.iter_mut().find(|f| f.0 == *n) {
                        Some(f) => f.1 += e,
                        None => all.push((n.clone(), *e)),
                    }
                }
                all.retain(|f| f.1 != 0);
                all.sort_by_key(|f| f.0.text());
                let k = j.mul(k)?;
                match out.iter_mut().find(|t| t.1 == all) {
                    Some(t) => t.0 = t.0.add(&k)?,
                    None => out.push((k, all)),
                }
            }
        }
        out.retain(|t| !t.0.is_zero());
        (out.len() <= MOST).then_some(out)
    };
    let one = || alloc::vec![(Rat::one(), Vec::new())];
    Some(match n {
        Node::Num(r) if r.is_zero() => Vec::new(),
        Node::Num(r) => alloc::vec![(r.clone(), Vec::new())],
        Node::Neg(a) => join(&[(Rat::from(-1), Vec::new())], &terms(a)?)?,
        Node::Bin(op @ (Op::Add | Op::Sub), a, b) => {
            let mut out = terms(a)?;
            for (k, all) in terms(b)? {
                let k = if *op == Op::Sub { k.neg() } else { k };
                match out.iter_mut().find(|t| t.1 == all) {
                    Some(t) => t.0 = t.0.add(&k)?,
                    None => out.push((k, all)),
                }
            }
            out.retain(|t| !t.0.is_zero());
            out
        }
        Node::Bin(Op::Mul, a, b) => join(&terms(a)?, &terms(b)?)?,
        Node::Bin(Op::Div, a, b) => {
            let b = terms(b)?;
            let below: Vec<Term> = match &b[..] {
                [(k, all)] => alloc::vec![(Rat::one().div(k)?, all.iter().map(|(n, e)| (n.clone(), -e)).collect())],
                [] => return None,
                _ => alloc::vec![(Rat::one(), alloc::vec![(from_terms(&b), -1)])],
            };
            join(&terms(a)?, &below)?
        }
        Node::Bin(Op::Pow, a, k) => match simplify(k) {
            Node::Num(k) if k.to_i64().is_some_and(|k| (0..=24).contains(&k)) => {
                let a = terms(a)?;
                let mut out = one();
                for _ in 0..k.to_i64()? {
                    out = join(&out, &a)?;
                }
                out
            }
            Node::Num(k) if k.to_i64().is_some_and(|k| (-24..0).contains(&k)) => terms(&div(num(1), pow((**a).clone(), Node::Num(k.neg()))))?,
            k => alloc::vec![(Rat::one(), alloc::vec![(simplify(&pow((**a).clone(), k)), 1)])],
        },
        Node::Fun(Func::Square, a) => terms(&pow((**a).clone(), num(2)))?,
        Node::Fun(Func::Cube, a) => terms(&pow((**a).clone(), num(3)))?,
        n => alloc::vec![(Rat::one(), alloc::vec![(simplify(n), 1)])],
    })
}

fn from_terms(all: &[Term]) -> Node {
    let mut all = all.to_vec();
    // The highest powers first, then by the alphabet.
    all.sort_by_cached_key(|t| (-t.1.iter().map(|f| f.1).sum::<i64>(), t.1.iter().map(|f| format!("{}{:03}", f.0.text(), 999 - f.1)).collect::<String>()));
    let one = |(k, f): &Term| {
        let list: Vec<(Node, Node)> = f.iter().map(|(n, e)| (n.clone(), num(*e))).collect();
        simplify(&mul(Node::Num(k.clone()), product(&list)))
    };
    let mut out: Option<Node> = None;
    for t in &all {
        out = Some(match out {
            None => one(t),
            Some(o) if t.0.is_negative() => sub(o, one(&(t.0.neg(), t.1.clone()))),
            Some(o) => add(o, one(t)),
        });
    }
    out.unwrap_or(num(0))
}

// ---- integrals ----

pub type Steps = Vec<(&'static str, String)>;

/// A square root with the squares taken out: `2sqrt(3)`.
fn root(r: &Rat) -> Option<Node> {
    if let Some(s) = r.sqrt() {
        return Some(Node::Num(s));
    }
    let under = r.top().mul(r.bottom()).to_u64()?;
    let (mut out, mut left) = (1u64, 1u64);
    for (q, k) in crate::eval::factors(under) {
        out = out.checked_mul(q.checked_pow(k / 2)?)?;
        left *= if k % 2 == 1 { q } else { 1 };
    }
    let k = Rat::new(false, Nat::from(out), r.bottom().clone())?;
    Some(simplify(&mul(Node::Num(k), fun(Func::Sqrt, Node::Num(Rat::new(false, Nat::from(left), Nat::one())?)))))
}

/// A line over a number or a root, with what they share taken out.
fn over(line: &[Rat], s: &Node, x: &str) -> Node {
    let (k, left) = match s {
        Node::Num(r) => (r.clone(), num(1)),
        Node::Bin(Op::Mul, k, r) if matches!(**k, Node::Num(_)) => (if let Node::Num(k) = &**k { k.clone() } else { Rat::one() }, (**r).clone()),
        s => (Rat::one(), s.clone()),
    };
    let short = || {
        let (c, p) = primitive(line)?;
        Some(simplify(&div(mul(Node::Num(c.div(&k)?), write(&p, x)), left)))
    };
    short().unwrap_or_else(|| simplify(&div(write(line, x), s.clone())))
}

struct Finder<'a> {
    x: &'a str,
    steps: Steps,
    /// How many things have been tried, so that a hopeless one ends.
    tried: usize,
}

impl Finder<'_> {
    fn say(&mut self, rule: &'static str, line: String) {
        if self.steps.last().is_none_or(|s| s.1 != line) {
            self.steps.push((rule, line));
        }
    }

    fn slope(&self, n: &Node) -> Option<Node> { differentiate(n, self.x, &mut Vec::new()).ok() }

    /// Something whose slope is `n`.
    fn find(&mut self, n: &Node, depth: usize) -> Option<Node> {
        self.tried += 1;
        if depth > 14 || self.tried > 240 {
            return None;
        }
        let n = &simplify(n);
        let x = Node::Name(self.x.into());
        if !n.has(self.x) {
            return Some(mul(n.clone(), x));
        }
        if let Some(p) = polynomial(n, self.x) {
            let up: Option<Poly> = core::iter::once(Some(Rat::zero())).chain(p.iter().enumerate().map(|(i, c)| c.div(&Rat::from(i as i64 + 1)))).collect();
            let out = write(&up?, self.x);
            self.say("Each power goes up by one", format!("{} -> {}", n.text(), out.text()));
            return Some(out);
        }
        match n {
            Node::Neg(a) => return Some(neg(self.find(a, depth)?)),
            Node::Bin(op @ (Op::Add | Op::Sub), a, b) => {
                let mark = self.steps.len();
                if let Some(p) = self.find(a, depth + 1) {
                    if let Some(q) = self.find(b, depth + 1) {
                        return Some(bin(*op, p, q));
                    }
                }
                self.steps.truncate(mark);
            }
            _ => {}
        }
        let mut all = Vec::new();
        factor_list(n, &num(1), &mut all);
        let (still, moving): (Vec<_>, Vec<_>) = all.into_iter().partition(|f| !f.0.has(self.x) && !f.1.has(self.x));
        let k = simplify(&product(&still));
        let with = |f: Node| if k == num(1) { f } else { mul(k.clone(), f) };
        if k != num(1) {
            return self.find(&product(&moving), depth + 1).map(with);
        }
        let mark = self.steps.len();
        for way in 0..8 {
            let found = match way {
                0 => self.substitute(n, &moving),
                1 => self.fractions(n),
                2 => self.roots(n, &moving),
                3 => self.parts(n, &moving, depth),
                4 => self.inside(n, depth),
                5 => self.line_root(n, depth),
                6 => self.angles(n, &moving, depth),
                _ => self.spread(n, depth),
            };
            if found.is_some() {
                return found;
            }
            self.steps.truncate(mark);
        }
        None
    }

    /// What `h` of `u` comes from: the table everyone learns.
    fn table(h: &Node, e: &Rat, u: &Node) -> Option<Node> {
        let u = || u.clone();
        let sq = |a: Node| pow(a, num(2));
        let power = e.to_i64();
        Some(match (h, power) {
            (Node::Fun(f, _), Some(1)) => match f {
                Func::Sin => neg(fun(Func::Cos, u())),
                Func::Cos => fun(Func::Sin, u()),
                Func::Tan => neg(ln_abs(fun(Func::Cos, u()))),
                Func::Sinh => fun(Func::Cosh, u()),
                Func::Cosh => fun(Func::Sinh, u()),
                Func::Tanh => fun(Func::Ln, fun(Func::Cosh, u())),
                Func::Ln => sub(mul(u(), fun(Func::Ln, u())), u()),
                Func::Log => div(sub(mul(u(), fun(Func::Ln, u())), u()), fun(Func::Ln, num(10))),
                Func::Log2 => div(sub(mul(u(), fun(Func::Ln, u())), u()), fun(Func::Ln, num(2))),
                Func::Asin => add(mul(u(), fun(Func::Asin, u())), fun(Func::Sqrt, sub(num(1), sq(u())))),
                Func::Acos => sub(mul(u(), fun(Func::Acos, u())), fun(Func::Sqrt, sub(num(1), sq(u())))),
                Func::Atan => sub(mul(u(), fun(Func::Atan, u())), div(fun(Func::Ln, add(sq(u()), num(1))), num(2))),
                Func::Asinh => sub(mul(u(), fun(Func::Asinh, u())), fun(Func::Sqrt, add(sq(u()), num(1)))),
                Func::Acosh => sub(mul(u(), fun(Func::Acosh, u())), fun(Func::Sqrt, sub(sq(u()), num(1)))),
                Func::Atanh => add(mul(u(), fun(Func::Atanh, u())), div(fun(Func::Ln, sub(num(1), sq(u()))), num(2))),
                Func::Abs => div(mul(u(), fun(Func::Abs, u())), num(2)),
                Func::Exp10 => div(h.clone(), fun(Func::Ln, num(10))),
                _ => return None,
            },
            (Node::Fun(Func::Cos, _), Some(-2)) => fun(Func::Tan, u()),
            (Node::Fun(Func::Sin, _), Some(-2)) => neg(div(num(1), fun(Func::Tan, u()))),
            (Node::Fun(Func::Cosh, _), Some(-2)) => fun(Func::Tanh, u()),
            (Node::Fun(Func::Tan, _), Some(k @ 2..=9)) => {
                // Two powers less each time.
                let less = if k == 2 { u() } else { Self::table(h, &Rat::from(k - 2), &u())? };
                sub(div(pow(h.clone(), num(k - 1)), num(k - 1)), less)
            }
            (Node::Fun(Func::Cos, _), Some(-1)) => ln_abs(add(fun(Func::Tan, u()), div(num(1), fun(Func::Cos, u())))),
            (Node::Fun(Func::Sin, _), Some(-1)) => ln_abs(fun(Func::Tan, div(u(), num(2)))),
            // c^u
            (Node::Bin(Op::Pow, c, _), Some(k)) if k != 0 => {
                let up = if k == 1 { h.clone() } else { pow((**c).clone(), simplify(&mul(num(k), u()))) };
                let below = if matches!(**c, Node::Fun(Func::E, _)) { num(k) } else { simplify(&mul(num(k), fun(Func::Ln, (**c).clone()))) };
                if below == num(1) { up } else { div(up, below) }
            }
            _ => return None,
        })
    }

    /// One part is something of `u`, and the rest is the slope of `u`.
    fn substitute(&mut self, n: &Node, all: &[(Node, Node)]) -> Option<Node> {
        for (i, (base, e)) in all.iter().enumerate() {
            let Node::Num(e) = e else { continue };
            let rest: Vec<(Node, Node)> = all.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, f)| f.clone()).collect();
            let inner = match base {
                Node::Fun(_, u) => Some((**u).clone()),
                Node::Bin(Op::Pow, c, u) if !c.has(self.x) => Some((**u).clone()),
                _ => None,
            };
            let mut ways: Vec<(Node, Node)> = Vec::new();
            if let Some(u) = inner.filter(|u| u.has(self.x)) {
                if let Some(f) = Self::table(base, e, &u) {
                    ways.push((u, f));
                }
            }
            // The base itself, to a power.
            let up = e.add(&Rat::one())?;
            ways.push((base.clone(), if up.is_zero() { ln_abs(base.clone()) } else { div(pow(base.clone(), Node::Num(up.clone())), Node::Num(up)) }));
            for (u, f) in ways {
                let du = self.slope(&u)?;
                if du == num(0) {
                    continue;
                }
                let k = simplify(&div(product(&rest), du.clone()));
                let k = if k.has(self.x) { self.steady(&k) } else { Some(k) };
                let Some(k) = k else { continue };
                if u != Node::Name(self.x.into()) && !(rest.is_empty() && !du.has(self.x)) {
                    self.say("Put one part as u", format!("u = {}, and its slope {} is there too", u.text(), du.text()));
                }
                let out = simplify(&mul(k, f));
                self.say("By the table", format!("{} -> {}", n.text(), out.text()));
                return Some(out);
            }
        }
        None
    }

    /// Something further in is `u`, and nothing but `u` is left once its slope is taken out.
    fn inside(&mut self, n: &Node, depth: usize) -> Option<Node> {
        fn all(n: &Node, x: &str, out: &mut Vec<Node>) {
            if matches!(n, Node::Fun(..) | Node::Bin(Op::Pow, ..)) && n.has(x) && !out.contains(n) {
                out.push(n.clone());
            }
            n.parts().iter().for_each(|p| all(p, x, out));
        }
        fn swap(n: &Node, from: &Node, to: &Node) -> Node {
            if let (Node::Bin(Op::Pow, a, v), Node::Bin(Op::Pow, b, w)) = (from, n) {
                // e^(2x) is (e^x)^2
                if a == b {
                    // Half a power only of what is never below nothing: sqrt(x^6) isn't x^3.
                    match simplify(&div((**w).clone(), (**v).clone())) {
                        Node::Num(k) if k.is_whole() || matches!(**a, Node::Fun(Func::E, _)) => return simplify(&pow(to.clone(), Node::Num(k))),
                        _ => {}
                    }
                }
            }
            if n == from { to.clone() } else { n.map(&mut |p| Ok(swap(p, from, to))).unwrap_or(n.clone()) }
        }
        // A letter that isn't in use.
        let letter = ["u", "w", "q", "k"].into_iter().find(|l| !n.has(l) && *l != self.x)?;
        let to = Node::Name(letter.into());
        let mut ways = Vec::new();
        all(n, self.x, &mut ways);
        ways.truncate(6);
        ways.extend((2..=4).map(|k| pow(Node::Name(self.x.into()), num(k))));
        for u in ways.into_iter().filter(|u| u != n) {
            let Some(du) = self.slope(&u).filter(|d| *d != num(0)) else { continue };
            let left = simplify(&swap(&simplify(&div(n.clone(), du.clone())), &u, &to));
            if left.has(self.x) {
                continue;
            }
            let mut f = Finder { x: letter, steps: Vec::new(), tried: self.tried + 1 };
            let found = f.find(&left, depth + 2);
            self.tried = f.tried;
            if let Some(g) = found {
                self.say("Put one part as another letter", format!("{letter} = {}, and what is left is {}", u.text(), left.text()));
                self.steps.extend(f.steps);
                return Some(swap(&g, &to, &u));
            }
        }
        None
    }

    /// With a root of `ax + b` as the letter, the root is gone.
    fn line_root(&mut self, n: &Node, depth: usize) -> Option<Node> {
        // The line, and which root of it.
        fn look(n: &Node, x: &str) -> Option<(Node, i64)> {
            let hit = match n {
                Node::Fun(Func::Sqrt, a) => Some(((**a).clone(), 2)),
                Node::Fun(Func::Cbrt, a) => Some(((**a).clone(), 3)),
                Node::Bin(Op::Pow, a, k) => match &**k {
                    Node::Num(k) if !k.is_whole() => k.bottom().to_u64().filter(|d| *d <= 4).map(|d| ((**a).clone(), d as i64)),
                    _ => None,
                },
                _ => None,
            };
            hit.filter(|h| polynomial(&h.0, x).is_some_and(|p| p.len() == 2)).or_else(|| n.parts().iter().find_map(|p| look(p, x)))
        }
        fn swap(n: &Node, x: &str, line: &Node, m: i64, t: &Node, new_x: &Node) -> Node {
            let up = match n {
                Node::Fun(Func::Sqrt, a) if **a == *line => Some(Rat::ratio(1, 2)),
                Node::Fun(Func::Cbrt, a) if **a == *line => Some(Rat::ratio(1, 3)),
                Node::Bin(Op::Pow, a, k) if **a == *line => if let Node::Num(k) = &**k { Some(k.clone()) } else { None },
                _ => None,
            };
            if let Some(k) = up.and_then(|k| k.mul(&Rat::from(m))).filter(Rat::is_whole) {
                return pow(t.clone(), Node::Num(k));
            }
            if matches!(n, Node::Name(w) if w == x) {
                return new_x.clone();
            }
            n.map(&mut |p| Ok(swap(p, x, line, m, t, new_x))).unwrap_or(n.clone())
        }
        let (line, m) = look(n, self.x)?;
        let p = polynomial(&line, self.x)?;
        let letter = ["t", "w", "q", "k"].into_iter().find(|l| !n.has(l) && *l != self.x)?;
        let t = Node::Name(letter.into());
        let new_x = simplify(&div(sub(pow(t.clone(), num(m)), Node::Num(p[0].clone())), Node::Num(p[1].clone())));
        let left = mul(swap(n, self.x, &line, m, &t, &new_x), mul(Node::Num(Rat::from(m).div(&p[1])?), pow(t.clone(), num(m - 1))));
        let left = match ratio(&left, letter) {
            Some((a, b)) => div(write(&a, letter), write(&b, letter)),
            None => left,
        };
        let root = if m == 2 { fun(Func::Sqrt, line) } else { pow(line, rat(1, m as u64)) };
        let mut f = Finder { x: letter, steps: Vec::new(), tried: self.tried + 1 };
        let found = f.find(&left, depth + 2);
        self.tried = f.tried;
        let g = found?;
        self.say("Take the root as a letter", format!("{letter} = {}, and what is left is {}", root.text(), simplify(&left).text()));
        self.steps.extend(f.steps);
        put_in(&g, &[letter.into()], &[root]).ok()
    }

    /// The same everywhere, though it has x in it: then what it is, if that is a simple fraction.
    fn steady(&self, k: &Node) -> Option<Node> {
        let q = Quick::new(&Names::default(), k, self.x, AngleMode::Radians).ok()?;
        let all: Vec<f64> = [0.31, 0.77, 1.39, 2.21, 3.67, -0.43, -1.87].into_iter().map(|x| q.at(x)).filter(|v| v.is_finite()).collect();
        let first = *all.first().filter(|_| all.len() >= 3)?;
        if first == 0.0 || all.iter().any(|v| (v - first).abs() > 1e-10 * first.abs()) {
            return None;
        }
        (1..=60u64).find(|d| (first * *d as f64 - (first * *d as f64).round()).abs() < 1e-9 * *d as f64).map(|d| rat((first * d as f64).round() as i64, d))
    }

    /// One polynomial over another.
    fn fractions(&mut self, n: &Node) -> Option<Node> {
        let (p, q) = ratio(n, self.x)?;
        if q.len() == 1 {
            return None;
        }
        let (whole, parts) = split(&p, &q)?;
        if parts.iter().any(|p| p.1.len() > 3) {
            return None;
        }
        let mut shown: Vec<Node> = Vec::new();
        if !is_nothing(&whole) {
            shown.push(write(&whole, self.x));
        }
        shown.extend(parts.iter().map(|p| piece_node(p, self.x)));
        let shown = sum_of(shown).text();
        if parts.len() > 1 || !is_nothing(&whole) {
            self.say("Split into simple fractions", format!("{} = {shown}", n.text()));
        }
        let mut out = Vec::new();
        if !is_nothing(&whole) {
            out.push(self.find(&write(&whole, self.x), 1)?);
        }
        for p in &parts {
            let f = self.simple(p)?;
            self.say("One of them", format!("{} -> {}", piece_node(p, self.x).text(), f.text()));
            out.push(f);
        }
        out.into_iter().reduce(add)
    }

    /// A number or `Bx + C` over a line or a parabola, to a power.
    fn simple(&self, (above, below, k): &Piece) -> Option<Node> {
        let q = write(below, self.x);
        let k = *k as i64;
        if below.len() == 2 {
            let c = above[0].div(&below[1])?;
            return Some(simplify(&if k == 1 { mul(Node::Num(c), ln_abs(q)) } else { mul(Node::Num(c.div(&Rat::from(1 - k))?), pow(q, num(1 - k))) }));
        }
        let (c, b, a) = (&below[0], &below[1], &below[2]);
        let (cc, bb) = (&above[0], above.get(1).cloned().unwrap_or(Rat::zero()));
        let two_a = a.add(a)?;
        let mut out = Vec::new();
        // B/2a times the slope of what is below, and a number over it.
        let head = bb.div(&two_a)?;
        if !head.is_zero() {
            out.push(if k == 1 { mul(Node::Num(head.clone()), ln_abs(q.clone())) } else { mul(Node::Num(head.div(&Rat::from(1 - k))?), pow(q.clone(), num(1 - k))) });
        }
        let mut left = cc.sub(&head.mul(b)?)?;
        // 4ac - b^2
        let gap = a.mul(c)?.mul(&Rat::from(4))?.sub(&b.mul(b)?)?;
        let line = write(&[b.clone(), two_a.clone()], self.x);
        for j in (2..=k).rev() {
            // One power less at a time.
            let m = gap.mul(&Rat::from(j - 1))?;
            out.push(mul(Node::Num(left.div(&m)?), mul(line.clone(), pow(q.clone(), num(1 - j)))));
            left = left.mul(&two_a)?.mul(&Rat::from(2 * j - 3))?.div(&m)?;
        }
        if !left.is_zero() {
            let s = root(&gap.abs())?;
            out.push(if gap.is_negative() {
                mul(div(Node::Num(left), s.clone()), ln_abs(div(sub(line.clone(), s.clone()), add(line, s))))
            } else {
                mul(div(mul(num(2), Node::Num(left)), s.clone()), fun(Func::Atan, over(&[b.clone(), two_a], &s, self.x)))
            });
        }
        Some(out.into_iter().map(|n| simplify(&n)).reduce(add).unwrap_or(num(0)))
    }

    /// A square root of a parabola, above or below, with at most a line beside it.
    fn roots(&mut self, n: &Node, all: &[(Node, Node)]) -> Option<Node> {
        let half = Rat::ratio(1, 2);
        let i = all.iter().position(|(b, e)| matches!(e, Node::Num(e) if e.abs() == half) && polynomial(b, self.x).is_some_and(|p| p.len() == 3))?;
        let q = polynomial(&all[i].0, self.x)?;
        let above = matches!(&all[i].1, Node::Num(e) if !e.is_negative());
        let rest: Vec<(Node, Node)> = all.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, f)| f.clone()).collect();
        let p = polynomial(&simplify(&product(&rest)), self.x).filter(|p| p.len() <= 2)?;
        let (c, b, a) = (&q[0], &q[1], &q[2]);
        let two_a = a.add(a)?;
        let root_q = fun(Func::Sqrt, write(&q, self.x));
        let line = write(&[b.clone(), two_a.clone()], self.x);
        let disc = b.mul(b)?.sub(&a.mul(c)?.mul(&Rat::from(4))?)?;
        // 1 over the root.
        let base = if a.is_negative() {
            if disc.is_negative() || disc.is_zero() {
                return None;
            }
            neg(div(fun(Func::Asin, over(&[b.clone(), two_a.clone()], &root(&disc)?, self.x)), root(&a.neg())?))
        } else {
            let s = root(a)?;
            div(ln_abs(add(simplify(&mul(mul(num(2), s.clone()), root_q.clone())), line.clone())), s)
        };
        let slope = p.get(1).cloned().unwrap_or(Rat::zero()).div(&two_a)?;
        let left = p[0].sub(&slope.mul(b)?)?;
        let mut out = Vec::new();
        if above {
            // The root itself: down to 1 over it.
            if !slope.is_zero() {
                out.push(mul(Node::Num(slope.mul(&Rat::ratio(2, 3))?), pow(write(&q, self.x), rat(3, 2))));
            }
            let four_a = two_a.add(&two_a)?;
            out.push(mul(Node::Num(left.div(&four_a)?), mul(line, root_q)));
            out.push(mul(Node::Num(left.mul(&disc.neg())?.div(&four_a.add(&four_a)?)?), base));
        } else {
            if !slope.is_zero() {
                out.push(mul(Node::Num(slope.add(&slope)?), root_q));
            }
            out.push(mul(Node::Num(left), base));
        }
        let f = simplify(&out.into_iter().map(|n| simplify(&n)).reduce(add)?);
        self.say("A root of a square: by the table", format!("{} -> {}", n.text(), f.text()));
        Some(f)
    }

    /// The product rule, backwards.
    fn parts(&mut self, n: &Node, all: &[(Node, Node)], depth: usize) -> Option<Node> {
        let (poly, rest): (Vec<_>, Vec<_>) = all.iter().cloned().partition(|f| polynomial(&product(core::slice::from_ref(f)), self.x).is_some());
        let one = Node::Num(Rat::one());
        // e^(ax) sin(bx): twice by parts comes back to the start, so solve for it.
        if let ([(p, k1), (q, k2)], true) = (&rest[..], poly.is_empty()) {
            let ((ex, k1), (tr, k2)) = if matches!(p, Node::Bin(Op::Pow, ..)) { ((p, k1), (q, k2)) } else { ((q, k2), (p, k1)) };
            if let (Node::Bin(Op::Pow, c, u), Node::Fun(f @ (Func::Sin | Func::Cos), v), true) = (ex, tr, *k1 == one && *k2 == one) {
                let a = simplify(&mul(self.slope(u)?, fun(Func::Ln, (**c).clone())));
                let b = self.slope(v)?;
                if !a.has(self.x) && !b.has(self.x) {
                    let (s, co) = (fun(Func::Sin, (**v).clone()), fun(Func::Cos, (**v).clone()));
                    let inside = if *f == Func::Sin { sub(mul(a.clone(), s), mul(b.clone(), co)) } else { add(mul(a.clone(), co), mul(b.clone(), s)) };
                    let out = div(mul(ex.clone(), simplify(&inside)), simplify(&add(pow(a, num(2)), pow(b, num(2)))));
                    self.say("By parts twice, and it comes back to itself", format!("{} -> {}", n.text(), out.text()));
                    return Some(out);
                }
            }
        }
        let p = simplify(&product(&poly));
        let g_node = simplify(&product(&rest));
        let up = |s: &mut Self, u: &Node, dv: &Node| -> Option<Node> {
            let v = simplify(&s.find(dv, depth + 1)?);
            let du = s.slope(u)?;
            s.say("By parts", format!("{} times {}, less what comes of {}", u.text(), v.text(), simplify(&mul(v.clone(), du.clone())).text()));
            let back = s.find(&mul(v.clone(), du), depth + 1)?;
            Some(sub(mul(u.clone(), v), back))
        };
        let wave = |f: &(Node, Node)| matches!(f.0, Node::Bin(Op::Pow, ..) | Node::Fun(Func::Sin | Func::Cos, _)) && f.1 == one;
        if rest.len() == 2 && !poly.is_empty() && rest.iter().all(wave) {
            return up(self, &p, &g_node);
        }
        let [(g, e)] = &rest[..] else { return None };
        match g {
            // These get simpler when their slope is taken.
            Node::Fun(Func::Ln | Func::Log | Func::Log2 | Func::Asin | Func::Acos | Func::Atan | Func::Asinh | Func::Acosh | Func::Atanh, _) if matches!(e, Node::Num(e) if e.to_i64().is_some_and(|e| (1..=6).contains(&e))) => up(self, &g_node, &p),
            // And here the powers of x do.
            Node::Fun(Func::Sin | Func::Cos | Func::Sinh | Func::Cosh, u) | Node::Bin(Op::Pow, _, u) if !poly.is_empty() && self.slope(u).is_some_and(|d| !d.has(self.x)) => up(self, &p, &g_node),
            Node::Fun(Func::Cos | Func::Sin, u) if !poly.is_empty() && *e == num(-2) && self.slope(u).is_some_and(|d| !d.has(self.x)) => up(self, &p, &g_node),
            _ => None,
        }
    }

    /// Sines and cosines multiplied, as ones that are only added.
    fn angles(&mut self, n: &Node, all: &[(Node, Node)], depth: usize) -> Option<Node> {
        // k, and whether it is a sine or a cosine, and of what.
        let mut sum: Vec<(Rat, bool, Node)> = alloc::vec![(Rat::one(), false, num(0))];
        let mut rest = Vec::new();
        let mut count = 0;
        for (b, e) in all {
            let (Node::Fun(f @ (Func::Sin | Func::Cos), u), Some(k)) = (b, if let Node::Num(e) = e { e.to_i64().filter(|e| (1..=8).contains(e)) } else { None }) else {
                rest.push((b.clone(), e.clone()));
                continue;
            };
            for _ in 0..k {
                count += 1;
                let mut next: Vec<(Rat, bool, Node)> = Vec::new();
                for (k, is_sin, v) in &sum {
                    let half = k.mul(&Rat::ratio(1, 2))?;
                    let (less, more) = (simplify(&sub(v.clone(), (**u).clone())), simplify(&add(v.clone(), (**u).clone())));
                    let (p, q) = match (is_sin, *f == Func::Sin) {
                        (false, false) => ((half.clone(), false, less), (half, false, more)),
                        (true, true) => ((half.clone(), false, less), (half.neg(), false, more)),
                        (true, false) => ((half.clone(), true, less), (half, true, more)),
                        (false, true) => ((half.neg(), true, less), (half, true, more)),
                    };
                    for t in [p, q] {
                        match next.iter_mut().find(|o| o.1 == t.1 && o.2 == t.2) {
                            Some(o) => o.0 = o.0.add(&t.0)?,
                            None => next.push(t),
                        }
                    }
                }
                next.retain(|t| !t.0.is_zero());
                sum = next;
            }
        }
        if count < 2 {
            return None;
        }
        let whole = sum.into_iter().map(|(k, s, v)| simplify(&mul(Node::Num(k), if v == num(0) { num(!s as i64) } else { fun(if s { Func::Sin } else { Func::Cos }, v) }))).reduce(add).map(|n| simplify(&n))?;
        let rest = product(&rest);
        self.say("Waves multiplied are waves added", format!("{} = {}", n.text(), if rest == num(1) { whole.text() } else { format!("{}*({})", rest.text(), whole.text()) }));
        let all = from_terms(&terms(&mul(rest, whole))?);
        self.find(&all, depth + 1)
    }

    /// Multiplied out, if that makes a sum.
    fn spread(&mut self, n: &Node, depth: usize) -> Option<Node> {
        let all = terms(n)?;
        if all.len() < 2 {
            return None;
        }
        let sum = from_terms(&all);
        self.say("Multiply out", format!("{} = {}", n.text(), sum.text()));
        self.find(&sum, depth + 1)
    }
}

/// Whether the slope of `f` is `n`, to eleven digits, wherever both can be worked out.
fn checks(f: &Node, n: &Node, x: &str, letters: &[String]) -> bool {
    let Ok(d) = differentiate(f, x, &mut Vec::new()) else { return false };
    let all: Vec<&str> = core::iter::once(x).chain(letters.iter().map(String::as_str)).collect();
    let quick = |n: &Node| Quick::of(&Names::default(), n, &all, AngleMode::Radians);
    let (Ok(d), Ok(n)) = (quick(&d), quick(n)) else { return false };
    let mut good = 0;
    for x in [0.137, 0.41, 0.83, 1.27, 1.93, 2.71, 4.13, 7.7, -0.29, -0.71, -1.61, -3.3] {
        let at: Vec<f64> = core::iter::once(x).chain((0..letters.len()).map(|i| 0.7315 + i as f64 * 0.4177)).collect();
        let (p, q) = (d.at_all(&at), n.at_all(&at));
        if !p.is_finite() || !q.is_finite() {
            continue;
        }
        if (p - q).abs() > 1e-8 * (p.abs() + q.abs() + 1e-3) {
            return false;
        }
        good += 1;
    }
    good >= 3
}

/// The unknown names in it.
fn unknown(names: &Names, n: &Node) -> Vec<String> {
    let mut all = Vec::new();
    n.names(&mut all);
    all.retain(|n| names.known(n) == Known::No && n != "inf");
    all
}

/// Which letter it goes by: the one that was named, the only one, or x.
fn letter(names: &Names, n: &Node, given: Option<&Node>) -> Result<String, CalcError> {
    if let Some(Node::Name(x)) = given {
        return Ok(x.clone());
    }
    let all = unknown(names, n);
    match &all[..] {
        [] => Ok("x".into()),
        [x] => Ok(x.clone()),
        _ if all.iter().any(|n| n == "x") => Ok("x".into()),
        _ => Err(CalcError::Domain("Say which letter, as in diff(a t^2,t)")),
    }
}

fn opened(names: &Names, n: &Node) -> Result<Node, CalcError> {
    let all = unknown(names, n);
    expand_all(names, n, &all.iter().map(String::as_str).collect::<Vec<_>>(), 0)
}

pub fn derivative(names: &Names, n: &Node, given: Option<&Node>) -> Result<Answer, CalcError> {
    let x = letter(names, n, given)?;
    let n = opened(names, n)?;
    let mut steps = Vec::new();
    let node = differentiate(&n, &x, &mut steps)?;
    Ok(Answer::Formula { node, steps, note: if n.has_angle() { crate::calculus::RADIANS } else { "" } })
}

/// Something whose slope is `n`, checked.
fn antiderivative(names: &Names, n: &Node, x: &str) -> Result<(Node, Steps), CalcError> {
    let n = opened(names, n)?;
    let mut f = Finder { x, steps: Vec::new(), tried: 0 };
    let none = || CalcError::Domain("I can't find a formula for that one");
    let found = f.find(&n, 0).ok_or_else(none)?;
    let neat = simplify(&found);
    let letters: Vec<String> = unknown(names, &n).into_iter().filter(|l| l != x).collect();
    let spread = terms(&found).map(|t| from_terms(&t));
    let out = [Some(neat), spread, Some(found)].into_iter().flatten().filter(|g| checks(g, &n, x, &letters)).min_by_key(|g| g.text().chars().count()).ok_or_else(none)?;
    let mut steps = f.steps;
    let back = differentiate(&out, x, &mut Vec::new())?;
    steps.push(("Check: its slope is what you asked for", format!("{} -> {}", out.text(), back.text())));
    Ok((out, steps))
}

pub fn integral(names: &Names, n: &Node, given: Option<&Node>) -> Result<Answer, CalcError> {
    let x = letter(names, n, given)?;
    let (node, steps) = antiderivative(names, n, &x)?;
    let note = if n.has_angle() { "Plus any number. In radians." } else { "Plus any number." };
    Ok(Answer::Formula { node, steps, note })
}

/// The area from `a` to `b`, with how it was found if there is a formula.
pub fn area(names: &Names, n: &Node, a: &Node, b: &Node, value: Value) -> Answer {
    let go = || -> Option<Vec<(String, String)>> {
        let x = letter(names, n, None).ok()?;
        let (f, steps) = antiderivative(names, n, &x).ok()?;
        let at = |v: &Node| put_in(&f, core::slice::from_ref(&x), core::slice::from_ref(&opened(names, v).ok()?)).ok().map(|n| simplify(&n));
        let (top, bottom) = (at(b)?, at(a)?);
        let whole = simplify(&sub(top.clone(), bottom.clone()));
        let radians = Names { angle: AngleMode::Radians, ..names.clone() };
        let v = radians.value(&whole).ok()?.num;
        // A jump on the way makes the two ends say nothing.
        if (v.to_f64() - value.num.to_f64()).abs() > 1e-8 * value.num.size().max(1e-6) {
            return None;
        }
        let mut out: Vec<(String, String)> = steps.into_iter().map(|(a, b)| (a.into(), b)).collect();
        out.push(("At the far end".into(), top.text()));
        out.push(("At the near end".into(), bottom.text()));
        out.push(("One less the other".into(), whole.text()));
        Some(out)
    };
    match go() {
        Some(steps) => Answer::Worked { value, steps },
        None => Answer::Value(value),
    }
}

// ---- rewriting ----

fn formula(node: Node, steps: Steps) -> Answer { Answer::Formula { node, steps, note: "" } }

pub fn expand(names: &Names, n: &Node) -> Result<Answer, CalcError> {
    let n = opened(names, n)?;
    let all = terms(&n).ok_or(CalcError::Domain("That comes to too many parts"))?;
    let out = from_terms(&all);
    Ok(formula(out.clone(), alloc::vec![("Multiply out, and add up what is alike", format!("{} = {}", n.text(), out.text()))]))
}

pub fn factor(names: &Names, n: &Node) -> Result<Answer, CalcError> {
    let n = opened(names, n)?;
    let mut all = Vec::new();
    n.names(&mut all);
    let [x] = &all[..] else { return Err(CalcError::Domain("I factor with one letter at a time")) };
    let (p, q) = ratio(&n, x).ok_or(CalcError::Domain("I factor sums of powers, as in x^2-5x+6"))?;
    let mut front = Rat::one();
    let mut steps: Steps = Vec::new();
    let mut side = |p: &[Rat], up: bool| -> Option<Vec<Node>> {
        let (k, parts) = factors_of(p)?;
        front = if up { front.mul(&k)? } else { front.div(&k)? };
        for (f, _) in parts.iter().filter(|f| f.0.len() == 2) {
            let r = f[0].neg().div(&f[1])?;
            steps.push(("It is 0 here, so this divides it", format!("{x} = {}: {}", r.text(), write(f, x).text())));
        }
        for (f, _) in parts.iter().filter(|f| f.0.len() > 2) {
            steps.push(("No fraction makes this 0 or splits it", write(f, x).text()));
        }
        Some(parts.iter().map(|(f, n)| if *n > 1 { pow(write(f, x), num(*n as i64)) } else { write(f, x) }).collect())
    };
    let none = CalcError::Domain("That one is too big for me to factor");
    let above = side(&p, true).ok_or(none.clone())?;
    let below = side(&q, false).ok_or(none)?;
    let mut above = above;
    if !front.is_one() || above.is_empty() {
        above.insert(0, Node::Num(front));
    }
    let node = above.into_iter().reduce(mul).unwrap_or(num(1));
    let node = match below.into_iter().reduce(mul) {
        Some(b) => div(node, b),
        None => node,
    };
    Ok(formula(node, steps))
}

pub fn apart(names: &Names, n: &Node) -> Result<Answer, CalcError> {
    let n = opened(names, n)?;
    let mut all = Vec::new();
    n.names(&mut all);
    let as_in = CalcError::Domain("As in apart(1/(x^2-1))");
    let [x] = &all[..] else { return Err(as_in) };
    let (p, q) = ratio(&n, x).ok_or(as_in)?;
    let too_big = CalcError::Domain("That one is too big for me to take apart");
    let (_, parts) = factors_of(&q).ok_or(too_big.clone())?;
    let below = parts.iter().map(|(f, n)| if *n > 1 { pow(write(f, x), num(*n as i64)) } else { write(f, x) }).reduce(mul);
    let (whole, parts) = split(&p, &q).ok_or(too_big)?;
    let mut out = Vec::new();
    if !is_nothing(&whole) || parts.is_empty() {
        out.push(write(&whole, x));
    }
    out.extend(parts.iter().map(|p| piece_node(p, x)));
    let mut steps: Steps = Vec::new();
    if let Some(b) = below {
        steps.push(("Factor what is below", b.text()));
    }
    steps.push(("Find numbers that make every power of x come out", format!("over {}", parts.iter().map(|p| write(&p.1, x).text()).collect::<Vec<_>>().join(", "))));
    Ok(formula(sum_of(out), steps))
}

/// As short as it gets: tidied, multiplied out or factored.
pub fn shorten(names: &Names, n: &Node) -> Result<Answer, CalcError> {
    let n = opened(names, n)?;
    let mut ways = alloc::vec![simplify(&n)];
    if let Some(t) = terms(&n) {
        // sin^2 + cos^2 is 1, wherever the two come alike.
        ways.push(simplify(&from_terms(&squares(t))));
    }
    if let Ok(Answer::Formula { node, .. }) = factor(names, &n) {
        ways.push(node);
    }
    let mut all = Vec::new();
    n.names(&mut all);
    if let [x] = &all[..] {
        if let Some((p, q)) = ratio(&n, x) {
            ways.push(if q.len() == 1 { write(&divide(&p, &q).ok_or(CalcError::Overflow)?.0, x) } else { div(write(&p, x), write(&q, x)) });
        }
    }
    // Only what is really worth the same.
    let letters = all.clone();
    let ref_names: Vec<&str> = letters.iter().map(String::as_str).collect();
    let quick = |n: &Node| Quick::of(names, n, &ref_names, AngleMode::Radians);
    let first = quick(&n)?;
    let best = ways.into_iter().filter(|w| {
        quick(w).is_ok_and(|q| (0..12).all(|k| {
            let at: Vec<f64> = (0..letters.len()).map(|i| ((k * 7 + i * 5) as f64 * 0.6180339887).fract() * 6.0 - 2.7).collect();
            let (a, b) = (first.at_all(&at), q.at_all(&at));
            !a.is_finite() || (a - b).abs() <= 1e-8 * (a.abs() + b.abs() + 1e-3)
        }))
    }).min_by_key(|w| w.text().chars().count());
    Ok(formula(best.unwrap_or(n.clone()), Vec::new()))
}

fn squares(mut all: Vec<Term>) -> Vec<Term> {
    for _ in 0..12 {
        let found = all.iter().enumerate().find_map(|(i, (k, f))| {
            f.iter().enumerate().find_map(|(j, (n, e))| {
                let Node::Fun(Func::Sin, u) = n else { return None };
                if *e < 2 {
                    return None;
                }
                let mut rest = f.clone();
                rest[j].1 -= 2;
                rest.retain(|f| f.1 != 0);
                let mut other = rest.clone();
                let cos = Node::Fun(Func::Cos, u.clone());
                match other.iter_mut().find(|f| f.0 == cos) {
                    Some(f) => f.1 += 2,
                    None => other.push((cos, 2)),
                }
                other.sort_by_key(|f| f.0.text());
                let m = all.iter().position(|t| t.1 == other)?;
                Some((i, m, k.clone(), rest))
            })
        });
        let Some((i, m, k, rest)) = found else { break };
        // k sin^2 + j cos^2 = k + (j-k) cos^2
        let Some(less) = all[m].0.sub(&k) else { break };
        all[m].0 = less;
        all.remove(i);
        match all.iter_mut().find(|t| t.1 == rest) {
            Some(t) => t.0 = t.0.add(&k).unwrap_or(t.0.clone()),
            None => all.push((k, rest)),
        }
        all.retain(|t| !t.0.is_zero());
    }
    all
}

// ---- power series ----

/// `c[0] t^low + c[1] t^(low+1) + …`, as far as it is known.
#[derive(Clone, Debug)]
struct Series {
    low: i32,
    c: Vec<Num>,
}

fn n_op(op: Op, a: &Num, b: &Num) -> Option<Num> { Num::op(op, a, b).ok().filter(|n| n.size().is_finite() || n.is_exact()) }
fn n_zero() -> Num { Num::Exact(Rat::zero()) }
fn n_int(k: i64) -> Num { Num::Exact(Rat::from(k)) }
fn n_is0(n: &Num) -> bool { n.size() < 1e-13 }

impl Series {
    fn flat(v: Num, terms: usize) -> Series {
        let mut c = alloc::vec![n_zero(); terms];
        c[0] = v;
        Series { low: 0, c }
    }

    fn end(&self) -> i32 { self.low + self.c.len() as i32 }

    fn at(&self, p: i32) -> Num { usize::try_from(p - self.low).ok().and_then(|i| self.c.get(i)).cloned().unwrap_or(n_zero()) }

    /// Without the nothings in front.
    fn tight(mut self) -> Series {
        while self.c.len() > 1 && n_is0(&self.c[0]) {
            self.c.remove(0);
            self.low += 1;
        }
        self
    }

    fn sum(&self, o: &Series, op: Op) -> Option<Series> {
        let (low, end) = (self.low.min(o.low), self.end().min(o.end()));
        if end <= low {
            return None;
        }
        Some(Series { low, c: (low..end).map(|p| n_op(op, &self.at(p), &o.at(p))).collect::<Option<_>>()? })
    }

    fn times(&self, o: &Series) -> Option<Series> {
        let n = self.c.len().min(o.c.len());
        let c = (0..n).map(|k| (0..=k).try_fold(n_zero(), |s, i| n_op(Op::Add, &s, &n_op(Op::Mul, &self.c[i], &o.c[k - i])?))).collect::<Option<_>>()?;
        Some(Series { low: self.low + o.low, c })
    }

    fn over(&self, o: &Series) -> Option<Series> {
        let (a, b) = (self.clone(), o.clone().tight());
        if n_is0(&b.c[0]) {
            return None;
        }
        let n = a.c.len().min(b.c.len());
        let mut c: Vec<Num> = Vec::with_capacity(n);
        for k in 0..n {
            let less = (0..k).try_fold(a.c[k].clone(), |s, i| n_op(Op::Sub, &s, &n_op(Op::Mul, &c[i], &b.c[k - i])?))?;
            c.push(n_op(Op::Div, &less, &b.c[0])?);
        }
        Some(Series { low: a.low - b.low, c })
    }

    /// Starting at the power 0, and that number apart.
    fn plain(&self) -> Option<(Num, Vec<Num>)> {
        let s = self.clone();
        if s.low < 0 {
            let s = s.tight();
            if s.low < 0 {
                return None;
            }
            return s.plain();
        }
        let n = s.end() as usize;
        let c: Vec<Num> = (0..n as i32).map(|p| s.at(p)).collect();
        Some((c[0].clone(), c))
    }

    fn slope(&self) -> Option<Series> { Some(Series { low: self.low - 1, c: self.c.iter().enumerate().map(|(i, c)| n_op(Op::Mul, c, &n_int((self.low + i as i32) as i64))).collect::<Option<_>>()? }) }

    /// The one with this slope that starts with `first`.
    fn rise(&self, first: Num) -> Option<Series> {
        let s = self.clone();
        let mut c = alloc::vec![first];
        for p in 0..s.end() {
            c.push(n_op(Op::Div, &s.at(p), &n_int(p as i64 + 1))?);
        }
        (s.clone().tight().low >= 0 || n_is0(&s.tight().c[0])).then_some(Series { low: 0, c })
    }

    fn exp(&self) -> Option<Series> {
        let (a0, a) = self.plain()?;
        let mut b = alloc::vec![exact(Func::Exp, &a0)?];
        for k in 1..a.len() {
            let s = (1..=k).try_fold(n_zero(), |s, j| n_op(Op::Add, &s, &n_op(Op::Mul, &n_op(Op::Mul, &n_int(j as i64), &a[j])?, &b[k - j])?))?;
            b.push(n_op(Op::Div, &s, &n_int(k as i64))?);
        }
        Some(Series { low: 0, c: b })
    }

    /// Sine and cosine, or the hyperbolic ones.
    fn waves(&self, round: bool) -> Option<(Series, Series)> {
        let (a0, a) = self.plain()?;
        let (f, g) = if round { (Func::Sin, Func::Cos) } else { (Func::Sinh, Func::Cosh) };
        let (mut s, mut c) = (alloc::vec![exact(f, &a0)?], alloc::vec![exact(g, &a0)?]);
        for k in 1..a.len() {
            let go = |o: &[Num]| (1..=k).try_fold(n_zero(), |t, j| n_op(Op::Add, &t, &n_op(Op::Mul, &n_op(Op::Mul, &n_int(j as i64), &a[j])?, &o[k - j])?)).and_then(|t| n_op(Op::Div, &t, &n_int(k as i64)));
            let (p, q) = (go(&c)?, go(&s)?);
            s.push(p);
            c.push(if round { n_op(Op::Sub, &n_zero(), &q)? } else { q });
        }
        Some((Series { low: 0, c: s }, Series { low: 0, c }))
    }

    fn power(&self, k: &Num) -> Option<Series> {
        let a = self.clone().tight();
        if n_is0(&a.c[0]) {
            return None;
        }
        let low = n_op(Op::Mul, k, &n_int(a.low as i64))?.exact()?.to_i64()?;
        // Below nothing only whole powers, and roots of what is above.
        if a.c[0].to_f64() < 0.0 && !k.exact().is_some_and(Rat::is_whole) {
            return None;
        }
        let mut b = alloc::vec![Num::op(Op::Pow, &a.c[0], k).ok().filter(|n| !matches!(n, Num::Complex(_)))?];
        for i in 1..a.c.len() {
            let s = (1..=i).try_fold(n_zero(), |s, j| {
                let w = n_op(Op::Sub, &n_op(Op::Mul, k, &n_int(j as i64))?, &n_int((i - j) as i64))?;
                n_op(Op::Add, &s, &n_op(Op::Mul, &n_op(Op::Mul, &w, &a.c[j])?, &b[i - j])?)
            })?;
            b.push(n_op(Op::Div, &s, &n_op(Op::Mul, &a.c[0], &n_int(i as i64))?)?);
        }
        Some(Series { low: low as i32, c: b })
    }

    fn ln(&self) -> Option<Series> {
        let (a0, _) = self.plain()?;
        if a0.to_f64() <= 0.0 || n_is0(&a0) {
            return None;
        }
        self.slope()?.over(self)?.rise(exact(Func::Ln, &a0)?)
    }

    fn of(n: &Node, x: &str, here: &Series, terms: usize) -> Option<Series> {
        if !n.has(x) {
            let names = Names { angle: AngleMode::Radians, ..Names::default() };
            return Some(Series::flat(names.value(n).ok().filter(Value::is_plain)?.num, terms));
        }
        let go = |n: &Node| Series::of(n, x, here, terms);
        Some(match n {
            Node::Name(_) => here.clone(),
            Node::Neg(a) => Series::flat(n_zero(), terms).sum(&go(a)?, Op::Sub)?,
            Node::Bin(op @ (Op::Add | Op::Sub), a, b) => go(a)?.sum(&go(b)?, *op)?,
            Node::Bin(Op::Mul, a, b) => go(a)?.times(&go(b)?)?,
            Node::Bin(Op::Div, a, b) => go(a)?.over(&go(b)?)?,
            Node::Bin(Op::Pow, a, b) => {
                if matches!(**a, Node::Fun(Func::E, _)) {
                    go(b)?.exp()?
                } else if b.has(x) {
                    go(b)?.times(&go(a)?.ln()?)?.exp()?
                } else {
                    go(a)?.power(&go(b)?.c[0].clone())?
                }
            }
            Node::Fun(f, a) => {
                let u = go(a)?;
                let one = || Series::flat(n_int(1), terms);
                let square = || u.times(&u);
                let half = Num::Exact(Rat::ratio(1, 2));
                let start = |f: Func| exact(f, &u.plain()?.0);
                match f {
                    Func::Exp => u.exp()?,
                    Func::Ln => u.ln()?,
                    Func::Log => u.ln()?.over(&Series::flat(Num::Real(core::f64::consts::LN_10), terms))?,
                    Func::Log2 => u.ln()?.over(&Series::flat(Num::Real(core::f64::consts::LN_2), terms))?,
                    Func::Sin => u.waves(true)?.0,
                    Func::Cos => u.waves(true)?.1,
                    Func::Tan => {
                        let (s, c) = u.waves(true)?;
                        s.over(&c)?
                    }
                    Func::Sinh => u.waves(false)?.0,
                    Func::Cosh => u.waves(false)?.1,
                    Func::Tanh => {
                        let (s, c) = u.waves(false)?;
                        s.over(&c)?
                    }
                    Func::Sqrt => u.power(&half)?,
                    Func::Square => square()?,
                    Func::Cube => square()?.times(&u)?,
                    Func::Reciprocal => one().over(&u)?,
                    Func::Atan => u.slope()?.over(&one().sum(&square()?, Op::Add)?)?.rise(start(Func::Atan)?)?,
                    Func::Atanh => u.slope()?.over(&one().sum(&square()?, Op::Sub)?)?.rise(start(Func::Atanh)?)?,
                    Func::Asin => u.slope()?.over(&one().sum(&square()?, Op::Sub)?.power(&half)?)?.rise(start(Func::Asin)?)?,
                    Func::Acos => Series::flat(n_zero(), terms).sum(&u.slope()?.over(&one().sum(&square()?, Op::Sub)?.power(&half)?)?, Op::Sub)?.rise(start(Func::Acos)?)?,
                    Func::Asinh => u.slope()?.over(&one().sum(&square()?, Op::Add)?.power(&half)?)?.rise(start(Func::Asinh)?)?,
                    _ => return None,
                }
            }
            _ => return None,
        })
    }
}

/// The function of a number, exact in the places where everyone knows it.
fn exact(f: Func, a: &Num) -> Option<Num> {
    if a.exact().is_some_and(Rat::is_zero) {
        match f {
            Func::Exp | Func::Cos | Func::Cosh => return Some(n_int(1)),
            Func::Sin | Func::Sinh | Func::Atan | Func::Asin | Func::Asinh | Func::Atanh => return Some(n_zero()),
            _ => {}
        }
    }
    if f == Func::Ln && a.exact().is_some_and(Rat::is_one) {
        return Some(n_zero());
    }
    Num::func(f, a, AngleMode::Radians).ok().filter(|n| !matches!(n, Num::Complex(_)))
}

pub fn taylor(names: &Names, n: &Node, about: Option<Num>, most: usize) -> Result<Answer, CalcError> {
    let x = letter(names, n, None)?;
    let n = opened(names, n)?;
    let about = about.unwrap_or(n_zero());
    let terms = most + 1;
    let mut c = alloc::vec![n_zero(); terms + 6];
    c[0] = about.clone();
    c[1] = n_int(1);
    let none = CalcError::Domain("It has no such series there");
    let s = Series::of(&n, &x, &Series { low: 0, c }, terms + 6).ok_or(none.clone())?;
    let (_, c) = s.plain().ok_or(none)?;
    let t = if about.size() == 0.0 { Node::Name(x.clone()) } else { simplify(&sub(Node::Name(x.clone()), Node::from(about.clone()))) };
    let mut out: Option<Node> = None;
    let mut steps: Steps = Vec::new();
    for (i, k) in c.iter().take(terms).enumerate().filter(|(_, k)| !n_is0(k)) {
        let part = |k: Num| {
            let k = if k.is_exact() { Node::from(k) } else { guess_node(k.to_f64(), 1e-10).unwrap_or(Node::from(k)) };
            simplify(&mul(k, if i == 0 { num(1) } else { pow(t.clone(), num(i as i64)) }))
        };
        out = Some(match out {
            None => part(k.clone()),
            Some(o) if k.to_f64() < 0.0 => sub(o, part(n_op(Op::Sub, &n_zero(), k).ok_or(CalcError::Overflow)?)),
            Some(o) => add(o, part(k.clone())),
        });
    }
    let node = out.unwrap_or(num(0));
    // How good it is, one step away.
    let quick = |n: &Node| Quick::new(&Names::default(), n, &x, AngleMode::Radians);
    if let (Ok(f), Ok(g)) = (quick(&n), quick(&node)) {
        for by in [0.1, 0.5, 1.0] {
            let v = about.to_f64() + by;
            let (p, q) = (f.at(v), g.at(v));
            if p.is_finite() {
                steps.push(("How close it is", format!("at {}: {} against {}", Num::Real(v).short(), Num::Real(q).short(), Num::Real(p).short())));
            }
        }
    }
    Ok(Answer::Formula { node, steps, note: "And so on, with higher powers." })
}

/// What a rounded number probably is: a fraction, or one times pi, e or a root.
pub fn guess(v: f64) -> Option<String> { guess_node(v, 1e-10).map(|n| n.text()) }

/// As near as `near`, for its size.
fn guess_node(v: f64, near: f64) -> Option<Node> {
    use core::f64::consts::{E, PI};
    let simple = |v: f64, most: u64| (1..=most).find(|d| (v * *d as f64 - (v * *d as f64).round()).abs() < near * (v * *d as f64).abs().max(1.0)).map(|d| Rat::ratio((v * d as f64).round() as i64, d));
    if !v.is_finite() || v.abs() > 1e6 || v.abs() < 1e-6 {
        return (v == 0.0).then(|| num(0));
    }
    if let Some(r) = simple(v, 60) {
        return Some(Node::Num(r));
    }
    let with = |name: Node, k: Rat| simplify(&mul(Node::Num(k), name));
    let e = |k: i64| e_to(num(k));
    let all: Vec<(f64, Node)> = [(PI, fun(Func::Pi, num(0))), (PI * PI, pow(fun(Func::Pi, num(0)), num(2))), (1.0 / PI, div(num(1), fun(Func::Pi, num(0)))), (E, fun(Func::E, num(0))), (E * E, e(2)), (1.0 / E, e(-1)), ((-2f64).exp(), e(-2)), (PI.sqrt(), fun(Func::Sqrt, fun(Func::Pi, num(0))))]
        .into_iter()
        .chain([2i64, 3, 5, 6, 7, 10].into_iter().flat_map(|k| [((k as f64).sqrt(), fun(Func::Sqrt, num(k))), ((k as f64).ln(), fun(Func::Ln, num(k)))]))
        .collect();
    all.into_iter().find_map(|(w, n)| simple(v / w, 12).map(|k| with(n, k)))
}

/// Where it is going as x goes to `to`; `None` for no end.
pub fn limit(names: &Names, n: &Node, given: Option<&Node>, to: Option<Num>, far: f64) -> Result<Answer, CalcError> {
    let x = letter(names, n, given)?;
    let n = opened(names, n)?;
    let q = Quick::new(names, &n, &x, AngleMode::Radians)?;
    let words = |s: &str| Ok(Answer::Words(s.into()));
    const TERMS: usize = 12;
    let line = |low: i32, a: Num, b: Num| {
        let mut c = alloc::vec![n_zero(); TERMS];
        c[0] = a;
        c[1] = b;
        Series { low, c }
    };
    // Close by, or far off, on one side: is it settling, growing, or neither?
    let side = |s: f64| -> Option<f64> {
        let at = |h: f64| match &to {
            Some(a) => q.at(a.to_f64() + s * h),
            None => q.at(far / h),
        };
        let go = |by: f64| (3..=9).map(|k| at(by.powi(-k))).collect::<Vec<f64>>();
        let mut v = go(4.0);
        // Powers get too big to write long before that.
        if to.is_none() && v.iter().any(|v| !v.is_finite()) {
            v = go(2.0);
        }
        if v.iter().any(|v| v.is_nan()) {
            return None;
        }
        let (a, b, c) = (v[4], v[5], v[6]);
        if c.abs() > 1e3 && c.abs() > 1.5 * b.abs() && b.abs() > 1.5 * a.abs() {
            return Some(f64::INFINITY.copysign(c));
        }
        // Smaller and smaller waves.
        let most = |v: &[f64]| v.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
        if most(&v[5..]) < 1e-3 && most(&v[4..]) < 0.3 * most(&v[2..5]) && most(&v[2..5]) < 0.3 * most(&v[..3]) {
            return Some(0.0);
        }
        let (d, e) = (b - a, c - b);
        if e.abs() < 1e-7 * c.abs().max(1.0) && d.abs() < 1e-6 * c.abs().max(1.0) {
            return Some(c);
        }
        // Every step as long as the last, as with a logarithm.
        let steps: Vec<f64> = v.windows(2).map(|w| w[1] - w[0]).collect();
        if steps.windows(2).all(|w| w[1] / w[0] > 0.98) && e.abs() > 1e-3 {
            return Some(f64::INFINITY.copysign(e));
        }
        // Each step a good deal shorter than the one before: go where they lead.
        (steps[2..].windows(2).all(|w| (w[1] / w[0]).abs() < 0.7) && e.abs() < 0.05 * c.abs().max(1.0)).then(|| c - e * e / (e - d))
    };
    let sides: Vec<Option<f64>> = if to.is_some() { alloc::vec![side(-1.0), side(1.0)] } else { alloc::vec![side(1.0)] };
    let here = match &to {
        Some(a) => line(0, a.clone(), n_int(1)),
        None => line(-1, n_int(far as i64), n_zero()),
    };
    let s = Series::of(&n, &x, &here, TERMS).map(Series::tight);
    let shown = |v: f64| if v == f64::INFINITY { "inf".into() } else if v == f64::NEG_INFINITY { "-inf".into() } else { guess_node(v, 1e-8).map(|n| n.text()).unwrap_or_else(|| format!("about {}", crate::stats::brief((v * 1e7).round() / 1e7))) };
    if let Some(s) = s {
        let first = s.c[0].clone();
        let value = if n_is0(&first) || s.low > 0 { Some(n_zero()) } else if s.low == 0 { Some(first.clone()) } else { None };
        if let Some(v) = value {
            // The series and the numbers close by have to say the same.
            if sides.iter().flatten().all(|c| c.is_finite() && (c - v.to_f64()).abs() < 1e-3 * v.size().max(1.0)) && sides.iter().any(Option::is_some) {
                let text = guess(v.to_f64()).filter(|t| t.contains(|c: char| c.is_ascii_alphabetic()));
                let mut steps = alloc::vec![("As a series, near there".to_string(), describe(&s, &to))];
                if let Some(t) = text {
                    steps.push(("That looks like".into(), t));
                }
                return Ok(Answer::Worked { value: Value::from_num(v), steps });
            }
        } else {
            let up = first.to_f64() > 0.0;
            return match (to.is_some(), s.low % 2 != 0) {
                (true, true) => words(if up { "-inf from the left, inf from the right" } else { "inf from the left, -inf from the right" }),
                _ => words(if up { "inf" } else { "-inf" }),
            };
        }
    }
    match &sides[..] {
        [Some(a)] | [Some(a), None] | [None, Some(a)] => words(&shown(*a)),
        [Some(a), Some(b)] if a == b || (a - b).abs() < 1e-3 * a.abs().max(1.0) => words(&shown((a + b) / 2.0)),
        [Some(a), Some(b)] => words(&format!("{} from the left, {} from the right", shown(*a), shown(*b))),
        _ => words("It doesn't settle, as far as I can see"),
    }
}

fn describe(s: &Series, to: &Option<Num>) -> String {
    let t = match to {
        Some(a) if a.size() == 0.0 => "x".to_string(),
        Some(a) => format!("(x-{})", a.short()),
        None => "(1/x)".to_string(),
    };
    let parts: Vec<String> = s.c.iter().enumerate().filter(|(_, c)| !n_is0(c)).take(3).map(|(i, c)| {
        let p = s.low + i as i32;
        if p == 0 { c.short() } else { format!("{}{t}{}", if c.short() == "1" { String::new() } else { format!("{}*", c.short()) }, if p == 1 { String::new() } else { format!("^{p}") }) }
    }).collect();
    if parts.is_empty() { "0".into() } else { format!("{} + …", parts.join(" + ")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Products of things that can't be split come apart into just those.
    #[test]
    fn factoring_finds_everything() {
        let whole = |v: &[i64]| v.iter().map(|&n| Rat::from(n)).collect::<Poly>();
        let prime: Vec<Poly> = [&[1, 1][..], &[-1, 1], &[-7, 2], &[5, 3], &[0, 1], &[1, 0, 1], &[-2, 0, 1], &[1, 1, 1], &[3, -1, 2], &[-2, 0, 0, 1], &[1, 1, 0, 1], &[1, 0, 0, 0, 1], &[1, 1, 1, 1, 1], &[-11, 3, 0, 5]].iter().map(|v| whole(v)).collect();
        let mut seed = 7u64;
        let mut roll = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        for _ in 0..400 {
            let mut want: Vec<Poly> = Vec::new();
            let mut p = whole(&[1]);
            for _ in 0..1 + roll(5) {
                let f = prime[roll(prime.len())].clone();
                if p.len() + f.len() > 13 {
                    break;
                }
                p = times(&p, &f).unwrap();
                want.push(f);
            }
            let k = Rat::ratio(roll(19) as i64 - 9, 1 + roll(4) as u64);
            let k = if k.is_zero() { Rat::one() } else { k };
            let (front, got) = factors_of(&times(&p, &[k.clone()]).unwrap()).unwrap();
            let mut flat: Vec<Poly> = got.iter().flat_map(|(f, n)| (0..*n).map(|_| f.clone())).collect();
            let key = |p: &Poly| p.iter().map(Rat::text).collect::<Vec<_>>().join(",");
            flat.sort_by_key(key);
            want.sort_by_key(key);
            assert_eq!(flat, want);
            assert_eq!(front, k);
        }
    }

    /// Simple fractions add up to what they came from.
    #[test]
    fn simple_fractions_add_up() {
        let names = Names::default();
        for t in ["1/(x^3-x)", "(x^5+1)/(x^2(x-1)^2)", "x/(x^4+x^2)", "3/(4x^2-9)", "(2x+3)/((x^2+1)^2(x-1))", "x^2/(x-1)^3"] {
            let crate::expr::Line::Sum(n) = names.parse(t).unwrap() else { panic!() };
            let Ok(Answer::Formula { node, .. }) = apart(&names, &n) else { panic!("{t}") };
            let q = |n: &Node| Quick::new(&names, n, "x", AngleMode::Radians).unwrap();
            for x in [0.3, 1.9, -2.7, 11.0] {
                let (a, b) = (q(&n).at(x), q(&node).at(x));
                assert!((a - b).abs() < 1e-9 * (1.0 + a.abs()), "{t} at {x}: {}", node.text());
            }
        }
    }
}
