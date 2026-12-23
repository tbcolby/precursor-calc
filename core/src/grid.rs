//! Rows and columns of numbers, kept exact when they can be.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::big::Rat;
use crate::eval::Num;
use crate::functions::{CalcError, Op};

/// Enough for a page of data; working out is refused long before this.
pub const MOST_CELLS: usize = 400;
/// The biggest square that is turned upside down or multiplied out.
pub const MOST_SIDE: usize = 12;

#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub rows: usize,
    pub cols: usize,
    pub cells: Vec<Num>,
}

/// What was done to the rows, and how they stood after.
pub type Steps = Vec<(String, String)>;

fn zero() -> Num { Num::Exact(Rat::zero()) }
fn one() -> Num { Num::Exact(Rat::one()) }

impl Grid {
    pub fn new(rows: usize, cols: usize, cells: Vec<Num>) -> Result<Grid, CalcError> {
        if rows == 0 || cols == 0 || cells.len() != rows * cols {
            return Err(CalcError::Domain("The rows aren't the same length"));
        }
        if cells.len() > MOST_CELLS {
            return Err(CalcError::Domain("That is more than 400 numbers"));
        }
        if cells.iter().any(|c| matches!(c, Num::Grid(_))) {
            return Err(CalcError::Domain("A grid can't hold a grid"));
        }
        Ok(Grid { rows, cols, cells })
    }

    pub fn row(cells: Vec<Num>) -> Result<Grid, CalcError> { Grid::new(1, cells.len(), cells) }

    pub fn identity(n: usize) -> Grid { Grid { rows: n, cols: n, cells: (0..n * n).map(|i| if i % (n + 1) == 0 { one() } else { zero() }).collect() } }

    pub fn at(&self, r: usize, c: usize) -> &Num { &self.cells[r * self.cols + c] }

    pub fn is_list(&self) -> bool { self.rows == 1 || self.cols == 1 }

    pub fn map(&self, f: impl FnMut(&Num) -> Result<Num, CalcError>) -> Result<Grid, CalcError> {
        Ok(Grid { cells: self.cells.iter().map(f).collect::<Result<_, _>>()?, ..*self })
    }

    pub fn transpose(&self) -> Grid {
        let cells = (0..self.cols).flat_map(|c| (0..self.rows).map(move |r| (r, c))).map(|(r, c)| self.at(r, c).clone()).collect();
        Grid { rows: self.cols, cols: self.rows, cells }
    }

    pub fn dot(a: &[Num], b: &[Num]) -> Result<Num, CalcError> {
        a.iter().zip(b).try_fold(zero(), |s, (x, y)| Num::op(Op::Add, &s, &Num::op(Op::Mul, x, y)?))
    }

    fn times(&self, o: &Grid) -> Result<Grid, CalcError> {
        if self.cols != o.rows {
            return Err(CalcError::Say(format!("{} by {} times {} by {} doesn't fit", self.rows, self.cols, o.rows, o.cols)));
        }
        if self.rows * self.cols * o.cols > MOST_SIDE * MOST_SIDE * MOST_SIDE {
            return Err(CalcError::Domain("Too big to multiply out"));
        }
        let turned = o.transpose();
        let mut cells = Vec::with_capacity(self.rows * o.cols);
        for r in self.cells.chunks(self.cols) {
            for c in turned.cells.chunks(o.rows) {
                cells.push(Grid::dot(r, c)?);
            }
        }
        Grid::new(self.rows, o.cols, cells)
    }

    fn square(&self) -> Result<usize, CalcError> {
        if self.rows != self.cols {
            Err(CalcError::Domain("That needs as many rows as columns"))
        } else if self.rows > MOST_SIDE {
            Err(CalcError::Domain("At most 12 by 12"))
        } else {
            Ok(self.rows)
        }
    }

    /// Row reduce over the first `lead` columns. Gives the determinant of that
    /// part as it goes, and the columns that have a leading 1.
    fn reduce(&mut self, lead: usize, steps: &mut Steps) -> Result<(Num, Vec<usize>), CalcError> {
        if self.rows > MOST_SIDE || self.cols > 2 * MOST_SIDE {
            return Err(CalcError::Domain("At most 12 by 12"));
        }
        let (mut det, mut pivots) = (one(), Vec::new());
        let biggest = self.cells.iter().map(Num::size).fold(0.0, f64::max);
        for c in 0..lead {
            let at = pivots.len();
            if at == self.rows {
                break;
            }
            // Exact numbers want a simple pivot; rounded ones want a big one.
            let best = (at..self.rows).filter(|&r| self.at(r, c).size() > if self.at(r, c).is_exact() { 0.0 } else { biggest * 1e-13 });
            let best = best.min_by(|&p, &q| self.at(p, c).cost().total_cmp(&self.at(q, c).cost()));
            let Some(p) = best else {
                det = zero();
                for r in at..self.rows {
                    self.cells[r * self.cols + c] = zero();
                }
                continue;
            };
            if p != at {
                for k in 0..self.cols {
                    self.cells.swap(p * self.cols + k, at * self.cols + k);
                }
                det = Num::op(Op::Sub, &zero(), &det)?;
                steps.push((format!("Swap rows {} and {}", at + 1, p + 1), self.lines()));
            }
            let head = self.at(at, c).clone();
            det = Num::op(Op::Mul, &det, &head)?;
            if head != one() {
                for k in c..self.cols {
                    let i = at * self.cols + k;
                    self.cells[i] = Num::op(Op::Div, &self.cells[i], &head)?;
                }
                steps.push((format!("Row {} divided by {}", at + 1, head.short()), self.lines()));
            }
            let mut done = Vec::new();
            for r in (0..self.rows).filter(|r| *r != at) {
                let k = self.at(r, c).clone();
                if k.size() == 0.0 {
                    continue;
                }
                for j in c..self.cols {
                    let less = Num::op(Op::Mul, &k, self.at(at, j))?;
                    let i = r * self.cols + j;
                    self.cells[i] = if j == c { zero() } else { Num::op(Op::Sub, &self.cells[i], &less)? };
                }
                let text = k.short();
                let (word, text) = text.strip_prefix('-').map_or(("minus", text.as_str()), |t| ("plus", t));
                done.push(if text == "1" { format!("Row {} {word} row {}", r + 1, at + 1) } else { format!("Row {} {word} {text} times row {}", r + 1, at + 1) });
            }
            if !done.is_empty() {
                steps.push((done.join("\n"), self.lines()));
            }
            pivots.push(c);
        }
        if pivots.len() < lead {
            det = zero();
        }
        Ok((det, pivots))
    }

    pub fn det(&self, steps: &mut Steps) -> Result<Num, CalcError> {
        let n = self.square()?;
        self.clone().reduce(n, steps).map(|d| d.0)
    }

    /// Reduced row echelon form and the columns that lead.
    pub fn rref(&self, steps: &mut Steps) -> Result<(Grid, Vec<usize>), CalcError> {
        let mut g = self.clone();
        let (_, pivots) = g.reduce(self.cols, steps)?;
        Ok((g, pivots))
    }

    /// The inverse, by reducing it with the identity at its side.
    pub fn inverse(&self, steps: &mut Steps) -> Result<Grid, CalcError> {
        let n = self.square()?;
        let id = Grid::identity(n);
        let cells = (0..n).flat_map(|r| self.cells[r * n..][..n].iter().chain(&id.cells[r * n..][..n]).cloned()).collect();
        let mut both = Grid { rows: n, cols: 2 * n, cells };
        if both.reduce(n, steps)?.1.len() < n {
            return Err(CalcError::Domain("It has no inverse: its determinant is 0"));
        }
        let cells = (0..n).flat_map(|r| both.cells[r * 2 * n + n..][..n].to_vec()).collect();
        Grid::new(n, n, cells)
    }

    pub fn trace(&self) -> Result<Num, CalcError> {
        let n = self.square()?;
        (0..n).try_fold(zero(), |s, i| Num::op(Op::Add, &s, self.at(i, i)))
    }

    /// The characteristic polynomial, constant first (Faddeev and LeVerrier).
    pub fn characteristic(&self) -> Result<Vec<Num>, CalcError> {
        let n = self.square()?;
        let mut out = alloc::vec![one()];
        let mut m = Grid::identity(n);
        for k in 1..=n {
            let am = self.times(&m)?;
            let c = Num::op(Op::Div, &am.trace()?, &Num::Exact(Rat::from(-(k as i64))))?;
            let shift = Grid::identity(n).map(|x| Num::op(Op::Mul, x, &c))?;
            m = am.with(Op::Add, &shift)?;
            out.push(c);
        }
        out.reverse();
        Ok(out)
    }

    /// Whole-number directions that this sends to nothing.
    pub fn null_space(&self) -> Result<Vec<Grid>, CalcError> {
        let (g, pivots) = self.rref(&mut Vec::new())?;
        let mut out = Vec::new();
        for free in (0..self.cols).filter(|c| !pivots.contains(c)) {
            let mut v = alloc::vec![zero(); self.cols];
            v[free] = one();
            for (r, &p) in pivots.iter().enumerate() {
                v[p] = Num::op(Op::Sub, &zero(), g.at(r, free))?;
            }
            // Clear the fractions: (1/2, 1) is the same way as (1, 2).
            for i in 0..v.len() {
                if let Some(b) = v[i].exact().filter(|r| !r.is_whole()).map(|r| r.bottom().clone()) {
                    let b = Num::Exact(Rat::new(false, b, crate::big::Nat::one()).ok_or(CalcError::Overflow)?);
                    v = v.iter().map(|x| Num::op(Op::Mul, x, &b)).collect::<Result<_, _>>()?;
                }
            }
            out.push(Grid::new(self.cols, 1, v)?);
        }
        Ok(out)
    }

    fn with(&self, op: Op, o: &Grid) -> Result<Grid, CalcError> {
        if (self.rows, self.cols) != (o.rows, o.cols) {
            return Err(CalcError::Say(format!("{} by {} and {} by {} don't match", self.rows, self.cols, o.rows, o.cols)));
        }
        let cells = self.cells.iter().zip(&o.cells).map(|(a, b)| Num::op(op, a, b)).collect::<Result<_, _>>()?;
        Ok(Grid { cells, ..*self })
    }

    fn power(&self, k: i64) -> Result<Grid, CalcError> {
        let n = self.square()?;
        let mut base = if k < 0 { self.inverse(&mut Vec::new())? } else { self.clone() };
        let mut left = k.unsigned_abs();
        if left > 10_000 {
            return Err(CalcError::Overflow);
        }
        let mut out = Grid::identity(n);
        while left > 0 {
            if left & 1 == 1 {
                out = out.times(&base)?;
            }
            left >>= 1;
            if left > 0 {
                base = base.times(&base)?;
            }
        }
        Ok(out)
    }

    /// One operation where at least one side is a grid.
    pub fn op(op: Op, a: &Num, b: &Num) -> Result<Num, CalcError> {
        let out = match (a, b) {
            (Num::Grid(x), Num::Grid(y)) => match op {
                Op::Add | Op::Sub => x.with(op, y)?,
                // Two lists side by side: the sum of the products is what is meant.
                Op::Mul if x.is_list() && y.is_list() && x.cells.len() == y.cells.len() && x.cols != y.rows => return Err(CalcError::Domain("Use dot(a,b) or cross(a,b)")),
                Op::Mul => x.times(y)?,
                Op::Div => x.times(&y.inverse(&mut Vec::new())?)?,
                Op::Mod | Op::Pow => return Err(CalcError::Domain("That needs a number on the right")),
            },
            (Num::Grid(x), k) => match op {
                Op::Mul | Op::Div | Op::Mod => x.map(|c| Num::op(op, c, k))?,
                Op::Pow if x.rows == x.cols => x.power(k.exact().and_then(Rat::to_i64).ok_or(CalcError::Domain("Grids take whole powers"))?)?,
                Op::Pow => x.map(|c| Num::op(op, c, k))?,
                Op::Add | Op::Sub if x.is_list() => x.map(|c| Num::op(op, c, k))?,
                Op::Add | Op::Sub => return Err(CalcError::Domain("A number and a grid don't add")),
            },
            (k, Num::Grid(y)) => match op {
                Op::Mul => y.map(|c| Num::op(op, k, c))?,
                Op::Div if y.rows == y.cols => y.inverse(&mut Vec::new())?.map(|c| Num::op(Op::Mul, k, c))?,
                _ if y.is_list() => y.map(|c| Num::op(op, k, c))?,
                _ => return Err(CalcError::Domain("A number and a grid don't add")),
            },
            _ => return Num::op(op, a, b),
        };
        Ok(Num::Grid(alloc::boxed::Box::new(out)))
    }

    /// `[1, 2; 3, 4]`
    pub fn text(&self, cell: impl Fn(&Num) -> String) -> String {
        let rows: Vec<String> = self.cells.chunks(self.cols).map(|r| r.iter().map(&cell).collect::<Vec<_>>().join(", ")).collect();
        format!("[{}]", rows.join("; "))
    }

    /// One line for each row, in columns.
    pub fn lines(&self) -> String {
        let cells: Vec<String> = self.cells.iter().map(Num::short).collect();
        let wide: Vec<usize> = (0..self.cols).map(|c| cells.iter().skip(c).step_by(self.cols).map(|s| s.chars().count()).max().unwrap_or(0)).collect();
        let rows: Vec<String> = cells.chunks(self.cols).map(|r| r.iter().zip(&wide).map(|(s, w)| format!("{s:>w$}")).collect::<Vec<_>>().join(" ")).collect();
        rows.join("\n")
    }
}

/// A grid being filled in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sheet {
    pub cols: usize,
    pub cells: Vec<String>,
    pub at: usize,
}

impl Sheet {
    pub fn new(from: Option<&Grid>) -> Sheet {
        match from {
            Some(g) => Sheet { cols: g.cols, cells: g.cells.iter().map(Num::typed).collect(), at: 0 },
            None => Sheet { cols: 2, cells: alloc::vec![String::new(); 4], at: 0 },
        }
    }

    pub fn rows(&self) -> usize { self.cells.len() / self.cols }

    pub fn go(&mut self, down: i32, right: i32) {
        let (r, c) = ((self.at / self.cols) as i32 + down, (self.at % self.cols) as i32 + right);
        if (0..self.rows() as i32).contains(&r) && (0..self.cols as i32).contains(&c) {
            self.at = r as usize * self.cols + c as usize;
        }
    }

    pub fn add_row(&mut self) {
        if self.cells.len() + self.cols <= MOST_CELLS {
            let r = self.at / self.cols + 1;
            for _ in 0..self.cols {
                self.cells.insert(r * self.cols, String::new());
            }
            self.at = r * self.cols;
        }
    }

    pub fn add_col(&mut self) {
        if self.cells.len() + self.rows() <= MOST_CELLS && self.cols < 2 * MOST_SIDE {
            let (r, c) = (self.at / self.cols, self.at % self.cols + 1);
            for k in (0..self.rows()).rev() {
                self.cells.insert(k * self.cols + c, String::new());
            }
            self.cols += 1;
            self.at = r * self.cols + c;
        }
    }

    pub fn drop_row(&mut self) {
        if self.rows() > 1 {
            let r = self.at / self.cols;
            self.cells.drain(r * self.cols..(r + 1) * self.cols);
            self.at = self.at.min(self.cells.len() - 1);
        }
    }

    pub fn drop_col(&mut self) {
        if self.cols > 1 {
            let (r, c) = (self.at / self.cols, self.at % self.cols);
            for k in (0..self.rows()).rev() {
                self.cells.remove(k * self.cols + c);
            }
            self.cols -= 1;
            self.at = r * self.cols + c.min(self.cols - 1);
        }
    }

    /// The next cell, with a new row after the last one that has something in it.
    pub fn next(&mut self) {
        if self.at + 1 < self.cells.len() {
            self.at += 1;
        } else if !self.cells[self.at].is_empty() {
            self.add_row();
        }
    }

    pub fn cell(&mut self) -> &mut String { &mut self.cells[self.at] }

    /// To type. Empty rows at the end are left out and empty cells are 0.
    pub fn text(&self) -> String {
        let mut rows: Vec<&[String]> = self.cells.chunks(self.cols).collect();
        while rows.len() > 1 && rows[rows.len() - 1].iter().all(String::is_empty) {
            rows.pop();
        }
        let rows: Vec<String> = rows.iter().map(|r| r.iter().map(|c| if c.is_empty() { "0" } else { c.as_str() }).collect::<Vec<_>>().join(",")).collect();
        format!("[{}]", rows.join(";"))
    }
}
