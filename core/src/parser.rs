//! Infix expression parser and evaluator (recursive descent).
//!
//! Grammar, lowest to highest precedence:
//!
//! ```text
//! expr    := term (('+' | '-') term)*
//! term    := unary (('*' | '/' | '%' | <implicit>) unary)*
//! unary   := ('-' | '+') unary | power
//! power   := postfix ('^' unary)?          right-associative: 2^3^2 = 2^9
//! postfix := primary '!'*
//! primary := number | 'ans' | constant | '(' expr ')' | function ('(' expr ')' | unary)
//! ```
//!
//! So unary minus binds looser than `^` (`-2^2 = -4`) and tighter than
//! `*`, and a function applies to the operand right after it, not to the rest
//! of the expression (`sin 30+1 = sin(30)+1`, `-sqrt(4)+1 = -1`). When that
//! operand is a bracket, the function takes the bracket and nothing more, so
//! `sin(30)^2` is the square of a sine and `ln(2)!` a factorial of a log.
//! Implicit multiplication covers `2pi`, `2(3)`, `(1+1)(2)` and `2sqrt(9)`.

use crate::eval::{Answer, Names, Value};
use crate::functions::{finite, AngleMode, CalcError};

/// Work out `input` as one rounded number. `ans` is the value of the `ans` keyword.
pub fn calculate(input: &str, ans: f64, angle: AngleMode) -> Result<f64, CalcError> {
    let ans = Value::from(ans);
    match (Names { ans, angle, ..Names::default() }).answer(input) {
        Ok(Answer::Value(v) | Answer::InBase(v, _)) => finite(v.num.to_f64()),
        Ok(_) => Err(CalcError::Syntax),
        Err(CalcError::Unknown(_)) => Err(CalcError::Parse),
        Err(e) => Err(e),
    }
}

/// True if an expression starts with a binary operator that should apply to
/// the previous answer (`+2` means `ans+2`). A leading `-` stays a negation.
pub fn continues_ans(input: &str) -> bool {
    matches!(input.trim_start().chars().next(), Some('+' | '*' | '×' | '/' | '÷' | '^' | '%' | '!'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calc(s: &str) -> Result<f64, CalcError> { calculate(s, 0.0, AngleMode::Degrees) }

    fn calc_ans(s: &str, ans: f64) -> f64 { calculate(s, ans, AngleMode::Degrees).unwrap() }

    #[test]
    fn arithmetic_and_precedence() {
        assert_eq!(calc("2+3"), Ok(5.0));
        assert_eq!(calc("10-4"), Ok(6.0));
        assert_eq!(calc("2+3*4"), Ok(14.0));
        assert_eq!(calc("(2+3)*4"), Ok(20.0));
        assert_eq!(calc("10-4-3"), Ok(3.0));
        assert_eq!(calc("100/10/5"), Ok(2.0));
        assert_eq!(calc("2^3^2"), Ok(512.0));
        assert_eq!(calc("2 × 3 ÷ 4"), Ok(1.5));
    }

    #[test]
    fn unary_minus_binds_looser_than_power() {
        // Audit: -2^2 gave 4 while -ans^2 gave -25.
        assert_eq!(calc("-2^2"), Ok(-4.0));
        assert_eq!(calc_ans("-ans^2", 5.0), -25.0);
        assert_eq!(calc("(-2)^2"), Ok(4.0));
        assert_eq!(calc("2^-1"), Ok(0.5));
        assert_eq!(calc("3+-5"), Ok(-2.0));
        assert_eq!(calc("3--5"), Ok(8.0));
        assert_eq!(calc("-5"), Ok(-5.0));
        assert_eq!(calc("2*-3"), Ok(-6.0));
    }

    #[test]
    fn prefix_functions_apply_to_next_operand_only() {
        // Audit: -ans+1 (ans=5) gave -6, -pi+1 gave -4.14, -sqrt(4)+1 gave -3,
        // sin 30+1 gave sin(31).
        assert_eq!(calc_ans("-ans+1", 5.0), -4.0);
        assert!((calc("-pi+1").unwrap() - (1.0 - core::f64::consts::PI)).abs() < 1e-12);
        assert_eq!(calc("-sqrt(4)+1"), Ok(-1.0));
        assert!((calc("sin 30+1").unwrap() - 1.5).abs() < 1e-12);
        assert!((calc("sin(30)+1").unwrap() - 1.5).abs() < 1e-12);
        assert_eq!(calc("neg(3)+1"), Ok(-2.0));
        assert_eq!(calc("sqrt 16 * 2"), Ok(8.0));
    }

    #[test]
    fn a_bracketed_argument_ends_the_function() {
        // sin(30)^2 was sin(900) = 0, and sq(5)! was sq(120).
        assert_eq!(calc("sin(30)^2"), Ok(0.25));
        assert!((calc("sin(20)^2+cos(20)^2").unwrap() - 1.0).abs() < 1e-15);
        assert_eq!(calc("sqrt(16)!"), Ok(24.0));
        assert_eq!(calc("abs(-3)^3"), Ok(27.0));
        assert_eq!(calc("-abs(-3)^2"), Ok(-9.0));
        // Without brackets the function still takes the whole power.
        assert_eq!(calc("sqrt 3^4"), Ok(9.0));
    }

    #[test]
    fn names_run_into_numbers() {
        assert_eq!(calc("sin30"), Ok(0.5));
        assert_eq!(calc("sqrt16+1"), Ok(5.0));
        assert_eq!(calc("log2(8)"), Ok(3.0));
        assert_eq!(calc("log10(100)"), Ok(2.0));
        assert_eq!(calc("log28"), Err(CalcError::Parse), "ambiguous");
        assert_eq!(calc("exp5"), Err(CalcError::Parse));
    }

    #[test]
    fn percent_explains_itself() {
        assert_eq!(calc("17%5"), Ok(2.0));
        // With nothing after it, it is a percentage.
        assert_eq!(calc("200*15%"), Ok(30.0));
        assert_eq!(calc("15% of 200"), Ok(30.0));
        assert_eq!(calc("80+15%"), Ok(92.0));
        assert_eq!(calc("80-25%"), Ok(60.0));
    }

    #[test]
    fn subtraction_does_not_leave_float_dust() {
        assert_eq!(calc("0.1+0.2-0.3"), Ok(0.0));
        assert_eq!(calc("1.1-1-0.1"), Ok(0.0));
        assert_eq!(calc("cos(60)-0.5"), Ok(0.0));
        // Whole numbers are exact, so a difference of one is really one.
        assert_eq!(calc("9007199254740992-9007199254740991"), Ok(1.0));
        assert_eq!(calc("1.000000001-1").map(|v| v > 0.0), Ok(true));
    }

    #[test]
    fn menu_insertions_parse() {
        // Audit: Square inserted "x²(" and factorial was unusable in ALG mode.
        assert_eq!(calc("3^2"), Ok(9.0));
        assert_eq!(calc("2^3"), Ok(8.0));
        assert_eq!(calc("5!"), Ok(120.0));
        assert_eq!(calc("3!!"), Ok(720.0));
        assert_eq!(calc("fact(4)"), Ok(24.0));
        assert_eq!(calc("1/(4)"), Ok(0.25));
        assert_eq!(calc("10^(2)"), Ok(100.0));
        assert_eq!(calc("exp10(3)"), Ok(1000.0));
        assert_eq!(calc("-3!"), Ok(-6.0));
    }

    #[test]
    fn implicit_multiplication() {
        assert!((calc("2pi").unwrap() - 2.0 * core::f64::consts::PI).abs() < 1e-12);
        assert_eq!(calc("2(3)"), Ok(6.0));
        assert_eq!(calc("(1+1)(2+1)"), Ok(6.0));
        assert_eq!(calc("2sqrt(9)"), Ok(6.0));
        assert_eq!(calc_ans("3ans", 2.0), 6.0);
        assert!((calc("2e").unwrap() - 2.0 * core::f64::consts::E).abs() < 1e-12);
    }

    #[test]
    fn scientific_literals() {
        assert_eq!(calc("1e3"), Ok(1000.0));
        assert_eq!(calc("1.5e-3"), Ok(0.0015));
        assert_eq!(calc("2E+2"), Ok(200.0));
        assert_eq!(calc("1e300"), Ok(1e300));
    }

    #[test]
    fn errors_not_panics() {
        assert_eq!(calc("1/0"), Err(CalcError::DivideByZero));
        assert_eq!(calc("1e308*10"), Err(CalcError::Overflow));
        assert_eq!(calc("(1+2"), Err(CalcError::Syntax));
        assert_eq!(calc("1+2)"), Err(CalcError::Syntax));
        assert_eq!(calc("2+"), Err(CalcError::Syntax));
        assert_eq!(calc(""), Err(CalcError::Syntax));
        assert_eq!(calc("foo(2)"), Err(CalcError::Parse));
        assert_eq!(calc("2#3"), Err(CalcError::Parse));
        assert_eq!(calc("1..2"), Err(CalcError::Parse));
        assert!(calc("sqrt(-1)").is_err());
        assert_eq!(calc("NaN"), Err(CalcError::Parse));
        assert_eq!(calc("inf"), Err(CalcError::Parse));
    }

    #[test]
    fn leading_operator_continues_ans() {
        assert!(continues_ans("+2"));
        assert!(continues_ans("*3"));
        assert!(continues_ans("!"));
        assert!(!continues_ans("-2"));
        assert!(!continues_ans("2+2"));
    }

    #[test]
    fn functions_and_constants() {
        assert_eq!(calc("sqrt(16)"), Ok(4.0));
        assert_eq!(calc("sin(90)"), Ok(1.0));
        assert_eq!(calc("abs(-3)"), Ok(3.0));
        assert_eq!(calc("log(1000)"), Ok(3.0));
        assert_eq!(calc("PI"), calc("pi"));
        assert_eq!(calc("π"), calc("pi"));
    }
}
