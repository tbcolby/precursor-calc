//! Surfaces and curves in space, turned with the arrows. The picture is made
//! here, one bit a dot, from the back to the front, so what is behind is covered.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::calculus::{expand_all, Quick};
use crate::eval::Names;
use crate::expr::{Known, Line, Node};
use crate::functions::{AngleMode, CalcError};
use crate::graph::{apart, letters_only, Dials, Slider};
use crate::stats::brief;

/// Corners along each side of a surface.
const SIDE: usize = 31;
/// Points along a curve.
const LONG: usize = 480;

#[derive(Clone, Debug)]
enum Form {
    /// `z = f(x, y)`
    Height(Quick),
    /// `[x, y, z]`, each going by `t`.
    Curve([Quick; 3], f64, f64),
    /// `[x, y, z]`, each going by `u` and `v`.
    Sheet([Quick; 3], f64, f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Light,
    Net,
    Bands,
}

#[derive(Clone, Debug)]
pub struct Solid {
    pub text: String,
    open: Form,
    form: Form,
    pub dials: Dials,
    /// How far x and y go each way, or how close a shape is looked at.
    reach: f64,
    /// Round and up, in degrees.
    round: f32,
    up: f32,
    pub look: Look,
    /// In the box from -1 to 1, a row at a time; not a number where there is nothing.
    points: Vec<[f32; 3]>,
    /// The middle and half the height of what is shown.
    z: (f64, f64),
    /// Where the cross is.
    at: (f64, f64),
    said: String,
    pub spinning: bool,
}

/// One bit a dot, 32 to a word, lowest bit first.
#[derive(Clone, Debug)]
pub struct Picture {
    pub w: usize,
    pub h: usize,
    stride: usize,
    bits: Vec<u32>,
}

impl Picture {
    pub(crate) fn new(w: usize, h: usize) -> Picture {
        let stride = w.div_ceil(32);
        Picture { w, h, stride, bits: alloc::vec![0; stride * h] }
    }

    pub fn get(&self, x: usize, y: usize) -> bool { self.bits[y * self.stride + x / 32] >> (x % 32) & 1 == 1 }

    /// From `a` to `b` in one row, both included, all light or all dark.
    pub(crate) fn span(&mut self, y: i32, a: i32, b: i32, dark: bool) {
        if y < 0 || y >= self.h as i32 || b < 0 || a >= self.w as i32 || a > b {
            return;
        }
        let (a, b) = (a.max(0) as usize, (b as usize).min(self.w - 1));
        let row = y as usize * self.stride;
        for w in a / 32..=b / 32 {
            let low = if w == a / 32 { !0u32 << (a % 32) } else { !0 };
            let high = if w == b / 32 { !0u32 >> (31 - b % 32) } else { !0 };
            if dark { self.bits[row + w] |= low & high } else { self.bits[row + w] &= !(low & high) }
        }
    }

    fn line(&mut self, a: (i32, i32), b: (i32, i32), thick: i32) {
        let k = (b.0 - a.0).abs().max((b.1 - a.1).abs()).max(1);
        if k > 4000 {
            return;
        }
        for i in 0..=k {
            let (x, y) = (a.0 + (b.0 - a.0) * i / k, a.1 + (b.1 - a.1) * i / k);
            for t in 0..thick {
                self.span(y + t, x, x + thick - 1, true);
            }
        }
    }

    /// A thin line, cut off at the edges however far it goes on.
    pub(crate) fn line_cut(&mut self, a: (i32, i32), b: (i32, i32)) {
        let (dx, dy) = ((b.0 - a.0) as f64, (b.1 - a.1) as f64);
        let (mut from, mut to) = (0.0f64, 1.0f64);
        for (p, q) in [(-dx, a.0 as f64), (dx, self.w as f64 - 1.0 - a.0 as f64), (-dy, a.1 as f64), (dy, self.h as f64 - 1.0 - a.1 as f64)] {
            if p == 0.0 {
                if q < 0.0 {
                    return;
                }
            } else if p < 0.0 {
                from = from.max(q / p);
            } else {
                to = to.min(q / p);
            }
        }
        if from <= to {
            let at = |t: f64| ((a.0 as f64 + dx * t).round() as i32, (a.1 as f64 + dy * t).round() as i32);
            self.line(at(from), at(to), 1);
        }
    }

    /// A ring, or a disc.
    pub(crate) fn round(&mut self, x: i32, y: i32, r: i32, full: bool) {
        let half = |d: i32| ((r * r + r - d * d).max(0) as f64).sqrt() as i32;
        for d in -r..=r {
            if (0..self.h as i32).contains(&(y + d)) {
                let (w, next) = (half(d), if d.abs() == r { 0 } else { half(d.abs() + 1) });
                if full {
                    self.span(y + d, x - w, x + w, true);
                } else {
                    // As far in as the next row begins, so that there are no gaps.
                    let inner = if d.abs() == r { 0 } else { (next + 1).min(w) };
                    self.span(y + d, x - w, x - inner, true);
                    self.span(y + d, x + inner, x + w, true);
                }
            }
        }
    }

    /// Dark enough for `level` of 8, in lines across like an old engraving.
    fn triangle(&mut self, mut p: [(i32, i32); 3], level: u8) {
        const ORDER: [u8; 8] = [0, 4, 2, 6, 1, 5, 3, 7];
        p.sort_unstable_by_key(|v| v.1);
        let [a, b, c] = p;
        let edge = |p: (i32, i32), q: (i32, i32), y: i32| if q.1 == p.1 { p.0 } else { p.0 + (q.0 - p.0) * (y - p.1) / (q.1 - p.1) };
        for y in a.1.max(0)..=c.1.min(self.h as i32 - 1) {
            let far = edge(a, c, y);
            let near = if y < b.1 { edge(a, b, y) } else { edge(b, c, y) };
            let dark = ORDER[y as usize % 8] < level;
            // A flat top or bottom is as wide as its two corners.
            let (l, r) = if y == b.1 { (far.min(near).min(b.0), far.max(near).max(b.0)) } else { (far.min(near), far.max(near)) };
            self.span(y, l, r, dark);
        }
    }

    /// Every run of dark dots: row, first, last.
    pub fn runs(&self) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
        (0..self.h).flat_map(move |y| {
            let mut x = 0;
            core::iter::from_fn(move || {
                while x < self.w && !self.get(x, y) {
                    // Whole empty words at a time.
                    x += if x % 32 == 0 && self.bits[y * self.stride + x / 32] == 0 { 32 } else { 1 };
                }
                if x >= self.w {
                    return None;
                }
                let a = x;
                while x < self.w && self.get(x, y) {
                    x += 1;
                }
                Some((y, a, x - 1))
            })
        })
    }
}

impl Solid {
    /// `None` if the line is about something flat.
    pub fn read(names: &Names, line: &str, set: &[Slider]) -> Option<Result<Solid, CalcError>> {
        let whole = names.functions.iter().find(|f| f.name == line.trim() && f.params.len() == 2);
        let parsed = match whole {
            Some(f) => Line::Sum(Node::Call(f.name.clone(), alloc::vec![Node::Name("x".into()), Node::Name("y".into())])),
            None => crate::expr::parse(line, &|w| letters_only(names, w)).ok()?,
        };
        let mut said_z = false;
        let node = match parsed {
            Line::Sum(n) if !n.is_question() => n,
            Line::Name(z, n) if z == "z" => {
                said_z = true;
                n
            }
            Line::Function(_, params, body) if params == ["x", "y"] => body,
            _ => return None,
        };
        let node = apart(names, &node).ok()?;
        let (parts, own): (Vec<Node>, &[&str]) = match &node {
            Node::Grid(1, three) if three.len() == 3 => {
                if node.has("u") || node.has("v") {
                    (three.clone(), &["u", "v"])
                } else if node.has("t") {
                    (three.clone(), &["t"])
                } else {
                    return None;
                }
            }
            Node::Grid(..) => return None,
            n if said_z || n.has("y") => (alloc::vec![node.clone()], &["x", "y"]),
            _ => return None,
        };
        Some(Solid::build(names, node.text(), said_z, parts, own, set))
    }

    fn build(names: &Names, text: String, said_z: bool, parts: Vec<Node>, own: &[&str], set: &[Slider]) -> Result<Solid, CalcError> {
        if let Some(n) = own.iter().find(|n| names.known(n) != Known::No) {
            return Err(CalcError::Say(format!("{n} has a value: forget it first")));
        }
        let mut letters = Vec::new();
        parts.iter().for_each(|p| p.names(&mut letters));
        letters.retain(|l| !own.contains(&l.as_str()) && names.known(l) == Known::No && l != "ans");
        let dials = Dials::new(letters, set)?;
        let all: Vec<&str> = own.iter().copied().chain(dials.all.iter().map(|s| s.name.as_str())).collect();
        let mut quick = parts.iter().map(|p| Quick::of(names, p, &all, names.angle)).collect::<Result<Vec<_>, _>>()?;
        let angle = parts.iter().any(|p| expand_all(names, p, &all, 0).is_ok_and(|n| n.has_angle()));
        let turn = match names.angle {
            AngleMode::Degrees => 360.0,
            AngleMode::Radians => 2.0 * core::f64::consts::PI,
            AngleMode::Gradians => 400.0,
        };
        let (open, reach) = if quick.len() == 1 {
            (Form::Height(quick.swap_remove(0)), if !angle { 3.0 } else if names.angle == AngleMode::Radians { 6.0 } else { turn })
        } else {
            let three: [Quick; 3] = quick.try_into().map_err(|_| CalcError::Syntax)?;
            let form = if own.len() == 1 {
                let now = dials.values();
                let at = |t: f64| three.each_ref().map(|q| q.with(1, &now).at(t));
                let closes = (1..=12).find(|k| (0..5).all(|i| {
                    let t = turn * i as f64 * 0.137;
                    at(t).iter().zip(at(t + turn * *k as f64)).all(|(a, b)| (a - b).abs() < 1e-9 * (a.abs() + 1.0))
                }));
                let (a, b) = if !angle { (-5.0, 5.0) } else { (0.0, turn * closes.unwrap_or(4) as f64) };
                Form::Curve(three, a, b)
            } else {
                // Once round for what is an angle; -1 to 1 for what isn't.
                let round = |x: &str| {
                    fn inside(n: &Node, x: &str) -> bool {
                        (matches!(n, Node::Fun(..)) && n.has_angle() && n.has(x)) || n.parts().iter().any(|p| inside(p, x))
                    }
                    if parts.iter().any(|p| inside(p, x)) { turn } else { 0.0 }
                };
                Form::Sheet(three, round("u"), round("v"))
            };
            (form, 1.0)
        };
        let text = if said_z { format!("z={text}") } else { text };
        let mut s = Solid { text, form: open.clone(), open, dials, reach, round: 30.0, up: 30.0, look: Look::Light, points: Vec::new(), z: (0.0, 1.0), at: (0.0, 0.0), said: String::new(), spinning: false };
        s.set();
        if s.points.iter().all(|p| p[2].is_nan()) {
            return Err(CalcError::Domain("There is nothing to see from here"));
        }
        Ok(s)
    }

    pub fn is_height(&self) -> bool { matches!(self.form, Form::Height(_)) }

    pub fn is_curve(&self) -> bool { matches!(self.form, Form::Curve(..)) }

    /// Put the letters' values in and work every point out.
    fn set(&mut self) {
        let v = self.dials.values();
        let three = |q: &[Quick; 3], n: usize| q.each_ref().map(|q| q.with(n, &v));
        self.form = match &self.open {
            Form::Height(q) => Form::Height(q.with(2, &v)),
            Form::Curve(q, a, b) => Form::Curve(three(q, 1), *a, *b),
            Form::Sheet(q, u, w) => Form::Sheet(three(q, 2), *u, *w),
        };
        let along = |i: usize, n: usize| i as f64 / (n - 1) as f64;
        // From 0 round to `turn`, or from -1 to 1.
        let run = |turn: f64, k: f64| if turn > 0.0 { turn * k } else { 2.0 * k - 1.0 };
        let raw: Vec<[f64; 3]> = match &self.form {
            Form::Height(q) => (0..SIDE * SIDE)
                .map(|i| [2.0 * along(i % SIDE, SIDE) - 1.0, 2.0 * along(i / SIDE, SIDE) - 1.0])
                .map(|[x, y]| [x, y, q.at_all(&[x * self.reach, y * self.reach])])
                .collect(),
            Form::Curve(q, a, b) => (0..LONG).map(|i| a + (b - a) * along(i, LONG)).map(|t| q.each_ref().map(|q| q.at(t))).collect(),
            Form::Sheet(q, u, v) => (0..SIDE * SIDE).map(|i| [run(*u, along(i % SIDE, SIDE)), run(*v, along(i / SIDE, SIDE))]).map(|p| q.each_ref().map(|q| q.at_all(&p))).collect(),
        };
        let ends = |k: usize| {
            let mut v: Vec<f64> = raw.iter().map(|p| p[k]).filter(|v| v.is_finite()).collect();
            if v.is_empty() {
                return (0.0, 1.0);
            }
            v.sort_unstable_by(f64::total_cmp);
            let (n, low) = (v.len() - 1, v.len() / 25);
            // A pole would flatten everything else.
            let (a, b) = if v[n] - v[0] > 6.0 * (v[n - low] - v[low]) && v[n - low] > v[low] { (v[low], v[n - low]) } else { (v[0], v[n]) };
            ((a + b) / 2.0, (b - a) / 2.0)
        };
        let is_height = matches!(self.form, Form::Height(_));
        let (mid, half) = if is_height {
            let (m, h) = ends(2);
            self.z = (m, if h > 0.0 { h } else { 1.0 });
            ([0.0, 0.0, m], [1.0, 1.0, self.z.1 / 0.75])
        } else {
            let e = [ends(0), ends(1), ends(2)];
            let h = e.iter().map(|e| e.1).fold(1e-300, f64::max) / self.reach;
            self.z = e[2];
            (e.map(|e| e.0), [h; 3])
        };
        self.points = raw.iter().map(|p| {
            if p.iter().any(|v| !v.is_finite()) {
                return [f32::NAN; 3];
            }
            let v = [0, 1, 2].map(|k| ((p[k] - mid[k]) / half[k]) as f32);
            if is_height { [v[0], v[1], v[2].clamp(-0.8, 0.8)] } else { v }
        }).collect();
    }

    /// Turn it, in degrees.
    pub fn turn(&mut self, round: i32, up: i32) {
        self.round = (self.round + round as f32).rem_euclid(360.0);
        self.up = (self.up + up as f32).clamp(-90.0, 90.0);
        self.said.clear();
    }

    pub fn from_above(&mut self) { (self.round, self.up) = if self.up < 90.0 { (0.0, 90.0) } else { (30.0, 30.0) } }

    pub fn next_look(&mut self) {
        self.look = match self.look {
            Look::Light => Look::Net,
            Look::Net => Look::Bands,
            Look::Bands => Look::Light,
        }
    }

    pub fn zoom(&mut self, by: f64) {
        let r = if self.is_height() { self.reach * by } else { self.reach / by };
        let fine = if self.is_height() { (1e-6..1e6).contains(&r) } else { (0.2..8.0).contains(&r) };
        if fine {
            self.reach = r;
            self.at = (self.at.0.clamp(-r, r), self.at.1.clamp(-r, r));
            self.said.clear();
            self.set();
        }
    }

    pub fn slide(&mut self, tenths: f64) {
        match self.dials.slide(tenths) {
            Ok(()) => {
                self.said.clear();
                self.set();
            }
            Err(e) => self.said = e.into(),
        }
    }

    pub fn tick(&mut self) {
        if self.spinning {
            self.turn(4, 0);
        }
    }

    /// The cross, in steps of a thirtieth.
    pub fn go(&mut self, x: i32, y: i32) {
        let by = self.reach / 15.0;
        let step = |v: f64, k: i32| ((v / by).round() + k as f64).clamp(-15.0, 15.0) * by;
        self.at = (step(self.at.0, x), step(self.at.1, y));
        self.said.clear();
    }

    fn height(&self, x: f64, y: f64) -> f64 { if let Form::Height(q) = &self.form { q.at_all(&[x, y]) } else { f64::NAN } }

    pub fn place(&self) -> String {
        if self.is_height() {
            let z = self.height(self.at.0, self.at.1);
            format!("x {}  y {}  z {}", brief(self.at.0), brief(self.at.1), if z.is_finite() { brief(z) } else { "none".into() })
        } else {
            format!("Turned {:.0}, seen from {:.0} up", self.round, self.up)
        }
    }

    pub fn said(&self) -> String {
        if !self.said.is_empty() {
            self.said.clone()
        } else if !self.dials.all.is_empty() {
            self.dials.text()
        } else if self.is_height() {
            format!("x and y from {} to {}, z from {} to {}", brief(-self.reach), brief(self.reach), brief(self.z.0 - self.z.1), brief(self.z.0 + self.z.1))
        } else {
            String::new()
        }
    }

    /// To the highest or lowest place in view.
    pub fn to_top(&mut self, highest: bool) {
        let s = if highest { 1.0 } else { -1.0 };
        let r = self.reach;
        let f = |x: f64, y: f64| if x.abs() > r * (1.0 + 1e-12) || y.abs() > r * (1.0 + 1e-12) { f64::NEG_INFINITY } else { Some(s * self.height(x, y)).filter(|v| v.is_finite()).unwrap_or(f64::NEG_INFINITY) };
        let mut best = (f64::NEG_INFINITY, 0.0, 0.0);
        for i in 0..SIDE * SIDE {
            let (x, y) = ((2.0 * (i % SIDE) as f64 / (SIDE - 1) as f64 - 1.0) * r, (2.0 * (i / SIDE) as f64 / (SIDE - 1) as f64 - 1.0) * r);
            let v = f(x, y);
            if v > best.0 {
                best = (v, x, y);
            }
        }
        if best.0 == f64::NEG_INFINITY {
            self.said = "That works on z = surfaces".into();
            return;
        }
        // Uphill in smaller and smaller steps.
        let mut by = r / 15.0;
        while by > r * 1e-10 {
            let next = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)].map(|(a, b)| (best.1 + a as f64 * by, best.2 + b as f64 * by)).map(|(x, y)| (f(x, y), x, y));
            match next.into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).filter(|n| n.0 > best.0) {
                Some(n) => best = n,
                None => by /= 2.0,
            }
        }
        // A flat top is only found to half the digits, so show no more than are sure.
        let neat = |v: f64| { let k = 10f64.powf((1e5 / r).log10().floor()); let n = (v * k).round() / k; if n.abs() < r * 1e-9 { 0.0 } else { n } };
        let (x, y) = (neat(best.1), neat(best.2));
        self.at = if f(x, y) >= best.0 - 1e-9 * best.0.abs().max(1e-9) { (x, y) } else { (best.1, best.2) };
        let edge = self.at.0.abs() > r * 0.9999 || self.at.1.abs() > r * 0.9999;
        self.said = format!("{}{}: z = {}", if highest { "Highest" } else { "Lowest" }, if edge { " in view, at the edge" } else { " here" }, brief(s * best.0));
    }

    /// What lies between the surface and nothing, over the square in view.
    pub fn volume(&mut self) {
        // Simpson's rule both ways, twice as fine the second time.
        let add = |n: usize| {
            let k = |i: usize| if i == 0 || i == n { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 };
            let at = |i: usize| (2.0 * i as f64 / n as f64 - 1.0) * self.reach;
            let h = 2.0 * self.reach / n as f64 / 3.0;
            (0..=n).map(|i| (0..=n).map(|j| k(j) * self.height(at(j), at(i))).sum::<f64>() * k(i)).sum::<f64>() * h * h
        };
        let (rough, fine) = (add(16), add(32));
        let v = fine + (fine - rough) / 15.0;
        self.said = if !v.is_finite() {
            "It has holes or edges here, so no volume".into()
        } else if (fine - rough).abs() > 0.02 * fine.abs().max(self.z.1 * self.reach * self.reach * 0.01) {
            format!("Volume roughly {}", crate::format::format_decimal(format!("{v:.1e}").parse().unwrap_or(v)))
        } else {
            format!("Volume {} over this square", brief(if v.abs() < 1e-9 * self.reach * self.reach * self.z.1 { 0.0 } else { v }))
        };
    }

    /// From the box to the picture: across, down, and how far away.
    fn eye(&self, w: usize, h: usize) -> impl Fn([f32; 3]) -> (i32, i32, f32) {
        let ((sa, ca), (se, ce)) = (self.round.to_radians().sin_cos(), self.up.to_radians().sin_cos());
        let (cx, cy, size) = (w as f32 / 2.0, h as f32 / 2.0, w as f32 * if self.is_height() { 0.36 } else { 0.42 });
        move |[x, y, z]| {
            let (across, deep) = (x * ca - y * sa, x * sa + y * ca);
            let (high, far) = (z * ce + deep * se, deep * ce - z * se);
            let s = size * 4.0 / (4.0 + far).max(0.5);
            ((cx + across * s) as i32, (cy - high * s) as i32, far)
        }
    }

    pub fn picture(&self, w: usize, h: usize) -> Picture {
        let mut pic = Picture::new(w, h);
        let eye = self.eye(w, h);
        // The floor, and what is behind goes first.
        let low = -0.8;
        if self.is_height() {
            let c = [[-1.0, -1.0, low], [1.0, -1.0, low], [1.0, 1.0, low], [-1.0, 1.0, low]].map(&eye);
            for i in 0..4 {
                pic.line((c[i].0, c[i].1), (c[(i + 1) % 4].0, c[(i + 1) % 4].1), 1);
            }
        }
        let seen: Vec<(i32, i32, f32)> = self.points.iter().map(|p| if p[2].is_nan() { (0, 0, f32::NAN) } else { eye(*p) }).collect();
        if self.is_curve() {
            // The nearer half is thicker.
            for p in seen.windows(2).filter(|p| !p[0].2.is_nan() && !p[1].2.is_nan()) {
                pic.line((p[0].0, p[0].1), (p[1].0, p[1].1), if p[0].2 < 0.0 { 2 } else { 1 });
            }
            return pic;
        }
        let mut faces: Vec<(i32, u16)> = Vec::with_capacity((SIDE - 1) * (SIDE - 1));
        for r in 0..SIDE - 1 {
            for c in 0..SIDE - 1 {
                let i = r * SIDE + c;
                let far = seen[i].2 + seen[i + 1].2 + seen[i + SIDE].2 + seen[i + SIDE + 1].2;
                if !far.is_nan() {
                    faces.push((-(far * 4096.0) as i32, i as u16));
                }
            }
        }
        faces.sort_unstable();
        let ((sa, ca), (se, ce)) = (self.round.to_radians().sin_cos(), self.up.to_radians().sin_cos());
        let mut cover = Picture::new(w, h);
        for (_, i) in faces {
            let i = i as usize;
            let k = [i, i + 1, i + SIDE + 1, i + SIDE];
            let p = k.map(|k| self.points[k]);
            let q = k.map(|k| (seen[k].0, seen[k].1));
            let level = match self.look {
                Look::Net => 0,
                Look::Bands => {
                    let z = p.iter().map(|p| p[2]).sum::<f32>() / 4.0;
                    // Eight layers, dark at the bottom.
                    let span = if self.is_height() { 0.76 } else { (self.z.1 as f32 / self.z.1.max(1e-9) as f32) * self.reach as f32 };
                    7 - (((z / span + 1.0) * 4.0) as i32).clamp(0, 7) as u8
                }
                Look::Light => {
                    let d = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
                    let (a, b) = (d(p[2], p[0]), d(p[3], p[1]));
                    let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
                    // As the eye has it: across, up, towards.
                    let deep = n[0] * sa + n[1] * ca;
                    let v = [n[0] * ca - n[1] * sa, n[2] * ce + deep * se, n[2] * se - deep * ce];
                    let long = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
                    let side = if v[2] < 0.0 { -1.0 } else { 1.0 };
                    // From over the left shoulder.
                    let light = side * (v[0] * -0.5 + v[1] * 0.6 + v[2] * 0.62) / long;
                    7 - ((light.max(0.0) * 8.0) as i32).clamp(0, 7) as u8
                }
            };
            pic.triangle([q[0], q[1], q[2]], level);
            pic.triangle([q[0], q[2], q[3]], level);
            cover.triangle([q[0], q[1], q[2]], 8);
            cover.triangle([q[0], q[2], q[3]], 8);
            // Every other line of the net is enough.
            if self.look != Look::Light {
                let (r, c) = (i / SIDE, i % SIDE);
                for (a, b, on) in [(0, 1, r % 2 == 0), (3, 2, r % 2 == 1), (0, 3, c % 2 == 0), (1, 2, c % 2 == 1)] {
                    if on {
                        pic.line(q[a], q[b], 1);
                    }
                }
            }
        }
        // A line round the outside, so that the bright side has an edge.
        for y in 1..h - 1 {
            let row = |y: usize| &cover.bits[y * cover.stride..(y + 1) * cover.stride];
            let (above, here, below) = (row(y - 1), row(y), row(y + 1));
            for i in 0..cover.stride {
                let k = here[i];
                let left = k << 1 | if i > 0 { here[i - 1] >> 31 } else { 0 };
                let right = k >> 1 | here.get(i + 1).map_or(0, |n| n << 31);
                pic.bits[y * pic.stride + i] |= k & !(left & right & above[i] & below[i]);
            }
        }
        pic
    }

    /// Where the cross is in the picture, and the ends of the floor with their letters.
    pub fn marks(&self, w: usize, h: usize) -> Marks {
        if !self.is_height() {
            return (None, Vec::new());
        }
        let eye = self.eye(w, h);
        let z = self.height(self.at.0, self.at.1);
        let cross = z.is_finite().then(|| eye([(self.at.0 / self.reach) as f32, (self.at.1 / self.reach) as f32, (((z - self.z.0) / self.z.1 * 0.75) as f32).clamp(-0.8, 0.8)]));
        let ends = [([1.12, 0.0, -0.8], "x"), ([0.0, 1.12, -0.8], "y")].map(|(p, n)| { let e = eye(p); (e.0, e.1, n) });
        (cross.map(|c| (c.0, c.1)), ends.to_vec())
    }
}

/// The cross, and names with their places.
pub type Marks = (Option<(i32, i32)>, Vec<(i32, i32, &'static str)>);

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(line: &str) -> Solid { Solid::read(&Names { angle: AngleMode::Radians, ..Names::default() }, line, &[]).unwrap().unwrap() }

    #[test]
    fn which_lines_are_solid() {
        let n = Names::default();
        for (l, yes) in [("x^2+y^2", true), ("z=3", true), ("x y", true), ("z=x", true), ("[cos(t),sin(t),t]", true), ("[u,v,u v]", true), ("a x+y", true), ("x^2", false), ("x^2+y^2=4", false), ("y<x", false), ("[1,2,3]", false), ("[cos(t),sin(t)]", false), ("2+2", false), ("", false)] {
            assert_eq!(Solid::read(&n, l, &[]).is_some_and(|r| r.is_ok()), yes, "{l}");
        }
    }

    #[test]
    fn peaks_and_volumes() {
        let mut s = solid("5-(x-1)^2-(y+1/2)^2");
        s.to_top(true);
        assert_eq!(s.place(), "x 1  y -0.5  z 5");
        assert_eq!(s.said(), "Highest here: z = 5");
        s.to_top(false);
        assert!(s.said().contains("at the edge"), "{}", s.said());
        // A bowl over a square: 2 * 6 * the integral of x^2 from -3 to 3.
        let mut s = solid("x^2+y^2");
        s.volume();
        assert_eq!(s.said(), "Volume 216 over this square");
        let mut s = solid("sqrt(4-x^2-y^2)");
        s.volume();
        assert!(s.said().contains("holes"));
    }

    /// Something is drawn from everywhere, inside the picture, and turning right round changes nothing.
    #[test]
    fn seen_from_all_sides() {
        for text in ["x^2-y^2", "sin(x)*cos(y)", "1/(x y)", "sqrt(9-x^2-y^2)", "z=0", "[(3+cos(v))cos(u),(3+cos(v))sin(u),sin(v)]", "[cos(t),sin(t),t/9]", "x^y"] {
            let mut s = solid(text);
            let dark = |s: &Solid| s.picture(320, 390).runs().map(|(_, a, b)| b - a + 1).sum::<usize>();
            let first = s.picture(320, 390).bits;
            for i in 0..36 {
                s.turn(10, if i % 2 == 0 { 40 } else { -40 });
                if i % 5 == 0 {
                    s.next_look();
                }
                let n = dark(&s);
                assert!(n > 150 && n < 320 * 390 * 6 / 10, "{text} {i}: {n}");
            }
            while s.look != Look::Light {
                s.next_look();
            }
            assert!(s.picture(320, 390).bits == first || s.up != 30.0, "{text}");
            for _ in 0..60 {
                s.zoom(0.5);
                s.go(3, -2);
                s.to_top(true);
            }
            assert!(!s.place().is_empty());
        }
    }

    /// What is in front covers what is behind: a ball shows nothing of its far side.
    #[test]
    fn the_front_covers_the_back() {
        let mut s = solid("[cos(u)cos(v),sin(u)cos(v),sin(v)]");
        s.look = Look::Net;
        s.turn(0, -30);
        let p = s.picture(320, 390);
        // Along the middle row, from side to side, a net seen from one side has at most one line for each strip.
        let lines = p.runs().filter(|r| r.0 == 150).count();
        assert!((5..=17).contains(&lines), "{lines}");
    }
}
