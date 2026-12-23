//! Loans and savings: five numbers, any one of which follows from the others.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::eval::{Names, Num};
use crate::expr::Line;
use crate::functions::CalcError;

/// Payments a year.
const YEARLY: f64 = 12.0;

#[derive(Clone, Debug)]
pub struct Money {
    /// Saving, or else borrowing.
    pub saving: bool,
    /// Now, the rate in % a year, years, each month, at the end.
    pub text: [String; 5],
    pub at: usize,
    /// The one that was worked out from the others.
    pub found: usize,
    pub said: String,
    pub table: bool,
    /// First year of the table on the screen.
    pub top: usize,
    fresh: bool,
}

/// What a year did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Year {
    pub paid: f64,
    pub interest: f64,
    pub left: f64,
}

pub fn cents(v: f64) -> String {
    let whole = format!("{:.2}", v.abs());
    let (a, b) = whole.split_once('.').unwrap_or((&whole, "00"));
    let mut out = String::new();
    for (i, c) in a.chars().enumerate() {
        if i > 0 && (a.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("{}{out}.{b}", if v < -0.004 { "-" } else { "" })
}

/// A number short enough for its box, and exact enough to work on with.
fn boxed(v: f64, places: usize) -> String {
    let s = format!("{v:.places$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').into() } else { s }
}

/// What 1 grows to in n months, and what 1 a month comes to by then.
fn growth(rate: f64, n: f64) -> (f64, f64) {
    let i = rate / 100.0 / YEARLY;
    if i.abs() < 1e-12 {
        return (1.0, n);
    }
    let g = (n * i.ln_1p()).exp();
    (g, (n * i.ln_1p()).exp_m1() / i)
}

/// Where `f` goes through nothing between a and b.
fn halve(f: impl Fn(f64) -> f64, mut a: f64, mut b: f64) -> Option<f64> {
    let (fa, fb) = (f(a), f(b));
    if !fa.is_finite() || !fb.is_finite() || fa * fb > 0.0 {
        return None;
    }
    let down = fa > fb;
    for _ in 0..100 {
        let m = (a + b) / 2.0;
        if (f(m) > 0.0) == down { a = m } else { b = m }
    }
    Some((a + b) / 2.0)
}

impl Default for Money {
    fn default() -> Self { Money::new(false) }
}

impl Money {
    pub fn new(saving: bool) -> Money {
        let text = if saving { ["1000", "5", "10", "200", ""] } else { ["200000", "6", "30", "", "0"] }.map(String::from);
        let mut m = Money { saving, text, at: 0, found: 0, said: String::new(), table: false, top: 0, fresh: true };
        m.solve(if saving { 4 } else { 3 }, &Names::default());
        m
    }

    pub fn labels(&self) -> [&'static str; 5] { if self.saving { ["Start with", "Rate, % a year", "Years", "Add each month", "End with"] } else { ["Borrow", "Rate, % a year", "Years", "Pay each month", "Left at the end"] } }

    pub fn go(&mut self, by: i32) {
        self.at = (self.at as i32 + by).rem_euclid(5) as usize;
        self.fresh = true;
    }

    pub fn key(&mut self, c: char) {
        // The first key writes over what was there.
        if core::mem::take(&mut self.fresh) {
            self.text[self.at].clear();
        }
        if self.text[self.at].len() < 18 {
            self.text[self.at].push(c);
        }
        self.said.clear();
    }

    pub fn backspace(&mut self) {
        self.fresh = false;
        self.text[self.at].pop();
        self.said.clear();
    }

    fn values(&self, names: &Names, but: usize) -> Result<[f64; 5], CalcError> {
        let mut v = [0.0; 5];
        for (i, t) in self.text.iter().enumerate().filter(|(i, _)| *i != but) {
            let missing = || CalcError::Say(format!("{} needs a number", self.labels()[i]));
            let Ok(Line::Sum(n)) = names.parse(t.trim_end_matches('%')) else { return Err(missing()) };
            let n = names.value(&n).map_err(|_| missing())?;
            v[i] = n.num.to_f64();
            if !n.is_plain() || !v[i].is_finite() {
                return Err(missing());
            }
        }
        Ok(v)
    }

    /// Work out one of them from the other four.
    pub fn solve(&mut self, which: usize, names: &Names) {
        self.fresh = true;
        match self.values(names, which).and_then(|v| self.find(which, v)) {
            Ok(v) => {
                self.text[which] = boxed(v, if matches!(which, 1 | 2) { 6 } else { 2 });
                self.found = which;
                self.said.clear();
            }
            Err(e) => self.said = e.message(),
        }
    }

    /// Money at the end, less what it should be. Payments bring a loan down and savings up.
    fn miss(&self, v: &[f64; 5]) -> f64 {
        let (g, s) = growth(v[1], v[2] * YEARLY);
        v[0] * g + if self.saving { v[3] * s } else { -v[3] * s } - v[4]
    }

    fn find(&self, which: usize, mut v: [f64; 5]) -> Result<f64, CalcError> {
        if which != 2 && (v[2] <= 0.0 || v[2] > 200.0) {
            return Err(CalcError::Domain("Years go from 0 to 200"));
        }
        if which != 1 && !(-50.0..=1000.0).contains(&v[1]) {
            return Err(CalcError::Domain("The rate is in %, as in 6"));
        }
        let (g, s) = growth(v[1], v[2] * YEARLY);
        let sign = if self.saving { 1.0 } else { -1.0 };
        let out = match which {
            0 => (v[4] - sign * v[3] * s) / g,
            3 => (v[4] - v[0] * g) / (sign * s),
            4 => v[0] * g + sign * v[3] * s,
            i => {
                let f = |x: f64| {
                    let mut w = v;
                    w[i] = x;
                    self.miss(&w)
                };
                let (from, to) = if i == 1 { (-49.0, 400.0) } else { (0.0, 200.0) };
                // The first place it holds, looking along in steps.
                let steps = 400;
                let at = |k: usize| from + (to - from) * k as f64 / steps as f64;
                let hit = (0..steps).find_map(|k| halve(f, at(k), at(k + 1)));
                hit.ok_or(CalcError::Domain(match (i, self.saving) {
                    (1, _) => "No rate makes that so",
                    (_, false) => "It would never be paid off like that",
                    _ => "It would never get there like that",
                }))?
            }
        };
        v[which] = out;
        if out.is_finite() { Ok(out) } else { Err(CalcError::Overflow) }
    }

    /// Year by year. Empty if the numbers don't make sense yet.
    pub fn years(&self, names: &Names) -> Vec<Year> {
        let Ok(v) = self.values(names, 9) else { return Vec::new() };
        let months = v[2] * YEARLY;
        if !(0.0..=2400.0).contains(&months) || !(-50.0..=1000.0).contains(&v[1]) {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut left = v[0];
        let mut k = 0.0;
        while k < months - 1e-9 {
            let next = (k + YEARLY).min(months);
            let (g, s) = growth(v[1], next - k);
            let paid = v[3] * (next - k);
            let end = left * g + if self.saving { v[3] * s } else { -v[3] * s };
            let interest = if self.saving { end - left - paid } else { end - left + paid };
            out.push(Year { paid, interest, left: end });
            left = end;
            k = next;
        }
        out
    }

    /// The whole of it, in a sentence.
    pub fn sum_up(&self, names: &Names) -> [String; 2] {
        let all = self.years(names);
        if all.is_empty() {
            return [String::from("Fill in four, then Enter on the fifth"), String::new()];
        }
        let (paid, interest) = all.iter().fold((0.0, 0.0), |s, y| (s.0 + y.paid, s.1 + y.interest));
        if self.saving {
            [format!("You put in {}", cents(paid + self.values(names, 9).map_or(0.0, |v| v[0]))), format!("and {} is interest", cents(interest))]
        } else {
            [format!("You pay {} in all", cents(paid)), format!("and {} of it is interest", cents(interest))]
        }
    }
}

// ---- for the line ----

fn rate(v: f64) -> Result<f64, CalcError> { if v.abs() < 1.0 { Ok(v) } else { Err(CalcError::Domain("Write the rate as 5%")) } }

/// `payment(200000,6%,30)`: each month.
pub fn payment(v: &[f64]) -> Result<f64, CalcError> {
    let &[amount, r, years] = v else { return Err(CalcError::Domain("As in payment(200000,6%,30)")) };
    let (g, s) = growth(rate(r)? * 100.0, years * YEARLY);
    if years > 0.0 { Ok(amount * g / s) } else { Err(CalcError::Domain("That takes some years")) }
}

/// What money later is worth now: the first today, the next in a year.
pub fn worth(r: f64, flows: &[Num]) -> Result<f64, CalcError> {
    let r = rate(r)?;
    Ok(flows.iter().rev().fold(0.0, |s, f| s / (1.0 + r) + f.to_f64()))
}

/// The rate at which it comes out even.
pub fn even(flows: &[Num]) -> Result<f64, CalcError> {
    let at = |r: f64| flows.iter().rev().fold(0.0, |s, f| s / (1.0 + r) + f.to_f64());
    // Steps that share their ends, so that nothing slips between two of them.
    let step = |k: usize| -0.9 + k as f64 * 0.02;
    let all: Vec<f64> = (0..600).filter_map(|k| halve(at, step(k), step(k + 1))).collect();
    match all[..] {
        [] => Err(CalcError::Domain("No rate makes that come out even")),
        [first, ..] if all.iter().all(|r| (r - first).abs() < 1e-9) => Ok(first),
        _ => Err(CalcError::Domain("More than one rate does that, so none means much")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loan_everybody_knows() {
        let n = Names::default();
        let mut m = Money::new(false);
        // 200,000 at 6% over 30 years: 1,199.10 in every table.
        assert_eq!(m.text[3], "1199.1");
        let years = m.years(&n);
        assert_eq!(years.len(), 30);
        assert!(years[29].left.abs() < 2.0, "{}", years[29].left);
        // The first year is nearly all interest.
        assert!((years[0].interest - 11933.0).abs() < 2.0, "{}", years[0].interest);
        assert_eq!(m.sum_up(&n)[0], "You pay 431,676.00 in all");
        // Each of the five from the other four.
        for (which, want) in [(0, 200000.0), (1, 6.0), (2, 30.0), (4, 0.0)] {
            m.text[3] = "1199.101050".into();
            let old = core::mem::take(&mut m.text[which]);
            m.solve(which, &n);
            let got: f64 = m.text[which].parse().unwrap();
            assert!((got - want).abs() < 0.02, "{which}: {got}");
            m.text[which] = old;
        }
        // Less than the interest is never enough.
        m.text[3] = "900".into();
        m.solve(2, &n);
        assert_eq!(m.said, "It would never be paid off like that");
    }

    #[test]
    fn savings_grow() {
        let n = Names::default();
        let mut m = Money::new(true);
        // Month by month, the slow way.
        let slow = |start: f64, rate: f64, months: usize, add: f64| (0..months).fold(start, |s, _| s * (1.0 + rate / 1200.0) + add);
        let got: f64 = m.text[4].parse().unwrap();
        assert!((got - slow(1000.0, 5.0, 120, 200.0)).abs() < 0.01, "{got}");
        m.text[1] = "0".into();
        m.solve(4, &n);
        assert_eq!(m.text[4], "25000");
        assert_eq!(m.sum_up(&n)[1], "and 0.00 is interest");
        m.text[2] = "x".into();
        m.solve(4, &n);
        assert_eq!(m.said, "Years needs a number");
    }

    #[test]
    fn any_four_give_the_fifth() {
        let n = Names::default();
        let mut seed = 3u64;
        let mut roll = |a: f64, b: f64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            a + (b - a) * ((seed >> 33) as f64 / (1u64 << 31) as f64)
        };
        for k in 0..400 {
            let mut m = Money::new(k % 2 == 0);
            let v = [roll(1000.0, 500000.0), roll(0.5, 20.0), roll(1.0, 40.0), roll(10.0, 5000.0)];
            for (t, v) in m.text.iter_mut().zip(v) {
                *t = format!("{v:.4}");
            }
            m.solve(4, &n);
            let end = m.values(&n, 9).unwrap();
            assert!(m.said.is_empty() && m.miss(&end).abs() < 0.01, "{:?}", m.text);
            for which in [0, 3] {
                let old: f64 = m.text[which].parse().unwrap();
                m.solve(which, &n);
                let got: f64 = m.text[which].parse().unwrap();
                assert!((got - old).abs() < 0.02, "{which} {old} {got}");
            }
            // The rate and the years: another answer may hold too, but it must hold.
            for which in [1, 2] {
                m.solve(which, &n);
                let v = m.values(&n, 9).unwrap();
                assert!(m.said.is_empty() && m.miss(&v).abs() < 1.0 + 1e-6 * v[4].abs(), "{which} {:?} {}", m.text, m.miss(&v));
            }
        }
    }

    #[test]
    fn on_the_line() {
        assert!((payment(&[200000.0, 0.06, 30.0]).unwrap() - 1199.101050305).abs() < 1e-6);
        assert!(payment(&[1000.0, 6.0, 30.0]).is_err());
        let f = |v: &[f64]| v.iter().map(|v| Num::Real(*v)).collect::<Vec<_>>();
        assert!((worth(0.1, &f(&[-100.0, 60.0, 60.0])).unwrap() - 4.132231404958).abs() < 1e-9);
        assert!((even(&f(&[-100.0, 110.0])).unwrap() - 0.1).abs() < 1e-12);
        assert!(even(&f(&[100.0, 100.0])).is_err());
        // Two rates do it: 10% and 20%.
        assert!(even(&f(&[-100.0, 230.0, -132.0])).is_err());
        assert_eq!(cents(1234567.891), "1,234,567.89");
        assert_eq!(cents(-0.001), "0.00");
    }
}
