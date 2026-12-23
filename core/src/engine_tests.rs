//! What the engine must get right, and what it must refuse.

use crate::calculus::{integrate, Quick};
use crate::eval::{factors, is_prime, Answer, Names};
use crate::expr::{Known, Node};
use crate::functions::{AngleMode, NumberBase};

/// Every line in turn; the last one's answer as it would be read.
fn ask(lines: &[&str]) -> String {
    let mut n = Names::default();
    let mut out = String::new();
    for l in lines {
        out = match n.enter(l) {
            Ok(a) => say(&a),
            Err(e) => format!("! {}", e.message()),
        };
    }
    out
}

fn say(a: &Answer) -> String {
    match a {
        Answer::Value(v) => v.fraction().unwrap_or(v.text(NumberBase::Decimal)),
        Answer::InBase(v, b) => v.text(*b),
        Answer::Roots { roots, .. } => roots.iter().map(|r| r.0.clone()).collect::<Vec<_>>().join(" | "),
        Answer::Formula { node, .. } => node.text(),
        Answer::Words(w) => w.clone(),
        Answer::Named(n, v) => format!("{n}={}", v.text(NumberBase::Decimal)),
        Answer::Function(f) => f.clone(),
    }
}

fn table(rows: &[(&str, &str)]) {
    for (q, a) in rows {
        assert_eq!(ask(&[q]), *a, "{q}");
    }
}

#[test]
fn exact_answers() {
    table(&[
        ("1/3+1/6", "0.5"),
        ("1/3+1/4", "7/12"),
        ("0.1+0.2", "0.3"),
        ("1/3*3", "1"),
        ("2^64", "18446744073709551616"),
        ("2^64-1-2^64", "-1"),
        ("100!/98!", "9900"),
        ("4^(3/2)", "8"),
        ("sqrt(2.25)", "1.5"),
        ("root(27,3)", "3"),
        ("gcd(84,36)", "12"),
        ("lcm(4,6)", "12"),
        ("ncr(52,5)", "2598960"),
        ("npr(5,2)", "20"),
        ("mod(-7,3)", "2"),
        ("-7%3", "-1"),
        ("sum(k^2,k,1,100)", "338350"),
        ("prod(k,k,1,6)", "720"),
        ("max(3,1/2,7)", "7"),
        ("logb(8,2)", "3"),
        ("ncr(3,5)", "0"),
        ("0xff+0b11", "258"),
        ("255 in hex", "0xFF"),
        ("2+2=", "4"),
        ("2+2=4", "true"),
        ("0.1+0.2=0.3", "true"),
        ("2+2=5", "false"),
    ]);
}

#[test]
fn numbers_no_float_can_hold() {
    let mut n = Names::default();
    let Ok(Answer::Value(v)) = n.enter("200!") else { panic!() };
    assert_eq!(v.text(NumberBase::Decimal), "7.88657867365e374");
    assert_eq!(v.num.exact().unwrap().text().len(), 375);
    assert!(v.num.exact().unwrap().text().ends_with(&"0".repeat(49)));
    assert_eq!(ask(&["200!", "ans/199!"]), "200");
    assert_eq!(ask(&["1/200!"]), "1.26797695348e-375");
    assert_eq!(ask(&["99999!"]), "! Too big to work out");
    assert_eq!(ask(&["9^9^9^9"]), "! Too big to work out");
}

#[test]
fn units() {
    table(&[
        ("60 mph in km/h", "96.56064 km/h"),
        ("5 ft 11 in in cm", "180.34 cm"),
        ("5 ft + 6 in", "5.5 ft"),
        ("2*3 ft", "6 ft"),
        ("72 f in c", "200/9 c"),
        ("-40 c in f", "-40 f"),
        ("0 k in c", "-273.15 c"),
        ("20 c - 15 c", "5 c"),
        ("20 c + 5 c", "! Two temperatures don't add up"),
        ("5 m + 3 s", "! Length and time don't mix"),
        ("5 kg in cm", "! Mass can't become length"),
        ("5 in cm", "! Give it a unit first, as in 5 km in mi"),
        ("60 km/h * 30 min in km", "30 km"),
        ("100 m / 10 s", "10 m/s"),
        ("sqrt(9 m^2)", "3 m"),
        ("(3 m)^2 in ft^2", "1562500/16129 ft^2"),
        ("1 kwh in kj", "3600 kj"),
        ("70 kg * 9.81 m/s^2 in n", "686.7 n"),
        ("1100 mah / 100 ma in h", "11 h"),
        ("1 gb / (10 mb/s)", "100 s"),
        ("1 cup in ml", "236.5882365 ml"),
        ("round(5.4 ft)", "5 ft"),
        ("10 km = 10000 m", "true"),
        ("2 min in s", "120 s"),
        ("min(2,3)", "2"),
        ("sin(3 m)", "! That needs a number without a unit"),
        ("5 furlong", "! I don't know furlong"),
    ]);
}

#[test]
fn names_and_functions_of_your_own() {
    assert_eq!(ask(&["r=4", "2pi r in cm"]), "! Give it a unit first, as in 5 km in mi");
    assert_eq!(ask(&["r=4", "r^2"]), "16");
    assert_eq!(ask(&["r = 3 m", "r^2"]), "9 m^2");
    assert_eq!(ask(&["f(x)=x^2-2", "f(3)"]), "7");
    assert_eq!(ask(&["f(a,b)=a*b+1", "f(2,3)"]), "7");
    assert_eq!(ask(&["f(a,b)=a*b+1", "f(2)"]), "! f takes a, b");
    assert_eq!(ask(&["f(x)=x+1", "g(x)=f(x)^2", "g(2)"]), "9");
    // Nothing can be named after something that is taken.
    for l in ["sin=3", "ans=3", "pi=3", "e=2", "f(pi)=2", "gcd=1"] {
        assert_eq!(ask(&[l]), "! That name is taken", "{l}");
    }
    assert_eq!(ask(&["f(x)=x+q"]), "! I don't know q");
    // A name given twice means the last one.
    assert_eq!(ask(&["f(x)=x", "f=3", "f+1"]), "4");
    assert_eq!(ask(&["k=2", "k(k+1)"]), "6");
    // Round in circles: a function that comes to call itself.
    assert_eq!(ask(&["f(x)=x", "g(x)=f(x)", "f(x)=g(x)", "f(1)"]), "! That goes round in circles");
    assert_eq!(ask(&["f(x)=x", "g(x)=f(x)", "f(x)=g(x)", "solve(f(x)=1)"]), "! That goes round in circles");
}

#[test]
fn solving() {
    table(&[
        ("3x+1=10", "3"),
        ("2n=7", "7/2"),
        ("x^2=2", "-sqrt(2) | sqrt(2)"),
        ("x^2=8", "-2sqrt(2) | 2sqrt(2)"),
        ("x^2-2x-1=0", "1 - sqrt(2) | 1 + sqrt(2)"),
        ("x^2=x+1", "1/2 - sqrt(5)/2 | 1/2 + sqrt(5)/2"),
        ("x^2-6x+9=0", "3"),
        ("x^2+1=0", "-i | i"),
        ("x^2-2x+5=0", "1 - 2i | 1 + 2i"),
        ("x^3-6x^2+11x-6=0", "1 | 2 | 3"),
        ("2x^3=x", "-sqrt(2)/2 | 0 | sqrt(2)/2"),
        ("(x-1)(x+4)=0", "-4 | 1"),
        ("x(x+1)=6", "-3 | 2"),
        ("x=x+1", "Never true"),
        ("x+x=2x", "Always true"),
        ("solve(x^2-9)", "-3 | 3"),
        ("solve(a^2=16,a)", "-4 | 4"),
        ("2^x=10", "3.32192809489"),
        ("ln(x)=1", "2.71828182846"),
        ("1/x=0", "! No answer between -1000000 and 1000000"),
        ("x*y=3", "! Only one unknown at a time: x, y"),
        ("x^3=2", "1.25992104989"),
    ]);
    assert_eq!(ask(&["f(x)=x^2-2", "f(x)=0", "f(x)=x"]), "f(x)=x", "this names f again, it doesn't solve");
    assert_eq!(ask(&["f(x)=x^2-2", "solve(f(x)=0)"]), "-sqrt(2) | sqrt(2)");
    assert_eq!(ask(&["c=5", "x^2=c^2"]), "-5 | 5");
    // The first answer is what `ans` becomes.
    assert_eq!(ask(&["3x=2", "ans*3"]), "2");
    // In degrees, the nearest answers to nothing.
    assert!(ask(&["sin(x)=0.5"]).contains("30 | 150"), "{}", ask(&["sin(x)=0.5"]));
}

#[test]
fn derivatives_read_well() {
    table(&[
        ("diff(x^3)", "3x^2"),
        ("diff(x^2+3x+7)", "2x+3"),
        ("diff(sin(x))", "cos(x)"),
        ("diff(sin(x)^2)", "2sin(x)*cos(x)"),
        ("diff(x*exp(x))", "exp(x)+x*exp(x)"),
        ("diff(ln(x))", "1/x"),
        ("diff(1/x)", "-(1/x^2)"),
        ("diff(sqrt(x))", "1/(2sqrt(x))"),
        ("diff(x^2,3)", "6"),
        ("diff(5)", "! There is no unknown in that"),
        ("diff(floor(x))", "! I don't have a rule for that one"),
        ("int(x^2,0,1)", "1/3"),
        ("int(1/x,1,2)", "0.69314718056"),
        ("int(sin(x),0,pi)", "2"),
        ("int(1/x,-1,2)", "! That area doesn't settle"),
    ]);
}

struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n
    }
    /// A formula in x, `deep` layers down.
    fn formula(&mut self, deep: usize) -> String {
        if deep == 0 {
            return ["x", "x", "2", "3", "x"][self.roll(5)].into();
        }
        let (a, b) = (self.formula(deep - 1), self.formula(deep - 1));
        match self.roll(9) {
            0 => format!("({a})+({b})"),
            1 => format!("({a})-({b})"),
            2 | 3 => format!("({a})*({b})"),
            4 => format!("({a})/(({b})^2+1)"),
            5 => format!("sin({a})"),
            6 => format!("({a})^2"),
            7 => format!("atan({a})"),
            _ => format!("-({a})"),
        }
    }
}

/// Each derivative against the slope measured on the function itself, each
/// tidied formula against the untidy one, and each printed one read back.
#[test]
fn a_thousand_formulas() {
    let names = Names::default();
    let mut dice = Dice(2027);
    let read = |t: &str| match crate::expr::parse(t, &|_| Known::No) {
        Ok(crate::expr::Line::Sum(n)) => n,
        other => panic!("{t}: {other:?}"),
    };
    let mut checked = 0;
    for i in 0..1000 {
        let text = dice.formula(1 + i % 3);
        let node = read(&text);
        if !node.has("x") {
            continue;
        }
        let quick = |n: &Node| Quick::new(&names, n, "x", AngleMode::Radians).unwrap();
        let f = quick(&node);
        let tidy = crate::calculus::simplify(&node);
        let (g, back) = (quick(&tidy), quick(&read(&tidy.text())));
        let d = crate::calculus::differentiate(&node, "x", &mut Vec::new()).unwrap();
        let d2 = quick(&read(&d.text()));
        let d = quick(&d);
        for x in [-1.3, 0.4, 0.9, 1.7] {
            let v = f.at(x);
            let near = |a: f64, b: f64, slack: f64| (a - b).abs() <= slack * (1.0 + a.abs().max(b.abs()));
            assert!(near(g.at(x), v, 1e-9), "{text} tidied to {} at {x}", tidy.text());
            assert!(near(back.at(x), v, 1e-9), "{text} printed as {} at {x}", tidy.text());
            let h = 1e-4;
            let slope = (f.at(x - 2.0 * h) - 8.0 * f.at(x - h) + 8.0 * f.at(x + h) - f.at(x + 2.0 * h)) / (12.0 * h);
            assert!(near(d2.at(x), d.at(x), 1e-9), "slope of {text} doesn't read back");
            if slope.abs() < 1e4 && v.abs() < 1e4 {
                assert!(near(d.at(x), slope, 1e-4), "slope of {text} at {x}: {} but measured {slope}", d.at(x));
                checked += 1;
            }
        }
    }
    assert!(checked > 2000, "{checked}");
}

#[test]
fn areas_against_known_ones() {
    let names = Names::default();
    let area = |t: &str, a, b| {
        let Ok(crate::expr::Line::Sum(n)) = names.parse(t) else { panic!() };
        integrate(&Quick::new(&names, &n, "x", AngleMode::Radians).unwrap(), a, b).unwrap()
    };
    let pi = core::f64::consts::PI;
    for (t, a, b, want) in [("exp(-x^2)", -8.0, 8.0, pi.sqrt()), ("sqrt(1-x^2)", -1.0, 1.0, pi / 2.0), ("1/(1+x^2)", 0.0, 1.0, pi / 4.0), ("abs(x)", -1.0, 3.0, 5.0)] {
        assert!((area(t, a, b) - want).abs() < 1e-8, "{t}: {}", area(t, a, b));
    }
}

#[test]
fn primes_and_factors() {
    for n in 0..5000u64 {
        assert_eq!(is_prime(n), n > 1 && (2..n).take_while(|d| d * d <= n).all(|d| n % d != 0), "{n}");
    }
    for n in [2u64.pow(61) - 1, 18_446_744_073_709_551_557, 4_611_686_014_132_420_609, 600_851_475_143, 1_000_000_007 * 998_244_353, 1] {
        let f = factors(n);
        assert_eq!(f.iter().map(|&(p, k)| p.pow(k)).product::<u64>(), n);
        assert!(f.iter().all(|&(p, _)| is_prime(p)));
    }
    assert_eq!(ask(&["factor(360)"]), "2^3 * 3^2 * 5");
    assert_eq!(ask(&["prime(2^61-1)"]), "Yes, prime");
    assert_eq!(ask(&["factor(0)"]), "! Too big to take apart");
}

/// Whatever is typed, there is an answer or a reason, and never a crash.
#[test]
fn nonsense_never_crashes() {
    const BITS: [&str; 44] = [
        "1", "0", "9", ".", "e", "x", "y", "(", ")", "+", "-", "*", "/", "^", "%", "!", ",", "=", " ", "sin(", "sqrt(", "diff(", "int(", "solve(", "sum(", "k", "in", "to", "cm", "ft", "f",
        "c", "ans", "pi", "1e300", "0x", "gcd(", "ncr(", "of", "log2", "root(", "mod(", "ln(", "f(x)=",
    ];
    let mut dice = Dice(5);
    let mut n = Names::default();
    for _ in 0..60_000 {
        let len = 1 + dice.roll(9);
        let line: String = (0..len).map(|_| BITS[dice.roll(BITS.len())]).collect();
        match n.enter(&line) {
            Ok(Answer::Value(v) | Answer::Named(_, v)) => {
                assert!(v.num.exact().is_some() || v.num.to_f64().is_finite(), "{line}");
                for b in [NumberBase::Decimal, NumberBase::Hexadecimal] {
                    assert!(!v.text(b).contains("NaN"), "{line}");
                }
            }
            Ok(a) => drop(say(&a)),
            Err(e) => assert!(!e.message().is_empty()),
        }
    }
    let deep = "(".repeat(150) + "1" + &")".repeat(150);
    assert_eq!(ask(&[&deep]), "! Too deep to follow");
    assert_eq!(ask(&[&"-".repeat(200)]), "! Too deep to follow");
}
