//! Numbers with an `i` in them. The parts are exact when they can be.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::big::Rat;
use crate::eval::Num;
use crate::functions::{finite, AngleMode, CalcError, Func, Op};

type Pair = (f64, f64);

fn zero() -> Num { Num::Exact(Rat::zero()) }

/// Both parts; a plain number has nothing in the second.
pub fn parts(n: &Num) -> (Num, Num) {
    match n {
        Num::Complex(p) => (**p).clone(),
        n => (n.clone(), zero()),
    }
}

/// Put together, and plain again if there is no `i` left. What rounding leaves
/// behind goes: e^(i pi) is -1.
pub fn make(re: Num, im: Num) -> Num {
    let size = re.size().hypot(im.size());
    let clean = |n: Num| if !n.is_exact() && n.size() <= size * 4.0 * f64::EPSILON { zero() } else { n };
    let (re, im) = (clean(re), clean(im));
    if im.size() == 0.0 { re } else { Num::Complex(Box::new((re, im))) }
}

pub fn pair(n: &Num) -> Pair {
    let (a, b) = parts(n);
    (a.to_f64(), b.to_f64())
}

fn from(p: Pair) -> Result<Num, CalcError> { Ok(make(Num::Real(finite(p.0)?), Num::Real(finite(p.1)?))) }

fn mul(a: Pair, b: Pair) -> Pair { (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0) }

fn div(a: Pair, b: Pair) -> Pair {
    // Smith's way: no squares that could overflow.
    if b.0.abs() >= b.1.abs() {
        let r = b.1 / b.0;
        let d = b.0 + b.1 * r;
        ((a.0 + a.1 * r) / d, (a.1 - a.0 * r) / d)
    } else {
        let r = b.0 / b.1;
        let d = b.0 * r + b.1;
        ((a.0 * r + a.1) / d, (a.1 * r - a.0) / d)
    }
}

fn exp(a: Pair) -> Pair {
    let r = a.0.exp();
    (r * a.1.cos(), r * a.1.sin())
}

fn ln(a: Pair) -> Pair { (a.0.hypot(a.1).ln(), a.1.atan2(a.0)) }

fn sqrt(a: Pair) -> Pair {
    if a.0 == 0.0 && a.1 == 0.0 {
        return a;
    }
    let t = ((a.0.abs() + a.0.hypot(a.1)) / 2.0).sqrt();
    if a.0 >= 0.0 { (t, a.1 / (2.0 * t)) } else { (a.1.abs() / (2.0 * t), t.copysign(a.1)) }
}

fn sinh(a: Pair) -> Pair { (a.0.sinh() * a.1.cos(), a.0.cosh() * a.1.sin()) }
fn cosh(a: Pair) -> Pair { (a.0.cosh() * a.1.cos(), a.0.sinh() * a.1.sin()) }
fn times_i(a: Pair) -> Pair { (-a.1, a.0) }
fn over_i(a: Pair) -> Pair { (a.1, -a.0) }
fn add(a: Pair, b: Pair) -> Pair { (a.0 + b.0, a.1 + b.1) }
fn sub(a: Pair, b: Pair) -> Pair { (a.0 - b.0, a.1 - b.1) }
const ONE: Pair = (1.0, 0.0);

fn asinh(a: Pair) -> Pair { ln(add(a, sqrt(add(mul(a, a), ONE)))) }
fn acosh(a: Pair) -> Pair { ln(add(a, mul(sqrt(add(a, ONE)), sqrt(sub(a, ONE))))) }
fn atanh(a: Pair) -> Pair {
    let d = sub(ln(add(ONE, a)), ln(sub(ONE, a)));
    (d.0 / 2.0, d.1 / 2.0)
}

/// Two operands, at least one of them with an `i`.
pub fn op(op: Op, a: &Num, b: &Num) -> Result<Num, CalcError> {
    let ((p, q), (r, s)) = (parts(a), parts(b));
    match op {
        Op::Add | Op::Sub => Ok(make(Num::op(op, &p, &r)?, Num::op(op, &q, &s)?)),
        Op::Mul => {
            let m = |a: &Num, b: &Num| Num::op(Op::Mul, a, b);
            Ok(make(Num::op(Op::Sub, &m(&p, &r)?, &m(&q, &s)?)?, Num::op(Op::Add, &m(&p, &s)?, &m(&q, &r)?)?))
        }
        Op::Div => {
            if b.size() == 0.0 {
                return Err(CalcError::DivideByZero);
            }
            if !(a.is_exact_all() && b.is_exact_all()) {
                return from(div(pair(a), pair(b)));
            }
            let below = Num::op(Op::Add, &Num::op(Op::Mul, &r, &r)?, &Num::op(Op::Mul, &s, &s)?)?;
            let up = parts(&self::op(Op::Mul, a, &conj(b)?)?);
            Ok(make(Num::op(Op::Div, &up.0, &below)?, Num::op(Op::Div, &up.1, &below)?))
        }
        Op::Mod => Err(CalcError::Domain("Remainders need plain numbers")),
        Op::Pow => {
            if let Some(k) = b.exact().and_then(Rat::to_i64).filter(|k| k.abs() <= 256) {
                let mut out = Num::Exact(Rat::one());
                for i in (0..64 - k.unsigned_abs().leading_zeros()).rev() {
                    out = Num::op(Op::Mul, &out, &out)?;
                    if k.unsigned_abs() >> i & 1 == 1 {
                        out = Num::op(Op::Mul, &out, a)?;
                    }
                }
                return if k < 0 { Num::op(Op::Div, &Num::Exact(Rat::one()), &out) } else { Ok(out) };
            }
            if a.size() == 0.0 {
                return if r.to_f64() > 0.0 { Ok(zero()) } else { Err(CalcError::DivideByZero) };
            }
            from(exp(mul(pair(b), ln(pair(a)))))
        }
    }
}

pub fn conj(a: &Num) -> Result<Num, CalcError> {
    let (p, q) = parts(a);
    Ok(make(p, Num::op(Op::Sub, &zero(), &q)?))
}

/// Its angle, in the angle mode's units.
pub fn arg(a: &Num, angle: AngleMode) -> Result<Num, CalcError> {
    let (x, y) = pair(a);
    if x == 0.0 && y == 0.0 {
        return Err(CalcError::Domain("0 has no angle"));
    }
    // Eighths of a turn are exact in degrees.
    if angle == AngleMode::Degrees && (x == 0.0 || y == 0.0 || x.abs() == y.abs()) {
        return Ok(Num::Exact(Rat::from((y.atan2(x).to_degrees()).round() as i64)));
    }
    Ok(Num::Real(y.atan2(x) / per_unit(angle)))
}

/// Radians in one unit of angle.
fn per_unit(angle: AngleMode) -> f64 {
    match angle {
        AngleMode::Radians => 1.0,
        AngleMode::Degrees => core::f64::consts::PI / 180.0,
        AngleMode::Gradians => core::f64::consts::PI / 200.0,
    }
}

/// A function of a number with an `i`, or of a plain one that has no plain answer.
pub fn func(f: Func, a: &Num, angle: AngleMode) -> Result<Num, CalcError> {
    let z = pair(a);
    let k = per_unit(angle);
    let turned = (z.0 * k, z.1 * k);
    let back = |p: Pair| (p.0 / k, p.1 / k);
    let out = match f {
        Func::Abs => {
            let (p, q) = parts(a);
            let sum = Num::op(Op::Add, &Num::op(Op::Mul, &p, &p)?, &Num::op(Op::Mul, &q, &q)?)?;
            return Num::func(Func::Sqrt, &sum, angle);
        }
        Func::Negate => return Num::op(Op::Sub, &zero(), a),
        Func::Square => return Num::op(Op::Pow, a, &Num::Exact(Rat::from(2))),
        Func::Cube => return Num::op(Op::Pow, a, &Num::Exact(Rat::from(3))),
        Func::Reciprocal => return Num::op(Op::Div, &Num::Exact(Rat::one()), a),
        Func::Sqrt => {
            // sqrt(-8) is i times sqrt(8).
            if let (Num::Exact(r), true) = (a, z.0 < 0.0) {
                return Ok(make(zero(), Num::func(Func::Sqrt, &Num::Exact(r.neg()), angle)?));
            }
            let r = sqrt(z);
            // (1+i)^2 is 2i exactly, so sqrt(2i) is 1+i: try the near fractions.
            let near = |v: f64| Rat::from_f64((v * 64.0).round() / 64.0).map(Num::Exact);
            if let (true, Some(p), Some(q)) = (a.is_exact_all(), near(r.0), near(r.1)) {
                let guess = make(p, q);
                if Num::op(Op::Mul, &guess, &guess)? == *a {
                    return Ok(guess);
                }
            }
            r
        }
        Func::Cbrt => exp((ln(z).0 / 3.0, ln(z).1 / 3.0)),
        Func::Exp => exp(z),
        Func::Exp10 => exp((z.0 * core::f64::consts::LN_10, z.1 * core::f64::consts::LN_10)),
        Func::Ln | Func::Log | Func::Log2 if z == (0.0, 0.0) => return Err(CalcError::Domain("0 has no log")),
        Func::Ln => ln(z),
        Func::Log => (ln(z).0 / core::f64::consts::LN_10, ln(z).1 / core::f64::consts::LN_10),
        Func::Log2 => (ln(z).0 / core::f64::consts::LN_2, ln(z).1 / core::f64::consts::LN_2),
        Func::Sinh => sinh(z),
        Func::Cosh => cosh(z),
        Func::Tanh => div(sinh(z), cosh(z)),
        // sin(z) = sinh(iz)/i
        Func::Sin => over_i(sinh(times_i(turned))),
        Func::Cos => cosh(times_i(turned)),
        Func::Tan => div(over_i(sinh(times_i(turned))), cosh(times_i(turned))),
        Func::Asinh => asinh(z),
        Func::Acosh => acosh(z),
        Func::Atanh => atanh(z),
        Func::Asin => back(over_i(asinh(times_i(z)))),
        Func::Acos => back(over_i(acosh(z))),
        Func::Atan => back(over_i(atanh(times_i(z)))),
        Func::Floor | Func::Ceil | Func::Round | Func::Factorial => return Err(CalcError::Domain("That needs a plain number")),
        Func::Pi | Func::E => return Err(CalcError::Syntax),
    };
    from(out)
}

/// `3 + 2i`, `-i`, `1/2 - 4i`
pub fn text(n: &Num, show: impl Fn(&Num) -> String) -> String {
    let (re, im) = parts(n);
    let (sign, up) = if im.to_f64() < 0.0 { ("-", Num::op(Op::Sub, &zero(), &im).unwrap_or(im)) } else { ("+", im) };
    let mut tail = show(&up);
    if tail == "1" {
        tail.clear();
    }
    if tail.contains('/') {
        tail = format!("({tail})");
    }
    if re.size() == 0.0 { format!("{}{tail}i", if sign == "-" { "-" } else { "" }) } else { format!("{} {sign} {tail}i", show(&re)) }
}

/// Every root of a polynomial, constant first, by Durand and Kerner's method:
/// all the guesses move at once and push each other apart.
pub fn all_roots(p: &[Num]) -> Option<Vec<Pair>> {
    let n = p.len() - 1;
    let lead = pair(&p[n]);
    let c: Vec<Pair> = p.iter().map(|v| div(pair(v), lead)).collect();
    if c.iter().any(|v| !v.0.is_finite() || !v.1.is_finite()) {
        return None;
    }
    let at = |z: Pair, c: &[Pair]| c.iter().rev().fold((0.0, 0.0), |s, k| add(mul(s, z), *k));
    let reach = 1.0 + c[..n].iter().map(|v| v.0.hypot(v.1)).fold(0.0, f64::max).min(1e6);
    let reach = reach.min((0..n).map(|i| 2.0 * c[i].0.hypot(c[i].1).powf(1.0 / (n - i) as f64)).fold(1e-6, f64::max));
    let mut z: Vec<Pair> = (0..n).map(|i| {
        let t = 2.0 * core::f64::consts::PI * i as f64 / n as f64 + 0.4;
        (reach * 0.7 * t.cos(), reach * 0.7 * t.sin())
    }).collect();
    for _ in 0..400 {
        let mut moved = 0.0f64;
        for i in 0..n {
            let below = (0..n).filter(|j| *j != i).fold(ONE, |s, j| mul(s, sub(z[i], z[j])));
            if below == (0.0, 0.0) {
                z[i].0 += 1e-6 * reach;
                moved = 1.0;
                continue;
            }
            let step = div(at(z[i], &c), below);
            z[i] = sub(z[i], step);
            moved = moved.max(step.0.hypot(step.1) / z[i].0.hypot(z[i].1).max(1e-3 * reach));
        }
        if !moved.is_finite() {
            return None;
        }
        if moved < 1e-15 {
            break;
        }
    }
    // Roots of plain polynomials come in pairs or have no i at all.
    let plain = c.iter().all(|v| v.1 == 0.0);
    for v in &mut z {
        let size = v.0.hypot(v.1);
        if plain && v.1.abs() < 1e-9 * size.max(1e-3) {
            v.1 = 0.0;
        }
        let near = ((v.0 * 1e9).round() / 1e9, (v.1 * 1e9).round() / 1e9);
        let miss = |z: Pair| { let y = at(z, &c); y.0.hypot(y.1) };
        if miss(near) <= miss(*v) {
            *v = near;
        }
    }
    Some(z)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each function against what defines it, at places all round the plane.
    #[test]
    fn functions_undo_each_other() {
        let rad = AngleMode::Radians;
        let close = |a: Pair, b: Pair| (a.0 - b.0).hypot(a.1 - b.1) < 1e-11 * (1.0 + b.0.hypot(b.1));
        for i in 0..200 {
            let t = i as f64 * 0.7;
            let z = ((t * 0.13).cos() * 2.0, (t * 0.31).sin() * 2.5);
            if z.1 == 0.0 {
                continue;
            }
            let n = from(z).unwrap();
            for (there, back) in [(Func::Asin, Func::Sin), (Func::Acos, Func::Cos), (Func::Atan, Func::Tan), (Func::Asinh, Func::Sinh), (Func::Acosh, Func::Cosh), (Func::Atanh, Func::Tanh), (Func::Ln, Func::Exp), (Func::Sqrt, Func::Square), (Func::Cbrt, Func::Cube), (Func::Log, Func::Exp10)] {
                for angle in [rad, AngleMode::Degrees] {
                    let r = Num::func(back, &Num::func(there, &n, angle).unwrap(), angle).unwrap();
                    assert!(close(pair(&r), z), "{there:?} at {z:?}: {:?}", pair(&r));
                }
            }
            let one = Num::op(Op::Add, &Num::func(Func::Square, &Num::func(Func::Sin, &n, rad).unwrap(), rad).unwrap(), &Num::func(Func::Square, &Num::func(Func::Cos, &n, rad).unwrap(), rad).unwrap()).unwrap();
            assert!(close(pair(&one), ONE));
        }
    }

    /// Polynomials made from known roots give them back.
    #[test]
    fn roots_come_back() {
        let mut seed = 77u64;
        let mut roll = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 40) % 2001) as f64 / 200.0 - 5.0
        };
        for n in 1..=9 {
            for _ in 0..40 {
                let want: Vec<Pair> = (0..n).map(|_| (roll(), roll())).collect();
                if (0..n).any(|i| (0..i).any(|j| (want[i].0 - want[j].0).hypot(want[i].1 - want[j].1) < 0.5)) {
                    continue;
                }
                let mut p = alloc::vec![ONE];
                for r in &want {
                    let mut q = alloc::vec![(0.0, 0.0); p.len() + 1];
                    for (i, c) in p.iter().enumerate() {
                        q[i + 1] = add(q[i + 1], *c);
                        q[i] = sub(q[i], mul(*c, *r));
                    }
                    p = q;
                }
                let got = all_roots(&p.iter().map(|c| make(Num::Real(c.0), Num::Real(c.1))).collect::<Vec<_>>()).unwrap();
                for w in &want {
                    assert!(got.iter().any(|g| (g.0 - w.0).hypot(g.1 - w.1) < 1e-6), "{want:?}\n{got:?}");
                }
            }
        }
    }
}
