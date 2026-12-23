//! Drawing. Layout comes from the canvas size; nothing is hard-coded to the
//! panel resolution. One full redraw per key press (no timed redraws).


use calc_core::calculator::Overlay;
use calc_core::functions::NumberBase;
use calc_core::{Calculator, Mode};
use gam::menu::*;
use gam::GlyphStyle;
use precursor_appkit::screen::{Screen, MARGIN};

const FOOTER: &str = "F1 math  F2 trig  F3 more  ↑ old sums  F4 leave";

/// Right-aligned single line ending at the right margin, top at `y`.
fn text_right(screen: &Screen, y: isize, style: GlyphStyle, text: &str) {
    let w = screen.size().x;
    screen.text_right(Point::new(w - MARGIN, y), (w - 2 * MARGIN) as u16, style, text);
}

/// The main result: as large as fits. Long binary takes two small lines
/// rather than losing its last digits.
fn big_value(screen: &Screen, y: isize, value: &str) {
    let n = value.chars().count();
    if n <= 20 {
        // Large text set from the right loses its last character: let that be a space.
        text_right(screen, y, GlyphStyle::Large, &format!("{value} "));
    } else if n <= 32 {
        text_right(screen, y, GlyphStyle::Regular, value);
    } else {
        let small = screen.line_height(GlyphStyle::Small) - 2;
        let first: String = value.chars().take(n - n / 2).collect();
        let rest: String = value.chars().skip(n - n / 2).collect();
        text_right(screen, y, GlyphStyle::Small, &first);
        text_right(screen, y + small, GlyphStyle::Small, &rest);
    }
}

/// Shown until there is a tape to show: what to type, and the capital-letter keys.
const HELP_ALG: [&str; 10] = [
    "Type a sum and press Enter.",
    "",
    "355/113     2^10+24     7!",
    "sqrt(2)*10     sin(30)     17%5",
    "*2 carries on from the last answer.",
    "↑ brings an old sum back.",
    "",
    "M  algebra or RPN     C  clear",
    "A  degrees, radians, gradians",
    "B  decimal, hex, octal, binary",
];

const HELP_RPN: [&str; 10] = [
    "Numbers first, then what to do with them.",
    "",
    "3 Enter 4 +     adds 3 and 4",
    "x  swap X and Y     n  change the sign",
    "l  take back the last X",
    "↑ ↓  roll the stack",
    "",
    "M  algebra or RPN     C  clear",
    "A  degrees, radians, gradians",
    "B  decimal, hex, octal, binary",
];

/// Label at the left, value right-aligned on the same row.
fn row(screen: &Screen, y: isize, style: GlyphStyle, label: &str, value: &str) {
    let h = screen.line_height(style);
    if style == GlyphStyle::Large {
        big_value(screen, y, value);
    } else {
        text_right(screen, y, style, value);
    }
    screen.text_in(Point::new(MARGIN, y), Point::new(MARGIN + 34, y + h), GlyphStyle::Small, label);
}

/// The input with a cursor in it, at most `most` characters around the cursor.
fn input_line(before: &str, after: &str, most: usize) -> String {
    let after_n = after.chars().count().min(most / 3);
    let n = before.chars().count();
    let room = most - after_n;
    let mut s = String::new();
    if n > room {
        s.push('…');
        s.extend(before.chars().skip(n - room + 1));
    } else {
        s.push_str(before);
    }
    s.push(if after.is_empty() { '_' } else { '|' });
    s.extend(after.chars().take(after_n));
    if after.chars().count() > after_n {
        s.push('…');
    }
    s
}

/// The paper: it comes out of the slot above the display and goes up. Where the
/// tape begins its edge is torn; a long one runs off the top.
fn draw_tape(screen: &Screen, calc: &Calculator, top: isize, floor: isize) {
    const EDGE: isize = 8;
    let w = screen.size().x;
    let (small, regular) = (screen.line_height(GlyphStyle::Small), screen.line_height(GlyphStyle::Regular));
    let (left, right) = (EDGE + 14, w - EDGE - 14);
    let tape = calc.tape();
    let mark = calc.marked();
    let show = |v: f64| {
        let s = calc_core::format::format_number(v, calc.base());
        // Long binary numbers would need several lines.
        if s.chars().count() > 34 { calc_core::format::format_number(v, NumberBase::Decimal) } else { s }
    };
    // Short sums share a line with their answer.
    let shared = |expr: &str, answer: &str| expr.chars().count() + answer.chars().count() <= 32;
    let mut y = floor - 10;
    // The marked sum is always in view, with one after it if there is one.
    let newest = mark.map_or(tape.len(), |m| if tape.len() - m > 8 { m + 4 } else { tape.len() });
    let mut frame = None;
    let mut first = newest;
    for i in (0..newest).rev() {
        let answer = show(tape[i].result);
        let one = shared(&tape[i].expr, &answer);
        let height = if one { regular + 5 } else { regular + small + 6 };
        if y - height < top + 2 {
            break;
        }
        y -= height;
        let at = if one { y } else { y + small + 1 };
        screen.text_right(Point::new(right, at), 230, GlyphStyle::Bold, &answer);
        let (style, most) = if one { (GlyphStyle::Regular, 32) } else { (GlyphStyle::Small, 46) };
        let edge = if one { right - 9 * answer.chars().count() as isize } else { right };
        screen.text_in(Point::new(left, y), Point::new(edge.max(left + 40), y + screen.line_height(style)), style, &calc_core::format::ellipsize(&tape[i].expr, most));
        if mark == Some(i) {
            frame = Some((y - 2, y + height - 3));
        }
        first = i;
    }
    let mut rects = Vec::new();
    let paper_top = if tape.is_empty() {
        let help = if calc.mode() == Mode::Rpn { HELP_RPN } else { HELP_ALG };
        let y = floor - 16 - (small + 3) * help.len() as isize;
        for (i, line) in help.iter().enumerate() {
            screen.text_in(Point::new(left, y + (small + 3) * i as isize), Point::new(right, y + (small + 3) * i as isize + small), GlyphStyle::Small, line);
        }
        Some(y - 12)
    } else if first == 0 && y > top + 12 {
        Some(y - 12)
    } else {
        None
    };
    let start = paper_top.unwrap_or(top);
    if let Some(t) = paper_top {
        // Torn: a zigzag.
        rects.extend((EDGE..w - EDGE).map(|x| {
            let p = (x - EDGE) % 8;
            let y = t + if p < 4 { p } else { 8 - p };
            (Point::new(x, y), Point::new(x, y + 1))
        }));
    }
    rects.push((Point::new(EDGE, start), Point::new(EDGE, floor)));
    rects.push((Point::new(w - EDGE - 1, start), Point::new(w - EDGE - 1, floor)));
    // The holes at both sides, and the slot.
    for y in (start + 10..floor - 6).step_by(14) {
        rects.push((Point::new(EDGE + 5, y), Point::new(EDGE + 7, y + 2)));
        rects.push((Point::new(w - EDGE - 8, y), Point::new(w - EDGE - 6, y + 2)));
    }
    rects.push((Point::new(MARGIN - 2, floor - 3), Point::new(w - MARGIN + 1, floor)));
    screen.fill_rects(rects, PixelColor::Dark);
    if let Some((a, b)) = frame {
        screen.frame(Point::new(left - 5, a), Point::new(right + 4, b), 1);
    }
}

pub fn draw(screen: &Screen, calc: &Calculator, status: &str) {
    screen.clear();
    let top = screen.header(&format!("Calculator   {}", calc.status_line()));
    let mut bottom = screen.footer(FOOTER);
    let small = screen.line_height(GlyphStyle::Small);
    let regular = screen.line_height(GlyphStyle::Regular);
    let large = screen.line_height(GlyphStyle::Large);

    if !status.is_empty() {
        bottom -= small;
        screen.text_in(Point::new(MARGIN, bottom), Point::new(screen.size().x - MARGIN, bottom + small), GlyphStyle::Small, status);
    }

    // Bottom-up: main value, then the line above it, then the tape in what's left.
    let mut y = bottom - large;
    let floor = match calc.mode() {
        Mode::Algebraic => {
            // The answer grows while the sum is typed.
            let so_far = calc.so_far();
            match calc.error() {
                Some(e) => text_right(screen, y, GlyphStyle::Bold, e),
                None => row(screen, y, GlyphStyle::Large, if so_far.is_some() { "so far" } else { "ans" }, &calc_core::format::format_number(so_far.unwrap_or(calc.ans()), calc.base())),
            }
            y -= regular + 2;
            let (before, after) = calc.input_at_cursor();
            text_right(screen, y, GlyphStyle::Regular, &input_line(before, after, 38));
            y - 6
        }
        Mode::Rpn => {
            row(screen, y, GlyphStyle::Large, "X", &calc.rpn_register(0));
            for (i, label) in [(1, "Y"), (2, "Z"), (3, "T")] {
                y -= regular;
                row(screen, y, GlyphStyle::Regular, label, &calc.rpn_register(i));
            }
            y -= small + 2;
            let last = calc_core::format::format_number(calc.rpn().last_x(), calc.base());
            match calc.error() {
                Some(e) => text_right(screen, y, GlyphStyle::Small, e),
                None => row(screen, y, GlyphStyle::Small, "LASTx", &last),
            }
            y - 6
        }
    };
    draw_tape(screen, calc, top, floor);

    match calc.overlay() {
        Overlay::None => {}
        Overlay::Menu(menu) => {
            let items: Vec<String> = menu.items().iter().map(|i| format!("{}  {}", i.key, i.text())).collect();
            draw_box(screen, top, menu.title(), &items, "key: choose   F4/Bksp: close");
        }
        Overlay::Store => draw_box(screen, top, "Store X / ans", &[String::from("0-9  register M0-M9")], "F4/Bksp: cancel"),
        Overlay::Recall => {
            let items: Vec<String> = calc
                .memory()
                .iter()
                .enumerate()
                .map(|(i, v)| format!("{}  {}", i, calc_core::format::format_number(*v, calc.base())))
                .collect();
            draw_box(screen, top, "Recall M0-M9", &items, "F4/Bksp: cancel");
        }
    }
    screen.flush();
}

/// A framed panel over the main display.
fn draw_box(screen: &Screen, top: isize, title: &str, items: &[String], hint: &str) {
    let w = screen.size().x;
    let reg = screen.line_height(GlyphStyle::Regular);
    let small = screen.line_height(GlyphStyle::Small);
    let height = reg + 6 + reg * items.len() as isize + small + 8;
    let tl = Point::new(MARGIN + 4, top + 4);
    let br = Point::new(w - MARGIN - 4, (top + 4 + height).min(screen.size().y - 2));
    screen.fill(tl, br, PixelColor::Light);
    screen.frame(tl, br, 2);
    let mut y = tl.y + 4;
    screen.text_in(Point::new(tl.x + 8, y), Point::new(br.x - 8, y + reg), GlyphStyle::Bold, title);
    y += reg + 4;
    for item in items {
        if y + reg > br.y - small {
            break;
        }
        screen.text_in(Point::new(tl.x + 8, y), Point::new(br.x - 8, y + reg), GlyphStyle::Regular, item);
        y += reg;
    }
    screen.text_in(Point::new(tl.x + 8, br.y - small - 2), Point::new(br.x - 8, br.y - 2), GlyphStyle::Small, hint);
}
