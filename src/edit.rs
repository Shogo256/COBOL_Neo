// SPDX-License-Identifier: AGPL-3.0-only
//! Numeric-edited items: a PICTURE that says how a number is written out
//! for people to read, and the writing of it. The rules are those of the
//! Enterprise COBOL for z/OS 6.4 Language Reference ("PICTURE clause
//! editing" and the five kinds of editing under it), and the examples in
//! the tests below are its examples.

/// One character position of an edited PICTURE.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sym {
    /// 9: a digit.
    Nine,
    /// Z or *: a digit, or the fill character while the number has not
    /// begun.
    Supp,
    /// One of a string of + - or $: the first holds no digit, the others
    /// do; the character itself is put before the first digit written.
    Float,
    /// , B 0 /: that character (a space for B).
    Comma,
    Blank,
    Zero,
    Slash,
    /// The decimal point.
    Point,
    /// + or - by itself, first or last.
    Plus,
    Minus,
    /// CR and DB, the last two positions.
    Cr1,
    Cr2,
    Db1,
    Db2,
    /// The currency symbol by itself.
    Dollar,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub syms: Vec<Sym>,
    /// What a leading zero becomes: a space (Z, or a floating string) or
    /// an asterisk.
    pub fill: u8,
    /// The character of a floating string: + - or $.
    pub float: Option<u8>,
    /// Digit positions, and how many of them follow the decimal point.
    pub digits: u32,
    pub scale: u32,
    /// The PICTURE shows a sign: + - CR or DB.
    pub signed: bool,
    /// Every digit position is a Z, an asterisk or of the floating string:
    /// a value of zero is then written as no number at all.
    pub all: bool,
}

/// True when a PICTURE character-string has a symbol of editing in it.
/// (S, V, X and 9 alone make a numeric or an alphanumeric item.)
pub fn is_edited(pic: &str) -> bool {
    // Not what stands in parentheses: that is a count.
    let mut counting = false;
    pic.bytes().any(|c| {
        match c {
            b'(' => counting = true,
            b')' => counting = false,
            _ => {}
        }
        !counting && b"Z*,.+-$/0BCRD".contains(&c)
    })
}

/// Read an edited PICTURE. The string is in upper case, as the reader
/// has it. An error says what is wrong, or what is not read.
pub fn parse(pic: &str) -> Result<Edit, String> {
    // Written out, one character for each position.
    let b = pic.as_bytes();
    let mut flat: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        i += 1;
        let mut rep = 1usize;
        if i < b.len() && b[i] == b'(' {
            let end = pic[i..]
                .find(')')
                .map(|p| i + p)
                .ok_or("'(' is not closed")?;
            rep = pic[i + 1..end]
                .parse()
                .ok()
                .filter(|r| *r > 0)
                .ok_or("a bad repeat count")?;
            i = end + 1;
        }
        if flat.len() + rep > 249 {
            return Err("more than 249 character positions".into());
        }
        flat.extend(std::iter::repeat_n(c, rep));
    }
    for &c in &flat {
        match c {
            b'9' | b'Z' | b'*' | b',' | b'.' | b'+' | b'-' | b'$' | b'/' | b'0' | b'B' | b'C'
            | b'R' | b'D' => {}
            b'V' | b'P' => {
                return Err(format!(
                    "{} with symbols of editing is not read (write the decimal point as a period)",
                    c as char
                ))
            }
            b'S' | b'X' | b'A' => {
                return Err(format!(
                    "{} cannot stand with symbols of numeric editing",
                    c as char
                ))
            }
            _ => return Err(format!("'{}' is not a PICTURE symbol", c as char)),
        }
    }
    let count = |c: u8| flat.iter().filter(|&&x| x == c).count();
    // CR and DB: the last two positions, and the only letters C, R and D.
    let n = flat.len();
    let tail = if n >= 2 { &flat[n - 2..] } else { &flat[..] };
    let credit = tail == b"CR";
    let debit = tail == b"DB";
    let letters = (count(b'C'), count(b'R'), count(b'D'));
    let rightly = match (credit, debit) {
        (true, _) => letters == (1, 1, 0),
        (_, true) => letters == (0, 0, 1),
        _ => letters == (0, 0, 0),
    };
    if !rightly {
        return Err("CR or DB stands in the last two positions, and nowhere else".into());
    }
    let body = if credit || debit {
        &flat[..n - 2]
    } else {
        &flat[..]
    };
    let (plus, minus, dollar) = (count(b'+'), count(b'-'), count(b'$'));
    if plus > 0 && minus > 0 {
        return Err("only one of + - CR and DB can be written".into());
    }
    if (credit || debit) && plus + minus > 0 {
        return Err("only one of + - CR and DB can be written".into());
    }
    let sign = if plus > 0 {
        Some(b'+')
    } else if minus > 0 {
        Some(b'-')
    } else {
        None
    };
    let signs = plus + minus;
    let float = if signs >= 2 {
        if dollar > 0 {
            return Err(
                "a floating sign with a currency symbol is not read (one + or -, first or last, can stand with a floating $)"
                    .into(),
            );
        }
        sign
    } else if dollar >= 2 {
        Some(b'$')
    } else {
        None
    };
    let (z, star) = (count(b'Z'), count(b'*'));
    if z > 0 && star > 0 {
        return Err("Z and * cannot both be written".into());
    }
    if float.is_some() && z + star > 0 {
        return Err("Z or * cannot stand with a floating + - or $".into());
    }
    // A sign by itself is the first or the last character; a currency
    // symbol by itself is the first, or follows a first + or -.
    if signs == 1 {
        let c = sign.expect("one sign");
        if body.first() != Some(&c) && body.last() != Some(&c) {
            return Err(format!(
                "{} by itself must be the first or the last character",
                c as char
            ));
        }
    }
    if dollar == 1 {
        let at = body.iter().position(|&c| c == b'$').expect("one $");
        let after_sign = at == 1 && signs == 1 && matches!(body[0], b'+' | b'-');
        if at != 0 && !after_sign {
            return Err("$ by itself must be the first character, or follow a first + or -".into());
        }
    }
    if count(b'.') > 1 {
        return Err("more than one decimal point".into());
    }
    let mut syms: Vec<Sym> = Vec::with_capacity(n);
    for &c in body {
        syms.push(match c {
            b'9' => Sym::Nine,
            b'Z' | b'*' => Sym::Supp,
            b',' => Sym::Comma,
            b'B' => Sym::Blank,
            b'0' => Sym::Zero,
            b'/' => Sym::Slash,
            b'.' => Sym::Point,
            b'+' if float == Some(b'+') => Sym::Float,
            b'-' if float == Some(b'-') => Sym::Float,
            b'$' if float == Some(b'$') => Sym::Float,
            b'+' => Sym::Plus,
            b'-' => Sym::Minus,
            b'$' => Sym::Dollar,
            _ => unreachable!("checked above"),
        });
    }
    if credit {
        syms.extend([Sym::Cr1, Sym::Cr2]);
    } else if debit {
        syms.extend([Sym::Db1, Sym::Db2]);
    }
    // The floating string, or the Z or *, comes before every 9: these are
    // leading positions. To the right of the point they can stand only if
    // no position is a 9.
    let nines = syms.iter().filter(|s| **s == Sym::Nine).count();
    let leading = |s: &Sym| matches!(s, Sym::Supp | Sym::Float);
    let mut seen_nine = false;
    let mut seen_point = false;
    for s in &syms {
        match s {
            Sym::Nine => seen_nine = true,
            Sym::Point => seen_point = true,
            s if leading(s) => {
                if seen_nine {
                    return Err("Z, * or a floating + - $ cannot follow a 9".into());
                }
                if seen_point && nines > 0 {
                    return Err(
                        "Z, * or a floating + - $ can follow the decimal point only where no position is a 9"
                            .into(),
                    );
                }
            }
            _ => {}
        }
    }
    // A floating string is one run: nothing but , B 0 / and the point
    // inside it. (A sign or a currency symbol by itself comes before it.)
    if float.is_some() {
        let first = syms
            .iter()
            .position(|s| *s == Sym::Float)
            .expect("a string");
        let last = syms
            .iter()
            .rposition(|s| *s == Sym::Float)
            .expect("a string");
        let inside = syms[first..=last].iter().all(|s| {
            matches!(
                s,
                Sym::Float | Sym::Comma | Sym::Blank | Sym::Zero | Sym::Slash | Sym::Point
            )
        });
        if !inside {
            return Err("the floating + - or $ must be one string".into());
        }
    }
    let floats = syms.iter().filter(|s| **s == Sym::Float).count();
    let supps = syms.iter().filter(|s| **s == Sym::Supp).count();
    let digits = nines + supps + floats.saturating_sub(1);
    if digits == 0 {
        return Err("no digit position".into());
    }
    if digits > 18 {
        return Err("more than 18 digits".into());
    }
    // Digit positions to the right of the point. Of a floating string the
    // first position holds no digit, and it is to the left of the point:
    // "at least one of the insertion characters must be to the left".
    let point = syms.iter().position(|s| *s == Sym::Point);
    let scale = match point {
        Some(p) => {
            if float.is_some() && !syms[..p].contains(&Sym::Float) {
                return Err(
                    "a floating + - or $ must have one of its characters before the decimal point"
                        .into(),
                );
            }
            syms[p..]
                .iter()
                .filter(|s| matches!(s, Sym::Nine | Sym::Supp | Sym::Float))
                .count()
        }
        None => 0,
    };
    Ok(Edit {
        syms,
        fill: if star > 0 { b'*' } else { b' ' },
        float,
        digits: digits as u32,
        scale: scale as u32,
        signed: signs > 0 || credit || debit,
        all: nines == 0,
    })
}

impl Edit {
    /// Character positions of the item.
    pub fn size(&self) -> usize {
        self.syms.len()
    }

    /// True for a PICTURE that begins with + or - and has the currency
    /// symbol after it, next or further on: GnuCOBOL 3.2 writes that sign
    /// as it stands in the PICTURE, whatever the sign of the number.
    pub fn sign_before_currency(&self) -> bool {
        matches!(self.syms.first(), Some(Sym::Plus | Sym::Minus))
            && (self.syms.contains(&Sym::Dollar) || self.float == Some(b'$'))
    }

    /// True for a PICTURE with a 0 or a / inside its string of Z, * or
    /// floating characters, or just after it, and a digit position further
    /// on. Such a 0 or / is part of the string, and is not written while
    /// the number has not begun; GnuCOBOL 3.2 writes it always.
    pub fn zero_or_slash_in_string(&self) -> bool {
        let mut in_string = false;
        for (k, s) in self.syms.iter().enumerate() {
            match s {
                Sym::Supp | Sym::Float => in_string = true,
                Sym::Nine | Sym::Point => return false,
                Sym::Zero | Sym::Slash if in_string => {
                    return self.syms[k + 1..]
                        .iter()
                        .any(|s| matches!(s, Sym::Nine | Sym::Supp | Sym::Float));
                }
                _ => {}
            }
        }
        false
    }

    /// True for a PICTURE whose digit positions are all Z, * or floating
    /// characters and that has a comma or a B after its decimal point with
    /// a digit position after it. Past the point everything is written as
    /// it stands; GnuCOBOL 3.2 writes a 0 for that comma or B while the
    /// digits before it are zeros.
    pub fn insertion_after_point(&self) -> bool {
        if !self.all {
            return false;
        }
        let Some(p) = self.syms.iter().position(|s| *s == Sym::Point) else {
            return false;
        };
        (p..self.syms.len()).any(|k| {
            matches!(self.syms[k], Sym::Comma | Sym::Blank)
                && self.syms[k + 1..]
                    .iter()
                    .any(|s| matches!(s, Sym::Supp | Sym::Float))
        })
    }

    /// For a PICTURE of a floating currency symbol with no 9 and a sign
    /// after it: what GnuCOBOL 3.2 makes of it. It takes the last $ before
    /// the sign for a currency symbol of another kind, one that stands
    /// last. `Some(false)`: it writes the item wrongly (a + or - last).
    /// `Some(true)`: it refuses the PICTURE (the string goes on past the
    /// decimal point, with + - CR or DB last).
    pub fn currency_before_sign(&self) -> Option<bool> {
        if self.float != Some(b'$') || self.syms.contains(&Sym::Nine) {
            return None;
        }
        let last = self.syms.last()?;
        let past_point = self
            .syms
            .iter()
            .position(|s| *s == Sym::Point)
            .is_some_and(|p| self.syms[p..].contains(&Sym::Float));
        match last {
            Sym::Plus | Sym::Minus | Sym::Cr2 | Sym::Db2 if past_point => Some(true),
            Sym::Plus | Sym::Minus => Some(false),
            _ => None,
        }
    }

    /// True for a PICTURE with a comma before its first digit position:
    /// GnuCOBOL 3.2 writes a space there, where the comma is "the
    /// position within the item where the equivalent character is to be
    /// inserted".
    pub fn comma_before_digits(&self) -> bool {
        let first = self
            .syms
            .iter()
            .position(|s| matches!(s, Sym::Nine | Sym::Supp | Sym::Float));
        match first {
            Some(d) => self.syms[..d].contains(&Sym::Comma),
            None => false,
        }
    }

    /// The number written out. `digits` are its digits as characters, as
    /// many as the PICTURE has digit positions, high-order first, with the
    /// decimal point where the PICTURE has it; `negative` says the number
    /// is below zero.
    pub fn write(&self, digits: &[u8], negative: bool) -> Vec<u8> {
        assert_eq!(
            digits.len(),
            self.digits as usize,
            "one digit to a position"
        );
        let zero = digits.iter().all(|d| *d == b'0');
        // "data item positive or zero"
        let negative = negative && !zero;
        if self.all && zero {
            // No number at all: spaces, or asterisks around the point.
            return self
                .syms
                .iter()
                .map(|s| match (self.fill, s) {
                    (b'*', Sym::Point) => b'.',
                    (fill, _) => fill,
                })
                .collect();
        }
        let mut out: Vec<u8> = Vec::with_capacity(self.syms.len());
        let mut next = digits.iter().copied();
        // The number has begun: a digit other than zero, a 9, or the
        // decimal point has been written.
        let mut begun = false;
        // Inside the string of Z, * or floating characters, or just after.
        let mut in_string = false;
        // Where the floating character goes: the last position passed
        // over before the number began.
        let mut float_at: Option<usize> = None;
        let mut first_float = true;
        for s in &self.syms {
            let c = match s {
                Sym::Nine => {
                    begun = true;
                    next.next().expect("a digit")
                }
                Sym::Supp => {
                    in_string = true;
                    let d = next.next().expect("a digit");
                    if !begun && d == b'0' {
                        self.fill
                    } else {
                        begun = true;
                        d
                    }
                }
                Sym::Float => {
                    in_string = true;
                    if first_float {
                        first_float = false;
                        float_at = Some(out.len());
                        b' '
                    } else {
                        let d = next.next().expect("a digit");
                        if !begun && d == b'0' {
                            float_at = Some(out.len());
                            b' '
                        } else {
                            begun = true;
                            d
                        }
                    }
                }
                Sym::Comma | Sym::Blank | Sym::Zero | Sym::Slash => {
                    if in_string && !begun {
                        if self.float.is_some() {
                            float_at = Some(out.len());
                        }
                        self.fill
                    } else {
                        match s {
                            Sym::Comma => b',',
                            Sym::Blank => b' ',
                            Sym::Zero => b'0',
                            _ => b'/',
                        }
                    }
                }
                Sym::Point => {
                    begun = true;
                    b'.'
                }
                Sym::Plus => {
                    if negative {
                        b'-'
                    } else {
                        b'+'
                    }
                }
                Sym::Minus => {
                    if negative {
                        b'-'
                    } else {
                        b' '
                    }
                }
                Sym::Cr1 | Sym::Cr2 | Sym::Db1 | Sym::Db2 if !negative => b' ',
                Sym::Cr1 => b'C',
                Sym::Cr2 => b'R',
                Sym::Db1 => b'D',
                Sym::Db2 => b'B',
                Sym::Dollar => b'$',
            };
            out.push(c);
        }
        if let (Some(f), Some(at)) = (self.float, float_at) {
            out[at] = match (f, negative) {
                (b'+', false) => b'+',
                (b'+', true) | (b'-', true) => b'-',
                (b'-', false) => b' ',
                (c, _) => c,
            };
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A number as written in the Language Reference's tables (+123.456,
    /// 0000.00, .123), put into the digit positions of the PICTURE as a
    /// MOVE does: aligned on the point, cut on both sides.
    fn written(pic: &str, value: &str) -> String {
        let e = parse(pic).unwrap_or_else(|m| panic!("{}: {}", pic, m));
        let negative = value.starts_with('-');
        let v = value.trim_start_matches(['+', '-']);
        let (int, frac) = v.split_once('.').unwrap_or((v, ""));
        let (ni, nf) = ((e.digits - e.scale) as usize, e.scale as usize);
        let mut int = format!("{:0>w$}", int, w = ni);
        int = int[int.len() - ni..].to_string();
        let mut frac = format!("{:0<w$}", frac, w = nf);
        frac.truncate(nf);
        let digits = format!("{}{}", int, frac);
        String::from_utf8(e.write(digits.as_bytes(), negative)).unwrap()
    }

    #[test]
    fn the_examples_of_the_language_reference() {
        // Simple insertion editing.
        assert_eq!(written("99,B999,B000", "1234"), "01, 234, 000");
        assert_eq!(written("99,999", "12345"), "12,345");
        // Special insertion editing.
        assert_eq!(written("999.99", "1.234"), "001.23");
        assert_eq!(written("999.99", "12.34"), "012.34");
        assert_eq!(written("999.99", "123.45"), "123.45");
        assert_eq!(written("999.99", "1234.5"), "234.50");
        // Fixed insertion editing.
        assert_eq!(written("999.99+", "+6555.556"), "555.55+");
        assert_eq!(written("+9999.99", "-6555.555"), "-6555.55");
        assert_eq!(written("9999.99", "+1234.56"), "1234.56");
        assert_eq!(written("$999.99", "-123.45"), "$123.45");
        assert_eq!(written("-$999.99", "-123.456"), "-$123.45");
        assert_eq!(written("-$999.99", "+123.456"), " $123.45");
        assert_eq!(written("$9999.99CR", "+123.45"), "$0123.45  ");
        assert_eq!(written("$9999.99CR", "-123.45"), "$0123.45CR");
        // Floating insertion editing.
        assert_eq!(written("$$$$.99", ".123"), "   $.12");
        assert_eq!(written("$$$9.99", ".12"), "  $0.12");
        assert_eq!(written("$,$$$,999.99", "-1234.56"), "   $1,234.56");
        assert_eq!(written("+,+++,999.99", "-123456.789"), " -123,456.78");
        assert_eq!(written("$$,$$$,$$$.99CR", "-1234567"), "$1,234,567.00CR");
        assert_eq!(written("++,+++,+++.+++", "0000.00"), "              ");
        // Zero suppression and replacement editing.
        assert_eq!(written("****.**", "0000.00"), "****.**");
        assert_eq!(written("ZZZZ.ZZ", "0000.00"), "       ");
        assert_eq!(written("ZZZZ.99", "0000.00"), "    .00");
        assert_eq!(written("****.99", "0000.00"), "****.00");
        assert_eq!(written("ZZ99.99", "0000.00"), "  00.00");
        assert_eq!(written("Z,ZZZ.ZZ+", "+123.456"), "  123.45+");
        assert_eq!(written("*,***.**+", "-123.45"), "**123.45-");
        assert_eq!(written("**,***,***.**+", "+12345678.9"), "12,345,678.90+");
        assert_eq!(written("$Z,ZZZ,ZZZ.ZZCR", "+12345.67"), "$   12,345.67  ");
        assert_eq!(
            written("$B*,***,***.**BBDB", "-12345.67"),
            "$ ***12,345.67  DB"
        );
    }

    #[test]
    fn what_the_picture_holds() {
        let e = parse("-ZZZ,ZZZ,ZZZ.ZZ").unwrap();
        assert_eq!(
            (e.size(), e.digits, e.scale, e.signed, e.all),
            (15, 11, 2, true, true)
        );
        let e = parse("$$,$$9.99").unwrap();
        assert_eq!(
            (e.size(), e.digits, e.scale, e.signed, e.all),
            (9, 6, 2, false, false)
        );
        let e = parse("Z(3)9").unwrap();
        assert_eq!((e.size(), e.digits, e.scale), (4, 4, 0));
        let e = parse("99/99/9999").unwrap();
        assert_eq!((e.size(), e.digits, e.scale), (10, 8, 0));
        assert!(
            is_edited("ZZ9") && is_edited("9.9") && !is_edited("S9(4)V99") && !is_edited("X(8)")
        );
    }

    #[test]
    fn a_zero_is_no_number_where_every_position_gives_way() {
        assert_eq!(written("-ZZZ,ZZZ.ZZ", "0"), "           ");
        assert_eq!(written("-ZZZ,ZZZ.ZZ", "-0.05"), "-       .05");
        assert_eq!(written("-ZZZ,ZZZ.ZZ", "1234.5"), "   1,234.50");
        assert_eq!(written("+ZZZ,ZZ9.99", "0"), "+      0.00");
        assert_eq!(written("$$$,$$$.$$", "0"), "          ");
        assert_eq!(written("---,--9", "-42"), "    -42");
        assert_eq!(written("---,--9", "42"), "     42");
        assert_eq!(written("+++,++9", "1234"), " +1,234");
    }

    /// The shapes that GnuCOBOL 3.2 writes otherwise, each told from the
    /// shapes beside it that it writes the same (measured; see
    /// tests/gnucobol_differences.rs and the random PICTUREs of
    /// tests/stress.rs).
    #[test]
    fn the_shapes_that_gnucobol_writes_otherwise() {
        let e = |pic: &str| parse(pic).unwrap_or_else(|m| panic!("{}: {}", pic, m));
        for pic in ["-$999.99", "+$$$9.99", "-/$$9", "-0$$9", "-B$$9", "+$$,$$9"] {
            assert!(e(pic).sign_before_currency(), "{}", pic);
        }
        for pic in ["$99-", "$$9-", "-999", "$$$9.99CR", "+++9"] {
            assert!(!e(pic).sign_before_currency(), "{}", pic);
        }
        for pic in [
            "ZZ0ZZ9", "ZZ/ZZ9", "**0**9", "--/--9", "$$0$$9", "ZZ/ZZ/ZZ", "ZZZ09", "ZZZ/9", "-0-",
            "ZZ0.99", "ZZB0Z9",
        ] {
            assert!(e(pic).zero_or_slash_in_string(), "{}", pic);
        }
        for pic in [
            "ZZ,ZZ9",
            "ZZBZZ9",
            "ZZZ0",
            "ZZZ/",
            "--/",
            "0ZZ9",
            "/ZZ9",
            "$0ZZ9",
            "ZZ9/99",
            "ZZ.0Z",
            "Z9/99/99",
            "99/99/9999",
        ] {
            assert!(!e(pic).zero_or_slash_in_string(), "{}", pic);
        }
        for pic in ["ZZ.ZBZ", "--.-,-", "**.*B*", "$$.$B$", "ZZ.BZ", "ZZ.,Z"] {
            assert!(e(pic).insertion_after_point(), "{}", pic);
        }
        for pic in [
            "ZZ.9B9", "99.9B9", "ZZ.ZB", "ZZ.Z0Z", "ZZ.Z/Z", "ZZBZZ.ZZ", "ZZ,ZZZ",
        ] {
            assert!(!e(pic).insertion_after_point(), "{}", pic);
        }
        for pic in ["$$$+", "$$$-", "$$$B+", "$$$,$$$-"] {
            assert_eq!(e(pic).currency_before_sign(), Some(false), "{}", pic);
        }
        for pic in ["$$$.$$+", "$$$.$$CR", "$$$$.$0-", "$$$.$B$DB"] {
            assert_eq!(e(pic).currency_before_sign(), Some(true), "{}", pic);
        }
        for pic in [
            "$$$CR", "$$$DB", "$$$9+", "$$$.99-", "$$$B9-", "$$$.$$", "+++", "ZZZ-", "$99-",
        ] {
            assert_eq!(e(pic).currency_before_sign(), None, "{}", pic);
        }
    }

    #[test]
    fn what_is_no_edited_picture() {
        for (pic, why) in [
            ("ZZ*9", "Z and * cannot both"),
            ("+99-", "only one of + - CR and DB"),
            ("-99CR", "only one of + - CR and DB"),
            ("9+9", "first or the last"),
            ("9$9", "$ by itself must be the first"),
            ("9.9.9", "more than one decimal point"),
            ("9Z", "cannot follow a 9"),
            ("ZZZ.Z9", "only where no position is a 9"),
            ("$$Z9", "cannot stand with a floating"),
            ("++$$9", "floating sign with a currency symbol"),
            ("CR99", "last two positions"),
            ("9R", "last two positions"),
            ("ZZV99", "V with symbols of editing is not read"),
            ("SZZ9", "S cannot stand with"),
            ("Z(19)", "more than 18 digits"),
            (",/B", "no digit position"),
            (".$$$", "one of its characters before the decimal point"),
        ] {
            let e = parse(pic).expect_err(pic);
            assert!(e.contains(why), "{}: {}", pic, e);
        }
    }
}
