//! Curves: which part of the plane is in view, where each one goes, and the
//! points worth stopping at.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::calculus::{integrate, lowest, narrow, Quick};
use crate::eval::Names;
use crate::expr::{Compare, Known, Line, Node};
use crate::format::ellipsize;
use crate::functions::{AngleMode, CalcError, Func, Op};

/// More curves than this can't be told apart in black and white.
pub const MOST: usize = 3;
/// Columns worked out for each curve; the screen has a few more.
pub const COLUMNS: usize = 320;

/// How finely shapes and shaded places are looked at: every fourth dot.
pub const CELL: usize = 4;
/// The plot is this many times as tall as it is wide.
pub const TALL: f64 = 1.23;
const PATH: usize = 720;

#[derive(Clone, Debug)]
enum Shape {
    /// `y = f(x)`
    Height(Quick),
    /// Across and up, both going by `t`.
    Path(Quick, Quick, f64, f64),
    /// Where two sides meet, or on which side of that. Below 0 is inside.
    Field(Quick, Option<Compare>),
}

#[derive(Clone, Debug)]
pub struct Curve {
    pub text: String,
    /// With the sliders still open, and with them set.
    open: Shape,
    shape: Shape,
    /// One height for each column.
    pub ys: Vec<f64>,
    /// The points along a path.
    pub path: Vec<(f64, f64)>,
    /// Short pieces of an outline, from one place to another.
    pub pieces: Vec<[f64; 4]>,
    /// Which corners of the cells are inside, row by row from the top.
    pub inside: Vec<bool>,
}

impl Curve {
    fn height(&self) -> Option<&Quick> { if let Shape::Height(q) = &self.shape { Some(q) } else { None } }

    /// Whether the edge itself isn't part of it: drawn with dashes.
    pub fn is_open(&self) -> bool { matches!(self.shape, Shape::Field(_, Some(Compare::Less))) }

    pub fn is_shaded(&self) -> bool { matches!(self.shape, Shape::Field(_, Some(_))) }

    pub fn is_height(&self) -> bool { matches!(self.shape, Shape::Height(_)) }
}

/// A letter that stands for whatever you turn it to.
#[derive(Clone, Debug, PartialEq)]
pub struct Slider {
    pub name: String,
    pub value: f64,
}

/// The letters nobody has given a value, and which of them the keys turn.
#[derive(Clone, Debug, Default)]
pub struct Dials {
    pub all: Vec<Slider>,
    pub turn: usize,
}

impl Dials {
    /// Each at 1, or where it was left.
    pub fn new(letters: Vec<String>, set: &[Slider]) -> Result<Dials, CalcError> {
        if letters.len() > 6 {
            return Err(CalcError::Say(format!("Too many letters: {}", letters.join(", "))));
        }
        let all = letters.into_iter().map(|name| Slider { value: set.iter().find(|s| s.name == name).map_or(1.0, |s| s.value), name }).collect();
        Ok(Dials { all, turn: 0 })
    }

    pub fn values(&self) -> Vec<f64> { self.all.iter().map(|s| s.value).collect() }

    /// Turn the marked one by tenths.
    pub fn slide(&mut self, tenths: f64) -> Result<(), &'static str> {
        let s = self.all.get_mut(self.turn).ok_or("Use a letter, as in a*sin(x), to have something to turn")?;
        s.value = ((s.value * 10.0 + tenths) * 1e6).round() / 1e7;
        Ok(())
    }

    pub fn next(&mut self) { self.turn = (self.turn + 1) % self.all.len().max(1) }

    pub fn text(&self) -> String { self.all.iter().enumerate().map(|(i, s)| if i == self.turn { format!("[{} = {}]", s.name, number(s.value)) } else { format!("{} = {}", s.name, number(s.value)) }).collect::<Vec<_>>().join("  ") }

    /// To type: `a=1.3`, one for each.
    pub fn lines(&self) -> Vec<String> { self.all.iter().map(|s| format!("{}={}", s.name, crate::format::format_exact(s.value))).collect() }
}

/// One letter is a letter in a graph, never a unit: 2t isn't two tonnes.
pub fn letters_only(names: &Names, w: &str) -> Known {
    match names.known(w) {
        Known::No if w.len() == 1 => Known::Number,
        k => k,
    }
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
    /// Where the cross is, and on which curve. On a path, `t` says where.
    x: f64,
    t: f64,
    /// The last height it had, to stay on the same side of a circle.
    was: f64,
    on: usize,
    area: Area,
    said: String,
    /// Showing numbers instead of curves.
    pub table: bool,
    pub dials: Dials,
    /// Turning by itself, and which way.
    play: Option<f64>,
}

fn number(v: f64) -> String {
    if !v.is_finite() {
        return "none".into();
    }
    // Seven digits: enough to read, and to hide the last few that rounding spoils.
    let r = format!("{v:.6e}").parse::<f64>().unwrap_or(v);
    crate::format::format_decimal(r)
}

fn short(v: f64) -> String { if v.is_finite() { crate::stats::brief((v * 1e6).round() / 1e6) } else { "none".into() } }

/// 1, 2 or 5 times a power of ten: a step that gives five to ten lines.
pub fn step(span: f64) -> f64 {
    let raw = span / 8.0;
    let ten = 10f64.powf(raw.log10().floor());
    let n = raw / ten;
    ten * if n < 1.5 { 1.0 } else if n < 3.5 { 2.0 } else if n < 7.5 { 5.0 } else { 10.0 }
}

impl Graph {
    /// Of `lines`, each a formula in x, an equation or a question about x and y,
    /// `r = …` or `[…, …]` in t, or a function's name. `set` is where sliders were.
    pub fn new(names: &Names, lines: &[String], set: &[Slider]) -> Result<Graph, CalcError> {
        let mut read_all = Vec::new();
        let mut letters: Vec<String> = Vec::new();
        for l in lines.iter().rev().take(MOST).rev() {
            let r = read(names, l)?;
            r.letters.iter().for_each(|n| if !letters.contains(n) { letters.push(n.clone()) });
            read_all.push(r);
        }
        if read_all.is_empty() {
            return Err(CalcError::Domain("Type a formula with x in it first"));
        }
        let dials = Dials::new(letters, set)?;
        // A sine in degrees needs a wide view to be anything but a line.
        let turned = names.angle != AngleMode::Radians;
        let wide = turned && read_all.iter().any(|r| matches!(r.kind, Kind::Height) && r.angle);
        let mut curves = Vec::new();
        for r in read_all {
            let quick = |n: &Node, first: &[&str]| {
                let all: Vec<&str> = first.iter().copied().chain(dials.all.iter().map(|s| s.name.as_str())).collect();
                Quick::of(names, n, &all, names.angle)
            };
            let open = match r.kind {
                Kind::Height => Shape::Height(quick(&r.node, &["x"])?),
                Kind::Field(c) => Shape::Field(quick(&r.node, &["x", "y"])?, c),
                Kind::Path(up) => {
                    let turn = match names.angle {
                        AngleMode::Degrees => 360.0,
                        AngleMode::Radians => 2.0 * core::f64::consts::PI,
                        AngleMode::Gradians => 400.0,
                    };
                    let (p, q) = (quick(&r.node, &["t"])?, quick(&up, &["t"])?);
                    let now: Vec<f64> = core::iter::once(0.0).chain(dials.values()).collect();
                    let at = |t: f64| {
                        let mut v = now.clone();
                        v[0] = t;
                        (p.at_all(&v), q.at_all(&v))
                    };
                    // As many turns as it takes to come back to where it was.
                    let same = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() + (a.1 - b.1).abs() < 1e-9 * (a.0.abs() + a.1.abs() + 1.0);
                    let turns = (1..=12).find(|k| (0..7).all(|i| { let t = turn * i as f64 * 0.137; same(at(t), at(t + turn * *k as f64)) }));
                    match (r.angle, turns) {
                        (true, Some(k)) => Shape::Path(p, q, 0.0, turn * k as f64),
                        (true, None) => Shape::Path(p, q, 0.0, turn * 4.0),
                        _ => Shape::Path(p, q, -10.0, 10.0),
                    }
                }
            };
            curves.push(Curve { text: r.text, shape: open.clone(), open, ys: Vec::new(), path: Vec::new(), pieces: Vec::new(), inside: Vec::new() });
        }
        let reach = if wide { 360.0 } else { 10.0 };
        let on = curves.len() - 1;
        let mut g = Graph { curves, window: Window { left: -reach, right: reach, low: -10.0, high: 10.0 }, x: 0.0, t: 0.0, was: 0.0, on, area: Area::None, said: String::new(), table: false, dials, play: None };
        g.set();
        g.fit();
        Ok(g)
    }

    /// Put the sliders' values in.
    fn set(&mut self) {
        let v = self.dials.values();
        for c in &mut self.curves {
            c.shape = match &c.open {
                Shape::Height(q) => Shape::Height(q.with(1, &v)),
                Shape::Path(p, q, a, b) => Shape::Path(p.with(1, &v), q.with(1, &v), *a, *b),
                Shape::Field(q, c) => Shape::Field(q.with(2, &v), *c),
            };
        }
    }

    pub fn curves(&self) -> &[Curve] { &self.curves }

    pub fn window(&self) -> Window { self.window }

    pub fn on(&self) -> usize { self.on }

    pub fn playing(&self) -> bool { self.play.is_some() }

    /// Turn the marked letter by tenths.
    pub fn slide(&mut self, tenths: f64) {
        if let Err(e) = self.dials.slide(tenths) {
            self.said = e.into();
            return;
        }
        self.said.clear();
        self.area = Area::None;
        self.set();
        // The view grows with the curve, and doesn't shrink back: that would hide that it moved.
        if self.any_shape() {
            return self.draw();
        }
        let w = self.window;
        self.fit();
        (self.window.low, self.window.high) = (self.window.low.min(w.low), self.window.high.max(w.high));
    }

    pub fn next_slider(&mut self) {
        self.dials.next();
        self.said.clear();
    }

    pub fn toggle_play(&mut self) {
        self.play = if self.play.is_some() || self.dials.all.is_empty() { None } else { Some(1.0) };
        if self.dials.all.is_empty() {
            self.slide(0.0);
        }
    }

    /// A step of turning by itself, to 5 and back to -5.
    pub fn tick(&mut self) {
        if let Some(way) = self.play {
            let v = self.dials.all[self.dials.turn].value;
            let way = if v >= 5.0 { -1.0 } else if v <= -5.0 { 1.0 } else { way };
            self.play = Some(way);
            self.slide(way);
        }
    }

    /// Where the cross is.
    pub fn spot(&self) -> (f64, f64) {
        match &self.curves[self.on].shape {
            Shape::Height(q) => (self.x, q.at(self.x)),
            Shape::Path(p, q, ..) => (p.at(self.t), q.at(self.t)),
            Shape::Field(..) => (self.x, self.heights().into_iter().min_by(|a, b| (a - self.was).abs().total_cmp(&(b - self.was).abs())).unwrap_or(f64::NAN)),
        }
    }

    /// Everywhere the outline is above or below the cross, lowest first.
    fn heights(&self) -> Vec<f64> {
        let Shape::Field(q, _) = &self.curves[self.on].shape else { return Vec::new() };
        let w = self.window;
        let n = 160;
        let at = |i: usize| w.low + (w.high - w.low) * i as f64 / n as f64;
        let f = |y: f64| q.at_all(&[self.x, y]);
        let mut out: Vec<f64> = Vec::new();
        let mut last = f(at(0));
        for i in 1..=n {
            let now = f(at(i));
            if now == 0.0 || last * now < 0.0 {
                let y = if now == 0.0 { at(i) } else { narrow(&f, at(i - 1), at(i)) };
                // Not over a jump.
                if f(y).abs() <= last.abs().max(now.abs()) {
                    out.push((y * 1e10).round() / 1e10);
                }
            }
            last = now;
        }
        out
    }

    pub fn x(&self) -> f64 { self.spot().0 }

    pub fn y(&self) -> f64 { self.spot().1 }

    pub fn area(&self) -> Area { self.area }

    /// What happened last, or what the letters stand for.
    pub fn said(&self) -> String {
        if !self.said.is_empty() || self.dials.all.is_empty() {
            return self.said.clone();
        }
        self.dials.text()
    }

    pub fn place(&self) -> String {
        let (x, y) = self.spot();
        match self.curves[self.on].shape {
            Shape::Path(..) => format!("t {}  x {}  y {}", short(self.t), short(x), short(y)),
            _ => format!("x {}   y {}", number(x), number(y)),
        }
    }

    fn any_shape(&self) -> bool { self.curves.iter().any(|c| !c.is_height()) }

    fn dx(&self) -> f64 { (self.window.right - self.window.left) / (COLUMNS - 1) as f64 }

    fn draw(&mut self) {
        let (w, dx) = (self.window, self.dx());
        for c in &mut self.curves {
            (c.ys, c.path, c.pieces, c.inside) = Default::default();
            match &c.shape {
                Shape::Height(q) => c.ys = (0..COLUMNS).map(|i| q.at(w.left + dx * i as f64)).collect(),
                Shape::Path(p, q, a, b) => c.path = (0..=PATH).map(|i| a + (b - a) * i as f64 / PATH as f64).map(|t| (p.at(t), q.at(t))).collect(),
                Shape::Field(q, side) => {
                    let (pieces, inside) = outline(q, w);
                    c.pieces = pieces;
                    if side.is_some() {
                        c.inside = inside;
                    }
                }
            }
        }
    }

    /// As wide as it is, so that circles are round.
    pub fn square(&mut self) {
        let w = self.window;
        let half = (w.right - w.left) * TALL / 2.0;
        let mid = (w.low + w.high) / 2.0;
        (self.window.low, self.window.high) = (mid - half, mid + half);
        self.draw();
    }

    fn view(&mut self, (l, r): (f64, f64), (b, t): (f64, f64)) {
        let half = ((r - l) / 2.0).max((t - b) / 2.0 / TALL).max(1e-6) * 1.1;
        let (x, y) = ((l + r) / 2.0, (t + b) / 2.0);
        self.window = Window { left: x - half, right: x + half, low: y - half * TALL, high: y + half * TALL };
        self.draw();
    }

    /// A view that shows whole shapes.
    fn fit_shapes(&mut self) {
        // Paths say where they go.
        let mut across: Vec<f64> = Vec::new();
        let mut up: Vec<f64> = Vec::new();
        self.draw();
        for (x, y) in self.curves.iter().flat_map(|c| &c.path).filter(|p| p.0.is_finite() && p.1.is_finite()) {
            across.push(*x);
            up.push(*y);
        }
        let ends = |v: &mut Vec<f64>| {
            v.sort_unstable_by(f64::total_cmp);
            let n = v.len() - 1;
            let (a, b) = (v[n / 50], v[n - n / 50]);
            // All of it, unless a few points fly off.
            if v[n] - v[0] < 3.0 * (b - a) { (v[0], v[n]) } else { (a, b) }
        };
        if !across.is_empty() {
            let (x, y) = (ends(&mut across), ends(&mut up));
            return self.view(x, y);
        }
        // An outline is looked for: the first reach that holds all of one, or any of it.
        let mut any = None;
        for reach in [10.0, 3.0, 40.0, 1.0, 200.0, 1000.0] {
            self.window = Window { left: -reach, right: reach, low: -reach * TALL, high: reach * TALL };
            self.draw();
            let all: Vec<[f64; 4]> = self.curves.iter().flat_map(|c| c.pieces.iter().copied()).collect();
            if all.is_empty() {
                continue;
            }
            let side = |k: usize| all.iter().flat_map(|p| [p[k], p[k + 2]]).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
            let (x, y) = (side(0), side(1));
            let edge = 0.97 * reach;
            if x.0 > -edge && x.1 < edge && y.0 > -edge * TALL && y.1 < edge * TALL {
                // Small and whole: closer, with the middle of the plane if it is near.
                let far = [x.0, x.1].into_iter().map(f64::abs).fold(0.0, f64::max).max([y.0, y.1].into_iter().map(f64::abs).fold(0.0, f64::max) / TALL);
                return if far < 3.0 * (x.1 - x.0).max(y.1 - y.0) { self.view((-far, far), (-far * TALL, far * TALL)) } else { self.view(x, y) };
            }
            any = any.or(Some(self.window));
        }
        self.window = any.unwrap_or(Window { left: -10.0, right: 10.0, low: -10.0 * TALL, high: 10.0 * TALL });
        self.draw();
    }

    /// Heights that show the curves, without letting a spike squash them.
    pub fn fit(&mut self) {
        if self.any_shape() {
            return self.fit_shapes();
        }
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
        let (x, y) = self.spot();
        let y = if y.is_finite() { y.clamp(w.low, w.high) } else { (w.low + w.high) / 2.0 };
        // A shape is zoomed about the middle of the view.
        let (x, y) = if self.any_shape() { ((w.left + w.right) / 2.0, (w.low + w.high) / 2.0) } else { (x, y) };
        let new = Window {
            left: x + (w.left - x) * by,
            right: x + (w.right - x) * by,
            low: y + (w.low - y) * by,
            high: y + (w.high - y) * by,
        };
        let span = new.right - new.left;
        if span < 1e-9 * x.abs().max(1e-3) || span > 1e12 {
            self.said = "That is as far as it goes".into();
            return;
        }
        self.window = new;
        self.said.clear();
        self.draw();
    }

    /// Move the cross; the view follows when it gets to the side.
    pub fn go(&mut self, columns: i32) {
        if let Shape::Path(p, q, a, b) = &self.curves[self.on].shape {
            // Round and round.
            let by = (b - a) / 360.0;
            let k = ((self.t - a) / by).round() + columns as f64 / 2.0;
            self.t = a + (k * by).rem_euclid(b - a);
            self.said.clear();
            let (x, y) = (p.at(self.t), q.at(self.t));
            let w = self.window;
            if x.is_finite() && y.is_finite() && !((w.left..=w.right).contains(&x) && (w.low..=w.high).contains(&y)) {
                let (hx, hy) = ((w.right - w.left) / 2.0, (w.high - w.low) / 2.0);
                self.window = Window { left: x - hx, right: x + hx, low: y - hy, high: y + hy };
                self.draw();
            }
            return;
        }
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
        if y.is_finite() {
            self.was = y;
        }
        if y.is_finite() && !(self.window.low..=self.window.high).contains(&y) && !self.said.is_empty() {
            // Brought here by name, so it had better be in sight.
            let shift = y - (self.window.low + self.window.high) / 2.0;
            self.window.low += shift;
            self.window.high += shift;
        }
    }

    pub fn next_curve(&mut self, by: i32) {
        // The other side of a circle first.
        let here = self.y();
        let next = self.heights().into_iter().filter(|y| (*y - here) * -by as f64 > 1e-9).min_by(|a, b| (a - here).abs().total_cmp(&(b - here).abs()));
        if let Some(y) = next {
            self.was = y;
            self.said.clear();
            return;
        }
        if self.curves.len() == 1 {
            if !self.dials.all.is_empty() {
                self.slide(-by as f64);
            }
            return;
        }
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

    /// The height the cross is on; the tools below work on nothing else.
    fn tool(&mut self) -> Option<Quick> {
        let q = self.curves[self.on].height().cloned();
        if q.is_none() {
            self.said = "That works on y = curves".into();
        }
        q
    }

    pub fn to_root(&mut self) {
        let Some(q) = self.tool() else { return };
        match self.next_sign_change(&|x| q.at(x)) {
            Some(x) => {
                self.said = format!("Crosses at x = {}", number(x));
                self.stop_at(x);
            }
            None => self.said = "It doesn't cross in this view".into(),
        }
    }

    pub fn to_turn(&mut self) {
        let Some(q) = self.tool() else { return };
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
        // Along a y = curve, until the other one is met.
        let two = [self.on, (self.on + 1) % self.curves.len()];
        let Some(&along) = two.iter().find(|i| self.curves[**i].is_height()) else {
            self.said = "One of the two has to be a y = curve".into();
            return;
        };
        let other = if along == two[0] { two[1] } else { two[0] };
        let (Some(a), other) = (self.curves[along].height().cloned(), self.curves[other].shape.clone()) else { return };
        let gap = |x: f64| match &other {
            Shape::Height(b) => a.at(x) - b.at(x),
            Shape::Field(b, _) => b.at_all(&[x, a.at(x)]),
            Shape::Path(..) => f64::NAN,
        };
        if matches!(other, Shape::Path(..)) {
            self.said = "Paths can't be followed for that yet".into();
            return;
        }
        match self.next_sign_change(&gap) {
            Some(x) => {
                self.said = format!("They meet at x = {}, y = {}", number(x), number(a.at(x)));
                self.on = along;
                self.stop_at(x);
            }
            None => self.said = "They don't meet in this view".into(),
        }
    }

    /// First press marks where to start, the second adds it up, the third clears.
    pub fn mark_area(&mut self) {
        let Some(q) = self.tool() else { return };
        self.area = match self.area {
            Area::None => {
                self.said = "Go to the other end and press A again".into();
                Area::From(self.x)
            }
            Area::From(a) => match integrate(&q, a, self.x) {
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
        let rate = |f: &dyn Fn(f64) -> f64, x: f64, h: f64| (f(x - 2.0 * h) - 8.0 * f(x - h) + 8.0 * f(x + h) - f(x + 2.0 * h)) / (12.0 * h);
        let h = (self.x.abs() * 1e-3).max(1e-3).min(self.dx());
        let (x, y) = self.spot();
        let d = match &self.curves[self.on].shape {
            Shape::Height(q) => rate(&|x| q.at(x), x, h),
            // Up over across.
            Shape::Path(p, q, a, b) => {
                let h = (b - a) * 1e-4;
                rate(&|t| q.at(t), self.t, h) / rate(&|t| p.at(t), self.t, h)
            }
            Shape::Field(q, _) => -rate(&|x| q.at_all(&[x, y]), x, h) / rate(&|y| q.at_all(&[x, y]), y, h),
        };
        // Steps of a thousandth give about nine digits, so show no more.
        self.said = if d.is_finite() { format!("Slope {} here", number((d * 1e6).round() / 1e6)) } else { "No slope here".into() };
    }

    /// x and each curve's height, in even steps from near the cross.
    pub fn rows(&self, n: usize) -> Vec<Vec<String>> {
        if let Shape::Path(p, q, a, b) = &self.curves[self.on].shape {
            let by = (b - a) / 72.0;
            let first = ((self.t - a) / by).round() - (n / 2) as f64;
            return (0..n).map(|i| a + (first + i as f64) * by).map(|t| [t, p.at(t), q.at(t)].map(number).to_vec()).collect();
        }
        let by = step(self.window.right - self.window.left) / 2.0;
        let first = (self.x / by).round() - (n / 2) as f64;
        (0..n)
            .map(|i| {
                let x = (first + i as f64) * by;
                core::iter::once(x).chain(self.curves.iter().map(|c| c.height().map_or(f64::NAN, |q| q.at(x)))).map(number).collect()
            })
            .collect()
    }

    /// What stands over the columns of the table.
    pub fn heads(&self) -> Vec<String> {
        if matches!(self.curves[self.on].shape, Shape::Path(..)) {
            return ["t", "x", "y"].map(String::from).to_vec();
        }
        core::iter::once("x".into()).chain(self.curves.iter().map(|c| c.text.clone())).collect()
    }

    /// One row up or down the table.
    pub fn go_row(&mut self, by: i32) {
        if matches!(self.curves[self.on].shape, Shape::Path(..)) {
            return self.go(by * 10);
        }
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

/// The outline of where `q` is 0 in this window, in short pieces, and which
/// corners of the cells are below 0.
fn outline(q: &Quick, w: Window) -> (Vec<[f64; 4]>, Vec<bool>) {
    let cols = COLUMNS / CELL + 1;
    let rows = (COLUMNS as f64 * TALL / CELL as f64) as usize + 1;
    let (dx, dy) = ((w.right - w.left) / (cols - 1) as f64, (w.high - w.low) / (rows - 1) as f64);
    let x = |c: usize| w.left + dx * c as f64;
    let y = |r: usize| w.high - dy * r as f64;
    let mut pieces = Vec::new();
    let mut inside = Vec::with_capacity(rows * cols);
    let line = |r: usize| (0..cols).map(|c| q.at_all(&[x(c), y(r)])).collect::<Vec<f64>>();
    let mut above = line(0);
    inside.extend(above.iter().map(|v| *v < 0.0));
    // Where 0 is between two corners. Not across a jump, where it only gets bigger.
    let cross = |(ax, ay, av): (f64, f64, f64), (bx, by, bv): (f64, f64, f64)| {
        if (av < 0.0) == (bv < 0.0) || av.is_nan() || bv.is_nan() {
            return None;
        }
        let k = av / (av - bv);
        let p = (ax + (bx - ax) * k, ay + (by - ay) * k);
        let v = q.at_all(&[p.0, p.1]);
        (v.abs() <= av.abs().max(bv.abs())).then_some(p)
    };
    for r in 1..rows {
        let below = line(r);
        inside.extend(below.iter().map(|v| *v < 0.0));
        for c in 1..cols {
            let k = [(x(c - 1), y(r - 1), above[c - 1]), (x(c), y(r - 1), above[c]), (x(c), y(r), below[c]), (x(c - 1), y(r), below[c - 1])];
            let on: Vec<(f64, f64)> = (0..4).filter_map(|i| cross(k[i], k[(i + 1) % 4])).collect();
            on.chunks_exact(2).for_each(|p| pieces.push([p[0].0, p[0].1, p[1].0, p[1].1]));
        }
        above = below;
    }
    (pieces, inside)
}

/// Whether this could be drawn.
pub fn can_plot(names: &Names, line: &str) -> bool { Graph::new_check(names, line) || crate::solid::Solid::read(names, line, &[]).is_some_and(|r| r.is_ok_and(|s| s.dials.all.iter().all(|d| d.name.len() == 1))) }

impl Graph {
    fn new_check(names: &Names, line: &str) -> bool {
        read(names, line).is_ok_and(|r| {
            let first: &[&str] = match r.kind {
                Kind::Height => &["x"],
                Kind::Path(_) => &["t"],
                Kind::Field(_) => &["x", "y"],
            };
            // A word nobody knows is more likely a slip than a slider.
            let all: Vec<&str> = first.iter().copied().chain(r.letters.iter().map(String::as_str)).collect();
            r.letters.iter().all(|l| l.len() == 1) && Quick::of(names, &r.node, &all, names.angle).is_ok()
        })
    }
}

enum Kind {
    Height,
    /// What goes up; what goes across is the node.
    Path(Node),
    Field(Option<Compare>),
}

struct Read {
    text: String,
    node: Node,
    kind: Kind,
    /// Unknown letters: these get sliders.
    letters: Vec<String>,
    angle: bool,
}

/// `ax^2` is a times x^2, when nobody has said what `ax` is.
pub fn apart(names: &Names, n: &Node) -> Result<Node, CalcError> {
    let split = |w: &str| w.len() > 1 && w.len() < 4 && names.known(w) == Known::No && w.bytes().all(|b| b.is_ascii_lowercase()) && matches!(w.as_bytes()[w.len() - 1], b'x' | b'y' | b't');
    let product = |w: &str, last: Node| w[..w.len() - 1].chars().rev().fold(last, |r, c| Node::Bin(Op::Mul, alloc::boxed::Box::new(Node::Name(c.into())), alloc::boxed::Box::new(r)));
    let end = |w: &str| Node::Name(w[w.len() - 1..].into());
    match n {
        Node::Name(w) if split(w) => Ok(product(w, end(w))),
        Node::Bin(Op::Pow, a, b) => match &**a {
            Node::Name(w) if split(w) => Ok(product(w, Node::Bin(Op::Pow, alloc::boxed::Box::new(end(w)), alloc::boxed::Box::new(apart(names, b)?)))),
            _ => n.map(&mut |n| apart(names, n)),
        },
        _ => n.map(&mut |n| apart(names, n)),
    }
}

fn read(names: &Names, line: &str) -> Result<Read, CalcError> {
    let less = |a: Node, b: Node| match b {
        Node::Num(r) if r.is_zero() => a,
        b => Node::Bin(Op::Sub, alloc::boxed::Box::new(a), alloc::boxed::Box::new(b)),
    };
    let none = || CalcError::Domain("Type a formula with x in it first");
    // The name of a function is enough.
    let whole = names.functions.iter().find(|f| f.name == line.trim());
    let parsed = match whole {
        Some(f) if f.params.len() == 1 => Line::Sum(Node::Call(f.name.clone(), alloc::vec![Node::Name("x".into())])),
        _ => crate::expr::parse(line, &|w| letters_only(names, w))?,
    };
    let times = |r: &Node, f: Func| Node::Bin(Op::Mul, alloc::boxed::Box::new(r.clone()), alloc::boxed::Box::new(Node::Fun(f, alloc::boxed::Box::new(Node::Name("t".into())))));
    let mut text = None;
    let (kind, node) = match parsed {
        Line::Sum(Node::Compare(c, a, b)) => {
            let (a, b) = (apart(names, &a)?, apart(names, &b)?);
            text = Some(Node::Compare(c, alloc::boxed::Box::new(a.clone()), alloc::boxed::Box::new(b.clone())).text());
            // Always "this side is less".
            match c {
                Compare::Less | Compare::Most => (Kind::Field(Some(c)), less(a, b)),
                Compare::More => (Kind::Field(Some(Compare::Less)), less(b, a)),
                Compare::Least => (Kind::Field(Some(Compare::Most)), less(b, a)),
                Compare::Same => (Kind::Field(None), less(a, b)),
                Compare::Differ => return Err(none()),
            }
        }
        // Several at once: inside is where it is so, and that is worth 1.
        Line::Sum(n) if n.is_question() => {
            let n = apart(names, &n)?;
            text = Some(n.text());
            (Kind::Field(Some(Compare::Most)), less(Node::Num(crate::big::Rat::ratio(1, 2)), n))
        }
        Line::Sum(Node::Grid(1, two)) if two.len() == 2 => {
            let two = [apart(names, &two[0])?, apart(names, &two[1])?];
            text = Some(Node::Grid(1, two.to_vec()).text());
            let [a, b] = two;
            (Kind::Path(b), a)
        }
        Line::Name(r, n) if r == "r" => {
            let n = apart(names, &n)?;
            if !n.has("t") {
                return Err(CalcError::Domain("r goes by the angle t, as in r=1+cos(t)"));
            }
            text = Some(format!("r={}", n.text()));
            (Kind::Path(times(&n, Func::Sin)), times(&n, Func::Cos))
        }
        Line::Sum(n) => (Kind::Height, apart(names, &n)?),
        Line::Name(y, n) if y == "y" && !n.has("y") => (Kind::Height, apart(names, &n)?),
        Line::Name(x, n) if x == "x" || x == "y" => {
            let n = apart(names, &n)?;
            text = Some(format!("{x}={}", n.text()));
            (Kind::Field(None), less(Node::Name(x), n))
        }
        Line::Function(_, params, body) if params == ["x"] => (Kind::Height, body),
        Line::Equation(a, b) => {
            let (a, b) = (apart(names, &a)?, apart(names, &b)?);
            if a.has("y") || b.has("y") {
                text = Some(format!("{}={}", a.text(), b.text()));
                (Kind::Field(None), less(a, b))
            } else {
                // Of x alone: where its two sides differ by nothing.
                (Kind::Height, less(a, b))
            }
        }
        _ => return Err(none()),
    };
    let own: &[&str] = match kind {
        Kind::Height => &["x"],
        Kind::Path(_) => &["t"],
        Kind::Field(_) => &["x", "y"],
    };
    if let Some(n) = own.iter().find(|n| names.known(n) != Known::No) {
        return Err(CalcError::Say(format!("{n} has a value: forget it first")));
    }
    let mut letters = Vec::new();
    node.names(&mut letters);
    if let Kind::Path(up) = &kind {
        up.names(&mut letters);
    }
    // Of x and y with nothing to compare them to: not a curve.
    if !letters.iter().any(|l| own.contains(&l.as_str())) || (matches!(kind, Kind::Height) && letters.iter().any(|l| l == "y")) {
        return Err(none());
    }
    letters.retain(|l| !own.contains(&l.as_str()) && names.known(l) == Known::No && l != "ans");
    let angle = {
        let keep: Vec<&str> = own.iter().copied().chain(letters.iter().map(String::as_str)).collect();
        let turns = |n: &Node| crate::calculus::expand_all(names, n, &keep, 0).is_ok_and(|n| n.has_angle());
        turns(&node) || matches!(&kind, Kind::Path(up) if turns(up))
    };
    Ok(Read { text: text.unwrap_or_else(|| node.text()), node, kind, letters, angle })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(lines: &[&str], angle: AngleMode) -> Graph {
        let names = Names { angle, ..Names::default() };
        Graph::new(&names, &lines.iter().map(|l| String::from(*l)).collect::<Vec<_>>(), &[]).unwrap()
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
        for (l, yes) in [("x^2", true), ("a x", true), ("f", true), ("f(x)+1", true), ("y=2x", true), ("x^2=2", true), ("2+2", false), ("x*b", true), ("x+foo", false), ("r=2t", true), ("2x+3y<6", true), ("x+y", true), ("ncr(x,2)", false), ("", false)] {
            assert_eq!(can_plot(&n, l), yes, "{l}");
        }
        assert_eq!(step(20.0), 2.0);
        assert_eq!(step(720.0), 100.0);
    }

    #[test]
    fn a_circle_is_round_and_walked() {
        let mut g = graph(&["x^2+y^2=25"], RAD);
        let c = &g.curves()[0];
        assert!(c.pieces.len() > 100);
        for p in &c.pieces {
            assert!((p[0].hypot(p[1]) - 5.0).abs() < 0.01, "{p:?}");
        }
        assert_eq!(g.y().abs(), 5.0);
        let up = g.y();
        g.next_curve(if up > 0.0 { 1 } else { -1 });
        assert_eq!(g.y(), -up, "down to the other side");
        g.stop_at(3.0);
        assert!((g.y().abs() - 4.0).abs() < 1e-9);
        g.slope();
        assert_eq!(g.said(), if g.y() > 0.0 { "Slope -0.75 here" } else { "Slope 0.75 here" });
        let mut g = graph(&["x^2+y^2=25", "x+1"], RAD);
        g.to_crossing();
        assert_eq!(g.said(), "They meet at x = 3, y = 4");
    }

    #[test]
    fn shapes_of_every_kind() {
        // Four petals, once round.
        let g = graph(&["r=cos(2t)"], AngleMode::Degrees);
        assert!(g.curves()[0].path.iter().all(|p| p.0.hypot(p.1) <= 1.0 + 1e-12));
        // A curve that needs three turns to close.
        let g = graph(&["[cos(t)+cos(t/3),sin(t)]"], RAD);
        let p = &g.curves()[0].path;
        assert!((p[0].0 - p[p.len() - 1].0).abs() < 1e-9 && g.window().right > 1.9);
        // Inside is shaded, outside is not.
        let g = graph(&["x^2+y^2<=9"], RAD);
        let c = &g.curves()[0];
        let part = c.inside.iter().filter(|v| **v).count() as f64 / c.inside.len() as f64;
        let w = g.window();
        assert!((part - 9.0 * core::f64::consts::PI / ((w.right - w.left) * (w.high - w.low))).abs() < 0.02, "{part}");
        assert!(!c.is_open() && graph(&["y>x^2"], RAD).curves()[0].is_open());
        let g = graph(&["1<x^2+y^2<4"], RAD);
        assert!(!g.curves()[0].inside.is_empty());
        // 1/x never crosses its own pole.
        let g = graph(&["y*x=1"], RAD);
        assert!(g.curves()[0].pieces.iter().all(|p| (p[0] * p[1] - 1.0).abs() < 0.3));
        let g = graph(&["x=3"], RAD);
        assert!(g.curves()[0].pieces.iter().all(|p| (p[0] - 3.0).abs() < 1e-9));
    }

    #[test]
    fn letters_turn_into_sliders() {
        let mut g = graph(&["ax^2+bx+c"], RAD);
        assert_eq!(g.dials.all.iter().map(|s| s.name.as_str()).collect::<String>(), "abc");
        assert_eq!(g.y(), 1.0);
        g.next_slider();
        g.next_slider();
        for _ in 0..13 {
            g.slide(-1.0);
        }
        assert_eq!((g.y(), g.said()), (-0.3, "a = 1  b = 1  [c = -0.3]".into()));
        g.toggle_play();
        for _ in 0..500 {
            g.tick();
            assert!((-5.0..=5.0).contains(&g.dials.all[2].value));
        }
    }
}
