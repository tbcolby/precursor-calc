//! Controller-level tests: whole key sequences, as the device delivers them.

use alloc::string::String;
use alloc::vec::Vec;

use precursor_appkit_core::keys::{decode_rawkeys, Key};

use crate::calculator::{View, Action, Calculator, HistoryEntry, LoadError, Mode, Overlay, Saved, STATE_VERSION};
use crate::functions::{AngleMode, NumberBase};
use crate::menu::MenuId;
use crate::program::Desk;

fn press(c: &mut Calculator, keys: &str) -> Vec<Action> {
    keys.chars().filter_map(Key::from_char).map(|k| c.on_key(k)).collect()
}

fn rpn() -> Calculator {
    let mut c = Calculator::new();
    press(&mut c, "M");
    assert_eq!(c.mode(), Mode::Rpn);
    c
}

#[test]
fn unknown_keys_never_leave() {
    // Audit: any unmapped key (arrows, ',', '?', 'Z', letters in RPN, non-digits
    // in a menu) terminated the app. `?` has opened the guide since 0.12.
    for mode_keys in ["", "M"] {
        let mut c = Calculator::new();
        press(&mut c, mode_keys);
        let actions = press(&mut c, "←→↑↓,Zqwyz#~@\u{F700}😊福");
        assert!(actions.iter().all(|a| *a == Action::Stay), "{actions:?}");
        // in a menu too
        press(&mut c, "\u{11}");
        let actions = press(&mut c, "zq,?←\r");
        assert!(actions.iter().all(|a| *a == Action::Stay));
        assert_eq!(c.overlay(), Overlay::Menu(MenuId::Math), "unknown keys keep the menu open");
    }
}

#[test]
fn only_f4_on_main_screen_leaves() {
    let mut c = Calculator::new();
    assert_eq!(c.on_key(Key::F(4)), Action::Leave);
    // F4 in a menu closes the menu instead
    c.on_key(Key::F(1));
    assert_eq!(c.on_key(Key::F(4)), Action::Stay);
    assert_eq!(c.overlay(), Overlay::None);
    // Backspace never leaves
    for _ in 0..5 {
        assert_eq!(c.on_key(Key::Backspace), Action::Stay);
    }
}

#[test]
fn function_keys_are_real_codes() {
    // Audit: F1-F4 were matched as U+F704..F707; the device sends U+0011..0014.
    let mut c = Calculator::new();
    let keys: Vec<Key> = decode_rawkeys([0x11, 0, 0, 0]).collect();
    c.on_key(keys[0]);
    assert_eq!(c.overlay(), Overlay::Menu(MenuId::Math));
    c.on_key(Key::F(1));
    assert_eq!(c.overlay(), Overlay::Menu(MenuId::Trig), "the same key turns the page");
    c.on_key(Key::Right);
    assert_eq!(c.overlay(), Overlay::Menu(MenuId::Algebra));
    for _ in 0..5 {
        c.on_key(Key::F(1));
    }
    c.on_key(Key::F(1));
    assert_eq!(c.overlay(), Overlay::None, "and closes after the last");
    c.on_key(Key::F(3));
    c.on_key(Key::Backspace);
    assert_eq!(c.overlay(), Overlay::None);
}

#[test]
fn rpn_chain_through_keys() {
    let mut c = rpn();
    press(&mut c, "1\r2\r3++");
    assert_eq!(c.rpn().stack(), [6.0, 0.0, 0.0, 0.0]);
}

#[test]
fn rpn_functions_via_menu() {
    // Audit: RPN had no way to apply any function.
    let mut c = rpn();
    press(&mut c, "16");
    press(&mut c, "\u{11}1"); // F1, 1 = sqrt
    assert_eq!(c.rpn().x(), 4.0);
    press(&mut c, "\u{11}\u{11}1"); // F1 twice, 1 = sin (of 4 degrees)
    assert!((c.rpn().x() - 4f64.to_radians().sin()).abs() < 1e-15);
    press(&mut c, "C5n"); // change sign
    assert_eq!(c.rpn().x(), -5.0);
    press(&mut c, "!");
    assert!(c.error().is_some(), "(-5)! is a domain error");
    assert_eq!(c.rpn().x(), -5.0);
}

#[test]
fn rpn_division_by_zero_shown_not_panicking() {
    let mut c = rpn();
    press(&mut c, "1\r0/");
    assert_eq!(c.error(), Some("Can't divide by zero"));
    assert_eq!(c.rpn().stack()[..2], [0.0, 1.0]);
    press(&mut c, "1");
    assert_eq!(c.error(), None, "error clears on next key");
}

#[test]
fn alg_evaluate_and_errors() {
    let mut c = Calculator::new();
    press(&mut c, "2+3*4\r");
    assert_eq!(c.ans(), 14.0);
    assert_eq!(c.input(), "");
    press(&mut c, "1/0\r");
    assert_eq!(c.error(), Some("Can't divide by zero"));
    assert_eq!(c.input(), "1/0", "input kept for correction");
    assert_eq!(c.ans(), 14.0);
    press(&mut c, "C9^999\r");
    assert_eq!(c.error(), None, "954 digits are no trouble");
    press(&mut c, "C9^99999\r");
    assert_eq!(c.error(), Some("Too big to work out"));
}

#[test]
fn alg_menu_insertions_evaluate() {
    // Audit: Square inserted "x²(" (ERR: PARSE); factorial unusable in ALG.
    let mut c = Calculator::new();
    press(&mut c, "3\u{11}2\r"); // 3, F1-2 (x^2)
    assert_eq!(c.ans(), 9.0);
    press(&mut c, "4\u{11}8\r"); // 4!
    assert_eq!(c.ans(), 24.0);
    press(&mut c, "\u{11}34)\r"); // 1/(4)
    assert_eq!(c.ans(), 0.25);
    press(&mut c, "\u{13}6\r"); // F3-6 inserts "^3"; leading operator continues ans
    assert_eq!(c.ans(), 0.015625);
}

#[test]
fn alg_leading_operator_uses_ans() {
    let mut c = Calculator::new();
    press(&mut c, "5\r*2\r");
    assert_eq!(c.ans(), 10.0);
    press(&mut c, "-3\r");
    assert_eq!(c.ans(), -3.0, "leading minus is negation, not ans-3");
}

#[test]
fn alg_unary_minus_and_prefix_functions() {
    let mut c = Calculator::new();
    press(&mut c, "5\r-ans+1\r");
    assert_eq!(c.ans(), -4.0);
    press(&mut c, "-2^2\r");
    assert_eq!(c.ans(), -4.0);
    press(&mut c, "-sqrt(4)+1\r");
    assert_eq!(c.ans(), -1.0);
}

#[test]
fn alg_change_sign_wraps_whole_input() {
    let mut c = Calculator::new();
    press(&mut c, "2+3\u{13}8\r");
    assert_eq!(c.ans(), -5.0);
}

#[test]
fn memory_store_and_recall_use_pressed_digit() {
    // Audit: in the MEM menu the pressed digit was discarded.
    let mut c = Calculator::new();
    press(&mut c, "42\rS3");
    assert_eq!(c.memory()[3], 42.0);
    press(&mut c, "K3+1\r");
    assert_eq!(c.ans(), 43.0);
    // via the F3 menu
    press(&mut c, "\u{13}97"); // STO 7
    assert_eq!(c.memory()[7], 43.0);
    press(&mut c, "\u{13}07*2\r"); // RCL 7
    assert_eq!(c.ans(), 86.0);
    // F4 cancels a register prompt without leaving
    assert_eq!(c.on_key(Key::Char('S')), Action::Stay);
    assert_eq!(c.on_key(Key::F(4)), Action::Stay);
    assert_eq!(c.overlay(), Overlay::None);
}

#[test]
fn recall_of_large_and_negative_values_parses() {
    // Audit: recalling 1e300 inserted a 301-character literal.
    let mut c = Calculator::new();
    press(&mut c, "1e300\rS1 2*K1\r");
    assert_eq!(c.ans(), 2e300);
    press(&mut c, "-7\rS2 3-K2\r");
    assert_eq!(c.ans(), 10.0);
    press(&mut c, "2K2\r"); // after a digit: implicit multiply, not "2-7"
    assert_eq!(c.ans(), -14.0);
}

#[test]
fn recall_in_rpn_respects_lift() {
    let mut c = rpn();
    press(&mut c, "9S0");
    press(&mut c, "C1\rK0");
    assert_eq!(c.rpn().stack()[..2], [9.0, 1.0], "after ENTER, RCL overwrites the copy");
}

#[test]
fn mode_toggle_does_not_keep_pushing() {
    // Audit: each ALG->RPN toggle pushed ans and dropped T.
    let mut c = Calculator::new();
    press(&mut c, "5\r");
    press(&mut c, "MMMMMM");
    assert_eq!(c.mode(), Mode::Algebraic);
    press(&mut c, "M");
    assert_eq!(c.rpn().stack(), [5.0, 0.0, 0.0, 0.0]);
    press(&mut c, "3*M");
    assert_eq!(c.ans(), 15.0, "RPN X carries back to ans");
}

#[test]
fn history_browse_with_arrows() {
    let mut c = Calculator::new();
    press(&mut c, "1+1\r2+2\r");
    press(&mut c, "↑");
    assert_eq!(c.input(), "2+2");
    press(&mut c, "↑↑");
    assert_eq!(c.input(), "1+1");
    press(&mut c, "↓↓");
    assert_eq!(c.input(), "");
    assert_eq!(c.history_lines(5, 40), ["1+1 = 2", "2+2 = 4"]);
}

#[test]
fn input_is_bounded() {
    let mut c = Calculator::new();
    for _ in 0..500 {
        press(&mut c, "9");
    }
    assert_eq!(c.input().len(), crate::calculator::MAX_INPUT);
}

#[test]
fn modes_cycle_and_status() {
    let mut c = Calculator::new();
    press(&mut c, "AB");
    assert_eq!(c.angle(), AngleMode::Radians);
    assert_eq!(c.base(), NumberBase::Hexadecimal);
    press(&mut c, "255\r");
    assert_eq!(c.status_line(), "ALG RAD HEX");
    press(&mut c, "S0");
    assert_eq!(c.status_line(), "ALG RAD HEX M");
    assert_eq!(c.history_lines(1, 40), ["255 = 0xFF"]);
}

#[test]
fn saved_round_trip_through_json() {
    let mut c = Calculator::new();
    press(&mut c, "2+2\rS4AB");
    press(&mut c, "M7\r8");
    let saved = c.to_saved();
    let json = serde_json::to_string(&saved).unwrap();
    let mut d = Calculator::new();
    d.load(serde_json::from_str(&json).unwrap()).unwrap();
    assert_eq!(d.to_saved(), saved);
    assert_eq!(d.mode(), Mode::Rpn);
    assert_eq!(d.rpn().stack()[..2], [8.0, 7.0]);
}

#[test]
fn version_zero_save_still_loads() {
    // The original app stored {mode, angle_mode, number_base, memory, ans}.
    let old = r#"{"mode":1,"angle_mode":1,"number_base":0,"memory":[1,0,0,0,0,0,0,0,0,2],"ans":3.5}"#;
    let mut c = Calculator::new();
    c.load(serde_json::from_str(old).unwrap()).unwrap();
    assert_eq!((c.mode(), c.angle(), c.ans()), (Mode::Rpn, AngleMode::Radians, 3.5));
    assert_eq!(c.memory()[9], 2.0);
}

#[test]
fn null_numbers_in_old_save_are_not_fatal_after_resave() {
    // A non-finite value can no longer reach the saved state.
    let mut c = Calculator::new();
    press(&mut c, "1e308*10\r");
    let json = serde_json::to_string(&c.to_saved()).unwrap();
    assert!(!json.contains("null"), "{}", json);
}

#[test]
fn newer_version_is_refused() {
    let mut c = Calculator::new();
    let s = Saved { version: STATE_VERSION + 1, ..Saved::default() };
    assert_eq!(c.load(s), Err(LoadError::NewerVersion(STATE_VERSION + 1)));
}

#[test]
fn load_sanitises_and_bounds_history() {
    let mut c = Calculator::new();
    let history = (0..80).map(|i| HistoryEntry { expr: String::from("1"), result: i as f64, answer: String::new() }).collect();
    let s = Saved { version: 1, ans: f64::NAN, memory: [f64::INFINITY; 10], history, ..Saved::default() };
    c.load(s).unwrap();
    assert_eq!(c.ans(), 0.0);
    assert_eq!(c.memory()[0], 0.0);
    assert_eq!(c.to_saved().history.len(), crate::calculator::HISTORY_SAVED);
}

#[test]
fn overwrite_request_is_one_shot() {
    let mut c = Calculator::new();
    assert!(!c.take_overwrite_request());
    press(&mut c, "\u{13}w");
    assert!(c.take_overwrite_request());
    assert!(!c.take_overwrite_request());
}

// ---- playtest, December 2026 ----

#[test]
fn menu_functions_never_fuse_with_the_number_before() {
    // 5 then 1/x read "51/(", 5 then 10^x read "510^(".
    let run = |keys: &str| {
        let mut c = Calculator::new();
        for k in keys.chars() {
            c.on_key(Key::from_char(k).unwrap());
        }
        c.ans()
    };
    assert_eq!(run("5\u{11}3\r"), 0.2);
    assert_eq!(run("5\u{11}72)\r"), 500.0);
    assert!((run("2\u{11}0\r") - 2.0 * core::f64::consts::E).abs() < 1e-15);
    assert!((run("pi\u{11}116\r") - 4.0 * core::f64::consts::PI).abs() < 1e-14);
}

#[test]
fn open_brackets_close_themselves_at_the_end() {
    let mut c = Calculator::new();
    for k in "\u{11}116\r".chars() {
        c.on_key(Key::from_char(k).unwrap());
    }
    assert_eq!((c.ans(), c.error()), (4.0, None));
    assert_eq!(c.history_lines(1, 40), ["sqrt(16) = 4"]);
}

#[test]
fn a_stored_third_times_three_is_one() {
    let mut c = Calculator::new();
    for k in "1/3\rS1K1*3\r".chars() {
        c.on_key(Key::from_char(k).unwrap());
    }
    assert_eq!(c.ans(), 1.0);
}

#[test]
fn a_long_sum_never_hides_its_result() {
    let mut c = Calculator::new();
    for _ in 0..30 {
        c.on_key(Key::Char('1'));
        c.on_key(Key::Char('+'));
    }
    c.on_key(Key::Char('1'));
    c.on_key(Key::Enter);
    let line = &c.history_lines(1, 46)[0];
    assert!(line.ends_with("… = 31") && line.chars().count() <= 46, "{line}");
    press(&mut c, "2^52\rBBB");
    assert_eq!(c.history_lines(1, 46), ["2^52 = 4503599627370496"], "53 binary digits don't fit");
}

#[test]
fn enter_on_nothing_brings_the_last_sum_back() {
    let mut c = Calculator::new();
    c.on_key(Key::Enter);
    assert_eq!(c.history_lines(3, 46).len(), 0);
    for k in "1+1\r+3\r\r\r".chars() {
        c.on_key(Key::from_char(k).unwrap());
    }
    assert_eq!(c.ans(), 8.0, "ans+3, twice");
}

#[test]
fn the_answer_shows_before_enter() {
    let mut c = Calculator::new();
    for (typed, so_far) in [("4", None), ("0", None), ("+", None), ("2", Some(42.0)), ("*", None), ("(", None), ("3", Some(46.0))] {
        press(&mut c, typed);
        assert_eq!(c.so_far(), so_far.map(|v: f64| v.to_string()), "after {}", c.input());
        assert!(c.error().is_none(), "nothing is said about a sum that isn't finished");
    }
    press(&mut c, "\r*2");
    assert_eq!((c.ans(), c.so_far()), (46.0, Some("92".into())));
    press(&mut c, "/0");
    assert_eq!(c.so_far(), None);
}

#[test]
fn a_sum_can_be_mended_in_the_middle() {
    let mut c = Calculator::new();
    press(&mut c, "12+4\u{2190}\u{2190}");
    assert_eq!(c.input_at_cursor(), ("12", "+4"));
    press(&mut c, "5");
    c.on_key(Key::Backspace);
    c.on_key(Key::Backspace);
    press(&mut c, "0");
    assert_eq!(c.input(), "10+4");
    for _ in 0..9 {
        c.on_key(Key::Left);
    }
    c.on_key(Key::Backspace);
    c.on_key(Key::F(1));
    press(&mut c, "1");
    assert_eq!(c.input_at_cursor(), ("sqrt(", "10+4"));
    for _ in 0..9 {
        c.on_key(Key::Right);
    }
    press(&mut c, "\u{3c0}");
    assert_eq!(c.input(), "sqrt(10+4\u{3c0}");
    c.on_key(Key::Left);
    c.on_key(Key::Right);
    c.on_key(Key::Backspace);
    c.on_key(Key::Up);
    assert_eq!(c.input_at_cursor(), ("sqrt(10+4", ""), "nothing on the tape yet");
}

#[test]
fn rpn_prints_on_the_tape_too() {
    let mut c = rpn();
    press(&mut c, "3\r4+5n*");
    c.on_key(Key::F(1));
    press(&mut c, "2");
    press(&mut c, "0/");
    assert_eq!(c.error(), Some("Can't divide by zero"));
    c.on_key(Key::F(1));
    press(&mut c, "9");
    let tape: Vec<(&str, f64)> = c.tape().iter().map(|h| (h.expr.as_str(), h.result)).collect();
    assert_eq!(tape, [("3+4", 7.0), ("7*(-5)", -35.0), ("(-35)^2", 1225.0)], "no constants, no failures");
    // Every line reads as a sum with the same answer.
    for h in c.tape() {
        assert_eq!(crate::parser::calculate(&h.expr, 0.0, AngleMode::Degrees), Ok(h.result), "{}", h.expr);
    }
}

#[test]
fn every_function_prints_a_line_that_can_be_worked_out() {
    for menu in [1, 2, 3] {
        for key in "1234567890".chars() {
            let mut c = rpn();
            press(&mut c, "1\r");
            c.on_key(Key::F(menu));
            press(&mut c, &String::from(key));
            for h in c.tape() {
                assert_eq!(crate::parser::calculate(&h.expr, 0.0, AngleMode::Degrees), Ok(h.result), "{}", h.expr);
            }
        }
    }
}

#[test]
fn random_keys_keep_the_cursor_in_the_text() {
    let mut c = Calculator::new();
    let mut x = 5u32;
    let keys: Vec<Key> = "0123456789.+-*/^%()!=\u{3c0}ansiqrtMABCSK \u{2190}\u{2192}\u{2191}\u{2193}\u{2190}\u{2191}\r\u{8}\u{11}\u{12}\u{13}".chars().filter_map(Key::from_char).collect();
    for _ in 0..60_000 {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        c.on_key(keys[(x >> 9) as usize % keys.len()]);
        let (a, b) = c.input_at_cursor();
        assert_eq!(a.len() + b.len(), c.input().len());
        assert!(c.marked().is_none_or(|i| i < c.tape().len()));
        assert!(c.so_far().is_none_or(|s| !s.is_empty()));
    }
}

fn alg(keys: &str) -> Calculator {
    let mut c = Calculator::new();
    press(&mut c, keys);
    c.on_key(Key::Enter);
    c
}

#[test]
fn answers_come_with_what_the_rounding_hides() {
    assert_eq!(alg("1/3+1/4").answer(), ("0.583333333333".into(), "= 7/12".into()));
    assert_eq!(alg("100!").answer(), ("9.33262154439e157".into(), "158 digits: D shows them all".into()));
    assert_eq!(alg("x^2=9").answer().0, "x = -3, 3");
    assert_eq!(alg("60 mph in km/h").answer().0, "96.56064 km/h");
    assert_eq!(alg("60 mph in km/h").tape()[0].answer, "96.56064 km/h");
    assert_eq!(alg("2+2").tape()[0].answer, "", "a plain number needs no words");
}

#[test]
fn details_have_every_digit() {
    let mut c = alg("100!");
    c.on_key(Key::Char('D'));
    let View::Page(p) = c.view() else { panic!() };
    assert_eq!(p.parts[0].1.len(), 158);
    assert_eq!(c.on_key(Key::F(4)), Action::Stay, "back to the sums, not out of the app");
    assert!(matches!(c.view(), View::Sums));
    let mut c = alg("diff(sin(x)^2)");
    c.on_key(Key::Char('D'));
    let View::Page(p) = c.view() else { panic!() };
    assert!(p.parts.len() >= 4, "{:?}", p.parts);
}

#[test]
fn a_graph_from_what_is_typed() {
    let mut c = Calculator::new();
    press(&mut c, "x^2-4");
    assert_eq!(c.hint(), "F2 draws it");
    c.on_key(Key::F(2));
    press(&mut c, "r");
    let View::Graph(g) = c.view() else { panic!() };
    assert_eq!(g.said(), "Crosses at x = 2");
    c.on_key(Key::F(4));
    assert_eq!(c.input(), "x^2-4", "still there to change");
    press(&mut c, "+1");
    c.on_key(Key::F(2));
    let View::Graph(g) = c.view() else { panic!() };
    assert_eq!(g.lines(), ["x^2-4", "x^2-4+1"]);
    // Nothing to draw says so.
    let mut c = Calculator::new();
    c.on_key(Key::F(2));
    assert!(c.error().is_some());
}

#[test]
fn bits_become_the_answer() {
    let mut c = alg("5");
    press(&mut c, "Pn");
    c.on_key(Key::Enter);
    assert_eq!(c.ans(), 250.0);
    let mut c = alg("1/2");
    c.on_key(Key::Char('P'));
    assert!(c.error().is_some());
}

/// Names, functions, exact answers and curves are all there tomorrow.
#[test]
fn everything_named_is_saved() {
    let mut c = Calculator::new();
    for l in ["r=1/3", "w=5 km/h", "g(x)=h2(x)+r", "h2(x)=x^2", "g(x)=h2(x)+r", "t=20 c", "p=3/s", "p=3/(2 s)", "1/3 mi"] {
        press(&mut c, "CC");
        press(&mut c, l);
        c.on_key(Key::Enter);
    }
    press(&mut c, "g");
    c.on_key(Key::F(2));
    let json = serde_json::to_string(&c.to_saved()).unwrap();
    let mut d = Calculator::new();
    d.load(serde_json::from_str(&json).unwrap()).unwrap();
    assert_eq!(d.names().numbers.len(), c.names().numbers.len(), "{json}");
    for ((n, a), (_, b)) in c.names().numbers.iter().zip(&d.names().numbers) {
        assert_eq!((&a.num, a.dim), (&b.num, b.dim), "{n}");
    }
    assert_eq!(d.names().functions, c.names().functions);
    assert_eq!(d.names().ans.num, c.names().ans.num);
    assert_eq!(d.to_saved(), c.to_saved());
}

#[test]
fn equals_and_spaces_are_typed() {
    assert_eq!(alg("2+2=").ans(), 4.0);
    let mut c = Calculator::new();
    press(&mut c, "  5 ft");
    assert_eq!(c.input(), "5 ft");
    // C clears the line, and again clears the answer.
    let mut c = alg("7");
    press(&mut c, "12C");
    assert_eq!((c.input(), c.ans()), ("", 7.0));
    press(&mut c, "C");
    assert_eq!(c.ans(), 0.0);
}

#[test]
fn random_keys_on_every_screen() {
    let all: Vec<Key> = "0123456789.x+-*/^%!()=, abcdefghilmnoprstwDPABCKSMXYTUH?".chars().map(Key::Char).chain([Key::Enter, Key::Backspace, Key::Left, Key::Right, Key::Up, Key::Down, Key::F(1), Key::F(2), Key::F(3), Key::F(4)]).collect();
    let mut seed = 9u64;
    let mut c = Calculator::new();
    let mut seen = [0; 13];
    for i in 0..60_000 {
        if i % 300 == 0 {
            // A curve to begin with: random keys seldom make one.
            for _ in 0..3 {
                c.on_key(Key::Backspace);
            }
            for _ in 0..2 {
                c.on_key(Key::F(4));
            }
            press(&mut c, "CC");
            if i % 3300 == 0 {
                c.on_key(Key::F(3));
                press(&mut c, ["g", "h", "i"][i / 3300 % 3]);
            } else if i % 900 == 0 {
                // A program from the list, or a new one.
                c.on_key(Key::F(3));
                press(&mut c, "r");
                for _ in 0..i / 900 % 9 {
                    c.on_key(Key::Down);
                }
                press(&mut c, ["\r", "e", "n"][i / 900 % 3]);
            } else {
                press(&mut c, ["x^2-2", "1/x", "sin(x)", "x^5=1\r", "[3,1,4,1,5;9,2,6,5,3]", "randint(1,6,30)", "x^2+y^2<=9", "r=a*cos(3t)", "[cos(t),sin(b t)]", "x^2-a*y^2"][i / 300 % 10]);
                c.on_key(Key::F(2));
            }
        }
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        c.on_key(all[(seed >> 33) as usize % all.len()]);
        if c.playing() {
            c.play();
        }
        seen[match c.view() { View::Sums => 0, View::Graph(_) => 1, View::Bits(_) => 2, View::Page(_) => 3, View::Sheet(_) => 4, View::Plane(_) => 5, View::Data(_) => 6, View::Solid(_) => 7, View::Programs(Desk::List(..)) => 8, View::Programs(Desk::Write(_)) => 9, View::Programs(Desk::Run(_)) => 10, View::Money(_) => 11, View::Guide(_) => 12 }] += 1;
        if i % 500 == 0 {
            let mut d = Calculator::new();
            let saved = serde_json::to_string(&c.to_saved()).unwrap();
            d.load(serde_json::from_str(&saved).unwrap()).unwrap();
            let (a, b) = (d.to_saved(), c.to_saved());
            assert!((a.ans - b.ans).abs() <= 1e-14 * b.ans.abs(), "{} {}", a.ans, b.ans);
            assert_eq!((a.exact, a.names, a.graphs, a.programs), (b.exact, b.names, b.graphs, b.programs));
        }
    }
    assert!(seen.iter().all(|n| *n > 40), "{seen:?}");
}

#[test]
fn a_grid_is_filled_in_and_used() {
    let mut c = Calculator::new();
    press(&mut c, "a=");
    c.on_key(Key::F(3));
    press(&mut c, "g1\r2\r3\r1/2");
    let View::Sheet(s) = c.view() else { panic!() };
    assert_eq!(s.text(), "[1,2;3,1/2]");
    c.on_key(Key::F(1));
    assert_eq!(c.input(), "a=[1,2;3,1/2]");
    press(&mut c, "\rinv(a)\rD");
    let View::Page(p) = c.view() else { panic!() };
    assert_eq!(p.title, "Step by step");
    assert!(p.parts.len() > 3, "{:?}", p.parts);
    // Rows and columns come and go.
    let mut c = Calculator::new();
    c.on_key(Key::F(3));
    press(&mut c, "g1\r2\r3\r4\r5\r6\r\r");
    let View::Sheet(s) = c.view() else { panic!() };
    assert_eq!((s.rows(), s.text().as_str()), (4, "[1,2;3,4;5,6]"), "an empty row at the end doesn't count");
    press(&mut c, "T");
    let View::Sheet(s) = c.view() else { panic!() };
    assert_eq!(s.text(), "[1,3,5;2,4,6]");
    press(&mut c, "Y");
    let View::Sheet(s) = c.view() else { panic!() };
    assert_eq!(s.text(), "[3,5;4,6]");
}

#[test]
fn brackets_close_in_their_own_order() {
    assert_eq!(alg("det([1,2;3,4").answer().0, "-2");
    assert_eq!(alg("2*(3+[1+1").answer().0, "10");
}

#[test]
fn complex_answers_are_kept_and_drawn() {
    let mut c = alg("x^3=1");
    assert_eq!(c.answer(), ("x = 1".into(), "and 2 complex: D shows them, F2 draws them".into()));
    c.on_key(Key::F(2));
    let View::Plane(p) = c.view() else { panic!() };
    assert_eq!(p.points.len(), 3);
    c.on_key(Key::Right);
    let View::Plane(p) = c.view() else { panic!() };
    assert_eq!(p.about(), "size 1   angle -120 degrees");
    let c = alg("(1/3+2i)/7");
    let mut d = Calculator::new();
    d.load(serde_json::from_str(&serde_json::to_string(&c.to_saved()).unwrap()).unwrap()).unwrap();
    assert_eq!(d.names().ans.num, c.names().ans.num);
}

#[test]
fn data_is_drawn_and_fitted() {
    let mut c = Calculator::new();
    press(&mut c, "d=[1,2,3,4,5;2.1,3.9,6.2,7.8,10.1]\r");
    c.on_key(Key::F(2));
    let View::Data(d) = c.view() else { panic!() };
    assert_eq!((d.title(), d.xs.len()), ("Points", 5));
    c.on_key(Key::Down);
    let View::Data(d) = c.view() else { panic!() };
    assert_eq!(d.fit.as_ref().unwrap().text, "1.99x + 0.05");
    press(&mut c, "s");
    c.on_key(Key::F(4));
    press(&mut c, "fit(10)\r");
    assert_eq!(c.answer().0, "19.95");
    let c = alg("mean([1,2,4])");
    assert_eq!(c.answer(), ("2.33333333333".into(), "= 7/3".into()));
}

#[test]
fn a_formula_is_drawn_over_its_question() {
    let mut c = Calculator::new();
    for k in "taylor(sin(x),7)".chars() {
        c.on_key(Key::Char(k));
    }
    c.on_key(Key::Enter);
    c.on_key(Key::F(2));
    let View::Graph(g) = c.view() else { panic!() };
    assert_eq!(g.lines(), ["sin(x)", "x-x^3/6+x^5/120-x^7/5040"]);
}

#[test]
fn a_program_is_written_run_and_kept() {
    let text = |c: &Calculator| if let View::Programs(Desk::Run(r)) = c.view() { r.words(38, 20).join("|") } else { panic!("not running") };
    let mut c = Calculator::new();
    c.on_key(Key::F(3));
    press(&mut c, "rnTimes table\rask \"Of?\", n\rfor k=1 to 3\rprint k, \" x \", n, \" = \", k*n\rend");
    c.on_key(Key::F(2));
    c.play();
    press(&mut c, "7\r");
    assert!(c.playing());
    c.play();
    assert_eq!(text(&c), "Of? 7|1 x 7 = 7|2 x 7 = 14|3 x 7 = 21");
    assert!(!c.playing());
    // Back to the writing, and a mistake shows itself.
    press(&mut c, "\r");
    press(&mut c, "\rdance");
    let before = c.to_saved().programs;
    assert!(before[0].ends_with("end\ndance"), "what is being written is saved too");
    c.on_key(Key::F(2));
    let View::Programs(Desk::Write(p)) = c.view() else { panic!() };
    assert_eq!(p.trouble.as_ref().map(|t| (t.line, t.what.as_str())), Some((5, "I don't know how to dance")));
    // The line comes out, and goes in again somewhere else.
    c.on_key(Key::F(3));
    c.on_key(Key::F(4));
    assert_eq!(c.programs(), ["# Times table\nask \"Of?\", n\nfor k=1 to 3\nprint k, \" x \", n, \" = \", k*n\nend"]);
    let mut d = Calculator::new();
    d.load(serde_json::from_str(&serde_json::to_string(&c.to_saved()).unwrap()).unwrap()).unwrap();
    assert_eq!(d.programs(), c.programs());
    // Something that goes wrong while it runs leads back to its line.
    press(&mut c, "nOops\rx=0\rprint 1/x");
    c.on_key(Key::F(2));
    c.play();
    press(&mut c, "\r");
    let View::Programs(Desk::Write(p)) = c.view() else { panic!() };
    assert_eq!((p.row, p.trouble.as_ref().map(|t| t.what.as_str())), (2, Some("Can't divide by zero")));
    c.on_key(Key::F(4));
    // X twice, and one that came with it can't go.
    press(&mut c, "xx");
    assert_eq!(c.programs().len(), 1);
    press(&mut c, "xxxx");
    assert!(c.programs().is_empty());
    press(&mut c, "xxe");
    c.on_key(Key::F(4));
    assert!(c.programs().is_empty(), "looking isn't changing");
    // Nothing it does changes the calculator.
    c.on_key(Key::F(4));
    press(&mut c, "n=5\r");
    c.on_key(Key::F(3));
    press(&mut c, "rn\rn=n+1\rprint n");
    c.on_key(Key::F(2));
    c.play();
    assert_eq!(text(&c), "6");
    for _ in 0..3 {
        c.on_key(Key::F(4));
    }
    press(&mut c, "n\r");
    assert_eq!(c.answer().0, "5");
}

#[test]
fn u_takes_things_back() {
    let mut c = Calculator::new();
    press(&mut c, "12+30");
    c.on_key(Key::Backspace);
    press(&mut c, "UU");
    assert_eq!(c.input(), "", "typing is one step, and Backspace another");
    press(&mut c, "k=5\rk*2\r");
    assert_eq!((c.answer().0.as_str(), c.tape().len()), ("10", 2));
    press(&mut c, "U");
    assert_eq!((c.input(), c.answer().0.as_str(), c.tape().len()), ("k*2", "5", 1));
    press(&mut c, "UU");
    assert!(c.names().numbers.is_empty() && c.input() == "k=5", "{}", c.input());
    // Names that were forgotten come back.
    press(&mut c, "\r");
    c.on_key(Key::F(3));
    press(&mut c, "f");
    assert!(c.names().numbers.is_empty());
    press(&mut c, "U");
    assert_eq!(c.names().numbers.len(), 1);
    // The stack too.
    press(&mut c, "M3\r4+U");
    assert_eq!(c.rpn_register(1), "3");
    let mut c = Calculator::new();
    press(&mut c, "U");
    assert_eq!(c.error(), Some("Nothing to take back"));
}

#[test]
fn the_cursor_goes_where_it_went_wrong() {
    for (line, want) in [("2+*3", "2+|*3"), ("sin(3))+1", "sin(3)|)+1"), ("4+zz*2", "4+zz|*2"), ("(1+2", ""), ("1..2+3", "1.|.2+3"), ("*2+*3", "*2+|*3"), ("3+", "3+|"), ("[1,2;3", "[1,2;|3"), ("5&3", ""), ("solve(x^2,)", "solve(x^2,|)")] {
        let mut c = Calculator::new();
        press(&mut c, line);
        c.on_key(Key::Left);
        press(&mut c, "\r");
        if c.error().is_some() {
            let (a, b) = c.input_at_cursor();
            assert_eq!(format!("{a}|{b}"), want, "{line}: {:?}", c.error());
        } else {
            assert_eq!(want, "", "{line}");
        }
    }
}
