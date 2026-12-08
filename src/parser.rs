// SPDX-License-Identifier: AGPL-3.0-only
//! Tokens to a program. Anything outside the supported range is refused with
//! its line; nothing is passed through unread.

use std::collections::HashMap;

use crate::ast::*;
use crate::copy::{expand, Library, NoLibrary};
use crate::diag::Diag;
use crate::lexer::{Tk, Token};
use crate::num::{Dec, Round};
use crate::reserved::is_reserved;

type R<T> = Result<T, Diag>;

const VERBS: [&str; 27] = [
    "STRING",
    "ACCEPT",
    "DELETE",
    "MOVE",
    "COMPUTE",
    "ADD",
    "SUBTRACT",
    "MULTIPLY",
    "DIVIDE",
    "IF",
    "EVALUATE",
    "PERFORM",
    "GO",
    "ALTER",
    "OPEN",
    "READ",
    "WRITE",
    "REWRITE",
    "CLOSE",
    "DISPLAY",
    "STOP",
    "GOBACK",
    "EXIT",
    "CONTINUE",
    "CALL",
    "CANCEL",
    "INITIALIZE",
];
const NEO_VERBS: [&str; 2] = ["SET", "VALIDATE"];
const UNSUPPORTED_VERBS: [&str; 23] = [
    "ENTRY",
    "EXEC",
    "EXECUTE",
    "INSPECT",
    "INVOKE",
    "MERGE",
    "RELEASE",
    "RETURN",
    "SEARCH",
    "SORT",
    "START",
    "UNSTRING",
    "XML",
    "JSON",
    "NEXT",
    "ALLOCATE",
    "FREE",
    "GENERATE",
    "INITIATE",
    "TERMINATE",
    "USE",
    "REPLACE",
    "UNLOCK",
];

fn is_verb(up: &str) -> bool {
    VERBS.contains(&up) || NEO_VERBS.contains(&up) || UNSUPPORTED_VERBS.contains(&up)
}

/// A word that can stand alone before a period as a statement. VALIDATE and
/// SET cannot (they need operands), so alone they are paragraph names, as
/// they may be in COBOL written before COBOL Neo.
fn is_statement_word(up: &str) -> bool {
    is_verb(up) && up != "VALIDATE" && up != "SET"
}

enum Found {
    Item(ItemId),
    Cond(usize),
}

struct P {
    t: Vec<Token>,
    i: usize,
    prog: Program,
    names: HashMap<String, Vec<ItemId>>,
    cond_names: HashMap<String, Vec<usize>>,
    file_names: HashMap<String, usize>,
    /// FILE STATUS names, resolved once the data division is read.
    status_names: Vec<(usize, String, Line)>,
    /// RECORD KEY names with their qualifiers, resolved the same way.
    /// The file, the name, its qualifiers, the line, and whether the
    /// key is an ALTERNATE RECORD KEY.
    key_names: Vec<(usize, String, Vec<String>, Line, bool)>,
    /// DISCRIMINATED BY names, resolved the same way.
    disc_names: Vec<(ItemId, String, Line)>,
    /// Tables of OCCURS DEPENDING ON: the table, its least occurrences,
    /// and the object as written (its name and qualifiers).
    odo_names: Vec<(ItemId, u32, String, Vec<String>, Line)>,
    /// Files of records of varying length: the file, the least and the
    /// most bytes where they are written, and the item that gives the
    /// length (its name and qualifiers).
    #[allow(clippy::type_complexity)]
    varying_names: Vec<(
        usize,
        Option<usize>,
        Option<usize>,
        String,
        Vec<String>,
        Line,
    )>,
    /// Files with RECORDING MODE V.
    mode_v: Vec<(usize, Line)>,
    /// The subject and operator of the last relation, for abbreviated ones.
    abbrev: Vec<Option<(Expr, RelOp)>>,
    /// How deep the statement, expression or condition being read lies.
    nest: usize,
    /// The section whose statements are being read.
    cur_section: Option<usize>,
    /// The paragraph whose statements are being read.
    cur_para: usize,
    /// The views reference modification has made: the item, the first
    /// character and how many, to the view.
    views: HashMap<(ItemId, u32, u32), ItemId>,
}

/// Statements inside statements, and parentheses inside parentheses, are
/// read this deep and no deeper: beyond it a source is refused, not
/// followed until the stack gives out.
pub const NEST_LIMIT: usize = 200;

pub fn parse(src: &str) -> Result<Program, Diag> {
    parse_in(src, &NoLibrary)
}

/// A syntax error this many lines or fewer after a line that was cut at
/// column 72 is told of that line.
const CUT_NEAR: u32 = 5;

/// Read a source whose COPY statements name copybooks of a library.
pub fn parse_in(src: &str, library: &dyn Library) -> Result<Program, Diag> {
    let lexed = expand(src, library)?;
    let mut p = P {
        t: lexed.toks,
        i: 0,
        prog: Program::default(),
        names: HashMap::new(),
        cond_names: HashMap::new(),
        file_names: HashMap::new(),
        status_names: Vec::new(),
        key_names: Vec::new(),
        disc_names: Vec::new(),
        odo_names: Vec::new(),
        varying_names: Vec::new(),
        mode_v: Vec::new(),
        abbrev: Vec::new(),
        nest: 0,
        cur_section: None,
        cur_para: 0,
        views: HashMap::new(),
    };
    p.prog.comments = lexed.comments;
    p.prog.cut = lexed.cut;
    p.prog.tabbed = lexed.tabbed;
    p.prog.sources = lexed.sources;
    match p.program() {
        Ok(()) => Ok(p.prog),
        Err(mut d) => {
            // A line cut at column 72 shortly before: what could not be
            // read here may be what was cut off there.
            // The nearest such line before this one, or else this one.
            let near = |c: &u32| *c <= d.line && d.line - *c <= CUT_NEAR;
            let cuts = || p.prog.cut.iter().copied().filter(near);
            let before = cuts().filter(|c| *c < d.line).max().or(cuts().max());
            if let Some(c) = before {
                let tab = if p.prog.tabbed.contains(&c) {
                    ". That line has a tab character, and a tab goes on to the next multiple of 8 columns, as GnuCOBOL takes it"
                } else {
                    ""
                };
                let hint = format!(
                    "line {} has text after column 72, which is not read: what is missing here may be there{}",
                    p.prog.sources.show(c),
                    tab
                );
                d.fix = if d.fix.is_empty() {
                    hint
                } else {
                    format!("{}; {}", d.fix, hint)
                };
            }
            Err(p.prog.sources.place(d))
        }
    }
}

impl P {
    // ---- the cursor ----

    fn tok(&self) -> &Token {
        &self.t[self.i]
    }

    fn at(&self, n: usize) -> &Token {
        &self.t[(self.i + n).min(self.t.len() - 1)]
    }

    fn line(&self) -> Line {
        self.tok().line
    }

    fn is(&self, w: &str) -> bool {
        self.tok().kind == Tk::Word && self.tok().up == w
    }

    fn is_at(&self, n: usize, w: &str) -> bool {
        self.at(n).kind == Tk::Word && self.at(n).up == w
    }

    fn is_any(&self, ws: &[&str]) -> bool {
        self.tok().kind == Tk::Word && ws.contains(&self.tok().up.as_str())
    }

    fn is_op(&self, o: &str) -> bool {
        self.tok().kind == Tk::Op && self.tok().text == o
    }

    fn eat(&mut self, w: &str) -> bool {
        if self.is(w) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn eat_any(&mut self, ws: &[&str]) -> bool {
        if self.is_any(ws) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn shown(&self) -> String {
        match self.tok().kind {
            Tk::Eof => "the end of the source".to_string(),
            Tk::Str => format!("\"{}\"", self.tok().text),
            Tk::Hex => format!("X\"{}\"", self.tok().text),
            _ => format!("'{}'", self.tok().text),
        }
    }

    fn syntax<T>(&self, msg: impl Into<String>) -> R<T> {
        Err(Diag::syntax(self.line(), msg))
    }

    fn unsupported<T>(&self, what: impl Into<String>) -> R<T> {
        Err(Diag::unsupported(self.line(), what))
    }

    fn expect(&mut self, w: &str) -> R<()> {
        if self.eat(w) {
            Ok(())
        } else {
            self.syntax(format!("{} expected, found {}", w, self.shown()))
        }
    }

    fn expect_dot(&mut self) -> R<()> {
        if self.tok().kind == Tk::Dot {
            self.i += 1;
            Ok(())
        } else {
            self.syntax(format!("a period expected, found {}", self.shown()))
        }
    }

    fn word(&mut self, what: &str) -> R<Token> {
        if self.tok().kind == Tk::Word {
            let t = self.tok().clone();
            self.i += 1;
            Ok(t)
        } else {
            self.syntax(format!("{} expected, found {}", what, self.shown()))
        }
    }

    // ---- the divisions ----

    fn program(&mut self) -> R<()> {
        if !self.eat_any(&["IDENTIFICATION", "ID"]) {
            if self.is_any(&["REPLACE", "CBL", "PROCESS"]) {
                return self.unsupported(format!(
                    "{} before the IDENTIFICATION DIVISION",
                    self.tok().up
                ));
            }
            return self.syntax(format!(
                "IDENTIFICATION DIVISION expected, found {}",
                self.shown()
            ));
        }
        self.expect("DIVISION")?;
        self.expect_dot()?;
        self.expect("PROGRAM-ID")?;
        if self.tok().kind == Tk::Dot {
            self.i += 1;
        }
        self.prog.line = self.line();
        self.prog.name = match self.tok().kind {
            Tk::Word | Tk::Str => self.tok().text.clone(),
            Tk::Hex => return self.unsupported("a hexadecimal literal as the name of a program"),
            _ => return self.syntax(format!("a program name expected, found {}", self.shown())),
        };
        self.i += 1;
        self.eat("IS");
        if self.eat("NEO") {
            self.prog.neo = true;
            self.eat("PROGRAM");
        } else if self.is_any(&["INITIAL", "COMMON", "RECURSIVE"]) {
            return self.unsupported(format!("PROGRAM-ID ... {}", self.tok().up));
        }
        self.expect_dot()?;

        // Comment paragraphs of the identification division are read and dropped.
        const HEADS: [&str; 9] = [
            "AUTHOR",
            "INSTALLATION",
            "DATE-WRITTEN",
            "DATE-COMPILED",
            "SECURITY",
            "REMARKS",
            "ENVIRONMENT",
            "DATA",
            "PROCEDURE",
        ];
        while self.is_any(&HEADS[..6]) {
            self.i += 1;
            while self.tok().kind != Tk::Eof
                && !(self.is_any(&HEADS)
                    && (self.at(1).kind == Tk::Dot || self.is_at(1, "DIVISION")))
            {
                self.i += 1;
            }
        }

        if self.is("ENVIRONMENT") {
            self.i += 1;
            self.expect("DIVISION")?;
            self.expect_dot()?;
            self.environment()?;
        }
        if self.is("DATA") {
            self.i += 1;
            self.expect("DIVISION")?;
            self.expect_dot()?;
            self.data_division()?;
        }
        self.finish_data()?;
        if !self.is("PROCEDURE") {
            return self.syntax(format!(
                "PROCEDURE DIVISION expected, found {}",
                self.shown()
            ));
        }
        self.prog.proc_line = self.line();
        self.i += 1;
        self.expect("DIVISION")?;
        if self.eat("USING") {
            while self.tok().kind == Tk::Word && !self.is("RETURNING") {
                let line = self.line();
                if self.is("BY") {
                    if self.is_at(1, "VALUE") {
                        return self.unsupported("PROCEDURE DIVISION USING BY VALUE");
                    }
                    self.i += 1;
                    self.expect("REFERENCE")?;
                    continue;
                }
                let r = self.item_ref()?;
                let it = &self.prog.items[r.item];
                if it.section != Section::Linkage || it.parent.is_some() || !r.subs.is_empty() {
                    return Err(Diag::syntax(
                        line,
                        format!(
                            "PROCEDURE DIVISION USING needs level-01 or level-77 items of the LINKAGE SECTION, and {} is not one",
                            r.text
                        ),
                    ));
                }
                if it.redefines.is_some() {
                    return Err(Diag::syntax(
                        line,
                        format!(
                            "{} redefines another item and cannot be a parameter",
                            r.text
                        ),
                    ));
                }
                if self.prog.using.contains(&r.item) {
                    return Err(Diag::syntax(
                        line,
                        format!("{} is named twice in PROCEDURE DIVISION USING", r.text),
                    ));
                }
                self.prog.using.push(r.item);
            }
            if self.prog.using.is_empty() {
                return self.syntax("PROCEDURE DIVISION USING needs the name of a parameter");
            }
        }
        if self.is("RETURNING") {
            return self.unsupported("PROCEDURE DIVISION RETURNING");
        }
        self.expect_dot()?;
        self.procedure()?;
        if self.is("END") && self.is_at(1, "PROGRAM") {
            self.i += 2;
            if matches!(self.tok().kind, Tk::Word | Tk::Str) {
                self.i += 1;
            }
            self.expect_dot()?;
        }
        if self.tok().kind != Tk::Eof {
            if self.is_any(&["IDENTIFICATION", "ID"]) {
                return self.unsupported("more than one program in a source file");
            }
            return self.syntax(format!(
                "the end of the program expected, found {}",
                self.shown()
            ));
        }
        Ok(())
    }

    fn environment(&mut self) -> R<()> {
        if self.is("CONFIGURATION") {
            self.i += 1;
            self.expect("SECTION")?;
            self.expect_dot()?;
            loop {
                if self.is_any(&["SOURCE-COMPUTER", "OBJECT-COMPUTER"]) {
                    // Documentation only; read and dropped.
                    self.i += 1;
                    self.expect_dot()?;
                    const NEXT: [&str; 7] = [
                        "SOURCE-COMPUTER",
                        "OBJECT-COMPUTER",
                        "SPECIAL-NAMES",
                        "REPOSITORY",
                        "INPUT-OUTPUT",
                        "DATA",
                        "PROCEDURE",
                    ];
                    while self.tok().kind != Tk::Eof && !self.is_any(&NEXT) {
                        if self.is("DEBUGGING") {
                            return self.unsupported("WITH DEBUGGING MODE");
                        }
                        self.i += 1;
                    }
                } else if self.is_any(&["SPECIAL-NAMES", "REPOSITORY"]) {
                    return self.unsupported(format!("the {} paragraph", self.tok().up));
                } else {
                    break;
                }
            }
        }
        if self.is("INPUT-OUTPUT") {
            self.i += 1;
            self.expect("SECTION")?;
            self.expect_dot()?;
            if self.is("FILE-CONTROL") {
                self.i += 1;
                self.expect_dot()?;
                while self.is("SELECT") {
                    self.select()?;
                }
            }
            if self.is("I-O-CONTROL") {
                return self.unsupported("the I-O-CONTROL paragraph");
            }
        }
        Ok(())
    }

    fn select(&mut self) -> R<()> {
        let line = self.line();
        self.i += 1;
        if self.is("OPTIONAL") {
            return self.unsupported("SELECT OPTIONAL");
        }
        let name = self.word("a file name")?;
        if is_reserved(&name.up) {
            return Err(Diag::syntax(
                line,
                format!("{} is a reserved word and cannot name a file", name.text),
            ));
        }
        self.expect("ASSIGN")?;
        self.eat("TO");
        let assign = match self.tok().kind {
            Tk::Str => Assign::Literal(self.tok().text.clone()),
            Tk::Hex => return self.unsupported("a hexadecimal literal as the name of a file"),
            Tk::Word => Assign::Name(self.tok().text.clone()),
            _ => {
                return self.syntax(format!(
                    "a file assignment expected, found {}",
                    self.shown()
                ))
            }
        };
        self.i += 1;
        let mut f = FileDef {
            line,
            name: name.text.clone(),
            assign,
            line_sequential: false,
            indexed: false,
            random: false,
            key: None,
            alternates: Vec::new(),
            clauses: Vec::new(),
            status: None,
            fd_line: 0,
            fd_clauses: Vec::new(),
            varying: None,
            records: Vec::new(),
            rec_size: 0,
            offset: 0,
        };
        let idx = self.prog.files.len();
        while self.tok().kind != Tk::Dot {
            if self.eat("ORGANIZATION") {
                self.eat("IS");
                if self.eat("INDEXED") {
                    f.indexed = true;
                    f.clauses.push("ORGANIZATION IS INDEXED".to_string());
                    continue;
                }
                if self.eat("LINE") {
                    f.line_sequential = true;
                }
                if !self.eat("SEQUENTIAL") {
                    return self.unsupported(format!(
                        "ORGANIZATION {} (only SEQUENTIAL, LINE SEQUENTIAL and INDEXED)",
                        self.tok().up
                    ));
                }
                f.clauses.push(format!(
                    "ORGANIZATION IS {}SEQUENTIAL",
                    if f.line_sequential { "LINE " } else { "" }
                ));
            } else if self.eat("ACCESS") {
                self.eat("MODE");
                self.eat("IS");
                if self.eat("RANDOM") {
                    f.random = true;
                    f.clauses.push("ACCESS MODE IS RANDOM".to_string());
                    continue;
                }
                if !self.eat("SEQUENTIAL") {
                    return self.unsupported(format!(
                        "ACCESS MODE {} (only SEQUENTIAL and RANDOM)",
                        self.tok().up
                    ));
                }
                f.clauses.push("ACCESS MODE IS SEQUENTIAL".to_string());
            } else if (self.is("RECORD") && (self.is_at(1, "KEY") || self.is_at(1, "IS")))
                || self.is("ALTERNATE")
            {
                let alternate = self.eat("ALTERNATE");
                if alternate && !self.is("RECORD") {
                    return self.syntax(format!(
                        "RECORD KEY expected after ALTERNATE, not {}",
                        self.shown()
                    ));
                }
                self.i += 1;
                self.eat("KEY");
                self.eat("IS");
                let l = self.line();
                let n = self.word("the RECORD KEY item")?;
                let mut quals = Vec::new();
                while self.is_any(&["OF", "IN"]) {
                    self.i += 1;
                    quals.push(self.word("a qualifying name")?.text);
                }
                if alternate && (self.is("WITH") || self.is("DUPLICATES")) {
                    return self.unsupported(
                        "ALTERNATE RECORD KEY WITH DUPLICATES (only a key that names one record)",
                    );
                }
                if alternate && self.is("PASSWORD") {
                    return self.unsupported("the PASSWORD clause of SELECT");
                }
                let mut written = format!(
                    "{}RECORD KEY IS {}",
                    if alternate { "ALTERNATE " } else { "" },
                    n.text
                );
                for q in &quals {
                    written.push_str(&format!(" OF {}", q));
                }
                f.clauses.push(written);
                self.key_names.push((idx, n.text, quals, l, alternate));
            } else if self.is("STATUS") || (self.is("FILE") && self.is_at(1, "STATUS")) {
                self.eat("FILE");
                self.i += 1;
                self.eat("IS");
                let l = self.line();
                let n = self.word("the FILE STATUS item")?;
                self.status_names.push((idx, n.text, l));
            } else if self.tok().kind == Tk::Word {
                return self.unsupported(format!("the {} clause of SELECT", self.tok().up));
            } else {
                return self.syntax(format!("unexpected {} in SELECT", self.shown()));
            }
        }
        self.expect_dot()?;
        let has_key = self.key_names.iter().any(|k| k.0 == idx && !k.4);
        let has_alternate = self.key_names.iter().any(|k| k.0 == idx && k.4);
        if self.key_names.iter().filter(|k| k.0 == idx && !k.4).count() > 1 {
            return Err(Diag::syntax(
                line,
                format!("{} has more than one RECORD KEY clause", name.text),
            ));
        }
        if has_alternate && !has_key {
            return Err(Diag::syntax(
                line,
                format!(
                    "{} has an ALTERNATE RECORD KEY and no RECORD KEY",
                    name.text
                ),
            ));
        }
        if f.indexed && !has_key {
            return Err(Diag::syntax(
                line,
                format!(
                    "{} is ORGANIZATION INDEXED and has no RECORD KEY",
                    name.text
                ),
            ));
        }
        if !f.indexed && (has_key || f.random) {
            return Err(Diag::syntax(
                line,
                format!(
                    "{} has a RECORD KEY or ACCESS MODE RANDOM, which need ORGANIZATION INDEXED",
                    name.text
                ),
            ));
        }
        if self.file_names.insert(name.up.clone(), idx).is_some() {
            return Err(Diag::syntax(
                line,
                format!("file {} is selected twice", name.text),
            ));
        }
        self.prog.files.push(f);
        Ok(())
    }

    fn data_division(&mut self) -> R<()> {
        loop {
            if self.is("FILE") && self.is_at(1, "SECTION") {
                self.i += 2;
                self.expect_dot()?;
                while self.is_any(&["FD", "SD"]) {
                    if self.is("SD") {
                        return self.unsupported("SD (sort files)");
                    }
                    self.fd()?;
                }
            } else if self.is("WORKING-STORAGE") {
                self.i += 1;
                self.expect("SECTION")?;
                self.expect_dot()?;
                self.prog.has_working = true;
                self.entries(Section::Working)?;
            } else if self.is("LINKAGE") && self.is_at(1, "SECTION") {
                self.i += 2;
                self.expect_dot()?;
                self.prog.has_linkage = true;
                self.entries(Section::Linkage)?;
            } else if self.is_any(&["LOCAL-STORAGE", "REPORT", "SCREEN", "COMMUNICATION"])
                && self.is_at(1, "SECTION")
            {
                return self.unsupported(format!("the {} SECTION", self.tok().up));
            } else {
                return Ok(());
            }
        }
    }

    fn fd(&mut self) -> R<()> {
        let line = self.line();
        self.i += 1;
        let name = self.word("a file name")?;
        let idx = match self.file_names.get(&name.up) {
            Some(&i) => i,
            None => {
                return Err(Diag::syntax(
                    line,
                    format!("FD {} has no SELECT", name.text),
                ))
            }
        };
        if self.prog.files[idx].fd_line != 0 {
            return Err(Diag::syntax(
                line,
                format!("FD {} appears twice", name.text),
            ));
        }
        let mut clauses: Vec<String> = Vec::new();
        while self.tok().kind != Tk::Dot {
            let start = self.i;
            if self.is("RECORD")
                && (self.is_at(1, "VARYING") || (self.is_at(1, "IS") && self.is_at(2, "VARYING")))
            {
                // RECORD IS VARYING IN SIZE FROM least TO most CHARACTERS
                // DEPENDING ON item.
                let cl = self.line();
                self.i += 1;
                self.eat("IS");
                self.i += 1;
                self.eat("IN");
                self.eat("SIZE");
                let number = |p: &mut Self| -> R<usize> {
                    if p.tok().kind != Tk::Num || p.tok().text.contains('.') {
                        return p.syntax("RECORD IS VARYING needs whole numbers of characters");
                    }
                    let n = p.tok().text.parse().map_err(|_| {
                        Diag::syntax(cl, "the number in RECORD IS VARYING is too large")
                    })?;
                    p.i += 1;
                    Ok(n)
                };
                let least = if self.eat("FROM") {
                    Some(number(self)?)
                } else {
                    None
                };
                let most = if self.eat("TO") {
                    Some(number(self)?)
                } else {
                    None
                };
                self.eat("CHARACTERS");
                if !self.eat("DEPENDING") {
                    return Err(Diag::unsupported(
                        cl,
                        "RECORD IS VARYING without DEPENDING ON (records as long as their descriptions, or as a table in them)",
                    ));
                }
                self.eat("ON");
                let item = self.word("the item RECORD IS VARYING depends on")?;
                let mut quals = Vec::new();
                while self.is_any(&["OF", "IN"]) {
                    self.i += 1;
                    quals.push(self.word("a qualifying name")?.text);
                }
                if self.varying_names.iter().any(|v| v.0 == idx) {
                    return Err(Diag::syntax(cl, "RECORD IS VARYING appears twice"));
                }
                self.varying_names
                    .push((idx, least, most, item.text, quals, cl));
            } else if self.eat("RECORD") {
                self.eat("CONTAINS");
                if self.tok().kind != Tk::Num || self.is_at(1, "TO") {
                    return self.unsupported("RECORD CONTAINS n TO m CHARACTERS (records of varying length are read as RECORD IS VARYING ... DEPENDING ON)");
                }
                self.i += 1;
                self.eat("CHARACTERS");
            } else if self.eat("BLOCK") {
                self.eat("CONTAINS");
                if self.tok().kind != Tk::Num || self.is_at(1, "TO") {
                    return self.syntax("BLOCK CONTAINS needs a number");
                }
                self.i += 1;
                self.eat_any(&["RECORDS", "CHARACTERS"]);
            } else if self.eat("LABEL") {
                self.eat_any(&["RECORD", "RECORDS"]);
                self.eat_any(&["IS", "ARE"]);
                if !self.eat_any(&["STANDARD", "OMITTED"]) {
                    return self.unsupported("LABEL RECORDS other than STANDARD or OMITTED");
                }
            } else if self.eat("RECORDING") {
                self.eat("MODE");
                self.eat("IS");
                if self.eat("V") {
                    // Read with RECORD IS VARYING, which says the same.
                    self.mode_v.push((idx, self.line()));
                } else if !self.eat("F") {
                    return self.unsupported(format!(
                        "RECORDING MODE {} (only F, and V with RECORD IS VARYING)",
                        self.tok().up
                    ));
                }
            } else if self.eat("DATA") {
                self.eat_any(&["RECORD", "RECORDS"]);
                self.eat_any(&["IS", "ARE"]);
                while self.tok().kind == Tk::Word
                    && !self.is_any(&["RECORD", "BLOCK", "LABEL", "RECORDING", "DATA"])
                {
                    self.i += 1;
                }
            } else if self.tok().kind == Tk::Word {
                return self.unsupported(format!("the {} clause of FD", self.tok().up));
            } else {
                return self.syntax(format!("unexpected {} in FD", self.shown()));
            }
            let text: Vec<String> = self.t[start..self.i]
                .iter()
                .map(|t| t.text.to_ascii_uppercase())
                .collect();
            clauses.push(text.join(" "));
        }
        self.expect_dot()?;
        self.prog.files[idx].fd_line = line;
        self.prog.files[idx].fd_clauses = clauses;
        self.entries(Section::File(idx))?;
        if self.prog.files[idx].records.is_empty() {
            return Err(Diag::syntax(
                line,
                format!("FD {} has no record", name.text),
            ));
        }
        Ok(())
    }

    fn literal(&mut self) -> R<Lit> {
        let neg = if self.tok().kind == Tk::Op
            && (self.tok().text == "-" || self.tok().text == "+")
            && self.at(1).kind == Tk::Num
        {
            let s = self.tok().text.clone();
            self.i += 1;
            s
        } else {
            String::new()
        };
        let t = self.tok().clone();
        match t.kind {
            Tk::Num => {
                self.i += 1;
                let text = format!("{}{}", neg, t.text);
                match Dec::parse(&text) {
                    Some(val) => Ok(Lit::Num(NumLit { text, val })),
                    None => Err(Diag::syntax(
                        t.line,
                        format!("'{}' is not a numeric literal", text),
                    )),
                }
            }
            Tk::Str => {
                self.i += 1;
                if t.text.is_empty() {
                    return Err(Diag::syntax(t.line, "an empty literal"));
                }
                Ok(Lit::Str(t.text.into()))
            }
            Tk::Hex => {
                self.i += 1;
                Ok(Lit::Str(Text::hex(&t.text)))
            }
            Tk::Word => match self.figurative()? {
                Some(f) => Ok(Lit::Fig(f)),
                None => self.syntax(format!("a literal expected, found {}", self.shown())),
            },
            _ => self.syntax(format!("a literal expected, found {}", self.shown())),
        }
    }

    fn figurative(&mut self) -> R<Option<Fig>> {
        let f = match self.tok().up.as_str() {
            _ if self.tok().kind != Tk::Word => return Ok(None),
            "ZERO" | "ZEROS" | "ZEROES" => Fig::Zero,
            "SPACE" | "SPACES" => Fig::Space,
            "HIGH-VALUE" | "HIGH-VALUES" => Fig::High,
            "LOW-VALUE" | "LOW-VALUES" => Fig::Low,
            "QUOTE" | "QUOTES" => Fig::Quote,
            "ALL" => {
                if !matches!(self.at(1).kind, Tk::Str | Tk::Hex) || self.at(1).text.is_empty() {
                    self.i += 1;
                    return match self.figurative()? {
                        Some(f) => Ok(Some(f)),
                        None => self.syntax("ALL needs a literal"),
                    };
                }
                self.i += 1;
                if self.tok().kind == Tk::Hex {
                    Fig::All(Text::hex(&self.tok().text))
                } else {
                    Fig::All(self.tok().text.clone().into())
                }
            }
            "NULL" | "NULLS" => return self.unsupported("NULL"),
            _ => return Ok(None),
        };
        self.i += 1;
        Ok(Some(f))
    }

    fn entries(&mut self, section: Section) -> R<()> {
        // The open groups: (level, item).
        let mut stack: Vec<(u32, ItemId)> = Vec::new();
        let mut last: Option<ItemId> = None;
        loop {
            if self.is_any(&["REPLACE", "EXEC"]) {
                return self.unsupported(format!("{} in the DATA DIVISION", self.tok().up));
            }
            if self.tok().kind != Tk::Num {
                return Ok(());
            }
            let line = self.line();
            let level: u32 = match self.tok().text.parse() {
                Ok(l) => l,
                Err(_) => {
                    return self.syntax(format!("'{}' is not a level number", self.tok().text))
                }
            };
            self.i += 1;
            if level == 88 {
                let parent = match last {
                    Some(p) => p,
                    None => {
                        return Err(Diag::syntax(
                            line,
                            "a level-88 entry needs an item before it",
                        ))
                    }
                };
                let name = self.word("a condition name")?;
                if is_reserved(&name.up) {
                    return Err(Diag::syntax(
                        line,
                        format!(
                            "{} is a reserved word and cannot name a condition",
                            name.text
                        ),
                    ));
                }
                if !self.eat_any(&["VALUE", "VALUES"]) {
                    return self.syntax("a level-88 entry needs VALUE");
                }
                self.eat_any(&["IS", "ARE"]);
                let mut values = Vec::new();
                while self.tok().kind != Tk::Dot {
                    let lo = self.literal()?;
                    let hi = if self.eat_any(&["THRU", "THROUGH"]) {
                        Some(self.literal()?)
                    } else {
                        None
                    };
                    values.push((lo, hi));
                }
                if values.is_empty() {
                    return self.syntax("a level-88 entry needs a value");
                }
                self.expect_dot()?;
                let cid = self.prog.conds.len();
                self.prog.conds.push(Cond88 {
                    line,
                    name: name.text.clone(),
                    parent,
                    values,
                });
                self.prog.items[parent].conds.push(cid);
                self.cond_names.entry(name.up).or_default().push(cid);
                continue;
            }
            if level == 66 {
                return Err(Diag::unsupported(line, "level 66 (RENAMES)"));
            }
            if !((1..=49).contains(&level) || level == 77) {
                return Err(Diag::syntax(
                    line,
                    format!("{} is not a level number", level),
                ));
            }
            let is_root = level == 1 || level == 77;
            const CLAUSES: [&str; 22] = [
                "PIC",
                "PICTURE",
                "USAGE",
                "VALUE",
                "VALUES",
                "OCCURS",
                "REDEFINES",
                "DISPLAY",
                "COMP-3",
                "COMPUTATIONAL-3",
                "PACKED-DECIMAL",
                "COMP",
                "BINARY",
                "SIGN",
                "JUSTIFIED",
                "JUST",
                "BLANK",
                "SYNCHRONIZED",
                "SYNC",
                "EXTERNAL",
                "GLOBAL",
                "INDEXED",
            ];
            let name = if self.tok().kind == Tk::Word && !self.is_any(&CLAUSES) {
                let t = self.tok().text.clone();
                if is_reserved(&self.tok().up) && self.tok().up != "FILLER" {
                    return self.syntax(format!(
                        "{} is a reserved word and cannot name a data item",
                        t
                    ));
                }
                self.i += 1;
                t
            } else {
                "FILLER".to_string()
            };
            while let Some(&(l, _)) = stack.last() {
                if is_root || l >= level {
                    stack.pop();
                } else {
                    break;
                }
            }
            if is_root {
                stack.clear();
            }
            let parent = stack.last().map(|&(_, id)| id);
            if !is_root && parent.is_none() {
                return Err(Diag::syntax(
                    line,
                    format!("level {:02} {} is not inside a level-01 item", level, name),
                ));
            }
            let mut it = Item {
                line,
                level,
                name: name.clone(),
                parent,
                children: Vec::new(),
                pic: None,
                usage: Usage::Display,
                usage_text: None,
                occurs: None,
                depending: None,
                redefines: None,
                discriminator: None,
                value: None,
                conds: Vec::new(),
                untrusted: false,
                range: None,
                section,
                kind: Kind::Group,
                offset: 0,
                size: 0,
                generated: false,
                edit: None,
            };
            let id = self.prog.items.len();
            while self.tok().kind != Tk::Dot {
                let cl = self.line();
                if self.eat_any(&["PIC", "PICTURE"]) {
                    self.eat("IS");
                    if self.tok().kind != Tk::Pic {
                        return self.syntax("a PICTURE string expected");
                    }
                    it.pic = Some(self.tok().up.clone());
                    self.i += 1;
                } else if self.is_any(&[
                    "USAGE",
                    "DISPLAY",
                    "COMP-3",
                    "COMPUTATIONAL-3",
                    "PACKED-DECIMAL",
                    "COMP",
                    "COMPUTATIONAL",
                    "BINARY",
                    "COMP-4",
                    "COMPUTATIONAL-4",
                ]) {
                    if self.eat("USAGE") {
                        self.eat("IS");
                    }
                    let u = self.tok().up.clone();
                    it.usage = match u.as_str() {
                        "DISPLAY" => Usage::Display,
                        "COMP-3" | "COMPUTATIONAL-3" | "PACKED-DECIMAL" => Usage::Comp3,
                        "COMP" | "COMPUTATIONAL" | "BINARY" | "COMP-4" | "COMPUTATIONAL-4" => {
                            Usage::Binary
                        }
                        _ => {
                            return self.unsupported(format!(
                                "USAGE {} (only DISPLAY, COMP-3 and BINARY)",
                                u
                            ))
                        }
                    };
                    it.usage_text = Some(u);
                    self.i += 1;
                } else if self.is_any(&[
                    "COMP-1",
                    "COMP-2",
                    "COMP-5",
                    "COMPUTATIONAL-1",
                    "COMPUTATIONAL-2",
                    "COMPUTATIONAL-5",
                    "INDEX",
                    "POINTER",
                    "NATIONAL",
                    "DISPLAY-1",
                ]) {
                    return self.unsupported(format!(
                        "USAGE {} (only DISPLAY, COMP-3 and BINARY)",
                        self.tok().up
                    ));
                } else if self.eat_any(&["VALUE", "VALUES"]) {
                    self.eat_any(&["IS", "ARE"]);
                    it.value = Some(self.literal()?);
                } else if self.eat("OCCURS") {
                    if self.tok().kind != Tk::Num || self.tok().text.contains('.') {
                        return self.syntax("OCCURS needs a whole number");
                    }
                    let n: u32 = self
                        .tok()
                        .text
                        .parse()
                        .map_err(|_| Diag::syntax(cl, "OCCURS count is too large"))?;
                    self.i += 1;
                    // OCCURS least TO most TIMES DEPENDING ON object:
                    // "If integer-1 is omitted, a value of 1 is assumed
                    // and the keyword TO must also be omitted."
                    let mut least = None;
                    let mut n = n;
                    if self.eat("TO") {
                        if self.is("UNBOUNDED") {
                            return self.unsupported("OCCURS ... UNBOUNDED");
                        }
                        if self.tok().kind != Tk::Num || self.tok().text.contains('.') {
                            return self.syntax("OCCURS ... TO needs a whole number");
                        }
                        least = Some(n);
                        n = self
                            .tok()
                            .text
                            .parse()
                            .map_err(|_| Diag::syntax(cl, "OCCURS count is too large"))?;
                        self.i += 1;
                    }
                    self.eat("TIMES");
                    if self.eat("DEPENDING") {
                        self.eat("ON");
                        let object = self.word("the object of OCCURS DEPENDING ON")?;
                        let mut quals = Vec::new();
                        while self.is_any(&["OF", "IN"]) {
                            self.i += 1;
                            quals.push(self.word("a qualifying name")?.text);
                        }
                        let least = least.unwrap_or(1);
                        if least >= n {
                            // "integer-2 must be greater than integer-1."
                            return Err(Diag::syntax(
                                cl,
                                format!(
                                    "OCCURS {} TO {}: the least occurrences must be fewer than the most",
                                    least, n
                                ),
                            ));
                        }
                        self.odo_names.push((id, least, object.text, quals, cl));
                    } else if least.is_some() {
                        return Err(Diag::syntax(cl, "OCCURS ... TO ... needs DEPENDING ON"));
                    }
                    if self.is_any(&["INDEXED", "ASCENDING", "DESCENDING"]) {
                        return self.unsupported(format!("OCCURS ... {}", self.tok().up));
                    }
                    if n == 0 {
                        return Err(Diag::syntax(cl, "OCCURS 0"));
                    }
                    if is_root {
                        return Err(Diag::syntax(cl, "OCCURS is not allowed at level 01 or 77"));
                    }
                    it.occurs = Some(n);
                } else if self.eat("REDEFINES") {
                    let target = self.word("the redefined item")?;
                    let found = self.names.get(&target.up).and_then(|c| {
                        c.iter()
                            .rev()
                            .find(|&&o| {
                                self.prog.items[o].parent == parent
                                    && self.prog.items[o].level == level
                            })
                            .copied()
                    });
                    let found = match found {
                        Some(f) if is_root && self.prog.items[f].section != section => None,
                        f => f,
                    };
                    match found {
                        Some(f) => {
                            if self.prog.items[f].redefines.is_some() {
                                return Err(Diag::unsupported(cl, "REDEFINES of an item that itself redefines (name the first item)"));
                            }
                            it.redefines = Some(f)
                        }
                        None => {
                            return Err(Diag::syntax(
                                cl,
                                format!(
                                    "{} is not an earlier item of level {:02} in the same group",
                                    target.text, level
                                ),
                            ))
                        }
                    }
                    if self.eat("DISCRIMINATED") {
                        self.eat("BY");
                        let d = self.word("the discriminating item")?;
                        self.disc_names.push((id, d.text, cl));
                    }
                } else if self.eat("UNTRUSTED") {
                    if level != 1 {
                        return Err(Diag::syntax(cl, "UNTRUSTED belongs on a level-01 record"));
                    }
                    it.untrusted = true;
                } else if self.eat("RANGE") {
                    let lo = self.literal()?;
                    if !self.eat_any(&["THRU", "THROUGH"]) {
                        return self.syntax("RANGE low THRU high expected");
                    }
                    let hi = self.literal()?;
                    match (lo, hi) {
                        (Lit::Num(lo), Lit::Num(hi)) => {
                            if lo.val.cmp(&hi.val) == std::cmp::Ordering::Greater {
                                return Err(Diag::syntax(
                                    cl,
                                    "RANGE: the low value is above the high value",
                                ));
                            }
                            it.range = Some((lo, hi))
                        }
                        _ => return Err(Diag::syntax(cl, "RANGE needs numeric literals")),
                    }
                } else if self.tok().kind == Tk::Word {
                    return self.unsupported(format!(
                        "the {} clause of a data description",
                        self.tok().up
                    ));
                } else {
                    return self
                        .syntax(format!("unexpected {} in a data description", self.shown()));
                }
            }
            self.expect_dot()?;
            if let Some(p) = parent {
                self.prog.items[p].children.push(id);
            } else {
                match section {
                    Section::Working => self.prog.working.push(id),
                    Section::Linkage => self.prog.linkage.push(id),
                    Section::File(f) => {
                        if level != 1 {
                            return Err(Diag::syntax(line, "a record of a file must be level 01"));
                        }
                        self.prog.files[f].records.push(id)
                    }
                }
            }
            self.names
                .entry(name.to_ascii_uppercase())
                .or_default()
                .push(id);
            self.prog.items.push(it);
            stack.push((level, id));
            last = Some(id);
        }
    }

    /// Types, layout and the cross-references that need the whole division.
    fn finish_data(&mut self) -> R<()> {
        let n = self.prog.items.len();
        for id in 0..n {
            let (line, name) = (self.prog.items[id].line, self.prog.items[id].name.clone());
            // USAGE on a group reaches the items under it.
            if let Some(p) = self.prog.items[id].parent {
                if self.prog.items[id].usage_text.is_none() {
                    self.prog.items[id].usage = self.prog.items[p].usage;
                }
            }
            let group = !self.prog.items[id].children.is_empty();
            let kind = match (&self.prog.items[id].pic, group) {
                (Some(_), true) => {
                    return Err(Diag::syntax(
                        line,
                        format!("{} has both a PICTURE and items under it", name),
                    ))
                }
                (None, true) => Kind::Group,
                (None, false) => {
                    return Err(Diag::syntax(
                        line,
                        format!("{} has neither a PICTURE nor items under it", name),
                    ))
                }
                (Some(p), false) => {
                    let (kind, edit) = parse_pic(p, line)?;
                    self.prog.items[id].edit = edit.map(Box::new);
                    kind
                }
            };
            let it = &mut self.prog.items[id];
            if matches!(kind, Kind::Edited { .. }) && it.usage != Usage::Display {
                // "USAGE DISPLAY or NATIONAL must be specified or implied."
                return Err(Diag::syntax(
                    line,
                    format!(
                        "{} is numeric-edited (PIC {}) and can only be USAGE DISPLAY",
                        name,
                        it.pic.clone().unwrap_or_default()
                    ),
                ));
            }
            if kind == Kind::Alnum && it.usage != Usage::Display {
                if let Some(u) = &it.usage_text {
                    return Err(Diag::syntax(
                        line,
                        format!("{} is alphanumeric and cannot be {}", name, u),
                    ));
                }
                if it.usage == Usage::Binary {
                    // COMP-3 on a group leaves its alphanumeric items as
                    // they are; GnuCOBOL does not take that of BINARY.
                    return Err(Diag::unsupported(
                        line,
                        format!("the alphanumeric item {} in a group that is BINARY", name),
                    ));
                }
                it.usage = Usage::Display;
            }
            it.kind = kind;
            if it.range.is_some() && !it.is_num() {
                return Err(Diag::syntax(
                    line,
                    format!("RANGE on {}, which is not a numeric item", name),
                ));
            }
            if let Some(v) = it.value.clone() {
                if it.section == Section::Linkage {
                    return Err(Diag::syntax(
                        line,
                        format!(
                            "{} is in the LINKAGE SECTION, which is storage of the caller: it cannot have a VALUE",
                            name
                        ),
                    ));
                }
                if it.section != Section::Working {
                    return Err(Diag::unsupported(line, "VALUE in the FILE SECTION"));
                }
                let ok = match (&it.kind, &v) {
                    (Kind::Group, _) => {
                        return Err(Diag::unsupported(line, "VALUE on a group item"))
                    }
                    (Kind::Num { .. }, Lit::Num(_)) | (Kind::Num { .. }, Lit::Fig(Fig::Zero)) => {
                        true
                    }
                    (Kind::Alnum, Lit::Str(_)) | (Kind::Alnum, Lit::Fig(_)) => true,
                    // "any associated VALUE clause must specify an
                    // alphanumeric literal or a figurative constant. The
                    // value is assigned without editing."
                    (Kind::Edited { .. }, Lit::Str(_)) | (Kind::Edited { .. }, Lit::Fig(_)) => true,
                    _ => false,
                };
                if !ok {
                    return Err(Diag::syntax(
                        line,
                        format!("the VALUE of {} does not fit its PICTURE", name),
                    ));
                }
                if let (
                    Kind::Num {
                        digits,
                        scale,
                        signed,
                    },
                    Lit::Num(nl),
                ) = (&it.kind, &v)
                {
                    let (scaled, inexact) = nl.val.to_scale(*scale, Round::Truncation);
                    let too_big = scaled.abs().cmp(&crate::num::BigInt::pow10(*digits))
                        != std::cmp::Ordering::Less;
                    if inexact || too_big || (nl.val.is_neg() && !*signed) {
                        return Err(Diag::syntax(
                            line,
                            format!(
                                "the VALUE {} does not fit {} (PIC {})",
                                nl.text,
                                name,
                                it.pic.clone().unwrap_or_default()
                            ),
                        ));
                    }
                }
            }
        }
        for id in 0..n {
            if self.prog.items[id].value.is_some()
                && self.prog.in_redefinition(id)
                && self.redefining(id)
            {
                return Err(Diag::syntax(
                    self.prog.items[id].line,
                    "VALUE inside a REDEFINES",
                ));
            }
        }

        // Layout: file records first, then working storage.
        let mut cursor = 0usize;
        for f in 0..self.prog.files.len() {
            if self.prog.files[f].fd_line == 0 {
                return Err(Diag::syntax(
                    self.prog.files[f].line,
                    format!("file {} has no FD", self.prog.files[f].name),
                ));
            }
            let recs = self.prog.files[f].records.clone();
            let mut size = 0usize;
            for (k, &r) in recs.iter().enumerate() {
                self.layout(r, cursor)?;
                let s = self.prog.items[r].size;
                if k > 0 && s != size {
                    return Err(Diag::unsupported(
                        self.prog.items[r].line,
                        format!(
                            "records of different lengths under one FD ({} and {} bytes)",
                            size, s
                        ),
                    ));
                }
                size = s;
            }
            for c in self.prog.files[f].fd_clauses.clone() {
                if c.contains(" VARYING ") {
                    continue;
                }
                if let Some(rest) = c.strip_prefix("RECORD ") {
                    let num: Option<usize> = rest.split(' ').find_map(|w| w.parse().ok());
                    if num != Some(size) {
                        return Err(Diag::syntax(
                            self.prog.files[f].fd_line,
                            format!("{}, but the record is {} bytes", c, size),
                        ));
                    }
                }
            }
            self.prog.files[f].offset = cursor;
            self.prog.files[f].rec_size = size;
            cursor += size;
        }
        let mut roots = self.prog.working.clone();
        roots.extend(self.prog.linkage.iter().copied());
        for &r in &roots {
            if let Some(t) = self.prog.items[r].redefines {
                let off = self.prog.items[t].offset;
                self.layout(r, off)?;
                if self.prog.items[r].total() > self.prog.items[t].total() {
                    return Err(Diag::unsupported(
                        self.prog.items[r].line,
                        "a REDEFINES larger than the item it redefines",
                    ));
                }
            } else {
                self.layout(r, cursor)?;
                cursor += self.prog.items[r].total();
            }
        }
        // RETURN-CODE, which every program has: PIC S9(4) BINARY, as the
        // Language Reference describes it.
        let rc = self.prog.items.len();
        self.prog.items.push(Item {
            line: 0,
            level: 77,
            name: "RETURN-CODE".into(),
            parent: None,
            children: Vec::new(),
            pic: Some("S9(4)".into()),
            usage: Usage::Binary,
            usage_text: None,
            occurs: None,
            depending: None,
            redefines: None,
            discriminator: None,
            value: None,
            conds: Vec::new(),
            untrusted: false,
            range: None,
            section: Section::Working,
            kind: Kind::Num {
                digits: 4,
                scale: 0,
                signed: true,
            },
            offset: cursor,
            size: 2,
            generated: true,
            edit: None,
        });
        cursor += 2;
        self.names.entry("RETURN-CODE".into()).or_default().push(rc);
        self.prog.return_code = Some(rc);
        // What FUNCTION CURRENT-DATE gives, in a program that names it:
        // 21 characters. It has no name a program could write.
        if self.t.iter().any(|t| t.up == "CURRENT-DATE") {
            let cd = self.prog.items.len();
            self.prog.items.push(Item {
                line: 0,
                level: 77,
                name: "FUNCTION CURRENT-DATE".into(),
                parent: None,
                children: Vec::new(),
                pic: Some("X(21)".into()),
                usage: Usage::Display,
                usage_text: None,
                occurs: None,
                depending: None,
                redefines: None,
                discriminator: None,
                value: None,
                conds: Vec::new(),
                untrusted: false,
                range: None,
                section: Section::Working,
                kind: Kind::Alnum,
                offset: cursor,
                size: 21,
                generated: true,
                edit: None,
            });
            cursor += 21;
            self.prog.current_date = Some(cd);
        }
        self.prog.storage = cursor;

        for (f, name, line) in std::mem::take(&mut self.status_names) {
            let id = match self.lookup(&name, &[], line)? {
                Found::Item(id) => id,
                Found::Cond(_) => {
                    return Err(Diag::syntax(
                        line,
                        format!("{} is a condition name, not a FILE STATUS item", name),
                    ))
                }
            };
            let it = &self.prog.items[id];
            let two = match it.kind {
                Kind::Alnum => it.size == 2,
                // Two characters under one name, each with its own too.
                Kind::Group => {
                    it.size == 2
                        && self
                            .prog
                            .validate_set(id)
                            .iter()
                            .all(|&c| self.prog.items[c].usage == Usage::Display)
                }
                Kind::Num {
                    digits: 2,
                    scale: 0,
                    signed: false,
                } => it.usage == Usage::Display,
                _ => false,
            };
            if !two || !self.prog.dims(id).is_empty() || it.section != Section::Working {
                return Err(Diag::syntax(
                    line,
                    format!(
                        "the FILE STATUS item {} must be a two-character item of WORKING-STORAGE",
                        name
                    ),
                ));
            }
            self.prog.files[f].status = Some(Ref {
                item: id,
                text: name,
                quals: Vec::new(),
                subs: Vec::new(),
                line,
                refmod: None,
                part: None,
            });
        }
        // The RECORD KEY of each file before its ALTERNATE RECORD KEYs,
        // which are held against it.
        let mut key_names = std::mem::take(&mut self.key_names);
        key_names.sort_by_key(|k| k.4);
        for (f, name, quals, line, alternate) in key_names {
            let clause = if alternate {
                "ALTERNATE RECORD KEY"
            } else {
                "RECORD KEY"
            };
            let id = match self.lookup(&name, &quals, line)? {
                Found::Item(id) => id,
                Found::Cond(_) => {
                    return Err(Diag::syntax(
                        line,
                        format!("{} is a condition name, not a {} item", name, clause),
                    ))
                }
            };
            let it = &self.prog.items[id];
            // The key is taken as characters, whatever it is described
            // as: only an item that is characters can be one here.
            let characters = it.kind == Kind::Group || it.usage == Usage::Display;
            if it.section != Section::File(f)
                || !self.prog.dims(id).is_empty()
                || !characters
                || self.prog.in_redefinition(id)
            {
                return Err(Diag::syntax(
                    line,
                    format!(
                        "the {} {} must be an item of a record of {}, of USAGE DISPLAY, not in a table and not redefined",
                        clause, name, self.prog.files[f].name
                    ),
                ));
            }
            if self.prog.files[f].records.len() > 1 {
                return Err(Diag::unsupported(
                    line,
                    format!(
                        "more than one record description for the indexed file {}",
                        self.prog.files[f].name
                    ),
                ));
            }
            let key = Ref {
                item: id,
                text: name,
                quals,
                subs: Vec::new(),
                line,
                refmod: None,
                part: None,
            };
            if !alternate {
                self.prog.files[f].key = Some(key);
                continue;
            }
            // "The leftmost character position of data-name-3 must not be
            // the same as the leftmost character position of the prime
            // record key, or of another alternate record key."
            let at = self.prog.items[id].offset;
            let fd = &self.prog.files[f];
            let same = fd
                .key
                .iter()
                .chain(&fd.alternates)
                .find(|k| self.prog.items[k.item].offset == at);
            if let Some(k) = same {
                return Err(Diag::syntax(
                    line,
                    format!(
                        "the ALTERNATE RECORD KEY {} begins at the same character of the record as the key {}",
                        key.text, k.text
                    ),
                ));
            }
            self.prog.files[f].alternates.push(key);
        }
        for (id, name, line) in std::mem::take(&mut self.disc_names) {
            let d = match self.lookup(&name, &[], line)? {
                Found::Item(d) => d,
                Found::Cond(_) => {
                    return Err(Diag::syntax(
                        line,
                        format!(
                            "{} is a condition name; DISCRIMINATED BY needs the item",
                            name
                        ),
                    ))
                }
            };
            let target = self.prog.items[id]
                .redefines
                .expect("only set with REDEFINES");
            let inside = |a: ItemId| a == d || self.prog.descendants(a).contains(&d);
            if inside(id)
                || inside(target)
                || !self.prog.items[d].children.is_empty()
                || !self.prog.dims(d).is_empty()
            {
                return Err(Diag::syntax(
                    line,
                    format!("the discriminator {} must be an elementary item outside the redefined storage, and not in a table", name),
                ));
            }
            self.prog.items[id].discriminator = Some(d);
        }
        for (id, least, name, quals, line) in std::mem::take(&mut self.odo_names) {
            self.depending(id, least, name, quals, line)?;
        }
        for (f, least, most, name, quals, line) in std::mem::take(&mut self.varying_names) {
            self.varying(f, least, most, name, quals, line)?;
        }
        for (f, line) in std::mem::take(&mut self.mode_v) {
            if self.prog.files[f].varying.is_none() {
                return Err(Diag::unsupported(
                    line,
                    "RECORDING MODE V without RECORD IS VARYING ... DEPENDING ON",
                ));
            }
        }
        Ok(())
    }

    /// RECORD IS VARYING, once the whole division is read: a sequential
    /// file whose records are as long as an item says when they are
    /// written. "data-name-1 must be an elementary unsigned integer."
    fn varying(
        &mut self,
        f: usize,
        least: Option<usize>,
        most: Option<usize>,
        name: String,
        quals: Vec<String>,
        line: Line,
    ) -> R<()> {
        let fd = &self.prog.files[f];
        if fd.line_sequential || fd.indexed {
            return Err(Diag::unsupported(
                line,
                format!(
                    "RECORD IS VARYING for {}, which is not ORGANIZATION SEQUENTIAL",
                    fd.name
                ),
            ));
        }
        let size = fd.rec_size;
        // "If integer-7 is not specified, the maximum number of bytes ...
        // is equal to the greatest number of bytes described for a record
        // in that file", and so for the least.
        let (min, max) = (least.unwrap_or(size), most.unwrap_or(size));
        if max != size {
            return Err(Diag::syntax(
                line,
                format!(
                    "RECORD IS VARYING ... TO {}, but the record is {} bytes",
                    max, size
                ),
            ));
        }
        if min == 0 || min > max {
            return Err(Diag::syntax(
                line,
                format!(
                    "RECORD IS VARYING FROM {} TO {}: the least must be 1 or more and not above the most",
                    min, max
                ),
            ));
        }
        let item = match self.lookup(&name, &quals, line)? {
            Found::Item(i) => i,
            Found::Cond(_) => {
                return Err(Diag::syntax(
                    line,
                    format!(
                        "{} is a condition name; RECORD IS VARYING needs the item",
                        name
                    ),
                ))
            }
        };
        let it = &self.prog.items[item];
        let unsigned_integer = matches!(
            it.kind,
            Kind::Num {
                scale: 0,
                signed: false,
                ..
            }
        );
        if !unsigned_integer
            || !self.prog.dims(item).is_empty()
            || matches!(it.section, Section::File(_))
            || Some(item) == self.prog.return_code
        {
            return Err(Diag::syntax(
                line,
                format!(
                    "{}, which RECORD IS VARYING depends on, must be an unsigned integer item of WORKING-STORAGE or the LINKAGE SECTION that is in no table",
                    name
                ),
            ));
        }
        // A READ puts the length of the record read into the item: one
        // that cannot hold the most cannot say it.
        if let Kind::Num { digits, .. } = self.prog.items[item].kind {
            if digits < max.to_string().len() as u32 {
                return Err(Diag::unsupported(
                    line,
                    format!(
                        "{}, which RECORD IS VARYING depends on, has {} digit{} and cannot hold {}, the most a record of the file has",
                        name,
                        digits,
                        if digits == 1 { "" } else { "s" },
                        max
                    ),
                ));
            }
        }
        if self.prog.files[f]
            .records
            .iter()
            .any(|&r| self.prog.items[r].untrusted)
        {
            return Err(Diag::unsupported(
                line,
                "an UNTRUSTED record of a file of records of varying length",
            ));
        }
        self.prog.files[f].varying = Some(Varying {
            min,
            max,
            depending: Ref {
                item,
                text: name,
                quals,
                subs: Vec::new(),
                line,
                refmod: None,
                part: None,
            },
        });
        Ok(())
    }

    /// OCCURS DEPENDING ON, once the whole division is read: the object,
    /// and where such a table may stand. Read is a table that is the
    /// last of its record, so that nothing has a place that varies.
    fn depending(
        &mut self,
        id: ItemId,
        least: u32,
        name: String,
        quals: Vec<String>,
        line: Line,
    ) -> R<()> {
        let object = match self.lookup(&name, &quals, line)? {
            Found::Item(o) => o,
            Found::Cond(_) => {
                return Err(Diag::syntax(
                    line,
                    format!(
                        "{} is a condition name; OCCURS DEPENDING ON needs the item",
                        name
                    ),
                ))
            }
        };
        let t = &self.prog.items[id];
        let table = t.name.clone();
        let (t_off, t_end) = (t.offset, t.offset + t.total());
        let o = &self.prog.items[object];
        // "must describe an integer data item", "must not occupy any
        // storage position within the range of the table", and "cannot
        // be subscripted or indexed".
        let integer = matches!(o.kind, Kind::Num { scale: 0, .. });
        let inside = o.offset < t_end && t_off < o.offset + o.size;
        if !integer
            || inside
            || !self.prog.dims(object).is_empty()
            || Some(object) == self.prog.return_code
        {
            return Err(Diag::syntax(
                line,
                format!(
                    "the object {} of OCCURS DEPENDING ON must be an integer item that is in no table and not in the table {}",
                    name, table
                ),
            ));
        }
        if matches!(t.section, Section::File(_)) {
            return Err(Diag::unsupported(
                line,
                "OCCURS DEPENDING ON in the FILE SECTION (a record of varying length)",
            ));
        }
        if self
            .prog
            .ancestors(id)
            .iter()
            .any(|&a| self.prog.items[a].occurs.is_some())
        {
            return Err(Diag::unsupported(
                line,
                "OCCURS DEPENDING ON inside a table (a table whose elements vary in length)",
            ));
        }
        if self.prog.in_redefinition(id) {
            return Err(Diag::unsupported(
                line,
                "OCCURS DEPENDING ON in storage that is redefined or redefines",
            ));
        }
        let root = self.prog.root(id);
        let r = &self.prog.items[root];
        if t_end != r.offset + r.size {
            return Err(Diag::unsupported(
                line,
                format!(
                    "an item after the table {} of OCCURS DEPENDING ON (an item whose place varies)",
                    table
                ),
            ));
        }
        if r.untrusted {
            return Err(Diag::unsupported(
                line,
                "OCCURS DEPENDING ON in an UNTRUSTED record",
            ));
        }
        let mut under = self.prog.descendants(id);
        under.push(id);
        if under.iter().any(|&d| self.prog.items[d].value.is_some()) {
            return Err(Diag::unsupported(
                line,
                "VALUE in a table of OCCURS DEPENDING ON",
            ));
        }
        // A group above the table is as long as the object says.
        for a in self.prog.ancestors(id) {
            if !self.prog.items[a].conds.is_empty() {
                return Err(Diag::unsupported(
                    self.prog.items[a].line,
                    format!(
                        "a level-88 name on {}, a group whose length the table {} gives",
                        self.prog.items[a].name, table
                    ),
                ));
            }
        }
        self.prog.items[id].depending = Some(Depending {
            min: least,
            object: Ref {
                item: object,
                text: name,
                quals,
                subs: Vec::new(),
                line,
                refmod: None,
                part: None,
            },
        });
        Ok(())
    }

    /// True when the item lies in an entry that has a REDEFINES clause.
    fn redefining(&self, id: ItemId) -> bool {
        let mut chain = self.prog.ancestors(id);
        chain.push(id);
        chain
            .iter()
            .any(|&a| self.prog.items[a].redefines.is_some())
    }

    fn layout(&mut self, id: ItemId, base: usize) -> R<()> {
        self.prog.items[id].offset = base;
        let kids = self.prog.items[id].children.clone();
        if kids.is_empty() {
            let it = &mut self.prog.items[id];
            it.size = match it.kind {
                Kind::Num { digits, .. } => match it.usage {
                    Usage::Display => digits as usize,
                    Usage::Comp3 => digits as usize / 2 + 1,
                    Usage::Binary => binary_size(digits),
                },
                Kind::Alnum => pic_len(it.pic.as_deref().unwrap_or("")),
                Kind::Edited { .. } => it.edit.as_ref().map(|e| e.size()).unwrap_or(0),
                Kind::Group => 0,
            };
            return Ok(());
        }
        let mut cur = base;
        for c in kids {
            if let Some(t) = self.prog.items[c].redefines {
                let off = self.prog.items[t].offset;
                self.layout(c, off)?;
                if self.prog.items[c].total() > self.prog.items[t].total() {
                    return Err(Diag::unsupported(
                        self.prog.items[c].line,
                        "a REDEFINES larger than the item it redefines",
                    ));
                }
            } else {
                self.layout(c, cur)?;
                cur += self.prog.items[c].total();
            }
        }
        self.prog.items[id].size = cur - base;
        Ok(())
    }

    // ---- names ----

    fn lookup(&self, name: &str, quals: &[String], line: Line) -> R<Found> {
        let up = name.to_ascii_uppercase();
        let chain_ok = |start: ItemId, include_self: bool| -> bool {
            let mut chain: Vec<String> = Vec::new();
            if include_self {
                chain.push(self.prog.items[start].name.to_ascii_uppercase());
            }
            for a in self.prog.ancestors(start) {
                chain.push(self.prog.items[a].name.to_ascii_uppercase());
            }
            if let Section::File(f) = self.prog.items[start].section {
                chain.push(self.prog.files[f].name.to_ascii_uppercase());
            }
            let mut k = 0;
            for q in quals {
                let q = q.to_ascii_uppercase();
                match chain[k..].iter().position(|c| *c == q) {
                    Some(p) => k += p + 1,
                    None => return false,
                }
            }
            true
        };
        let mut found: Vec<Found> = Vec::new();
        if let Some(c) = self.names.get(&up) {
            found.extend(
                c.iter()
                    .filter(|&&id| chain_ok(id, false))
                    .map(|&id| Found::Item(id)),
            );
        }
        if let Some(c) = self.cond_names.get(&up) {
            found.extend(
                c.iter()
                    .filter(|&&cid| chain_ok(self.prog.conds[cid].parent, true))
                    .map(|&cid| Found::Cond(cid)),
            );
        }
        match found.len() {
            1 => Ok(found.pop().expect("one")),
            0 => Err(Diag::syntax(line, format!("{} is not defined", name))),
            _ => Err(Diag::syntax(
                line,
                format!("{} is defined more than once; qualify it with OF", name),
            )),
        }
    }

    fn known_name(&self) -> bool {
        self.tok().kind == Tk::Word
            && (self.names.contains_key(&self.tok().up)
                || self.cond_names.contains_key(&self.tok().up))
    }

    fn reference(&mut self) -> R<(Found, Ref)> {
        let t = self.word("a data name")?;
        if t.up == "FUNCTION" {
            return Err(Diag::unsupported(
                t.line,
                "intrinsic functions (but for FUNCTION CURRENT-DATE as what a MOVE moves, and FUNCTION MOD in arithmetic and in a comparison)",
            ));
        }
        if matches!(t.up.as_str(), "LENGTH" | "ADDRESS") && self.is("OF") {
            return Err(Diag::unsupported(t.line, format!("{} OF", t.up)));
        }
        let mut quals = Vec::new();
        while self.is_any(&["OF", "IN"]) {
            self.i += 1;
            quals.push(self.word("a qualifying name")?.text);
        }
        let found = self.lookup(&t.text, &quals, t.line)?;
        let item = match found {
            Found::Item(id) => id,
            Found::Cond(c) => self.prog.conds[c].parent,
        };
        let need = self.prog.dims(item).len();
        let mut subs = Vec::new();
        if self.tok().kind == Tk::LParen && !self.modifies() {
            if need == 0 {
                return Err(Diag::syntax(
                    t.line,
                    format!("{} is not in a table and takes no subscript", t.text),
                ));
            }
            self.i += 1;
            while self.tok().kind != Tk::RParen {
                let sl = self.line();
                match self.tok().kind {
                    Tk::Num => {
                        let v: i64 =
                            self.tok().text.parse().map_err(|_| {
                                Diag::syntax(sl, "a subscript must be a whole number")
                            })?;
                        self.i += 1;
                        subs.push(Sub::Lit(v));
                    }
                    Tk::Word => {
                        if self.is("ALL") {
                            return self.unsupported("the subscript ALL");
                        }
                        let (f, r) = self.reference()?;
                        let ok = matches!(f, Found::Item(_))
                            && matches!(self.prog.items[r.item].kind, Kind::Num { scale: 0, .. })
                            && r.subs.is_empty();
                        if !ok {
                            return Err(Diag::syntax(sl, format!("the subscript {} must be a whole-number item that is not itself subscripted", r.text)));
                        }
                        let mut off = 0i64;
                        if self.is_op("+") || self.is_op("-") {
                            let neg = self.is_op("-");
                            self.i += 1;
                            if self.tok().kind != Tk::Num || self.tok().text.contains('.') {
                                return self
                                    .syntax("a whole number expected after + or - in a subscript");
                            }
                            off = self.tok().text.parse().map_err(|_| {
                                Diag::syntax(sl, "the subscript offset is too large")
                            })?;
                            if neg {
                                off = -off;
                            }
                            self.i += 1;
                        }
                        subs.push(Sub::Var(Box::new(r), off));
                    }
                    _ => {
                        return self.syntax(format!("a subscript expected, found {}", self.shown()))
                    }
                }
            }
            self.i += 1;
        }
        if subs.len() != need {
            return Err(Diag::syntax(
                t.line,
                format!(
                    "{} needs {} subscript{}, but {} given",
                    t.text,
                    need,
                    if need == 1 { "" } else { "s" },
                    subs.len()
                ),
            ));
        }
        let mut r = Ref {
            item,
            text: t.text,
            quals,
            subs,
            line: t.line,
            refmod: None,
            part: None,
        };
        if self.tok().kind == Tk::LParen && self.modifies() {
            if matches!(found, Found::Cond(_)) {
                return Err(Diag::syntax(
                    r.line,
                    format!(
                        "{} is a condition name and has no characters to take",
                        r.text
                    ),
                ));
            }
            if self.prog.odo_in(r.item).is_some() {
                return Err(Diag::unsupported(
                    r.line,
                    format!(
                        "reference modification of {}, a group whose length a table of OCCURS DEPENDING ON gives",
                        r.text
                    ),
                ));
            }
            self.reference_modification(&mut r)?;
        }
        if matches!(found, Found::Item(_)) {
            self.odo_length(&mut r);
        }
        Ok((found, r))
    }

    /// A group that holds a table of OCCURS DEPENDING ON is as long as
    /// the object says when a statement refers to it: "only that part of
    /// the table area that is specified by the object at the start of
    /// the operation is used". The reference comes to name that many
    /// characters of the group, as a reference modification by an item
    /// does, but nothing of it is written.
    fn odo_length(&mut self, r: &mut Ref) {
        if !r.subs.is_empty() || r.part.is_some() || r.refmod.is_some() {
            return;
        }
        let Some(table) = self.prog.odo_in(r.item) else {
            return;
        };
        let t = &self.prog.items[table];
        let Some(dep) = &t.depending else { return };
        let mut object = dep.object.clone();
        object.line = r.line;
        let before = (t.offset - self.prog.items[r.item].offset) as i64;
        r.part = Some(Box::new(Part {
            start: Sub::Lit(1),
            len: Some(Sub::Var(Box::new(object), before)),
            base: r.item,
            odo: Some(Odo {
                min: dep.min,
                max: t.occurs.unwrap_or(1),
                each: t.size,
                table,
                checked: true,
            }),
        }));
    }

    /// The same group as what a statement stores into, or passes BY
    /// REFERENCE. "If the object is included in the same group and the
    /// group data item is referenced as a receiving item, the maximum
    /// length of the group item is used"; and a group that nothing
    /// follows is passed BY REFERENCE at its maximum length.
    fn odo_whole(&self, r: &mut Ref, passed: bool) {
        let Some(part) = r.part.as_deref() else {
            return;
        };
        if part.odo.is_none() {
            return;
        }
        let g = &self.prog.items[part.base];
        let inside = match &part.len {
            Some(Sub::Var(o, _)) => {
                let o = &self.prog.items[o.item];
                o.offset >= g.offset && o.offset < g.offset + g.size
            }
            _ => false,
        };
        if passed || inside {
            r.part = None;
        }
    }

    /// At a parenthesis: a colon before it closes makes what is inside
    /// reference modification, not subscripts.
    fn modifies(&self) -> bool {
        let mut k = 1;
        while !matches!(self.at(k).kind, Tk::RParen | Tk::Eof | Tk::Dot) {
            if self.at(k).kind == Tk::Colon {
                return true;
            }
            k += 1;
        }
        false
    }

    /// The start or the length of a reference modification: a whole
    /// number, or a whole-number item with a constant added or taken off.
    fn position(&mut self, line: Line) -> R<Sub> {
        const OTHER: &str = "reference modification with a start or a length that is neither a whole number nor an item (name(1:LEN), name(POS + 1:2))";
        match self.tok().kind {
            Tk::Num if !self.tok().text.contains('.') => {
                let v = self.tok().text.parse::<u32>().map_err(|_| {
                    Diag::syntax(line, "the number in a reference modification is too large")
                })?;
                self.i += 1;
                Ok(Sub::Lit(v as i64))
            }
            Tk::Word if self.names.contains_key(&self.tok().up) => {
                let (f, r) = self.reference()?;
                let ok = matches!(f, Found::Item(_))
                    && matches!(self.prog.items[r.item].kind, Kind::Num { scale: 0, .. })
                    && r.subs.is_empty();
                if !ok {
                    return Err(Diag::syntax(
                        line,
                        format!(
                            "{} in a reference modification must be a whole-number item that is not subscripted",
                            r.text
                        ),
                    ));
                }
                let mut off = 0i64;
                if self.is_op("+") || self.is_op("-") {
                    let neg = self.is_op("-");
                    self.i += 1;
                    if self.tok().kind != Tk::Num || self.tok().text.contains('.') {
                        return Err(Diag::unsupported(line, OTHER));
                    }
                    off = self.tok().text.parse::<u32>().map_err(|_| {
                        Diag::syntax(line, "the number in a reference modification is too large")
                    })? as i64;
                    if neg {
                        off = -off;
                    }
                    self.i += 1;
                }
                Ok(Sub::Var(Box::new(r), off))
            }
            _ => Err(Diag::unsupported(line, OTHER)),
        }
    }

    /// name(start:length): the reference comes to name a view of those
    /// characters, an alphanumeric item laid over them.
    fn reference_modification(&mut self, r: &mut Ref) -> R<()> {
        const OTHER: &str = "reference modification with a start or a length that is neither a whole number nor an item (name(1:LEN), name(POS + 1:2))";
        let line = r.line;
        self.i += 1;
        let start = self.position(line)?;
        if self.tok().kind != Tk::Colon {
            return Err(Diag::unsupported(line, OTHER));
        }
        self.i += 1;
        let len = if self.tok().kind == Tk::RParen {
            None
        } else {
            Some(self.position(line)?)
        };
        if self.tok().kind != Tk::RParen {
            return Err(Diag::unsupported(line, OTHER));
        }
        self.i += 1;
        let base = r.item;
        let it = &self.prog.items[base];
        let part = Part {
            start,
            len,
            base,
            odo: None,
        };
        if Some(base) == self.prog.return_code
            || (it.usage != Usage::Display && it.kind != Kind::Group)
        {
            return Err(Diag::syntax(
                line,
                format!(
                    "{} is not USAGE DISPLAY: it has no characters to take with {}",
                    r.text,
                    part.text()
                ),
            ));
        }
        if it.occurs.is_some() {
            return Err(Diag::unsupported(
                line,
                format!(
                    "reference modification of {}, which has OCCURS itself",
                    r.text
                ),
            ));
        }
        let size = it.size as i64;
        let outside = |r: &Ref, part: &Part| {
            Diag::syntax(
                line,
                format!(
                    "{}{} is outside {}, which has {} character{}",
                    r.text,
                    part.text(),
                    r.text,
                    size,
                    if size == 1 { "" } else { "s" }
                ),
            )
        };
        // What is written out as a number is decided here; an item is
        // looked at where the statement is checked.
        let (from, written) = match (&part.start, &part.len) {
            (Sub::Lit(s), None) => (*s, Some(size - *s + 1)),
            (Sub::Lit(s), Some(Sub::Lit(l))) => (*s, Some(*l)),
            (Sub::Lit(s), Some(Sub::Var(..))) => (*s, None),
            (Sub::Var(..), _) => (1, None),
        };
        let fits = match (&part.start, &part.len, written) {
            (Sub::Lit(s), _, Some(take)) => *s >= 1 && take >= 1 && s - 1 + take <= size,
            (Sub::Lit(s), _, None) => *s >= 1 && *s <= size,
            (Sub::Var(..), Some(Sub::Lit(l)), _) => *l >= 1 && *l <= size,
            (Sub::Var(..), _, _) => true,
        };
        if !fits {
            return Err(outside(r, &part));
        }
        // The view: the characters themselves, or with an item in it
        // all those it can take.
        let take = written.unwrap_or(size - from + 1);
        let (from, take) = (from as u32, take as u32);
        let view = match self.views.get(&(base, from, take)) {
            Some(&v) => v,
            None => {
                let it = &self.prog.items[base];
                let v = Item {
                    line: it.line,
                    level: it.level,
                    name: format!("{}({}:{})", it.name, from, take),
                    parent: it.parent,
                    children: Vec::new(),
                    pic: Some(format!("X({})", take)),
                    usage: Usage::Display,
                    usage_text: None,
                    occurs: None,
                    depending: None,
                    // It lies over the item, and has no storage of its own.
                    redefines: Some(base),
                    discriminator: None,
                    value: None,
                    conds: Vec::new(),
                    untrusted: it.untrusted,
                    range: None,
                    section: it.section,
                    kind: Kind::Alnum,
                    offset: it.offset + from as usize - 1,
                    size: take as usize,
                    generated: true,
                    edit: None,
                };
                let id = self.prog.items.len();
                self.prog.items.push(v);
                self.views.insert((base, from, take), id);
                id
            }
        };
        r.item = view;
        let plain = r.quals.is_empty() && r.subs.is_empty();
        if plain {
            // The name and its characters are one text: what a message
            // says of it, and what is written out.
            r.text = format!("{}{}", r.text, part.text());
        }
        if written.is_none() {
            r.part = Some(Box::new(part));
        } else if !plain {
            let (Sub::Lit(s), l) = (&part.start, &part.len) else {
                unreachable!("written out")
            };
            let l = l.as_ref().map(|l| match l {
                Sub::Lit(l) => *l as u32,
                Sub::Var(..) => unreachable!("written out"),
            });
            r.refmod = Some((*s as u32, l));
        }
        Ok(())
    }

    /// Reference modification by an item is read anywhere, and stored
    /// into by MOVE alone.
    fn whole(&self, r: &Ref, what: &str) -> R<()> {
        match &r.part {
            Some(part) if part.odo.is_some() => Err(Diag::unsupported(
                r.line,
                format!(
                    "{} of {}, a group whose length a table of OCCURS DEPENDING ON gives (MOVE reads and stores into such a group, and CALL passes it BY REFERENCE)",
                    what, r.text
                ),
            )),
            Some(_) => Err(Diag::unsupported(
                r.line,
                format!(
                    "{} of {}, whose start or length is an item (MOVE stores into such characters)",
                    what, r.text
                ),
            )),
            None => Ok(()),
        }
    }

    /// A sending field or a delimiter of STRING: characters. "All
    /// identifiers except identifier-4 must reference data items described
    /// explicitly or implicitly as usage DISPLAY"; a numeric item "must be
    /// described as an integer"; a literal "must be of category
    /// alphanumeric", and no figurative constant begins with ALL.
    fn string_field(&self, o: &Operand, line: Line, what: &str) -> R<()> {
        match o {
            Operand::Str(_) => Ok(()),
            Operand::Fig(Fig::All(_)) => Err(Diag::syntax(
                line,
                format!("{} of STRING cannot be a figurative constant that begins with ALL", what),
            )),
            Operand::Fig(_) => Ok(()),
            Operand::Num(n) => Err(Diag::syntax(
                line,
                format!(
                    "{} of STRING is characters: the numeric literal {} is not (write it in quotation marks)",
                    what, n.text
                ),
            )),
            Operand::Ref(r) => {
                if self.is_return_code(o) {
                    return Err(Diag::syntax(
                        line,
                        format!("{} of STRING is characters, and RETURN-CODE is a binary item", what),
                    ));
                }
                let it = &self.prog.items[r.item];
                match it.kind {
                    // A numeric-edited item is "treated as if it were
                    // redefined as category alphanumeric".
                    Kind::Group | Kind::Alnum | Kind::Edited { .. } => Ok(()),
                    // The sign is in the last character, which is not
                    // the same character on every system.
                    Kind::Num {
                        scale: 0,
                        signed: true,
                        ..
                    } if it.usage == Usage::Display => Err(Diag::unsupported(
                        line,
                        format!(
                            "the signed item {} as {} of STRING (its last character holds the sign too)",
                            r.text, what
                        ),
                    )),
                    Kind::Num { scale: 0, .. } if it.usage == Usage::Display => Ok(()),
                    Kind::Num { .. } => Err(Diag::syntax(
                        line,
                        format!(
                            "{} of STRING is characters: {} must be USAGE DISPLAY and, being numeric, a whole number",
                            what, r.text
                        ),
                    )),
                }
            }
        }
    }

    /// The receiver of STRING and its POINTER, held against the rules and
    /// against the sending fields.
    fn string_receiver(
        &self,
        groups: &[(Vec<Operand>, Option<Operand>)],
        into: &Ref,
        pointer: Option<&Ref>,
    ) -> R<()> {
        let line = into.line;
        if self.is_return_code(&Operand::Ref(into.clone())) {
            return Err(Diag::syntax(
                line,
                "STRING ... INTO RETURN-CODE: the receiver is characters",
            ));
        }
        let it = &self.prog.items[into.item];
        if it.is_edited() {
            // "identifier-3 must not reference a data item of category
            // numeric-edited".
            return Err(Diag::syntax(
                line,
                format!(
                    "STRING ... INTO {}: the receiver cannot be a numeric-edited item",
                    into.text
                ),
            ));
        }
        if it.is_num() {
            // Allowed where the item is USAGE DISPLAY; what it then holds
            // need not be a number.
            return Err(Diag::unsupported(
                line,
                format!(
                    "STRING ... INTO the numeric item {} (only into an alphanumeric item or a group)",
                    into.text
                ),
            ));
        }
        let length = it.size as u64;
        if let Some(p) = pointer {
            if self.is_return_code(&Operand::Ref(p.clone())) {
                return Err(Diag::unsupported(
                    p.line,
                    "RETURN-CODE as the POINTER of STRING (it is two bytes to the IBM compiler and four to GnuCOBOL)",
                ));
            }
            // "identifier-4 must be large enough to contain a value equal
            // to the length of the receiving field plus 1."
            let holds = match self.prog.items[p.item].kind {
                Kind::Num {
                    digits, scale: 0, ..
                } => 10u64.checked_pow(digits).map(|x| x - 1),
                _ => {
                    return Err(Diag::syntax(
                        p.line,
                        format!(
                            "the POINTER of STRING, {}, must be an item of whole numbers",
                            p.text
                        ),
                    ))
                }
            };
            if holds.is_some_and(|h| h < length + 1) {
                return Err(Diag::syntax(
                    p.line,
                    format!(
                        "the POINTER of STRING must be able to hold the length of the receiver plus 1: {} cannot hold {}",
                        p.text,
                        length + 1
                    ),
                ));
            }
        }
        // "If identifier-1 or identifier-2 occupies the same storage area
        // as identifier-3 or identifier-4, undefined results will occur",
        // and so with identifier-3 and identifier-4.
        let span = |r: &Ref| {
            let base = self.prog.view_base(r.item).unwrap_or(r.item);
            // All of a table, if the item is in one: which element is
            // not known here.
            let top = std::iter::once(base)
                .chain(self.prog.ancestors(base))
                .rfind(|&a| self.prog.items[a].occurs.is_some())
                .unwrap_or(r.item);
            let it = &self.prog.items[top];
            (it.offset, it.total())
        };
        let meet = |a: &Ref, b: &Ref| {
            let ((ao, al), (bo, bl)) = (span(a), span(b));
            ao < bo + bl && bo < ao + al
        };
        let shared = |a: &Ref, b: &Ref, what: &str| -> R<()> {
            if meet(a, b) {
                return Err(Diag::syntax(
                    a.line,
                    format!(
                        "STRING: {} shares storage with {} {}; what the statement then does is not defined",
                        a.text, what, b.text
                    ),
                ));
            }
            Ok(())
        };
        if let Some(p) = pointer {
            shared(p, into, "the receiver")?;
        }
        for (fields, by) in groups {
            for o in fields.iter().chain(by.iter()) {
                if let Operand::Ref(r) = o {
                    shared(r, into, "the receiver")?;
                    if let Some(p) = pointer {
                        shared(r, p, "the POINTER")?;
                    }
                }
            }
        }
        Ok(())
    }

    fn item_ref(&mut self) -> R<Ref> {
        let line = self.line();
        match self.reference()? {
            (Found::Item(_), r) => Ok(r),
            (Found::Cond(_), r) => Err(Diag::syntax(
                line,
                format!("{} is a condition name, not a data item", r.text),
            )),
        }
    }

    fn operand(&mut self) -> R<Operand> {
        match self.tok().kind {
            Tk::Num | Tk::Str | Tk::Hex | Tk::Op => match self.literal()? {
                Lit::Num(n) => Ok(Operand::Num(n)),
                Lit::Str(s) => Ok(Operand::Str(s)),
                Lit::Fig(f) => Ok(Operand::Fig(f)),
            },
            Tk::Word => {
                if let Some(f) = self.figurative()? {
                    return Ok(Operand::Fig(f));
                }
                Ok(Operand::Ref(self.item_ref()?))
            }
            _ => self.syntax(format!("an operand expected, found {}", self.shown())),
        }
    }

    fn operand_starts(&self) -> bool {
        match self.tok().kind {
            Tk::Num | Tk::Str | Tk::Hex => true,
            Tk::Op => (self.is_op("-") || self.is_op("+")) && self.at(1).kind == Tk::Num,
            Tk::Word => {
                self.names.contains_key(&self.tok().up)
                    || matches!(
                        self.tok().up.as_str(),
                        "ZERO"
                            | "ZEROS"
                            | "ZEROES"
                            | "SPACE"
                            | "SPACES"
                            | "HIGH-VALUE"
                            | "HIGH-VALUES"
                            | "LOW-VALUE"
                            | "LOW-VALUES"
                            | "QUOTE"
                            | "QUOTES"
                            | "ALL"
                            // Read on, to be refused by its name.
                            | "FUNCTION"
                    )
                    || (matches!(self.tok().up.as_str(), "LENGTH" | "ADDRESS")
                        && self.at(1).up == "OF")
            }
            _ => false,
        }
    }

    fn numeric_operand(&mut self, what: &str) -> R<Operand> {
        let line = self.line();
        let o = self.operand()?;
        self.need_numeric(&o, line, what)?;
        Ok(o)
    }

    fn need_numeric(&self, o: &Operand, line: Line, what: &str) -> R<()> {
        let ok = match o {
            Operand::Num(_) | Operand::Fig(Fig::Zero) => true,
            Operand::Ref(r) => self.prog.items[r.item].is_num(),
            _ => false,
        };
        if ok {
            Ok(())
        } else {
            Err(Diag::syntax(line, format!("{} must be numeric", what)))
        }
    }

    // ---- expressions and conditions ----

    fn expr(&mut self) -> R<Expr> {
        let mut left = self.term()?;
        while self.is_op("+") || self.is_op("-") {
            let op = self.tok().text.chars().next().expect("operator");
            let line = self.line();
            self.i += 1;
            let right = self.term()?;
            self.arith_ok(&left, line)?;
            self.arith_ok(&right, line)?;
            left = Expr::Bin(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn term(&mut self) -> R<Expr> {
        let mut left = self.factor()?;
        loop {
            if self.is_op("**") {
                return self.unsupported("exponentiation (**)");
            }
            if !(self.is_op("*") || self.is_op("/")) {
                return Ok(left);
            }
            let op = self.tok().text.chars().next().expect("operator");
            let line = self.line();
            self.i += 1;
            let right = self.factor()?;
            self.arith_ok(&left, line)?;
            self.arith_ok(&right, line)?;
            left = Expr::Bin(Box::new(left), op, Box::new(right));
        }
    }

    fn factor(&mut self) -> R<Expr> {
        self.nest += 1;
        if self.nest > NEST_LIMIT {
            self.nest -= 1;
            return self.unsupported(format!(
                "statements or parentheses nested more than {} deep",
                NEST_LIMIT
            ));
        }
        let out = self.factor_inner();
        self.nest -= 1;
        out
    }

    fn factor_inner(&mut self) -> R<Expr> {
        let line = self.line();
        if self.is_op("-") || self.is_op("+") {
            let neg = self.is_op("-");
            self.i += 1;
            let e = self.factor()?;
            self.arith_ok(&e, line)?;
            // A sign in front of a numeric literal is part of the literal:
            // -250 is one thing, and is written out again as -250.
            if let (true, Expr::Op(Operand::Num(n))) = (neg, &e) {
                if !n.text.starts_with(['-', '+']) {
                    return Ok(Expr::Op(Operand::Num(NumLit {
                        text: format!("-{}", n.text),
                        val: n.val.neg(),
                    })));
                }
            }
            return Ok(if neg { Expr::Neg(Box::new(e)) } else { e });
        }
        if self.tok().kind == Tk::LParen {
            self.i += 1;
            let e = self.expr()?;
            if self.tok().kind != Tk::RParen {
                return self.syntax(format!("')' expected, found {}", self.shown()));
            }
            self.i += 1;
            return Ok(Expr::Paren(Box::new(e)));
        }
        if self.is("FUNCTION") && self.at(1).up == "MOD" && self.at(2).kind == Tk::LParen {
            self.i += 3;
            let a = self.mod_argument(line, false)?;
            let b = self.mod_argument(line, true)?;
            if self.tok().kind != Tk::RParen {
                return self.unsupported(format!(
                    "FUNCTION MOD with an argument that is not a whole number or an item of whole numbers (found {})",
                    self.shown()
                ));
            }
            self.i += 1;
            return Ok(Expr::Mod(Box::new(a), Box::new(b)));
        }
        Ok(Expr::Op(self.operand()?))
    }

    /// An argument of FUNCTION MOD: "Must be an integer", and the second
    /// "Must not be zero".
    fn mod_argument(&mut self, line: Line, second: bool) -> R<Expr> {
        let o = self.operand()?;
        let whole = match &o {
            Operand::Num(n) => n.val.scale == 0,
            Operand::Fig(Fig::Zero) => true,
            Operand::Ref(r) => {
                matches!(self.prog.items[r.item].kind, Kind::Num { scale: 0, .. })
            }
            _ => false,
        };
        if !whole {
            return Err(Diag::syntax(
                line,
                "an argument of FUNCTION MOD must be a whole number or an item of whole numbers",
            ));
        }
        let zero = match &o {
            Operand::Num(n) => n.val.is_zero(),
            Operand::Fig(Fig::Zero) => true,
            _ => false,
        };
        if second && zero {
            return Err(Diag::syntax(
                line,
                "the second argument of FUNCTION MOD must not be zero",
            ));
        }
        Ok(Expr::Op(o))
    }

    fn arith_ok(&self, e: &Expr, line: Line) -> R<()> {
        match e {
            Expr::Op(o) => self.need_numeric(o, line, "an operand of arithmetic"),
            _ => Ok(()),
        }
    }

    fn relop_starts(&self, n: usize) -> bool {
        let t = self.at(n);
        match t.kind {
            Tk::Op => matches!(t.text.as_str(), "=" | "<" | ">" | "<=" | ">=" | "<>"),
            Tk::Word => matches!(t.up.as_str(), "EQUAL" | "EQUALS" | "GREATER" | "LESS"),
            _ => false,
        }
    }

    fn relop(&mut self) -> R<RelOp> {
        let t = self.tok().clone();
        self.i += 1;
        let or_equal = |p: &mut P| {
            p.eat("THAN");
            if p.is("OR") && p.is_at(1, "EQUAL") {
                p.i += 2;
                p.eat("TO");
                true
            } else {
                false
            }
        };
        Ok(match t.up.as_str() {
            "=" => RelOp::Eq,
            "<>" => RelOp::Ne,
            "<" => RelOp::Lt,
            ">" => RelOp::Gt,
            "<=" => RelOp::Le,
            ">=" => RelOp::Ge,
            "EQUAL" | "EQUALS" => {
                self.eat("TO");
                RelOp::Eq
            }
            "GREATER" => {
                if or_equal(self) {
                    RelOp::Ge
                } else {
                    RelOp::Gt
                }
            }
            "LESS" => {
                if or_equal(self) {
                    RelOp::Le
                } else {
                    RelOp::Lt
                }
            }
            _ => {
                return Err(Diag::syntax(
                    t.line,
                    format!("a relational operator expected, found '{}'", t.text),
                ))
            }
        })
    }

    fn cond(&mut self) -> R<Cond> {
        self.abbrev.push(None);
        let c = self.cond_or();
        self.abbrev.pop();
        c
    }

    fn cond_or(&mut self) -> R<Cond> {
        let mut left = self.cond_and()?;
        while self.eat("OR") {
            let right = self.cond_and()?;
            left = Cond::Or(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn cond_and(&mut self) -> R<Cond> {
        let mut left = self.cond_not()?;
        while self.eat("AND") {
            let right = self.cond_not()?;
            left = Cond::And(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn cond_not(&mut self) -> R<Cond> {
        self.nest += 1;
        if self.nest > NEST_LIMIT {
            self.nest -= 1;
            return self.unsupported(format!(
                "statements or parentheses nested more than {} deep",
                NEST_LIMIT
            ));
        }
        let out = self.cond_not_inner();
        self.nest -= 1;
        out
    }

    fn cond_not_inner(&mut self) -> R<Cond> {
        if self.is("NOT") && !self.relop_starts(1) {
            self.i += 1;
            return Ok(Cond::Not(Box::new(self.cond_not()?)));
        }
        if self.tok().kind == Tk::LParen {
            // Either a condition in parentheses or the start of an expression.
            let (save, saved) = (self.i, self.abbrev.last().cloned().flatten());
            self.i += 1;
            let tried = self.cond_or();
            if let Ok(c) = tried {
                if self.tok().kind == Tk::RParen {
                    self.i += 1;
                    let goes_on =
                        self.tok().kind == Tk::Op || self.relop_starts(0) || self.is("IS");
                    if !goes_on {
                        return Ok(Cond::Paren(Box::new(c)));
                    }
                }
            }
            self.i = save;
            *self.abbrev.last_mut().expect("in a condition") = saved;
        }
        self.cond_simple()
    }

    fn cond_simple(&mut self) -> R<Cond> {
        let line = self.line();
        let last = self.abbrev.last().cloned().flatten();
        // An abbreviated relation that brings its own operator.
        if let Some((subject, _)) = &last {
            let not = self.is("NOT") && self.relop_starts(1);
            if not || self.relop_starts(0) {
                if not {
                    self.i += 1;
                }
                let op = self.relop()?;
                let op = if not { op.negate() } else { op };
                let rhs = self.expr()?;
                *self.abbrev.last_mut().expect("in a condition") = Some((subject.clone(), op));
                return Ok(Cond::Rel(subject.clone(), op, rhs));
            }
        }
        if self.tok().kind == Tk::Word
            && self.cond_names.contains_key(&self.tok().up)
            && !self.names.contains_key(&self.tok().up)
        {
            let (f, r) = self.reference()?;
            if let Found::Cond(c) = f {
                return Ok(Cond::Name(c, r));
            }
        }
        let lhs = self.expr()?;
        let save = self.i;
        self.eat("IS");
        let not = self.eat("NOT");
        if self.eat("NUMERIC") {
            return match lhs {
                Expr::Op(Operand::Ref(r)) => {
                    if self.prog.items[r.item].usage == Usage::Binary
                        && self.prog.items[r.item].is_num()
                    {
                        return Err(Diag::unsupported(
                            line,
                            format!(
                                "IS NUMERIC of the binary item {}: every value of its bytes is a number",
                                r.text
                            ),
                        ));
                    }
                    Ok(Cond::Numeric(r, not))
                }
                _ => Err(Diag::syntax(line, "IS NUMERIC needs a data item")),
            };
        }
        if self.is_any(&[
            "ALPHABETIC",
            "ALPHABETIC-LOWER",
            "ALPHABETIC-UPPER",
            "DBCS",
            "KANJI",
        ]) {
            return self.unsupported(format!("the class test {}", self.tok().up));
        }
        if self.is_any(&["POSITIVE", "NEGATIVE", "ZERO", "ZEROS", "ZEROES"]) {
            let k = match self.tok().up.as_str() {
                "POSITIVE" => SignKind::Positive,
                "NEGATIVE" => SignKind::Negative,
                _ => SignKind::Zero,
            };
            self.i += 1;
            self.arith_ok(&lhs, line)?;
            return Ok(Cond::Sign(lhs, k, not));
        }
        if self.relop_starts(0) {
            let op = self.relop()?;
            let op = if not { op.negate() } else { op };
            let rhs = self.expr()?;
            *self.abbrev.last_mut().expect("in a condition") = Some((lhs.clone(), op));
            return Ok(Cond::Rel(lhs, op, rhs));
        }
        self.i = save;
        match last {
            Some((subject, op)) => Ok(Cond::Rel(subject, op, lhs)),
            None => Err(Diag::syntax(
                line,
                format!(
                    "a condition expected, but no relation follows; found {}",
                    self.shown()
                ),
            )),
        }
    }

    // ---- the procedure division ----

    fn procedure(&mut self) -> R<()> {
        if self.is("DECLARATIVES") {
            return self.unsupported("DECLARATIVES");
        }
        // Paragraph and section names first: PERFORM and GO TO may name a
        // later one.
        let mut k = self.i;
        let mut after_dot = true;
        // The name, its line, whether it is a section, and whether an
        // EXIT PARAGRAPH (for a paragraph) or an EXIT SECTION (for a
        // section) is written in it.
        let mut names: Vec<(String, Line, bool, bool)> = Vec::new();
        let mut first_exits = false;
        let mut in_section: Option<usize> = None;
        // Sections whose statements before the first paragraph hold an
        // EXIT PARAGRAPH.
        let mut header_exits: Vec<usize> = Vec::new();
        while self.t[k].kind != Tk::Eof {
            let t = &self.t[k];
            if after_dot && t.kind == Tk::Word && t.up == "END" && self.t[k + 1].up == "PROGRAM" {
                break;
            }
            if after_dot
                && t.kind == Tk::Word
                && (t.up == "IDENTIFICATION" || t.up == "ID")
                && self.t[k + 1].up == "DIVISION"
            {
                // A second program: refused where the statements are read.
                break;
            }
            // END-IF and its kind after a period are not names; END-PARA is.
            let terminator = t.up.starts_with("END-") && is_reserved(&t.up);
            if after_dot && t.kind == Tk::Word && !is_statement_word(&t.up) && !terminator {
                let next = &self.t[k + 1];
                let section = next.kind == Tk::Word && next.up == "SECTION";
                if section && self.t[k + 2].kind == Tk::Num {
                    return Err(Diag::unsupported(
                        t.line,
                        "a section with a segment number (SECTION nn)",
                    ));
                }
                if next.kind == Tk::Dot || (section && self.t[k + 2].kind == Tk::Dot) {
                    let what = if section { "section" } else { "paragraph" };
                    if is_reserved(&t.up) {
                        return Err(Diag::syntax(
                            t.line,
                            format!(
                                "{} is not a statement, and as a reserved word cannot name a {}",
                                t.text, what
                            ),
                        ));
                    }
                    // One name for a paragraph and for data is not COBOL,
                    // and which is meant would depend on where it stands.
                    if self.names.contains_key(&t.up)
                        || self.cond_names.contains_key(&t.up)
                        || self.file_names.contains_key(&t.up)
                    {
                        return Err(Diag::syntax(
                            t.line,
                            format!(
                                "{} names a {} here and data or a file above; a name can be only one",
                                t.text, what
                            ),
                        ));
                    }
                    if section {
                        in_section = Some(names.len());
                    }
                    names.push((t.text.clone(), t.line, section, false));
                }
            }
            if t.kind == Tk::Word && t.up == "EXIT" && self.t[k + 1].kind == Tk::Word {
                match self.t[k + 1].up.as_str() {
                    "PARAGRAPH" => match names.last_mut() {
                        // In the statements of a section before its
                        // first paragraph, the mark is the paragraph's
                        // own: a section is marked by EXIT SECTION.
                        Some(n) if !n.2 => n.3 = true,
                        Some(_) => header_exits.push(names.len() - 1),
                        None => first_exits = true,
                    },
                    "SECTION" => {
                        if let Some(s) = in_section {
                            names[s].3 = true;
                        }
                    }
                    _ => {}
                }
            }
            after_dot = t.kind == Tk::Dot;
            k += 1;
        }
        let first_named = self.header().is_some();
        let landing = |in_section: Option<usize>, line: Line, ends_section: bool| Para {
            line,
            name: String::new(),
            stmts: Vec::new(),
            section_end: None,
            in_section,
            landing: true,
            ends_section,
        };
        if !first_named {
            self.prog.paras.push(Para {
                line: self.line(),
                name: String::new(),
                stmts: Vec::new(),
                section_end: None,
                in_section: None,
                landing: false,
                ends_section: false,
            });
            if first_exits {
                let l = landing(None, self.line(), false);
                self.prog.paras.push(l);
            }
        }
        let headers_before = self.prog.paras.len();
        let mut section: Option<usize> = None;
        // The section being read has an EXIT SECTION.
        let mut section_exits = false;
        for (k, (n, l, is_section, exits)) in names.iter().enumerate() {
            for other in &self.prog.paras {
                if !other.name.eq_ignore_ascii_case(n) {
                    continue;
                }
                let msg = if *is_section && other.section_end.is_some() {
                    format!("section {} is defined twice", n)
                } else if *is_section || other.section_end.is_some() {
                    format!(
                        "{} names a section and a paragraph; a name can be only one",
                        n
                    )
                } else if other.in_section == section {
                    format!("paragraph {} is defined twice", n)
                } else if other.in_section.is_none() || section.is_none() {
                    format!(
                        "paragraph {} is defined twice, once outside every section: it could not be told from the other",
                        n
                    )
                } else {
                    continue;
                };
                return Err(Diag::syntax(*l, msg));
            }
            if *is_section {
                // The section before this one ends here.
                if let (Some(s), true) = (section, section_exits) {
                    let at = self.prog.paras.len();
                    self.prog.paras.push(landing(Some(s), *l, true));
                    self.prog.paras[s].section_end = Some(at);
                }
                section = Some(self.prog.paras.len());
                section_exits = *exits;
            }
            let at = self.prog.paras.len();
            self.prog.paras.push(Para {
                line: *l,
                name: n.clone(),
                stmts: Vec::new(),
                section_end: if *is_section { Some(at) } else { None },
                in_section: if *is_section { None } else { section },
                landing: false,
                ends_section: false,
            });
            let exits_paragraph = if *is_section {
                header_exits.contains(&k)
            } else {
                *exits
            };
            if exits_paragraph {
                self.prog.paras.push(landing(section, *l, false));
            }
            if let Some(s) = section {
                self.prog.paras[s].section_end = Some(self.prog.paras.len() - 1);
            }
        }
        if let (Some(s), true) = (section, section_exits) {
            let at = self.prog.paras.len();
            let line = self.t.last().map(|t| t.line).unwrap_or(0);
            self.prog.paras.push(landing(Some(s), line, true));
            self.prog.paras[s].section_end = Some(at);
        }
        let mut cur = 0usize;
        self.cur_para = 0;
        // The headers are met in the order they were found in.
        let mut next = headers_before;
        loop {
            if self.tok().kind == Tk::Eof || (self.is("END") && self.is_at(1, "PROGRAM")) {
                return Ok(());
            }
            if let Some(len) = self.header() {
                while next < self.prog.paras.len() && self.prog.paras[next].landing {
                    next += 1;
                }
                if next >= self.prog.paras.len()
                    || !self.prog.paras[next]
                        .name
                        .eq_ignore_ascii_case(&self.tok().text)
                {
                    return self.syntax(format!("{} is not a statement", self.shown()));
                }
                cur = next;
                self.cur_para = cur;
                next += 1;
                self.cur_section = match self.prog.paras[cur].section_end {
                    Some(_) => Some(cur),
                    None => self.prog.paras[cur].in_section,
                };
                self.i += len;
                continue;
            }
            if self.tok().kind == Tk::Dot {
                self.i += 1;
                continue;
            }
            let mut stmts = self.block()?;
            if stmts.is_empty() {
                if self.is_any(&["IDENTIFICATION", "ID"]) {
                    return self.unsupported("more than one program in a source file");
                }
                return self.syntax(format!("a statement expected, found {}", self.shown()));
            }
            self.expect_dot()?;
            stmts.last_mut().expect("not empty").period = true;
            self.prog.paras[cur].stmts.extend(stmts);
        }
    }

    /// At the name of a paragraph (`name.`) or of a section (`name
    /// SECTION.`): how many tokens the header is.
    fn header(&self) -> Option<usize> {
        if self.tok().kind != Tk::Word || is_statement_word(&self.tok().up) {
            return None;
        }
        if self.at(1).kind == Tk::Dot {
            Some(2)
        } else if self.is_at(1, "SECTION") && self.at(2).kind == Tk::Dot {
            Some(3)
        } else {
            None
        }
    }

    fn block(&mut self) -> R<Vec<Stmt>> {
        let mut out = Vec::new();
        while self.tok().kind == Tk::Word && is_verb(&self.tok().up) {
            // A paragraph named like a Neo verb, not a statement.
            if self.at(1).kind == Tk::Dot && !is_statement_word(&self.tok().up) {
                break;
            }
            out.push(self.statement()?);
        }
        Ok(out)
    }

    /// A paragraph or a section named in a statement. A paragraph name
    /// that several sections have means the one of the section the
    /// statement is in, unless OF or IN says which.
    fn para(&mut self) -> R<usize> {
        let t = self.word("a paragraph name")?;
        let named: Vec<usize> = (0..self.prog.paras.len())
            .filter(|&q| {
                let n = &self.prog.paras[q].name;
                !n.is_empty() && n.eq_ignore_ascii_case(&t.text)
            })
            .collect();
        if named.is_empty() {
            return Err(Diag::syntax(
                t.line,
                format!("{} is not a paragraph", t.text),
            ));
        }
        if self.is_any(&["OF", "IN"]) {
            self.i += 1;
            let s = self.word("a section name")?;
            let section = (0..self.prog.paras.len()).find(|&q| {
                self.prog.paras[q].section_end.is_some()
                    && self.prog.paras[q].name.eq_ignore_ascii_case(&s.text)
            });
            let Some(section) = section else {
                return Err(Diag::syntax(s.line, format!("{} is not a section", s.text)));
            };
            return match named
                .iter()
                .find(|&&q| self.prog.paras[q].in_section == Some(section))
            {
                Some(&q) => Ok(q),
                None => Err(Diag::syntax(
                    t.line,
                    format!("section {} has no paragraph {}", s.text, t.text),
                )),
            };
        }
        if let [one] = named[..] {
            return Ok(one);
        }
        match named
            .iter()
            .find(|&&q| self.prog.paras[q].in_section == self.cur_section)
        {
            Some(&q) => Ok(q),
            None => Err(Diag::syntax(
                t.line,
                format!(
                    "{} is a paragraph of more than one section, and none of them is this one: write {} OF and the section",
                    t.text, t.text
                ),
            )),
        }
    }

    /// The last paragraph a PERFORM runs when it ends at this name: for a
    /// section, the last of the section.
    fn end_of(&self, q: usize) -> usize {
        match self.prog.paras[q].section_end {
            Some(e) => e,
            // A paragraph with an EXIT PARAGRAPH ends at its landing.
            None if self
                .prog
                .paras
                .get(q + 1)
                .is_some_and(|p| p.landing && !p.ends_section) =>
            {
                q + 1
            }
            None => q,
        }
    }

    fn file(&mut self) -> R<usize> {
        let t = self.word("a file name")?;
        match self.file_names.get(&t.up) {
            Some(&f) => Ok(f),
            None => Err(Diag::syntax(t.line, format!("{} is not a file", t.text))),
        }
    }

    fn target(&mut self) -> R<Target> {
        let line = self.line();
        let r = self.item_ref()?;
        if self.prog.items[r.item].is_edited() {
            return Err(Diag::unsupported(
                line,
                format!(
                    "an arithmetic result into the numeric-edited item {} (compute it into a numeric item, and MOVE that)",
                    r.text
                ),
            ));
        }
        if !self.prog.items[r.item].is_num() {
            return Err(Diag::syntax(
                line,
                format!(
                    "{} receives an arithmetic result but is not numeric",
                    r.text
                ),
            ));
        }
        let mut t = Target {
            r,
            rounded: None,
            mode_written: false,
            truncated: false,
        };
        loop {
            if self.eat("ROUNDED") {
                t.rounded = Some(Round::NearestAwayFromZero);
                if self.eat("MODE") {
                    self.eat("IS");
                    match Round::from_name(&self.tok().up) {
                        Some(m) => t.rounded = Some(m),
                        None => {
                            return self.syntax(format!(
                                "a rounding mode expected, found {}",
                                self.shown()
                            ))
                        }
                    }
                    t.mode_written = true;
                    self.i += 1;
                }
            } else if self.is("TRUNCATED") && !self.names.contains_key("TRUNCATED") {
                self.i += 1;
                t.truncated = true;
            } else {
                return Ok(t);
            }
        }
    }

    fn targets(&mut self) -> R<Vec<Target>> {
        let mut out = vec![self.target()?];
        while self.tok().kind == Tk::Word && self.names.contains_key(&self.tok().up) {
            out.push(self.target()?);
        }
        Ok(out)
    }

    #[allow(clippy::type_complexity)]
    fn size_handlers(&mut self) -> R<(Option<Vec<Stmt>>, Option<Vec<Stmt>>)> {
        let mut on = None;
        let mut not = None;
        if self.is("SIZE") || (self.is("ON") && self.is_at(1, "SIZE")) {
            self.eat("ON");
            self.i += 1;
            self.expect("ERROR")?;
            on = Some(self.block()?);
        }
        if self.is("NOT")
            && (self.is_at(1, "SIZE") || (self.is_at(1, "ON") && self.is_at(2, "SIZE")))
        {
            self.i += 1;
            self.eat("ON");
            self.i += 1;
            self.expect("ERROR")?;
            not = Some(self.block()?);
        }
        Ok((on, not))
    }

    fn perf_ctl(&mut self) -> R<PerfCtl> {
        let mut test_after = false;
        let mut test = false;
        if self.is("TEST") || (self.is("WITH") && self.is_at(1, "TEST")) {
            self.eat("WITH");
            self.i += 1;
            if self.eat("AFTER") {
                test_after = true;
            } else {
                self.expect("BEFORE")?;
            }
            test = true;
        }
        if self.eat("UNTIL") {
            return Ok(PerfCtl::Until(self.cond()?, test_after));
        }
        if self.eat("VARYING") {
            let line = self.line();
            let var = self.item_ref()?;
            if !self.prog.items[var.item].is_num() {
                return Err(Diag::syntax(
                    line,
                    format!("VARYING {}: not a numeric item", var.text),
                ));
            }
            self.expect("FROM")?;
            let from = self.numeric_operand("the FROM value")?;
            self.expect("BY")?;
            let by = self.numeric_operand("the BY value")?;
            self.expect("UNTIL")?;
            let until = self.cond()?;
            if self.is("AFTER") {
                return self.unsupported("PERFORM VARYING ... AFTER");
            }
            return Ok(PerfCtl::Varying {
                var,
                from,
                by,
                until,
                test_after,
            });
        }
        if test {
            return self.syntax("WITH TEST needs UNTIL or VARYING");
        }
        if self.is_at(1, "TIMES") && self.operand_starts() {
            let n = self.numeric_operand("the number of TIMES")?;
            self.i += 1;
            return Ok(PerfCtl::Times(n));
        }
        Ok(PerfCtl::Once)
    }

    /// FUNCTION CURRENT-DATE, with or without (start:length), as the
    /// item a MOVE takes its characters from.
    fn current_date(&mut self) -> R<Operand> {
        let line = self.line();
        self.i += 2;
        let item = self.prog.current_date.expect("made with the data");
        let mut r = Ref {
            item,
            text: "FUNCTION CURRENT-DATE".into(),
            quals: Vec::new(),
            subs: Vec::new(),
            line,
            refmod: None,
            part: None,
        };
        if self.tok().kind == Tk::LParen {
            if !self.modifies() {
                return self.syntax("FUNCTION CURRENT-DATE takes no argument");
            }
            self.reference_modification(&mut r)?;
        }
        Ok(Operand::Ref(r))
    }

    /// LENGTH OF item, as what a MOVE moves to a numeric item: "the
    /// number of bytes used by a data item", of one occurrence where the
    /// item is in a table ("the element name need not be subscripted").
    /// It is a number written out, like a literal.
    fn length_of(&mut self) -> R<Operand> {
        let line = self.line();
        self.i += 2;
        let t = self.word("a data name")?;
        let mut quals = Vec::new();
        while self.is_any(&["OF", "IN"]) {
            self.i += 1;
            quals.push(self.word("a qualifying name")?.text);
        }
        let id = match self.lookup(&t.text, &quals, t.line)? {
            Found::Item(id) => id,
            Found::Cond(_) => {
                return Err(Diag::syntax(
                    line,
                    format!("{} is a condition name and has no length", t.text),
                ))
            }
        };
        if self.tok().kind == Tk::LParen {
            // "cannot be applied to any operand that is
            // reference-modified"; a subscript changes nothing of it.
            return Err(Diag::unsupported(
                line,
                format!(
                    "LENGTH OF {} with subscripts or reference modification (the name alone gives the length of one occurrence)",
                    t.text
                ),
            ));
        }
        if Some(id) == self.prog.return_code {
            return Err(Diag::unsupported(line, "LENGTH OF RETURN-CODE"));
        }
        if self.prog.odo_in(id).is_some() {
            return Err(Diag::unsupported(
                line,
                format!(
                    "LENGTH OF {}, a group whose length a table of OCCURS DEPENDING ON gives",
                    t.text
                ),
            ));
        }
        let size = self.prog.items[id].size;
        let mut text = format!("LENGTH OF {}", t.text);
        for q in &quals {
            text.push_str(" OF ");
            text.push_str(q);
        }
        Ok(Operand::Num(NumLit {
            text,
            val: Dec::from_i64(size as i64),
        }))
    }

    fn is_return_code(&self, o: &Operand) -> bool {
        matches!(o, Operand::Ref(r) if Some(r.item) == self.prog.return_code)
    }

    /// INVALID KEY statements and NOT INVALID KEY statements, either or
    /// both.
    #[allow(clippy::type_complexity)]
    fn invalid_key(&mut self) -> R<(Option<Vec<Stmt>>, Option<Vec<Stmt>>)> {
        let (mut on, mut not) = (None, None);
        if self.eat("INVALID") {
            self.eat("KEY");
            on = Some(self.block()?);
        }
        if self.is("NOT") && self.is_at(1, "INVALID") {
            self.i += 2;
            self.eat("KEY");
            not = Some(self.block()?);
        }
        Ok((on, not))
    }

    /// The program a CALL or CANCEL names: a literal, or an alphanumeric
    /// item that holds the name.
    fn call_target(&mut self, verb: &str) -> R<CallTarget> {
        let line = self.line();
        if self.tok().kind == Tk::Hex {
            return self.unsupported("a hexadecimal literal as the name of a program");
        }
        if self.tok().kind == Tk::Str {
            let name = self.tok().text.trim().to_string();
            self.i += 1;
            if name.is_empty() {
                return Err(Diag::syntax(
                    line,
                    format!("{} needs the name of a program", verb),
                ));
            }
            return Ok(CallTarget::Literal(name));
        }
        if self.tok().kind != Tk::Word {
            return self.syntax(format!(
                "{} needs the name of a program: a literal, or an item that holds it; found {}",
                verb,
                self.shown()
            ));
        }
        let r = self.item_ref()?;
        if self.prog.items[r.item].kind != Kind::Alnum {
            return Err(Diag::syntax(
                line,
                format!(
                    "{} {}: the item that holds the name of the program must be alphanumeric",
                    verb, r.text
                ),
            ));
        }
        Ok(CallTarget::Item(r))
    }

    fn record_ref(&mut self, verb: &str) -> R<Ref> {
        let line = self.line();
        let r = self.item_ref()?;
        let it = &self.prog.items[r.item];
        if it.parent.is_some() || !matches!(it.section, Section::File(_)) {
            return Err(Diag::syntax(
                line,
                format!(
                    "{} needs a level-01 record of a file, and {} is not one",
                    verb, r.text
                ),
            ));
        }
        Ok(r)
    }

    fn statement(&mut self) -> R<Stmt> {
        self.nest += 1;
        if self.nest > NEST_LIMIT {
            self.nest -= 1;
            return self.unsupported(format!(
                "statements or parentheses nested more than {} deep",
                NEST_LIMIT
            ));
        }
        let out = self.statement_inner();
        self.nest -= 1;
        out
    }

    fn statement_inner(&mut self) -> R<Stmt> {
        let line = self.line();
        let verb = self.tok().up.clone();
        if UNSUPPORTED_VERBS.contains(&verb.as_str()) {
            let what = match verb.as_str() {
                "NEXT" => {
                    "NEXT SENTENCE other than in place of the statements of an IF".to_string()
                }
                "EXEC" | "EXECUTE" => "EXEC (embedded SQL, CICS and the like)".to_string(),
                v => format!("the {} statement", v),
            };
            return self.unsupported(what);
        }
        self.i += 1;
        let id = self.prog.next_stmt_id;
        self.prog.next_stmt_id += 1;
        let kind = match verb.as_str() {
            "MOVE" => {
                if self.is_any(&["CORRESPONDING", "CORR"]) {
                    return self.unsupported("MOVE CORRESPONDING");
                }
                let length_of = self.is("LENGTH") && self.at(1).up == "OF";
                let src = if self.is("FUNCTION") && self.at(1).up == "CURRENT-DATE" {
                    self.current_date()?
                } else if length_of {
                    self.length_of()?
                } else {
                    self.operand()?
                };
                self.expect("TO")?;
                let mut dst = Vec::new();
                loop {
                    let mut r = self.item_ref()?;
                    self.odo_whole(&mut r, false);
                    if length_of && self.prog.items[r.item].shape().is_none() {
                        return Err(Diag::unsupported(
                            r.line,
                            format!(
                                "LENGTH OF moved to {}, which is not numeric (it is a number, of nine digits in binary, and is read as what a MOVE moves to a numeric item)",
                                r.text
                            ),
                        ));
                    }
                    let tr = self.is("TRUNCATED") && !self.names.contains_key("TRUNCATED");
                    if tr {
                        self.i += 1;
                    }
                    dst.push((r, tr));
                    if !(self.tok().kind == Tk::Word && self.names.contains_key(&self.tok().up)) {
                        break;
                    }
                }
                // As characters RETURN-CODE is four digits to the IBM
                // compiler and nine to GnuCOBOL.
                if self.is_return_code(&src)
                    && dst.iter().any(|(d, _)| !self.prog.items[d.item].is_num())
                {
                    return Err(Diag::unsupported(
                        line,
                        "MOVE of RETURN-CODE to an item that is not numeric (move it to a numeric item first)",
                    ));
                }
                for (d, _) in &dst {
                    self.edited_move(&src, d, line)?;
                }
                S::Move(src, dst)
            }
            "COMPUTE" => {
                let targets = self.targets()?;
                if !(self.is_op("=") || self.is("EQUAL")) {
                    return self.syntax(format!("'=' expected in COMPUTE, found {}", self.shown()));
                }
                self.i += 1;
                let el = self.line();
                let expr = self.expr()?;
                self.arith_ok(&expr, el)?;
                let (on_error, not_error) = self.size_handlers()?;
                self.eat("END-COMPUTE");
                S::Compute {
                    targets,
                    expr,
                    on_error,
                    not_error,
                }
            }
            "ADD" | "SUBTRACT" | "MULTIPLY" | "DIVIDE" => self.arith(&verb)?,
            "IF" => {
                let c = self.cond()?;
                self.eat("THEN");
                let then = match self.next_sentence()? {
                    Some(s) => vec![s],
                    None => self.block()?,
                };
                let els = if self.eat("ELSE") {
                    Some(match self.next_sentence()? {
                        Some(s) => vec![s],
                        None => self.block()?,
                    })
                } else {
                    None
                };
                if !self.eat("END-IF") && self.tok().kind != Tk::Dot {
                    return self.syntax(format!(
                        "END-IF or a period expected, found {}",
                        self.shown()
                    ));
                }
                S::If(c, then, els)
            }
            "EVALUATE" => self.evaluate()?,
            "PERFORM" => {
                let named = self.tok().kind == Tk::Word
                    && self.prog.para_index(&self.tok().text).is_some()
                    && !(self.is_at(1, "TIMES") && self.names.contains_key(&self.tok().up));
                if named {
                    let p = self.para()?;
                    let last = if self.eat_any(&["THRU", "THROUGH"]) {
                        let q = self.para()?;
                        if q < p {
                            return Err(Diag::syntax(
                                line,
                                "PERFORM THRU: the second paragraph comes before the first",
                            ));
                        }
                        self.end_of(q)
                    } else {
                        self.end_of(p)
                    };
                    let thru = if last == p { None } else { Some(last) };
                    S::PerformPara(p, thru, self.perf_ctl()?)
                } else {
                    let ctl = self.perf_ctl()?;
                    let body = self.block()?;
                    if !self.eat("END-PERFORM") {
                        if matches!(ctl, PerfCtl::Once)
                            && body.is_empty()
                            && self.tok().kind == Tk::Word
                        {
                            return self.syntax(format!("{} is not a paragraph", self.tok().text));
                        }
                        return self
                            .syntax(format!("END-PERFORM expected, found {}", self.shown()));
                    }
                    S::PerformInline(body, ctl)
                }
            }
            "GO" => {
                self.eat("TO");
                if self.tok().kind != Tk::Word {
                    return self.unsupported("GO TO without a paragraph (for ALTER)");
                }
                let p = self.para()?;
                if self.is("DEPENDING")
                    || (self.tok().kind == Tk::Word
                        && self.prog.para_index(&self.tok().text).is_some())
                {
                    return self.unsupported("GO TO ... DEPENDING ON");
                }
                S::GoTo(p)
            }
            "ALTER" => {
                let p = self.para()?;
                self.expect("TO")?;
                if self.eat("PROCEED") {
                    self.expect("TO")?;
                }
                let q = self.para()?;
                if self.tok().kind == Tk::Word && self.prog.para_index(&self.tok().text).is_some() {
                    return self
                        .unsupported("ALTER with more than one paragraph (write one ALTER each)");
                }
                S::Alter(p, q)
            }
            "OPEN" => {
                let mut list = Vec::new();
                while self.is_any(&["INPUT", "OUTPUT", "I-O", "EXTEND"]) {
                    let mode = match self.tok().up.as_str() {
                        "INPUT" => OpenMode::Input,
                        "OUTPUT" => OpenMode::Output,
                        "I-O" => OpenMode::IO,
                        _ => OpenMode::Extend,
                    };
                    self.i += 1;
                    let mut any = false;
                    while self.tok().kind == Tk::Word
                        && self.file_names.contains_key(&self.tok().up)
                    {
                        let f = self.file()?;
                        if mode == OpenMode::IO && self.prog.files[f].line_sequential {
                            return Err(Diag::unsupported(
                                line,
                                "OPEN I-O on a LINE SEQUENTIAL file",
                            ));
                        }
                        if mode == OpenMode::IO && self.prog.files[f].varying.is_some() {
                            return Err(Diag::unsupported(
                                line,
                                format!(
                                    "OPEN I-O of {}, a file of records of varying length (such a file is read or written, and REWRITE of its records is not read)",
                                    self.prog.files[f].name
                                ),
                            ));
                        }
                        list.push((mode, f));
                        any = true;
                    }
                    if !any {
                        return self
                            .syntax(format!("a file name expected, found {}", self.shown()));
                    }
                }
                if list.is_empty() {
                    return self.syntax("OPEN needs INPUT, OUTPUT, I-O or EXTEND");
                }
                S::Open(list)
            }
            "READ" => {
                let file = self.file()?;
                self.eat("NEXT");
                self.eat("RECORD");
                let into = if self.eat("INTO") {
                    let r = self.item_ref()?;
                    self.whole(&r, "READ ... INTO")?;
                    if self.prog.items[r.item].is_edited() {
                        return Err(Diag::unsupported(
                            line,
                            format!("READ ... INTO the numeric-edited item {}", r.text),
                        ));
                    }
                    Some(r)
                } else {
                    None
                };
                let (random, fname) = (
                    self.prog.files[file].random,
                    self.prog.files[file].name.clone(),
                );
                let mut key = None;
                if self.is("KEY") {
                    self.i += 1;
                    self.eat("IS");
                    let k = self.item_ref()?;
                    let fd = &self.prog.files[file];
                    let named = fd
                        .key
                        .iter()
                        .chain(&fd.alternates)
                        .any(|r| r.item == k.item);
                    if !random || !named || !k.subs.is_empty() || k.part.is_some() {
                        return Err(Diag::syntax(
                            line,
                            format!(
                                "READ {} KEY IS {}: KEY IS names the RECORD KEY or an ALTERNATE RECORD KEY of a file with ACCESS MODE RANDOM",
                                fname, k.text
                            ),
                        ));
                    }
                    key = Some(k);
                }
                let mut at_end = None;
                let mut not_at_end = None;
                if self.is("END") || (self.is("AT") && self.is_at(1, "END")) {
                    if random {
                        return Err(Diag::syntax(
                            line,
                            format!(
                                "READ {} ... AT END: with ACCESS MODE RANDOM a record is not found (INVALID KEY), not the end met",
                                fname
                            ),
                        ));
                    }
                    self.eat("AT");
                    self.i += 1;
                    at_end = Some(self.block()?);
                }
                if self.is("NOT")
                    && (self.is_at(1, "END") || (self.is_at(1, "AT") && self.is_at(2, "END")))
                {
                    self.i += 1;
                    self.eat("AT");
                    self.i += 1;
                    not_at_end = Some(self.block()?);
                }
                if self.is("INVALID") || (self.is("NOT") && self.is_at(1, "INVALID")) {
                    if !random {
                        return Err(Diag::syntax(
                            line,
                            format!(
                                "READ {} ... INVALID KEY: only a file with ACCESS MODE RANDOM is read by its key",
                                fname
                            ),
                        ));
                    }
                    let (on, not) = self.invalid_key()?;
                    at_end = on;
                    not_at_end = not;
                }
                self.eat("END-READ");
                S::Read {
                    file,
                    into,
                    key,
                    at_end,
                    not_at_end,
                }
            }
            "WRITE" | "REWRITE" => {
                let rec = self.record_ref(&verb)?;
                let from = if self.eat("FROM") {
                    let o = self.operand()?;
                    if let Operand::Ref(r) = &o {
                        self.whole(r, &format!("{} ... FROM", verb))?;
                    }
                    Some(o)
                } else {
                    None
                };
                if self.is_any(&["AFTER", "BEFORE", "AT", "END-OF-PAGE", "EOP"]) {
                    return self.unsupported(format!("{} ... {}", verb, self.tok().up));
                }
                let indexed = match self.prog.items[rec.item].section {
                    Section::File(f) => self.prog.files[f].indexed,
                    _ => false,
                };
                let (mut invalid, mut not_invalid) = (None, None);
                if self.is("INVALID") || (self.is("NOT") && self.is_at(1, "INVALID")) {
                    if !indexed {
                        return Err(Diag::syntax(
                            line,
                            format!(
                                "{} {} ... INVALID KEY: the file is not ORGANIZATION INDEXED and has no key",
                                verb, rec.text
                            ),
                        ));
                    }
                    (invalid, not_invalid) = self.invalid_key()?;
                }
                if verb == "WRITE" {
                    self.eat("END-WRITE");
                    S::Write {
                        rec,
                        from,
                        invalid,
                        not_invalid,
                    }
                } else {
                    if let Section::File(f) = self.prog.items[rec.item].section {
                        if self.prog.files[f].line_sequential {
                            return Err(Diag::unsupported(
                                line,
                                "REWRITE on a LINE SEQUENTIAL file",
                            ));
                        }
                        if self.prog.files[f].varying.is_some() {
                            return Err(Diag::unsupported(
                                line,
                                "REWRITE on a file of records of varying length",
                            ));
                        }
                    }
                    self.eat("END-REWRITE");
                    S::Rewrite {
                        rec,
                        from,
                        invalid,
                        not_invalid,
                    }
                }
            }
            "DELETE" => {
                if self.is("FILE") {
                    return self.unsupported("DELETE FILE");
                }
                let file = self.file()?;
                self.eat("RECORD");
                let f = &self.prog.files[file];
                let (indexed, random, fname) = (f.indexed, f.random, f.name.clone());
                if !indexed {
                    return Err(Diag::syntax(
                        line,
                        format!(
                            "DELETE {}: only a record of an ORGANIZATION INDEXED file can be deleted",
                            fname
                        ),
                    ));
                }
                let (mut invalid, mut not_invalid) = (None, None);
                if self.is("INVALID") || (self.is("NOT") && self.is_at(1, "INVALID")) {
                    if !random {
                        return Err(Diag::syntax(
                            line,
                            format!(
                                "DELETE {} ... INVALID KEY: with ACCESS MODE SEQUENTIAL the record deleted is the one last read, and no key is looked for",
                                fname
                            ),
                        ));
                    }
                    (invalid, not_invalid) = self.invalid_key()?;
                }
                self.eat("END-DELETE");
                S::Delete {
                    file,
                    invalid,
                    not_invalid,
                }
            }
            "CALL" => {
                let target = self.call_target("CALL")?;
                let mut args = Vec::new();
                if self.eat("USING") {
                    let mut by = By::Reference;
                    loop {
                        if self.is("BY") && self.is_at(1, "REFERENCE") {
                            self.i += 2;
                            by = By::Reference;
                        } else if self.is("BY") && self.is_at(1, "CONTENT") {
                            self.i += 2;
                            by = By::Content;
                        } else if self.is("REFERENCE") && !self.names.contains_key("REFERENCE") {
                            self.i += 1;
                            by = By::Reference;
                        } else if self.is("CONTENT") && !self.names.contains_key("CONTENT") {
                            self.i += 1;
                            by = By::Content;
                        } else if self.is("VALUE") || (self.is("BY") && self.is_at(1, "VALUE")) {
                            return self.unsupported("CALL ... USING BY VALUE");
                        }
                        if self.is_any(&["OMITTED", "ADDRESS", "LENGTH"]) {
                            return self
                                .unsupported(format!("{} as an argument of CALL", self.tok().up));
                        }
                        let literal = matches!(self.tok().kind, Tk::Num | Tk::Str | Tk::Hex)
                            || (self.tok().kind == Tk::Op && self.at(1).kind == Tk::Num);
                        let named = self.tok().kind == Tk::Word
                            && (self.names.contains_key(&self.tok().up)
                                || self.file_names.contains_key(&self.tok().up));
                        if !literal && !named {
                            break;
                        }
                        let at = self.line();
                        let mut o = self.operand()?;
                        if let Operand::Ref(r) = &mut o {
                            if by == By::Reference {
                                self.odo_whole(r, true);
                            }
                            let what = if by == By::Content {
                                "passing BY CONTENT to a called program"
                            } else {
                                "passing to a called program"
                            };
                            self.whole(r, what)?;
                        }
                        if by == By::Reference && !matches!(o, Operand::Ref(_)) {
                            return Err(Diag::syntax(
                                at,
                                "a literal is passed BY CONTENT; BY REFERENCE needs a data item",
                            ));
                        }
                        if self.is_return_code(&o) {
                            return Err(Diag::unsupported(
                                at,
                                "RETURN-CODE as an argument of CALL (it is two bytes to the IBM compiler and four to GnuCOBOL; move it to an item and pass that)",
                            ));
                        }
                        if matches!(o, Operand::Fig(_) | Operand::Num(_)) {
                            // How such a literal is laid out for the
                            // called program is the compiler's choice.
                            return Err(Diag::unsupported(
                                at,
                                "a numeric literal or a figurative constant as an argument of CALL (move it to an item and pass that)",
                            ));
                        }
                        args.push((by, o));
                    }
                    if args.is_empty() {
                        return self.syntax(format!(
                            "CALL ... USING needs an argument, found {}",
                            self.shown()
                        ));
                    }
                }
                if self.is_any(&["RETURNING", "GIVING"]) {
                    return self.unsupported(format!("CALL ... {}", self.tok().up));
                }
                let mut on_exception = None;
                let mut not_exception = None;
                let is_on = |p: &P, k: usize| p.is_at(k, "EXCEPTION") || p.is_at(k, "OVERFLOW");
                if is_on(self, 0) || (self.is("ON") && is_on(self, 1)) {
                    self.eat("ON");
                    self.i += 1;
                    on_exception = Some(self.block()?);
                }
                if self.is("NOT")
                    && (self.is_at(1, "EXCEPTION")
                        || (self.is_at(1, "ON") && self.is_at(2, "EXCEPTION")))
                {
                    self.i += 1;
                    self.eat("ON");
                    self.i += 1;
                    not_exception = Some(self.block()?);
                }
                self.eat("END-CALL");
                S::Call {
                    target,
                    args,
                    on_exception,
                    not_exception,
                }
            }
            "STRING" => {
                let mut groups = Vec::new();
                loop {
                    let mut fields = Vec::new();
                    while self.operand_starts() {
                        let at = self.line();
                        let o = self.operand()?;
                        self.string_field(&o, at, "a sending field")?;
                        fields.push(o);
                    }
                    if fields.is_empty() {
                        break;
                    }
                    if !self.eat("DELIMITED") {
                        return self.syntax(format!(
                            "DELIMITED BY expected after the sending fields of STRING, found {}",
                            self.shown()
                        ));
                    }
                    self.eat("BY");
                    let by = if self.eat("SIZE") {
                        None
                    } else {
                        let at = self.line();
                        let o = self.operand()?;
                        self.string_field(&o, at, "a delimiter")?;
                        Some(o)
                    };
                    groups.push((fields, by));
                }
                if groups.is_empty() {
                    return self.syntax(format!(
                        "STRING needs a sending field, found {}",
                        self.shown()
                    ));
                }
                self.expect("INTO")?;
                let into = self.item_ref()?;
                self.whole(&into, "STRING ... INTO")?;
                let pointer = if self.is("POINTER") || (self.is("WITH") && self.is_at(1, "POINTER"))
                {
                    self.eat("WITH");
                    self.i += 1;
                    Some(self.item_ref()?)
                } else {
                    None
                };
                self.string_receiver(&groups, &into, pointer.as_ref())?;
                let mut overflow = None;
                let mut not_overflow = None;
                if self.is("OVERFLOW") || (self.is("ON") && self.is_at(1, "OVERFLOW")) {
                    self.eat("ON");
                    self.i += 1;
                    overflow = Some(self.block()?);
                }
                if self.is("NOT")
                    && (self.is_at(1, "OVERFLOW")
                        || (self.is_at(1, "ON") && self.is_at(2, "OVERFLOW")))
                {
                    self.i += 1;
                    self.eat("ON");
                    self.i += 1;
                    not_overflow = Some(self.block()?);
                }
                self.eat("END-STRING");
                S::StringInto {
                    groups,
                    into,
                    pointer,
                    overflow,
                    not_overflow,
                }
            }
            "ACCEPT" => {
                let target = self.item_ref()?;
                self.whole(&target, "ACCEPT")?;
                let from = if self.eat("FROM") {
                    let word = self.tok().up.clone();
                    self.i += 1;
                    match word.as_str() {
                        "DATE" if self.eat("YYYYMMDD") => AcceptFrom::Date8,
                        "DATE" => AcceptFrom::Date,
                        "DAY" if self.eat("YYYYDDD") => AcceptFrom::Day7,
                        "DAY" => AcceptFrom::Day,
                        "DAY-OF-WEEK" => AcceptFrom::DayOfWeek,
                        "TIME" => AcceptFrom::Time,
                        "SYSIN" | "SYSIPT" => AcceptFrom::Sysin(true),
                        other => {
                            return Err(Diag::unsupported(
                                line,
                                format!(
                                "ACCEPT ... FROM {} (only DATE, DAY, DAY-OF-WEEK, TIME and SYSIN)",
                                other
                            ),
                            ))
                        }
                    }
                } else {
                    AcceptFrom::Sysin(false)
                };
                if self.is_any(&["ON", "EXCEPTION", "END-ACCEPT"])
                    || (self.is("NOT") && (self.is_at(1, "ON") || self.is_at(1, "EXCEPTION")))
                {
                    return self.unsupported(format!("ACCEPT ... {}", self.tok().up));
                }
                let it = &self.prog.items[target.item];
                if Some(target.item) == self.prog.return_code {
                    return Err(Diag::unsupported(line, "ACCEPT of RETURN-CODE"));
                }
                if it.is_edited() {
                    return Err(Diag::unsupported(
                        line,
                        format!("ACCEPT of the numeric-edited item {}", target.text),
                    ));
                }
                if matches!(from, AcceptFrom::Sysin(_)) && it.is_num() {
                    return Err(Diag::unsupported(
                        line,
                        format!(
                            "ACCEPT of the numeric item {} from the system input: the IBM compiler puts the characters into it as they are, and GnuCOBOL makes a number of them (accept an alphanumeric item, and move it once it is known to be numeric)",
                            target.text
                        ),
                    ));
                }
                S::Accept(target, from)
            }
            "INITIALIZE" => {
                let mut list = vec![self.item_ref()?];
                while self.tok().kind == Tk::Word && self.names.contains_key(&self.tok().up) {
                    list.push(self.item_ref()?);
                }
                for r in &list {
                    self.whole(r, "INITIALIZE")?;
                }
                if self.is_any(&[
                    "REPLACING",
                    "WITH",
                    "FILLER",
                    "ALL",
                    "TO",
                    "THEN",
                    "DEFAULT",
                ]) {
                    return self.unsupported(format!(
                        "INITIALIZE ... {} (only INITIALIZE of items, each to zero or spaces)",
                        self.tok().up
                    ));
                }
                for r in &list {
                    if Some(r.item) == self.prog.return_code {
                        return Err(Diag::unsupported(line, "INITIALIZE of RETURN-CODE"));
                    }
                }
                S::Initialize(list)
            }
            "CANCEL" => {
                let mut list = vec![self.call_target("CANCEL")?];
                while matches!(self.tok().kind, Tk::Str | Tk::Hex)
                    || (self.tok().kind == Tk::Word && self.names.contains_key(&self.tok().up))
                {
                    list.push(self.call_target("CANCEL")?);
                }
                S::Cancel(list)
            }
            "CLOSE" => {
                let mut list = Vec::new();
                while self.tok().kind == Tk::Word && self.file_names.contains_key(&self.tok().up) {
                    list.push(self.file()?);
                    if self.is_any(&["WITH", "LOCK", "REEL", "UNIT", "NO"]) {
                        return self.unsupported(format!("CLOSE ... {}", self.tok().up));
                    }
                }
                if list.is_empty() {
                    return self.syntax(format!("a file name expected, found {}", self.shown()));
                }
                S::Close(list)
            }
            "DISPLAY" => {
                let mut ops = Vec::new();
                while self.operand_starts() {
                    ops.push(self.operand()?);
                }
                if ops.is_empty() {
                    return self.syntax(format!(
                        "DISPLAY needs something to display, found {}",
                        self.shown()
                    ));
                }
                if ops.iter().any(|o| self.is_return_code(o)) {
                    return Err(Diag::unsupported(
                        line,
                        "DISPLAY of RETURN-CODE: it is four digits to the IBM compiler and nine to GnuCOBOL (move it to a numeric item and display that)",
                    ));
                }
                if self.eat("UPON") && !self.eat_any(&["CONSOLE", "SYSOUT"]) {
                    return self.unsupported(format!("DISPLAY UPON {}", self.tok().up));
                }
                let mut no_adv = false;
                if self.is("NO") || (self.is("WITH") && self.is_at(1, "NO")) {
                    self.eat("WITH");
                    self.i += 1;
                    self.expect("ADVANCING")?;
                    no_adv = true;
                }
                self.eat("END-DISPLAY");
                S::Display(ops, no_adv)
            }
            "STOP" => {
                if !self.eat("RUN") {
                    return self.unsupported("STOP literal");
                }
                S::StopRun
            }
            "GOBACK" => S::Goback,
            "EXIT" => {
                if self.is_any(&["PERFORM", "METHOD", "FUNCTION"]) {
                    return self.unsupported(format!("EXIT {}", self.tok().up));
                }
                if self.eat("PARAGRAPH") {
                    // The landing after this paragraph, put there when
                    // the names were read.
                    let to = self.cur_para + 1;
                    return match self.prog.paras.get(to) {
                        Some(p) if p.landing => Ok(Stmt {
                            id,
                            line,
                            period: false,
                            generated: false,
                            kind: S::ExitTo(to, false),
                        }),
                        _ => self.syntax("EXIT PARAGRAPH where no paragraph could be made out"),
                    };
                }
                if self.eat("SECTION") {
                    let to = self
                        .cur_section
                        .and_then(|s| self.prog.paras[s].section_end)
                        .filter(|&e| self.prog.paras[e].ends_section);
                    return match to {
                        Some(to) => Ok(Stmt {
                            id,
                            line,
                            period: false,
                            generated: false,
                            kind: S::ExitTo(to, true),
                        }),
                        None => Err(Diag::syntax(line, "EXIT SECTION outside every section")),
                    };
                }
                if self.eat("PROGRAM") {
                    S::Goback
                } else {
                    S::Exit
                }
            }
            "CONTINUE" => S::Continue,
            "SET" => {
                let mut list = Vec::new();
                while self.known_name() {
                    match self.reference()? {
                        (Found::Cond(c), r) => list.push((c, r)),
                        _ => {
                            return Err(Diag::unsupported(
                                line,
                                "SET for anything but a condition name TO TRUE",
                            ))
                        }
                    }
                }
                if list.is_empty() {
                    return self.unsupported("SET for anything but a condition name TO TRUE");
                }
                self.expect("TO")?;
                if !self.eat("TRUE") {
                    return self.unsupported("SET condition TO FALSE");
                }
                S::SetTrue(list)
            }
            "VALIDATE" => {
                let target = self.item_ref()?;
                self.whole(&target, "VALIDATE")?;
                let root = self.prog.root(target.item);
                if !self.prog.items[root].untrusted {
                    return Err(Diag::syntax(
                        line,
                        format!("VALIDATE {}: it is not in an UNTRUSTED record", target.text),
                    ));
                }
                let mut all = self.prog.descendants(target.item);
                all.push(target.item);
                all.extend(self.prog.ancestors(target.item));
                if all.iter().any(|&d| self.prog.items[d].occurs.is_some()) {
                    return Err(Diag::unsupported(
                        line,
                        "VALIDATE of data in a table (OCCURS)",
                    ));
                }
                // VALIDATE becomes a test of each numeric item, by its
                // name: an item that shares its name, and what is above
                // it, with another cannot be named.
                let unnamed = self.prog.validate_set(target.item).into_iter().find(|&f| {
                    let it = &self.prog.items[f];
                    it.is_num() && !it.is_filler() && !self.prog.nameable(f)
                });
                if let Some(f) = unnamed {
                    return Err(Diag::syntax(
                        line,
                        format!(
                            "VALIDATE {}: {} is the name of more than one item there, and nothing tells them apart; VALIDATE tests each numeric item by its name",
                            target.text, self.prog.items[f].name
                        ),
                    ));
                }
                self.eat("ON");
                self.expect("INVALID")?;
                let invalid = self.block()?;
                let mut not_invalid = Vec::new();
                if self.is("NOT") {
                    self.i += 1;
                    self.eat("ON");
                    self.expect("INVALID")?;
                    not_invalid = self.block()?;
                }
                self.expect("END-VALIDATE")?;
                S::Validate {
                    target,
                    invalid,
                    not_invalid,
                }
            }
            _ => return Err(Diag::syntax(line, format!("{} is not a statement", verb))),
        };
        Ok(Stmt {
            id,
            line,
            period: false,
            generated: false,
            kind,
        })
    }

    /// A MOVE that has a numeric-edited item on one side. Into one, a
    /// number is moved and written out by the PICTURE. Out of one, its
    /// characters are moved as they stand.
    fn edited_move(&self, src: &Operand, dst: &Ref, line: Line) -> R<()> {
        let d = &self.prog.items[dst.item];
        let from_edited = match src {
            Operand::Ref(r) => self.prog.items[r.item].is_edited(),
            _ => false,
        };
        if d.is_edited() {
            let number = match src {
                Operand::Num(_) | Operand::Fig(Fig::Zero) => true,
                Operand::Ref(r) => self.prog.items[r.item].is_num(),
                _ => false,
            };
            if number {
                return Ok(());
            }
            if matches!(src, Operand::Fig(Fig::Space)) {
                // "Alphabetic and SPACE sending item ... Numeric-edited:
                // No", in the table of valid and invalid elementary moves.
                return Err(Diag::syntax(
                    line,
                    format!(
                        "MOVE SPACE TO {}: SPACE cannot be moved to a numeric-edited item (move ZERO to it, or SPACES to the group it is in)",
                        dst.text
                    ),
                ));
            }
            return Err(Diag::unsupported(
                line,
                format!(
                    "MOVE of what is not a number to the numeric-edited item {} (characters are taken there for a whole number, and a numeric-edited item is de-edited)",
                    dst.text
                ),
            ));
        }
        if from_edited && d.is_num() {
            return Err(Diag::unsupported(
                line,
                format!(
                    "MOVE of a numeric-edited item to the numeric item {} (de-editing)",
                    dst.text
                ),
            ));
        }
        Ok(())
    }

    /// NEXT SENTENCE where the statements of an IF would stand, and in
    /// their place: "IF condition-1 THEN { statement-1 | NEXT SENTENCE }".
    fn next_sentence(&mut self) -> R<Option<Stmt>> {
        if !(self.is("NEXT") && self.is_at(1, "SENTENCE")) {
            return Ok(None);
        }
        let line = self.line();
        self.i += 2;
        let id = self.prog.next_stmt_id;
        self.prog.next_stmt_id += 1;
        Ok(Some(Stmt {
            id,
            line,
            period: false,
            generated: false,
            kind: S::NextSentence,
        }))
    }

    fn arith(&mut self, verb: &str) -> R<S> {
        if self.is_any(&["CORRESPONDING", "CORR"]) {
            return self.unsupported(format!("{} CORRESPONDING", verb));
        }
        let (v, link): (Verb, &[&str]) = match verb {
            "ADD" => (Verb::Add, &["TO"]),
            "SUBTRACT" => (Verb::Subtract, &["FROM"]),
            "MULTIPLY" => (Verb::Multiply, &["BY"]),
            _ => (Verb::Divide, &["INTO", "BY"]),
        };
        let mut a = Arith {
            verb: v,
            ops: Vec::new(),
            second: None,
            by: false,
            giving: false,
            targets: Vec::new(),
            remainder: None,
            on_error: None,
            not_error: None,
        };
        a.ops
            .push(self.numeric_operand("an operand of arithmetic")?);
        while self.operand_starts() {
            a.ops
                .push(self.numeric_operand("an operand of arithmetic")?);
        }
        if v != Verb::Add && v != Verb::Subtract && a.ops.len() != 1 {
            return self.syntax(format!(
                "{} takes one operand before {}",
                verb,
                link.join(" or ")
            ));
        }
        if self.is_any(link) {
            a.by = self.is("BY") && v == Verb::Divide;
            self.i += 1;
            // Either a receiver, or with GIVING the second operand.
            let save = self.i;
            let line = self.line();
            let o = self.operand()?;
            if self.is("GIVING") {
                self.need_numeric(&o, line, "an operand of arithmetic")?;
                a.second = Some(o);
            } else {
                self.i = save;
                a.targets = self.targets()?;
            }
        } else if v != Verb::Add {
            return self.syntax(format!(
                "{} expected, found {}",
                link.join(" or "),
                self.shown()
            ));
        }
        if self.eat("GIVING") {
            a.giving = true;
            a.targets = self.targets()?;
            if self.eat("REMAINDER") {
                if v != Verb::Divide {
                    return self.syntax("REMAINDER belongs to DIVIDE");
                }
                let line = self.line();
                let r = self.item_ref()?;
                if !self.prog.items[r.item].is_num() {
                    return Err(Diag::syntax(
                        line,
                        format!("the REMAINDER {} is not numeric", r.text),
                    ));
                }
                if a.targets.len() != 1 {
                    return Err(Diag::syntax(
                        line,
                        "DIVIDE with REMAINDER takes one GIVING item",
                    ));
                }
                a.remainder = Some(r);
            }
        } else if a.by {
            return self.syntax("DIVIDE ... BY needs GIVING");
        }
        if a.targets.is_empty() {
            return self.syntax(format!("{} has nothing to receive the result", verb));
        }
        let (on, not) = self.size_handlers()?;
        a.on_error = on;
        a.not_error = not;
        self.eat(&format!("END-{}", verb));
        Ok(S::Arith(a))
    }

    fn evaluate(&mut self) -> R<S> {
        let subject = if self.eat("TRUE") {
            EvalSubject::True
        } else if self.eat("FALSE") {
            EvalSubject::False
        } else {
            EvalSubject::Expr(self.expr()?)
        };
        if self.is("ALSO") {
            return self.unsupported("EVALUATE ... ALSO");
        }
        let mut whens = Vec::new();
        let mut other = None;
        while self.is("WHEN") {
            if self.is_at(1, "OTHER") {
                self.i += 2;
                other = Some(self.block()?);
                break;
            }
            let mut items = Vec::new();
            while self.eat("WHEN") {
                if self.is("OTHER") {
                    return self.syntax("WHEN OTHER cannot share statements with another WHEN");
                }
                let item = if self.eat("ANY") {
                    WhenItem::Any
                } else if matches!(subject, EvalSubject::Expr(_)) {
                    let not = self.eat("NOT");
                    let lo = self.expr()?;
                    let hi = if self.eat_any(&["THRU", "THROUGH"]) {
                        Some(self.expr()?)
                    } else {
                        None
                    };
                    WhenItem::Value(not, lo, hi)
                } else {
                    WhenItem::Cond(self.cond()?)
                };
                if self.is("ALSO") {
                    return self.unsupported("EVALUATE ... ALSO");
                }
                items.push(item);
            }
            whens.push((items, self.block()?));
        }
        if whens.is_empty() && other.is_none() {
            return self.syntax("EVALUATE needs a WHEN");
        }
        if !self.eat("END-EVALUATE") && self.tok().kind != Tk::Dot {
            return self.syntax(format!(
                "END-EVALUATE or a period expected, found {}",
                self.shown()
            ));
        }
        Ok(S::Evaluate {
            subject,
            whens,
            other,
        })
    }
}

fn pic_len(pic: &str) -> usize {
    let b = pic.as_bytes();
    let mut n = 0usize;
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'(' {
            let end = pic[i..].find(')').map(|p| i + p).unwrap_or(b.len());
            let rep: usize = pic[i + 1..end].parse().unwrap_or(1);
            n += rep.saturating_sub(1);
            i = end + 1;
        } else {
            if b[i] == b'X' || b[i] == b'9' {
                n += 1;
            }
            i += 1;
        }
    }
    n
}

/// PIC 9 / S9 / V / X only; anything else is refused.
fn parse_pic(pic: &str, line: Line) -> R<(Kind, Option<crate::edit::Edit>)> {
    let upper = pic.to_ascii_uppercase();
    if crate::edit::is_edited(&upper) {
        if upper.contains(['X', 'A']) {
            return Err(Diag::unsupported(
                line,
                format!("PICTURE {} (an alphanumeric-edited item)", pic),
            ));
        }
        return match crate::edit::parse(&upper) {
            Ok(e) => Ok((
                Kind::Edited {
                    digits: e.digits,
                    scale: e.scale,
                    signed: e.signed,
                },
                Some(e),
            )),
            Err(why) if why.contains("is not read") => {
                Err(Diag::unsupported(line, format!("PICTURE {}: {}", pic, why)))
            }
            Err(why) => Err(Diag::syntax(line, format!("PICTURE {}: {}", pic, why))),
        };
    }
    let b = pic.as_bytes();
    let mut i = 0;
    let mut signed = false;
    let (mut int, mut frac, mut alnum) = (0u32, 0u32, 0u32);
    let mut seen_v = false;
    if !b.is_empty() && b[0] == b'S' {
        signed = true;
        i = 1;
    }
    while i < b.len() {
        let c = b[i];
        i += 1;
        let mut rep = 1u32;
        if i < b.len() && b[i] == b'(' {
            let end = match pic[i..].find(')') {
                Some(p) => i + p,
                None => {
                    return Err(Diag::syntax(
                        line,
                        format!("PICTURE {}: '(' is not closed", pic),
                    ))
                }
            };
            rep = match pic[i + 1..end].parse() {
                Ok(r) if r > 0 => r,
                _ => {
                    return Err(Diag::syntax(
                        line,
                        format!("PICTURE {}: a bad repeat count", pic),
                    ))
                }
            };
            i = end + 1;
        }
        match c {
            b'9' => {
                if seen_v {
                    frac += rep
                } else {
                    int += rep
                }
            }
            b'V' => {
                if seen_v || rep != 1 {
                    return Err(Diag::syntax(
                        line,
                        format!("PICTURE {}: more than one V", pic),
                    ));
                }
                seen_v = true;
            }
            b'X' => alnum += rep,
            _ => {
                return Err(Diag::unsupported(
                    line,
                    format!(
                        "PICTURE {} (only 9, S, V and X; '{}' is not one of them)",
                        pic, c as char
                    ),
                ))
            }
        }
    }
    if alnum > 0 {
        if int + frac > 0 || signed || seen_v {
            return Err(Diag::unsupported(
                line,
                format!("PICTURE {} (X mixed with 9, S or V)", pic),
            ));
        }
        return Ok((Kind::Alnum, None));
    }
    if int + frac == 0 {
        return Err(Diag::syntax(line, format!("PICTURE {} holds nothing", pic)));
    }
    if int + frac > 18 {
        return Err(Diag::unsupported(
            line,
            format!("PICTURE {}: more than 18 digits", pic),
        ));
    }
    Ok((
        Kind::Num {
            digits: int + frac,
            scale: frac,
            signed,
        },
        None,
    ))
}
