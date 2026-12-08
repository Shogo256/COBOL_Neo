// SPDX-License-Identifier: AGPL-3.0-only
//! Fixed-format COBOL source to tokens: columns 1-6 are the sequence area,
//! column 7 the indicator, columns 8-72 the text.

use crate::diag::Diag;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tk {
    Word,
    Num,
    Str,
    /// An alphanumeric literal in hexadecimal notation, X"C1C2". Its
    /// text is the digits as written: an even number of them, 320 at
    /// most, each a hexadecimal digit.
    Hex,
    /// A PICTURE character-string, read whole after PIC or PICTURE.
    Pic,
    Dot,
    LParen,
    RParen,
    Op,
    Colon,
    /// A character COBOL Neo has no use for; an error where syntax is read.
    Other,
    Eof,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub kind: Tk,
    /// As written. For a literal, its contents without the quotes.
    pub text: String,
    /// Upper case, for words and pictures.
    pub up: String,
    pub line: u32,
    /// Written with nothing between it and the token before it.
    pub glued: bool,
}

#[derive(Debug)]
pub struct Lexed {
    pub toks: Vec<Token>,
    /// Comment lines and inline comments, with their line numbers.
    pub comments: Vec<(u32, String)>,
    /// Lines with text after column 72 that does not look like a sequence
    /// number: it is not read, so the line was cut.
    pub cut: Vec<u32>,
    /// Those of them that have a tab character, which is what took their
    /// text so far to the right.
    pub tabbed: Vec<u32>,
}

fn word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

struct OpenLit {
    quote: char,
    text: String,
    line: u32,
    glued: bool,
    /// Opened with X" or X': hexadecimal notation.
    hex: bool,
}

/// The most hexadecimal digits of a literal: "The maximum length of a
/// hexadecimal literal is 320 hexadecimal digits."
pub const HEX_DIGITS: usize = 320;

/// The most bytes of an alphanumeric literal: "The maximum length of an
/// alphanumeric literal is 160 bytes."
pub const LITERAL_BYTES: usize = 160;

/// The digits of X"...", as the Language Reference has them: "characters
/// in the range '0' to '9', 'a' to 'f', and 'A' to 'F'", and "an even
/// number of hexadecimal digits must be specified".
fn hex_digits(digits: &str, line: u32) -> Result<(), Diag> {
    let shown: String = digits.chars().take(40).collect();
    let shown = if digits.chars().count() > 40 {
        format!("X\"{}...\"", shown)
    } else {
        format!("X\"{}\"", shown)
    };
    if let Some(c) = digits.chars().find(|c| !c.is_ascii_hexdigit()) {
        return Err(Diag::syntax(
            line,
            format!(
                "'{}' in {} is not a hexadecimal digit (0 to 9 and A to F)",
                c, shown
            ),
        ));
    }
    if digits.is_empty() {
        return Err(Diag::syntax(
            line,
            "X\"\" has no digits: a literal is one character at least",
        ));
    }
    if !digits.len().is_multiple_of(2) {
        return Err(Diag::syntax(
            line,
            format!(
                "{} has {} hexadecimal digits: two stand for one character, so their number must be even",
                shown,
                digits.len()
            ),
        ));
    }
    if digits.len() > HEX_DIGITS {
        return Err(Diag::syntax(
            line,
            format!(
                "{} has {} hexadecimal digits: a hexadecimal literal has {} at most",
                shown,
                digits.len(),
                HEX_DIGITS
            ),
        ));
    }
    Ok(())
}

pub fn lex(src: &str) -> Result<Lexed, Diag> {
    lex_cols(src, Some(72))
}

/// The same, with no limit at column 72: for the text COPY ... REPLACING
/// puts together, whose lines may have grown.
pub fn lex_wide(src: &str) -> Result<Lexed, Diag> {
    lex_cols(src, None)
}

/// Give the tokens read since `from` their place: the first touches the
/// token before it or not, the others (a period after a picture) do.
fn settle(toks: &mut [Token], from: &mut usize, glued: bool) -> bool {
    let pushed = *from < toks.len();
    for (k, t) in toks.iter_mut().enumerate().skip(*from) {
        t.glued = k > *from || glued;
    }
    *from = toks.len();
    pushed
}

fn lex_cols(src: &str, limit: Option<usize>) -> Result<Lexed, Diag> {
    let mut toks: Vec<Token> = Vec::new();
    let mut comments = Vec::new();
    let mut cut = Vec::new();
    let mut tabbed = Vec::new();
    let mut open: Option<OpenLit> = None;
    let mut expect_pic = false;
    let mut last_line = 0u32;

    for (n, raw) in src.lines().enumerate() {
        let ln = n as u32 + 1;
        last_line = ln;
        let mut chars: Vec<char> = Vec::new();
        for c in raw.trim_end_matches('\r').chars() {
            if c == '\t' {
                chars.push(' ');
                while !chars.len().is_multiple_of(8) {
                    chars.push(' ');
                }
            } else {
                chars.push(c);
            }
        }
        if chars.len() <= 6 {
            continue;
        }
        let ind = chars[6];
        if limit.is_some() && chars.len() > 72 && ind != '*' && ind != '/' {
            // Columns 73 to 80 are for a sequence number or a name: one
            // word of up to eight characters. Anything else there is text
            // of the program that will not be read.
            let rest: String = chars[72..].iter().collect();
            let rest = rest.trim_end();
            let word = rest.trim_start();
            if !word.is_empty()
                && (chars[71] != ' ' && chars[72] != ' '
                    || rest.chars().count() > 8
                    || word.contains(' ')
                    || word.contains('"')
                    || word.contains('\'')
                    || word.ends_with('.'))
            {
                cut.push(ln);
                if raw.contains('\t') {
                    tabbed.push(ln);
                }
            }
        }
        let end = chars.len().min(limit.unwrap_or(usize::MAX));
        let area: Vec<char> = chars[7.min(end)..end].to_vec();
        let mut i = 0usize;
        match ind {
            '*' | '/' => {
                let text: String = area.iter().collect();
                comments.push((ln, text.trim_end().to_string()));
                continue;
            }
            ' ' => {
                if area.iter().all(|c| *c == ' ') {
                    continue;
                }
                if let Some(o) = &open {
                    return Err(Diag::syntax(
                        o.line,
                        "a literal is not closed, and the next line does not continue it",
                    ));
                }
            }
            '-' => {
                while i < area.len() && area[i] == ' ' {
                    i += 1;
                }
                match &open {
                    Some(o) => {
                        if i >= area.len() || area[i] != o.quote {
                            return Err(Diag::syntax(
                                ln,
                                "the continuation of a literal must start with its quotation mark",
                            ));
                        }
                        i += 1;
                    }
                    None => {
                        return Err(Diag::unsupported(ln, "a continuation line that continues a word (only literals may be continued)"));
                    }
                }
            }
            'D' | 'd' => return Err(Diag::unsupported(ln, "debugging lines (D in column 7)")),
            _ => {
                return Err(Diag::syntax(
                    ln,
                    format!("'{}' in column 7 is not an indicator", ind),
                ))
            }
        }

        let mut from = toks.len();
        let mut glued = false;
        // Where the last token of this line ended.
        let mut tok_end: Option<usize> = None;
        loop {
            if settle(&mut toks, &mut from, glued) {
                tok_end = Some(i);
            }
            if let Some(mut o) = open.take() {
                glued = o.glued;
                // Inside a literal.
                let mut closed = false;
                while i < area.len() {
                    let c = area[i];
                    if c == o.quote {
                        if i + 1 < area.len() && area[i + 1] == o.quote {
                            o.text.push(c);
                            i += 2;
                            continue;
                        }
                        i += 1;
                        closed = true;
                        break;
                    }
                    o.text.push(c);
                    i += 1;
                }
                if closed {
                    if o.hex {
                        hex_digits(&o.text, o.line)?;
                    } else if o.text.len() > LITERAL_BYTES {
                        let start: String = o.text.chars().take(20).collect();
                        return Err(Diag::syntax(
                            o.line,
                            format!(
                                "the literal \"{}...\" has {} bytes: an alphanumeric literal has {} at most",
                                start,
                                o.text.len(),
                                LITERAL_BYTES
                            ),
                        ));
                    }
                    toks.push(Token {
                        kind: if o.hex { Tk::Hex } else { Tk::Str },
                        up: String::new(),
                        text: o.text,
                        line: o.line,
                        glued: false,
                    });
                } else {
                    // The literal runs to column 72 and goes on in the next line.
                    for _ in area.len()..65 {
                        o.text.push(' ');
                    }
                    open = Some(o);
                    break;
                }
                continue;
            }
            while i < area.len() && area[i] == ' ' {
                i += 1;
            }
            if i >= area.len() {
                break;
            }
            glued = tok_end == Some(i);
            let c = area[i];
            if expect_pic && c == '=' && i + 1 < area.len() && area[i + 1] == '=' {
                // PIC as the last word of pseudo-text: no picture follows.
                expect_pic = false;
            }
            if expect_pic {
                let start = i;
                while i < area.len()
                    && area[i] != ' '
                    && !(area[i] == '=' && i + 1 < area.len() && area[i + 1] == '=')
                {
                    i += 1;
                }
                let mut s: String = area[start..i].iter().collect();
                let up = s.to_ascii_uppercase();
                if up == "IS" {
                    toks.push(Token {
                        kind: Tk::Word,
                        text: s,
                        up,
                        line: ln,
                        glued: false,
                    });
                    continue;
                }
                expect_pic = false;
                let mut dot = false;
                while s.ends_with('.') || s.ends_with(',') || s.ends_with(';') {
                    if s.ends_with('.') {
                        dot = true;
                    }
                    s.pop();
                }
                let up = s.to_ascii_uppercase();
                toks.push(Token {
                    kind: Tk::Pic,
                    text: s,
                    up,
                    line: ln,
                    glued: false,
                });
                if dot {
                    toks.push(Token {
                        kind: Tk::Dot,
                        text: ".".into(),
                        up: String::new(),
                        line: ln,
                        glued: false,
                    });
                }
                continue;
            }
            if c == '*' && i + 1 < area.len() && area[i + 1] == '>' {
                let text: String = area[i + 2..].iter().collect();
                comments.push((ln, text.trim().to_string()));
                break;
            }
            if c == '"' || c == '\'' {
                open = Some(OpenLit {
                    quote: c,
                    text: String::new(),
                    line: ln,
                    glued: tok_end == Some(i),
                    hex: false,
                });
                i += 1;
                continue;
            }
            if word_char(c) && c != '-' {
                let start = i;
                while i < area.len() && word_char(area[i]) {
                    i += 1;
                }
                let mut s: String = area[start..i].iter().collect();
                if s.bytes().all(|b| b.is_ascii_digit()) {
                    if i + 1 < area.len() && area[i] == '.' && area[i + 1].is_ascii_digit() {
                        s.push('.');
                        i += 1;
                        while i < area.len() && area[i].is_ascii_digit() {
                            s.push(area[i]);
                            i += 1;
                        }
                    }
                    toks.push(Token {
                        kind: Tk::Num,
                        up: s.clone(),
                        text: s,
                        line: ln,
                        glued: false,
                    });
                    continue;
                }
                let up = s.to_ascii_uppercase();
                if i < area.len() && (area[i] == '"' || area[i] == '\'') {
                    if up == "X" {
                        // Hexadecimal notation for an alphanumeric literal.
                        open = Some(OpenLit {
                            quote: area[i],
                            text: String::new(),
                            line: ln,
                            glued: tok_end == Some(start),
                            hex: true,
                        });
                        i += 1;
                        continue;
                    }
                    if matches!(up.as_str(), "N" | "G" | "Z" | "B" | "NX") {
                        return Err(Diag::unsupported(
                            ln,
                            format!("{} literals (national, DBCS, null-terminated, boolean)", up),
                        ));
                    }
                }
                if up == "PIC" || up == "PICTURE" {
                    expect_pic = true;
                }
                toks.push(Token {
                    kind: Tk::Word,
                    text: s,
                    up,
                    line: ln,
                    glued: false,
                });
                continue;
            }
            let two: String = area[i..(i + 2).min(area.len())].iter().collect();
            let (kind, len) = match c {
                '.' => {
                    if i + 1 < area.len() && area[i + 1].is_ascii_digit() {
                        let start = i;
                        i += 1;
                        while i < area.len() && area[i].is_ascii_digit() {
                            i += 1;
                        }
                        let s: String = area[start..i].iter().collect();
                        toks.push(Token {
                            kind: Tk::Num,
                            up: s.clone(),
                            text: s,
                            line: ln,
                            glued: false,
                        });
                        continue;
                    }
                    (Tk::Dot, 1)
                }
                ',' | ';' => {
                    i += 1;
                    continue;
                }
                '(' => (Tk::LParen, 1),
                ')' => (Tk::RParen, 1),
                ':' => (Tk::Colon, 1),
                '*' if two == "**" => (Tk::Op, 2),
                '<' if two == "<=" || two == "<>" => (Tk::Op, 2),
                '>' if two == ">=" => (Tk::Op, 2),
                // The delimiter of pseudo-text in COPY ... REPLACING.
                '=' if two == "==" => (Tk::Op, 2),
                '=' | '+' | '-' | '*' | '/' | '<' | '>' => (Tk::Op, 1),
                _ => (Tk::Other, 1),
            };
            let text: String = area[i..i + len].iter().collect();
            i += len;
            toks.push(Token {
                kind,
                up: text.clone(),
                text,
                line: ln,
                glued: false,
            });
        }
        settle(&mut toks, &mut from, glued);
    }
    if let Some(o) = open {
        return Err(Diag::syntax(o.line, "a literal is not closed"));
    }
    toks.push(Token {
        kind: Tk::Eof,
        text: String::new(),
        up: String::new(),
        line: last_line,
        glued: false,
    });
    Ok(Lexed {
        toks,
        comments,
        cut,
        tabbed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<(Tk, String)> {
        lex(src)
            .unwrap()
            .toks
            .into_iter()
            .map(|t| (t.kind, t.text))
            .collect()
    }

    #[test]
    fn columns_and_comments() {
        let src = "000100 MOVE A TO B.                                                     IGNORED!\n      * a comment\n           ADD 1 TO X *> inline\n";
        let l = lex(src).unwrap();
        let words: Vec<&str> = l.toks.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(
            words,
            ["MOVE", "A", "TO", "B", ".", "ADD", "1", "TO", "X", ""]
        );
        assert_eq!(
            l.comments,
            vec![(2, " a comment".to_string()), (3, "inline".to_string())]
        );
    }

    #[test]
    fn numbers_words_and_periods() {
        let k = kinds("       100-MAIN. MOVE 12.50 TO A-B. COMPUTE X = .5 * -3.");
        let texts: Vec<&str> = k.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(
            texts,
            [
                "100-MAIN", ".", "MOVE", "12.50", "TO", "A-B", ".", "COMPUTE", "X", "=", ".5", "*",
                "-", "3", ".", ""
            ]
        );
        assert_eq!(k[0].0, Tk::Word);
        assert_eq!(k[3].0, Tk::Num);
    }

    #[test]
    fn pictures_are_read_whole() {
        let k = kinds("       05 A PIC S9(5)V99. 05 B PICTURE IS X(10) VALUE 'a''b'.");
        assert_eq!(k[3], (Tk::Pic, "S9(5)V99".to_string()));
        assert_eq!(k[4].0, Tk::Dot);
        assert_eq!(k[9], (Tk::Pic, "X(10)".to_string()));
        assert_eq!(k[11], (Tk::Str, "a'b".to_string()));
    }

    #[test]
    fn literals_continue_across_lines() {
        let src = format!(
            "           DISPLAY \"{}\n      -    \"TAIL\".\n",
            "A".repeat(52)
        );
        let l = lex(&src).unwrap();
        assert_eq!(l.toks[1].kind, Tk::Str);
        assert_eq!(l.toks[1].text, format!("{}{}", "A".repeat(52), "TAIL"));
        assert!(lex("           DISPLAY \"open\n           STOP RUN.\n").is_err());
    }

    #[test]
    fn tokens_know_whether_they_touch_the_one_before() {
        // What COPY ... REPLACING needs to put parts of words together.
        let l = lex("       01  :T:-A, B PIC X(5). MOVE (\"x\") TO C").unwrap();
        let got: Vec<(&str, bool)> = l.toks.iter().map(|t| (t.text.as_str(), t.glued)).collect();
        assert_eq!(
            got,
            [
                ("01", false),
                (":", false),
                ("T", true),
                (":", true),
                ("-", true),
                ("A", true),
                ("B", false),
                ("PIC", false),
                ("X(5)", false),
                (".", true),
                ("MOVE", false),
                ("(", false),
                ("x", true),
                (")", true),
                ("TO", false),
                ("C", false),
                ("", false),
            ]
        );
    }

    #[test]
    fn pseudo_text_delimiters() {
        let k = kinds("       COPY B REPLACING ==PIC== BY ==PIC X(2)== ==A== BY ====.");
        let texts: Vec<&str> = k.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(
            texts,
            [
                "COPY",
                "B",
                "REPLACING",
                "==",
                "PIC",
                "==",
                "BY",
                "==",
                "PIC",
                "X(2)",
                "==",
                "==",
                "A",
                "==",
                "BY",
                "==",
                "==",
                ".",
                ""
            ]
        );
        assert_eq!(k[9].0, Tk::Pic);
        // Text that REPLACING put together has no column 72.
        let wide = format!("       MOVE A TO B.{}MOVE C TO D.", " ".repeat(80));
        assert_eq!(lex(&wide).unwrap().toks.len(), 6);
        assert_eq!(lex_wide(&wide).unwrap().toks.len(), 11);
        assert!(lex_wide(&wide).unwrap().cut.is_empty());
    }

    #[test]
    fn refusals() {
        assert_eq!(
            lex("      D    DISPLAY 'x'.").unwrap_err().code,
            crate::diag::UNSUPPORTED
        );
        // National, DBCS, null-terminated and boolean literals, and
        // national ones in hexadecimal notation, are not read.
        for (lit, word) in [
            ("N'00'", "N"),
            ("G\"00\"", "G"),
            ("Z'AB'", "Z"),
            ("B\"01\"", "B"),
            ("NX'0041'", "NX"),
            ("n'00'", "N"),
        ] {
            let d = lex(&format!(
                "           DISPLAY 'x'.\n           MOVE {} TO A.",
                lit
            ))
            .unwrap_err();
            assert_eq!(d.code, crate::diag::UNSUPPORTED, "{}", lit);
            assert_eq!(d.line, 2, "{}", lit);
            assert!(
                d.msg.contains(&format!(": {} literals (national", word)),
                "{}",
                d.msg
            );
        }
    }

    #[test]
    fn hexadecimal_literals() {
        // Either quotation mark, either case of the X and of the digits;
        // the text of the token is the digits as written.
        let k = kinds("           MOVE X\"C1c2\" TO A. MOVE x'0d0A' TO B.");
        assert_eq!(k[1], (Tk::Hex, "C1c2".to_string()));
        assert_eq!(k[6], (Tk::Hex, "0d0A".to_string()));
        // A word that ends in X is a word, and X alone is a name.
        let k = kinds("           MOVE X TO MAX \"41\" X.");
        assert_eq!(k[1], (Tk::Word, "X".to_string()));
        assert_eq!(k[3], (Tk::Word, "MAX".to_string()));
        assert_eq!(k[4], (Tk::Str, "41".to_string()));
        assert_eq!(k[5], (Tk::Word, "X".to_string()));
        // It touches the token before it, or does not, as any literal.
        let l = lex("           DISPLAY (X\"41\") X\"42\"").unwrap();
        let got: Vec<(Tk, bool)> = l.toks.iter().map(|t| (t.kind, t.glued)).collect();
        assert_eq!(
            got[1..5],
            [
                (Tk::LParen, false),
                (Tk::Hex, true),
                (Tk::RParen, true),
                (Tk::Hex, false)
            ]
        );
        // The most a literal may have: 320 digits.
        let most = format!(
            "           MOVE X\"{}\"\n               TO A.",
            "4A".repeat(26)
        );
        assert_eq!(lex(&most).unwrap().toks[1].text.len(), 52);
    }

    #[test]
    fn hexadecimal_literals_continue_across_lines() {
        // "The continuation rules are the same as those for any
        // alphanumeric literal": the line runs to column 72, and the
        // next begins with the quotation mark.
        let digits = format!("{}{}", "41".repeat(25), "42".repeat(135));
        let mut src = format!("           DISPLAY X\"{}\n", &digits[..51]);
        let mut rest = &digits[51..];
        while rest.len() > 60 {
            src.push_str(&format!("      -    \"{}\n", &rest[..60]));
            rest = &rest[60..];
        }
        src.push_str(&format!("      -    \"{}\".\n", rest));
        assert!(src.lines().all(|l| l.len() <= 72));
        let l = lex(&src).unwrap();
        assert_eq!(l.toks[1].kind, Tk::Hex);
        assert_eq!(l.toks[1].line, 1);
        assert_eq!(l.toks[1].text, digits);
        assert_eq!(l.toks[1].text.len(), HEX_DIGITS);
        // A line that stops short of column 72 is filled out with
        // spaces, which are no digits.
        let short = "           DISPLAY X\"4142\n      -    \"4344\".\n";
        let d = lex(short).unwrap_err();
        assert_eq!((d.code, d.line), (crate::diag::SYNTAX, 1));
        assert!(d.msg.contains("' ' in X\"4142"), "{}", d.msg);
        // The X and its quotation mark are not parted.
        let parted = "           DISPLAY X\n      -    \"4142\".\n";
        assert!(lex(parted).is_err());
    }

    #[test]
    fn a_literal_has_160_bytes_at_most() {
        // Continued over lines, as long literals are.
        let literal = |n: usize| {
            let text: String = (0..n).map(|i| (b'A' + (i % 26) as u8) as char).collect();
            let mut src = format!(
                "           DISPLAY 'x'.\n           DISPLAY \"{}\n",
                &text[..52]
            );
            let mut rest = &text[52..];
            while rest.len() > 60 {
                src.push_str(&format!("      -    \"{}\n", &rest[..60]));
                rest = &rest[60..];
            }
            src.push_str(&format!("      -    \"{}\".\n", rest));
            assert!(src.lines().all(|l| l.len() <= 72));
            src
        };
        assert_eq!(lex(&literal(160)).unwrap().toks[4].text.len(), 160);
        let d = lex(&literal(161)).unwrap_err();
        assert_eq!((d.code, d.line), (crate::diag::SYNTAX, 2));
        assert!(
            d.msg
                .contains("has 161 bytes: an alphanumeric literal has 160 at most"),
            "{}",
            d.msg
        );
        // In bytes: a character of two bytes counts as two.
        let wide = format!("           DISPLAY \"{}\"", "\u{e9}".repeat(30));
        assert!(lex(&wide).is_ok());
    }

    #[test]
    fn hexadecimal_literals_refused() {
        let cases: [(&str, &str); 8] = [
            ("X\"414\"", "has 3 hexadecimal digits"),
            ("X'4'", "has 1 hexadecimal digits"),
            ("X\"41G2\"", "'G' in X\"41G2\" is not a hexadecimal digit"),
            ("X\"41 42\"", "' ' in X\"41 42\" is not a hexadecimal digit"),
            ("X'41''42'", "''' in X\"41'42\" is not a hexadecimal digit"),
            ("X\"0x41\"", "'x' in X\"0x41\" is not a hexadecimal digit"),
            ("X\"\"", "has no digits"),
            ("x''", "has no digits"),
        ];
        for (lit, what) in cases {
            let d = lex(&format!(
                "           DISPLAY 'x'.\n           DISPLAY {}.",
                lit
            ))
            .unwrap_err();
            assert_eq!(d.code, crate::diag::SYNTAX, "{}", lit);
            assert_eq!(d.line, 2, "{}", lit);
            assert!(d.msg.contains(what), "{}: {}", lit, d.msg);
        }
        // 322 digits: one character more than a literal may have. The
        // line is that of the X.
        let long = format!(
            "           DISPLAY 'x'.\n           DISPLAY X\"{}\".\n",
            "41".repeat(161)
        );
        let d = lex_wide(&long).unwrap_err();
        assert_eq!((d.code, d.line), (crate::diag::SYNTAX, 2));
        assert!(
            d.msg.contains("has 322 hexadecimal digits") && d.msg.contains("320 at most"),
            "{}",
            d.msg
        );
        // Not closed.
        assert!(lex("           DISPLAY X\"4142\n           STOP RUN.\n").is_err());
    }
}
