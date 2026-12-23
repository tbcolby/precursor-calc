//! A number as the bits it is made of, to look at and to flip.

use alloc::format;
use alloc::string::String;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bits {
    value: u64,
    /// 8, 16, 32 or 64.
    width: u32,
    /// The marked bit: 0 is the last one.
    at: u32,
}

impl Bits {
    /// In the narrowest width that holds `v`.
    pub fn new(v: i64) -> Bits {
        let need = if v < 0 { 65 - v.leading_ones() } else { 64 - v.leading_zeros() };
        let width = [8, 16, 32].into_iter().find(|w| need <= *w).unwrap_or(64);
        Bits { value: 0, width, at: 0 }.with(v as u64)
    }

    fn with(self, value: u64) -> Bits { Bits { value: value & self.mask(), ..self } }

    fn mask(&self) -> u64 { u64::MAX >> (64 - self.width) }

    pub fn width(&self) -> u32 { self.width }

    pub fn at(&self) -> u32 { self.at }

    pub fn is_set(&self, bit: u32) -> bool { self.value >> bit & 1 == 1 }

    pub fn unsigned(&self) -> u64 { self.value }

    /// Read as two's complement.
    pub fn signed(&self) -> i64 {
        let up = 64 - self.width;
        (self.value << up) as i64 >> up
    }

    /// Left is towards the bigger bits; up and down are a row of eight.
    pub fn go(&mut self, by: i32) {
        let to = self.at as i32 + by;
        if (0..self.width as i32).contains(&to) {
            self.at = to as u32;
        }
    }

    /// One of the keys of the bit view. False if it means nothing here.
    pub fn key(&mut self, c: char) -> bool {
        let v = self.value;
        *self = match c {
            ' ' => self.with(v ^ 1 << self.at),
            '0' => self.with(v & !(1 << self.at)),
            '1' => self.with(v | 1 << self.at),
            'n' => self.with(!v),
            '-' => self.with(v.wrapping_neg()),
            'l' => self.with(v << 1),
            // The sign bit comes from the left as nothing: a plain shift.
            'r' => self.with(v >> 1),
            // Round the corner, so that nothing is lost.
            'o' => self.with(v << 1 | v >> (self.width - 1)),
            'b' => self.with(v.swap_bytes() >> (64 - self.width)),
            'c' => self.with(0),
            'w' => {
                let signed = self.signed();
                let width = if self.width == 64 { 8 } else { self.width * 2 };
                Bits { value: 0, width, at: self.at.min(width - 1) }.with(signed as u64)
            }
            _ => return false,
        };
        true
    }

    pub fn hex(&self) -> String { format!("{:0w$X}", self.value, w = self.width as usize / 4) }

    pub fn octal(&self) -> String { format!("{:o}", self.value) }

    pub fn ones(&self) -> u32 { self.value.count_ones() }

    /// The bytes as letters, where they are letters.
    pub fn letters(&self) -> String {
        (0..self.width / 8).rev().map(|i| (self.value >> (i * 8)) as u8).map(|b| if (32..127).contains(&b) { b as char } else { '.' }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_and_signs() {
        for (v, w) in [(0, 8), (255, 8), (256, 16), (-1, 8), (-128, 8), (-129, 16), (i64::MIN, 64), (i64::MAX, 64), (1 << 31, 32)] {
            let b = Bits::new(v);
            assert_eq!(b.width(), w, "{v}");
            assert!(b.signed() == v || b.unsigned() == v as u64, "{v}");
        }
        assert_eq!((Bits::new(255).signed(), Bits::new(255).unsigned()), (-1, 255));
    }

    #[test]
    fn keys() {
        let press = |v, keys: &str| {
            let mut b = Bits::new(v);
            keys.chars().for_each(|k| assert!(b.key(k)));
            b
        };
        assert_eq!(press(5, " ").unsigned(), 4);
        assert_eq!(press(5, "n").unsigned(), 250);
        assert_eq!(press(5, "-").signed(), -5);
        assert_eq!(press(0x81, "o").unsigned(), 3);
        assert_eq!(press(0x1234, "b").unsigned(), 0x3412);
        assert_eq!(press(0x81, "l").unsigned(), 2);
        // Wider keeps the sign: -1 stays -1.
        assert_eq!(press(-1, "w").signed(), -1);
        assert_eq!(press(-1, "wwww").signed(), -1);
        assert_eq!(press(0x4869, "").letters(), "Hi");
        let mut b = Bits::new(1);
        b.go(-1);
        assert_eq!(b.at(), 0);
        b.go(7);
        b.go(1);
        assert_eq!(b.at(), 7);
        assert!(!b.key('z'));
    }
}
