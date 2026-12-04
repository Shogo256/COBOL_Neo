// SPDX-License-Identifier: AGPL-3.0-only
//! Fixed-format COBOL source to tokens: columns 1-6 are the sequence area,
//! column 7 the indicator, columns 8-72 the text.

use crate::diag::Diag;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tk {
    Word,
    Num,
    Str,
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
}

#[derive(Debug)]
pub struct Lexed {
    pub toks: Vec<Token>,
    /// Comment lines and inline comments, with their line numbers.
    pub comments: Vec<(u32, String)>,
    /// Lines with text after column 72 that does not look like a sequence
    /// number: it is not read, so the line was cut.
    pub cut: Vec<u32>,
}

fn word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_'
}

struct OpenLit {
    quote: char,
    text: String,
    line: u32,
}

pub fn lex(src: &str) -> Result<Lexed, Diag> {
    let mut toks: Vec<Token> = Vec::new();
    let mut comments = Vec::new();
    let mut cut = Vec::new();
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
        if chars.len() > 72 && ind != '*' && ind != '/' {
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
            }
        }
        let end = chars.len().min(72);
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

        loop {
            if let Some(mut o) = open.take() {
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
                    toks.push(Token {
                        kind: Tk::Str,
                        up: String::new(),
                        text: o.text,
                        line: o.line,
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
            let c = area[i];
            if expect_pic {
                let start = i;
                while i < area.len() && area[i] != ' ' {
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
                });
                if dot {
                    toks.push(Token {
                        kind: Tk::Dot,
                        text: ".".into(),
                        up: String::new(),
                        line: ln,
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
                    });
                    continue;
                }
                let up = s.to_ascii_uppercase();
                if i < area.len()
                    && (area[i] == '"' || area[i] == '\'')
                    && matches!(up.as_str(), "X" | "N" | "G" | "Z" | "B" | "NX")
                {
                    return Err(Diag::unsupported(
                        ln,
                        format!(
                            "{} literals (hexadecimal, national, DBCS, null-terminated, boolean)",
                            up
                        ),
                    ));
                }
                if up == "PIC" || up == "PICTURE" {
                    expect_pic = true;
                }
                toks.push(Token {
                    kind: Tk::Word,
                    text: s,
                    up,
                    line: ln,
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
            });
        }
    }
    if let Some(o) = open {
        return Err(Diag::syntax(o.line, "a literal is not closed"));
    }
    toks.push(Token {
        kind: Tk::Eof,
        text: String::new(),
        up: String::new(),
        line: last_line,
    });
    Ok(Lexed {
        toks,
        comments,
        cut,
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
    fn refusals() {
        assert_eq!(
            lex("      D    DISPLAY 'x'.").unwrap_err().code,
            crate::diag::UNSUPPORTED
        );
        assert_eq!(
            lex("           MOVE X'00' TO A.").unwrap_err().code,
            crate::diag::UNSUPPORTED
        );
    }
}
