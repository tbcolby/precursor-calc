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
        Answer::Roots { roots, .. } => roots.iter().map(|r| r.text.clone()).collect::<Vec<_>>().join(" | "),
        Answer::Formula { node, .. } => node.text(),
        Answer::Words(w) => w.clone(),
        Answer::Worked { value: v, .. } => v.fraction().unwrap_or(v.text(NumberBase::Decimal)),
        Answer::Together { solutions, .. } => solutions.iter().map(|s| s.iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(" | "),
        Answer::Named(n, v) => format!("{n}={}", v.text(NumberBase::Decimal)),
        Answer::Function(f) => f.clone(),
    }
}

fn table(all: &[(&str, &str)]) {
    let wrong: Vec<String> = all.iter().filter(|(q, a)| ask(&[q]) != *a).map(|(q, a)| format!("{q}: {} not {a}", ask(&[q]))).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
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
    assert_eq!(ask(&["f(x)=x", "g(x)=f(x)", "f(x)=g(x)", "solve(f(x)=1)"]), "! A function that calls itself can't be followed as x changes");
    // One that comes to an end.
    for (l, q, a) in [
        ("f(n)=when(n<2,1,n*f(n-1))", "f(30)", "265252859812191058636308480000000"),
        ("fib(n)=when(n<2,n,fib(n-1)+fib(n-2))", "fib(50)", "12586269025"),
        ("fib(n)=when(n<2,n,fib(n-1)+fib(n-2))", "fib(1000)-fib(999)-fib(998)", "0"),
        ("g(a,b)=when(b=0,a,g(b,mod(a,b)))", "g(1071,462)", "21"),
        ("c(n)=when(n=1,0,mod(n,2)=0,1+c(n/2),1+c(3n+1))", "c(6)", "8"),
        ("h(n)=when(n=0,0,n-h(h(n-1)))", "h(100)", "62"),
        ("f(n)=f(n+1)", "f(1)", "! That goes round in circles"),
        ("a(m,n)=when(m=0,n+1,n=0,a(m-1,1),a(m-1,a(m,n-1)))", "a(2,3)", "9"),
        ("f(n)=when(n=0,0,randint(1,6)*0+f(n-1))", "f(5)", "0"),
    ] {
        let got = ask(&[l, q]);
        assert!(got == a || (a.len() > 20 && got.starts_with("2.65252859812")), "{l} {q}: {got}");
    }
    table(&[("when(3>2,1,1/0)", "1"), ("when(1=2,5,2=2,6,7)", "6"), ("when(1,2)", "! As in when(x<0,-x,x)"), ("1<2 and 2<3", "true"), ("1<2 and 3<2 or 4<5", "true"), ("sum(prime(k),k,1,100)", "25"), ("rand()<1", "true")]);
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
        ("x^3=2", "1.25992104989 | -0.629960524947 - 1.09112363597i | -0.629960524947 + 1.09112363597i"),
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
        ("diff(5)", "0"),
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
    const BITS: &[&str] = &[
        "expand(", "apart(", "simplify(", "taylor(", "limit(", "inf", "<", ">=", "==", "<>", "mean(", "sd(", "rand(", "randint(", "normcdf(", "binompdf(", "ttest(", "tint(", "chitest(", "i", "(-8)", "conj(", "arg(", "[1,2;3,4]", "[", "]", ";", "det(", "inv(", "eig(", "rref(", "dot(", "a=", "a", "1", "0", "9", ".", "e", "x", "y", "(", ")", "+", "-", "*", "/", "^", "%", "!", ",", "=", " ", "sin(", "sqrt(", "diff(", "int(", "solve(", "sum(", "k", "in", "to", "cm", "ft", "f",
        "c", "ans", "pi", "1e300", "0x", "gcd(", "ncr(", "of", "log2", "root(", "mod(", "ln(", "f(x)=",
    ];
    let mut dice = Dice(5);
    let mut n = Names::default();
    for _ in 0..60_000 {
        let len = 1 + dice.roll(9);
        let line: String = (0..len).map(|_| BITS[dice.roll(BITS.len())]).collect();
        match n.enter(&line) {
            Ok(Answer::Value(v) | Answer::Named(_, v)) => {
                let fine = |n: &crate::eval::Num| n.size().is_finite() || n.is_exact_all();
                assert!(v.num.grid().map_or(fine(&v.num), |g| g.cells.iter().all(fine)), "{line}");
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

// ---- 0.5: grids and several equations ----

#[test]
fn grids() {
    table(&[
        ("[1,2;3,4]", "[1, 2; 3, 4]"),
        ("[1,2;3,4]*[1;1]", "[3; 7]"),
        ("det([1,2;3,4])", "-2"),
        ("inv([1,2;3,4])", "[-2, 1; 1.5, -0.5]"),
        ("[1,2;3,4]^-1*[1,2;3,4]", "[1, 0; 0, 1]"),
        ("[1,1;1,0]^90", "[4660046610375530309, 2880067194370816120; 2880067194370816120, 1779979416004714189]"),
        ("[1,2;2,4]^-1", "! It has no inverse: its determinant is 0"),
        ("[1,2;3]", "! The rows aren't the same length"),
        ("[1,2]+[1,2,3]", "! 1 by 2 and 1 by 3 don't match"),
        ("[1,2,3]*[1,2]", "! 1 by 3 times 1 by 2 doesn't fit"),
        ("tr([1,2;3,4])", "[1, 3; 2, 4]"),
        ("rref([1,2,3;4,5,6])", "[1, 0, -1; 0, 1, 2]"),
        ("rank([1,2;2,4])", "1"),
        ("trace([1,2;3,4])", "5"),
        ("dot([1,2,3],[4,5,6])", "32"),
        ("cross([1,0,0],[0,1,0])", "[0, 0, 1]"),
        ("norm([3,4])", "5"),
        ("2*[1/3,1/2]", "[2/3, 1]"),
        ("[1,2,3]^2", "[1, 4, 9]"),
        ("sqrt([4,9])", "[2, 3]"),
        ("max([3,9,2])", "9"),
        ("sum([1,2,3])", "6"),
        ("[1+2]*3", "9"),
        ("eig([2,1;1,2])", "value=1 vector=[-1; 1] | value=3 vector=[1; 1]"),
        ("eig([0,1;1,1])", "value=1/2 - sqrt(5)/2 | value=1/2 + sqrt(5)/2"),
        ("[1,2;3,4]+1", "! A number and a grid don't add"),
        ("[1,[2,3]]", "! A grid can't hold a grid"),
    ]);
    assert_eq!(ask(&["a=[1,2;3,4]", "a[2,1]"]), "3");
    assert_eq!(ask(&["a=[1,2;3,4]", "a[2]"]), "[3, 4]");
    assert_eq!(ask(&["a=[1,2;3,4]", "a[3,1]"]), "! There is nothing at that place");
    assert_eq!(ask(&["a=[5,6]", "a[2]a[1]"]), "30");
}

#[test]
fn several_equations() {
    table(&[
        ("x+y=3, x-y=1", "x=2 y=1"),
        ("2x+3y=7; x-y=1/2", "x=17/10 y=6/5"),
        ("a+b+c=6, a-b=0, c=2a", "a=3/2 b=3/2 c=3"),
        ("x+y=1, x+y=2", "No answer: they contradict each other"),
        ("x+y=1, 2x+2y=2", "x=1-y"),
        ("x^2+y^2=25, x+y=7", "x=3 y=4 | x=4 y=3"),
        ("x*y=6, x+y=5", "x=2 y=3 | x=3 y=2"),
        ("x^2+y=1", "! Only one unknown at a time: x, y"),
        ("x^2+y^2=1, x=1, y=2", "! 2 unknowns need 2 equations"),
    ]);
}

/// Random grids: the inverse undoes, the determinant multiplies, and
/// eigenvalues solve what they should.
#[test]
fn grids_agree_with_themselves() {
    use crate::eval::Num;
    use crate::functions::Op;
    use crate::grid::Grid;
    let mut dice = Dice(31);
    let boxed = |g: &Grid| Num::Grid(Box::new(g.clone()));
    let mut turned = 0;
    for i in 0..300 {
        let n = 1 + i % 5;
        let mut make = || Grid::new(n, n, (0..n * n).map(|_| Num::Exact(crate::big::Rat::ratio(dice.roll(13) as i64 - 6, 1 + dice.roll(3) as u64))).collect()).unwrap();
        let (a, b) = (make(), make());
        let det = |g: &Grid| g.det(&mut Vec::new()).unwrap();
        let Num::Grid(ab) = Num::op(Op::Mul, &boxed(&a), &boxed(&b)).unwrap() else { panic!() };
        assert_eq!(det(&ab), Num::op(Op::Mul, &det(&a), &det(&b)).unwrap());
        assert_eq!(det(&a.transpose()), det(&a));
        match a.inverse(&mut Vec::new()) {
            Ok(inv) => {
                turned += 1;
                assert_eq!(Num::op(Op::Mul, &boxed(&a), &boxed(&inv)).unwrap(), boxed(&Grid::identity(n)));
            }
            Err(_) => assert_eq!(det(&a).to_f64(), 0.0),
        }
        for v in a.null_space().unwrap() {
            let Num::Grid(z) = Num::op(Op::Mul, &boxed(&a), &boxed(&v)).unwrap() else { panic!() };
            assert!(z.cells.iter().all(|c| c.to_f64() == 0.0));
        }
        // The constant term is the determinant, but for its sign.
        let p = a.characteristic().unwrap();
        assert_eq!(p[0].to_f64().abs(), det(&a).to_f64().abs());
    }
    assert!(turned > 200);
}

// ---- 0.6: numbers with an i ----

#[test]
fn complex_numbers() {
    table(&[
        ("sqrt(-4)", "2i"),
        ("i^2", "-1"),
        ("(1+2i)(3-i)", "5 + 5i"),
        ("(1+i)/(1-i)", "i"),
        ("1/(3+4i)", "0.12 - 0.16i"),
        ("1/(3+3i)", "1/6 - (1/6)i"),
        ("(100+50i) ohm*2 amp", "(200 + 100i) v"),
        ("10 ohm*2 amp", "20 v"),
        ("2 kg*3 m/s^2", "6 n"),
        ("(1+i)^10", "32i"),
        ("sqrt(2i)", "1 + i"),
        ("sqrt(3-4i)", "2 - i"),
        ("abs(3+4i)", "5"),
        ("e^(i pi)", "-1"),
        ("ln(-1)/pi", "i"),
        ("arg(-1+i)", "135"),
        ("conj(2-3i)", "2 + 3i"),
        ("re(2-3i)+im(2-3i)", "-1"),
        ("cis(60)", "0.5 + 0.866025403784i"),
        ("(-8)^(1/3)", "1 + 1.73205080757i"),
        ("root(-8,3)", "-2"),
        ("i^i", "0.207879576351"),
        ("(2+i)!", "! That needs a plain number"),
        ("i=3", "! That name is taken"),
        ("x^3=1", "1 | -1/2 - sqrt(3)i/2 | -1/2 + sqrt(3)i/2"),
        ("x^4=1", "-1 | 1 | -i | i"),
        ("x^2=i", "-0.707106781187 - 0.707106781187i | 0.707106781187 + 0.707106781187i"),
        ("eig([0,-1;1,0])", "value=-i | value=i"),
        ("[1,i;-i,1]*[1;i]", "[0; 0]"),
        ("sum(i^2,i,1,4)", "30"),
        ("2i+3", "3 + 2i"),
        ("sin(2)^2+cos(2)^2", "1"),
    ]);
    assert_eq!(ask(&["z=1/2+3i", "z*2"]), "1 + 6i");
}

// ---- 0.7: lists and chance ----

#[test]
fn statistics() {
    table(&[
        ("mean([1,2,4])", "7/3"),
        ("mean(1,2,6)", "3"),
        ("median([5,1,4,2])", "3"),
        ("var([1,2,3,4])", "5/3"),
        ("sdp([2,4,4,4,5,5,7,9])", "2"),
        ("quart([1,2,3,4,5,6,7],1)", "2"),
        ("mode([1,2,2,3,3])", "[2, 3]"),
        ("sort([3,1/2,2])", "[0.5, 2, 3]"),
        ("count([1,2;3,4])", "4"),
        ("corr([1,2,3],[2,4,6])", "1"),
        ("binompdf(10,1/3,3)", "5120/19683"),
        ("binomcdf(10,0.5,3)", "0.171875"),
        ("normcdf(-1,1)", "0.682689492137"),
        ("normcdf(85,115,100,15)", "0.682689492137"),
        ("invnorm(97.5%)", "1.95996398454"),
        ("normcdf(1,0,0,0)", "! Those numbers can't be: check their order"),
        // With 4 degrees of freedom there is a formula; t squared is 648/133.
        ("round(1e12*(ttest([5.1,4.9,5.6,5.8,5.4],5)-(1-3/4*sqrt(648/133/(1+648/133/4))*(1-648/133/(1+648/133/4)/12))))", "0"),
        ("mean([])", "! Something is missing"),
        ("rand(1000)", "! From 1 to 400 of them"),
        ("randint(3,3,4)", "[3, 3, 3, 3]"),
        ("solve(normcdf(x)=0.9,x)", "1.28155156554"),
        ("normcdf(i)", "! That needs plain numbers"),
    ]);
}

// ---- 0.8: questions ----

#[test]
fn questions() {
    table(&[
        ("3<5", "true"),
        ("1/3==0.333333", "false"),
        ("1<2<3", "true"),
        ("3 ft < 1 m", "true"),
        ("3 ft < 1 kg", "! Those don't measure the same thing"),
        ("(3<5)+1", "2"),
        ("x^2<4", "-2 < x < 2"),
        ("x^2>=4", "x <= -2 or x >= 2"),
        ("x^2>0", "x <> 0"),
        ("x^2<=0", "x = 0"),
        ("x^2<0", "Never true"),
        ("x^2+1>0", "Always true"),
        ("1/x<2", "x < 0 or x > 1/2"),
        ("x^2<2", "-sqrt(2) < x < sqrt(2)"),
        ("(x-1)(x-2)(x-3)<0", "x < 1 or 2 < x < 3"),
        ("1<2x+1<=7", "0 < x <= 3"),
        ("or(x<1,x>4)", "x < 1 or x > 4"),
        ("sqrt(x)<3", "0 <= x < 9"),
        ("ln(x)<0", "0 < x < 1"),
        ("abs(x-3)<=2", "1 <= x <= 5"),
        ("x+y<3", "! F2 draws where that is so"),
        ("i<2", "! Only plain numbers have an order"),
        ("diff((x<0)*x^2,-3)", "-6"),
    ]);
}

// ---- 0.10: algebra ----

#[test]
fn rewriting() {
    table(&[
        ("expand((x+1)^3)", "x^3+3x^2+3x+1"),
        ("expand((a+b)^2)", "a^2+2a*b+b^2"),
        ("expand((x-2)(x+2)(x^2+4))", "x^4-16"),
        ("factor(x^2-5x+6)", "(x-2)*(x-3)"),
        ("factor(x^4-16)", "(x+2)*(x-2)*(x^2+4)"),
        ("factor(6x^2+5x-4)", "(3x+4)*(2x-1)"),
        ("factor(x^4+4)", "(x^2+2x+2)*(x^2-2x+2)"),
        ("factor(x^3-3x+2)", "(x+2)*(x-1)^2"),
        ("factor(x^2+1)", "x^2+1"),
        ("factor(x^2/2-2)", "1/2*(x+2)*(x-2)"),
        ("factor(360)", "2^3 * 3^2 * 5"),
        ("apart(1/(x^2-1))", "1/(2*(x-1))-1/(2*(x+1))"),
        ("simplify(sin(x)^2+cos(x)^2)", "1"),
        ("simplify((x^2-1)/(x-1))", "x+1"),
        ("simplify((x+1)^2-x^2-2x)", "1"),
    ]);
}

#[test]
fn integrals_read_well() {
    table(&[
        ("int(x^2)", "x^3/3"),
        ("int(sin(x))", "-cos(x)"),
        ("int(1/x)", "ln(abs(x))"),
        ("int(x e^x)", "x*e^x-e^x"),
        ("int(ln(x))", "x*ln(x)-x"),
        ("int(1/(x^2+1))", "atan(x)"),
        ("int(e^(-x^2))", "! I can't find a formula for that one"),
        ("int(a x^2,x)", "a*x^3/3"),
        ("int(sin(x)^2)", "x/2-sin(2x)/4"),
        ("int(ln(x)^2)", "ln(x)^2*x-2ln(x)*x+2x"),
        ("int(1/(x^2+4x+13))", "atan((x+2)/3)/3"),
        ("int(x^2,0,3)", "9"),
        ("int(1/x,1,2)", "0.69314718056"),
    ]);
}

/// Every one of these has a formula, and none may be shown that isn't right.
#[test]
fn integrals_are_checked() {
    let mut missed = Vec::new();
    for f in [
        "x^5-3x^2+7", "1/(x-2)", "1/(x^2-1)", "1/(x^2+4x+13)", "(x+3)/(x^2+2x+5)", "x^3/(x^2+1)", "1/(x^3+1)", "1/(x^2+1)^2", "(2x+1)/(x^2+1)^3", "1/(x^2-2)", "(x^4+1)/(x(x-1)^2)",
        "sin(3x+1)", "cos(x)^2", "sin(x)^3", "sin(x)^2*cos(x)^2", "sin(x)*cos(3x)", "tan(x)", "tan(x)^2", "tan(x)^3", "tan(2x)^4", "1/cos(x)^2", "1/cos(x)", "1/sin(x)", "sin(x)^5*cos(x)", "x sin(x)", "x^2 cos(2x)", "x sin(x)^2", "x/cos(x)^2",
        "e^(3x)", "2^x", "x^3 e^(-x)", "x e^(x^2)", "e^x sin(2x)", "e^(-x)cos(x)", "e^x/(1+e^x)", "exp(x)*x", "(e^x+1)^2", "1/e^x",
        "x ln(x)", "ln(x)^2", "ln(x)/x", "1/(x ln(x))", "x^2 ln(x)", "log(x)", "ln(x^2+1)", "atan(x)", "x atan(x)", "asin(x)", "atan(2x)",
        "sqrt(x)", "sqrt(2x+1)", "x sqrt(x^2+1)", "x/sqrt(x^2+1)", "1/sqrt(1-x^2)", "sqrt(1-x^2)", "sqrt(4-x^2)", "1/sqrt(x^2+4)", "sqrt(x^2+1)", "(x+1)/sqrt(x^2+2x+5)", "x sqrt(1-x^2)", "1/sqrt(3-2x-x^2)", "(x+2)/sqrt(4-x^2)", "1/sqrt(x)", "x^(2/3)",
        "sinh(x)", "tanh(x)", "x cosh(x)", "sin(x)e^(cos(x))", "cos(x)/(1+sin(x)^2)", "sin(x)/(cos(x)^2+3cos(x)+2)", "1/(x(1+ln(x)^2))", "e^x/sqrt(1-e^(2x))", "x^2/(x^6+1)", "atan(x)/(x^2+1)", "x e^x sin(x)", "sqrt(1+e^x)", "1/(1+e^x)", "x sqrt(x+1)", "x/sqrt(2x+3)", "sqrt(x)/(1+x)", "1/(x sqrt(x+4))", "x^2 e^(2x)cos(x)", "x/(x^4+1)", "x cbrt(x-1)", "1/(1+sqrt(x))", "e^(sqrt(x))", "sin(sqrt(x))", "(x+1)^10", "x(x+1)^4", "(sin(x)+cos(x))^2", "pi x^2", "sin(pi x)",
    ] {
        let got = ask(&[&format!("int({f})")]);
        if got.starts_with('!') {
            missed.push(f);
            continue;
        }
        // And once more from outside: the formula against thin slices.
        let names = Names { angle: AngleMode::Radians, ..Names::default() };
        let q = |t: &str| {
            let crate::expr::Line::Sum(n) = names.parse(t).unwrap() else { panic!("{t}") };
            Quick::new(&names, &n, "x", AngleMode::Radians).unwrap()
        };
        let (f_, g) = (q(f), q(&got));
        for (a, b) in [(0.2, 0.6), (0.7, 0.95), (2.1, 2.9)] {
            let want = integrate(&f_, a, b);
            let have = g.at(b) - g.at(a);
            if let (Ok(w), true) = (want, have.is_finite()) {
                assert!((w - have).abs() < 1e-7 * (1.0 + w.abs()), "{f} from {a} to {b}: {have} not {w}, by {got}");
            }
        }
    }
    assert!(missed.is_empty(), "{missed:?}");
}

#[test]
fn series_and_limits() {
    table(&[
        ("taylor(sin(x))", "x-x^3/6+x^5/120"),
        ("taylor(e^x,4)", "1+x+x^2/2+x^3/6+x^4/24"),
        ("taylor(ln(x),1,3)", "x-1-(x-1)^2/2+(x-1)^3/3"),
        ("taylor(1/(1-x),3)", "1+x+x^2+x^3"),
        ("taylor(tan(x),5)", "x+x^3/3+2x^5/15"),
        ("taylor(sqrt(1+x),2)", "1+x/2-x^2/8"),
        ("taylor(e^x,1,2)", "e+e*(x-1)+e*(x-1)^2/2"),
        ("taylor(1/x)", "! It has no such series there"),
        ("limit(sin(x)/x,0)", "1"),
        ("limit((1-cos(x))/x^2,0)", "0.5"),
        ("limit((x^2-1)/(x-1),1)", "2"),
        ("limit((1+1/x)^x,inf)", "2.71828182846"),
        ("limit((3x^2+1)/(2x^2-x),inf)", "1.5"),
        ("limit(sqrt(x^2+x)-x,inf)", "0.5"),
        ("limit(1/x,0)", "-inf from the left, inf from the right"),
        ("limit(1/x^2,0)", "inf"),
        ("limit(abs(x)/x,0)", "-1 from the left, 1 from the right"),
        ("limit(x^2/e^x,inf)", "0"),
        ("limit(sin(1/x),0)", "It doesn't settle, as far as I can see"),
        ("limit(1/x-1/sin(x),0)", "0"),
        ("limit(e^x,-inf)", "0"),
        ("limit(ln(x),inf)", "inf"),
        ("limit(x ln(x),0)", "0"),
        ("limit(sin(x)/x,inf)", "0"),
        ("limit(floor(x),2)", "1 from the left, 2 from the right"),
        ("limit(1/ln(x),inf)", "It doesn't settle, as far as I can see"),
        ("limit(atan(x),inf)", "pi/2"),
        ("limit(x^x,0)", "about 1"),
    ]);
}

/// The device gives an app far less stack than a computer does.
#[test]
fn it_stands_on_little_stack() {
    let on = |kb: usize, f: fn()| std::thread::Builder::new().stack_size(kb * 1024).spawn(f).unwrap().join().unwrap();
    let kb: usize = std::env::var("STACK_KB").ok().and_then(|v| v.parse().ok()).unwrap_or(if cfg!(debug_assertions) { 1800 } else { 100 });
    on(kb, || assert_eq!(ask(&["f(n)=when(n<2,1,n*(1+(f(n-1)-1)))", "f(60)/f(59)"]), "60"));
    on(kb, || assert_eq!(ask(&["a(m,n)=when(m=0,n+1,n=0,a(m-1,1),a(m-1,a(m,n-1)))", "a(2,3)"]), "9"));
}
