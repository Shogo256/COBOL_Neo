// SPDX-License-Identifier: AGPL-3.0-only
//! Exact integers and fixed-point decimals for the checks and the reference
//! interpreter. Nothing here is floating point.

use std::cmp::Ordering;
use std::fmt;

/// An integer of any size: a sign and a little-endian magnitude in base 2^32.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BigInt {
    neg: bool,
    mag: Vec<u32>,
}

fn trim(v: &mut Vec<u32>) {
    while let Some(&0) = v.last() {
        v.pop();
    }
}

fn cmp_mag(a: &[u32], b: &[u32]) -> Ordering {
    if a.len() != b.len() {
        return a.len().cmp(&b.len());
    }
    for i in (0..a.len()).rev() {
        if a[i] != b[i] {
            return a[i].cmp(&b[i]);
        }
    }
    Ordering::Equal
}

fn add_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    let (a, b) = if a.len() >= b.len() { (a, b) } else { (b, a) };
    let mut out = Vec::with_capacity(a.len() + 1);
    let mut carry = 0u64;
    for i in 0..a.len() {
        let s = a[i] as u64 + if i < b.len() { b[i] as u64 } else { 0 } + carry;
        out.push(s as u32);
        carry = s >> 32;
    }
    if carry != 0 {
        out.push(carry as u32);
    }
    out
}

/// a - b, where a >= b.
fn sub_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len());
    let mut borrow = 0i64;
    for i in 0..a.len() {
        let mut d = a[i] as i64 - borrow - if i < b.len() { b[i] as i64 } else { 0 };
        if d < 0 {
            d += 1 << 32;
            borrow = 1;
        } else {
            borrow = 0;
        }
        out.push(d as u32);
    }
    trim(&mut out);
    out
}

fn mul_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    let mut out = vec![0u32; a.len() + b.len()];
    for i in 0..a.len() {
        let mut carry = 0u64;
        for j in 0..b.len() {
            let t = a[i] as u64 * b[j] as u64 + out[i + j] as u64 + carry;
            out[i + j] = t as u32;
            carry = t >> 32;
        }
        let mut k = i + b.len();
        while carry != 0 {
            let t = out[k] as u64 + carry;
            out[k] = t as u32;
            carry = t >> 32;
            k += 1;
        }
    }
    trim(&mut out);
    out
}

fn divrem_small(a: &[u32], d: u32) -> (Vec<u32>, u32) {
    let mut out = vec![0u32; a.len()];
    let mut rem = 0u64;
    for i in (0..a.len()).rev() {
        let cur = (rem << 32) | a[i] as u64;
        out[i] = (cur / d as u64) as u32;
        rem = cur % d as u64;
    }
    trim(&mut out);
    (out, rem as u32)
}

/// Schoolbook binary long division; the numbers here are a few hundred bits.
fn divrem_mag(a: &[u32], b: &[u32]) -> (Vec<u32>, Vec<u32>) {
    if cmp_mag(a, b) == Ordering::Less {
        return (Vec::new(), a.to_vec());
    }
    if b.len() == 1 {
        let (q, r) = divrem_small(a, b[0]);
        return (q, if r == 0 { Vec::new() } else { vec![r] });
    }
    let mut q = vec![0u32; a.len()];
    let mut r: Vec<u32> = Vec::new();
    for i in (0..a.len() * 32).rev() {
        // r = r * 2 + bit i of a
        let mut carry = (a[i / 32] >> (i % 32)) & 1;
        for limb in r.iter_mut() {
            let next = *limb >> 31;
            *limb = (*limb << 1) | carry;
            carry = next;
        }
        if carry != 0 {
            r.push(carry);
        }
        if cmp_mag(&r, b) != Ordering::Less {
            r = sub_mag(&r, b);
            q[i / 32] |= 1 << (i % 32);
        }
    }
    trim(&mut q);
    (q, r)
}

impl BigInt {
    pub fn zero() -> BigInt {
        BigInt::default()
    }

    pub fn from_i64(v: i64) -> BigInt {
        let mut m = v.unsigned_abs();
        let mut mag = Vec::new();
        while m != 0 {
            mag.push(m as u32);
            m >>= 32;
        }
        BigInt { neg: v < 0, mag }
    }

    /// Decimal digits with an optional leading sign.
    pub fn parse(s: &str) -> Option<BigInt> {
        let (neg, digits) = match s.as_bytes().first() {
            Some(b'-') => (true, &s[1..]),
            Some(b'+') => (false, &s[1..]),
            _ => (false, s),
        };
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let mut mag: Vec<u32> = Vec::new();
        for b in digits.bytes() {
            let mut carry = (b - b'0') as u64;
            for limb in mag.iter_mut() {
                let t = *limb as u64 * 10 + carry;
                *limb = t as u32;
                carry = t >> 32;
            }
            if carry != 0 {
                mag.push(carry as u32);
            }
        }
        trim(&mut mag);
        let neg = neg && !mag.is_empty();
        Some(BigInt { neg, mag })
    }

    pub fn pow10(n: u32) -> BigInt {
        let mut mag = vec![1u32];
        for _ in 0..n {
            let mut carry = 0u64;
            for limb in mag.iter_mut() {
                let t = *limb as u64 * 10 + carry;
                *limb = t as u32;
                carry = t >> 32;
            }
            if carry != 0 {
                mag.push(carry as u32);
            }
        }
        BigInt { neg: false, mag }
    }

    pub fn is_zero(&self) -> bool {
        self.mag.is_empty()
    }

    pub fn is_neg(&self) -> bool {
        self.neg
    }

    pub fn neg(&self) -> BigInt {
        BigInt {
            neg: !self.neg && !self.mag.is_empty(),
            mag: self.mag.clone(),
        }
    }

    pub fn abs(&self) -> BigInt {
        BigInt {
            neg: false,
            mag: self.mag.clone(),
        }
    }

    pub fn add(&self, o: &BigInt) -> BigInt {
        if self.neg == o.neg {
            return BigInt {
                neg: self.neg,
                mag: add_mag(&self.mag, &o.mag),
            };
        }
        match cmp_mag(&self.mag, &o.mag) {
            Ordering::Equal => BigInt::zero(),
            Ordering::Greater => BigInt {
                neg: self.neg,
                mag: sub_mag(&self.mag, &o.mag),
            },
            Ordering::Less => BigInt {
                neg: o.neg,
                mag: sub_mag(&o.mag, &self.mag),
            },
        }
    }

    pub fn sub(&self, o: &BigInt) -> BigInt {
        self.add(&o.neg())
    }

    pub fn mul(&self, o: &BigInt) -> BigInt {
        let mag = mul_mag(&self.mag, &o.mag);
        let neg = (self.neg != o.neg) && !mag.is_empty();
        BigInt { neg, mag }
    }

    /// Quotient truncated toward zero, and the remainder with the sign of the
    /// dividend. None when dividing by zero.
    pub fn divrem(&self, o: &BigInt) -> Option<(BigInt, BigInt)> {
        if o.is_zero() {
            return None;
        }
        let (q, r) = divrem_mag(&self.mag, &o.mag);
        let qn = (self.neg != o.neg) && !q.is_empty();
        let rn = self.neg && !r.is_empty();
        Some((BigInt { neg: qn, mag: q }, BigInt { neg: rn, mag: r }))
    }

    pub fn mul_pow10(&self, n: u32) -> BigInt {
        if n == 0 {
            return self.clone();
        }
        self.mul(&BigInt::pow10(n))
    }

    pub fn to_i64(&self) -> Option<i64> {
        if self.mag.len() > 2 {
            return None;
        }
        let mut m: u64 = 0;
        for (i, limb) in self.mag.iter().enumerate() {
            m |= (*limb as u64) << (32 * i);
        }
        if self.neg {
            if m <= i64::MAX as u64 + 1 {
                Some((m as i64).wrapping_neg())
            } else {
                None
            }
        } else if m <= i64::MAX as u64 {
            Some(m as i64)
        } else {
            None
        }
    }

    /// The decimal digits of the magnitude, most significant first, no sign.
    pub fn digits(&self) -> String {
        if self.mag.is_empty() {
            return "0".to_string();
        }
        let mut parts: Vec<u32> = Vec::new();
        let mut cur = self.mag.clone();
        while !cur.is_empty() {
            let (q, r) = divrem_small(&cur, 1_000_000_000);
            parts.push(r);
            cur = q;
        }
        let mut s = String::new();
        for (i, p) in parts.iter().rev().enumerate() {
            if i == 0 {
                s.push_str(&p.to_string());
            } else {
                s.push_str(&format!("{:09}", p));
            }
        }
        s
    }
}

impl Ord for BigInt {
    fn cmp(&self, o: &BigInt) -> Ordering {
        match (self.neg, o.neg) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => cmp_mag(&self.mag, &o.mag),
            (true, true) => cmp_mag(&o.mag, &self.mag),
        }
    }
}

impl PartialOrd for BigInt {
    fn partial_cmp(&self, o: &BigInt) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl fmt::Display for BigInt {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.neg {
            write!(f, "-")?;
        }
        write!(f, "{}", self.digits())
    }
}

/// How a value is brought to fewer fraction digits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Round {
    Truncation,
    NearestAwayFromZero,
    NearestEven,
    NearestTowardZero,
    AwayFromZero,
    TowardGreater,
    TowardLesser,
    Prohibited,
}

impl Round {
    pub fn name(self) -> &'static str {
        match self {
            Round::Truncation => "TRUNCATION",
            Round::NearestAwayFromZero => "NEAREST-AWAY-FROM-ZERO",
            Round::NearestEven => "NEAREST-EVEN",
            Round::NearestTowardZero => "NEAREST-TOWARD-ZERO",
            Round::AwayFromZero => "AWAY-FROM-ZERO",
            Round::TowardGreater => "TOWARD-GREATER",
            Round::TowardLesser => "TOWARD-LESSER",
            Round::Prohibited => "PROHIBITED",
        }
    }

    pub fn from_name(s: &str) -> Option<Round> {
        Some(match s {
            "TRUNCATION" => Round::Truncation,
            "NEAREST-AWAY-FROM-ZERO" => Round::NearestAwayFromZero,
            "NEAREST-EVEN" => Round::NearestEven,
            "NEAREST-TOWARD-ZERO" => Round::NearestTowardZero,
            "AWAY-FROM-ZERO" => Round::AwayFromZero,
            "TOWARD-GREATER" => Round::TowardGreater,
            "TOWARD-LESSER" => Round::TowardLesser,
            "PROHIBITED" => Round::Prohibited,
            _ => return None,
        })
    }
}

/// A decimal number: `v / 10^scale`. The scale is kept as written or as the
/// operation produced it; it is never normalised, because the precision of a
/// division depends on it.
#[derive(Clone, Debug)]
pub struct Dec {
    pub v: BigInt,
    pub scale: u32,
}

/// Decimals compare by value: 2.50 equals 2.5.
impl Ord for Dec {
    fn cmp(&self, o: &Dec) -> Ordering {
        let (a, b, _) = self.aligned(o);
        a.cmp(&b)
    }
}

impl PartialOrd for Dec {
    fn partial_cmp(&self, o: &Dec) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl PartialEq for Dec {
    fn eq(&self, o: &Dec) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}

impl Eq for Dec {}

/// Extra digits a division carries, as GnuCOBOL's runtime does (COB_MAX_DIGITS).
pub const DIV_DIGITS: u32 = 38;

impl Dec {
    pub fn zero() -> Dec {
        Dec {
            v: BigInt::zero(),
            scale: 0,
        }
    }

    pub fn from_i64(v: i64) -> Dec {
        Dec {
            v: BigInt::from_i64(v),
            scale: 0,
        }
    }

    /// A COBOL numeric literal: optional sign, digits, optional fraction.
    pub fn parse(s: &str) -> Option<Dec> {
        let (sign, body) = match s.as_bytes().first() {
            Some(b'-') => ("-", &s[1..]),
            Some(b'+') => ("", &s[1..]),
            _ => ("", s),
        };
        let (int, frac) = match body.find('.') {
            Some(p) => (&body[..p], &body[p + 1..]),
            None => (body, ""),
        };
        if int.is_empty() && frac.is_empty() {
            return None;
        }
        let digits = format!("{}{}{}", sign, if int.is_empty() { "0" } else { int }, frac);
        Some(Dec {
            v: BigInt::parse(&digits)?,
            scale: frac.len() as u32,
        })
    }

    pub fn is_zero(&self) -> bool {
        self.v.is_zero()
    }

    pub fn is_neg(&self) -> bool {
        self.v.is_neg()
    }

    pub fn neg(&self) -> Dec {
        Dec {
            v: self.v.neg(),
            scale: self.scale,
        }
    }

    pub fn abs(&self) -> Dec {
        Dec {
            v: self.v.abs(),
            scale: self.scale,
        }
    }

    fn aligned(&self, o: &Dec) -> (BigInt, BigInt, u32) {
        let s = self.scale.max(o.scale);
        (
            self.v.mul_pow10(s - self.scale),
            o.v.mul_pow10(s - o.scale),
            s,
        )
    }

    pub fn add(&self, o: &Dec) -> Dec {
        let (a, b, s) = self.aligned(o);
        Dec {
            v: a.add(&b),
            scale: s,
        }
    }

    pub fn sub(&self, o: &Dec) -> Dec {
        let (a, b, s) = self.aligned(o);
        Dec {
            v: a.sub(&b),
            scale: s,
        }
    }

    pub fn mul(&self, o: &Dec) -> Dec {
        Dec {
            v: self.v.mul(&o.v),
            scale: self.scale + o.scale,
        }
    }

    /// Division with a finite result: the dividend is given DIV_DIGITS more
    /// digits (and enough to keep the scale from going negative), then the
    /// quotient is truncated. None when the divisor is zero.
    pub fn div(&self, o: &Dec) -> Option<Dec> {
        if o.v.is_zero() {
            return None;
        }
        if self.v.is_zero() {
            return Some(Dec::zero());
        }
        let sc = self.scale as i64 - o.scale as i64;
        let shift = DIV_DIGITS as i64 + if sc < 0 { -sc } else { 0 };
        let (q, _) = self.v.mul_pow10(shift as u32).divrem(&o.v)?;
        Some(Dec {
            v: q,
            scale: (sc + shift) as u32,
        })
    }

    /// The value as an integer count of `10^-scale`, rounded as `mode` says.
    /// The second value is true when digits were dropped that were not zero.
    pub fn to_scale(&self, scale: u32, mode: Round) -> (BigInt, bool) {
        if scale >= self.scale {
            return (self.v.mul_pow10(scale - self.scale), false);
        }
        let unit = BigInt::pow10(self.scale - scale);
        let (q, r) = self.v.divrem(&unit).expect("unit is not zero");
        if r.is_zero() {
            return (q, false);
        }
        let neg = self.v.is_neg();
        let twice = r.abs().add(&r.abs());
        let half = twice.cmp(&unit);
        let away = match mode {
            Round::Truncation | Round::Prohibited => false,
            Round::NearestAwayFromZero => half != Ordering::Less,
            Round::NearestTowardZero => half == Ordering::Greater,
            Round::NearestEven => match half {
                Ordering::Greater => true,
                Ordering::Less => false,
                Ordering::Equal => {
                    let (_, last) = q.divrem(&BigInt::from_i64(2)).expect("two is not zero");
                    !last.is_zero()
                }
            },
            Round::AwayFromZero => true,
            Round::TowardGreater => !neg,
            Round::TowardLesser => neg,
        };
        let q = if away {
            if neg {
                q.sub(&BigInt::from_i64(1))
            } else {
                q.add(&BigInt::from_i64(1))
            }
        } else {
            q
        };
        (q, true)
    }

    /// Plain text: sign, integer digits, and the fraction if the scale is not 0.
    pub fn text(&self) -> String {
        let d = self.v.digits();
        let s = self.scale as usize;
        let d = if d.len() <= s {
            format!("{}{}", "0".repeat(s + 1 - d.len()), d)
        } else {
            d
        };
        let (i, f) = d.split_at(d.len() - s);
        let sign = if self.v.is_neg() { "-" } else { "" };
        if s == 0 {
            format!("{}{}", sign, i)
        } else {
            format!("{}{}.{}", sign, i, f)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(s: &str) -> BigInt {
        BigInt::parse(s).unwrap()
    }

    #[test]
    fn bigint_round_trips_through_text() {
        for s in [
            "0",
            "7",
            "-7",
            "4294967296",
            "123456789012345678901234567890123456789012345",
            "-99999999999999999999",
        ] {
            assert_eq!(b(s).to_string(), s);
        }
        assert_eq!(b("-0").to_string(), "0");
    }

    #[test]
    fn bigint_arithmetic_agrees_with_i128() {
        let vals: [i128; 9] = [
            0,
            1,
            -1,
            999,
            -1000,
            4294967295,
            4294967296,
            -18446744073709551616,
            99999999999999999999999,
        ];
        for &x in &vals {
            for &y in &vals {
                let (bx, by) = (b(&x.to_string()), b(&y.to_string()));
                assert_eq!(bx.add(&by).to_string(), (x + y).to_string());
                assert_eq!(bx.sub(&by).to_string(), (x - y).to_string());
                if let Some(p) = x.checked_mul(y) {
                    assert_eq!(bx.mul(&by).to_string(), p.to_string());
                }
                if y != 0 {
                    let (q, r) = bx.divrem(&by).unwrap();
                    assert_eq!(q.to_string(), (x / y).to_string());
                    assert_eq!(r.to_string(), (x % y).to_string());
                }
                assert_eq!(bx.cmp(&by), x.cmp(&y));
            }
        }
    }

    #[test]
    fn bigint_divides_beyond_128_bits() {
        let a = BigInt::pow10(60).add(&b("12345"));
        let d = b("340282366920938463463374607431768211457");
        let (q, r) = a.divrem(&d).unwrap();
        assert_eq!(q.mul(&d).add(&r), a);
        assert!(r.cmp(&d) == Ordering::Less);
        assert!(a.divrem(&BigInt::zero()).is_none());
    }

    #[test]
    fn decimal_literals_keep_their_scale() {
        let d = Dec::parse("-2.50").unwrap();
        assert_eq!(d.scale, 2);
        assert_eq!(d.text(), "-2.50");
        assert_eq!(Dec::parse(".5").unwrap().text(), "0.5");
        assert!(Dec::parse("").is_none());
        assert!(Dec::parse("1x").is_none());
    }

    #[test]
    fn decimal_division_is_finite_and_truncated() {
        let third = Dec::parse("1")
            .unwrap()
            .div(&Dec::parse("3").unwrap())
            .unwrap();
        assert_eq!(third.scale, DIV_DIGITS);
        let back = third.mul(&Dec::parse("3").unwrap());
        assert_eq!(back.cmp(&Dec::parse("1").unwrap()), Ordering::Less);
        assert!(Dec::parse("1").unwrap().div(&Dec::zero()).is_none());
    }

    #[test]
    fn rounding_modes_at_the_half() {
        let cases: [(&str, Round, &str); 16] = [
            ("2.5", Round::Truncation, "2"),
            ("-2.5", Round::Truncation, "-2"),
            ("2.5", Round::NearestAwayFromZero, "3"),
            ("-2.5", Round::NearestAwayFromZero, "-3"),
            ("2.5", Round::NearestEven, "2"),
            ("3.5", Round::NearestEven, "4"),
            ("-2.5", Round::NearestEven, "-2"),
            ("2.5", Round::NearestTowardZero, "2"),
            ("2.6", Round::NearestTowardZero, "3"),
            ("2.1", Round::AwayFromZero, "3"),
            ("-2.1", Round::AwayFromZero, "-3"),
            ("2.1", Round::TowardGreater, "3"),
            ("-2.9", Round::TowardGreater, "-2"),
            ("2.9", Round::TowardLesser, "2"),
            ("-2.1", Round::TowardLesser, "-3"),
            ("2.4", Round::NearestAwayFromZero, "2"),
        ];
        for (v, mode, want) in cases {
            let (got, inexact) = Dec::parse(v).unwrap().to_scale(0, mode);
            assert_eq!(got.to_string(), want, "{} {:?}", v, mode);
            assert!(inexact);
        }
        let (got, inexact) = Dec::parse("2.50").unwrap().to_scale(1, Round::Truncation);
        assert_eq!((got.to_string().as_str(), inexact), ("25", false));
    }
}
