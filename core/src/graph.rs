//! Curves: which part of the plane is in view, where each one goes, and the
//! points worth stopping at.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::calculus::{integrate, lowest, narrow, Quick};
use crate::eval::Names;
use crate::expr::{Known, Line, Node};
use crate::format::ellipsize;
use crate::functions::{AngleMode, CalcError, Op};

/// More curves than this can't be told apart in black and white.
pub const MOST: usize = 3;
/// Columns worked out for each curve; the screen has a few more.
pub const COLUMNS: usize = 320;

#[derive(Clone, Debug)]
pub struct Curve {
    pub text: String,
    quick: Quick,
    /// One height for each column.
    pub ys: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub left: f64,
    pub right: f64,
    pub low: f64,
    pub high: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Area {
    None,
    /// From here to wherever the cross is.
    From(f64),
    Between(f64, f64, f64),
}

#[derive(Clone, Debug)]
pub struct Graph {
    curves: Vec<Curve>,
    window: Window,
    /// Where the cross is, and on which curve.
    x: f64,
    on: usize,
    area: Area,
    said: String,
    /// Showing numbers instead of curves.
    pub table: bool,
}

fn number(v: f64) -> String {
    if !v.is_finite() {
        return "none".into();
    }
    // Seven digits: enough to read, and to hide the last few that rounding spoils.
    let r = format!("{v:.6e}").parse::<f64>().unwrap_or(v);
    crate::format::format_decimal(r)
}

/// 1, 2 or 5 times a power of ten: a step that gives five to ten lines.
pub fn step(span: f64) -> f64 {
    let raw = span / 8.0;
    let ten = 10f64.powf(raw.log10().floor());
    let n = raw / ten;
    ten * if n < 1.5 { 1.0 } else if n < 3.5 { 2.0 } else if n < 7.5 { 5.0 } else { 10.0 }
}

impl Graph {
    /// Of `lines`, each a formula in x, or `y = …`, or a function's name.
    pub fn new(names: &Names, lines: &[String]) -> Result<Graph, CalcError> {
        let mut curves: Vec<Curve> = Vec::new();
        for l in lines.iter().rev().take(MOST).rev() {
            let (text, node) = read(names, l)?;
            curves.push(Curve { quick: Quick::new(names, &node, "x", names.angle)?, text, ys: Vec::new() });
        }
        if curves.is_empty() {
            return Err(CalcError::Domain("Type a formula with x in it first"));
        }
        // A sine in degrees needs a wide view to be anything but a line.
        let wide = names.angle != AngleMode::Radians && lines.iter().any(|l| read(names, l).is_ok_and(|r| angles(names, &r.1)));
        let reach = if wide { 360.0 } else { 10.0 };
        let on = curves.len() - 1;
        let mut g = Graph { curves, window: Window { left: -reach, right: reach, low: -10.0, high: 10.0 }, x: 0.0, on, area: Area::None, said: String::new(), table: false };
        g.fit();
        Ok(g)
    }

    pub fn curves(&self) -> &[Curve] { &self.curves }

    pub fn window(&self) -> Window { self.window }

    pub fn on(&self) -> usize { self.on }

    pub fn x(&self) -> f64 { self.x }

    pub fn y(&self) -> f64 { self.curves[self.on].quick.at(self.x) }

    pub fn area(&self) -> Area { self.area }

    /// What happened last, or where the cross is.
    pub fn said(&self) -> &str { &self.said }

    pub fn place(&self) -> String { format!("x {}   y {}", number(self.x), number(self.y())) }

    fn dx(&self) -> f64 { (self.window.right - self.window.left) / (COLUMNS - 1) as f64 }

    fn draw(&mut self) {
        let (left, dx) = (self.window.left, self.dx());
        for c in &mut self.curves {
            c.ys = (0..COLUMNS).map(|i| c.quick.at(left + dx * i as f64)).collect();
        }
    }

    /// Heights that show the curves, without letting a spike squash them.
    pub fn fit(&mut self) {
        self.draw();
        let mut all: Vec<f64> = self.curves.iter().flat_map(|c| c.ys.iter().copied()).filter(|y| y.is_finite()).collect();
        if all.is_empty() {
            (self.window.low, self.window.high) = (-10.0, 10.0);
            return;
        }
        all.sort_unstable_by(f64::total_cmp);
        let at = |p: usize| all[(all.len() - 1) * p / 100];
        let (mut low, mut high) = (all[0], all[all.len() - 1]);
        // The middle nine tenths say how tall a curve is; the rest may be a pole.
        let body = at(95) - at(5);
        if high - low > body * 4.0 && body > 0.0 {
            (low, high) = (at(5) - body * 0.2, at(95) + body * 0.2);
        }
        // Steep curves are worth seeing where they cross.
        if low < -40.0 || high > 40.0 {
            let near = (self.window.right - self.window.left) / 2.0;
            if self.window.left < 0.0 && self.window.right > 0.0 && low < near && high > -near && high - low < 1e6 {
                (low, high) = (low.max(-near), high.min(near));
            }
        }
        // The axis belongs in the picture when it is close.
        let tall = (high - low).max(1e-9 * high.abs().max(1.0));
        if low > 0.0 && low < tall { low = 0.0 }
        if high < 0.0 && -high < tall { high = 0.0 }
        let pad = if high > low { (high - low) * 0.08 } else { high.abs().max(1.0) };
        (self.window.low, self.window.high) = (low - pad, high + pad);
    }

    /// Bigger with a factor under 1. The cross stays where it is on the screen.
    pub fn zoom(&mut self, by: f64) {
        let w = self.window;
        let y = self.y();
        let y = if y.is_finite() { y.clamp(w.low, w.high) } else { (w.low + w.high) / 2.0 };
        let new = Window {
            left: self.x + (w.left - self.x) * by,
            right: self.x + (w.right - self.x) * by,
            low: y + (w.low - y) * by,
            high: y + (w.high - y) * by,
        };
        let span = new.right - new.left;
        if span < 1e-9 * self.x.abs().max(1e-3) || span > 1e12 {
            self.said = "That is as far as it goes".into();
            return;
        }
        self.window = new;
        self.said.clear();
        self.draw();
    }

    /// Move the cross; the view follows when it gets to the side.
    pub fn go(&mut self, columns: i32) {
        let dx = self.dx();
        // On whole columns, so that coming back is coming back.
        let at = ((self.x - self.window.left) / dx).round() + columns as f64;
        self.said.clear();
        self.stop_at(self.window.left + at * dx);
        // Not 0.0000000001 but nothing.
        if self.x.abs() < dx * 1e-6 {
            self.x = 0.0;
        }
    }

    fn stop_at(&mut self, x: f64) {
        self.x = x;
        let w = self.window;
        let span = w.right - w.left;
        if x < w.left || x > w.right {
            let shift = if x < w.left { x - w.left - span / 4.0 } else { x - w.right + span / 4.0 };
            self.window.left += shift;
            self.window.right += shift;
            self.draw();
        }
        let y = self.y();
        if y.is_finite() && !(self.window.low..=self.window.high).contains(&y) && !self.said.is_empty() {
            // Brought here by name, so it had better be in sight.
            let shift = y - (self.window.low + self.window.high) / 2.0;
            self.window.low += shift;
            self.window.high += shift;
        }
    }

    pub fn next_curve(&mut self, by: i32) {
        self.on = (self.on as i32 + by).rem_euclid(self.curves.len() as i32) as usize;
        self.said = self.curves[self.on].text.clone();
    }

    /// The next place to the right, going round, where `f` changes sign.
    fn next_sign_change(&self, f: &dyn Fn(f64) -> f64) -> Option<f64> {
        let (left, dx) = (self.window.left, self.dx());
        let from = ((self.x - left) / dx).floor() as i64;
        let n = COLUMNS as i64 - 1;
        for i in 0..=n {
            let a = left + dx * (from + i).rem_euclid(n) as f64;
            let b = a + dx;
            let (p, q) = (f(a), f(b));
            let hit = if p == 0.0 {
                Some(a)
            } else if q == 0.0 {
                Some(b)
            } else if p * q < 0.0 {
                let v = narrow(f, a, b);
                // Not where it jumps from one side to the other.
                (f(v).abs() < p.abs().min(q.abs())).then_some(v)
            } else {
                None
            };
            // Not the one it is standing on, unless it has gone all the way round.
            if let Some(v) = hit.filter(|v| i == n || (v - self.x).abs() > dx * 1e-3) {
                let near = (v * 1e9).round() / 1e9;
                return Some(if f(near).abs() <= f(v).abs() { near } else { v });
            }
        }
        None
    }

    pub fn to_root(&mut self) {
        let q = self.curves[self.on].quick.clone();
        match self.next_sign_change(&|x| q.at(x)) {
            Some(x) => {
                self.said = format!("Crosses at x = {}", number(x));
                self.stop_at(x);
            }
            None => self.said = "It doesn't cross in this view".into(),
        }
    }

    pub fn to_turn(&mut self) {
        let q = self.curves[self.on].quick.clone();
        let (left, dx) = (self.window.left, self.dx());
        let from = ((self.x - left) / dx).round() as i64;
        let n = COLUMNS as i64 - 2;
        for i in 1..=n {
            let k = 1 + (from + i - 1).rem_euclid(n);
            let at = |k: i64| q.at(left + dx * k as f64);
            let (a, b, c) = (at(k - 1), at(k), at(k + 1));
            let up = b >= a && b > c;
            let down = b <= a && b < c;
            if !(up || down) {
                continue;
            }
            let s = if up { -1.0 } else { 1.0 };
            let v = lowest(&|x| s * q.at(x), left + dx * (k - 1) as f64, left + dx * (k + 1) as f64);
            let v = [6, 5, 4, 3].map(|p| 10f64.powi(p)).into_iter().rev().map(|p| (v * p).round() / p).find(|r| (r - v).abs() < 1e-7 * v.abs().max(1.0)).unwrap_or(v);
            // A pole looks like a peak that never ends.
            if !q.at(v).is_finite() || q.at(v).abs() > 50.0 * (a.abs() + b.abs() + c.abs() + 1.0) || (v - self.x).abs() < dx * 0.01 {
                continue;
            }
            self.said = format!("{} at x = {}, y = {}", if up { "Peak" } else { "Low point" }, number(v), number(q.at(v)));
            return self.stop_at(v);
        }
        self.said = "It doesn't turn in this view".into();
    }

    pub fn to_crossing(&mut self) {
        if self.curves.len() < 2 {
            self.said = "That takes two curves".into();
            return;
        }
        let a = self.curves[self.on].quick.clone();
        let b = self.curves[(self.on + 1) % self.curves.len()].quick.clone();
        match self.next_sign_change(&|x| a.at(x) - b.at(x)) {
            Some(x) => {
                self.said = format!("They meet at x = {}, y = {}", number(x), number(a.at(x)));
                self.stop_at(x);
            }
            None => self.said = "They don't meet in this view".into(),
        }
    }

    /// First press marks where to start, the second adds it up, the third clears.
    pub fn mark_area(&mut self) {
        self.area = match self.area {
            Area::None => {
                self.said = "Go to the other end and press A again".into();
                Area::From(self.x)
            }
            Area::From(a) => match integrate(&self.curves[self.on].quick, a, self.x) {
                Ok(v) => {
                    self.said = format!("Area {} from {} to {}", number(v), number(a), number(self.x));
                    Area::Between(a, self.x, v)
                }
                Err(e) => {
                    self.said = e.message();
                    Area::None
                }
            },
            Area::Between(..) => {
                self.said.clear();
                Area::None
            }
        };
    }

    pub fn slope(&mut self) {
        let q = &self.curves[self.on].quick;
        let h = (self.x.abs() * 1e-3).max(1e-3).min(self.dx());
        let d = (q.at(self.x - 2.0 * h) - 8.0 * q.at(self.x - h) + 8.0 * q.at(self.x + h) - q.at(self.x + 2.0 * h)) / (12.0 * h);
        // Steps of a thousandth give about nine digits, so show no more.
        self.said = if d.is_finite() { format!("Slope {} here", number((d * 1e6).round() / 1e6)) } else { "No slope here".into() };
    }

    /// x and each curve's height, in even steps from near the cross.
    pub fn rows(&self, n: usize) -> Vec<Vec<String>> {
        let by = step(self.window.right - self.window.left) / 2.0;
        let first = (self.x / by).round() - (n / 2) as f64;
        (0..n)
            .map(|i| {
                let x = (first + i as f64) * by;
                core::iter::once(x).chain(self.curves.iter().map(|c| c.quick.at(x))).map(number).collect()
            })
            .collect()
    }

    /// One row up or down the table.
    pub fn go_row(&mut self, by: i32) {
        let s = step(self.window.right - self.window.left) / 2.0;
        self.said.clear();
        self.stop_at(((self.x / s).round() + by as f64) * s);
    }

    /// Without the curve it is on. False when that was the last.
    pub fn remove(&mut self) -> bool {
        if self.curves.len() == 1 {
            return false;
        }
        self.curves.remove(self.on);
        self.on = self.on.min(self.curves.len() - 1);
        self.area = Area::None;
        self.said.clear();
        true
    }

    pub fn lines(&self) -> Vec<String> { self.curves.iter().map(|c| c.text.clone()).collect() }

    pub fn title(&self) -> String { ellipsize(&self.curves[self.on].text, 34) }
}

fn angles(names: &Names, n: &Node) -> bool { crate::calculus::expand(names, n, "x", 0).is_ok_and(|n| n.has_angle()) }

/// Whether this could be drawn: it depends on x and nothing else unknown.
pub fn can_plot(names: &Names, line: &str) -> bool { read(names, line).is_ok_and(|(_, n)| Quick::new(names, &n, "x", names.angle).is_ok()) }

fn read(names: &Names, line: &str) -> Result<(String, Node), CalcError> {
    if names.known("x") != Known::No {
        return Err(CalcError::Domain("x has a value: forget it first"));
    }
    let x = || Node::Name("x".into());
    // The name of a function is enough.
    if names.functions.iter().any(|f| f.name == line.trim() && f.params.len() == 1) {
        let n = Node::Call(line.trim().into(), alloc::vec![x()]);
        return Ok((n.text(), n));
    }
    let node = match names.parse(line)? {
        Line::Sum(n) => n,
        Line::Name(y, n) if y == "y" => n,
        Line::Function(_, params, body) if params == ["x"] => body,
        // An equation is where its two sides differ by nothing.
        Line::Equation(a, b) => match b {
            Node::Num(r) if r.is_zero() => a,
            b => Node::Bin(Op::Sub, alloc::boxed::Box::new(a), alloc::boxed::Box::new(b)),
        },
        _ => return Err(CalcError::Domain("Type a formula with x in it first")),
    };
    if !node.has("x") {
        return Err(CalcError::Domain("Type a formula with x in it first"));
    }
    Ok((node.text(), node))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(lines: &[&str], angle: AngleMode) -> Graph {
        let names = Names { angle, ..Names::default() };
        Graph::new(&names, &lines.iter().map(|l| String::from(*l)).collect::<Vec<_>>()).unwrap()
    }

    const RAD: AngleMode = AngleMode::Radians;

    #[test]
    fn stops_at_the_places_worth_stopping_at() {
        let mut g = graph(&["x^2-4"], RAD);
        g.to_root();
        assert_eq!(g.said(), "Crosses at x = 2");
        g.to_root();
        assert_eq!(g.said(), "Crosses at x = -2", "it goes round");
        g.to_turn();
        assert_eq!(g.said(), "Low point at x = 0, y = -4");
        let mut g = graph(&["x^2", "x+2"], RAD);
        g.to_crossing();
        assert_eq!(g.said(), "They meet at x = 2, y = 4");
        g.to_crossing();
        assert_eq!(g.said(), "They meet at x = -1, y = 1");
    }

    #[test]
    fn a_pole_is_neither_a_root_nor_a_peak() {
        let mut g = graph(&["1/x"], RAD);
        g.to_root();
        assert!(g.said().contains("doesn't cross"), "{}", g.said());
        g.to_turn();
        assert!(g.said().contains("doesn't turn"), "{}", g.said());
        let mut g = graph(&["1/(x-1)^2"], RAD);
        g.to_turn();
        assert!(g.said().contains("doesn't turn"), "{}", g.said());
    }

    #[test]
    fn areas_and_slopes() {
        let mut g = graph(&["x^2"], RAD);
        g.mark_area();
        g.stop_at(3.0);
        g.mark_area();
        assert_eq!(g.said(), "Area 9 from 0 to 3");
        g.slope();
        assert_eq!(g.said(), "Slope 6 here");
        g.mark_area();
        assert_eq!(g.area(), Area::None);
    }

    #[test]
    fn a_sine_looks_like_one_in_either_angle() {
        for (angle, reach) in [(AngleMode::Degrees, 360.0), (RAD, 10.0)] {
            let g = graph(&["sin(x)"], angle);
            assert_eq!(g.window().right, reach);
            assert!(g.window().high > 1.0 && g.window().high < 1.5);
        }
    }

    #[test]
    fn views_follow_and_stay_sane() {
        for text in ["x", "x^3", "exp(x)", "tan(x)", "1/x", "sqrt(x)", "ln(x)", "0*x+7", "x^9", "floor(x)", "sqrt(-1-x^2)"] {
            let mut g = graph(&[text], RAD);
            for k in 0..60 {
                match k % 12 {
                    0 => g.to_root(),
                    1 => g.to_turn(),
                    2 | 3 => g.zoom(0.5),
                    4 => g.zoom(2.0),
                    5 => g.go(200),
                    6 => g.go(-333),
                    7 => g.mark_area(),
                    8 => g.slope(),
                    9 => g.fit(),
                    10 => g.go_row(3),
                    _ => g.to_crossing(),
                }
                let w = g.window();
                assert!(w.left < w.right && w.low < w.high && w.low.is_finite() && w.high.is_finite(), "{text} {k} {w:?}");
                assert!((w.left..=w.right).contains(&g.x()), "{text} {k}: {} not in {w:?}", g.x());
                assert_eq!(g.curves()[0].ys.len(), COLUMNS);
                assert!(!g.place().is_empty() && g.rows(9).len() == 9);
            }
            for _ in 0..200 {
                g.zoom(0.5);
            }
            for _ in 0..400 {
                g.zoom(2.0);
            }
            assert!(g.window().right.is_finite());
        }
    }

    #[test]
    fn what_can_be_drawn() {
        let mut n = Names::default();
        n.enter("f(x)=x^2").unwrap();
        n.enter("a=3").unwrap();
        for (l, yes) in [("x^2", true), ("a x", true), ("f", true), ("f(x)+1", true), ("y=2x", true), ("x^2=2", true), ("2+2", false), ("x*b", false), ("ncr(x,2)", false), ("", false)] {
            assert_eq!(can_plot(&n, l), yes, "{l}");
        }
        assert_eq!(step(20.0), 2.0);
        assert_eq!(step(720.0), 100.0);
    }
}
