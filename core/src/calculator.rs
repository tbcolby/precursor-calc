//! The calculator controller: keys in, state out. The app crate only draws
//! what this exposes and persists [`Saved`].

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use precursor_appkit_core::keys::Key;
use serde::{Deserialize, Serialize};

use crate::format::{ellipsize, format_exact, format_number};
use crate::big::{pi_digits, Rat};
use crate::bits::Bits;
use crate::eval::{factors, Answer, Names, Num, Value};
use crate::functions::{AngleMode, CalcError, Func, NumberBase, Op};
use crate::graph::{can_plot, Graph, Slider};
use crate::grid::Sheet;
use crate::expr::Node;
use crate::solid::Solid;
use crate::stats::Data;
use crate::guide::Guide;
use crate::menu::{MenuAction, MenuId};
use crate::money::Money;
use crate::parser;
use crate::program::{Desk, Machine, Pad, Run, State, LONGEST, SAMPLES, WORDS};
use crate::rpn::RpnStack;

/// Bump when [`Saved`] changes incompatibly.
/// 2: names, functions, graphs, and answers in words. A version 1 record still loads.
/// 3: programs. Only written when there are any, so that an older app can't lose them.
pub const STATE_VERSION: u32 = 3;
/// Longest algebraic input, in characters.
pub const MAX_INPUT: usize = 200;
/// History entries kept in memory.
pub const HISTORY_MAX: usize = 60;
/// History entries persisted.
pub const HISTORY_SAVED: usize = HISTORY_MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Algebraic,
    Rpn,
}

/// What is drawn over the main display.
/// Text to read, over the whole screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub title: String,
    /// A heading and what goes under it.
    pub parts: Vec<(String, String)>,
    pub top: usize,
}

impl Page {
    /// Further down than this there is nothing.
    fn most(&self) -> usize { self.parts.iter().map(|p| 3 + p.1.chars().count() / 25).sum() }
}

/// Answers as points: across is the plain part, up is the part with the i.
#[derive(Clone, Debug, PartialEq)]
pub struct Plane {
    pub points: Vec<crate::eval::Root>,
    pub at: usize,
}

impl Plane {
    /// How far the view reaches from the middle.
    pub fn reach(&self) -> f64 {
        let far = self.points.iter().map(|p| p.re.abs().max(p.im.abs())).fold(0.0, f64::max);
        if far > 0.0 { far * 1.25 } else { 1.0 }
    }

    /// The marked one: its size and angle.
    pub fn about(&self) -> String {
        let p = &self.points[self.at];
        let short = |v: f64| Num::Real(v).short();
        format!("size {}   angle {} degrees", short(p.re.hypot(p.im)), short(p.im.atan2(p.re).to_degrees()))
    }
}

/// What fills the screen.
#[derive(Clone, Debug)]
pub enum View {
    Sums,
    Graph(alloc::boxed::Box<Graph>),
    Bits(Bits),
    Page(Page),
    Sheet(Sheet),
    /// Numbers with an i, as places on a plane.
    Plane(Plane),
    /// A list or pairs, drawn.
    Data(alloc::boxed::Box<Data>),
    /// In space.
    Solid(alloc::boxed::Box<Solid>),
    /// Programs: the list, one being written, or one running.
    Programs(Desk),
    Money(alloc::boxed::Box<Money>),
    Guide(Guide),
}

struct Before {
    input: String,
    ans: Value,
    last: Option<Answer>,
    numbers: Vec<(String, Value)>,
    functions: Vec<crate::eval::Own>,
    tape: usize,
}

/// What U goes back to.
enum Past {
    /// The line, and where typing went.
    Line(String, usize),
    /// Before Enter, or before something was forgotten.
    All(alloc::boxed::Box<Before>),
    Stack(RpnStack),
}

/// Steps U can go back.
const BACK: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlay {
    None,
    Menu(MenuId),
    /// Waiting for a register digit.
    Store,
    Recall,
}

/// Result of a key press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Stay,
    /// Hand focus back to the system (F4 on the main screen).
    Leave,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub expr: String,
    pub result: f64,
    /// The answer as printed, when it is more than a rounded number.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub answer: String,
}

/// Persisted state. Field names of the version-0 format (`mode`, `angle_mode`,
/// `number_base`, `memory`, `ans`) are kept so old saves still load.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Saved {
    pub version: u32,
    /// 0 = algebraic, 1 = RPN.
    pub mode: u8,
    pub angle_mode: u8,
    pub number_base: u8,
    pub memory: [f64; 10],
    pub ans: f64,
    pub stack: [f64; 4],
    pub last_x: f64,
    pub history: Vec<HistoryEntry>,
    /// The last answer in full, to type.
    pub exact: String,
    /// `r=4` and `f(x)=x^2`, oldest first.
    pub names: Vec<String>,
    pub graphs: Vec<String>,
    /// Where the letters in them were turned to.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sliders: Vec<(String, f64)>,
    /// The user's own programs, whole.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub programs: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadError {
    /// Written by a newer app; don't overwrite it.
    NewerVersion(u32),
}

/// Programs of the user's own that are kept.
const PROGRAMS: usize = 40;

/// Put a program among the others: where it was, or first. An empty one, or one that came with the app, isn't kept.
fn keep(all: &mut Vec<String>, p: &Pad) -> Option<usize> {
    let source = p.source();
    match p.which {
        Some(i) if i < all.len() => {
            all[i] = source;
            Some(i)
        }
        _ if matches!(source.trim(), "" | "#") || SAMPLES.contains(&source.as_str()) || all.len() >= PROGRAMS => None,
        _ => {
            all.insert(0, source);
            Some(0)
        }
    }
}

/// Whether the rounded answer is that of the full one. Reading a number back
/// may miss its last digit, and one too big for an f64 is saved as 0.
fn same(full: f64, rounded: f64) -> bool { (full - rounded).abs() <= 1e-14 * rounded.abs() || (rounded == 0.0 && !full.is_finite()) }

fn clean(v: f64) -> f64 { if v.is_finite() { v } else { 0.0 } }

pub struct Calculator {
    mode: Mode,
    base: NumberBase,
    /// The last answer, the angle mode, and every name.
    names: Names,
    graphs: Vec<String>,
    /// Where the letters in them were turned to.
    sliders: Vec<Slider>,
    /// The last loan or savings, until the app closes.
    money: Money,
    programs: Vec<String>,
    /// A line that was taken out of a program.
    held: String,
    view: View,
    /// What the last line came to, when that is more than a number.
    last: Option<Answer>,
    input: String,
    /// Where typing goes, as a byte index into `input`.
    at: usize,
    rpn: RpnStack,
    memory: [f64; 10],
    history: Vec<HistoryEntry>,
    /// Index into `history` while browsing with Up/Down.
    browse: Option<usize>,
    overlay: Overlay,
    error: Option<String>,
    overwrite_requested: bool,
    past: Vec<Past>,
    /// Letter after letter is one step.
    typing: bool,
}

impl Default for Calculator {
    fn default() -> Self { Self::new() }
}

impl Calculator {
    pub fn new() -> Self {
        Self {
            mode: Mode::Algebraic,
            base: NumberBase::Decimal,
            names: Names::default(),
            graphs: Vec::new(),
            sliders: Vec::new(),
            money: Money::default(),
            programs: Vec::new(),
            held: String::new(),
            view: View::Sums,
            last: None,
            input: String::new(),
            at: 0,
            rpn: RpnStack::new(),
            memory: [0.0; 10],
            history: Vec::new(),
            browse: None,
            overlay: Overlay::None,
            error: None,
            overwrite_requested: false,
            past: Vec::new(),
            typing: false,
        }
    }

    // ---- view ----

    pub fn mode(&self) -> Mode { self.mode }

    pub fn angle(&self) -> AngleMode { self.names.angle }

    pub fn view(&self) -> &View { &self.view }

    pub fn names(&self) -> &Names { &self.names }

    pub fn base(&self) -> NumberBase { self.base }

    pub fn input(&self) -> &str { &self.input }

    /// The input split where the cursor is.
    pub fn input_at_cursor(&self) -> (&str, &str) { self.input.split_at(self.at) }

    pub fn ans(&self) -> f64 { self.names.ans.num.to_f64() }

    /// The last answer for the big display, and a smaller line that adds to it.
    pub fn answer(&self) -> (String, String) {
        match &self.last {
            Some(a @ Answer::Roots { roots, note, .. }) => {
                let far = roots.iter().filter(|r| !r.is_real()).count();
                let aside = if far == roots.len() {
                    "No plain answers, only complex ones. F2 draws them".into()
                } else if far > 0 {
                    format!("and {far} complex: D shows them, F2 draws them")
                } else {
                    String::from(*note)
                };
                return (self.words(a), aside);
            }
            Some(a @ Answer::Formula { .. }) => return (self.words(a), "D shows the steps".into()),
            Some(a @ (Answer::Words(_) | Answer::Function(_))) => return (self.words(a), String::new()),
            Some(Answer::InBase(v, b)) => return (v.text(*b), v.text(NumberBase::Decimal)),
            Some(a @ Answer::Together { solutions, note, .. }) => {
                let more = if solutions.len() > 1 { format!("{} answers: D shows them", solutions.len()) } else { String::from(*note) };
                return (self.words(a), more);
            }
            Some(Answer::Worked { value, .. }) => {
                let aside = Self::aside(value);
                return (value.text(self.base), if aside.is_empty() { "D shows the steps".into() } else { aside });
            }
            Some(Answer::Value(_) | Answer::Named(..)) | None => {}
        }
        let v = &self.names.ans;
        (v.text(self.base), Self::aside(v))
    }

    /// Whether something moves without a key.
    pub fn playing(&self) -> bool {
        match &self.view {
            View::Graph(g) => g.playing(),
            View::Solid(s) => s.spinning,
            View::Programs(Desk::Run(r)) => r.machine.running(),
            _ => false,
        }
    }

    /// How long a moment is while something moves, in ms.
    pub fn moment(&self) -> usize { if matches!(self.view, View::Programs(_)) { crate::program::MOMENT as usize } else { 160 } }

    /// The next moment of what moves.
    pub fn play(&mut self) {
        match &mut self.view {
            View::Graph(g) => g.tick(),
            View::Solid(s) => s.tick(),
            View::Programs(Desk::Run(r)) => r.machine.tick(),
            _ => {}
        }
    }

    /// Where the dice start: from the device's own source of chance.
    pub fn shake(&mut self, seed: u64) { self.names.dice.set(seed) }

    /// The last answer when it is a grid, to be drawn as one.
    pub fn answer_grid(&self) -> Option<&crate::grid::Grid> {
        match &self.last {
            None | Some(Answer::Value(_) | Answer::Named(..) | Answer::Worked { .. }) => self.names.ans.num.grid(),
            _ => None,
        }
    }

    /// A fraction, or how many digits are not on the screen.
    fn aside(v: &Value) -> String {
        if let Some(f) = v.fraction() {
            return format!("= {f}");
        }
        match v.shown_num() {
            Num::Exact(r) if r.is_whole() && r.top().bits() > 66 => format!("{} digits: D shows them all", r.top().text().len()),
            _ => String::new(),
        }
    }

    fn pairs(all: &[(String, String)]) -> String { all.iter().map(|(n, v)| format!("{n} = {v}")).collect::<Vec<_>>().join(", ") }

    /// An answer on one line.
    fn words(&self, a: &Answer) -> String {
        match a {
            Answer::Value(v) | Answer::Named(_, v) | Answer::Worked { value: v, .. } => v.text(self.base),
            Answer::Together { solutions, .. } => solutions.first().map_or(String::new(), |s| Self::pairs(s)),
            Answer::InBase(v, b) => v.text(*b),
            Answer::Roots { name, roots, .. } => {
                // The plain ones, if there are any; D shows the rest.
                let any = roots.iter().any(|r| r.is_real());
                let all: Vec<&str> = roots.iter().filter(|r| r.is_real() || !any).map(|r| r.text.as_str()).collect();
                format!("{name} = {}", all.join(", "))
            }
            Answer::Formula { node, .. } => node.text(),
            Answer::Words(w) => w.clone(),
            Answer::Function(_) => "kept".into(),
        }
    }

    /// What the input comes to so far, if it is a sum that makes sense already.
    pub fn so_far(&self) -> Option<String> {
        let plain = self.input.trim().parse::<f64>().is_ok();
        if plain || self.input.trim().is_empty() {
            return None;
        }
        let text = self.prepared();
        // These can take a while: not on every key.
        if self.names.functions.iter().any(|f| text.contains(f.name.as_str()) && self.names.calls_itself(&f.name)) {
            return None;
        }
        if ["solve", "int(", "sum(", "prod(", "prime", "factor", "diff", "expand", "apart", "simplify", "taylor", "limit"].iter().any(|w| text.contains(w)) {
            return None;
        }
        match self.names.answer(&text).ok()? {
            a @ (Answer::Value(_) | Answer::InBase(..) | Answer::Named(..)) => Some(self.words(&a)),
            _ => None,
        }
    }

    /// What pressing Enter or F2 would do, when it isn't plain.
    pub fn hint(&self) -> &'static str {
        let text = self.prepared();
        if !can_plot(&self.names, &text) {
            return "";
        }
        if text.contains('=') && !text.contains('y') && !text.starts_with("r=") { "Enter solves it, F2 draws it" } else { "F2 draws it" }
    }

    /// Every sum on the tape, oldest first.
    pub fn tape(&self) -> &[HistoryEntry] { &self.history }

    /// The one that was brought back with the arrows.
    pub fn marked(&self) -> Option<usize> { self.browse }

    pub fn rpn(&self) -> &RpnStack { &self.rpn }

    pub fn memory(&self) -> &[f64; 10] { &self.memory }

    pub fn overlay(&self) -> Overlay { self.overlay }

    pub fn error(&self) -> Option<&str> { self.error.as_deref() }

    /// The `n` most recent history lines, oldest first, at most `width`
    /// characters each. A long expression is cut short, never its result.
    pub fn history_lines(&self, n: usize, width: usize) -> Vec<String> {
        let start = self.history.len().saturating_sub(n);
        self.history[start..]
            .iter()
            .map(|h| {
                let mut result = self.printed(h);
                if result.chars().count() + 9 > width {
                    result = format_number(h.result, NumberBase::Decimal); // long binary
                }
                let room = width.saturating_sub(result.chars().count() + 3).max(6);
                format!("{} = {}", ellipsize(&h.expr, room), result)
            })
            .collect()
    }

    /// The answer to a sum on the tape.
    pub fn printed(&self, h: &HistoryEntry) -> String {
        // In another base a plain number is shown in that base, printed or not.
        if h.answer.is_empty() { format_number(h.result, self.base) } else { h.answer.clone() }
    }

    /// One-line mode summary for the header.
    pub fn status_line(&self) -> String {
        let mode = match self.mode {
            Mode::Algebraic => "ALG",
            Mode::Rpn => "RPN",
        };
        let mem = if self.memory.iter().any(|&v| v != 0.0) { " M" } else { "" };
        format!("{} {} {}{}", mode, self.names.angle.label(), self.base.label(), mem)
    }

    /// Display text of an RPN register (X shows the number being typed).
    pub fn rpn_register(&self, i: usize) -> String {
        if i == 0 {
            if let Some(e) = self.rpn.entry() {
                return format!("{e}_");
            }
        }
        format_number(self.rpn.stack()[i], self.base)
    }

    // ---- persistence ----

    pub fn to_saved(&self) -> Saved {
        let start = self.history.len().saturating_sub(HISTORY_SAVED);
        Saved {
            version: if self.kept().is_empty() { 2 } else { STATE_VERSION },
            mode: if self.mode == Mode::Rpn { 1 } else { 0 },
            angle_mode: self.names.angle.to_u8(),
            number_base: self.base.to_u8(),
            memory: self.memory.map(clean),
            ans: clean(self.ans()),
            stack: self.rpn.stack().map(clean),
            last_x: clean(self.rpn.last_x()),
            history: self.history[start..].iter().filter(|h| h.result.is_finite()).cloned().collect(),
            exact: self.names.ans.typed(),
            names: self.named().into_iter().map(|(n, v)| format!("{n}={v}")).collect(),
            graphs: match &self.view {
                View::Graph(g) => g.lines(),
                View::Solid(s) => alloc::vec![s.text.clone()],
                _ => self.graphs.clone(),
            },
            sliders: match &self.view {
                View::Solid(s) => pairs(&s.dials.all),
                View::Graph(g) => pairs(&g.dials.all),
                _ => pairs(&self.sliders),
            },
            programs: self.kept(),
        }
    }

    /// What each name stands for, as it would be typed.
    fn named(&self) -> Vec<(String, String)> {
        let numbers = self.names.numbers.iter().map(|(n, v)| (n.clone(), v.typed()));
        let functions = self.names.functions.iter().map(|f| (format!("{}({})", f.name, f.params.join(",")), f.body.typed()));
        numbers.chain(functions).collect()
    }

    /// Replace state from a save. Non-finite numbers become 0.
    pub fn load(&mut self, s: Saved) -> Result<(), LoadError> {
        if s.version > STATE_VERSION {
            return Err(LoadError::NewerVersion(s.version));
        }
        *self = Self::new();
        self.mode = if s.mode == 1 { Mode::Rpn } else { Mode::Algebraic };
        self.names.angle = AngleMode::from_u8(s.angle_mode);
        // Functions may use one another in any order, so go round until no more fit.
        let mut left = s.names;
        loop {
            let before = left.len();
            left.retain(|l| self.names.enter(l).is_err());
            if left.is_empty() || left.len() == before {
                break;
            }
        }
        self.graphs = s.graphs;
        self.sliders = s.sliders.into_iter().filter(|s| s.1.is_finite()).take(12).map(|(name, value)| Slider { name, value }).collect();
        self.programs = s.programs.into_iter().filter(|p| p.len() <= 2 * LONGEST).take(PROGRAMS).collect();
        self.base = NumberBase::from_u8(s.number_base);
        self.memory = s.memory.map(clean);
        let ans = clean(s.ans);
        // The full answer, unless an older app has been at the rounded one since.
        self.names.ans = match self.names.answer(&s.exact) {
            Ok(Answer::Value(v)) if same(v.num.to_f64(), ans) => v,
            _ => Value::from(ans),
        };
        self.rpn = RpnStack::from_registers(s.stack, s.last_x);
        self.history = s.history.into_iter().filter(|h| h.result.is_finite()).collect();
        let excess = self.history.len().saturating_sub(HISTORY_MAX);
        self.history.drain(..excess);
        Ok(())
    }

    // ---- input ----

    pub fn on_key(&mut self, key: Key) -> Action {
        self.error = None;
        if !matches!(self.view, View::Sums) {
            self.on_view_key(key);
            return Action::Stay;
        }
        match self.overlay {
            Overlay::Menu(menu) => {
                self.on_menu_key(menu, key);
                Action::Stay
            }
            Overlay::Store | Overlay::Recall => {
                self.on_register_key(key);
                Action::Stay
            }
            Overlay::None => self.on_main_key(key),
        }
    }

    /// Called by the shell when the saved data was locked read-only and the
    /// user chose "Overwrite unreadable save". Returns whether it was chosen
    /// since the last call.
    pub fn take_overwrite_request(&mut self) -> bool { core::mem::take(&mut self.overwrite_requested) }

    fn on_menu_key(&mut self, menu: MenuId, key: Key) {
        match key {
            // The same key again turns the page, and after the last one closes.
            Key::F(1) if menu != MenuId::More => self.overlay = menu.next().map_or(Overlay::None, Overlay::Menu),
            Key::Right if menu.next().is_some() => self.overlay = menu.next().map_or(Overlay::None, Overlay::Menu),
            Key::Left => {
                self.overlay = Overlay::Menu(match menu {
                    MenuId::Chance => MenuId::Stats,
                    MenuId::Stats => MenuId::Complex,
                    MenuId::Complex => MenuId::Grids,
                    MenuId::Grids => MenuId::Calculus,
                    MenuId::Calculus => MenuId::Algebra,
                    MenuId::Algebra => MenuId::Trig,
                    MenuId::Trig => MenuId::Math,
                    m => m,
                })
            }
            Key::F(n) => match MenuId::from_fkey(n) {
                Some(m) if m != menu => self.overlay = Overlay::Menu(m),
                _ => self.overlay = Overlay::None,
            },
            Key::Backspace => self.overlay = Overlay::None,
            Key::Char(c) => {
                if let Some(action) = menu.find(c) {
                    self.overlay = Overlay::None;
                    self.menu_action(action);
                }
            }
            _ => {}
        }
    }

    fn on_register_key(&mut self, key: Key) {
        match key {
            Key::Char(c) if c.is_ascii_digit() => {
                let r = c as usize - '0' as usize;
                if self.overlay == Overlay::Store {
                    self.store(r);
                } else {
                    self.recall(r);
                }
                self.overlay = Overlay::None;
            }
            k if k.is_back() => self.overlay = Overlay::None,
            _ => {}
        }
    }

    fn on_main_key(&mut self, key: Key) -> Action {
        match key {
            Key::F(4) => return Action::Leave,
            Key::F(2) => self.draw_graph(),
            Key::Char('D') => self.details(),
            Key::Char('P') => self.bits(),
            Key::F(n) => {
                if let Some(m) = MenuId::from_fkey(n) {
                    self.overlay = Overlay::Menu(m);
                }
            }
            Key::Char('M') => self.toggle_mode(),
            Key::Char('A') => self.names.angle = self.names.angle.cycle(),
            Key::Char('B') => self.base = self.base.cycle(),
            Key::Char('S') => self.overlay = Overlay::Store,
            Key::Char('K') => self.overlay = Overlay::Recall,
            Key::Char('C') => {
                self.remember_all();
                self.clear_all();
            }
            Key::Char('U') => self.undo(),
            Key::Char('?' | 'H') => self.view = View::Guide(Guide::default()),
            _ => match self.mode {
                Mode::Algebraic => self.alg_key(key),
                Mode::Rpn => self.rpn_key(key),
            },
        }
        Action::Stay
    }

    fn alg_key(&mut self, key: Key) {
        match key {
            Key::Enter => self.alg_evaluate(),
            Key::Backspace => {
                self.remember_line(false);
                if let Some(c) = self.input[..self.at].chars().next_back() {
                    self.at -= c.len_utf8();
                    self.input.remove(self.at);
                }
                self.browse = None;
            }
            // A space is for `60 mph in km/h`; it means nothing at the start.
            Key::Char(' ') if self.at == 0 => {}
            Key::Left => self.at -= self.input[..self.at].chars().next_back().map_or(0, char::len_utf8),
            Key::Right => self.at += self.input[self.at..].chars().next().map_or(0, char::len_utf8),
            Key::Up => self.browse_history(-1),
            Key::Down => self.browse_history(1),
            Key::Char(c) if is_expression_char(c) => {
                self.remember_line(true);
                self.insert(&String::from(c));
            }
            _ => {} // ignored, never quits
        }
    }

    fn rpn_key(&mut self, key: Key) {
        self.remember(Past::Stack(self.rpn.clone()));
        let r = match key {
            Key::Char(c) if c.is_ascii_digit() => {
                self.rpn.digit(c);
                Ok(())
            }
            Key::Char('.') => {
                self.rpn.decimal_point();
                Ok(())
            }
            Key::Char('e') => {
                self.rpn.exponent();
                Ok(())
            }
            Key::Enter | Key::Char('=') => {
                self.rpn.enter();
                Ok(())
            }
            Key::Backspace => {
                self.rpn.backspace();
                Ok(())
            }
            Key::Char(' ') => {
                self.rpn.clear_x();
                Ok(())
            }
            Key::Char('n') => {
                self.rpn.change_sign();
                Ok(())
            }
            Key::Char('x') => {
                self.rpn.swap_xy();
                Ok(())
            }
            Key::Char('r') | Key::Down => {
                self.rpn.roll_down();
                Ok(())
            }
            Key::Char('u') | Key::Up => {
                self.rpn.roll_up();
                Ok(())
            }
            Key::Char('l') => {
                self.rpn.recall_last_x();
                Ok(())
            }
            Key::Char('!') => self.rpn_unary(Func::Factorial),
            Key::Char(c) => match Op::from_char(c) {
                Some(op) => {
                    self.rpn.finish_entry();
                    let (y, x) = (self.rpn.y(), self.rpn.x());
                    let r = self.rpn.apply_binary(op);
                    if r.is_ok() {
                        self.print(format!("{}{c}{}", operand(y), operand(x)), self.rpn.x());
                    }
                    r
                }
                None => Ok(()),
            },
            _ => Ok(()),
        };
        self.show(r);
    }

    fn rpn_unary(&mut self, f: Func) -> Result<(), CalcError> {
        self.rpn.finish_entry();
        let x = self.rpn.x();
        let r = self.rpn.apply_unary(f, self.names.angle);
        if r.is_ok() && !f.is_constant() {
            let x = format_number(x, NumberBase::Decimal);
            let text = match f {
                Func::Square | Func::Cube | Func::Factorial => format!("({x}){}", f.alg_insert()),
                _ => format!("{}{x})", f.alg_insert()),
            };
            self.print(text, self.rpn.x());
        }
        r
    }

    /// Put a line on the tape.
    fn print(&mut self, expr: String, result: f64) {
        self.print_words(expr, result, String::new());
    }

    fn print_words(&mut self, expr: String, result: f64, answer: String) {
        self.history.push(HistoryEntry { expr, result, answer });
        if self.history.len() > HISTORY_MAX {
            self.history.remove(0);
        }
    }

    fn set_input(&mut self, s: String) {
        self.at = s.len();
        self.input = s;
    }

    fn show(&mut self, r: Result<(), CalcError>) {
        if let Err(e) = r {
            self.error = Some(e.message());
        }
    }

    fn menu_action(&mut self, action: MenuAction) {
        match action {
            MenuAction::Func(f) => match self.mode {
                Mode::Algebraic => self.alg_function(f),
                Mode::Rpn => {
                    let r = self.rpn_unary(f);
                    self.show(r);
                }
            },
            MenuAction::Type(text) => {
                if self.mode == Mode::Rpn {
                    self.toggle_mode();
                }
                self.alg_insert(text);
            }
            MenuAction::Details => self.details(),
            MenuAction::Bits => self.bits(),
            MenuAction::Names => self.list_names(),
            MenuAction::Money => self.view = View::Money(alloc::boxed::Box::new(self.money.clone())),
            MenuAction::Guide => self.view = View::Guide(Guide::default()),
            MenuAction::Programs => self.view = View::Programs(Desk::List(0, false)),
            MenuAction::Sheet => {
                // The last answer, if it was one and nothing else is being typed.
                let from = self.names.ans.num.grid().filter(|_| self.input.is_empty());
                self.view = View::Sheet(Sheet::new(from));
            }
            MenuAction::ForgetNames => {
                self.remember_all();
                self.names.numbers.clear();
                self.names.functions.clear();
                self.graphs.clear();
            }
            MenuAction::ChangeSign => match self.mode {
                Mode::Algebraic => {
                    if self.input.is_empty() {
                        self.alg_insert("-");
                    } else {
                        let wrapped = format!("-({})", self.input);
                        if wrapped.chars().count() <= MAX_INPUT {
                            self.set_input(wrapped);
                        }
                    }
                }
                Mode::Rpn => self.rpn.change_sign(),
            },
            MenuAction::Store => self.overlay = Overlay::Store,
            MenuAction::Recall => self.overlay = Overlay::Recall,
            MenuAction::ClearMemory => self.memory = [0.0; 10],
            MenuAction::ToggleMode => self.toggle_mode(),
            MenuAction::CycleAngle => self.names.angle = self.names.angle.cycle(),
            MenuAction::CycleBase => self.base = self.base.cycle(),
            MenuAction::OverwriteSaved => self.overwrite_requested = true,
        }
    }

    // ---- going back ----

    fn remember(&mut self, p: Past) {
        self.typing = false;
        if self.past.len() >= BACK {
            self.past.remove(0);
        }
        self.past.push(p);
    }

    fn remember_line(&mut self, typing: bool) {
        if !(typing && self.typing) {
            self.remember(Past::Line(self.input.clone(), self.at));
        }
        self.typing = typing;
    }

    fn remember_all(&mut self) {
        self.remember(Past::All(alloc::boxed::Box::new(Before { input: self.input.clone(), ans: self.names.ans.clone(), last: self.last.clone(), numbers: self.names.numbers.clone(), functions: self.names.functions.clone(), tape: self.history.len() })));
    }

    fn undo(&mut self) {
        self.typing = false;
        self.browse = None;
        match self.past.pop() {
            None => self.error = Some("Nothing to take back".into()),
            Some(Past::Line(input, at)) => (self.input, self.at) = (input, at),
            Some(Past::Stack(rpn)) => self.rpn = rpn,
            Some(Past::All(b)) => {
                let Before { input, ans, last, numbers, functions, tape } = *b;
                self.set_input(input);
                (self.names.ans, self.last) = (ans, last);
                (self.names.numbers, self.names.functions) = (numbers, functions);
                // The sum it printed goes too.
                self.history.truncate(tape);
            }
        }
    }

    /// Put the cursor where a line stops making sense.
    fn point(&mut self, e: &CalcError) {
        let place = match e {
            CalcError::Unknown(n) => self.input.match_indices(n.as_str()).find(|(i, w)| {
                let letter = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
                !letter(self.input[..*i].chars().next_back()) && !letter(self.input[i + w.len()..].chars().next())
            }).map(|(i, w)| i + w.len()),
            CalcError::Syntax | CalcError::Parse => {
                let line = self.prepared();
                // What was put in front isn't on the line.
                let extra = if parser::continues_ans(&self.input) { 3 } else { 0 };
                let n = crate::expr::reads_to(&line, &|n| self.names.known(n)).saturating_sub(extra);
                Some(self.input.char_indices().nth(n).map_or(self.input.len(), |c| c.0))
            }
            _ => None,
        };
        self.at = place.unwrap_or(self.at);
    }

    /// From a menu: a step of its own.
    fn alg_insert(&mut self, s: &str) {
        self.remember_line(false);
        self.insert(s);
    }

    fn insert(&mut self, s: &str) {
        self.browse = None;
        if self.input.chars().count() + s.chars().count() <= MAX_INPUT {
            self.input.insert_str(self.at, s);
            self.at += s.len();
        }
    }

    /// Insert a function chosen from a menu so that it can't fuse with what is
    /// already typed: 1/x after 5 used to read "51/(", and 10^x "510^(".
    fn alg_function(&mut self, f: Func) {
        let last = self.input[..self.at].trim_end().chars().last();
        let after_letter = last.is_some_and(|c| c.is_ascii_alphabetic());
        let after_digit = last.is_some_and(|c| c.is_ascii_digit() || c == '.');
        let after_operand = after_letter || after_digit || matches!(last, Some(')' | ']' | '!' | 'π'));
        let text = match f {
            Func::Reciprocal if after_operand => String::from("^-1"),
            Func::Exp10 if after_operand => String::from("*10^("),
            // "2e" followed by a digit would become a power of ten.
            Func::E if after_letter || after_digit => String::from("*e"),
            Func::Square | Func::Cube | Func::Factorial => String::from(f.alg_insert()),
            _ if after_letter => format!("*{}", f.alg_insert()),
            _ => String::from(f.alg_insert()),
        };
        self.alg_insert(&text);
    }

    /// The input as it is worked out: carrying on from the last answer, and
    /// with the brackets at the end closed. Menu functions open one.
    fn prepared(&self) -> String {
        let mut expr = if parser::continues_ans(&self.input) {
            format!("ans{}", self.input.trim_start())
        } else {
            self.input.clone()
        };
        let mut open = Vec::new();
        for ch in expr.chars() {
            match ch {
                '(' => open.push(')'),
                '[' => open.push(']'),
                ')' | ']' => {
                    open.pop();
                }
                _ => {}
            }
        }
        expr.extend(open.into_iter().rev());
        expr
    }

    fn alg_evaluate(&mut self) {
        if self.input.trim().is_empty() {
            // Nothing typed: the last sum comes back, to change or run again.
            self.browse = None;
            return self.browse_history(-1);
        }
        let expr = self.prepared();
        let past = self.past.len();
        self.remember_all();
        match self.names.enter(&expr) {
            Ok(a) => {
                // Only what a rounded number can't say is printed in words.
                let rounded = clean(self.ans());
                let words = match &a {
                    Answer::Value(v) if v.is_plain() && v.fraction().is_none() && v.text(NumberBase::Decimal) == format_number(rounded, NumberBase::Decimal) => String::new(),
                    Answer::Value(v) => v.fraction().filter(|_| v.is_plain()).unwrap_or(v.text(NumberBase::Decimal)),
                    a => self.words(a),
                };
                self.print_words(expr, rounded, ellipsize(&words, 60));
                self.last = Some(a);
                self.set_input(String::new());
                self.browse = None;
            }
            Err(e) => {
                self.past.truncate(past);
                self.point(&e);
                self.error = Some(e.message());
            }
        }
    }

    // ---- the other screens ----

    /// Draw what is typed, with the curves from before; with nothing typed, just those.
    fn draw_graph(&mut self) {
        let text = self.prepared();
        if text.trim().is_empty() {
            let points = match (&self.last, &self.names.ans.num) {
                (Some(Answer::Roots { roots, .. }), _) if roots.iter().any(|r| !r.is_real()) => roots.clone(),
                (_, n @ Num::Complex(_)) => alloc::vec![crate::eval::Root::from_pair(crate::complex::pair(n))],
                _ => Vec::new(),
            };
            if !points.is_empty() {
                self.view = View::Plane(Plane { points, at: 0 });
                return;
            }
        }
        // A formula that was worked out, over what it came from.
        if let (true, Some(Answer::Formula { node, .. })) = (text.trim().is_empty(), &self.last) {
            let mut lines = alloc::vec![node.text()];
            if let Some(Ok(crate::expr::Line::Sum(Node::Call(_, args)))) = self.history.last().map(|h| self.names.parse(&h.expr)) {
                lines.insert(0, args[0].text());
            }
            // Slopes and areas are in radians, so the picture is too.
            let radians = crate::eval::Names { angle: AngleMode::Radians, ..self.names.clone() };
            if let Ok(g) = Graph::new(&radians, &lines, &self.sliders) {
                self.view = View::Graph(alloc::boxed::Box::new(g));
                return;
            }
        }
        // A list or pairs of numbers, typed or the last answer, is drawn as data.
        let typed = if text.trim().is_empty() { Some(self.names.ans.num.clone()) } else { self.names.answer(&text).ok().and_then(|a| if let Answer::Value(v) | Answer::Named(_, v) = a { Some(v.num) } else { None }) };
        if let Some(Num::Grid(g)) = &typed {
            match Data::new(g) {
                Some(d) => self.view = View::Data(alloc::boxed::Box::new(d)),
                None => self.error = Some("F2 draws a list, or two rows or columns".into()),
            }
            return;
        }
        let line = if text.trim().is_empty() { self.graphs.last().cloned().unwrap_or_default() } else { text.clone() };
        match Solid::read(&self.names, line.trim(), &self.sliders) {
            Some(Ok(s)) => {
                self.graphs = alloc::vec![s.text.clone()];
                self.view = View::Solid(alloc::boxed::Box::new(s));
                return;
            }
            Some(Err(e)) => {
                self.error = Some(e.message());
                return;
            }
            None => {}
        }
        let mut lines = self.graphs.clone();
        if !text.trim().is_empty() {
            let line = String::from(text.trim());
            lines.retain(|l| *l != line);
            lines.push(line);
        }
        let first = lines.len().saturating_sub(crate::graph::MOST);
        lines.drain(..first);
        let made = Graph::new(&self.names, &lines, &self.sliders).or_else(|e| match lines.last() {
            // An old curve may use a name that is gone. The new one can stand alone.
            Some(l) if lines.len() > 1 => Graph::new(&self.names, core::slice::from_ref(l), &self.sliders),
            _ => Err(e),
        });
        match made {
            Ok(g) => {
                self.graphs = g.lines();
                self.view = View::Graph(alloc::boxed::Box::new(g));
            }
            Err(e) => self.error = Some(e.message()),
        }
    }

    fn bits(&mut self) {
        let v = match self.mode {
            Mode::Algebraic => self.names.ans.shown_num(),
            Mode::Rpn => Num::Real(self.current_value()),
        };
        let whole = match &v {
            Num::Exact(r) => r.to_i64().or_else(|| r.top().to_u64().filter(|_| r.is_whole() && !r.is_negative()).map(|v| v as i64)),
            Num::Real(v) => Some(*v as i64).filter(|w| *w as f64 == *v),
            Num::Grid(_) | Num::Complex(_) => None,
        };
        match whole {
            Some(v) => self.view = View::Bits(Bits::new(v)),
            None => self.error = Some("Only whole numbers have bits to flip".into()),
        }
    }

    fn list_names(&mut self) {
        let parts = self.named();
        if parts.is_empty() {
            self.error = Some("None yet. Try r=4 or f(x)=x^2".into());
        } else {
            self.view = View::Page(Page { title: "Names".into(), parts, top: 0 });
        }
    }

    /// Everything there is to say about the last answer.
    fn details(&mut self) {
        if self.mode == Mode::Rpn {
            self.toggle_mode();
        }
        let mut parts: Vec<(String, String)> = Vec::new();
        let mut title = String::from("All about the answer");
        let mut add = |h: &str, t: String| parts.push((h.into(), t));
        match &self.last {
            Some(Answer::Formula { node, steps, note }) => {
                title = "Step by step".into();
                for (rule, line) in steps {
                    add(rule, line.clone());
                }
                add("So the answer is", node.text());
                if !note.is_empty() {
                    add("", String::from(*note));
                }
            }
            Some(Answer::Roots { name, roots, note }) => {
                title = "Answers".into();
                for r in roots {
                    let (text, rounded) = (&r.text, crate::eval::Root::from_pair((r.re, r.im)).text);
                    let more = if rounded == *text { String::new() } else { format!("about {rounded}") };
                    add("", format!("{name} = {text}"));
                    if !more.is_empty() {
                        add("", more);
                    }
                }
                if !note.is_empty() {
                    add("", String::from(*note));
                }
            }
            Some(Answer::Worked { value, steps }) => {
                title = "Step by step".into();
                steps.iter().for_each(|(what, how)| add(what, how.clone()));
                add("So the answer is", value.num.grid().map_or_else(|| value.num.short(), |g| g.lines()));
            }
            Some(Answer::Together { solutions, steps, note }) => {
                title = if steps.is_empty() { "Answers".into() } else { "Step by step".into() };
                steps.iter().for_each(|(what, how)| add(what, how.clone()));
                for (i, s) in solutions.iter().enumerate() {
                    let lines: Vec<String> = s.iter().map(|(n, v)| format!("{n} = {v}")).collect();
                    add(&if solutions.len() > 1 { format!("Answer {}", i + 1) } else { "So".into() }, lines.join("\n"));
                }
                if !note.is_empty() {
                    add("", String::from(*note));
                }
            }
            _ => about(&self.names.ans, &mut add),
        }
        self.view = View::Page(Page { title, parts, top: 0 });
    }

    fn on_view_key(&mut self, key: Key) {
        if let View::Programs(_) = self.view {
            let View::Programs(desk) = core::mem::replace(&mut self.view, View::Sums) else { return };
            if let Some(next) = self.on_desk_key(desk, key) {
                self.view = View::Programs(next);
            }
            return;
        }
        let close = matches!(key, Key::F(4) | Key::Backspace);
        match &mut self.view {
            View::Sums | View::Programs(_) => {}
            View::Money(m) => match key {
                Key::F(4) => {
                    self.money = (**m).clone();
                    self.view = View::Sums;
                }
                Key::F(1) => **m = Money::new(!m.saving),
                Key::F(2) => (m.table, m.top) = (!m.table, 0),
                Key::F(3) => {
                    // The marked number goes back to the sums.
                    let v = m.text[m.at].clone();
                    self.money = (**m).clone();
                    self.view = View::Sums;
                    if self.mode == Mode::Rpn {
                        self.toggle_mode();
                    }
                    self.alg_insert(&v);
                }
                Key::Up if m.table => m.top = m.top.saturating_sub(1),
                Key::Down if m.table => m.top = (m.top + 1).min(m.years(&self.names).len().saturating_sub(1)),
                Key::Up | Key::Left => m.go(-1),
                Key::Down | Key::Right => m.go(1),
                Key::Enter => m.solve(m.at, &self.names),
                Key::Backspace => m.backspace(),
                Key::Char(c) if is_expression_char(c) => m.key(c),
                _ => {}
            },
            View::Guide(g) => match key {
                Key::Up => g.go(-1),
                Key::Down => g.go(1),
                Key::Left => g.turn(-1),
                Key::Right => g.turn(1),
                Key::Backspace if !g.asked.is_empty() => g.ask(None),
                Key::Char(c) if c == ' ' || c.is_ascii_graphic() => g.ask(Some(c)),
                Key::Enter => {
                    let Some(f) = g.found().get(g.at).copied() else { return };
                    let line = f.lines().get(g.line).copied();
                    self.view = View::Sums;
                    match (f.opens(), line) {
                        (Some(a), _) => self.menu_action(a),
                        (None, Some(l)) => {
                            if self.mode == Mode::Rpn {
                                self.toggle_mode();
                            }
                            self.remember_line(false);
                            let (draw, l) = l.strip_prefix("F2 ").map_or((false, l), |l| (true, l));
                            self.set_input(l.into());
                            // A picture is worth seeing at once. A sum waits, to be changed.
                            if draw {
                                self.draw_graph();
                            }
                        }
                        _ => {}
                    }
                }
                _ if close => self.view = View::Sums,
                _ => {}
            },
            View::Page(p) => match key {
                Key::Down => p.top = (p.top + 1).min(p.most()),
                Key::Up => p.top = p.top.saturating_sub(1),
                Key::Right | Key::Char(' ') => p.top = (p.top + 12).min(p.most()),
                Key::Left => p.top = p.top.saturating_sub(12),
                _ if close || key == Key::Enter => self.view = View::Sums,
                _ => {}
            },
            View::Bits(b) => match key {
                Key::Left => b.go(1),
                Key::Right => b.go(-1),
                Key::Up => b.go(8),
                Key::Down => b.go(-8),
                Key::Enter => {
                    // What is on the screen becomes the answer.
                    let v = b.unsigned();
                    self.names.ans = Value::from(Rat::new(false, crate::big::Nat::from(v), crate::big::Nat::one()).unwrap_or(Rat::zero()));
                    self.last = None;
                    if self.mode == Mode::Rpn {
                        self.rpn.push_value(v as f64);
                    }
                    self.view = View::Sums;
                }
                Key::Char(c) => {
                    b.key(c);
                }
                _ if close => self.view = View::Sums,
                _ => {}
            },
            View::Solid(s) => match key {
                Key::F(_) | Key::Backspace => {
                    self.sliders = s.dials.all.clone();
                    self.view = View::Sums;
                }
                Key::Left => s.turn(10, 0),
                Key::Right => s.turn(-10, 0),
                Key::Up => s.turn(0, 10),
                Key::Down => s.turn(0, -10),
                Key::Enter => s.dials.next(),
                Key::Char(c) => match c.to_ascii_lowercase() {
                    '+' | '=' => s.zoom(0.5),
                    '-' => s.zoom(2.0),
                    '[' | '<' | '(' => s.slide(-1.0),
                    ']' | '>' | ')' => s.slide(1.0),
                    ' ' | 'n' => s.next_look(),
                    'p' => s.spinning = !s.spinning,
                    't' => s.from_above(),
                    'h' | 'm' => s.to_top(true),
                    'l' => s.to_top(false),
                    'v' => s.volume(),
                    'a' => s.go(-1, 0),
                    'd' => s.go(1, 0),
                    'w' => s.go(0, 1),
                    's' => s.go(0, -1),
                    _ => {}
                },
            },
            View::Data(d) => match key {
                Key::F(_) | Key::Backspace => self.view = View::Sums,
                Key::Left => d.go(-1),
                Key::Right => d.go(1),
                Key::Down | Key::Enter | Key::Char(' ') => d.turn(1),
                Key::Up => d.turn(-1),
                Key::Char(c) => match c.to_ascii_lowercase() {
                    '+' | '=' => d.more_bars(1),
                    '-' => d.more_bars(-1),
                    'n' | 'r' => d.extra = !d.extra,
                    'b' => d.best(),
                    'd' => {
                        let page = Page { title: d.title().into(), parts: d.about(), top: 0 };
                        self.view = View::Page(page);
                    }
                    's' => d.said = match &d.fit {
                        Some(f) => match self.names.enter(&format!("fit(x)={}", f.typed)) {
                            Ok(_) => "Kept: now fit(10) tells you what to expect".into(),
                            Err(e) => e.message(),
                        },
                        None => "Up and down pick a curve first".into(),
                    },
                    _ => {}
                },
            },
            View::Plane(p) => match key {
                Key::Right | Key::Down | Key::Enter => p.at = (p.at + 1) % p.points.len(),
                Key::Left | Key::Up => p.at = (p.at + p.points.len() - 1) % p.points.len(),
                Key::F(_) | Key::Backspace => self.view = View::Sums,
                _ => {}
            },
            View::Sheet(s) => match key {
                Key::F(4) => self.view = View::Sums,
                Key::F(1) => {
                    let text = s.text();
                    self.view = View::Sums;
                    if self.mode == Mode::Rpn {
                        self.toggle_mode();
                    }
                    if self.input.chars().count() + text.chars().count() > MAX_INPUT {
                        self.error = Some("Too long to type in: give it a name".into());
                        // It is worked out here instead, and waits as the last answer.
                        if self.names.enter(&text).is_ok() {
                            self.last = None;
                            self.error = Some("Kept as ans: it was too long for the line".into());
                        }
                    } else {
                        self.alg_insert(&text);
                    }
                }
                Key::F(2) => s.add_col(),
                Key::F(3) => s.add_row(),
                Key::Char('X') => s.drop_row(),
                Key::Char('Y') => s.drop_col(),
                Key::Char('T') => {
                    let turned = self.names.answer(&format!("tr({})", s.text()));
                    if let Ok(Answer::Value(v)) = turned {
                        *s = Sheet::new(v.num.grid());
                    }
                }
                Key::Up => s.go(-1, 0),
                Key::Down => s.go(1, 0),
                Key::Left => s.go(0, -1),
                Key::Right => s.go(0, 1),
                Key::Enter | Key::Char(',') => s.next(),
                Key::Backspace => {
                    s.cell().pop();
                }
                Key::Char(c) if is_expression_char(c) && !matches!(c, ';' | '=' | '[' | ']') && s.cell().len() < 40 => s.cell().push(c),
                _ => {}
            },
            View::Graph(g) => match key {
                _ if close || key == Key::F(2) => {
                    self.graphs = g.lines();
                    self.sliders = g.dials.all.clone();
                    self.view = View::Sums;
                }
                Key::Left if g.table => {}
                Key::Right if g.table => {}
                Key::Up if g.table => g.go_row(-1),
                Key::Down if g.table => g.go_row(1),
                Key::Left => g.go(-4),
                Key::Right => g.go(4),
                Key::Char(',') => g.go(-1),
                Key::Char('.') => g.go(1),
                Key::Up => g.next_curve(-1),
                Key::Down => g.next_curve(1),
                Key::Enter => g.next_slider(),
                Key::Char('[' | '<' | '(') => g.slide(-1.0),
                Key::Char(']' | '>' | ')') => g.slide(1.0),
                Key::Char('k' | 'K') => {
                    let all = g.dials.lines();
                    if all.is_empty() {
                        g.slide(0.0);
                    } else {
                        // The letters are worth that from now on, and the curve stays.
                        all.iter().for_each(|l| drop(self.names.enter(l)));
                        self.graphs = g.lines();
                        self.sliders.clear();
                        self.view = View::Sums;
                        self.error = Some(format!("Kept {}", all.join(", ")));
                    }
                }
                Key::Char(c) => match c.to_ascii_lowercase() {
                    '+' | '=' | 'i' => g.zoom(0.5),
                    '-' | 'o' => g.zoom(2.0),
                    'f' | ' ' => g.fit(),
                    'r' => g.to_root(),
                    'm' => g.to_turn(),
                    'x' => g.to_crossing(),
                    'a' => g.mark_area(),
                    's' => g.slope(),
                    'q' => g.square(),
                    'p' => g.toggle_play(),
                    't' => g.table = !g.table,
                    'd' => {
                        if !g.remove() {
                            self.graphs.clear();
                            self.view = View::Sums;
                        }
                    }
                    _ => {}
                },
                _ => {}
            },
        }
    }

    // ---- programs ----

    pub fn programs(&self) -> &[String] { &self.programs }

    /// The user's programs with the one that is being written among them.
    fn kept(&self) -> Vec<String> {
        let mut all = self.programs.clone();
        let mut desk = match &self.view {
            View::Programs(d) => Some(d),
            _ => None,
        };
        while let Some(Desk::Run(r)) = desk {
            desk = Some(&r.from);
        }
        if let Some(Desk::Write(p)) = desk {
            keep(&mut all, p);
        }
        all
    }

    fn source(&self, i: usize) -> &str { self.programs.get(i).map_or_else(|| SAMPLES[(i - self.programs.len()).min(SAMPLES.len() - 1)], String::as_str) }

    /// Start it, or go where the mistake is.
    fn start(&mut self, source: String, from: Desk) -> Desk {
        // So that the dice fall differently next time.
        crate::stats::roll(&self.names.dice);
        match Machine::new(&source, &self.names) {
            Ok(machine) => Desk::Run(alloc::boxed::Box::new(Run { machine, source, from, note: String::new(), back: 0 })),
            Err(t) => {
                let mut pad = if let Desk::Write(p) = from { p } else { Pad::new(&source, None) };
                pad.blame(t);
                Desk::Write(pad)
            }
        }
    }

    /// Where a key leads from here. `None` is back to the sums.
    fn on_desk_key(&mut self, desk: Desk, key: Key) -> Option<Desk> {
        match desk {
            Desk::List(at, sure) => {
                let count = self.programs.len() + SAMPLES.len();
                let own = at < self.programs.len();
                Some(match key {
                    Key::F(_) | Key::Backspace => return None,
                    Key::Up => Desk::List(at.saturating_sub(1), false),
                    Key::Down => Desk::List((at + 1).min(count - 1), false),
                    Key::Enter => self.start(self.source(at).into(), Desk::List(at, false)),
                    Key::Char('e' | 'E') | Key::Right => Desk::Write(Pad::new(self.source(at), own.then_some(at))),
                    Key::Char('n' | 'N') => Desk::Write(Pad { col: 2, ..Pad::new("# ", None) }),
                    Key::Char('x' | 'X') if own && sure => {
                        self.programs.remove(at);
                        Desk::List(at.min(count - 2), false)
                    }
                    Key::Char('x' | 'X') if own => Desk::List(at, true),
                    _ => Desk::List(at, false),
                })
            }
            Desk::Write(mut p) => {
                if let Some(i) = p.words {
                    p.words = match key {
                        Key::Up => Some((i + WORDS.len() - 1) % WORDS.len()),
                        Key::Down | Key::F(1) => Some((i + 1) % WORDS.len()),
                        Key::Enter => {
                            p.word(i);
                            None
                        }
                        // The first one that starts with it.
                        Key::Char(c) => WORDS.iter().position(|w| w.0.starts_with(c.to_ascii_lowercase())).or(Some(i)),
                        _ => None,
                    };
                    return Some(Desk::Write(p));
                }
                match key {
                    Key::F(1) => p.words = Some(0),
                    Key::F(2) => {
                        self.put_away(&mut p);
                        return Some(self.start(p.source(), Desk::Write(p)));
                    }
                    Key::F(3) => p.take(&mut self.held),
                    Key::F(_) => {
                        self.put_away(&mut p);
                        return Some(Desk::List(p.which.unwrap_or(0), false));
                    }
                    Key::Enter => p.enter(),
                    Key::Backspace => p.backspace(),
                    Key::Up => p.go(-1, 0),
                    Key::Down => p.go(1, 0),
                    Key::Left => p.go(0, -1),
                    Key::Right => p.go(0, 1),
                    Key::Char(c) if c == ' ' || c.is_ascii_graphic() => p.insert(c),
                    Key::Char(_) => {}
                }
                Some(Desk::Write(p))
            }
            Desk::Run(mut r) => {
                let leave = matches!(key, Key::F(1 | 3 | 4) | Key::Backspace);
                if let State::Asking(..) = r.machine.state {
                    match key {
                        Key::Char(c) if is_expression_char(c) && r.machine.typed.len() < 60 => r.machine.typed.push(c),
                        Key::Backspace if !r.machine.typed.is_empty() => {
                            r.machine.typed.pop();
                        }
                        Key::Enter => r.note = r.machine.reply().err().map_or(String::new(), |e| e.message()),
                        _ if leave => return Some(r.from),
                        _ => {}
                    }
                    return Some(Desk::Run(r));
                }
                let failed = if let State::Failed(t) = &r.machine.state { Some(t.clone()) } else { None };
                Some(match key {
                    Key::Up => {
                        r.back = (r.back + 1).min(400);
                        Desk::Run(r)
                    }
                    Key::Down => {
                        r.back = r.back.saturating_sub(1);
                        Desk::Run(r)
                    }
                    Key::F(2) | Key::Char('r' | 'R') => self.start(r.source, r.from),
                    // To the line that went wrong.
                    Key::Enter if failed.is_some() => {
                        let mut pad = match r.from {
                            Desk::Write(p) => p,
                            Desk::List(at, _) => Pad::new(&r.source, (at < self.programs.len()).then_some(at)),
                            Desk::Run(_) => Pad::new(&r.source, None),
                        };
                        failed.into_iter().for_each(|t| pad.blame(t));
                        Desk::Write(pad)
                    }
                    _ if leave || (key == Key::Enter && !r.machine.running()) => r.from,
                    _ => Desk::Run(r),
                })
            }
        }
    }

    fn put_away(&mut self, p: &mut Pad) { keep(&mut self.programs, p).into_iter().for_each(|i| p.which = Some(i)); }

    /// Up (-1) / Down (+1) through previous expressions.
    fn browse_history(&mut self, dir: i32) {
        if self.history.is_empty() {
            return;
        }
        let last = self.history.len() - 1;
        let next = match (self.browse, dir < 0) {
            (None, true) => Some(last),
            (None, false) => None,
            (Some(i), true) => Some(i.saturating_sub(1)),
            (Some(i), false) if i < last => Some(i + 1),
            (Some(_), false) => None,
        };
        self.browse = next;
        self.set_input(match next {
            Some(i) => self.history[i].expr.clone(),
            None => String::new(),
        });
    }

    fn current_value(&mut self) -> f64 {
        match self.mode {
            Mode::Algebraic => clean(self.ans()),
            Mode::Rpn => {
                self.rpn.finish_entry();
                self.rpn.x()
            }
        }
    }

    fn store(&mut self, r: usize) {
        let v = self.current_value();
        if let Some(slot) = self.memory.get_mut(r) {
            *slot = v;
        }
    }

    fn recall(&mut self, r: usize) {
        let Some(&v) = self.memory.get(r) else { return };
        match self.mode {
            Mode::Algebraic => {
                let text = format_exact(v);
                let after_number = self.input[..self.at].chars().last().is_some_and(|c| c.is_ascii_alphanumeric() || c == '.');
                let insert = if v < 0.0 || after_number { format!("({text})") } else { text };
                self.alg_insert(&insert);
            }
            Mode::Rpn => self.rpn.push_value(v),
        }
    }

    fn toggle_mode(&mut self) {
        match self.mode {
            Mode::Algebraic => {
                self.rpn.finish_entry();
                // Carry ans over only if it isn't already in X, so toggling
                // back and forth doesn't keep pushing the stack.
                let ans = clean(self.ans());
                if self.rpn.x() != ans {
                    self.rpn.push_value(ans);
                }
                self.mode = Mode::Rpn;
            }
            Mode::Rpn => {
                self.rpn.finish_entry();
                // The same number, so keep the exact one.
                if self.rpn.x() != self.ans() {
                    self.names.ans = Value::from(self.rpn.x());
                    self.last = None;
                }
                self.mode = Mode::Algebraic;
            }
        }
    }

    fn clear_all(&mut self) {
        match self.mode {
            Mode::Algebraic => {
                // The line first, and then the answer.
                if self.input.is_empty() {
                    self.names.ans = Value::from(Rat::zero());
                    self.last = None;
                }
                self.set_input(String::new());
                self.browse = None;
            }
            Mode::Rpn => self.rpn.clear_all(),
        }
    }
}

/// The parts of a number's page.
fn about(v: &Value, add: &mut dyn FnMut(&str, String)) {
    let n = v.shown_num();
    if let Num::Complex(_) = &n {
        add("The number", Value::from_num(n.clone()).fraction().unwrap_or(v.text(NumberBase::Decimal)));
        let (x, y) = crate::complex::pair(&n);
        add("How far from 0", format_number(x.hypot(y), NumberBase::Decimal));
        add("Its angle", format!("{} degrees\n{} radians", format_number(y.atan2(x).to_degrees(), NumberBase::Decimal), format_number(y.atan2(x), NumberBase::Decimal)));
        add("Mirrored", crate::complex::conj(&n).map(|c| Value::from_num(c).text(NumberBase::Decimal)).unwrap_or_default());
        return;
    }
    if let Num::Grid(g) = &n {
        if let Some(d) = Data::new(g).filter(|_| g.is_list() || g.rows.max(g.cols) > crate::grid::MOST_SIDE / 2) {
            d.about().into_iter().for_each(|(h, t)| add(&h, t));
        }
        add(&format!("{} by {}", g.rows, g.cols), g.lines());
        let mut none = Vec::new();
        if g.rows == g.cols && g.rows <= crate::grid::MOST_SIDE {
            if let Ok(d) = g.det(&mut none) {
                add("Determinant", d.short());
            }
            if let Ok(i) = g.inverse(&mut none) {
                add("Inverse", i.lines());
            }
        }
        return;
    }
    let unit = if v.is_plain() { String::new() } else { format!(" {}", v.unit_label()) };
    let Num::Exact(r) = &n else {
        let x = n.to_f64();
        add("Rounded, with all the digits it has", format!("{}{unit}", format_exact(x)));
        if x == core::f64::consts::PI {
            add("Pi goes on. The first thousand digits", pi_digits(1000));
        } else if let Some((a, b)) = near_fraction(x) {
            add("Very close to", format!("{a}/{b}"));
        }
        return;
    };
    add("Exactly", format!("{}{unit}", r.text()));
    if r.is_whole() {
        let digits = r.top().text().len();
        if digits > 6 {
            add("Digits", format!("{digits}"));
        }
        if let Some(m) = r.top().to_u64() {
            if m > 1 {
                let f = factors(m);
                let text: Vec<String> = f.iter().map(|&(p, k)| if k == 1 { format!("{p}") } else { format!("{p}^{k}") }).collect();
                if f.len() == 1 && f[0].1 == 1 { add("Prime", "Only 1 and itself divide it".into()) } else { add("Made of", text.join(" * ")) }
            }
            if !r.is_negative() {
                add("Hexadecimal", format!("0x{m:X}"));
                add("Binary", format!("0b{m:b}"));
                let root = r.top().sqrt();
                if m > 1 && root.mul(&root) == *r.top() {
                    add("A square", format!("{0} * {0}", root.text()));
                }
            }
        }
    } else {
        match r.long_division(1200) {
            Some((s, None)) => add("As a decimal", s),
            Some((s, Some(at))) => {
                add("As a decimal", format!("{}({})...", &s[..at], &s[at..]));
                add("The part in brackets repeats", format!("{} digits long", s.len() - at));
            }
            None => add("As a decimal", format!("{}...", format_exact(r.to_f64()))),
        }
        let whole = r.trunc();
        if !whole.is_zero() {
            if let Some(rest) = r.sub(&whole) {
                add("In whole and part", format!("{} and {}", whole.text(), rest.abs().text()));
            }
        }
    }
}

/// A small fraction that is remarkably close, by continued fractions.
fn near_fraction(x: f64) -> Option<(i64, i64)> {
    let (mut a, mut b) = ((1i64, 0i64), (x.floor() as i64, 1i64));
    if x.abs() > 1e6 {
        return None;
    }
    let mut left = x - x.floor();
    for _ in 0..12 {
        if (b.0 as f64 / b.1 as f64 - x).abs() < 1e-6 / b.1 as f64 && b.1 > 1 {
            return Some(b);
        }
        if left < 1e-9 {
            break;
        }
        let inverse = 1.0 / left;
        let k = inverse.floor();
        left = inverse - k;
        (a, b) = (b, (k as i64 * b.0 + a.0, k as i64 * b.1 + a.1));
        if b.1 > 100_000 {
            break;
        }
    }
    None
}

/// A number as part of a sum: a negative one needs brackets.
fn operand(v: f64) -> String {
    let s = format_number(v, NumberBase::Decimal);
    if v < 0.0 { format!("({s})") } else { s }
}

/// Characters that may be typed into an algebraic expression. Upper-case
/// letters are commands; arrows and other symbols are ignored.
fn pairs(all: &[Slider]) -> Vec<(String, f64)> { all.iter().map(|s| (s.name.clone(), s.value)).collect() }

fn is_expression_char(c: char) -> bool {
    c.is_ascii_digit()
        || c.is_ascii_lowercase()
        || matches!(c, '.' | '(' | ')' | '[' | ']' | '!' | 'π' | '=' | ',' | ';' | '<' | '>' | ' ')
        || Op::from_char(c).is_some()
}
