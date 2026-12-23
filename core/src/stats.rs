//! Lists of numbers: what they come to, how they are spread, the curve that
//! fits them, and the chances of things.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::f64::consts::PI;

use crate::big::Rat;
use crate::eval::Num;
use crate::functions::{finite, AngleMode, CalcError, Func, Op};
use crate::graph::step;
use crate::grid::Grid;

fn whole(n: usize) -> Num { Num::Exact(Rat::from(n as i64)) }
fn op(o: Op, a: &Num, b: &Num) -> Result<Num, CalcError> { Num::op(o, a, b) }

// ---- what a list comes to: exact when the list is ----

pub fn total(v: &[Num]) -> Result<Num, CalcError> { v.iter().try_fold(whole(0), |s, c| op(Op::Add, &s, c)) }

pub fn mean(v: &[Num]) -> Result<Num, CalcError> { op(Op::Div, &total(v)?, &whole(v.len())) }

/// How far from the mean, squared, on average. A sample divides by one less.
pub fn variance(v: &[Num], sample: bool) -> Result<Num, CalcError> {
    if v.len() < 1 + sample as usize {
        return Err(CalcError::Domain("That takes at least two numbers"));
    }
    op(Op::Div, &together(v, v)?, &whole(v.len() - sample as usize))
}

/// The sum of how far each pair is from its two means, multiplied.
fn together(a: &[Num], b: &[Num]) -> Result<Num, CalcError> {
    let (ma, mb) = (mean(a)?, mean(b)?);
    a.iter().zip(b).try_fold(whole(0), |s, (x, y)| op(Op::Add, &s, &op(Op::Mul, &op(Op::Sub, x, &ma)?, &op(Op::Sub, y, &mb)?)?))
}

pub fn spread(v: &[Num], sample: bool) -> Result<Num, CalcError> { Num::func(Func::Sqrt, &variance(v, sample)?, AngleMode::Radians) }

/// How much two lists move together, from -1 to 1.
pub fn correlation(a: &[Num], b: &[Num]) -> Result<Num, CalcError> {
    if a.len() != b.len() || a.len() < 2 {
        return Err(CalcError::Domain("They aren't the same length"));
    }
    let below = op(Op::Mul, &together(a, a)?, &together(b, b)?)?;
    if below.size() == 0.0 {
        return Err(CalcError::Domain("One of them never changes"));
    }
    op(Op::Div, &together(a, b)?, &Num::func(Func::Sqrt, &below, AngleMode::Radians)?)
}

pub fn sorted(v: &[Num]) -> Result<Vec<Num>, CalcError> {
    if v.iter().any(|n| matches!(n, Num::Complex(_) | Num::Grid(_))) {
        return Err(CalcError::Domain("Numbers with an i have no order"));
    }
    let mut v = v.to_vec();
    v.sort_by(|a, b| match (a, b) {
        (Num::Exact(a), Num::Exact(b)) => a.compare(b),
        (a, b) => a.to_f64().total_cmp(&b.to_f64()),
    });
    Ok(v)
}

fn middle(v: &[Num]) -> Result<Num, CalcError> {
    let n = v.len();
    if n % 2 == 1 { Ok(v[n / 2].clone()) } else { op(Op::Div, &op(Op::Add, &v[n / 2 - 1], &v[n / 2])?, &whole(2)) }
}

/// The middle, or of the lower or upper half: 1, 2 or 3. An odd one out in the
/// middle belongs to neither half.
pub fn quartile(v: &[Num], which: usize) -> Result<Num, CalcError> {
    let v = sorted(v)?;
    let half = v.len() / 2;
    match which {
        1 if half > 0 => middle(&v[..half]),
        3 if half > 0 => middle(&v[v.len() - half..]),
        1..=3 => middle(&v),
        _ => Err(CalcError::Domain("Quarters are 1, 2 or 3")),
    }
}

/// The ones there are most of.
pub fn most_common(v: &[Num]) -> Result<Vec<Num>, CalcError> {
    let v = sorted(v)?;
    let mut runs: Vec<(usize, Num)> = Vec::new();
    for n in v {
        match runs.last_mut() {
            Some(r) if r.1 == n => r.0 += 1,
            _ => runs.push((1, n)),
        }
    }
    let most = runs.iter().map(|r| r.0).max().unwrap_or(0);
    Ok(runs.into_iter().filter(|r| r.0 == most).map(|r| r.1).collect())
}

// ---- chances ----

/// The logarithm of gamma, for x above 0 (Lanczos).
fn ln_gamma(x: f64) -> f64 {
    #[allow(clippy::excessive_precision)] // published coefficients, kept verbatim
    const C: [f64; 9] = [0.999_999_999_999_809_93, 676.520_368_121_885_1, -1_259.139_216_722_402_8, 771.323_428_777_653_13, -176.615_029_162_140_59, 12.507_343_278_686_905, -0.138_571_095_265_720_12, 9.984_369_578_019_571_6e-6, 1.505_632_735_149_311_6e-7];
    if x < 0.5 {
        return (PI / (PI * x).sin()).ln() - ln_gamma(1.0 - x);
    }
    let x = x - 1.0;
    let a = C.iter().enumerate().skip(1).fold(C[0], |a, (i, c)| a + c / (x + i as f64));
    let t = x + 7.5;
    0.5 * (2.0 * PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}

/// How much of a gamma distribution lies below x, and how much above.
fn gamma_split(a: f64, x: f64) -> (f64, f64) {
    if x <= 0.0 {
        return (0.0, 1.0);
    }
    let front = (a * x.ln() - x - ln_gamma(a)).exp();
    if x < a + 1.0 {
        let (mut term, mut sum, mut k) = (1.0 / a, 1.0 / a, a);
        for _ in 0..2000 {
            k += 1.0;
            term *= x / k;
            sum += term;
            if term < sum * 1e-17 {
                break;
            }
        }
        let below = (front * sum).min(1.0);
        (below, 1.0 - below)
    } else {
        // Lentz's way of working out a continued fraction from the top.
        let mut b = x + 1.0 - a;
        let mut c = 1e300;
        let mut d = 1.0 / b;
        let mut h = d;
        for i in 1..2000 {
            let an = -(i as f64) * (i as f64 - a);
            b += 2.0;
            d = 1.0 / nonzero(an * d + b);
            c = nonzero(b + an / c);
            h *= d * c;
            if (d * c - 1.0).abs() < 1e-16 {
                break;
            }
        }
        let above = (front * h).min(1.0);
        (1.0 - above, above)
    }
}

fn nonzero(v: f64) -> f64 { if v.abs() < 1e-300 { 1e-300 } else { v } }

/// How much of a beta distribution lies below x. `y` is 1 - x, given apart so
/// that a tiny one isn't lost.
fn beta_below(a: f64, b: f64, x: f64, y: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if y <= 0.0 {
        return 1.0;
    }
    if x > (a + 1.0) / (a + b + 2.0) {
        return 1.0 - beta_below(b, a, y, x);
    }
    let front = (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * y.ln()).exp() / a;
    let mut c = 1.0;
    let mut d = 1.0 / nonzero(1.0 - (a + b) * x / (a + 1.0));
    let mut h = d;
    for m in 1..3000 {
        let m = m as f64;
        for an in [m * (b - m) * x / ((a + 2.0 * m - 1.0) * (a + 2.0 * m)), -(a + m) * (a + b + m) * x / ((a + 2.0 * m) * (a + 2.0 * m + 1.0))] {
            d = 1.0 / nonzero(1.0 + an * d);
            c = nonzero(1.0 + an / c);
            h *= d * c;
        }
        if (d * c - 1.0).abs() < 1e-16 {
            break;
        }
    }
    (front * h).min(1.0)
}

/// Below z on the bell curve.
fn normal(z: f64) -> f64 {
    let (_, tail) = gamma_split(0.5, z * z / 2.0);
    if z < 0.0 { tail / 2.0 } else { 1.0 - tail / 2.0 }
}

fn student(t: f64, df: f64) -> f64 {
    let tail = beta_below(df / 2.0, 0.5, df / (df + t * t), t * t / (df + t * t)) / 2.0;
    if t < 0.0 { tail } else { 1.0 - tail }
}

/// From a to b. On the right-hand side it is taken from above, where the
/// numbers are small and nothing is lost.
fn between(a: f64, b: f64, below: impl Fn(f64) -> f64) -> f64 {
    if a > b {
        return -between(b, a, below);
    }
    if a > 0.0 { below(-a) - below(-b) } else { below(b) - below(a) }
}

/// Where `below` reaches p.
fn inverse(p: f64, below: impl Fn(f64) -> f64, from: f64) -> Result<f64, CalcError> {
    if !(p > 0.0 && p < 1.0) {
        return Err(CalcError::Domain("A chance is between 0 and 1"));
    }
    let (mut a, mut b) = (from, 1.0);
    while below(b) < p {
        b *= 2.0;
        if b > 1e300 {
            return Err(CalcError::Overflow);
        }
    }
    if from < 0.0 {
        a = -1.0;
        while below(a) > p {
            a *= 2.0;
            if a < -1e300 {
                return Err(CalcError::Overflow);
            }
        }
    }
    for _ in 0..200 {
        let m = (a + b) / 2.0;
        if m == a || m == b {
            break;
        }
        if below(m) < p { a = m } else { b = m }
    }
    Ok((a + b) / 2.0)
}

/// Every chance by name. `None` if there is none called that, or it takes other numbers.
pub fn chance(name: &str, a: &[f64]) -> Option<Result<f64, CalcError>> {
    let wrong = || Some(Err(CalcError::Domain("Those numbers can't be: check their order")));
    let count = |v: f64| v >= 0.0 && v == v.trunc() && v < 1e9;
    let ln_choose = |n: f64, k: f64| ln_gamma(n + 1.0) - ln_gamma(k + 1.0) - ln_gamma(n - k + 1.0);
    if a.iter().any(|v| v.is_nan()) {
        return wrong();
    }
    // The mean and spread at the end may be left out.
    let bell = |rest: &[f64]| match rest {
        [] => Some((0.0, 1.0)),
        [m, s] if *s > 0.0 => Some((*m, *s)),
        _ => None,
    };
    Some(finite(match (name, a) {
        ("normpdf", [x, rest @ ..]) => match bell(rest) {
            Some((m, s)) => (-((x - m) / s).powi(2) / 2.0).exp() / (s * (2.0 * PI).sqrt()),
            None => return wrong(),
        },
        ("normcdf", [x]) => normal(*x),
        ("normcdf", [x, m, s]) if *s > 0.0 => normal((x - m) / s),
        ("normcdf", [a, b, rest @ ..]) => match bell(rest) {
            Some((m, s)) => between((a - m) / s, (b - m) / s, normal),
            None => return wrong(),
        },
        ("invnorm", [p, rest @ ..]) => match bell(rest) {
            // From the near side, so that both ends are as good.
            Some((m, s)) => match inverse(p.min(1.0 - p), normal, -1.0) {
                Ok(z) if *p == 0.5 => m + 0.0 * z,
                Ok(z) => m + s * if *p < 0.5 { z } else { -z },
                e => return Some(e),
            },
            None => return wrong(),
        },
        ("tpdf", [t, df]) if *df > 0.0 => (ln_gamma((df + 1.0) / 2.0) - ln_gamma(df / 2.0) - (df + 1.0) / 2.0 * (t * t / df).ln_1p()).exp() / (df * PI).sqrt(),
        ("tcdf", [t, df]) if *df > 0.0 => student(*t, *df),
        ("tcdf", [a, b, df]) if *df > 0.0 => between(*a, *b, |t| student(t, *df)),
        ("invt", [p, df]) if *df > 0.0 => match inverse(p.min(1.0 - p), |t| student(t, *df), -1.0) {
            Ok(_) if *p == 0.5 => 0.0,
            Ok(t) if *p < 0.5 => t,
            Ok(t) => -t,
            e => return Some(e),
        },
        ("chipdf", [x, df]) if *df > 0.0 => if *x <= 0.0 { 0.0 } else { ((df / 2.0 - 1.0) * x.ln() - x / 2.0 - df / 2.0 * 2f64.ln() - ln_gamma(df / 2.0)).exp() },
        ("chicdf", [x, df]) if *df > 0.0 => gamma_split(df / 2.0, x / 2.0).0,
        ("chicdf", [a, b, df]) if *df > 0.0 => {
            let ((p, q), (r, s)) = (gamma_split(df / 2.0, a / 2.0), gamma_split(df / 2.0, b / 2.0));
            // From whichever side the numbers are smaller, so nothing is lost.
            if p + r < 1.0 { r - p } else { q - s }
        }
        ("invchi", [p, df]) if *df > 0.0 => match inverse(*p, |x| gamma_split(df / 2.0, x / 2.0).0, 0.0) {
            Ok(x) => x,
            e => return Some(e),
        },
        ("fcdf", [x, m, n]) if *m > 0.0 && *n > 0.0 => if *x <= 0.0 { 0.0 } else { beta_below(m / 2.0, n / 2.0, m * x / (m * x + n), n / (m * x + n)) },
        ("fcdf", [a, b, m, n]) if *m > 0.0 && *n > 0.0 => {
            let below = |x: f64| if x <= 0.0 { 0.0 } else { beta_below(m / 2.0, n / 2.0, m * x / (m * x + n), n / (m * x + n)) };
            let above = |x: f64| if x <= 0.0 { 1.0 } else { beta_below(n / 2.0, m / 2.0, n / (m * x + n), m * x / (m * x + n)) };
            if below(*a) + below(*b) < 1.0 { below(*b) - below(*a) } else { above(*a) - above(*b) }
        }
        ("binompdf", [n, p, k]) if count(*n) && (0.0..=1.0).contains(p) => {
            if !count(*k) || k > n { 0.0 }
            else if *p == 0.0 || *p == 1.0 { (*k == n * p) as u8 as f64 }
            else { (ln_choose(*n, *k) + k * p.ln() + (n - k) * (-p).ln_1p()).exp() }
        }
        ("binomcdf", [n, p, k]) if count(*n) && (0.0..=1.0).contains(p) => {
            let k = k.floor();
            if k < 0.0 { 0.0 } else if k >= *n { 1.0 } else { beta_below(n - k, k + 1.0, 1.0 - p, *p) }
        }
        ("binomcdf", [n, p, a, b]) if count(*n) && (0.0..=1.0).contains(p) => {
            let below = |k: f64| if k < 0.0 { 0.0 } else if k >= *n { 1.0 } else { beta_below(n - k, k + 1.0, 1.0 - p, *p) };
            (below(b.floor()) - below(a.ceil() - 1.0)).max(0.0)
        }
        ("poissonpdf", [m, k]) if *m > 0.0 => if count(*k) { (k * m.ln() - m - ln_gamma(k + 1.0)).exp() } else { 0.0 },
        ("poissoncdf", [m, k]) if *m > 0.0 => if *k < 0.0 { 0.0 } else { gamma_split(k.floor() + 1.0, *m).1 },
        ("poissoncdf", [m, a, b]) if *m > 0.0 => {
            let below = |k: f64| if k < 0.0 { 0.0 } else { gamma_split(k + 1.0, *m).1 };
            (below(b.floor()) - below(a.ceil() - 1.0)).max(0.0)
        }
        (n, _) if CHANCES.contains(&n) => return wrong(),
        _ => return None,
    }))
}

pub const CHANCES: &[&str] = &["normpdf", "normcdf", "invnorm", "tpdf", "tcdf", "invt", "chipdf", "chicdf", "invchi", "fcdf", "binompdf", "binomcdf", "poissonpdf", "poissoncdf"];

/// The chance of k in n goes as a fraction, when p is one and it isn't too long.
pub fn binomial(n: &Rat, p: &Rat, k: &Rat) -> Option<Rat> {
    let (count, hits) = (n.to_i64()?, k.to_i64()?);
    if !(0..=100).contains(&count) || !(0..=count).contains(&hits) || p.is_negative() || p.bottom().bits() > 10 {
        return None;
    }
    let miss = Rat::one().sub(p)?;
    if miss.is_negative() {
        return None;
    }
    let ways = (0..hits).try_fold(Rat::one(), |w, i| w.mul(&Rat::from(count - i))?.div(&Rat::from(i + 1)))?;
    let power = |r: &Rat, k: i64| (0..k).try_fold(Rat::one(), |a, _| a.mul(r));
    ways.mul(&power(p, hits)?)?.mul(&power(&miss, count - hits)?)
}

// ---- tests: could this be luck? ----

pub type Steps = Vec<(String, String)>;

fn say(steps: &mut Steps, what: &str, n: f64) { steps.push((what.into(), Num::Real(n).short())) }

fn floats(v: &[Num]) -> Vec<f64> { v.iter().map(Num::to_f64).collect() }

fn verdict(steps: &mut Steps, p: f64, dull: &str) {
    let one_in = if p > 0.0 { format!("about 1 time in {}", Num::Real((1.0 / p).min(1e15).round()).short()) } else { "never, near enough".into() };
    steps.push(("In words".into(), format!("If {dull}, luck alone would do this or more {one_in}.")));
}

/// Is the mean of this list really `m`? Gives the chance of being this far off by luck.
pub fn t_one(v: &[Num], m: f64, steps: &mut Steps) -> Result<f64, CalcError> {
    let (at, s, n) = (mean(v)?.to_f64(), spread(v, true)?.to_f64(), v.len() as f64);
    if s == 0.0 {
        return Err(CalcError::Domain("They are all the same"));
    }
    let t = (at - m) / (s / n.sqrt());
    say(steps, "Mean", at);
    say(steps, "Spread of the sample", s);
    say(steps, "Spread of the mean: that over sqrt(n)", s / n.sqrt());
    say(steps, "t: how many of those it is off by", t);
    say(steps, "Degrees of freedom: n - 1", n - 1.0);
    let p = 2.0 * student(-t.abs(), n - 1.0);
    say(steps, "p: the chance of that by luck", p);
    verdict(steps, p, "the real mean were that");
    Ok(p)
}

/// Do two lists have the same mean? Welch's test: they may be spread differently.
pub fn t_two(a: &[Num], b: &[Num], steps: &mut Steps) -> Result<f64, CalcError> {
    let part = |v: &[Num]| Ok::<_, CalcError>((mean(v)?.to_f64(), variance(v, true)?.to_f64() / v.len() as f64, v.len() as f64));
    let ((ma, va, na), (mb, vb, nb)) = (part(a)?, part(b)?);
    if va + vb == 0.0 {
        return Err(CalcError::Domain("They are all the same"));
    }
    let t = (ma - mb) / (va + vb).sqrt();
    let df = (va + vb).powi(2) / (va * va / (na - 1.0) + vb * vb / (nb - 1.0));
    say(steps, "Mean of the first", ma);
    say(steps, "Mean of the second", mb);
    say(steps, "Spread of the difference", (va + vb).sqrt());
    say(steps, "t: how many of those apart they are", t);
    say(steps, "Degrees of freedom (Welch)", df);
    let p = 2.0 * student(-t.abs(), df);
    say(steps, "p: the chance of that by luck", p);
    verdict(steps, p, "both really had the same mean");
    Ok(p)
}

/// Do rows and columns have anything to do with each other?
pub fn chi_test(g: &Grid, steps: &mut Steps) -> Result<f64, CalcError> {
    let v = floats(&g.cells);
    if g.rows < 2 || g.cols < 2 || v.iter().any(|x| !x.is_finite() || *x < 0.0) {
        return Err(CalcError::Domain("That takes a table of counts"));
    }
    let row: Vec<f64> = v.chunks(g.cols).map(|r| r.iter().sum()).collect();
    let col: Vec<f64> = (0..g.cols).map(|c| v.iter().skip(c).step_by(g.cols).sum()).collect();
    let all: f64 = row.iter().sum();
    let expect: Vec<f64> = row.iter().flat_map(|r| col.iter().map(move |c| r * c / all)).collect();
    if expect.iter().any(|e| *e <= 0.0 || !e.is_finite()) {
        return Err(CalcError::Domain("A whole row or column is empty"));
    }
    let table = Grid { rows: g.rows, cols: g.cols, cells: expect.iter().map(|e| Num::Real((e * 1e4).round() / 1e4)).collect() };
    steps.push(("What to expect if they had nothing to do with each other".into(), table.lines()));
    let x: f64 = v.iter().zip(&expect).map(|(o, e)| (o - e).powi(2) / e).sum();
    let df = ((g.rows - 1) * (g.cols - 1)) as f64;
    say(steps, "Chi squared: how far off that is", x);
    say(steps, "Degrees of freedom", df);
    let p = gamma_split(df / 2.0, x / 2.0).1;
    say(steps, "p: the chance of that by luck", p);
    verdict(steps, p, "they had nothing to do with each other");
    Ok(p)
}

/// Where the real mean probably is, going by a sample.
pub fn interval(v: &[Num], sure: f64, steps: &mut Steps) -> Result<(f64, f64), CalcError> {
    if !(sure > 0.0 && sure < 1.0) {
        return Err(CalcError::Domain("How sure is between 0 and 1, as in 95%"));
    }
    let (at, s, n) = (mean(v)?.to_f64(), spread(v, true)?.to_f64(), v.len() as f64);
    let k = -inverse((1.0 - sure) / 2.0, |t| student(t, n - 1.0), -1.0)?;
    let off = k * s / n.sqrt();
    say(steps, "Mean", at);
    say(steps, "Spread of the mean", s / n.sqrt());
    say(steps, "How many of those to go each way", k);
    say(steps, "So this much either side", off);
    Ok((at - off, at + off))
}

// ---- a curve through the points ----

#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    pub name: &'static str,
    /// To read, with a few digits of each number.
    pub text: String,
    /// To type, with all of them.
    pub typed: String,
    how: How,
    k: Vec<f64>,
    /// How much of the ups and downs it explains, on the points themselves.
    pub r2: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    Power(usize),
    Exp,
    Pow,
    Log,
}

impl Fit {
    pub fn at(&self, x: f64) -> f64 {
        match self.how {
            How::Power(_) => self.k.iter().rev().fold(0.0, |s, k| s * x + k),
            How::Exp => self.k[0] * (self.k[1] * x).exp(),
            How::Pow => self.k[0] * x.powf(self.k[1]),
            How::Log => self.k[0] + self.k[1] * x.ln(),
        }
    }
}

/// Least squares, exactly: the sums are fractions, so nothing is lost however
/// awkward the points are.
fn polynomial(xs: &[Num], ys: &[Num], degree: usize) -> Option<Vec<Num>> {
    let exact = |n: &Num| n.exact().cloned().or_else(|| Rat::from_f64(n.to_f64()));
    let mut up = alloc::vec![Rat::zero(); 2 * degree + 1];
    let mut right = alloc::vec![Rat::zero(); degree + 1];
    for (x, y) in xs.iter().zip(ys) {
        let (x, y) = (exact(x)?, exact(y)?);
        let mut p = Rat::one();
        for i in 0..=2 * degree {
            up[i] = up[i].add(&p)?;
            if i <= degree {
                right[i] = right[i].add(&p.mul(&y)?)?;
            }
            p = p.mul(&x)?;
        }
    }
    let n = degree + 1;
    let cells = (0..n).flat_map(|r| (0..n).map(|c| up[r + c].clone()).chain(core::iter::once(right[r].clone())).collect::<Vec<_>>()).map(Num::Exact).collect();
    let (done, pivots) = Grid::new(n, n + 1, cells).ok()?.rref(&mut Vec::new()).ok()?;
    (pivots.len() == n && !pivots.contains(&n)).then(|| (0..n).map(|r| done.at(r, n).clone()).collect())
}

pub const FITS: [&str; 6] = ["Line", "Quadratic", "Cubic", "Exponential", "Power", "Logarithm"];

pub fn fit(xs: &[Num], ys: &[Num], which: usize) -> Result<Fit, CalcError> {
    let none = CalcError::Domain("These points don't allow that one");
    let logs = |v: &[Num]| v.iter().map(|n| Some(n.to_f64().ln()).filter(|v| v.is_finite()).map(Num::Real)).collect::<Option<Vec<_>>>().ok_or(none.clone());
    let how = [How::Power(1), How::Power(2), How::Power(3), How::Exp, How::Pow, How::Log][which];
    let k = match how {
        How::Power(d) => polynomial(xs, ys, d),
        How::Exp => polynomial(xs, &logs(ys)?, 1),
        How::Pow => polynomial(&logs(xs)?, &logs(ys)?, 1),
        How::Log => polynomial(&logs(xs)?, ys, 1),
    };
    let found = k.ok_or(none.clone())?;
    let mut k = floats(&found);
    // Short fractions are kept as they are.
    let neat = matches!(how, How::Power(_)) && xs.iter().chain(ys).all(Num::is_exact) && found.iter().all(|n| n.typed().len() < 24);
    if matches!(how, How::Exp | How::Pow) {
        k[0] = k[0].exp();
    }
    if k.iter().any(|v| !v.is_finite()) {
        return Err(none);
    }
    let write = |show: &dyn Fn(usize, f64) -> String| match how {
        How::Power(_) => {
            let mut s = String::new();
            for (i, v) in k.iter().enumerate().rev().filter(|(_, v)| **v != 0.0) {
                let sign = match (*v < 0.0, s.is_empty()) {
                    (true, true) => "-",
                    (true, false) => " - ",
                    (false, true) => "",
                    (false, false) => " + ",
                };
                let n = show(i, v.abs());
                let x = match i { 0 => String::new(), 1 => "x".into(), _ => format!("x^{i}") };
                s += &if n == "1" && i > 0 { format!("{sign}{x}") } else { format!("{sign}{n}{x}") };
            }
            if s.is_empty() { "0".into() } else { s }
        }
        How::Exp => format!("{}*e^({}x)", show(0, k[0]), show(1, k[1])),
        How::Pow => format!("{}*x^({})", show(0, k[0]), show(1, k[1])),
        How::Log => format!("{} + {}*ln(x)", show(0, k[0]), show(1, k[1])),
    };
    let full = |i: usize, v: f64| match found[i].exact().filter(|_| neat) {
        Some(r) if r.is_whole() => r.abs().text(),
        Some(r) => format!("({})", r.abs().text()),
        None => Num::Real(v).typed(),
    };
    let (text, typed) = (write(&|_, v| brief(v)), write(&full));
    let mut f = Fit { name: FITS[which], text, typed, how, k, r2: 0.0 };
    let (x, y) = (floats(xs), floats(ys));
    let m = y.iter().sum::<f64>() / y.len() as f64;
    let whole: f64 = y.iter().map(|v| (v - m).powi(2)).sum();
    let left: f64 = x.iter().zip(&y).map(|(x, y)| (y - f.at(*x)).powi(2)).sum();
    f.r2 = if whole == 0.0 { 1.0 } else { 1.0 - left / whole };
    Ok(f)
}

/// Five digits: enough to read.
pub fn brief(v: f64) -> String { crate::format::format_decimal(format!("{v:.4e}").parse().unwrap_or(v)) }

// ---- the picture ----

pub const LIST: [&str; 3] = ["Bars", "Box", "In order"];

/// A list, or pairs, ready to be drawn.
#[derive(Clone, Debug)]
pub struct Data {
    pub xs: Vec<f64>,
    /// Empty when it is one list.
    pub ys: Vec<f64>,
    exact: (Vec<Num>, Vec<Num>),
    /// Which picture; for pairs, 0 is the points alone and the rest are the fits.
    pub kind: usize,
    pub fit: Option<Fit>,
    /// The bar or point that is marked.
    pub at: usize,
    pub bins: usize,
    /// A bell curve over the bars, or how far off each point is.
    pub extra: bool,
    pub said: String,
}

impl Data {
    /// `None` if it is a grid that isn't data.
    pub fn new(g: &Grid) -> Option<Data> {
        if g.cells.len() < 2 || g.cells.iter().any(|c| !c.to_f64().is_finite()) {
            return None;
        }
        let (a, b) = if g.is_list() {
            (g.cells.clone(), Vec::new())
        } else if g.rows == 2 && g.cols > 2 {
            (g.cells[..g.cols].to_vec(), g.cells[g.cols..].to_vec())
        } else if g.cols == 2 {
            let side = |k: usize| g.cells.iter().skip(k).step_by(2).cloned().collect();
            (side(0), side(1))
        } else {
            return None;
        };
        // Points in order from the left, so that walking goes that way.
        let (a, b) = if b.is_empty() { (a, b) } else {
            let mut both: Vec<(Num, Num)> = a.into_iter().zip(b).collect();
            both.sort_by(|p, q| p.0.to_f64().total_cmp(&q.0.to_f64()));
            both.into_iter().unzip()
        };
        // As many bars as its size deserves (Sturges).
        let bins = ((a.len() as f64).log2().ceil() as usize + 1).clamp(3, 20);
        Some(Data { xs: floats(&a), ys: floats(&b), exact: (a, b), kind: 0, fit: None, at: 0, bins, extra: false, said: String::new() })
    }

    pub fn is_pairs(&self) -> bool { !self.ys.is_empty() }

    pub fn title(&self) -> &'static str {
        match (self.is_pairs(), self.kind) {
            (false, k) => LIST[k],
            (true, 0) => "Points",
            (true, k) => FITS[k - 1],
        }
    }

    /// The next picture, going past the fits these points don't allow.
    pub fn turn(&mut self, by: i32) {
        let n = if self.is_pairs() { FITS.len() + 1 } else { LIST.len() } as i32;
        self.said.clear();
        loop {
            self.kind = (self.kind as i32 + by).rem_euclid(n) as usize;
            self.fit = None;
            if !self.is_pairs() || self.kind == 0 {
                break;
            }
            if let Ok(f) = fit(&self.exact.0, &self.exact.1, self.kind - 1) {
                self.fit = Some(f);
                break;
            }
        }
        self.at = self.at.min(self.places() - 1);
    }

    /// The one that explains most, counting it against a curve that it bends more.
    pub fn best(&mut self) {
        let n = self.xs.len() as f64;
        let mut top: Option<(f64, usize, Fit)> = None;
        for k in (0..FITS.len()).filter(|_| self.is_pairs()) {
            let free = if k < 3 { k as f64 + 1.0 } else { 1.0 };
            let Ok(f) = fit(&self.exact.0, &self.exact.1, k) else { continue };
            if n - free - 1.0 <= 0.0 {
                continue;
            }
            let score = 1.0 - (1.0 - f.r2) * (n - 1.0) / (n - free - 1.0);
            // By more than a hair: a simpler one wins a tie.
            if top.as_ref().is_none_or(|t| score > t.0 + 1e-9) {
                top = Some((score, k + 1, f));
            }
        }
        match top {
            Some((_, k, f)) => {
                self.said = format!("{} fits best", f.name);
                (self.kind, self.fit) = (k, Some(f));
            }
            None => self.said = "Not enough points to say".into(),
        }
    }

    /// Where the bars start, how wide they are, and how many are in each.
    pub fn bars(&self) -> (f64, f64, Vec<usize>) {
        let (low, high) = range(&self.xs);
        let span = if high > low { high - low } else { 1.0 };
        // Round numbers at the edges.
        let wide = step(span * 8.0 / self.bins as f64);
        let left = (low / wide).floor() * wide;
        let place = |v: f64| ((v - left) / wide + 1e-9).floor() as usize;
        let mut n = alloc::vec![0; place(high) + 1];
        self.xs.iter().for_each(|v| n[place(*v)] += 1);
        (left, wide, n)
    }

    /// Least, quarter, middle, three quarters, most.
    pub fn five(&self) -> [f64; 5] {
        let q = |k| quartile(&self.exact.0, k).map_or(f64::NAN, |n| n.to_f64());
        let (low, high) = range(&self.xs);
        [low, q(1), q(2), q(3), high]
    }

    /// How many places the marker has to go.
    pub fn places(&self) -> usize {
        match (self.is_pairs(), self.kind) {
            (false, 0) => self.bars().2.len(),
            (false, 1) => 5,
            _ => self.xs.len(),
        }
    }

    pub fn go(&mut self, by: i32) {
        self.said.clear();
        self.at = (self.at as i32 + by).rem_euclid(self.places() as i32) as usize;
    }

    pub fn more_bars(&mut self, by: i32) {
        self.bins = (self.bins as i32 + by).clamp(2, 40) as usize;
        self.at = self.at.min(self.places() - 1);
    }

    /// The mean and spread, for the bell curve.
    pub fn bell(&self) -> (f64, f64) {
        let go = |n: Result<Num, CalcError>| n.map_or(f64::NAN, |n| n.to_f64());
        (go(mean(&self.exact.0)), go(spread(&self.exact.0, true)))
    }

    /// What the marker is on.
    pub fn place(&self) -> String {
        let i = self.at;
        match (self.is_pairs(), self.kind) {
            (false, 0) => {
                let (left, wide, n) = self.bars();
                format!("{} to {}: {}", brief(left + wide * i as f64), brief(left + wide * (i + 1) as f64), n[i])
            }
            (false, 1) => format!("{} {}", ["Least", "A quarter are under", "Middle", "A quarter are over", "Most"][i], brief(self.five()[i])),
            (false, _) => format!("Number {}: {}", i + 1, brief(self.xs[i])),
            _ => match &self.fit {
                Some(f) => format!("x {}  y {}  curve {}", brief(self.xs[i]), brief(self.ys[i]), brief(f.at(self.xs[i]))),
                None => format!("x {}   y {}", brief(self.xs[i]), brief(self.ys[i])),
            },
        }
    }

    /// Everything worth knowing about it.
    pub fn about(&self) -> Steps {
        let mut out = Steps::new();
        let show = |n: Result<Num, CalcError>| n.map_or_else(|e| e.message(), |n| n.fraction().filter(|f| f.len() < 16).map_or(n.short(), |f| format!("{f}   {}", brief(n.to_f64()))));
        let one = |v: &[Num], who: &str, out: &mut Steps| {
            let mut add = |what: &str, n| out.push((format!("{what}{who}"), show(n)));
            add("Mean", mean(v));
            add("Middle", quartile(v, 2));
            add("Spread of a sample", spread(v, true));
            add("Spread of everyone", spread(v, false));
            add("Total", total(v));
            let v = sorted(v).unwrap_or_default();
            out.push((format!("Least and most{who}"), format!("{}   {}", v[0].short(), v[v.len() - 1].short())));
        };
        out.push(("How many".into(), format!("{}", self.xs.len())));
        if self.is_pairs() {
            out.push(("How much they move together, -1 to 1".into(), show(correlation(&self.exact.0, &self.exact.1))));
            for k in 0..FITS.len() {
                if let Ok(f) = fit(&self.exact.0, &self.exact.1, k) {
                    out.push((format!("{}   r2 {}", f.name, brief(f.r2)), format!("y = {}", f.text)));
                }
            }
            one(&self.exact.0, " of x", &mut out);
            one(&self.exact.1, " of y", &mut out);
        } else {
            one(&self.exact.0, "", &mut out);
            let f = self.five();
            out.push(("Quarters".into(), format!("{}   {}   {}", brief(f[1]), brief(f[2]), brief(f[3]))));
            if let Ok(m) = most_common(&self.exact.0) {
                if m.len() < self.xs.len() && m.len() <= 4 {
                    out.push(("Most common".into(), m.iter().map(Num::short).collect::<Vec<_>>().join("   ")));
                }
            }
        }
        out
    }
}

pub fn range(v: &[f64]) -> (f64, f64) { v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v))) }

/// The next number from the dice, at least 0 and under 1.
pub fn roll(dice: &core::cell::Cell<u64>) -> f64 {
    // SplitMix64: any start will do, and the state is one number.
    let s = dice.get().wrapping_add(0x9E37_79B9_7F4A_7C15);
    dice.set(s);
    let z = (s ^ s >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let z = (z ^ z >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ z >> 31) >> 11) as f64 / (1u64 << 53) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(name: &str, a: &[f64]) -> f64 { chance(name, a).unwrap().unwrap() }

    fn close(a: f64, b: f64, by: f64) { assert!((a - b).abs() <= by * b.abs().max(1e-300), "{a} not {b}") }

    /// Against the area under each curve, worked out by adding thin slices.
    #[test]
    fn chances_are_areas() {
        let area = |f: &dyn Fn(f64) -> f64, a: f64, b: f64| {
            let n = 20000;
            let h = (b - a) / n as f64;
            (0..=n).map(|i| f(a + h * i as f64) * if i == 0 || i == n { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 }).sum::<f64>() * h / 3.0
        };
        for (a, b) in [(-1.0, 1.0), (0.3, 2.5), (-4.0, -2.0), (3.0, 6.0)] {
            close(c("normcdf", &[a, b]), area(&|x| c("normpdf", &[x]), a, b), 1e-10);
            for df in [1.0, 2.0, 5.0, 7.5, 40.0, 300.0] {
                close(c("tcdf", &[a, b, df]), area(&|x| c("tpdf", &[x, df]), a, b), 1e-9);
                close(c("chicdf", &[a.abs(), a.abs() + 9.0, df + 2.0]), area(&|x| c("chipdf", &[x, df + 2.0]), a.abs(), a.abs() + 9.0), 1e-9);
            }
        }
        // F with 1 above is t squared.
        close(c("fcdf", &[4.0, 1.0, 9.0]), c("tcdf", &[-2.0, 2.0, 9.0]), 1e-13);
        // Known by heart, from the textbooks' tables.
        close(c("normcdf", &[1.96]), 0.975_002_104_851_779_5, 1e-14);
        close(c("invnorm", &[0.975]), 1.959_963_984_540_054, 1e-13);
        close(c("normcdf", &[-10.0]), 7.619_853_024_160_527e-24, 1e-11);
        close(c("tcdf", &[1.0, 1.0]), 0.75, 1e-14);
        // With 10 degrees of freedom there is a formula.
        let t = c("invt", &[0.975, 10.0]);
        let (sin, c2) = ((t / 10f64.sqrt()).atan().sin(), (t / 10f64.sqrt()).atan().cos().powi(2));
        close(sin * (1.0 + c2 / 2.0 + 3.0 * c2 * c2 / 8.0 + 15.0 * c2.powi(3) / 48.0 + 105.0 * c2.powi(4) / 384.0), 0.95, 1e-14);
        close(c("invchi", &[0.95, 1.0]), 1.959_963_984_540_054f64.powi(2), 1e-12);
    }

    #[test]
    fn counted_chances_add_up() {
        for (n, p) in [(10.0, 0.3), (50.0, 0.02), (200.0, 0.9), (1.0, 0.5)] {
            let mut sum = 0.0;
            for k in 0..=n as u32 {
                sum += c("binompdf", &[n, p, k as f64]);
                close(c("binomcdf", &[n, p, k as f64]), sum, 1e-11);
            }
            close(sum, 1.0, 1e-12);
            close(c("binomcdf", &[n, p, 0.0, n]), 1.0, 0.0);
        }
        let mut sum = 0.0;
        for k in 0..60 {
            sum += c("poissonpdf", &[12.5, k as f64]);
            close(c("poissoncdf", &[12.5, k as f64]), sum, 1e-11);
        }
        for p in [1e-9, 0.01, 0.4, 0.5, 0.6, 0.999] {
            for df in [1.0, 3.0, 30.0] {
                close(c("tcdf", &[c("invt", &[p, df]), df]), p, 1e-6);
                close(c("chicdf", &[c("invchi", &[p, df]), df]), p, 1e-9);
            }
            close(c("normcdf", &[c("invnorm", &[p, 5.0, 2.0]), 5.0, 2.0]), p, 1e-9);
        }
    }

    /// Points made from a curve give the curve back, exactly or nearly.
    #[test]
    fn fits_find_the_curve() {
        let xs: Vec<Num> = (1..=9).map(|i| Num::Exact(Rat::ratio(i * 3, 2))).collect();
        let make = |f: &dyn Fn(f64) -> f64| xs.iter().map(|x| Num::Real(f(x.to_f64()))).collect::<Vec<_>>();
        for (k, f) in [(0, &(|x| 3.0 * x - 2.0) as &dyn Fn(f64) -> f64), (1, &|x| x * x / 4.0 - x), (2, &|x| x * x * x - 9.0 * x * x + 2.0), (3, &|x| 5.0 * (-0.3 * x).exp()), (4, &|x| 0.5 * x.powf(1.7)), (5, &|x| 4.0 - 2.0 * x.ln())] {
            let ys = make(f);
            let got = fit(&xs, &ys, k).unwrap();
            assert!((got.r2 - 1.0).abs() < 1e-12, "{got:?}");
            close(got.at(20.0), f(20.0), 1e-9);
            let mut d = Data::new(&Grid::new(2, 9, xs.iter().chain(&ys).cloned().collect()).unwrap()).unwrap();
            d.best();
            assert_eq!(d.title(), FITS[k]);
        }
    }

    #[test]
    fn dice_are_fair() {
        let dice = core::cell::Cell::new(1);
        let mut n = [0; 6];
        for _ in 0..60_000 {
            n[(roll(&dice) * 6.0) as usize] += 1;
        }
        let x: f64 = n.iter().map(|k| (*k as f64 - 1e4).powi(2) / 1e4).sum();
        assert!(c("chicdf", &[x, 5.0]) < 0.999, "{n:?}");
    }
}
