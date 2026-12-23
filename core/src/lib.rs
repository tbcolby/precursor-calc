//! Pure logic for the Precursor calculator. Nothing here depends on Xous, so
//! `cargo test` runs on any host.
//!
//! * [`functions`]: unary functions, binary operators, errors (never NaN/inf).
//! * [`parser`]: infix expressions with correct unary minus, prefix functions,
//!   postfix `!` and implicit multiplication.
//! * [`rpn`]: four-level stack with HP-style stack lift.
//! * [`format`]: display formatting (12 significant digits, bases).
//! * [`program`]: programs written and run on the device.
//! * [`menu`]: the F1-F3 menus.
//! * [`calculator`]: the key-driven controller and its saved state.

// std is needed for f64 transcendental functions (sin, powf, ln).

extern crate alloc;

pub mod algebra;
pub mod big;
pub mod bits;
pub mod calculator;
pub mod calculus;
pub mod complex;
pub mod eval;
pub mod expr;
pub mod format;
pub mod functions;
pub mod graph;
pub mod grid;
pub mod guide;
pub mod menu;
pub mod money;
pub mod parser;
pub mod program;
pub mod rpn;
pub mod solid;
pub mod stats;
pub mod units;

pub use calculator::{Action, Calculator, LoadError, Mode, Overlay, Saved, STATE_VERSION};

#[cfg(test)]
mod engine_tests;
#[cfg(test)]
mod tests;
