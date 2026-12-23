//! Whole numbers of any length and exact fractions.
//!
//! Sized for a 100 MHz processor without a floating-point unit: at most
//! [`MAX_LIMBS`] words above the line (about 4,900 digits) and
//! [`MAX_DEN_LIMBS`] below it. Anything past that returns `None` and the caller
//! carries on with an ordinary rounded number.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cmp::Ordering;

pub const MAX_LIMBS: usize = 512;
pub const MAX_DEN_LIMBS: usize = 64;

/// A whole number, zero or more. Little-endian words without zeros at the top.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Nat(Vec<u32>);

impl From<u64> for Nat {
    fn from(v: u64) -> Self { Nat(vec![v as u32, (v >> 32) as u32]).trim() }
}

impl Nat {
    pub fn zero() -> Self { Nat(Vec::new()) }

    pub fn one() -> Self { Nat(vec![1]) }

    fn trim(mut self) -> Self {
        while self.0.last() == Some(&0) {
            self.0.pop();
        }
        self
    }

    pub fn is_zero(&self) -> bool { self.0.is_empty() }

    pub fn is_one(&self) -> bool { self.0 == [1] }

    pub fn is_even(&self) -> bool { self.0.first().is_none_or(|l| l & 1 == 0) }

    pub fn limbs(&self) -> usize { self.0.len() }

    pub fn bits(&self) -> usize { self.0.last().map_or(0, |t| self.0.len() * 32 - t.leading_zeros() as usize) }

    pub fn bit(&self, i: usize) -> bool { self.0.get(i / 32).is_some_and(|l| l >> (i % 32) & 1 == 1) }

    pub fn to_u64(&self) -> Option<u64> {
        match self.0[..] {
            [] => Some(0),
            [a] => Some(a as u64),
            [a, b] => Some(a as u64 | (b as u64) << 32),
            _ => None,
        }
    }

    pub fn compare(&self, o: &Nat) -> Ordering {
        self.0.len().cmp(&o.0.len()).then_with(|| self.0.iter().rev().cmp(o.0.iter().rev()))
    }

    pub fn add(&self, o: &Nat) -> Nat {
        let (long, short) = if self.0.len() >= o.0.len() { (self, o) } else { (o, self) };
        let mut out = Vec::with_capacity(long.0.len() + 1);
        let mut carry = 0u64;
        for (i, &a) in long.0.iter().enumerate() {
            let t = a as u64 + short.0.get(i).copied().unwrap_or(0) as u64 + carry;
            out.push(t as u32);
            carry = t >> 32;
        }
        out.push(carry as u32);
        Nat(out).trim()
    }

    /// `self - o`; `o` must not be the larger one.
    pub fn sub(&self, o: &Nat) -> Nat {
        debug_assert!(self.compare(o) != Ordering::Less);
        let mut out = Vec::with_capacity(self.0.len());
        let mut borrow = 0i64;
        for (i, &a) in self.0.iter().enumerate() {
            let t = a as i64 - o.0.get(i).copied().unwrap_or(0) as i64 - borrow;
            out.push(t as u32);
            borrow = (t < 0) as i64;
        }
        Nat(out).trim()
    }

    pub fn mul(&self, o: &Nat) -> Nat {
        if self.is_zero() || o.is_zero() {
            return Nat::zero();
        }
        let mut out = vec![0u32; self.0.len() + o.0.len()];
        for (i, &a) in self.0.iter().enumerate() {
            let mut carry = 0u64;
            for (j, &b) in o.0.iter().enumerate() {
                let t = a as u64 * b as u64 + out[i + j] as u64 + carry;
                out[i + j] = t as u32;
                carry = t >> 32;
            }
            out[i + o.0.len()] = carry as u32;
        }
        Nat(out).trim()
    }

    /// `self * m + a`, in place.
    pub fn mul_add_small(&mut self, m: u32, a: u32) {
        let mut carry = a as u64;
        for l in &mut self.0 {
            let t = *l as u64 * m as u64 + carry;
            *l = t as u32;
            carry = t >> 32;
        }
        if carry > 0 {
            self.0.push(carry as u32);
        }
        while self.0.last() == Some(&0) {
            self.0.pop();
        }
    }

    /// Divide in place and return the remainder. `d` must not be 0.
    pub fn div_small(&mut self, d: u32) -> u32 {
        let mut rem = 0u64;
        for l in self.0.iter_mut().rev() {
            let t = rem << 32 | *l as u64;
            *l = (t / d as u64) as u32;
            rem = t % d as u64;
        }
        while self.0.last() == Some(&0) {
            self.0.pop();
        }
        rem as u32
    }

    pub fn shl(&self, by: usize) -> Nat {
        if self.is_zero() {
            return Nat::zero();
        }
        let (words, bits) = (by / 32, by % 32);
        let mut out = vec![0u32; words];
        let mut carry = 0u64;
        for &l in &self.0 {
            let t = (l as u64) << bits | carry;
            out.push(t as u32);
            carry = t >> 32;
        }
        out.push(carry as u32);
        Nat(out).trim()
    }

    pub fn shr(&self, by: usize) -> Nat {
        let (words, bits) = (by / 32, by % 32);
        let rest = self.0.get(words..).unwrap_or(&[]);
        let out = (0..rest.len()).map(|i| ((rest[i] as u64 | (rest.get(i + 1).copied().unwrap_or(0) as u64) << 32) >> bits) as u32);
        Nat(out.collect()).trim()
    }

    /// Quotient and remainder (Knuth's algorithm D). `d` must not be 0.
    pub fn divrem(&self, d: &Nat) -> (Nat, Nat) {
        assert!(!d.is_zero(), "divided by nothing");
        if self.compare(d) == Ordering::Less {
            return (Nat::zero(), self.clone());
        }
        if d.0.len() == 1 {
            let mut q = self.clone();
            let r = q.div_small(d.0[0]);
            return (q, Nat::from(r as u64));
        }
        const LOW: u64 = 0xFFFF_FFFF;
        let s = d.0[d.0.len() - 1].leading_zeros() as usize;
        let v = d.shl(s).0;
        let mut u = self.shl(s).0;
        u.resize(self.0.len() + 1, 0);
        let n = v.len();
        let (top, next) = (v[n - 1] as u64, v[n - 2] as u64);
        let mut q = vec![0u32; u.len() - n];
        for j in (0..q.len()).rev() {
            let head = (u[j + n] as u64) << 32 | u[j + n - 1] as u64;
            let (mut guess, mut left) = (head / top, head % top);
            while guess > LOW || guess * next > (left << 32 | u[j + n - 2] as u64) {
                guess -= 1;
                left += top;
                if left > LOW {
                    break;
                }
            }
            let (mut borrow, mut carry) = (0i64, 0u64);
            for i in 0..n {
                let p = guess * v[i] as u64 + carry;
                carry = p >> 32;
                let t = u[i + j] as i64 - borrow - (p & LOW) as i64;
                u[i + j] = t as u32;
                borrow = (t < 0) as i64;
            }
            let t = u[j + n] as i64 - borrow - carry as i64;
            u[j + n] = t as u32;
            if t < 0 {
                guess -= 1;
                let mut carry = 0u64;
                for i in 0..n {
                    let t = u[i + j] as u64 + v[i] as u64 + carry;
                    u[i + j] = t as u32;
                    carry = t >> 32;
                }
                u[j + n] = u[j + n].wrapping_add(carry as u32);
            }
            q[j] = guess as u32;
        }
        u.truncate(n);
        (Nat(q).trim(), Nat(u).trim().shr(s))
    }

    pub fn gcd(&self, o: &Nat) -> Nat {
        let (mut a, mut b) = (self.clone(), o.clone());
        while !b.is_zero() {
            if let (Some(mut x), Some(mut y)) = (a.to_u64(), b.to_u64()) {
                while y != 0 {
                    (x, y) = (y, x % y);
                }
                return Nat::from(x);
            }
            let r = a.divrem(&b).1;
            a = b;
            b = r;
        }
        a
    }

    /// `self ^ e`, or `None` past the size limit.
    pub fn pow(&self, e: u32) -> Option<Nat> {
        if self.bits() > 1 && (self.bits() - 1).saturating_mul(e as usize) > MAX_LIMBS * 32 {
            return None;
        }
        let mut out = Nat::one();
        for i in (0..32 - e.leading_zeros()).rev() {
            out = out.mul(&out);
            if e >> i & 1 == 1 {
                out = out.mul(self);
            }
        }
        (out.0.len() <= MAX_LIMBS).then_some(out)
    }

    /// The whole part of the square root.
    pub fn sqrt(&self) -> Nat {
        if self.is_zero() {
            return Nat::zero();
        }
        let mut x = Nat::one().shl(self.bits().div_ceil(2));
        loop {
            let y = x.add(&self.divrem(&x).0).shr(1);
            if y.compare(&x) != Ordering::Less {
                return x;
            }
            x = y;
        }
    }

    pub fn parse(digits: &str) -> Option<Nat> {
        let mut n = Nat::zero();
        for part in digits.as_bytes().chunks(9) {
            if !part.iter().all(u8::is_ascii_digit) {
                return None;
            }
            let v = part.iter().fold(0u32, |a, b| a * 10 + (b - b'0') as u32);
            n.mul_add_small(10u32.pow(part.len() as u32), v);
        }
        Some(n)
    }

    pub fn text(&self) -> String {
        let mut n = self.clone();
        let mut parts = Vec::new();
        while !n.is_zero() {
            parts.push(n.div_small(1_000_000_000));
        }
        let Some(first) = parts.pop() else { return String::from("0") };
        let mut s = format!("{first}");
        for p in parts.iter().rev() {
            s.push_str(&format!("{p:09}"));
        }
        s
    }
}

/// An exact fraction in lowest terms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rat {
    neg: bool,
    n: Nat,
    d: Nat,
}

impl From<i64> for Rat {
    fn from(v: i64) -> Self { Rat { neg: v < 0, n: Nat::from(v.unsigned_abs()), d: Nat::one() } }
}

impl Rat {
    pub fn zero() -> Self { Rat::from(0) }

    pub fn one() -> Self { Rat::from(1) }

    /// `None` when it is too long to keep exactly. `d` must not be 0.
    pub fn new(neg: bool, n: Nat, d: Nat) -> Option<Rat> {
        let (n, d) = if d.is_one() {
            (n, d)
        } else {
            let g = n.gcd(&d);
            if g.is_one() { (n, d) } else { (n.divrem(&g).0, d.divrem(&g).0) }
        };
        (n.limbs() <= MAX_LIMBS && d.limbs() <= MAX_DEN_LIMBS).then(|| Rat { neg: neg && !n.is_zero(), n, d })
    }

    pub fn ratio(n: i64, d: u64) -> Rat { Rat::new(n < 0, Nat::from(n.unsigned_abs()), Nat::from(d.max(1))).unwrap_or(Rat::zero()) }

    /// A number as typed: `12`, `.5`, `1.5e-3`.
    pub fn parse(text: &str) -> Option<Rat> {
        let (neg, text) = text.strip_prefix('-').map_or((false, text), |t| (true, t));
        let (digits, exp) = match text.split_once(['e', 'E']) {
            Some((d, e)) => (d, e.parse::<i32>().ok()?),
            None => (text, 0),
        };
        let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
        if whole.is_empty() && part.is_empty() {
            return None;
        }
        let n = Nat::parse(whole)?;
        let n = if part.is_empty() { n } else { n.mul(&Nat::from(10).pow(part.len() as u32)?).add(&Nat::parse(part)?) };
        let shift = exp.checked_sub(part.len() as i32)?;
        let ten = Nat::from(10).pow(shift.unsigned_abs())?;
        if shift >= 0 { Rat::new(neg, n.mul(&ten), Nat::one()) } else { Rat::new(neg, n, ten) }
    }

    pub fn is_zero(&self) -> bool { self.n.is_zero() }

    pub fn is_one(&self) -> bool { !self.neg && self.n.is_one() && self.d.is_one() }

    pub fn is_whole(&self) -> bool { self.d.is_one() }

    pub fn is_negative(&self) -> bool { self.neg }

    /// Above the line, without its sign.
    pub fn top(&self) -> &Nat { &self.n }

    pub fn bottom(&self) -> &Nat { &self.d }

    pub fn to_i64(&self) -> Option<i64> {
        let v = self.n.to_u64().filter(|_| self.is_whole())?;
        if self.neg { (v <= 1 << 63).then(|| (v as i64).wrapping_neg()) } else { i64::try_from(v).ok() }
    }

    pub fn neg(&self) -> Rat { Rat { neg: !self.neg && !self.is_zero(), ..self.clone() } }

    pub fn abs(&self) -> Rat { Rat { neg: false, ..self.clone() } }

    pub fn add(&self, o: &Rat) -> Option<Rat> {
        let (a, b, d) = if self.d == o.d {
            (self.n.clone(), o.n.clone(), self.d.clone())
        } else {
            (self.n.mul(&o.d), o.n.mul(&self.d), self.d.mul(&o.d))
        };
        if self.neg == o.neg {
            Rat::new(self.neg, a.add(&b), d)
        } else if a.compare(&b) == Ordering::Less {
            Rat::new(o.neg, b.sub(&a), d)
        } else {
            Rat::new(self.neg, a.sub(&b), d)
        }
    }

    pub fn sub(&self, o: &Rat) -> Option<Rat> { self.add(&o.neg()) }

    pub fn mul(&self, o: &Rat) -> Option<Rat> { Rat::new(self.neg != o.neg, self.n.mul(&o.n), self.d.mul(&o.d)) }

    /// `None` when `o` is 0, as well as when the answer is too long.
    pub fn div(&self, o: &Rat) -> Option<Rat> {
        if o.is_zero() {
            return None;
        }
        Rat::new(self.neg != o.neg, self.n.mul(&o.d), self.d.mul(&o.n))
    }

    /// `None` for `0^-1`, as well as when the answer is too long.
    pub fn pow(&self, e: i64) -> Option<Rat> {
        if e < 0 && self.is_zero() {
            return None;
        }
        // One, nothing and minus one can take any power.
        if self.is_zero() || (self.n.is_one() && self.is_whole()) {
            return Some(if e == 0 { Rat::one() } else if e % 2 == 0 { self.abs() } else { self.clone() });
        }
        let k = u32::try_from(e.unsigned_abs()).ok()?;
        let (n, d) = (self.n.pow(k)?, self.d.pow(k)?);
        let (n, d) = if e < 0 { (d, n) } else { (n, d) };
        // Already in lowest terms, so there is no need to look for a divisor.
        (d.limbs() <= MAX_DEN_LIMBS).then_some(Rat { neg: self.neg && k % 2 == 1, n, d })
    }

    /// The square root when it is a fraction too.
    pub fn sqrt(&self) -> Option<Rat> {
        if self.neg {
            return None;
        }
        let (n, d) = (self.n.sqrt(), self.d.sqrt());
        (n.mul(&n) == self.n && d.mul(&d) == self.d).then_some(Rat { neg: false, n, d })
    }

    pub fn floor(&self) -> Rat {
        let (q, r) = self.n.divrem(&self.d);
        let q = if self.neg && !r.is_zero() { q.add(&Nat::one()) } else { q };
        Rat { neg: self.neg && !q.is_zero(), n: q, d: Nat::one() }
    }

    pub fn trunc(&self) -> Rat { if self.neg { self.abs().floor().neg() } else { self.floor() } }

    pub fn compare(&self, o: &Rat) -> Ordering {
        match (self.neg, o.neg) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            _ => {
                let c = self.n.mul(&o.d).compare(&o.n.mul(&self.d));
                if self.neg { c.reverse() } else { c }
            }
        }
    }

    /// The nearest `f64`; infinite when there is none.
    pub fn to_f64(&self) -> f64 {
        if self.is_zero() {
            return 0.0;
        }
        // 65 or 66 bits of quotient, with what is cut off kept as a last sticky bit.
        let up = 65 + self.d.bits() as i32 - self.n.bits() as i32;
        let (n, d) = if up >= 0 { (self.n.shl(up as usize), self.d.clone()) } else { (self.n.clone(), self.d.shl(-up as usize)) };
        let (q, r) = n.divrem(&d);
        let cut = q.bits() - 64;
        let top = q.shr(cut);
        let sticky = !r.is_zero() || top.shl(cut) != q;
        let exp = cut as i32 - up;
        let v = (top.to_u64().unwrap_or(0) | sticky as u64) as f64;
        let half = exp / 2;
        let v = v * 2f64.powi(half) * 2f64.powi(exp - half);
        if self.neg { -v } else { v }
    }

    /// Exactly this `f64`. `None` when it isn't a number, or is too small to keep.
    pub fn from_f64(v: f64) -> Option<Rat> {
        if !v.is_finite() {
            return None;
        }
        let bits = v.to_bits();
        let e = (bits >> 52 & 0x7FF) as i32;
        let m = bits & ((1 << 52) - 1);
        let (m, e) = if e == 0 { (m, -1074) } else { (m | 1 << 52, e - 1075) };
        let (n, d) = if e >= 0 { (Nat::from(m).shl(e as usize), Nat::one()) } else { (Nat::from(m), Nat::one().shl(-e as usize)) };
        Rat::new(v < 0.0, n, d)
    }

    /// `-7/2`, or `3` when it is whole.
    pub fn text(&self) -> String {
        let sign = if self.neg { "-" } else { "" };
        if self.is_whole() { format!("{sign}{}", self.n.text()) } else { format!("{sign}{}/{}", self.n.text(), self.d.text()) }
    }

    /// As a decimal, when it ends within `places` after the point.
    pub fn decimal(&self, places: usize) -> Option<String> {
        let (s, repeats) = self.long_division(places)?;
        repeats.is_none().then_some(s)
    }

    /// Every digit, and where the ones that go round for ever begin. `None`
    /// when neither has happened within `places`.
    pub fn long_division(&self, places: usize) -> Option<(String, Option<usize>)> {
        let (whole, mut rem) = self.n.divrem(&self.d);
        let mut s = format!("{}{}", if self.neg { "-" } else { "" }, whole.text());
        if rem.is_zero() {
            return Some((s, None));
        }
        s.push('.');
        // How many digits come before the ones that repeat: the most 2s or 5s below the line.
        let count = |p: u32| {
            let (mut d, mut k) = (self.d.clone(), 0);
            loop {
                let mut q = d.clone();
                if q.div_small(p) != 0 {
                    return k;
                }
                d = q;
                k += 1;
            }
        };
        let lead = count(2).max(count(5));
        let mut start = None;
        for i in 0..=places {
            if rem.is_zero() {
                return Some((s, None));
            }
            if i == lead {
                start = Some((s.len(), rem.clone()));
            } else if let Some((at, r)) = &start {
                if *r == rem {
                    return Some((s, Some(*at)));
                }
            }
            rem.mul_add_small(10, 0);
            let (q, r) = rem.divrem(&self.d);
            s.push((b'0' + q.to_u64().unwrap_or(0) as u8) as char);
            rem = r;
        }
        None
    }
}

/// The first `places` digits of pi after the point, by Machin's formula.
pub fn pi_digits(places: usize) -> String {
    let words = places / 9 + 3;
    let base = Nat::from(10).pow(9 * words as u32).unwrap_or(Nat::one());
    // arctan(1/x), times `base`.
    let arctan = |x: u32| {
        let mut term = base.clone();
        term.div_small(x);
        let mut sum = term.clone();
        let mut k = 1u32;
        while !term.is_zero() {
            term.div_small(x * x);
            k += 2;
            let mut t = term.clone();
            t.div_small(k);
            sum = if k % 4 == 3 { sum.sub(&t) } else { sum.add(&t) };
        }
        sum
    };
    let (mut a, mut b) = (arctan(5), arctan(239));
    a.mul_add_small(16, 0);
    b.mul_add_small(4, 0);
    let mut s = a.sub(&b).text();
    s.truncate(places + 1);
    s.insert(1, '.');
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plain generator, so that a failure can be repeated.
    struct Dice(u64);
    impl Dice {
        fn roll(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn nat(&mut self, words: usize) -> Nat {
            // Words of all ones and all zeros are where long division goes wrong.
            Nat((0..words).map(|_| match self.roll() % 4 { 0 => 0, 1 => u32::MAX, _ => self.roll() as u32 }).collect()).trim()
        }
    }

    #[test]
    fn division_undoes_multiplication() {
        let mut dice = Dice(7);
        for i in 0..4000 {
            let (a, b) = (dice.nat(1 + i % 9), dice.nat(1 + i % 5));
            if b.is_zero() {
                continue;
            }
            let (q, r) = a.divrem(&b);
            assert_eq!(r.compare(&b), Ordering::Less);
            assert_eq!(q.mul(&b).add(&r), a);
            assert_eq!(Nat::parse(&a.text()), Some(a.clone()));
            let s = a.sqrt();
            assert!(s.mul(&s).compare(&a) != Ordering::Greater);
            let t = s.add(&Nat::one());
            assert_eq!(t.mul(&t).compare(&a), Ordering::Greater);
            assert_eq!(a.shl(i % 70).shr(i % 70), a);
        }
    }

    #[test]
    fn agrees_with_128_bits() {
        let mut dice = Dice(99);
        let wide = |n: &Nat| n.text().parse::<u128>().unwrap();
        for _ in 0..3000 {
            let (a, b) = (dice.roll() as u128 * dice.roll() as u128, dice.roll() as u128 * (dice.roll() >> 40) as u128 + 1);
            let (x, y) = (Nat::parse(&format!("{a}")).unwrap(), Nat::parse(&format!("{b}")).unwrap());
            assert_eq!((wide(&x.divrem(&y).0), wide(&x.divrem(&y).1)), (a / b, a % b));
        }
    }

    #[test]
    fn fractions_are_exact() {
        let r = |n, d| Rat::ratio(n, d);
        assert_eq!(r(1, 3).add(&r(1, 6)), Some(r(1, 2)));
        assert_eq!(r(-1, 3).mul(&r(3, 1)), Some(r(-1, 1)));
        assert_eq!(r(1, 2).sub(&r(1, 2)), Some(Rat::zero()));
        assert_eq!(r(2, 3).pow(-2), Some(r(9, 4)));
        assert_eq!(r(-2, 1).pow(3), Some(r(-8, 1)));
        assert_eq!(Rat::zero().pow(-1), None);
        assert_eq!(r(-7, 2).floor(), r(-4, 1));
        assert_eq!(r(-7, 2).trunc(), r(-3, 1));
        assert_eq!(r(9, 16).sqrt(), Some(r(3, 4)));
        assert_eq!(r(2, 1).sqrt(), None);
        assert_eq!(Rat::parse("0.1").unwrap().add(&Rat::parse(".2").unwrap()), Rat::parse("0.3"));
        assert_eq!(r(-1, 2).compare(&r(-1, 3)), Ordering::Less);
        assert_eq!(Rat::from(i64::MIN).to_i64(), Some(i64::MIN));
    }

    #[test]
    fn to_f64_rounds_as_the_compiler_does() {
        for s in ["0.1", "1e300", "5e-324", "1.7976931348623157e308", "123456789.123456789", "2.2250738585072014e-308", "3.3e-310", "9007199254740993", "-0.3"] {
            assert_eq!(Rat::parse(s).unwrap().to_f64(), s.parse::<f64>().unwrap(), "{s}");
        }
        assert_eq!(Rat::parse("1e400").unwrap().to_f64(), f64::INFINITY);
        for v in [0.1, 1.0 / 3.0, 1e300, -2.5, 1e-200] {
            assert_eq!(Rat::from_f64(v).unwrap().to_f64(), v);
        }
    }

    #[test]
    fn long_division_finds_the_loop() {
        assert_eq!(Rat::ratio(1, 7).long_division(50), Some(("0.142857".into(), Some(2))));
        assert_eq!(Rat::ratio(1, 6).long_division(50), Some(("0.16".into(), Some(3))));
        assert_eq!(Rat::ratio(-5, 4).long_division(50), Some(("-1.25".into(), None)));
        assert_eq!(Rat::ratio(1, 97).long_division(200).unwrap().0.len(), 2 + 96);
        assert_eq!(Rat::ratio(1, 97).long_division(20), None);
    }

    #[test]
    fn pi_is_pi() {
        assert_eq!(pi_digits(50), "3.14159265358979323846264338327950288419716939937510");
        let p = pi_digits(1000);
        assert_eq!(p.len(), 1002);
        assert!(p.ends_with("2164201989"), "{}", &p[980..]);
        assert_eq!(&p[763..769], "999999", "the Feynman point begins at digit 762");
    }

    #[test]
    fn too_long_is_refused() {
        assert!(Nat::from(10).pow(4900).is_some());
        assert!(Nat::from(10).pow(20_000).is_none());
        assert!(Rat::from(2).pow(i64::MAX).is_none());
        assert_eq!(Rat::from(-1).pow(i64::MAX), Some(Rat::from(-1)));
        assert!(Rat::parse("1e999999999").is_none());
    }
}
