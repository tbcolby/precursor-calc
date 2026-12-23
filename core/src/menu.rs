//! The three F-key menus. Each item is chosen by a single key.

use crate::functions::Func;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuId {
    Math,
    Trig,
    Algebra,
    Calculus,
    Grids,
    Complex,
    Stats,
    Chance,
    More,
}

impl MenuId {
    /// Menu opened by F1..F3.
    pub fn from_fkey(n: u8) -> Option<MenuId> {
        Some(match n {
            1 => MenuId::Math,
            3 => MenuId::More,
            _ => return None,
        })
    }

    /// The next page of functions; after the last one, none.
    pub fn next(self) -> Option<MenuId> {
        match self {
            MenuId::Math => Some(MenuId::Trig),
            MenuId::Trig => Some(MenuId::Algebra),
            MenuId::Algebra => Some(MenuId::Calculus),
            MenuId::Calculus => Some(MenuId::Grids),
            MenuId::Grids => Some(MenuId::Complex),
            MenuId::Complex => Some(MenuId::Stats),
            MenuId::Stats => Some(MenuId::Chance),
            MenuId::Chance | MenuId::More => None,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            MenuId::Math => "Functions 1 of 8",
            MenuId::Trig => "Functions 2 of 8: angles",
            MenuId::Algebra => "Functions 3 of 8: algebra",
            MenuId::Calculus => "Functions 4 of 8: calculus",
            MenuId::Grids => "Functions 5 of 8: grids",
            MenuId::Complex => "Functions 6 of 8: with an i",
            MenuId::Stats => "Functions 7 of 8: lists",
            MenuId::Chance => "Functions 8 of 8: chance",
            MenuId::More => "More",
        }
    }

    pub fn items(self) -> &'static [MenuItem] {
        match self {
            MenuId::Math => MATH,
            MenuId::Trig => TRIG,
            MenuId::Algebra => ALGEBRA,
            MenuId::Calculus => CALCULUS,
            MenuId::Grids => GRIDS,
            MenuId::Complex => COMPLEX,
            MenuId::Stats => STATS,
            MenuId::Chance => CHANCE,
            MenuId::More => MORE,
        }
    }

    /// The item bound to `key`, if any.
    pub fn find(self, key: char) -> Option<MenuAction> {
        self.items().iter().find(|i| i.key == key).map(|i| i.action)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    Func(Func),
    /// Text to type.
    Type(&'static str),
    /// Everything there is to say about the last answer.
    Details,
    Bits,
    /// A grid to fill in.
    Sheet,
    /// Programs: those that are here, and new ones.
    Programs,
    /// Loans and savings.
    Money,
    /// Everything there is, to look through.
    Guide,
    /// The names that stand for something.
    Names,
    ForgetNames,
    ChangeSign,
    Store,
    Recall,
    ClearMemory,
    ToggleMode,
    CycleAngle,
    CycleBase,
    /// Clear the "saved data unreadable" lock and allow saving again.
    OverwriteSaved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub key: char,
    pub label: &'static str,
    pub action: MenuAction,
}

const fn f(key: char, func: Func) -> MenuItem { MenuItem { key, label: "", action: MenuAction::Func(func) } }

const fn item(key: char, label: &'static str, action: MenuAction) -> MenuItem { MenuItem { key, label, action } }

impl MenuItem {
    /// Display label (function items use the function's own label).
    pub fn text(&self) -> &'static str {
        match self.action {
            MenuAction::Func(func) if self.label.is_empty() => func.label(),
            _ => self.label,
        }
    }
}

static MATH: &[MenuItem] = &[
    f('1', Func::Sqrt),
    f('2', Func::Square),
    f('3', Func::Reciprocal),
    f('4', Func::Ln),
    f('5', Func::Log),
    f('6', Func::Exp),
    f('7', Func::Exp10),
    f('8', Func::Factorial),
    f('9', Func::Pi),
    f('0', Func::E),
];

static TRIG: &[MenuItem] = &[
    f('1', Func::Sin),
    f('2', Func::Cos),
    f('3', Func::Tan),
    f('4', Func::Asin),
    f('5', Func::Acos),
    f('6', Func::Atan),
    f('7', Func::Sinh),
    f('8', Func::Cosh),
    f('9', Func::Tanh),
    f('0', Func::Asinh),
];

static ALGEBRA: &[MenuItem] = &[
    item('1', "solve(  as in x^2=2", MenuAction::Type("solve(")),
    item('2', "factor(  numbers or x^2-4", MenuAction::Type("factor(")),
    item('3', "expand(  multiply out", MenuAction::Type("expand(")),
    item('4', "apart(  simple fractions", MenuAction::Type("apart(")),
    item('5', "simplify(  shorter", MenuAction::Type("simplify(")),
    item('6', "root(  as in root(27,3)", MenuAction::Type("root(")),
    item('7', "gcd(  biggest shared part", MenuAction::Type("gcd(")),
    item('8', "ncr(  ways to choose", MenuAction::Type("ncr(")),
    item('9', "prime(  is it?", MenuAction::Type("prime(")),
    item('0', "mod(  as clocks count", MenuAction::Type("mod(")),
];

static CALCULUS: &[MenuItem] = &[
    item('1', "diff(  slope, or its formula", MenuAction::Type("diff(")),
    item('2', "int(  as a formula", MenuAction::Type("int(")),
    item('3', "int(  area: int(x^2,0,1)", MenuAction::Type("int(")),
    item('4', "limit(  as in sin(x)/x,0", MenuAction::Type("limit(")),
    item('5', "taylor(  as in cos(x),6", MenuAction::Type("taylor(")),
    item('6', "sum(  as in sum(k^2,k,1,9)", MenuAction::Type("sum(")),
    item('7', "prod(  the same, multiplied", MenuAction::Type("prod(")),
    item('8', "when(  as in x<0,-x,x", MenuAction::Type("when(")),
];

static GRIDS: &[MenuItem] = &[
    item('1', "Fill in a grid", MenuAction::Sheet),
    item('2', "det(  determinant", MenuAction::Type("det(")),
    item('3', "inv(  inverse", MenuAction::Type("inv(")),
    item('4', "rref(  row reduce", MenuAction::Type("rref(")),
    item('5', "tr(  rows into columns", MenuAction::Type("tr(")),
    item('6', "eig(  eigenvalues", MenuAction::Type("eig(")),
    item('7', "dot(  as in dot(a,b)", MenuAction::Type("dot(")),
    item('8', "cross(  of three each", MenuAction::Type("cross(")),
    item('9', "norm(  length", MenuAction::Type("norm(")),
    item('0', "rank(", MenuAction::Type("rank(")),
];

static COMPLEX: &[MenuItem] = &[
    item('1', "i  the root of -1", MenuAction::Type("i")),
    item('2', "abs(  its size", MenuAction::Type("abs(")),
    item('3', "arg(  its angle", MenuAction::Type("arg(")),
    item('4', "conj(  mirrored", MenuAction::Type("conj(")),
    item('5', "re(  the plain part", MenuAction::Type("re(")),
    item('6', "im(  the part with i", MenuAction::Type("im(")),
    item('7', "cis(  size 1, that angle", MenuAction::Type("cis(")),
];

static STATS: &[MenuItem] = &[
    item('1', "mean(", MenuAction::Type("mean(")),
    item('2', "median(", MenuAction::Type("median(")),
    item('3', "sd(  spread of a sample", MenuAction::Type("sd(")),
    item('4', "quart(  as in quart(a,1)", MenuAction::Type("quart(")),
    item('5', "sort(", MenuAction::Type("sort(")),
    item('6', "corr(  of two lists", MenuAction::Type("corr(")),
    item('7', "ttest(  one list, or two", MenuAction::Type("ttest(")),
    item('8', "tint(  where the mean is", MenuAction::Type("tint(")),
    item('9', "chitest(  a table", MenuAction::Type("chitest(")),
    item('0', "Type in a list", MenuAction::Sheet),
];

static CHANCE: &[MenuItem] = &[
    item('1', "normcdf(  from, to", MenuAction::Type("normcdf(")),
    item('2', "invnorm(  a chance", MenuAction::Type("invnorm(")),
    item('3', "binompdf(  n, p, hits", MenuAction::Type("binompdf(")),
    item('4', "binomcdf(  or fewer", MenuAction::Type("binomcdf(")),
    item('5', "poissonpdf(  mean, k", MenuAction::Type("poissonpdf(")),
    item('6', "poissoncdf(  or fewer", MenuAction::Type("poissoncdf(")),
    item('7', "tcdf(  from, to, df", MenuAction::Type("tcdf(")),
    item('8', "chicdf(  from, to, df", MenuAction::Type("chicdf(")),
    item('9', "randint(  as in 1,6", MenuAction::Type("randint(")),
    item('0', "randnorm(  mean, sd, n", MenuAction::Type("randnorm(")),
];

static MORE: &[MenuItem] = &[
    f('1', Func::Abs),
    f('2', Func::Floor),
    f('3', Func::Ceil),
    f('4', Func::Round),
    f('5', Func::Cbrt),
    f('6', Func::Cube),
    f('7', Func::Log2),
    item('8', "+/- (change sign)", MenuAction::ChangeSign),
    item('9', "STO to M0-M9", MenuAction::Store),
    item('0', "RCL from M0-M9", MenuAction::Recall),
    item('m', "ALG / RPN", MenuAction::ToggleMode),
    item('a', "DEG / RAD / GRAD", MenuAction::CycleAngle),
    item('b', "DEC / HEX / OCT / BIN", MenuAction::CycleBase),
    item('c', "Clear memory M0-M9", MenuAction::ClearMemory),
    item('d', "All about the answer", MenuAction::Details),
    item('p', "Bits of the answer", MenuAction::Bits),
    item('g', "Grid of numbers", MenuAction::Sheet),
    item('h', "Find anything (or press ?)", MenuAction::Guide),
    item('i', "Loans and savings", MenuAction::Money),
    item('r', "Programs", MenuAction::Programs),
    item('n', "Names you have given", MenuAction::Names),
    item('f', "Forget those names", MenuAction::ForgetNames),
    item('w', "Overwrite unreadable save", MenuAction::OverwriteSaved),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_unique_per_menu() {
        for m in [MenuId::Math, MenuId::Trig, MenuId::Algebra, MenuId::Calculus, MenuId::Grids, MenuId::Complex, MenuId::Stats, MenuId::Chance, MenuId::More] {
            let items = m.items();
            for (i, a) in items.iter().enumerate() {
                assert!(!a.text().is_empty());
                for b in &items[i + 1..] {
                    assert_ne!(a.key, b.key, "{m:?}");
                }
            }
        }
    }

    #[test]
    fn find_uses_pressed_key() {
        assert_eq!(MenuId::Math.find('1'), Some(MenuAction::Func(Func::Sqrt)));
        assert_eq!(MenuId::More.find('0'), Some(MenuAction::Recall));
        assert_eq!(MenuId::Trig.find('z'), None);
        assert_eq!(MenuId::from_fkey(4), None, "F4 is Back, never a menu");
    }
}
