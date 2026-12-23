//! Everything the calculator can do, to look through, and things nature decided.

use alloc::string::String;
use alloc::vec::Vec;

use crate::menu::MenuAction;

pub struct Entry {
    pub topic: &'static str,
    pub name: &'static str,
    pub what: &'static str,
    /// Lines to try. One that starts with `F2 ` is to be drawn.
    pub lines: &'static [&'static str],
    /// Other words somebody might look for.
    pub also: &'static str,
    /// A screen of its own.
    pub opens: Option<MenuAction>,
}

const fn e(topic: &'static str, name: &'static str, what: &'static str, lines: &'static [&'static str], also: &'static str) -> Entry { Entry { topic, name, what, lines, also, opens: None } }
const fn o(topic: &'static str, name: &'static str, what: &'static str, opens: MenuAction, also: &'static str) -> Entry { Entry { topic, name, what, lines: &[], also, opens: Some(opens) } }

pub static ALL: &[Entry] = &[
    e("Numbers", "Fractions", "Kept whole, never rounded", &["1/3+1/4", "0.1+0.2", "2^-3"], "exact ratio decimal"),
    e("Numbers", "Percent", "The way you would say it", &["80+15%", "15% of 80", "120-25%"], "tip tax discount sale off"),
    e("Numbers", "The last answer", "ans stands for it, or start with a sign", &["ans*2", "*2"], "previous again continue"),
    e("Numbers", "Powers of ten", "e is for the zeros", &["1.5e6/3", "6e-3"], "scientific million billion exponent"),
    e("Numbers", "sqrt", "Square root. cbrt and root go further", &["sqrt(2)", "cbrt(27)", "root(81,4)"], "square root cube radical"),
    e("Numbers", "round", "To the nearest whole. floor goes down, ceil up", &["round(2.5)", "floor(-1.2)", "ceil(1.2)"], "whole integer"),
    e("Numbers", "abs", "How far from nothing", &["abs(-5)"], "absolute size positive"),
    e("Numbers", "min", "The smallest. max is the biggest", &["min(3,1,2)", "max(3,1,2)"], "least most largest"),
    e("Numbers", "when", "This if that is so, or else something else", &["when(3>2,10,20)", "F2 when(x<0,-x,x^2)"], "if condition piecewise else"),
    e("Whole numbers", "Factorial", "Every digit of it. D shows them", &["100!", "ncr(52,5)"], "! exclamation arrangements"),
    e("Whole numbers", "ncr", "Ways to choose. npr counts the order too", &["ncr(52,5)", "npr(5,2)"], "combinations permutations lottery choose"),
    e("Whole numbers", "prime", "Is it one? factor takes a number apart", &["prime(97)", "factor(360)"], "primes divisors"),
    e("Whole numbers", "gcd", "The biggest shared part, and lcm", &["gcd(84,36)", "lcm(4,6)"], "greatest common divisor least multiple"),
    e("Whole numbers", "mod", "What is left over, as clocks count", &["mod(17,5)", "mod(-7,3)", "17%5"], "remainder modulo"),
    e("Whole numbers", "Hex and binary", "Typed or asked for", &["255 in hex", "0xff+1", "10 in bin"], "base octal oct dec programmer"),
    e("Whole numbers", "xor", "Bit by bit. and, or work too", &["xor(12,10)", "and(12,10)", "or(12,10)"], "bitwise logic"),
    o("Whole numbers", "Bits", "See and flip each bit of the answer", MenuAction::Bits, "binary programmer shift"),
    e("Angles", "sin", "And cos, tan. A changes degrees or radians", &["sin(30)", "F2 sin(x)"], "sine cosine tangent trig triangle"),
    e("Angles", "asin", "Back from a sine to its angle", &["asin(0.5)", "acos(0.5)", "atan(1)"], "inverse arcsin arccos arctan"),
    e("Angles", "sinh", "The hyperbolic ones", &["sinh(1)", "cosh(0)", "tanh(1)", "asinh(1)", "acosh(2)", "atanh(0.5)"], "hyperbolic catenary"),
    e("Angles", "pi", "And a thousand digits of it, with D", &["pi", "2pi*6371"], "circle"),
    e("Logs", "ln", "The natural one. log is for tens, log2 for twos", &["ln(e^3)", "log(1000)", "log2(8)", "logb(81,3)"], "logarithm"),
    e("Logs", "e", "The number that is its own slope", &["e^2", "exp(1)", "exp10(3)"], "euler exponential"),
    e("Units", "Convert", "Say what it is, and in what you want it", &["60 mph in km/h", "72 f in c", "5 ft 11 in in cm"], "unit miles feet pounds change temperature"),
    e("Units", "Sums with units", "They multiply, divide, and refuse nonsense", &["70 kg*9.81 m/s^2", "100 km/(2 h)", "5 gb/(20 mb/(1 s)) in min"], "speed force physics download"),
    e("Algebra", "Solve", "Write the equation", &["x^2=2x+1", "3x+5=20", "cos(x)=x"], "equation unknown root solve("),
    e("Algebra", "Several at once", "As many equations as there are letters", &["2x+3y=7,x-y=1/2", "x^2+y^2=25,x+y=7"], "simultaneous system linear"),
    e("Algebra", "Where is it true?", "Ask with < or >", &["x^2<4", "(x-1)(x-3)>0"], "inequality less greater range"),
    e("Algebra", "factor", "A sum into a product", &["factor(x^4-16)", "factor(x^2-5x+6)"], "polynomial"),
    e("Algebra", "expand", "A product into a sum", &["expand((a+b)^3)"], "multiply out brackets"),
    e("Algebra", "apart", "A fraction into simpler ones", &["apart(1/(x^2-1))"], "partial fractions"),
    e("Algebra", "simplify", "The same, shorter", &["simplify(sin(x)^2+cos(x)^2)"], "tidy"),
    e("Calculus", "diff", "The slope: a formula, or at one place", &["diff(x^2*sin(x))", "diff(x^2,3)"], "derivative differentiate gradient rate"),
    e("Calculus", "int", "The area: a formula, or between two places", &["int(x*e^x)", "int(x^2,0,1)"], "integral integrate antiderivative"),
    e("Calculus", "limit", "Where it is heading", &["limit(sin(x)/x,0)", "limit((1+1/x)^x,inf)"], "infinity approach"),
    e("Calculus", "taylor", "Nearly the same, made of powers", &["taylor(cos(x),6)", "taylor(ln(x),1,4)"], "series approximation maclaurin"),
    e("Calculus", "sum", "Add up a whole row. prod multiplies", &["sum(k^2,k,1,100)", "prod(k,k,1,6)"], "sigma series total product"),
    e("Graphs", "Draw a curve", "Type it and press F2", &["F2 x^3-3x", "F2 1/x"], "plot graph function"),
    e("Graphs", "Shapes", "With x and y, or an angle t", &["F2 x^2+y^2=25", "F2 r=cos(5t)", "F2 [cos(3t),sin(2t)]"], "circle polar parametric implicit rose"),
    e("Graphs", "Shade", "Where something is so", &["F2 y>x^2-3", "F2 1<x^2+y^2<9"], "region inequality fill"),
    e("Graphs", "Dials", "Any other letter can be turned with [ and ]", &["F2 a*sin(b x)"], "slider parameter animate play"),
    e("Graphs", "In space", "Turn it with the arrows", &["F2 sin(x)*cos(y)", "F2 x^2-y^2", "F2 [cos(t),sin(t),t/9]"], "3d surface three dimensions"),
    e("Lists", "mean", "And median, mode", &["mean([3,1,4,1,5])", "median(3,1,4)", "mode([1,1,2])"], "average middle typical"),
    e("Lists", "sd", "How spread out. sdp when that is all of them", &["sd([3,1,4,1,5])", "sdp([3,1,4])", "var([3,1,4])", "varp([3,1,4])"], "standard deviation variance"),
    e("Lists", "quart", "A quarter of the way along", &["quart([1,2,3,4,5],1)"], "quartile percentile"),
    e("Lists", "sort", "In order. count says how many", &["sort([3,1,2])", "count([3,1,2])"], "order length number"),
    e("Lists", "Draw a list", "As bars, a box or a line", &["F2 [3,1,4,1,5,9,2,6]"], "histogram box plot chart bar"),
    e("Lists", "Best fit", "Two rows are points. B finds the curve", &["F2 [1,2,3,4,5;2,4,5,4,6]", "corr([1,2,3],[2,4,7])"], "regression line trend scatter correlation predict"),
    e("Chance", "randint", "Dice, from the device's own randomness", &["randint(1,6)", "randint(1,6,10)", "rand()"], "random dice coin roll"),
    e("Chance", "randnorm", "Made up, but like real measurements", &["F2 randnorm(170,9,200)"], "random normal bell simulate"),
    e("Chance", "normcdf", "The chance of being between two numbers", &["normcdf(-1,1)", "normpdf(0)", "invnorm(0.975)"], "normal bell curve probability z score"),
    e("Chance", "binompdf", "Exactly so many hits. binomcdf: or fewer", &["binompdf(10,1/2,5)", "binomcdf(10,1/2,5)"], "binomial coin probability"),
    e("Chance", "poissonpdf", "Things that happen now and then", &["poissonpdf(3,2)", "poissoncdf(3,2)"], "rare events rate"),
    e("Chance", "tcdf", "Small samples. chicdf and fcdf for the rest", &["tcdf(-2,2,10)", "tpdf(0,5)", "invt(0.975,10)", "chicdf(0,5,3)", "chipdf(2,3)", "invchi(0.95,3)", "fcdf(0,3,2,10)"], "student chi square distribution"),
    e("Chance", "ttest", "Is the difference real? D shows the working", &["ttest([5,6,7,8],5)", "ttest([5,6,7],[6,7,9])", "chitest([10,20;30,25])", "tint([4,5,6,7],95%)"], "significance p value hypothesis confidence interval"),
    e("Grids", "Matrix", "Commas along, semicolons down", &["[1,2;3,4]*[5;6]", "[1,2;3,4]^2"], "array multiply vector"),
    e("Grids", "inv", "Its inverse, and det", &["inv([1,2;3,4])", "det([1,2;3,4])"], "determinant matrix"),
    e("Grids", "rref", "Row reduce, step by step with D", &["rref([1,2,3;4,5,6])", "rank([1,2;2,4])"], "gauss elimination echelon"),
    e("Grids", "eig", "Eigenvalues", &["eig([2,1;1,2])", "trace([2,1;1,2])"], "eigen characteristic"),
    e("Grids", "tr", "Rows into columns. id makes one of ones", &["tr([1,2;3,4])", "id(3)"], "transpose identity"),
    e("Grids", "dot", "And cross, norm: arrows in space", &["dot([1,2,3],[4,5,6])", "cross([1,0,0],[0,1,0])", "norm([3,4])"], "vector product length"),
    o("Grids", "Fill in a grid", "Cell by cell", MenuAction::Sheet, "matrix table spreadsheet type"),
    e("Complex", "i", "The root of -1", &["sqrt(-4)", "(1+i)^10", "x^2=-9"], "imaginary complex"),
    e("Complex", "arg", "Its angle. Also re, im, conj, cis", &["arg(1+i)", "re(3+4i)", "im(3+4i)", "conj(3+4i)", "abs(3+4i)", "cis(60)"], "phase real imaginary conjugate"),
    e("Complex", "All the roots", "F2 puts them on the plane", &["x^5=1"], "unity plane"),
    o("Money", "Loans and savings", "Fill in four, it works out the fifth", MenuAction::Money, "mortgage interest loan savings payment bank finance"),
    e("Money", "payment", "Each month, for a loan", &["payment(200000,6%,30)"], "mortgage loan monthly"),
    e("Money", "grow", "What it becomes after some years", &["grow(1000,5%,10)"], "compound interest invest future"),
    e("Money", "npv", "Later money, in today's. The first is today", &["npv(8%,[-1000,400,400,400])", "irr([-1000,400,400,400])"], "present value return rate irr invest discount"),
    e("Yours", "Names", "Keep a number under a name", &["r=4", "r=6371 km"], "variable store remember"),
    e("Yours", "Functions", "Make your own", &["f(x)=x^2-2", "c(a,b)=sqrt(a^2+b^2)"], "define custom"),
    e("Yours", "One that calls itself", "In one line, the way the book has it", &["fib(n)=when(n<2,n,fib(n-1)+fib(n-2))"], "recursion fibonacci recursive"),
    o("Yours", "Programs", "Write them here, and run them", MenuAction::Programs, "code basic python turtle draw game loop"),
    o("Yours", "All your names", "What each one stands for", MenuAction::Names, "variables list"),
    o("The calculator", "All about the answer", "Every digit, its primes, how it was done", MenuAction::Details, "details steps working digits D"),
    o("The calculator", "Algebra or RPN", "Reverse Polish, with a real stack", MenuAction::ToggleMode, "hp reverse polish stack mode M"),
    o("The calculator", "Degrees or radians", "And gradians", MenuAction::CycleAngle, "angle mode A"),
];

/// Name, number, unit, and what it is. The 2022 CODATA values; those that define a unit are exact.
pub static NATURE: &[(&str, &str, &str, &str)] = &[
    ("lightspeed", "299792458", "m/s", "Speed of light"),
    ("gravity", "9.80665", "m/s^2", "Falling, on Earth"),
    ("newtong", "6.6743e-11", "m^3/kg/s^2", "How strongly mass pulls"),
    ("planck", "6.62607015e-34", "j*s", "Planck's constant"),
    ("hbar", "1.054571817e-34", "j*s", "The same over 2 pi"),
    ("boltzmann", "1.380649e-23", "j/k", "Warmth, per particle"),
    ("avogadro", "6.02214076e23", "", "Particles in a mole"),
    ("gasconst", "8.31446261815324", "j/k", "Of a mole of gas"),
    ("stefan", "5.670374419e-8", "w/m^2/k^4", "Glow of a warm thing"),
    ("echarge", "1.602176634e-19", "amp*s", "Charge of an electron"),
    ("electronmass", "9.1093837139e-31", "kg", "Mass of an electron"),
    ("protonmass", "1.67262192595e-27", "kg", "Mass of a proton"),
    ("bohr", "5.29177210544e-11", "m", "Radius of a hydrogen atom"),
    ("epsilon0", "8.8541878188e-12", "amp^2*s^4/kg/m^3", "Electricity in empty space"),
    ("mu0", "1.25663706127e-6", "kg*m/s^2/amp^2", "Magnetism in empty space"),
    ("soundspeed", "343", "m/s", "Sound in air, at 20 c"),
    ("earthmass", "5.972e24", "kg", "Mass of the Earth, about"),
    ("earthradius", "6371000", "m", "Radius of the Earth, about"),
    ("sunmass", "1.989e30", "kg", "Mass of the Sun, about"),
    ("moondistance", "384400000", "m", "To the Moon, on average"),
];

/// A thing nature decided, as it would be typed.
pub fn nature(name: &str) -> Option<String> { NATURE.iter().find(|n| n.0 == name).map(|n| if n.2.is_empty() { n.1.into() } else { alloc::format!("({}) {}", n.1, n.2) }) }

/// One line of the guide.
#[derive(Clone, Copy)]
pub enum Found {
    Entry(&'static Entry),
    Nature(usize),
}

impl Found {
    pub fn name(&self) -> &'static str { match self { Found::Entry(e) => e.name, Found::Nature(i) => NATURE[*i].0 } }

    pub fn what(&self) -> &'static str { match self { Found::Entry(e) => e.what, Found::Nature(i) => NATURE[*i].3 } }

    pub fn topic(&self) -> &'static str { match self { Found::Entry(e) => e.topic, Found::Nature(_) => "Nature" } }

    pub fn lines(&self) -> &'static [&'static str] {
        match self {
            Found::Entry(e) => e.lines,
            Found::Nature(i) => core::slice::from_ref(&NATURE[*i].0),
        }
    }

    pub fn opens(&self) -> Option<MenuAction> { if let Found::Entry(e) = self { e.opens } else { None } }
}

#[derive(Clone, Debug, Default)]
pub struct Guide {
    pub asked: String,
    pub at: usize,
    /// Which of its lines.
    pub line: usize,
}

impl Guide {
    /// What fits, best first; all of it in order when nothing is asked.
    pub fn found(&self) -> Vec<Found> {
        let all = ALL.iter().map(Found::Entry).chain((0..NATURE.len()).map(Found::Nature));
        let asked = self.asked.trim().to_lowercase();
        if asked.is_empty() {
            return all.collect();
        }
        let score = |f: &Found| -> usize {
            // Every word has to be somewhere; the name counts most.
            let (name, what, topic) = (f.name().to_lowercase(), f.what().to_lowercase(), f.topic().to_lowercase());
            let also = if let Found::Entry(e) = f { e.also } else { "constant physics science" };
            let starts = |text: &str, w: &str| text.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| t.starts_with(w));
            asked.split_whitespace().try_fold(0, |s, w| {
                let one = if name == w { 60 } else if name.starts_with(w) { 40 } else if starts(&name, w) { 25 } else if starts(also, w) { 15 } else if starts(&topic, w) { 10 } else if f.lines().iter().any(|l| starts(l, w)) { 8 } else if starts(&what, w) { 5 } else { 0 };
                (one > 0).then_some(s + one)
            }).unwrap_or(0)
        };
        let mut hits: Vec<(usize, Found)> = all.map(|f| (score(&f), f)).filter(|h| h.0 > 0).collect();
        hits.sort_by_key(|h| core::cmp::Reverse(h.0));
        hits.into_iter().map(|h| h.1).collect()
    }

    pub fn ask(&mut self, c: Option<char>) {
        match c {
            Some(c) if self.asked.len() < 24 => self.asked.push(c),
            Some(_) => {}
            None => {
                self.asked.pop();
            }
        }
        (self.at, self.line) = (0, 0);
    }

    pub fn go(&mut self, by: i32) {
        let most = self.found().len().saturating_sub(1);
        self.at = self.at.saturating_add_signed(by as isize).min(most);
        self.line = 0;
    }

    /// Another of its lines.
    pub fn turn(&mut self, by: i32) {
        let n = self.found().get(self.at).map_or(0, |f| f.lines().len()) as i32;
        if n > 0 {
            self.line = (self.line as i32 + by).rem_euclid(n) as usize;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calculator::View;
    use crate::expr::CALLS;
    use crate::{Calculator, Mode};
    use precursor_appkit_core::keys::Key;

    /// Nothing in here may be a promise that doesn't hold.
    #[test]
    fn every_line_works() {
        for e in ALL {
            assert!(e.lines.is_empty() == e.opens.is_some(), "{}", e.name);
            assert!(e.what.chars().count() <= 48 && e.name.chars().count() <= 24, "{} {}", e.name, e.what);
            for l in e.lines {
                let mut c = Calculator::new();
                let (draw, l) = l.strip_prefix("F2 ").map_or((false, *l), |l| (true, l));
                for k in l.chars() {
                    c.on_key(Key::Char(k));
                }
                c.on_key(if draw { Key::F(2) } else { Key::Enter });
                assert_eq!(c.error(), None, "{l}");
                assert_eq!(draw, !matches!(c.view(), View::Sums), "{l}");
                assert!(draw || !c.answer().0.is_empty(), "{l}");
            }
        }
    }

    #[test]
    fn every_function_is_in_it() {
        let lines: String = ALL.iter().flat_map(|e| e.lines).map(|l| alloc::format!(" {l} ")).collect();
        let missing: Vec<&&str> = CALLS.iter().chain(crate::stats::CHANCES).filter(|c| !lines.contains(&alloc::format!("{c}(")) && !matches!(**c, "solve" | "pick")).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn people_find_what_they_mean() {
        for (asked, want) in [("mortgage", "Loans and savings"), ("average", "mean"), ("derivative", "diff"), ("if", "when"), ("dice", "randint"), ("tip", "Percent"), ("standard dev", "sd"), ("speed of light", "lightspeed"), ("plot", "Draw a curve"), ("matrix inverse", "inv"), ("sin", "sin"), ("miles", "Convert"), ("fibonacci", "One that calls itself"), ("game", "Programs"), ("3d", "In space"), ("electron", "electronmass")] {
            let g = Guide { asked: asked.into(), ..Guide::default() };
            assert_eq!(g.found().first().map(|f| f.name()), Some(want), "{asked}");
        }
        assert!(Guide { asked: "zebra".into(), ..Guide::default() }.found().is_empty());
    }

    #[test]
    fn what_nature_decided() {
        let ask = |l: &str| {
            let mut c = Calculator::new();
            for k in l.chars() {
                    c.on_key(Key::Char(k));
                }
            c.on_key(Key::Enter);
            assert_eq!((c.error(), c.mode()), (None, Mode::Algebraic), "{l}");
            c.answer().0
        };
        for n in NATURE {
            assert!(ask(n.0).chars().any(|c| c.is_ascii_digit()), "{}", n.0);
        }
        assert_eq!(ask("lightspeed in km/h"), "1079252848.8 km/h");
        assert_eq!(ask("70 kg*gravity"), "686.4655 n");
        // From the pieces: how fast it takes to leave the Earth, and the time to the Moon.
        assert!(ask("sqrt(2newtong*earthmass/earthradius) in km/h").starts_with("4026"));
        assert!(ask("moondistance/lightspeed").starts_with("1.282"));
        assert!(ask("1/sqrt(epsilon0*mu0)").starts_with("299792458"));
        assert!(ask("planck/(2pi)/hbar").starts_with("1"));
        assert_eq!(ask("gasconst/avogadro/boltzmann"), "1");
        // A name of your own comes first.
        let mut c = Calculator::new();
        for k in "bohr=3".chars() { c.on_key(Key::Char(k)); }
        c.on_key(Key::Enter);
        for k in "bohr+1".chars() { c.on_key(Key::Char(k)); }
        c.on_key(Key::Enter);
        assert_eq!(c.answer().0, "4");
    }
}
