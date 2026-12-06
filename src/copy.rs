// SPDX-License-Identifier: AGPL-3.0-only
//! COPY: the text of a copybook is read in the place of the statement that
//! names it, with what REPLACING asks for changed. Every line keeps where
//! it came from: the lines of the text put together are numbered through,
//! and `Sources` turns such a number back into a file and a line there.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::diag::Diag;
use crate::lexer::{lex, lex_wide, Tk, Token};

/// Where copybooks are found. (Sync: a source is read on a thread of its
/// own, for the stack.)
pub trait Library: Sync {
    /// The copybook of a name (and, with OF or IN, of a library): the name
    /// to report it under, and its text.
    fn find(&self, name: &str, library: Option<&str>) -> Option<(String, String)>;
    /// Where it looks, for the message when nothing is found.
    fn looked(&self) -> String;
}

/// No copybooks at all: every COPY is an error.
pub struct NoLibrary;

impl Library for NoLibrary {
    fn find(&self, _: &str, _: Option<&str>) -> Option<(String, String)> {
        None
    }
    fn looked(&self) -> String {
        "no place to look for copybooks was given".into()
    }
}

/// Copybooks held in memory: names (compared without regard to case) and
/// texts. OF and IN are not looked at.
pub struct Books(pub Vec<(String, String)>);

impl Library for Books {
    fn find(&self, name: &str, _: Option<&str>) -> Option<(String, String)> {
        self.0
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .cloned()
    }
    fn looked(&self) -> String {
        let names: Vec<&str> = self.0.iter().map(|(n, _)| n.as_str()).collect();
        format!("the copybooks given are: {}", names.join(", "))
    }
}

/// Copybooks as files in directories, looked through in order. The name is
/// tried as written, in upper case and in lower case, alone and with the
/// extensions .cpy, .cbl and .cob in either case. With OF or IN, the
/// library is a directory of that name inside each directory.
pub struct Dirs(pub Vec<PathBuf>);

const EXTENSIONS: [&str; 7] = ["", ".cpy", ".CPY", ".cbl", ".CBL", ".cob", ".COB"];

impl Library for Dirs {
    fn find(&self, name: &str, library: Option<&str>) -> Option<(String, String)> {
        let mut names = vec![name.to_string()];
        for n in [name.to_ascii_uppercase(), name.to_ascii_lowercase()] {
            if !names.contains(&n) {
                names.push(n);
            }
        }
        for dir in &self.0 {
            let mut dirs = Vec::new();
            match library {
                None => dirs.push(dir.clone()),
                Some(l) => {
                    for l in [
                        l.to_string(),
                        l.to_ascii_uppercase(),
                        l.to_ascii_lowercase(),
                    ] {
                        dirs.push(dir.join(l));
                    }
                }
            }
            for d in &dirs {
                for n in &names {
                    for ext in EXTENSIONS {
                        let path = d.join(format!("{}{}", n, ext));
                        if !path.is_file() {
                            continue;
                        }
                        if let Ok(bytes) = std::fs::read(&path) {
                            return Some((
                                path.to_string_lossy().into_owned(),
                                String::from_utf8_lossy(&bytes).into_owned(),
                            ));
                        }
                    }
                }
            }
        }
        None
    }
    fn looked(&self) -> String {
        let dirs: Vec<String> = self
            .0
            .iter()
            .map(|d| {
                let s = d.to_string_lossy();
                if s.is_empty() {
                    ".".to_string()
                } else {
                    s.into_owned()
                }
            })
            .collect();
        format!(
            "looked in {}, for the name alone and with .cpy, .cbl and .cob",
            dirs.join(", ")
        )
    }
}

/// One COPY that was carried out.
#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    /// The name the library gave the copybook.
    pub name: String,
    /// The line (numbered through) of the COPY statement.
    pub at: u32,
}

/// A line, in the file it was written in.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// The copybook. None: the source itself.
    pub file: Option<String>,
    pub line: u32,
    /// For a copybook, the line of the source whose COPY brought it in.
    pub copied_at: Option<u32>,
}

/// Where the lines of a program were written. A program with no COPY has
/// nothing here, and its line numbers are those of its source.
#[derive(Clone, Debug, Default)]
pub struct Sources {
    pub books: Vec<Book>,
    /// For each line numbered through, from 1: the file (0 the source, n
    /// the n-th of `books`) and the line there.
    pub origin: Vec<(u32, u32)>,
}

impl Sources {
    fn raw(&self, line: u32) -> (u32, u32) {
        if line == 0 || self.origin.is_empty() {
            return (0, line);
        }
        match self.origin.get(line as usize - 1) {
            Some(&o) => o,
            None => (0, line),
        }
    }

    /// The source line of the COPY (or of the COPY of the copybook that
    /// holds the COPY, and so on) that brought a copybook in.
    fn copied_at(&self, mut file: u32) -> Option<u32> {
        if file == 0 {
            return None;
        }
        loop {
            let (f, l) = self.raw(self.books[file as usize - 1].at);
            if f == 0 || f >= file {
                return Some(l);
            }
            file = f;
        }
    }

    fn name(&self, file: u32) -> Option<String> {
        if file == 0 {
            None
        } else {
            Some(self.books[file as usize - 1].name.clone())
        }
    }

    pub fn locate(&self, line: u32) -> Place {
        let (file, real) = self.raw(line);
        Place {
            file: self.name(file),
            line: real,
            copied_at: self.copied_at(file),
        }
    }

    /// A line as a message names it: "12", or "3 of ACCT.cpy".
    pub fn show(&self, line: u32) -> String {
        let p = self.locate(line);
        match p.file {
            None => p.line.to_string(),
            Some(f) => format!("{} of {}", p.line, f),
        }
    }

    /// A diagnostic whose line is numbered through, with the file and the
    /// line there in its place.
    pub fn place(&self, mut d: Diag) -> Diag {
        let p = self.locate(d.line);
        d.line = p.line;
        d.file = p.file;
        d.copied_at = p.copied_at;
        d
    }
}

/// A source with every COPY carried out.
pub struct Expanded {
    pub toks: Vec<Token>,
    pub comments: Vec<(u32, String)>,
    pub cut: Vec<u32>,
    pub tabbed: Vec<u32>,
    pub sources: Sources,
}

/// COPY statements carried out in one source, and no more.
pub const COPY_LIMIT: usize = 10_000;

/// One word of text as REPLACING sees it. A picture is several: its
/// parentheses are words of their own.
#[derive(Clone, Debug)]
struct TextWord {
    /// As written; a literal without its quotation marks.
    text: String,
    up: String,
    literal: bool,
    /// A literal in hexadecimal notation: `text` is its digits.
    hex: bool,
    glued: bool,
    line: u32,
}

struct Rule {
    from: Vec<TextWord>,
    to: Vec<TextWord>,
}

fn text_words(toks: &[Token]) -> Vec<TextWord> {
    let mut out = Vec::new();
    for t in toks {
        if t.kind == Tk::Eof {
            continue;
        }
        if t.kind != Tk::Pic {
            out.push(TextWord {
                text: t.text.clone(),
                up: if t.kind == Tk::Word {
                    t.up.clone()
                } else {
                    t.text.clone()
                },
                literal: matches!(t.kind, Tk::Str | Tk::Hex),
                hex: t.kind == Tk::Hex,
                glued: t.glued,
                line: t.line,
            });
            continue;
        }
        let mut first = true;
        let mut piece = String::new();
        let mut push = |piece: &mut String, first: &mut bool| {
            if piece.is_empty() {
                return;
            }
            out.push(TextWord {
                text: piece.clone(),
                up: piece.to_ascii_uppercase(),
                literal: false,
                hex: false,
                glued: !*first || t.glued,
                line: t.line,
            });
            *first = false;
            piece.clear();
        };
        for c in t.text.chars() {
            if c == '(' || c == ')' {
                push(&mut piece, &mut first);
                piece.push(c);
                push(&mut piece, &mut first);
            } else {
                piece.push(c);
            }
        }
        push(&mut piece, &mut first);
    }
    out
}

fn same(a: &TextWord, b: &TextWord) -> bool {
    a.literal == b.literal
        && a.hex == b.hex
        && if a.literal {
            a.text == b.text
        } else {
            a.up == b.up
        }
}

/// The library text with the rules applied, as REPLACING is defined: at
/// each word, the rules are tried in the order written; the first whose
/// text matches there is carried out, and what it put in is not looked at
/// again.
fn replace(words: Vec<TextWord>, rules: &[Rule]) -> Vec<TextWord> {
    let mut out: Vec<TextWord> = Vec::with_capacity(words.len());
    let mut i = 0;
    // The word after a match that put nothing in stands where the match stood.
    let mut carry: Option<bool> = None;
    'words: while i < words.len() {
        for r in rules {
            let n = r.from.len();
            if i + n > words.len() || !(0..n).all(|k| same(&words[i + k], &r.from[k])) {
                continue;
            }
            let glued = carry.take().unwrap_or(words[i].glued);
            let line = words[i].line;
            if r.to.is_empty() {
                carry = Some(glued);
            }
            for (k, w) in r.to.iter().enumerate() {
                let mut w = w.clone();
                w.line = line;
                if k == 0 {
                    w.glued = glued;
                }
                out.push(w);
            }
            i += n;
            continue 'words;
        }
        let mut w = words[i].clone();
        if let Some(g) = carry.take() {
            w.glued = w.glued && g;
        }
        out.push(w);
        i += 1;
    }
    out
}

/// Text words as lines of source, each word on the line it came from, with
/// no limit at column 72.
fn as_source(words: &[TextWord]) -> String {
    let mut s = String::new();
    let mut line = 1u32;
    let mut at_start = true;
    for w in words {
        while line < w.line {
            s.push('\n');
            line += 1;
            at_start = true;
        }
        if at_start {
            s.push_str("       ");
            at_start = false;
        } else if !w.glued || (s.ends_with('*') && w.text.starts_with('>')) {
            s.push(' ');
        }
        if w.literal {
            if w.hex {
                s.push('X');
            }
            s.push('"');
            s.push_str(&w.text.replace('"', "\"\""));
            s.push('"');
        } else {
            s.push_str(&w.text);
        }
    }
    s.push('\n');
    s
}

/// The numbers, counted through, of the lines of one file.
struct Numbering {
    file: u32,
    /// The last line of the file that has its number.
    cur: u32,
    map: HashMap<u32, u32>,
    /// A copybook was read since: what follows on the same line of this
    /// file is a new line counted through.
    resume: bool,
}

impl Numbering {
    fn new(file: u32) -> Numbering {
        Numbering {
            file,
            cur: 0,
            map: HashMap::new(),
            resume: false,
        }
    }

    fn of(&mut self, sources: &mut Sources, real: u32) -> u32 {
        if real > self.cur {
            while self.cur < real {
                self.cur += 1;
                sources.origin.push((self.file, self.cur));
                self.map.insert(self.cur, sources.origin.len() as u32);
            }
            self.resume = false;
        } else if self.resume && real == self.cur {
            sources.origin.push((self.file, real));
            self.map.insert(real, sources.origin.len() as u32);
            self.resume = false;
        }
        self.map.get(&real).copied().unwrap_or(0)
    }
}

struct X<'a> {
    lib: &'a dyn Library,
    toks: Vec<Token>,
    comments: Vec<(u32, String)>,
    cut: Vec<u32>,
    tabbed: Vec<u32>,
    sources: Sources,
    /// The copybooks being read, outermost first, in upper case.
    open: Vec<String>,
}

pub fn expand(src: &str, lib: &dyn Library) -> Result<Expanded, Diag> {
    let mut x = X {
        lib,
        toks: Vec::new(),
        comments: Vec::new(),
        cut: Vec::new(),
        tabbed: Vec::new(),
        sources: Sources::default(),
        open: Vec::new(),
    };
    x.file(src, 0, &[])?;
    if x.sources.books.is_empty() {
        x.sources.origin.clear();
    }
    x.comments.sort_by_key(|c| c.0);
    x.cut.sort();
    x.tabbed.sort();
    Ok(Expanded {
        toks: x.toks,
        comments: x.comments,
        cut: x.cut,
        tabbed: x.tabbed,
        sources: x.sources,
    })
}

impl<'a> X<'a> {
    /// A diagnostic for a line of a file, as that file numbers it.
    fn in_file(&self, mut d: Diag, file: u32) -> Diag {
        d.file = self.sources.name(file);
        d.copied_at = self.sources.copied_at(file);
        d
    }

    fn file(&mut self, text: &str, file: u32, rules: &[Rule]) -> Result<(), Diag> {
        let lexed = lex(text).map_err(|d| self.in_file(d, file))?;
        let eof_line = lexed.toks.last().map(|t| t.line).unwrap_or(0);
        let toks = if rules.is_empty() {
            lexed.toks
        } else {
            let words = replace(text_words(&lexed.toks), rules);
            lex_wide(&as_source(&words))
                .map_err(|d| self.in_file(d, file))?
                .toks
        };
        let mut num = Numbering::new(file);
        let mut i = 0;
        while i < toks.len() {
            let t = &toks[i];
            if t.kind == Tk::Eof {
                break;
            }
            if t.kind == Tk::Word && t.up == "COPY" {
                i = self.copy(&toks, i, file, &mut num, rules)?;
                continue;
            }
            let mut t = t.clone();
            t.line = num.of(&mut self.sources, t.line);
            self.toks.push(t);
            i += 1;
        }
        let end = num.of(&mut self.sources, eof_line);
        if file == 0 {
            self.toks.push(Token {
                kind: Tk::Eof,
                text: String::new(),
                up: String::new(),
                line: end,
                glued: false,
            });
        }
        for (line, text) in lexed.comments {
            let line = num.of(&mut self.sources, line.min(eof_line));
            self.comments.push((line, text));
        }
        for line in lexed.cut {
            let line = num.of(&mut self.sources, line.min(eof_line));
            self.cut.push(line);
        }
        for line in lexed.tabbed {
            let line = num.of(&mut self.sources, line.min(eof_line));
            self.tabbed.push(line);
        }
        Ok(())
    }

    /// Carry out the COPY statement at `toks[i]`; the place after its period.
    fn copy(
        &mut self,
        toks: &[Token],
        mut i: usize,
        file: u32,
        num: &mut Numbering,
        // What a REPLACING further out asks for: it holds for every
        // copybook copied under it.
        outer: &[Rule],
    ) -> Result<usize, Diag> {
        let copy_line = toks[i].line;
        let err = |x: &X, d: Diag| -> Diag { x.in_file(d, file) };
        i += 1;
        let name_of = |t: &Token| -> Option<String> {
            match t.kind {
                Tk::Word | Tk::Str if !t.text.trim().is_empty() => Some(t.text.trim().to_string()),
                _ => None,
            }
        };
        let Some(name) = name_of(&toks[i]) else {
            return Err(err(
                self,
                Diag::syntax(toks[i].line, "COPY needs the name of a copybook"),
            ));
        };
        i += 1;
        let mut library = None;
        if toks[i].kind == Tk::Word && (toks[i].up == "OF" || toks[i].up == "IN") {
            i += 1;
            let Some(l) = name_of(&toks[i]) else {
                return Err(err(
                    self,
                    Diag::syntax(
                        toks[i].line,
                        "COPY ... OF needs the name of a library after OF or IN",
                    ),
                ));
            };
            library = Some(l);
            i += 1;
        }
        if toks[i].kind == Tk::Word && toks[i].up == "SUPPRESS" {
            // Asks for the copybook to be left out of the listing; there is no listing.
            i += 1;
        }
        let mut rules = Vec::new();
        if toks[i].kind == Tk::Word && toks[i].up == "REPLACING" {
            if !outer.is_empty() {
                return Err(err(
                    self,
                    Diag::syntax(
                        toks[i].line,
                        "this COPY is inside a copybook that was copied with REPLACING: of COPY statements one inside the other, only one may have REPLACING",
                    ),
                ));
            }
            i += 1;
            loop {
                let from = self.operand(toks, &mut i, file)?;
                if from.is_empty() {
                    return Err(err(
                        self,
                        Diag::syntax(
                            toks[i].line,
                            "the text to be replaced, before BY, cannot be empty",
                        ),
                    ));
                }
                if !(toks[i].kind == Tk::Word && toks[i].up == "BY") {
                    return Err(err(
                        self,
                        Diag::syntax(
                            toks[i].line,
                            format!(
                                "BY expected in COPY ... REPLACING, found {}",
                                shown(&toks[i])
                            ),
                        ),
                    ));
                }
                i += 1;
                let to = self.operand(toks, &mut i, file)?;
                rules.push(Rule { from, to });
                if toks[i].kind == Tk::Dot {
                    break;
                }
            }
        }
        if toks[i].kind != Tk::Dot {
            return Err(err(
                self,
                Diag::syntax(
                    toks[i].line,
                    format!(
                        "COPY {} must end with a period, found {}",
                        name,
                        shown(&toks[i])
                    ),
                ),
            ));
        }
        let end_line = toks[i].line;
        i += 1;

        let key = name.to_ascii_uppercase();
        if self.open.contains(&key) {
            return Err(err(
                self,
                Diag::syntax(copy_line, format!("copybook {} copies itself", name)),
            ));
        }
        if self.sources.books.len() >= COPY_LIMIT {
            return Err(err(
                self,
                Diag::unsupported(
                    copy_line,
                    format!("more than {} COPY statements in one program", COPY_LIMIT),
                ),
            ));
        }
        let Some((shown_name, text)) = self.lib.find(&name, library.as_deref()) else {
            let of = match &library {
                Some(l) => format!(" OF {}", l),
                None => String::new(),
            };
            let mut d = Diag::syntax(
                copy_line,
                format!(
                    "COPY {}{}: the copybook was not found ({})",
                    name,
                    of,
                    self.lib.looked()
                ),
            );
            d.fix = "say where the copybooks are with -I DIR; a COPY is never passed over unread"
                .into();
            return Err(err(self, d));
        };
        let at = num.of(&mut self.sources, copy_line);
        num.of(&mut self.sources, end_line);
        self.sources.books.push(Book {
            name: shown_name,
            at,
        });
        let book = self.sources.books.len() as u32;
        self.open.push(key);
        self.file(&text, book, if rules.is_empty() { outer } else { &rules })?;
        self.open.pop();
        num.resume = true;
        Ok(i)
    }

    /// One operand of REPLACING: pseudo-text between == and ==, or a word,
    /// a literal or an identifier (a name with its OF, IN and subscripts).
    fn operand(&self, toks: &[Token], i: &mut usize, file: u32) -> Result<Vec<TextWord>, Diag> {
        let t = &toks[*i];
        let bad =
            |x: &X, line: u32, msg: String| -> Diag { x.in_file(Diag::syntax(line, msg), file) };
        if t.kind == Tk::Op && t.text == "==" {
            let start = *i + 1;
            let mut j = start;
            while !(toks[j].kind == Tk::Op && toks[j].text == "==") {
                if toks[j].kind == Tk::Eof {
                    return Err(bad(
                        self,
                        t.line,
                        "pseudo-text that starts with == is not closed with ==".into(),
                    ));
                }
                j += 1;
            }
            *i = j + 1;
            let mut words = text_words(&toks[start..j]);
            if let Some(w) = words.first_mut() {
                w.glued = false;
            }
            return Ok(words);
        }
        if t.kind == Tk::Word && (t.up == "LEADING" || t.up == "TRAILING") {
            return Err(self.in_file(
                Diag::unsupported(t.line, format!("{} in COPY ... REPLACING", t.up)),
                file,
            ));
        }
        if !matches!(t.kind, Tk::Word | Tk::Num | Tk::Str | Tk::Hex)
            || (t.kind == Tk::Word && t.up == "COPY")
        {
            return Err(bad(
                self,
                t.line,
                format!(
                    "a word, a literal or ==pseudo-text== expected in COPY ... REPLACING, found {}",
                    shown(t)
                ),
            ));
        }
        let start = *i;
        *i += 1;
        if t.kind == Tk::Word {
            loop {
                let n = &toks[*i];
                if n.kind == Tk::Word
                    && (n.up == "OF" || n.up == "IN")
                    && toks[*i + 1].kind == Tk::Word
                {
                    *i += 2;
                } else if n.kind == Tk::LParen {
                    let mut depth = 0usize;
                    loop {
                        match toks[*i].kind {
                            Tk::LParen => depth += 1,
                            Tk::RParen => depth -= 1,
                            Tk::Eof | Tk::Dot => {
                                return Err(bad(
                                    self,
                                    n.line,
                                    "a parenthesis in COPY ... REPLACING is not closed".into(),
                                ))
                            }
                            _ => {}
                        }
                        *i += 1;
                        if depth == 0 {
                            break;
                        }
                    }
                } else {
                    break;
                }
            }
        }
        let mut words = text_words(&toks[start..*i]);
        if let Some(w) = words.first_mut() {
            w.glued = false;
        }
        Ok(words)
    }
}

fn shown(t: &Token) -> String {
    match t.kind {
        Tk::Eof => "the end of the source".into(),
        Tk::Str => format!("\"{}\"", t.text),
        Tk::Hex => format!("X\"{}\"", t.text),
        _ => format!("'{}'", t.text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(x: &Expanded) -> Vec<(String, u32)> {
        x.toks
            .iter()
            .filter(|t| t.kind == Tk::Word)
            .map(|t| (t.text.clone(), t.line))
            .collect()
    }

    #[test]
    fn a_source_without_copy_keeps_its_line_numbers() {
        let x = expand("       A.\n\n       B.\n", &NoLibrary).unwrap();
        assert!(x.sources.origin.is_empty() && x.sources.books.is_empty());
        assert_eq!(lines(&x), [("A".to_string(), 1), ("B".to_string(), 3)]);
        assert_eq!(x.sources.show(3), "3");
        assert_eq!(x.sources.locate(7).line, 7);
    }

    #[test]
    fn lines_are_numbered_through_and_found_again() {
        let lib = Books(vec![
            (
                "ONE".into(),
                "       X1.\n       COPY TWO.\n       X3.\n".into(),
            ),
            ("TWO".into(), "      * a comment\n       Y2.\n".into()),
        ]);
        let x = expand("       A.\n       B. COPY ONE. C.\n       D.\n", &lib).unwrap();
        // A B | X1 | (COPY TWO) | comment Y2 | X3 | C | D
        assert_eq!(
            lines(&x),
            [
                ("A".to_string(), 1),
                ("B".to_string(), 2),
                ("X1".to_string(), 3),
                ("Y2".to_string(), 6),
                ("X3".to_string(), 7),
                ("C".to_string(), 8),
                ("D".to_string(), 9),
            ]
        );
        assert_eq!(x.comments, [(5, " a comment".to_string())]);
        let at = |l: u32| {
            let p = x.sources.locate(l);
            (p.file, p.line, p.copied_at)
        };
        assert_eq!(at(1), (None, 1, None));
        assert_eq!(at(3), (Some("ONE".to_string()), 1, Some(2)));
        // TWO is copied by ONE, which line 2 of the source copies.
        assert_eq!(at(6), (Some("TWO".to_string()), 2, Some(2)));
        assert_eq!(at(7), (Some("ONE".to_string()), 3, Some(2)));
        assert_eq!(at(8), (None, 2, None));
        assert_eq!(at(9), (None, 3, None));
        assert_eq!(x.sources.show(6), "2 of TWO");
        assert_eq!(x.toks.last().map(|t| t.kind), Some(Tk::Eof));
    }

    #[test]
    fn text_words_of_a_picture() {
        let toks = lex("       05 A PIC S9(5)V99.").unwrap().toks;
        let words: Vec<(String, bool)> = text_words(&toks)
            .into_iter()
            .map(|w| (w.text, w.glued))
            .collect();
        let want = [
            ("05", false),
            ("A", false),
            ("PIC", false),
            ("S9", false),
            ("(", true),
            ("5", true),
            (")", true),
            ("V99", true),
            (".", true),
        ];
        assert_eq!(words, want.map(|(t, g)| (t.to_string(), g)));
    }
}
