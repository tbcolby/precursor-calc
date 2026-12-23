//! What was typed, as a tree. The grammar is in [`crate::parser`]; this adds
//! names, functions of your own, equations, units and percentages to it.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::big::{Nat, Rat};
use crate::eval::Num;
use crate::functions::{CalcError, Func, NumberBase, Op};
use crate::units::{self, Unit, NONE};

/// Brackets and signs inside one another. More would run out of stack.
const DEEPEST: usize = 48;

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Num(Rat),
    /// A rounded number: never typed, only put in for a name.
    Real(f64),
    Name(String),
    Neg(Box<Node>),
    Bin(Op, Box<Node>, Box<Node>),
    /// One of the built-in functions of one number, or a constant (whose operand is ignored).
    Fun(Func, Box<Node>),
    Call(String, Vec<Node>),
    /// So many rows of numbers.
    Grid(usize, Vec<Node>),
    Percent(Box<Node>),
    With(Box<Node>, Unit),
    /// 1 when it is so, 0 when it isn't.
    Compare(Compare, Box<Node>, Box<Node>),
    /// Only at the top, or as something to solve.
    Equal(Box<Node>, Box<Node>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compare {
    Less,
    Most,
    More,
    Least,
    Same,
    Differ,
}

impl Compare {
    pub fn symbol(self) -> &'static str {
        match self {
            Compare::Less => "<",
            Compare::Most => "<=",
            Compare::More => ">",
            Compare::Least => ">=",
            Compare::Same => "==",
            Compare::Differ => "<>",
        }
    }

    /// Whether it holds for two things that are in this order.
    pub fn holds(self, o: core::cmp::Ordering) -> bool {
        match self {
            Compare::Less => o.is_lt(),
            Compare::Most => o.is_le(),
            Compare::More => o.is_gt(),
            Compare::Least => o.is_ge(),
            Compare::Same => o.is_eq(),
            Compare::Differ => o.is_ne(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Unit(Unit),
    Base(NumberBase),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Sum(Node),
    /// `60 mph in km/h`
    Convert(Node, Target),
    Equation(Node, Node),
    /// `r = 4`
    Name(String, Node),
    /// `f(x) = x^2`
    Function(String, Vec<String>, Node),
    /// `x+y=3, x-y=1`
    Together(Vec<(Node, Node)>),
}

/// What a name already stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Known {
    Number,
    Grid,
    Function,
    No,
}

/// Functions of more than one number, or of a whole expression.
pub const CALLS: &[&str] =
    &["solve", "diff", "int", "sum", "prod", "gcd", "lcm", "min", "max", "ncr", "npr", "mod", "root", "logb", "factor", "expand", "apart", "simplify", "taylor", "limit", "prime", "and", "or", "xor", "det", "inv", "tr", "rref", "rank", "id", "trace", "dot", "cross", "norm", "eig", "pick", "re", "im", "conj", "arg", "cis", "mean", "median", "mode", "sd", "sdp", "var", "varp", "quart", "count", "sort", "corr", "rand", "randint", "randnorm", "ttest", "chitest", "tint", "when", "payment", "grow", "npv", "irr"];

/// Names that can't be given to something else.
pub fn reserved(name: &str) -> bool {
    name == "ans" || name == "i" || name == "inf" || matches!(name, "in" | "to" | "as" | "of") || CALLS.contains(&name) || crate::stats::CHANCES.contains(&name) || Func::from_name(name).is_some()
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(Rat),
    /// A decimal with so many digits that it must be a rounded number put back in.
    Real(f64),
    /// The name, and whether a space came before it.
    Word(String, bool),
    Op(Op),
    Bang,
    Open,
    Close,
    OpenGrid,
    CloseGrid,
    Comma,
    Semi,
    Equal,
    Compare(Compare),
}

/// The pieces of a line, and where each one starts, in letters.
fn tokenize(input: &str, starts: &mut Vec<usize>) -> Result<Vec<Tok>, CalcError> {
    let mut out = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or(' ');
    let mut i = 0;
    let mut spaced = false;
    while i < chars.len() {
        let c = chars[i];
        if c == ' ' || c == '\t' {
            spaced = true;
            i += 1;
            continue;
        }
        let start = i;
        starts.push(start);
        i += 1;
        let tok = match c {
            '0' if matches!(at(i), 'x' | 'b' | 'o') && at(i + 1).is_ascii_hexdigit() => {
                let radix = match at(i) {
                    'x' => 16,
                    'b' => 2,
                    _ => 8,
                };
                i += 1;
                let mut n = Nat::zero();
                while at(i).is_ascii_alphanumeric() {
                    n.mul_add_small(radix, at(i).to_digit(radix).ok_or(CalcError::Parse)?);
                    i += 1;
                }
                Tok::Num(Rat::new(false, n, Nat::one()).ok_or(CalcError::Overflow)?)
            }
            '0'..='9' | '.' => {
                let mut dot = c == '.';
                while at(i).is_ascii_digit() || (at(i) == '.' && !dot) {
                    dot |= at(i) == '.';
                    i += 1;
                }
                // Only when a digit follows, so that `2e` stays "2 times e".
                if matches!(at(i), 'e' | 'E') {
                    let j = if matches!(at(i + 1), '+' | '-') { i + 2 } else { i + 1 };
                    if at(j).is_ascii_digit() {
                        i = j;
                        while at(i).is_ascii_digit() {
                            i += 1;
                        }
                    }
                }
                if matches!(out.last(), Some(Tok::Num(_) | Tok::Real(_))) {
                    return Err(CalcError::Parse); // "1..2", "1.2.3"
                }
                let s: String = chars[start..i].iter().collect();
                if s == "." {
                    return Err(CalcError::Parse);
                }
                let digits = s.split(['e', 'E']).next().unwrap_or("").trim_start_matches(['0', '.']).bytes().filter(u8::is_ascii_digit).count();
                match s.parse::<f64>() {
                    Ok(v) if s.contains('.') && digits > 15 && v.is_finite() => Tok::Real(v),
                    _ => Tok::Num(Rat::parse(&s).ok_or(CalcError::Overflow)?),
                }
            }
            '!' => Tok::Bang,
            '(' => Tok::Open,
            ')' => Tok::Close,
            '[' => Tok::OpenGrid,
            ']' => Tok::CloseGrid,
            ',' => Tok::Comma,
            ';' => Tok::Semi,
            '<' | '>' | '=' if at(i) == '=' => {
                i += 1;
                Tok::Compare(match c {
                    '<' => Compare::Most,
                    '>' => Compare::Least,
                    _ => Compare::Same,
                })
            }
            '<' if at(i) == '>' => {
                i += 1;
                Tok::Compare(Compare::Differ)
            }
            '<' => Tok::Compare(Compare::Less),
            '>' => Tok::Compare(Compare::More),
            '=' => Tok::Equal,
            'π' => Tok::Word("pi".into(), spaced),
            c if c.is_ascii_alphabetic() => {
                while at(i).is_ascii_alphanumeric() {
                    i += 1;
                }
                Tok::Word(chars[start..i].iter().collect::<String>().to_lowercase(), spaced)
            }
            c => Tok::Op(Op::from_char(c).ok_or(CalcError::Parse)?),
        };
        out.push(tok);
        spaced = false;
    }
    Ok(out)
}

struct Parser<'a> {
    toks: Vec<Tok>,
    pos: usize,
    known: &'a dyn Fn(&str) -> Known,
    /// The names between the brackets of a function that is being defined.
    params: Vec<String>,
    /// The function that is being defined, which may call itself.
    own: String,
    /// There is an `=`: `2n=4` is about n, not newtons.
    equation: bool,
    depth: usize,
}

fn bin(op: Op, a: Node, b: Node) -> Node { Node::Bin(op, Box::new(a), Box::new(b)) }

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> { self.toks.get(self.pos) }

    fn word(&self, ahead: usize) -> Option<&str> {
        match self.toks.get(self.pos + ahead) {
            Some(Tok::Word(w, _)) => Some(w),
            _ => None,
        }
    }

    fn eat(&mut self, t: &Tok) -> bool {
        let yes = self.peek() == Some(t);
        self.pos += yes as usize;
        yes
    }

    fn known(&self, w: &str) -> Known {
        match w {
            _ if self.params.iter().any(|p| p == w) => Known::Number,
            _ if self.own == w => Known::Function,
            _ => (self.known)(w),
        }
    }

    /// The unit at `ahead`, if that is what the word there means.
    fn unit_at(&self, ahead: usize) -> Option<Unit> {
        let Some(Tok::Word(w, spaced)) = self.toks.get(self.pos + ahead) else { return None };
        let call = self.toks.get(self.pos + ahead + 1) == Some(&Tok::Open);
        let variable = self.equation && w.len() == 1 && !spaced;
        if call || variable || self.known(w) != Known::No {
            return None;
        }
        // "255 in hex" is not about inches.
        if w == "in" && matches!(self.word(ahead + 1), Some("hex" | "bin" | "oct" | "dec")) {
            return None;
        }
        // "5 in cm" is a slip for "5 m in cm", but "5 in in cm" is not.
        if w == "in" && self.word(ahead + 1).is_some_and(|n| n != "in" && units::find(n).is_some()) {
            return None;
        }
        units::find(w)
    }

    /// `km/h`, `m/s^2`
    fn unit(&mut self) -> Option<Unit> {
        let mut whole: Option<Unit> = None;
        let mut sign = 1i64;
        let mut join = "";
        while let Some(u) = self.unit_at((!join.is_empty()) as usize) {
            self.pos += 1 + !join.is_empty() as usize;
            let mut p = 1i64;
            let mut label = u.label.clone();
            if let (Some(Tok::Op(Op::Pow)), Some(Tok::Num(n))) = (self.peek(), self.toks.get(self.pos + 1)) {
                p = n.to_i64().filter(|p| (1..=9).contains(p))?;
                label = format!("{label}^{p}");
                self.pos += 2;
            }
            let old = whole.take().unwrap_or(Unit { label: String::new(), dim: NONE, factor: Rat::one(), offset: Rat::zero() });
            let mut dim = old.dim;
            for (d, u) in dim.iter_mut().zip(u.dim) {
                *d = i8::try_from(*d as i64 + u as i64 * p * sign).ok()?;
            }
            // A temperature inside something bigger is a number of degrees.
            let alone = join.is_empty() && p == 1;
            whole = Some(Unit {
                label: format!("{}{join}{label}", old.label),
                dim,
                factor: old.factor.mul(&u.factor.pow(p * sign)?)?,
                offset: if alone { u.offset } else { Rat::zero() },
            });
            join = match self.peek() {
                Some(Tok::Op(Op::Mul)) => "*",
                Some(Tok::Op(Op::Div)) => "/",
                _ => break,
            };
            sign = if join == "/" { -1 } else { 1 };
        }
        whole
    }

    fn deeper(&mut self) -> Result<(), CalcError> {
        self.depth += 1;
        if self.depth > DEEPEST { Err(CalcError::Domain("Too deep to follow")) } else { Ok(()) }
    }

    /// A sum, or sums set against each other: `1 < x < 5` is both at once.
    fn expr(&mut self) -> Result<Node, CalcError> {
        let mut v = self.compared()?;
        while let Some(w @ ("and" | "or")) = self.word(0) {
            // x>1 and x<5
            let w = String::from(w);
            self.pos += 1;
            v = Node::Call(w, alloc::vec![v, self.compared()?]);
        }
        Ok(v)
    }

    fn compared(&mut self) -> Result<Node, CalcError> {
        let mut last = self.added()?;
        let mut all: Option<Node> = None;
        while let Some(&Tok::Compare(c)) = self.peek() {
            self.pos += 1;
            let next = self.added()?;
            let one = Node::Compare(c, Box::new(last), Box::new(next.clone()));
            all = Some(match all {
                Some(a) => bin(Op::Mul, a, one),
                None => one,
            });
            last = next;
        }
        Ok(all.unwrap_or(last))
    }

    fn added(&mut self) -> Result<Node, CalcError> {
        let mut v = self.term()?;
        while let Some(&Tok::Op(op @ (Op::Add | Op::Sub))) = self.peek() {
            self.pos += 1;
            v = bin(op, v, self.term()?);
        }
        Ok(v)
    }

    fn starts_operand(&self) -> bool {
        match self.peek() {
            Some(Tok::Num(_) | Tok::Real(_) | Tok::Open | Tok::OpenGrid) => true,
            Some(Tok::Word(w, _)) => !matches!(w.as_str(), "in" | "to" | "as" | "of" | "and" | "or"),
            _ => false,
        }
    }

    fn term(&mut self) -> Result<Node, CalcError> {
        let mut v = self.unary()?;
        loop {
            let op = match self.peek() {
                Some(&Tok::Op(op @ (Op::Mul | Op::Div | Op::Mod))) => {
                    self.pos += 1;
                    if op == Op::Mod && !self.starts_operand() && !matches!(self.peek(), Some(Tok::Op(Op::Sub | Op::Add))) {
                        v = Node::Percent(Box::new(v));
                        continue;
                    }
                    op
                }
                Some(Tok::Word(w, _)) if w == "of" => {
                    self.pos += 1;
                    Op::Mul
                }
                _ if self.starts_operand() => Op::Mul,
                _ => return Ok(v),
            };
            v = bin(op, v, self.unary()?);
        }
    }

    fn unary(&mut self) -> Result<Node, CalcError> {
        self.deeper()?;
        let v = if self.eat(&Tok::Op(Op::Sub)) {
            Node::Neg(Box::new(self.unary()?))
        } else if self.eat(&Tok::Op(Op::Add)) {
            self.unary()?
        } else {
            self.power()?
        };
        self.depth -= 1;
        Ok(v)
    }

    fn power(&mut self) -> Result<Node, CalcError> {
        let mut base = self.primary()?;
        while self.eat(&Tok::Bang) {
            base = Node::Fun(Func::Factorial, Box::new(base));
        }
        if self.eat(&Tok::Op(Op::Pow)) {
            return Ok(bin(Op::Pow, base, self.unary()?));
        }
        Ok(base)
    }

    fn number(&mut self, mut v: Node) -> Node {
        let Some(u) = self.unit() else { return v };
        let mut last = u.clone();
        v = Node::With(Box::new(v), u);
        // "5 ft 11 in"
        while let (Some(Tok::Num(n)), Some(next)) = (self.peek().cloned(), self.unit_at(1)) {
            if next.dim != last.dim || !next.offset.is_zero() || next.factor.compare(&last.factor).is_ge() {
                break;
            }
            self.pos += 2;
            v = bin(Op::Add, v, Node::With(Box::new(Node::Num(n)), next.clone()));
            last = next;
        }
        v
    }

    fn arguments(&mut self) -> Result<Vec<Node>, CalcError> {
        let mut out = Vec::new();
        if self.eat(&Tok::Close) {
            return Ok(out); // rand()
        }
        self.deeper()?;
        loop {
            let a = self.expr()?;
            out.push(if self.eat(&Tok::Equal) { Node::Equal(Box::new(a), Box::new(self.expr()?)) } else { a });
            if self.eat(&Tok::Close) {
                self.depth -= 1;
                return Ok(out);
            }
            if !self.eat(&Tok::Comma) {
                return Err(CalcError::Syntax);
            }
        }
    }

    fn primary(&mut self) -> Result<Node, CalcError> {
        let t = self.peek().cloned().ok_or(CalcError::Syntax)?;
        self.pos += 1;
        match t {
            Tok::Num(n) => Ok(self.number(Node::Num(n))),
            Tok::Real(v) => Ok(self.number(Node::Real(v))),
            Tok::Open => {
                self.deeper()?;
                let v = self.expr()?;
                self.depth -= 1;
                if self.eat(&Tok::Close) { Ok(self.unit().map_or(v.clone(), |u| Node::With(Box::new(v), u))) } else { Err(CalcError::Syntax) }
            }
            Tok::OpenGrid => self.grid(),
            Tok::Word(w, _) => self.name(w),
            _ => {
                self.pos -= 1;
                Err(CalcError::Syntax)
            }
        }
    }

    /// After a `[`: one thing in brackets, or a grid.
    fn grid(&mut self) -> Result<Node, CalcError> {
        self.deeper()?;
        let (mut cells, mut rows, mut separated) = (Vec::new(), 1, false);
        loop {
            cells.push(self.expr()?);
            let next = self.peek().cloned();
            self.pos += 1;
            match next {
                Some(Tok::Comma) => separated = true,
                Some(Tok::Semi) => {
                    separated = true;
                    rows += 1;
                }
                Some(Tok::CloseGrid) => break,
                _ => return Err(CalcError::Syntax),
            }
        }
        self.depth -= 1;
        if !separated {
            return Ok(cells.swap_remove(0));
        }
        if cells.len() % rows != 0 {
            return Err(CalcError::Domain("The rows aren't the same length"));
        }
        Ok(Node::Grid(rows, cells))
    }

    fn name(&mut self, w: String) -> Result<Node, CalcError> {
        let known = self.known(&w);
        if known == Known::Grid && self.eat(&Tok::OpenGrid) {
            // a[2,1]
            let mut args = alloc::vec![Node::Name(w), self.expr()?];
            if self.eat(&Tok::Comma) {
                args.push(self.expr()?);
            }
            return if self.eat(&Tok::CloseGrid) { Ok(Node::Call("pick".into(), args)) } else { Err(CalcError::Syntax) };
        }
        if matches!(known, Known::Number | Known::Grid) {
            return Ok(Node::Name(w));
        }
        if let Some(f) = Func::from_name(&w) {
            return self.function(f);
        }
        let open = self.peek() == Some(&Tok::Open);
        if open && (known == Known::Function || w.len() > 1) {
            self.pos += 1;
            let mut args = self.arguments()?;
            if w == "when" {
                // when(x=0,…) asks. There is nothing to solve here.
                for a in args.iter_mut().step_by(2) {
                    if let Node::Equal(p, q) = a {
                        *a = Node::Compare(Compare::Same, p.clone(), q.clone());
                    }
                }
            }
            return Ok(Node::Call(w, args));
        }
        // "sin30" is sin 30. Not for names that also exist with digits
        // (log28: log2 of 8, or log of 28?).
        let letters = w.chars().take_while(|c| c.is_ascii_alphabetic()).count();
        if letters < w.len() && w[letters..].bytes().all(|b| b.is_ascii_digit()) {
            let f = Func::from_name(&w[..letters]).filter(|f| !matches!(f, Func::Log | Func::Exp | Func::E));
            if let Some(f) = f {
                self.pos -= 1;
                self.toks[self.pos] = Tok::Num(Rat::parse(&w[letters..]).ok_or(CalcError::Overflow)?);
                return self.function(f);
            }
        }
        Ok(Node::Name(w))
    }

    fn function(&mut self, f: Func) -> Result<Node, CalcError> {
        let arg = if f.is_constant() {
            Node::Num(Rat::zero())
        } else if matches!(self.peek(), Some(Tok::Open | Tok::OpenGrid)) {
            // The bracket and nothing more: sin(30)^2 is the square of a sine.
            self.primary()?
        } else {
            self.unary()?
        };
        Ok(Node::Fun(f, Box::new(arg)))
    }

    /// `f(x, y) =` at the start of the line.
    fn definition(&self) -> Option<(String, Vec<String>, usize)> {
        let Some(Tok::Word(name, _)) = self.toks.first() else { return None };
        if reserved(name) || self.toks.get(1) != Some(&Tok::Open) {
            return None;
        }
        let mut params = Vec::new();
        let mut i = 2;
        loop {
            let Some(Tok::Word(p, _)) = self.toks.get(i) else { return None };
            params.push(p.clone());
            match (self.toks.get(i + 1)?, self.toks.get(i + 2)) {
                (Tok::Comma, _) => i += 2,
                (Tok::Close, Some(Tok::Equal)) => return Some((name.clone(), params, i + 3)),
                _ => return None,
            }
        }
    }
}

/// Read one line. `known` says what a name already stands for.
pub fn parse(input: &str, known: &dyn Fn(&str) -> Known) -> Result<Line, CalcError> { read(input, known, &mut 0) }

/// How many letters of a line can be read before it goes wrong.
pub fn reads_to(input: &str, known: &dyn Fn(&str) -> Known) -> usize {
    let mut at = 0;
    if read(input, known, &mut at).is_ok() { input.chars().count() } else { at }
}

fn read(input: &str, known: &dyn Fn(&str) -> Known, at: &mut usize) -> Result<Line, CalcError> {
    let mut starts = Vec::new();
    let toks = tokenize(input, &mut starts);
    if toks.is_err() {
        *at = starts.last().copied().unwrap_or(0);
    }
    let mut toks = toks?;
    // "2+2=" asks for the answer.
    if toks.last() == Some(&Tok::Equal) {
        toks.pop();
    }
    if toks.is_empty() {
        return Err(CalcError::Syntax);
    }
    let equation = toks.contains(&Tok::Equal);
    let mut p = Parser { toks, pos: 0, known, params: Vec::new(), own: String::new(), equation, depth: 0 };
    let line = whole_line(&mut p);
    let line = if p.pos == p.toks.len() || line.is_err() { line } else { Err(CalcError::Syntax) };
    *at = starts.get(p.pos).copied().unwrap_or(input.chars().count());
    line
}

fn whole_line(p: &mut Parser) -> Result<Line, CalcError> {
    Ok(if let Some((name, params, at)) = p.definition() {
        if params.iter().any(|p| p != "i" && reserved(p)) {
            return Err(CalcError::Domain("That name is taken"));
        }
        p.pos = at;
        p.params = params.clone();
        p.own = name.clone();
        Line::Function(name, params, p.expr()?)
    } else if let (Some(Tok::Word(name, _)), Some(Tok::Equal), true) = (p.toks.first().cloned(), p.toks.get(1), p.toks.iter().filter(|t| **t == Tok::Equal).count() == 1) {
        if reserved(&name) {
            return Err(CalcError::Domain("That name is taken"));
        }
        p.pos = 2;
        // `r = 3 m` is metres, though there is an equals sign.
        p.equation = false;
        Line::Name(name, p.expr()?)
    } else {
        let v = p.expr()?;
        if p.eat(&Tok::Equal) {
            let first = (v, p.expr()?);
            let mut all = alloc::vec![first];
            while p.eat(&Tok::Comma) || p.eat(&Tok::Semi) {
                let a = p.expr()?;
                if !p.eat(&Tok::Equal) {
                    return Err(CalcError::Syntax);
                }
                all.push((a, p.expr()?));
            }
            if all.len() > 1 {
                Line::Together(all)
            } else {
                let (a, b) = all.swap_remove(0);
                Line::Equation(a, b)
            }
        } else if matches!(p.word(0), Some("in" | "to" | "as")) {
            p.pos += 1;
            let base = match p.word(0) {
                Some("hex") => Some(NumberBase::Hexadecimal),
                Some("oct") => Some(NumberBase::Octal),
                Some("bin") => Some(NumberBase::Binary),
                Some("dec") => Some(NumberBase::Decimal),
                _ => None,
            };
            Line::Convert(v, match base {
                Some(b) => {
                    p.pos += 1;
                    Target::Base(b)
                }
                None => Target::Unit(p.unit().ok_or(CalcError::Domain("I don't know that unit"))?),
            })
        } else {
            Line::Sum(v)
        }
    })
}

impl From<Num> for Node {
    fn from(n: Num) -> Node {
        match n {
            Num::Exact(r) => Node::Num(r),
            Num::Real(v) => Node::Real(v),
            Num::Complex(p) => {
                let (re, im) = *p;
                let up = bin(Op::Mul, Node::from(im), Node::Name("i".into()));
                if re.size() == 0.0 { up } else { bin(Op::Add, Node::from(re), up) }
            }
            Num::Grid(g) => Node::Grid(g.rows, g.cells.into_iter().map(Node::from).collect()),
        }
    }
}

impl Node {
    pub fn num(v: i64) -> Node { Node::Num(Rat::from(v)) }

    /// What it is made of, from left to right.
    pub fn parts(&self) -> Vec<&Node> {
        match self {
            Node::Num(_) | Node::Real(_) | Node::Name(_) => Vec::new(),
            Node::Neg(a) | Node::Fun(_, a) | Node::Percent(a) | Node::With(a, _) => alloc::vec![a],
            Node::Bin(_, a, b) | Node::Equal(a, b) | Node::Compare(_, a, b) => alloc::vec![a, b],
            Node::Call(_, args) | Node::Grid(_, args) => args.iter().collect(),
        }
    }

    /// The same thing made of other parts.
    pub fn map(&self, f: &mut dyn FnMut(&Node) -> Result<Node, CalcError>) -> Result<Node, CalcError> {
        let mut go = |n: &Node| f(n).map(Box::new);
        Ok(match self {
            Node::Num(_) | Node::Real(_) | Node::Name(_) => self.clone(),
            Node::Neg(a) => Node::Neg(go(a)?),
            Node::Fun(k, a) => Node::Fun(*k, go(a)?),
            Node::Percent(a) => Node::Percent(go(a)?),
            Node::With(a, u) => Node::With(go(a)?, u.clone()),
            Node::Bin(op, a, b) => Node::Bin(*op, go(a)?, go(b)?),
            Node::Equal(a, b) => Node::Equal(go(a)?, go(b)?),
            Node::Compare(c, a, b) => Node::Compare(*c, go(a)?, go(b)?),
            Node::Call(n, args) => Node::Call(n.clone(), args.iter().map(f).collect::<Result<_, _>>()?),
            Node::Grid(rows, args) => Node::Grid(*rows, args.iter().map(f).collect::<Result<_, _>>()?),
        })
    }

    /// Whether `name` is anywhere in it.
    pub fn has(&self, name: &str) -> bool { matches!(self, Node::Name(n) if n == name) || self.parts().iter().any(|p| p.has(name)) }

    /// Every name in it, in order.
    pub fn names(&self, out: &mut Vec<String>) {
        if let Node::Name(n) = self {
            if !out.contains(n) {
                out.push(n.clone());
            }
        }
        self.parts().iter().for_each(|p| p.names(out));
    }

    /// Whether it is a question: one comparison, or several joined up.
    pub fn is_question(&self) -> bool {
        match self {
            Node::Compare(..) => true,
            Node::Bin(Op::Mul, a, b) => a.is_question() && b.is_question(),
            Node::Call(n, args) => matches!(n.as_str(), "and" | "or" | "xor") && args.iter().all(Node::is_question),
            _ => false,
        }
    }

    /// Whether an angle matters to it.
    pub fn has_angle(&self) -> bool {
        matches!(self, Node::Fun(Func::Sin | Func::Cos | Func::Tan | Func::Asin | Func::Acos | Func::Atan, _)) || self.parts().iter().any(|p| p.has_angle())
    }

    /// How tightly it holds together: 1 sum, 2 product, 3 sign, 4 power, 5 a thing on its own.
    fn grip(&self) -> u8 {
        match self {
            Node::Compare(..) | Node::Equal(..) => 0,
            Node::Bin(Op::Add | Op::Sub, ..) => 1,
            Node::Bin(Op::Mul | Op::Div | Op::Mod, ..) => 2,
            Node::Num(r) if r.is_negative() => 3,
            Node::Num(r) if !r.is_whole() => 2,
            Node::Real(v) if *v < 0.0 => 3,
            Node::Neg(_) => 3,
            Node::Bin(Op::Pow, ..) | Node::Fun(Func::Factorial | Func::Square | Func::Cube, _) => 4,
            Node::With(..) | Node::Percent(_) => 2,
            _ => 5,
        }
    }

    fn within(&self, least: u8) -> String { if self.grip() < least { format!("({})", self.text()) } else { self.text() } }

    /// Something to type that gives this back, with every digit.
    pub fn typed(&self) -> String {
        fn full(n: &Node) -> Result<Node, CalcError> {
            match n {
                Node::Real(v) if *v < 0.0 => Ok(Node::Neg(Box::new(Node::Name(Num::Real(-v).typed())))),
                Node::Real(v) => Ok(Node::Name(Num::Real(*v).typed())),
                n => n.map(&mut full),
            }
        }
        full(self).map_or_else(|_| self.text(), |n| n.text())
    }

    /// As it would be typed. It always reads back as the same tree, or one worth the same.
    pub fn text(&self) -> String {
        match self {
            Node::Num(r) => r.text(),
            Node::Real(v) => crate::format::format_decimal(*v),
            Node::Name(n) => n.clone(),
            Node::Neg(a) => format!("-{}", a.within(4)),
            Node::Bin(op, a, b) => {
                let (left, right) = match op {
                    Op::Add => (1, 2),
                    Op::Sub => (1, 2),
                    Op::Mul => (2, 3),
                    Op::Div | Op::Mod => (2, 4),
                    Op::Pow => (5, 4),
                };
                // 3x, but 3*4 and x*3.
                let close = *op == Op::Mul
                    && matches!(**a, Node::Num(ref r) if r.is_whole())
                    && match &**b {
                        Node::Name(_) => true,
                        Node::Fun(f, _) => !matches!(f, Func::E | Func::Factorial | Func::Square | Func::Cube),
                        Node::Bin(Op::Pow, x, _) => matches!(**x, Node::Name(_)),
                        _ => false,
                    };
                // Minus a minus needs its brackets: x^(-2), x-(-2).
                let b_text = if b.grip() == 3 { format!("({})", b.text()) } else { b.within(right) };
                let join = if close { String::new() } else { String::from(op.symbol()) };
                format!("{}{join}{b_text}", a.within(left))
            }
            Node::Fun(f, a) => match f {
                Func::Pi => "pi".into(),
                Func::E => "e".into(),
                Func::Factorial => format!("{}!", a.within(5)),
                Func::Square => format!("{}^2", a.within(5)),
                Func::Cube => format!("{}^3", a.within(5)),
                Func::Reciprocal => format!("recip({})", a.text()),
                Func::Exp10 => format!("exp10({})", a.text()),
                f => format!("{}{})", f.alg_insert(), a.text()),
            },
            Node::Call(name, args) => {
                let args: Vec<String> = args.iter().map(Node::text).collect();
                format!("{name}({})", args.join(","))
            }
            Node::Grid(rows, cells) => {
                let cols = cells.len() / rows;
                let rows: Vec<String> = cells.chunks(cols).map(|r| r.iter().map(Node::text).collect::<Vec<_>>().join(",")).collect();
                format!("[{}]", rows.join(";"))
            }
            Node::Percent(a) => format!("{}%", a.within(5)),
            Node::With(a, u) => format!("{} {}", a.within(5), u.label),
            Node::Equal(a, b) => format!("{}={}", a.text(), b.text()),
            Node::Compare(c, a, b) => format!("{}{}{}", a.within(1), c.symbol(), b.within(1)),
        }
    }
}
