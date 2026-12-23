//! Units of measure. Every factor is exact, so 1 mile is 1.609344 km with
//! nothing after it.

use alloc::string::String;

use crate::big::Rat;

/// Powers of metre, kilogram, second, ampere, kelvin, mole, candela and bit.
pub type Dim = [i8; 8];
pub const NONE: Dim = [0; 8];
const BASE: [&str; 8] = ["m", "kg", "s", "amp", "k", "mol", "cd", "bit"];

#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    pub label: String,
    pub dim: Dim,
    /// One of these in base units.
    pub factor: Rat,
    /// What is added after the factor: only temperatures have one.
    pub offset: Rat,
}

const fn d(m: i8, kg: i8, s: i8) -> Dim { [m, kg, s, 0, 0, 0, 0, 0] }
const ELECTRIC: fn(i8, i8, i8, i8) -> Dim = |m, kg, s, a| [m, kg, s, a, 0, 0, 0, 0];
const L: Dim = d(1, 0, 0);
const M: Dim = d(0, 1, 0);
const T: Dim = d(0, 0, 1);
const AREA: Dim = d(2, 0, 0);
const VOL: Dim = d(3, 0, 0);
const SPEED: Dim = d(1, 0, -1);
const FORCE: Dim = d(1, 1, -2);
const PRESS: Dim = d(-1, 1, -2);
const ENERGY: Dim = d(2, 1, -2);
const POWER: Dim = d(2, 1, -3);
const TEMP: Dim = [0, 0, 0, 0, 1, 0, 0, 0];
const DATA: Dim = [0, 0, 0, 0, 0, 0, 0, 1];

/// A kind of quantity, for the list on the screen and for working out what can become what.
pub struct Kind {
    pub name: &'static str,
    pub dim: Dim,
    /// Name, factor above the line, factor below it.
    pub units: &'static [(&'static str, &'static str, &'static str)],
}

pub static KINDS: &[Kind] = &[
    Kind { name: "Length", dim: L, units: &[("mm", "1", "1000"), ("cm", "1", "100"), ("m", "1", "1"), ("km", "1000", "1"), ("in", "0.0254", "1"), ("ft", "0.3048", "1"), ("yd", "0.9144", "1"), ("mi", "1609.344", "1"), ("nmi", "1852", "1"), ("um", "1", "1000000"), ("nm", "1", "1000000000"), ("au", "149597870700", "1"), ("ly", "9460730472580800", "1")] },
    Kind { name: "Mass", dim: M, units: &[("mg", "1", "1000000"), ("g", "1", "1000"), ("kg", "1", "1"), ("t", "1000", "1"), ("oz", "0.028349523125", "1"), ("lb", "0.45359237", "1"), ("st", "6.35029318", "1")] },
    Kind { name: "Time", dim: T, units: &[("ms", "1", "1000"), ("s", "1", "1"), ("min", "60", "1"), ("h", "3600", "1"), ("day", "86400", "1"), ("week", "604800", "1"), ("year", "31557600", "1")] },
    Kind { name: "Speed", dim: SPEED, units: &[("mph", "0.44704", "1"), ("kph", "10", "36"), ("knot", "1852", "3600")] },
    Kind { name: "Temperature", dim: TEMP, units: &[("c", "1", "1"), ("f", "5", "9"), ("k", "1", "1")] },
    Kind { name: "Area", dim: AREA, units: &[("ha", "10000", "1"), ("acre", "4046.8564224", "1")] },
    Kind { name: "Volume", dim: VOL, units: &[("ml", "1", "1000000"), ("l", "1", "1000"), ("tsp", "0.00000492892159375", "1"), ("tbsp", "0.00001478676478125", "1"), ("floz", "0.0000295735295625", "1"), ("cup", "0.0002365882365", "1"), ("pt", "0.000473176473", "1"), ("qt", "0.000946352946", "1"), ("gal", "0.003785411784", "1")] },
    Kind { name: "Force", dim: FORCE, units: &[("n", "1", "1"), ("lbf", "4.4482216152605", "1")] },
    Kind { name: "Pressure", dim: PRESS, units: &[("pa", "1", "1"), ("kpa", "1000", "1"), ("bar", "100000", "1"), ("atm", "101325", "1"), ("psi", "44482216152605", "6451600000")] },
    Kind { name: "Energy", dim: ENERGY, units: &[("j", "1", "1"), ("kj", "1000", "1"), ("cal", "4.184", "1"), ("kcal", "4184", "1"), ("wh", "3600", "1"), ("kwh", "3600000", "1"), ("btu", "1055.05585262", "1")] },
    Kind { name: "Power", dim: POWER, units: &[("w", "1", "1"), ("kw", "1000", "1"), ("hp", "745.69987158227022", "1")] },
    Kind { name: "Data", dim: DATA, units: &[("bit", "1", "1"), ("byte", "8", "1"), ("kb", "8000", "1"), ("mb", "8000000", "1"), ("gb", "8000000000", "1"), ("tb", "8000000000000", "1"), ("kib", "8192", "1"), ("mib", "8388608", "1"), ("gib", "8589934592", "1")] },
];

/// Other names for the same thing.
fn plain(name: &str) -> &str {
    match name {
        "inch" | "inches" => "in",
        "foot" | "feet" => "ft",
        "yard" | "yards" => "yd",
        "mile" | "miles" => "mi",
        "metre" | "metres" | "meter" | "meters" => "m",
        "gram" | "grams" => "g",
        "kilo" | "kilos" => "kg",
        "ounce" | "ounces" => "oz",
        "pound" | "pounds" | "lbs" => "lb",
        "stone" => "st",
        "sec" | "secs" | "second" | "seconds" => "s",
        "mins" | "minute" | "minutes" => "min",
        "hr" | "hrs" | "hour" | "hours" => "h",
        "days" => "day",
        "weeks" => "week",
        "yr" | "years" => "year",
        "knots" | "kn" => "knot",
        "celsius" => "c",
        "fahrenheit" => "f",
        "kelvin" => "k",
        "acres" => "acre",
        "litre" | "litres" | "liter" | "liters" => "l",
        "cups" => "cup",
        "pint" | "pints" => "pt",
        "quart" | "quarts" => "qt",
        "gallon" | "gallons" => "gal",
        "bits" => "bit",
        "bytes" => "byte",
        n => n,
    }
}

fn electric(name: &str) -> Option<(&'static str, Dim, &'static str)> {
    Some(match name {
        "amp" | "amps" => ("amp", ELECTRIC(0, 0, 0, 1), "1"),
        "ma" => ("ma", ELECTRIC(0, 0, 0, 1), "0.001"),
        "mah" => ("mah", ELECTRIC(0, 0, 1, 1), "3.6"),
        "v" | "volt" | "volts" => ("v", ELECTRIC(2, 1, -3, -1), "1"),
        "mv" => ("mv", ELECTRIC(2, 1, -3, -1), "0.001"),
        "ohm" | "ohms" => ("ohm", ELECTRIC(2, 1, -3, -2), "1"),
        "kohm" => ("kohm", ELECTRIC(2, 1, -3, -2), "1000"),
        "hz" => ("hz", d(0, 0, -1), "1"),
        "khz" => ("khz", d(0, 0, -1), "1000"),
        "mhz" => ("mhz", d(0, 0, -1), "1000000"),
        "ghz" => ("ghz", d(0, 0, -1), "1000000000"),
        _ => return None,
    })
}

/// The unit with this name, in lower case.
pub fn find(name: &str) -> Option<Unit> {
    if let Some((label, dim, factor)) = electric(name) {
        return Some(Unit { label: label.into(), dim, factor: Rat::parse(factor)?, offset: Rat::zero() });
    }
    let name = plain(name);
    for kind in KINDS {
        if let Some((label, up, down)) = kind.units.iter().find(|u| u.0 == name) {
            let offset = match *label {
                "c" => "273.15",
                "f" => "255.37222222222222",
                _ => "0",
            };
            // 459.67 F below, times 5/9: a fraction that no decimal holds.
            let offset = if *label == "f" { Rat::ratio(45967, 180) } else { Rat::parse(offset)? };
            return Some(Unit { label: (*label).into(), dim: kind.dim, factor: Rat::parse(up)?.div(&Rat::parse(down)?)?, offset });
        }
    }
    None
}

/// The name of what these dimensions measure.
pub fn kind_name(dim: Dim) -> Option<&'static str> { KINDS.iter().find(|k| k.dim == dim).map(|k| k.name) }

/// Combinations with a name of their own.
const NAMED: [(&str, Dim); 6] = [("n", FORCE), ("pa", PRESS), ("j", ENERGY), ("w", POWER), ("v", [2, 1, -3, -1, 0, 0, 0, 0]), ("ohm", [2, 1, -3, -2, 0, 0, 0, 0])];

/// `m/s^2`, or `n` where the combination has a name.
pub fn base_label(dim: Dim) -> String {
    use core::fmt::Write;
    if let Some((name, _)) = NAMED.iter().find(|n| n.1 == dim) {
        return (*name).into();
    }
    let mut s = String::new();
    for (sign, join) in [(1, "*"), (-1, "/")] {
        for (name, p) in BASE.iter().zip(dim).filter(|(_, p)| p.signum() == sign) {
            if s.is_empty() && sign < 0 {
                s.push('1');
            }
            if !s.is_empty() {
                s.push_str(join);
            }
            s.push_str(name);
            if p.abs() > 1 {
                let _ = write!(s, "^{}", p.abs());
            }
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_unit_is_found_by_its_own_name() {
        for k in KINDS {
            for u in k.units {
                let found = find(u.0).unwrap_or_else(|| panic!("{}", u.0));
                assert_eq!((found.label.as_str(), found.dim), (u.0, k.dim));
                assert!(!found.factor.is_zero() && !found.factor.is_negative());
            }
        }
        assert_eq!(find("furlong"), None);
    }

    #[test]
    fn base_labels() {
        assert_eq!(base_label(d(1, 0, -2)), "m/s^2");
        assert_eq!(base_label(d(2, 2, -2)), "m^2*kg^2/s^2");
        for (name, dim) in NAMED {
            let u = find(name).unwrap();
            assert_eq!((u.dim, u.factor, base_label(dim).as_str()), (dim, Rat::one(), name));
        }
        assert_eq!(base_label(d(0, 0, -1)), "1/s");
        assert_eq!(kind_name(SPEED), Some("Speed"));
    }
}
