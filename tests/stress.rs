// SPDX-License-Identifier: AGPL-3.0-only
//! Stress tests, at three strengths. COBNEO_STRESS=weak (the default, what
//! `cargo test` runs), medium or strong.
//!
//! - Fuzzing: sources damaged at random. COBOL Neo must answer each with a
//!   translation or an error, never a panic, and a translation must run in
//!   the reference interpreter without a panic either.
//! - Soundness: generated programs with loops, tables, branches and
//!   paragraphs. What a run is seen to do (digits dropped, storage read
//!   before it was set) must have been reported by the check for it; a
//!   subscript must never leave its table without a generated check
//!   stopping the program; and GnuCOBOL must agree with the interpreter.
//! - Scale: long programs, deep nesting, large tables, within a time.
mod common;

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

use cobol_neo::diag::{Diag, Level, Sev};

struct Strength {
    name: &'static str,
    /// Damaged sources.
    mutants: u64,
    /// Generated programs run in the interpreter with the monitor.
    programs: u64,
    /// Of those, how many are also compiled and run by GnuCOBOL.
    compiled: u64,
    /// Statements of the long program.
    statements: usize,
    /// Depth of the nested IF.
    depth: usize,
    /// Elements of the large table (one dimension), and its square root
    /// for the two-dimensional one.
    table: usize,
}

fn strength() -> Strength {
    match std::env::var("COBNEO_STRESS")
        .unwrap_or_else(|_| "weak".into())
        .as_str()
    {
        "weak" => Strength {
            name: "weak",
            mutants: 3_000,
            programs: 150,
            compiled: 12,
            statements: 2_000,
            depth: 40,
            table: 10_000,
        },
        "medium" => Strength {
            name: "medium",
            mutants: 40_000,
            programs: 2_000,
            compiled: 80,
            statements: 20_000,
            depth: 150,
            table: 250_000,
        },
        "strong" => Strength {
            name: "strong",
            mutants: 400_000,
            programs: 20_000,
            compiled: 400,
            statements: 100_000,
            depth: 2_000,
            table: 1_000_000,
        },
        other => panic!("COBNEO_STRESS={}: use weak, medium or strong", other),
    }
}

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        let mut r = Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1);
        for _ in 0..8 {
            r.next();
        }
        r
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545F4914F6CDD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.below(xs.len() as u64) as usize]
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

// ---- fuzzing ----

fn corpus() -> Vec<String> {
    let mut out = Vec::new();
    for dir in [
        "tests/programs",
        "tests/legacy",
        "tests/crypto",
        "tests/refused",
        "examples",
    ] {
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        names.sort();
        for p in names {
            out.push(std::fs::read_to_string(p).unwrap());
        }
    }
    out
}

const WORDS: [&str; 78] = [
    "ACCEPT",
    "INITIALIZE",
    "EXIT",
    "(1:2)",
    "CALL",
    "CANCEL",
    "USING",
    "CONTENT",
    "LINKAGE",
    "GOBACK",
    "COPY",
    "REPLACING",
    "BY",
    "==",
    "MOVE",
    "TO",
    "COMPUTE",
    "=",
    "+",
    "-",
    "*",
    "/",
    "(",
    ")",
    ".",
    "IF",
    "ELSE",
    "END-IF",
    "PERFORM",
    "END-PERFORM",
    "UNTIL",
    "VARYING",
    "FROM",
    "BY",
    "TIMES",
    "THRU",
    "GO",
    "EVALUATE",
    "WHEN",
    "OTHER",
    "END-EVALUATE",
    "READ",
    "WRITE",
    "OPEN",
    "CLOSE",
    "INPUT",
    "OUTPUT",
    "AT",
    "END",
    "NOT",
    "AND",
    "OR",
    "DISPLAY",
    "STOP",
    "RUN",
    "PIC",
    "9(3)",
    "X(4)",
    "S9(5)V99",
    "VALUE",
    "OCCURS",
    "REDEFINES",
    "COMP-3",
    "01",
    "05",
    "88",
    "ZERO",
    "SPACES",
    "ROUNDED",
    "TRUNCATED",
    "VALIDATE",
    "INVALID",
    "UNTRUSTED",
    "\"A\"",
    // Literals in hexadecimal notation, two of them not literals.
    "X\"C1C2\"",
    "X'0d0A'",
    "X\"4\"",
    "X\"4G\"",
];

fn mutate(src: &str, r: &mut Rng) -> String {
    let mut lines: Vec<String> = src.lines().map(String::from).collect();
    for _ in 0..1 + r.below(3) {
        if lines.is_empty() {
            break;
        }
        let at = r.below(lines.len() as u64) as usize;
        match r.below(10) {
            0 => {
                lines.remove(at);
            }
            9 => {
                // A COPY of one of the copybooks of `fuzz_library`, or of
                // none; with REPLACING or without.
                let name = *r.pick(&["BOOK1", "BOOK2", "BOOK3", "BOOK4", "BOOK5", "BOOK6", "NONE"]);
                let replacing = *r.pick(&[
                    "",
                    "",
                    " REPLACING ==:T:== BY ==WS==",
                    " REPLACING A BY B 1 BY 2",
                    " REPLACING ==MOVE 1== BY ====",
                    " REPLACING == BY",
                    " REPLACING LEADING ==A== BY ==B==",
                ]);
                lines.insert(at, format!("       COPY {}{}.", name, replacing));
            }
            1 => {
                let l = lines[at].clone();
                lines.insert(at, l);
            }
            2 => {
                let other = r.below(lines.len() as u64) as usize;
                lines.swap(at, other);
            }
            3 | 4 => {
                // One word for another.
                let mut words: Vec<String> = lines[at].split(' ').map(String::from).collect();
                let spots: Vec<usize> =
                    (0..words.len()).filter(|&k| !words[k].is_empty()).collect();
                if !spots.is_empty() {
                    let k = *r.pick(&spots);
                    words[k] = r.pick(&WORDS).to_string();
                    lines[at] = words.join(" ");
                }
            }
            5 => {
                // A word dropped.
                let mut words: Vec<&str> = lines[at].split(' ').collect();
                let spots: Vec<usize> =
                    (0..words.len()).filter(|&k| !words[k].is_empty()).collect();
                if !spots.is_empty() {
                    words[*r.pick(&spots)] = "";
                }
                lines[at] = words.join(" ");
            }
            6 => {
                // A character changed.
                let mut chars: Vec<char> = lines[at].chars().collect();
                if !chars.is_empty() {
                    let k = r.below(chars.len() as u64) as usize;
                    chars[k] = *r.pick(&[
                        '"', '\'', '.', '(', ')', '-', '*', ' ', '9', 'X', ':', '=', 'Z', '0', '\t',
                    ]);
                    lines[at] = chars.into_iter().collect();
                }
            }
            7 => {
                // A statement from somewhere else in the program.
                let other = r.below(lines.len() as u64) as usize;
                let l = lines[other].clone();
                lines.insert(at, l);
            }
            _ => lines.truncate(at + 1),
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Copybooks for the damaged sources to copy: sound ones, and ones that
/// are damaged themselves.
fn fuzz_library() -> cobol_neo::copy::Books {
    common::library(&[
        (
            "BOOK1",
            "       01  :T:-A PIC 9(3) VALUE 1.\n       01  :T:-B PIC X(4).\n",
        ),
        (
            "BOOK2",
            "           MOVE 1 TO A\n           DISPLAY A \" \" B.\n",
        ),
        ("BOOK3", "       01  C PIC 9.\n       COPY BOOK3.\n"),
        ("BOOK4", "           DISPLAY \"NOT CLOSED.\n"),
        (
            "BOOK5",
            "       COPY BOOK1 REPLACING ==:T:== BY ==X==.\n      * A comment.\n",
        ),
        ("BOOK6", "\n       COPY BOOK2.\n           STOP RUN.\n"),
    ])
}

/// The translation of a damaged source that was translated, read again
/// as a source of its own: it must be read, and run as the source runs.
/// Each of the two runs has a directory of its own, so that neither finds
/// what another left. None where the run of the source is cut off for
/// not ending: there is nothing to hold the other against.
const AS_IT_IS: &str = "a check of a binary item that holds more than its PICTURE";

fn fuzz_read_again(
    b: &cobol_neo::Built,
    world: &cobol_neo::interp::World,
) -> Option<Result<(), String>> {
    let first_dir = common::workdir("stress-fuzz-first");
    let first = cobol_neo::interp::run_in(&b.lowered, &[], &first_dir, 3_000, world);
    let endless = |e: &Option<String>| {
        e.as_ref()
            .is_some_and(|e| e.contains("does not seem to end"))
    };
    if endless(&first.error) {
        return None;
    }
    let again = match cobol_neo::build(&b.output.cobol, "fuzz-again.cbl", Level::Warn) {
        Ok(a) => a,
        Err(d) => {
            return Some(Err(format!(
                "the translation is not read again: {}\n---- the translation ----\n{}",
                d.iter()
                    .map(|d| d.render("fuzz-again.cbl"))
                    .collect::<Vec<_>>()
                    .join("\n"),
                b.output.cobol
            )))
        }
    };
    let again_dir = common::workdir("stress-fuzz-again");
    // Ten times the statements: what is generated runs again as written.
    let second = cobol_neo::interp::run_in(&again.lowered, &[], &again_dir, 30_000, world);
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let same = first.stdout == second.stdout
        && first.code == second.code
        && first.error.is_some() == second.error.is_some()
        && common::files_in(&first_dir) == common::files_in(&again_dir);
    if same {
        return Some(Ok(()));
    }
    // A check COBOL Neo wrote reads a binary item as it is, and stops
    // the run where it holds more than its PICTURE has digits for (a
    // subscript, or the object of OCCURS DEPENDING ON, set through its
    // group). Read again, the check is a statement like any other, and
    // such a read is one the interpreter does not define: it stops
    // there, having displayed the same up to it. See "Read again" in
    // docs/stress-tests.md.
    let check_stopped = first.error.is_none()
        && first.code == 16
        && text(&first.stdout)
            .lines()
            .last()
            .is_some_and(|l| l.starts_with("COBOL-NEO:"));
    let not_defined = second
        .error
        .as_ref()
        .is_some_and(|e| e.contains("does not hold a number"));
    if check_stopped && not_defined && first.stdout.starts_with(&second.stdout) {
        return Some(Err(AS_IT_IS.to_string()));
    }
    Some(Err(format!(
        "read again, the translation does something else\n---- the source displays (exit {}, {:?}) ----\n{}---- its translation, read again (exit {}, {:?}) ----\n{}---- the translation ----\n{}",
        first.code,
        first.error,
        text(&first.stdout),
        second.code,
        second.error,
        text(&second.stdout),
        b.output.cobol
    )))
}

#[test]
fn damaged_sources_get_an_answer_not_a_panic() {
    let s = strength();
    let corpus = corpus();
    let dir = common::workdir("stress-fuzz");
    // A panic on this thread is caught and counted below, and is not
    // shown; one on any other thread (another test, running beside this
    // one) is shown as ever.
    let this = std::thread::current().id();
    let shown = std::sync::Arc::new(std::panic::take_hook());
    let other = shown.clone();
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().id() != this {
            other(info);
        }
    }));
    let mut r = Rng::new(20261205);
    let library = fuzz_library();
    let options = cobol_neo::diag::Options::new(Level::Warn);
    let (mut built, mut refused, mut ran) = (0u64, 0u64, 0u64);
    let mut crashes: Vec<String> = Vec::new();
    // Translations read again as sources and run, and those that then did
    // something else than the source they were written from.
    let (mut reread, mut parted) = (0u64, 0u64);
    // Translations whose check read a binary item as it is (see
    // `fuzz_read_again`).
    let mut as_it_is = 0u64;
    let mut partings: Vec<String> = Vec::new();
    // The same date, time and (empty) input for both runs of a pair.
    let world = cobol_neo::interp::World {
        now: Some(cobol_neo::interp::Now {
            year: 2026,
            month: 12,
            day: 6,
            hour: 9,
            minute: 30,
            second: 15,
            hundredths: 42,
        }),
        input: Some(Vec::new()),
        stdin: false,
    };
    let start = Instant::now();
    for n in 0..s.mutants {
        let src = mutate(r.pick(&corpus), &mut r);
        // To find a source that brings the process down (a stack overflow
        // is not a panic), COBNEO_STRESS_DUMP=1 leaves each one on disk.
        if std::env::var("COBNEO_STRESS_DUMP").is_ok() {
            std::fs::write(dir.join("last.cbl"), &src).unwrap();
        }
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            match cobol_neo::build_in(&src, "fuzz.cbl", &library, &options) {
                Ok(b) => {
                    // No file is opened for output outside the scratch
                    // directory: the names are those of the corpus.
                    let run = cobol_neo::interp::run_limited(&b.lowered, &dir, 3_000);
                    (true, run.error.is_none(), fuzz_read_again(&b, &world))
                }
                Err(d) => {
                    assert!(
                        d.iter()
                            .any(|d| d.sev == Sev::Error && d.line > 0 && !d.msg.is_empty()),
                        "a refusal without an error: {:?}",
                        d
                    );
                    (false, false, None)
                }
            }
        }));
        match outcome {
            Ok((true, finished, again)) => {
                built += 1;
                ran += finished as u64;
                match again {
                    Some(Ok(())) => reread += 1,
                    Some(Err(what)) if what == AS_IT_IS => {
                        reread += 1;
                        as_it_is += 1;
                    }
                    Some(Err(what)) => {
                        reread += 1;
                        parted += 1;
                        // Each one is named as it is met, so that a run
                        // shows how many kinds there are.
                        println!(
                            "mutant {}: {}",
                            n,
                            what.lines().take(2).collect::<Vec<_>>().join(" | ")
                        );
                        if partings.len() < 3 {
                            partings.push(format!(
                                "mutant {}: {}\n---- the source ----\n{}",
                                n, what, src
                            ));
                        }
                    }
                    None => {}
                }
            }
            Ok((false, ..)) => refused += 1,
            Err(_) => {
                if crashes.len() < 3 {
                    crashes.push(format!("mutant {}:\n{}", n, src));
                }
            }
        }
    }
    std::panic::set_hook(Box::new(move |info| shown(info)));
    println!(
        "stress ({}): {} damaged sources in {:.1} s: {} translated ({} ran to an end), {} refused, {} panics; \
         {} translations were read again and run, and {} did something else than their source \
         ({} more stopped at a check of a binary item that held more than its PICTURE, which read again is a statement the interpreter does not define)",
        s.name,
        s.mutants,
        start.elapsed().as_secs_f64(),
        built,
        ran,
        refused,
        s.mutants - built - refused,
        reread - as_it_is,
        parted,
        as_it_is
    );
    assert!(
        partings.is_empty(),
        "{} translations, read again, did something else than their source; the first:\n{}",
        parted,
        partings[0]
    );
    assert!(
        crashes.is_empty(),
        "COBOL Neo panicked on {} sources; the first:\n{}",
        s.mutants - built - refused,
        crashes[0]
    );
    assert!(
        refused > s.mutants / 10 && built > s.mutants / 50,
        "the damage should both break and spare programs"
    );
}

// ---- soundness on generated programs ----

struct Gen {
    r: Rng,
    lines: Vec<String>,
    /// Loop counters in use, which a body must leave alone.
    busy: Vec<&'static str>,
}

const NUMS: [(&str, &str, bool); 8] = [
    ("N1", "9(3)", true),
    ("N2", "S9(4) BINARY", true),
    ("N3", "9(2)V9", true),
    ("N4", "S9(3)V99 COMP-3", true),
    ("N5", "9(5) COMP-3", false),
    ("N6", "S9(2)", false),
    ("N7", "9(1) COMP", true),
    ("N8", "9(6)V99", false),
];
/// Two loop counters for each paragraph, so that a paragraph performed
/// from inside a loop does not move that loop's counter (which NEO2
/// reports, and which need not end).
const COUNTERS: [&str; 6] = ["C1", "C2", "C3", "C4", "C5", "C6"];

impl Gen {
    fn put(&mut self, depth: usize, text: String) {
        // Wrapped before column 72, at a space outside a literal.
        let indent = 11 + 4 * depth.min(8);
        let mut cur = " ".repeat(indent);
        let mut quoted = false;
        let mut word = String::new();
        let mut words: Vec<String> = Vec::new();
        for c in text.chars() {
            if c == '"' {
                quoted = !quoted;
            }
            if c == ' ' && !quoted {
                words.push(std::mem::take(&mut word));
            } else {
                word.push(c);
            }
        }
        words.push(word);
        for w in words {
            if cur.len() + w.len() + 1 > 72 && !cur.trim().is_empty() {
                self.lines.push(cur.trim_end().to_string());
                cur = " ".repeat(indent + 4);
            }
            cur.push_str(&w);
            cur.push(' ');
        }
        self.lines.push(cur.trim_end().to_string());
    }

    fn num(&mut self) -> &'static str {
        self.r.pick(&NUMS).0
    }

    fn lit(&mut self) -> String {
        let l = *self.r.pick(&[
            "1", "2", "3", "5", "7", "9", "10", "12", "99", "100", "250", "999", "1.5", "0.5",
            "2.25", "12345",
        ]);
        if self.r.chance(15) {
            format!("-{}", l)
        } else {
            l.to_string()
        }
    }

    /// A literal in hexadecimal notation of one to `most` characters:
    /// any bytes, the digits in either case, between either quotation
    /// mark.
    fn hex(&mut self, most: u64) -> String {
        let n = 1 + self.r.below(most);
        let q = if self.r.chance(20) { '\'' } else { '"' };
        let mut s = format!("X{}", q);
        for _ in 0..n {
            let b = self.r.below(256);
            if self.r.chance(30) {
                s.push_str(&format!("{:02x}", b));
            } else {
                s.push_str(&format!("{:02X}", b));
            }
        }
        s.push(q);
        s
    }

    /// A subscript for a table of `n` elements: often sound, sometimes not.
    fn sub(&mut self, n: u64) -> String {
        match self.r.below(10) {
            0..=3 => (1 + self.r.below(n)).to_string(),
            4 | 5 => match self.busy.last() {
                Some(c) => c.to_string(),
                None => "K1".to_string(),
            },
            6 => "K1".to_string(),
            7 => "K2".to_string(),
            8 => "K1 + 1".to_string(),
            _ => "K2 - 1".to_string(),
        }
    }

    fn elem(&mut self) -> String {
        match self.r.below(3) {
            0 | 1 => format!("E1({})", self.sub(5)),
            _ => format!("E2({}, {})", self.sub(3), self.sub(4)),
        }
    }

    fn operand(&mut self) -> String {
        match self.r.below(10) {
            0..=4 => self.num().to_string(),
            5 | 6 => self.lit(),
            7 => self.elem(),
            8 => "GN".to_string(),
            _ => self.r.pick(&["K1", "K2"]).to_string(),
        }
    }

    fn expr(&mut self, depth: u32) -> String {
        if depth == 0 || self.r.chance(35) {
            // Seldom FUNCTION MOD of a whole-number item and a number.
            if self.r.chance(6) {
                let a = *self.r.pick(&["N1", "N2", "N5", "N6", "N7", "K1"]);
                let b = *self.r.pick(&["2", "3", "5", "7", "-4"]);
                return format!("FUNCTION MOD({}, {})", a, b);
            }
            return self.operand();
        }
        let (a, b) = (self.expr(depth - 1), self.expr(depth - 1));
        let op = *self.r.pick(&["+", "-", "*", "/"]);
        if self.r.chance(40) {
            format!("({} {} {})", a, op, b)
        } else {
            format!("{} {} {}", a, op, b)
        }
    }

    /// A numeric receiver: a scalar, or an element of a table.
    fn target(&mut self) -> String {
        // K1 and K2 bound some loops, so they are stored into only by MOVE
        // of a small number: a bound that grows inside its loop need not
        // let the loop end (NEO1 reports the counter that overflows).
        if self.r.chance(25) {
            self.elem()
        } else {
            self.num().to_string()
        }
    }

    fn cond(&mut self) -> String {
        match self.r.below(6) {
            0 => "K1 >= 1 AND K1 <= 5".to_string(),
            1 => "K2 > 0 AND K2 < 4".to_string(),
            2 => format!("{} > {}", self.num(), self.lit()),
            3 => format!("{} NOT = {}", self.operand(), self.operand()),
            4 => format!(
                "{} < {} OR {} = {}",
                self.num(),
                self.lit(),
                self.num(),
                self.lit()
            ),
            _ => format!("{} IS NOT ZERO", self.num()),
        }
    }

    /// ON SIZE ERROR whose last statement is closed by its END- word and
    /// has no phrase of its own, and then NOT ON SIZE ERROR: the NOT
    /// phrase is the outer statement's, and a translation that leaves the
    /// inner one open gives it to that one (as 1.0.0 did).
    fn closed_before_not(&mut self, depth: usize, end: &str) {
        self.put(depth + 1, "ON SIZE ERROR".to_string());
        if self.r.chance(30) {
            self.put(depth + 2, "DISPLAY \"SIZE\"".to_string());
        }
        let t = self.target();
        let inner = match self.r.below(5) {
            0 => format!("ADD 1 TO {} END-ADD", t),
            1 => format!("SUBTRACT 1 FROM {} END-SUBTRACT", t),
            2 => {
                let o = self.operand();
                format!("COMPUTE {} = {} END-COMPUTE", t, o)
            }
            3 => format!("MULTIPLY 2 BY {} END-MULTIPLY", t),
            _ => format!("DIVIDE 2 INTO {} END-DIVIDE", t),
        };
        self.put(depth + 2, inner);
        self.put(depth + 1, "NOT ON SIZE ERROR".to_string());
        self.put(depth + 2, "DISPLAY \"FITS\"".to_string());
        self.put(depth, end.to_string());
    }

    fn block(&mut self, depth: usize, count: u64, para: usize) {
        for _ in 0..count {
            self.stmt(depth, para);
            // Some statements of a paragraph end their sentence, so that
            // NEXT SENTENCE has somewhere to go on to.
            if depth == 0 && self.r.chance(20) {
                if let Some(last) = self.lines.last_mut() {
                    last.push('.');
                }
            }
        }
    }

    fn stmt(&mut self, depth: usize, para: usize) {
        let kind = self.r.below(if depth >= 3 { 9 } else { 15 });
        match kind {
            0 | 1 => {
                let (src, t) = (self.operand(), self.target());
                let tr = if self.r.chance(15) { " TRUNCATED" } else { "" };
                self.put(depth, format!("MOVE {} TO {}{}", src, t, tr));
            }
            2 | 3 => {
                let (t, e) = (self.target(), self.expr(2));
                let mark = match self.r.below(6) {
                    0 => " ROUNDED",
                    1 => " TRUNCATED",
                    _ => "",
                };
                self.put(depth, format!("COMPUTE {}{} = {}", t, mark, e));
                match self.r.below(10) {
                    0..=2 => {
                        self.put(depth + 1, "ON SIZE ERROR DISPLAY \"SIZE\"".to_string());
                        self.put(depth, "END-COMPUTE".to_string());
                    }
                    3 => self.closed_before_not(depth, "END-COMPUTE"),
                    _ => {}
                }
            }
            4 => {
                let (verb, link) = *self.r.pick(&[("ADD", "TO"), ("SUBTRACT", "FROM")]);
                let (o, t) = (self.operand(), self.target());
                self.put(depth, format!("{} {} {} {}", verb, o, link, t));
                match self.r.below(10) {
                    0..=3 => {
                        self.put(depth + 1, "ON SIZE ERROR CONTINUE".to_string());
                        self.put(depth, format!("END-{}", verb));
                    }
                    4 => self.closed_before_not(depth, &format!("END-{}", verb)),
                    _ => {}
                }
            }
            5 => {
                let ops: Vec<String> = (0..1 + self.r.below(3)).map(|_| self.operand()).collect();
                self.put(depth, format!("DISPLAY \"D \" {}", ops.join(" \" \" ")));
            }
            6 => match self.r.below(54) {
                0 => self.put(depth, "MOVE \"AB\" TO X1".to_string()),
                1 => self.put(depth, "MOVE X1 TO X2".to_string()),
                2 => self.put(depth, "MOVE \"XYZ042\" TO G1".to_string()),
                3 => self.put(depth, "DISPLAY \"X \" X1 X2 \" \" GA".to_string()),
                4 => self.put(depth, "MOVE X2 TO GA".to_string()),
                // Some characters of an item, read and stored into: an
                // item can come to be set in part.
                5 => self.put(depth, "MOVE X2(2:3) TO GA".to_string()),
                6 => self.put(depth, "MOVE \"Q\" TO X1(2:1)".to_string()),
                7 => self.put(depth, "DISPLAY \"R \" X1(1:2) X2(4:)".to_string()),
                8 => {
                    self.put(depth, "IF X1(4:1) = \"Z\"".to_string());
                    self.put(depth + 1, "DISPLAY \"Z4\"".to_string());
                    self.put(depth, "END-IF".to_string());
                }
                9 => self.put(depth, "MOVE N1(2:2) TO X1(3:2)".to_string()),
                10 => self.put(depth, "DISPLAY \"G \" G1(3:2) GN(2:)".to_string()),
                // The same with an item for the start or the length,
                // which may lie outside: a check is generated, or what
                // is known of the item shows there is no need.
                14 => {
                    let (a, b) = (self.sub(6), self.sub(4));
                    self.put(depth, format!("MOVE X2({}:1) TO X1({}:1)", a, b));
                }
                15 => {
                    let a = self.sub(3);
                    self.put(depth, format!("MOVE X2(1:{}) TO GA", a));
                }
                16 => {
                    let (a, b) = (self.sub(4), self.sub(3));
                    self.put(depth, format!("DISPLAY \"V \" X1({}:) X2({}:{})", a, b, a));
                }
                17 => {
                    let a = self.sub(3);
                    self.put(depth, format!("MOVE \"QR\" TO X1({}:2)", a));
                }
                18 => {
                    let a = self.sub(6);
                    self.put(depth, format!("IF X2({}:1) = \"C\"", a));
                    self.put(depth + 1, "DISPLAY \"C3\"".to_string());
                    self.put(depth, "END-IF".to_string());
                }
                19 => {
                    let (a, b) = (self.sub(3), self.sub(4));
                    self.put(depth, format!("MOVE N1({}:1) TO X1(1:{})", a, b));
                }
                20 => {
                    let a = self.sub(3);
                    // Digits, into the digits of the group.
                    self.put(depth, format!("MOVE \"123\" TO G1(4:{})", a));
                }
                // STRING: what does not fit is dropped, and what is not
                // moved into stays as it was, set or not.
                21 => self.put(depth, "STRING X2 DELIMITED BY SIZE INTO X1".to_string()),
                22 => self.put(depth, "STRING X1 DELIMITED BY SIZE INTO X2".to_string()),
                23 => {
                    self.put(
                        depth,
                        "STRING \"ab\" X1 DELIMITED BY \"Y\" INTO X2".to_string(),
                    );
                    self.put(depth + 1, "ON OVERFLOW DISPLAY \"OV\"".to_string());
                    self.put(depth, "END-STRING".to_string());
                }
                24 => self.put(depth, "STRING X2 DELIMITED BY \"D\" INTO GA".to_string()),
                // With a POINTER of its own, so that the subscripts are
                // left as they are: set just before, or wherever the
                // STRING before left it.
                25 => {
                    if self.r.chance(50) {
                        let v = 1 + self.r.below(7);
                        self.put(depth, format!("MOVE {} TO SP", v));
                    }
                    self.put(
                        depth,
                        "STRING \"ab\" DELIMITED BY SIZE INTO X2 WITH POINTER SP".to_string(),
                    );
                }
                26 => {
                    self.put(
                        depth,
                        "STRING X1 DELIMITED BY SPACE INTO X2 POINTER SP".to_string(),
                    );
                    self.put(depth + 1, "ON OVERFLOW MOVE 1 TO SP".to_string());
                    self.put(depth, "END-STRING".to_string());
                }
                27 => {
                    let a = self.sub(5);
                    self.put(
                        depth,
                        format!("STRING E1({}) \"-\" DELIMITED BY SIZE INTO X2", a),
                    );
                }
                28 => self.put(depth, "STRING N1 DELIMITED BY ZERO INTO GA".to_string()),
                29 => {
                    let (a, b) = (self.sub(4), self.sub(3));
                    self.put(
                        depth,
                        format!("STRING X2({}:{}) DELIMITED BY SIZE INTO X1", a, b),
                    );
                }
                // Numbers written out by an edited PICTURE: what it has
                // no place for is dropped.
                30 => {
                    let o = self.operand();
                    self.put(depth, format!("MOVE {} TO ED1", o));
                }
                31 => {
                    // A literal, which often has more digits, or a
                    // fraction, than these have a place for.
                    let o = self.lit();
                    self.put(depth, format!("MOVE {} TO ED2 ED4", o));
                }
                32 => {
                    let o = self.operand();
                    self.put(depth, format!("MOVE {} TO ED3 TRUNCATED", o));
                }
                33 => self.put(
                    depth,
                    "DISPLAY \"E \" ED1 \" \" ED2 \" \" ED3 \" \" ED4".to_string(),
                ),
                34 => self.put(depth, "MOVE ED1 TO X2".to_string()),
                35 => self.put(depth, "INITIALIZE ED1 ED3".to_string()),
                // Literals in hexadecimal notation, of any bytes: moved,
                // compared, displayed and strung as the characters they
                // stand for, two digits to each.
                36 => {
                    let h = self.hex(5);
                    let t = *self.r.pick(&["X1", "X2", "GA", "X1(2:2)"]);
                    self.put(depth, format!("MOVE {} TO {}", h, t));
                }
                37 => {
                    let h = self.hex(2);
                    let x = *self.r.pick(&["X1", "X2", "GA", "X2(3:1)"]);
                    let op = *self.r.pick(&["=", "<", ">", "NOT ="]);
                    self.put(depth, format!("IF {} {} {}", x, op, h));
                    self.put(depth + 1, "DISPLAY \"H1\"".to_string());
                    self.put(depth, "END-IF".to_string());
                }
                38 => {
                    let (h, g) = (self.hex(3), self.hex(1));
                    self.put(depth, format!("DISPLAY \"H \" {} X2 {}", h, g));
                }
                39 => {
                    // Three characters and X1 are one more than X2
                    // holds: with nothing to answer it, a lossy store.
                    let h = self.hex(3);
                    let by = if self.r.chance(50) {
                        "SIZE".to_string()
                    } else {
                        self.hex(1)
                    };
                    self.put(
                        depth,
                        format!("STRING {} X1 DELIMITED BY {} INTO X2", h, by),
                    );
                    if self.r.chance(30) {
                        self.put(depth + 1, "ON OVERFLOW DISPLAY \"H OVER\"".to_string());
                    }
                    self.put(depth, "END-STRING".to_string());
                }
                40 => {
                    let h = self.hex(2);
                    let t = *self.r.pick(&["X1", "GA"]);
                    self.put(depth, format!("MOVE ALL {} TO {}", h, t));
                }
                41 => {
                    // A range of bytes, the lower first.
                    let (a, b) = (self.r.below(256), self.r.below(256));
                    self.put(depth, "EVALUATE X2(1:1)".to_string());
                    self.put(
                        depth + 1,
                        format!(
                            "WHEN X\"{:02X}\" THRU X\"{:02X}\" DISPLAY \"H IN\"",
                            a.min(b),
                            a.max(b)
                        ),
                    );
                    let h = self.hex(1);
                    self.put(depth + 1, format!("WHEN {} DISPLAY \"H IS\"", h));
                    self.put(depth + 1, "WHEN OTHER DISPLAY \"H OUT\"".to_string());
                    self.put(depth, "END-EVALUATE".to_string());
                }
                // A table of OCCURS DEPENDING ON and the groups above
                // it, which are as long as the object VN says: at times
                // more than the table has, so that a check stops the
                // run, and at times not set at all.
                42 => {
                    let v = if self.r.chance(80) {
                        self.r.below(7)
                    } else {
                        self.r.below(10)
                    };
                    self.put(depth, format!("MOVE {} TO VN", v));
                }
                43 => self.put(depth, "MOVE X2 TO VTXT".to_string()),
                44 => {
                    let t = *self.r.pick(&["X1", "X2", "GA"]);
                    self.put(depth, format!("MOVE VTXT TO {}", t));
                }
                45 => self.put(depth, "DISPLAY \"V \" VTXT \" \" VREC".to_string()),
                46 => {
                    let c = *self.r.pick(&[
                        "VTXT = \"AB\"",
                        "VREC > \"vvA\"",
                        "VTXT = SPACES",
                        "VTXT NOT = X2",
                    ]);
                    self.put(depth, format!("IF {}", c));
                    self.put(depth + 1, "DISPLAY \"V1\"".to_string());
                    self.put(depth, "END-IF".to_string());
                }
                47 => {
                    let a = self.sub(6);
                    self.put(depth, format!("MOVE \"Q\" TO VC({})", a));
                }
                48 => {
                    let a = self.sub(6);
                    self.put(depth, format!("DISPLAY \"W \" VC({})", a));
                }
                49 => {
                    // With six occurrences, one character more than X2
                    // holds.
                    self.put(
                        depth,
                        "STRING VTXT \"-\" DELIMITED BY SIZE INTO X2".to_string(),
                    );
                    if self.r.chance(30) {
                        self.put(depth + 1, "ON OVERFLOW DISPLAY \"V OVER\"".to_string());
                    }
                    self.put(depth, "END-STRING".to_string());
                }
                50 => self.put(depth, "MOVE \"LMNOPQRS\" TO VREC".to_string()),
                51 => self.put(depth, "ADD 1 TO VN".to_string()),
                // LENGTH OF, a number written out.
                52 => {
                    let x = *self
                        .r
                        .pick(&["X2", "G1", "T1", "E1", "N4", "VC", "ED1", "E2"]);
                    let n = *self.r.pick(&["N1", "N2", "N6"]);
                    self.put(depth, format!("MOVE LENGTH OF {} TO {}", x, n));
                }
                53 => self.put(depth, "MOVE VREC TO X2".to_string()),
                // INITIALIZE gives a value to what was never set.
                11 => self.put(depth, "INITIALIZE G1".to_string()),
                12 => self.put(depth, "INITIALIZE T1".to_string()),
                _ => self.put(depth, "INITIALIZE X1 N3 N7".to_string()),
            },
            7 => {
                let k = *self.r.pick(&["K1", "K2"]);
                // Mostly inside the tables, so that runs get somewhere.
                let v = if self.r.chance(75) {
                    1 + self.r.below(4)
                } else {
                    self.r.below(13)
                };
                self.put(depth, format!("MOVE {} TO {}", v, k));
            }
            8 => {
                if para < 2 && self.r.chance(60) {
                    let target = if para == 0 && self.r.chance(50) {
                        "P1"
                    } else {
                        "P2"
                    };
                    self.put(depth, format!("PERFORM {}", target));
                } else if para > 0 && self.r.chance(50) {
                    // Out of a performed paragraph before its end, from
                    // wherever this stands in it.
                    if self.r.chance(70) {
                        let c = self.cond();
                        self.put(depth, format!("IF {}", c));
                        self.put(depth + 1, "EXIT PARAGRAPH".to_string());
                        self.put(depth, "END-IF".to_string());
                    } else {
                        self.put(depth, "EXIT PARAGRAPH".to_string());
                    }
                } else {
                    self.put(depth, "CONTINUE".to_string());
                }
            }
            9 | 10 => {
                let c = self.cond();
                self.put(depth, format!("IF {}", c));
                // Seldom NEXT SENTENCE for one way: on to after the next
                // period of the paragraph, out of what it stands in.
                let next = self.r.below(20);
                if next == 0 {
                    self.put(depth + 1, "NEXT SENTENCE".to_string());
                } else {
                    let n = 1 + self.r.below(3);
                    self.block(depth + 1, n, para);
                }
                if next == 1 {
                    self.put(depth, "ELSE".to_string());
                    self.put(depth + 1, "NEXT SENTENCE".to_string());
                } else if self.r.chance(40) {
                    self.put(depth, "ELSE".to_string());
                    let n = 1 + self.r.below(2);
                    self.block(depth + 1, n, para);
                }
                self.put(depth, "END-IF".to_string());
            }
            11 | 12 => {
                let free: Vec<&'static str> = COUNTERS[2 * para..2 * para + 2]
                    .iter()
                    .copied()
                    .filter(|c| !self.busy.contains(c))
                    .collect();
                if free.is_empty() {
                    self.put(depth, "CONTINUE".to_string());
                    return;
                }
                let c = free[0];
                let lim = *self.r.pick(&["5", "5", "4", "3", "6", "K1", "K2", "2"]);
                let head = match self.r.below(5) {
                    0 => format!("PERFORM VARYING {} FROM 5 BY -1 UNTIL {} < 1", c, c),
                    1 => format!("PERFORM VARYING {} FROM 2 BY 1 UNTIL {} > {}", c, c, lim),
                    _ => format!("PERFORM VARYING {} FROM 1 BY 1 UNTIL {} > {}", c, c, lim),
                };
                self.put(depth, head);
                self.busy.push(c);
                let n = 1 + self.r.below(3);
                self.block(depth + 1, n, para);
                self.busy.pop();
                self.put(depth, "END-PERFORM".to_string());
            }
            13 => {
                let n = self.r.below(4);
                self.put(depth, format!("PERFORM {} TIMES", n));
                let k = 1 + self.r.below(2);
                self.block(depth + 1, k, para);
                self.put(depth, "END-PERFORM".to_string());
            }
            _ => {
                let n = self.num();
                self.put(depth, format!("EVALUATE {}", n));
                for _ in 0..1 + self.r.below(2) {
                    let l = self.r.below(10);
                    self.put(depth + 1, format!("WHEN {}", l));
                    self.block(depth + 2, 1, para);
                }
                if self.r.chance(60) {
                    self.put(depth + 1, "WHEN OTHER".to_string());
                    self.block(depth + 2, 1, para);
                }
                self.put(depth, "END-EVALUATE".to_string());
            }
        }
    }
}

fn program(seed: u64) -> String {
    let mut g = Gen {
        r: Rng::new(seed),
        lines: Vec::new(),
        busy: Vec::new(),
    };
    let mut head: Vec<String> = vec![
        "       IDENTIFICATION DIVISION.".into(),
        "       PROGRAM-ID. STRESSED.".into(),
        "       DATA DIVISION.".into(),
        "       WORKING-STORAGE SECTION.".into(),
    ];
    for (name, pic, may_be_unset) in NUMS {
        let value = if may_be_unset && g.r.chance(35) {
            String::new()
        } else {
            format!(" VALUE {}", g.r.below(8))
        };
        head.push(format!("       01  {} PIC {}{}.", name, pic, value));
    }
    for c in COUNTERS {
        head.push(format!("       01  {} PIC 9(2) VALUE 1.", c));
    }
    head.push(format!(
        "       01  K1 PIC 9(2) VALUE {}.",
        1 + g.r.below(5)
    ));
    head.push(format!(
        "       01  K2 PIC S9(2) VALUE {}.",
        1 + g.r.below(3)
    ));
    head.push(format!(
        "       01  X1 PIC X(4){}.",
        if g.r.chance(50) {
            " VALUE \"WXYZ\""
        } else {
            ""
        }
    ));
    head.push("       01  X2 PIC X(6) VALUE \"ABCDEF\".".into());
    // A table of none to six characters, its object in another record:
    // most often set to a number the table has, at times to seven.
    head.push(if g.r.chance(85) {
        format!("       01  VN PIC 9 VALUE {}.", g.r.below(8))
    } else {
        "       01  VN PIC 9.".to_string()
    });
    head.push("       01  VREC.".into());
    head.push("           05  VHEAD PIC X(2) VALUE \"vv\".".into());
    head.push("           05  VTXT.".into());
    head.push("               10  VC PIC X OCCURS 0 TO 6 TIMES DEPENDING ON VN.".into());
    head.push(if g.r.chance(80) {
        format!("       01  SP PIC 9(2) VALUE {}.", 1 + g.r.below(5))
    } else {
        "       01  SP PIC 9(2).".to_string()
    });
    let v1 = if g.r.chance(50) { " VALUE 7" } else { "" };
    let v2 = if g.r.chance(50) { " VALUE 1.5" } else { "" };
    head.push("       01  ED1 PIC -ZZ,ZZ9.99.".into());
    head.push("       01  ED2 PIC $$$9.99CR.".into());
    head.push(if g.r.chance(50) {
        "       01  ED3 PIC ZZZ VALUE SPACES.".to_string()
    } else {
        "       01  ED3 PIC ZZZ.".to_string()
    });
    head.push("       01  ED4 PIC +++9.".into());
    head.push("       01  T1.".into());
    head.push(format!("           05  E1 PIC 9(3) OCCURS 5 TIMES{}.", v1));
    head.push("       01  T2.".into());
    head.push("           05  R2 OCCURS 3 TIMES.".into());
    head.push(format!(
        "               10  E2 PIC S9(2)V9 COMP-3 OCCURS 4 TIMES{}.",
        v2
    ));
    head.push("       01  G1.".into());
    head.push("           05  GA PIC X(3).".into());
    head.push("           05  GN PIC 9(3).".into());
    head.push("       PROCEDURE DIVISION.".into());
    head.push("       MAIN-PARA.".into());
    let n = 6 + g.r.below(14);
    g.block(0, n, 0);
    g.put(
        0,
        "DISPLAY \"END \" N1 \" \" N2 \" \" N4 \" \" K1".to_string(),
    );
    g.put(0, "STOP RUN.".to_string());
    g.lines.push("       P1.".into());
    let n = 1 + g.r.below(4);
    g.block(0, n, 1);
    g.put(0, "CONTINUE.".to_string());
    g.lines.push("       P2.".into());
    let n = 1 + g.r.below(4);
    g.block(0, n, 2);
    g.put(0, "CONTINUE.".to_string());
    head.extend(g.lines);
    let mut out = String::new();
    for l in head {
        assert!(
            l.len() <= 72,
            "the generator wrote a line past column 72: {}",
            l
        );
        out.push_str(&l);
        out.push('\n');
    }
    out
}

/// The translation of a generated program read again as a source of its
/// own and run (see `common::read_again`): what parts that run from the
/// run of the program, if anything does. This is asked of every generated
/// program, where GnuCOBOL is given only some.
fn read_again(
    what: &str,
    built: &cobol_neo::Built,
    run: &cobol_neo::interp::RunResult,
    ran_in: &std::path::Path,
    name: &str,
    max_steps: u64,
) -> Option<String> {
    let dir = common::workdir(name);
    let (again, stopped) = common::read_again(what, &built.output.cobol, &[], &dir, &[], max_steps);
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    if again.stdout != run.stdout {
        return Some(format!(
            "read again, the translation displays something else\n---- the program displays ----\n{}---- its translation, read again ----\n{}---- the translation ----\n{}",
            text(&run.stdout),
            text(&again.stdout),
            built.output.cobol
        ));
    }
    if (again.code, stopped) != (run.code, run.error.is_some()) {
        return Some(format!(
            "read again, the translation ends otherwise: exit status {} (stopped by the interpreter: {}), and the program {} ({})",
            again.code,
            stopped,
            run.code,
            run.error.is_some()
        ));
    }
    if again.files != common::files_in(ran_in) {
        return Some("read again, the translation leaves other files".to_string());
    }
    None
}

/// Every line of the trace must carry a finding of the check, on that line
/// (the statement may run over the two after it).
fn missed(seen: &[u32], diags: &[Diag], code: &str) -> Vec<u32> {
    seen.iter()
        .copied()
        .filter(|l| {
            !diags
                .iter()
                .any(|d| d.code == code && d.sev != Sev::Note && d.line >= *l && d.line <= *l + 2)
        })
        .collect()
}

#[test]
fn what_a_run_does_the_checks_have_reported() {
    let s = strength();
    let dir = common::workdir("stress-sound");
    let (mut stopped, mut ended, mut truncations, mut unset, mut compiled) =
        (0u64, 0u64, 0u64, 0u64, 0u64);
    // Programs with NEXT SENTENCE, with FUNCTION MOD, with a number moved
    // into an edited item, and with a literal in hexadecimal notation;
    // and how many such literals there are in all.
    let (mut sentences, mut modulos, mut edited) = (0u64, 0u64, 0u64);
    let (mut hexed, mut hex_literals) = (0u64, 0u64);
    // Programs that refer to a group as long as an object makes it,
    // runs that a check of the object stopped, and programs with
    // LENGTH OF.
    let (mut varying, mut past, mut lengths) = (0u64, 0u64, 0u64);
    let start = Instant::now();
    // COBNEO_STRESS_SEED=n runs that one program, GnuCOBOL included.
    let only: Option<u64> = std::env::var("COBNEO_STRESS_SEED")
        .ok()
        .and_then(|v| v.parse().ok());
    for k in 0..s.programs {
        let seed = 5_000_000 + k;
        if only.is_some_and(|o| o != seed) {
            continue;
        }
        let src = program(seed);
        sentences += src.contains("NEXT SENTENCE") as u64;
        modulos += src.contains("FUNCTION MOD") as u64;
        edited += src.contains(" TO ED") as u64;
        let literals = (src.matches("X\"").count() + src.matches("X'").count()) as u64;
        hexed += (literals > 0) as u64;
        hex_literals += literals;
        let procedure = src.split("PROCEDURE DIVISION").nth(1).unwrap_or("");
        varying += (procedure.contains("VTXT") || procedure.contains("VREC")) as u64;
        lengths += src.contains("LENGTH OF") as u64;
        let fail = |what: String| -> ! {
            panic!("seed {}: {}\n---- the program ----\n{}", seed, what, src)
        };
        let built = match cobol_neo::build(&src, "stressed.cbl", Level::Warn) {
            Ok(b) => b,
            Err(d) => fail(format!("not translated: {:#?}", d)),
        };
        let run = cobol_neo::interp::run_limited(&built.lowered, &dir, 2_000_000);
        if let Some(e) = &run.error {
            // A subscript outside its table here means no check was
            // generated for it: the worst kind of miss.
            fail(format!("the reference interpreter stopped: {}", e));
        }
        if run.code == 16 {
            stopped += 1;
        } else {
            ended += 1;
        }
        past += String::from_utf8_lossy(&run.stdout).contains("the occurrences of VC") as u64;
        if let Some(d) = read_again(
            &format!("seed {}", seed),
            &built,
            &run,
            &dir,
            "stress-sound-again",
            4_000_000,
        ) {
            fail(d);
        }
        truncations += run.trace.truncations.len() as u64;
        unset += run.trace.uninitialised.len() as u64;
        let lost = missed(&run.trace.truncations, &built.diags, "NEO1");
        if !lost.is_empty() {
            fail(format!(
                "digits were dropped on line(s) {:?} and NEO1 said nothing there",
                lost
            ));
        }
        let lost = missed(&run.trace.uninitialised, &built.diags, "NEO5");
        if !lost.is_empty() {
            fail(format!(
                "storage never set was read on line(s) {:?} and NEO5 said nothing there",
                lost
            ));
        }
        if k < s.compiled || only.is_some() {
            let name = format!("stress-sound-{}", k);
            let wd = common::workdir(&name);
            std::fs::write(wd.join("prog.source.cbl"), &src).unwrap();
            let reference = common::Ran {
                stdout: run.stdout.clone(),
                code: run.code,
                files: Default::default(),
            };
            let gnu = common::run_cobol(&built.output.cobol, &wd, &[]);
            if reference != gnu {
                common::assert_same(&format!("seed {}", seed), &reference, &gnu);
            }
            compiled += 1;
        }
    }
    println!(
        "stress ({}): {} generated programs in {:.1} s: {} ran to their end, {} were stopped by a generated subscript check; \
         {} lossy stores and {} reads of unset storage were seen, all reported; {} also agreed with GnuCOBOL; \
         {} have NEXT SENTENCE, {} FUNCTION MOD, {} a number moved into an edited item, \
         {} a literal in hexadecimal notation ({} such literals), \
         {} a group as long as the object of OCCURS DEPENDING ON makes it ({} runs stopped by the check of that object), \
         {} LENGTH OF",
        s.name,
        s.programs,
        start.elapsed().as_secs_f64(),
        ended,
        stopped,
        truncations,
        unset,
        compiled,
        sentences,
        modulos,
        edited,
        hexed,
        hex_literals,
        varying,
        past,
        lengths
    );
    if only.is_some() {
        return;
    }
    assert!(
        stopped > 0
            && ended > 0
            && truncations > 0
            && unset > 0
            && sentences > 0
            && modulos > 0
            && edited > 0
            && hexed > 0
            && varying > 0
            && past > 0
            && lengths > 0,
        "the generator should reach every kind of run"
    );
}

// ---- numeric-edited PICTUREs made at random ----

/// A numeric-edited PICTURE made at random: a sign (first, last, CR, DB
/// or floating) or none, a currency symbol (by itself or floating) or
/// none, leading positions of Z, * or the floating character, 9s, a
/// decimal point, and , B 0 / put in among them. With it, how many digit
/// positions it has before and after the point.
fn edited_picture(r: &mut Rng) -> (String, usize, usize) {
    const INS: [char; 4] = [',', 'B', '0', '/'];
    let sign = *r.pick(&["", "", "", "+L", "-L", "+T", "-T", "CR", "DB", "+F", "-F"]);
    let floating_sign = sign.ends_with('F');
    let cur = if floating_sign {
        ""
    } else {
        *r.pick(&["", "", "", "$", "$F"])
    };
    let floatc: Option<char> = if floating_sign {
        sign.chars().next()
    } else if cur == "$F" {
        Some('$')
    } else {
        None
    };
    let lead: Option<char> = floatc.or(*r.pick(&[Some('Z'), Some('Z'), Some('*'), None]));
    let mut n_lead = if lead.is_some() {
        1 + r.below(6) as usize
    } else {
        0
    };
    let mut n_nine = r.below(6) as usize;
    let n_frac = *r.pick(&[0usize, 0, 1, 2, 2, 3, 4]);
    if n_lead + n_nine == 0 {
        n_nine = 1;
    }
    // GnuCOBOL 3.2 refuses a floating currency symbol of two characters
    // with something between them and no 9 after ("$,$"): it takes the
    // second for a currency symbol that stands last. Three and more it
    // reads as a string.
    if floatc == Some('$') && n_nine == 0 && n_lead < 2 {
        n_lead = 2;
    }
    let all = lead.is_some() && n_nine == 0 && n_frac > 0 && r.chance(50);
    let mut pos: Vec<char> = Vec::new();
    pos.extend(floatc);
    if let Some(l) = lead {
        pos.extend(std::iter::repeat_n(l, n_lead));
    }
    pos.extend(std::iter::repeat_n('9', n_nine));
    let mut body = String::new();
    if r.chance(8) {
        body.push(*r.pick(&INS));
    }
    for (k, p) in pos.iter().enumerate() {
        body.push(*p);
        if k + 1 < pos.len() && r.chance(22) {
            body.push(*r.pick(&INS));
        }
    }
    if n_frac > 0 {
        body.push('.');
        for k in 0..n_frac {
            body.push(if all { lead.expect("a string") } else { '9' });
            if k + 1 < n_frac && r.chance(if all { 30 } else { 8 }) {
                body.push(*r.pick(&INS));
            }
        }
    }
    if r.chance(6) {
        body.push(*r.pick(&['B', '0', '/']));
    }
    if cur == "$" {
        body.insert(0, '$');
    }
    match sign {
        "+L" | "-L" => body.insert(0, sign.chars().next().expect("a sign")),
        "+T" | "-T" => body.push(sign.chars().next().expect("a sign")),
        "CR" | "DB" => body.push_str(sign),
        _ => {}
    }
    (body, n_lead + n_nine, n_frac)
}

/// A numeric literal that an item of `ni` and `nf` digit positions has
/// room for on both sides of the point.
fn fitting_number(r: &mut Rng, ni: usize, nf: usize) -> String {
    let a = r.below(ni as u64 + 1) as usize;
    let b = r.below(nf as u64 + 1) as usize;
    let digits =
        |r: &mut Rng, n: usize| -> Vec<u8> { (0..n).map(|_| b'0' + r.below(10) as u8).collect() };
    let mut i = digits(r, a);
    let mut f = digits(r, b);
    // Zeros in front, a whole part of zeros, a fraction of zeros.
    if a > 1 && r.chance(30) {
        let z = 1 + r.below(a as u64 - 1) as usize;
        i[..z].fill(b'0');
    }
    if r.chance(10) {
        i.fill(b'0');
    }
    if r.chance(10) {
        f.fill(b'0');
    }
    // A number that begins after the point, and not at once.
    if r.chance(15) {
        i.fill(b'0');
        if let Some(d) = f.first_mut() {
            *d = b'0';
        }
    }
    let zero = i.iter().chain(f.iter()).all(|d| *d == b'0');
    let mut lit = String::new();
    if !zero && r.chance(40) {
        lit.push('-');
    }
    if i.is_empty() {
        lit.push('0');
    }
    lit.push_str(std::str::from_utf8(&i).expect("digits"));
    if !f.is_empty() {
        lit.push('.');
        lit.push_str(std::str::from_utf8(&f).expect("digits"));
    }
    lit
}

/// One program that moves each number into its item and displays the
/// item: the reference interpreter and GnuCOBOL must write the same.
fn edited_programs_agree(name: &str, batch: &[(String, Vec<String>)]) {
    let mut src = String::from(
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. EDITED.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n",
    );
    for (k, (pic, _)) in batch.iter().enumerate() {
        src.push_str(&format!("       01  E{} PIC {}.\n", k, pic));
    }
    src.push_str("       PROCEDURE DIVISION.\n       MAIN-PARA.\n");
    for (k, (_, numbers)) in batch.iter().enumerate() {
        for v in numbers {
            src.push_str(&format!(
                "           MOVE {} TO E{}\n           DISPLAY \"[\" E{} \"]\"\n",
                v, k, k
            ));
        }
    }
    src.push_str("           STOP RUN.\n");
    let built = cobol_neo::build(&src, "edited.cbl", Level::Warn)
        .unwrap_or_else(|d| panic!("{}: not translated: {:#?}\n{}", name, d, src));
    // What the test took to be written the same has no note.
    assert!(
        built
            .diags
            .iter()
            .all(|d| d.code != cobol_neo::diag::GNUCOBOL),
        "{}: a note for GnuCOBOL at an item the test took to have none",
        name
    );
    let dir = common::workdir(name);
    let (rd, gd) = (dir.join("reference"), dir.join("gnucobol"));
    std::fs::create_dir_all(&rd).unwrap();
    std::fs::create_dir_all(&gd).unwrap();
    let reference = common::run_reference(&built.lowered, &rd, &[]);
    let gnu = common::run_cobol(&built.output.cobol, &gd, &[]);
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let (ours, theirs) = (text(&reference.stdout), text(&gnu.stdout));
    let (mut ours, mut theirs) = (ours.lines(), theirs.lines());
    for (pic, numbers) in batch {
        for v in numbers {
            let (a, b) = (ours.next(), theirs.next());
            assert!(
                a.is_some() && a == b,
                "{}: PIC {} with {} moved to it: the reference interpreter writes {:?}, GnuCOBOL {:?}",
                name,
                pic,
                v,
                a,
                b
            );
        }
    }
    assert_eq!(reference.code, gnu.code, "{}: the exit status", name);
}

/// Numeric-edited PICTUREs made at random, and numbers that fit them
/// moved in. Where COBOL Neo has no note for GnuCOBOL at the item, the
/// reference interpreter and GnuCOBOL 3.2 must write the same; so a shape
/// that GnuCOBOL writes otherwise, and that no note names, fails here.
/// (Numbers that do not fit are another matter: see the differences.)
#[test]
fn edited_pictures_made_at_random_are_written_as_gnucobol_writes_them() {
    let s = strength();
    let start = Instant::now();
    let mut r = Rng::new(24_000_000);
    // A sign before the currency symbol; a comma before the digits; a 0
    // or a / in the string; a comma or a B after the point; a floating
    // currency symbol up to a sign.
    let mut noted = [0u64; 5];
    let (mut compared, mut programs, mut moves) = (0u64, 0u64, 0u64);
    let mut batch: Vec<(String, Vec<String>)> = Vec::new();
    for k in 0..s.programs {
        let (pic, ni, nf) = edited_picture(&mut r);
        let e = cobol_neo::edit::parse(&pic)
            .unwrap_or_else(|m| panic!("the generator made PIC {}: {}", pic, m));
        assert_eq!(
            ((e.digits - e.scale) as usize, e.scale as usize),
            (ni, nf),
            "PIC {}",
            pic
        );
        let kinds = [
            e.sign_before_currency(),
            e.comma_before_digits(),
            e.zero_or_slash_in_string(),
            e.insertion_after_point(),
            e.currency_before_sign().is_some(),
        ];
        for (n, kind) in noted.iter_mut().zip(kinds) {
            *n += kind as u64;
        }
        if !kinds.contains(&true) {
            let mut numbers = vec!["0".to_string(), "1".to_string()];
            for _ in 0..8 {
                numbers.push(fitting_number(&mut r, ni, nf));
            }
            moves += numbers.len() as u64;
            compared += 1;
            batch.push((pic, numbers));
        }
        if batch.len() == 50 || (k + 1 == s.programs && !batch.is_empty()) {
            programs += 1;
            edited_programs_agree(&format!("stress-edited-{}", programs), &batch);
            batch.clear();
        }
    }
    println!(
        "stress ({}): {} numeric-edited PICTUREs made at random in {:.1} s: {} have no note, and {} numbers moved into them were written by GnuCOBOL as by the reference interpreter ({} programs); the others have a note: {} a sign before the currency symbol, {} a comma before the digits, {} a 0 or a / in the string, {} a comma or a B after the point, {} a floating currency symbol up to a sign",
        s.name,
        s.programs,
        start.elapsed().as_secs_f64(),
        compared,
        moves,
        programs,
        noted[0],
        noted[1],
        noted[2],
        noted[3],
        noted[4]
    );
    assert!(
        compared > 0 && noted[0] > 0 && noted[2] > 0,
        "the generator should make PICTUREs with a note and without"
    );
}

// ---- scale ----

fn long_program(statements: usize) -> String {
    let mut r = Rng::new(77);
    let mut s = String::from(
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. LONGPROG.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n",
    );
    let items = (statements / 20).clamp(20, 2_000);
    for k in 0..items {
        s.push_str(&format!(
            "       01  V{} PIC S9(7)V99 COMP-3 VALUE {}.\n",
            k,
            k % 97
        ));
    }
    s.push_str("       01  I PIC 9(4) VALUE 0.\n       01  T.\n           05  E PIC S9(7)V99 COMP-3 OCCURS 50 TIMES VALUE 0.\n");
    s.push_str("       PROCEDURE DIVISION.\n       MAIN-PARA.\n");
    let paras = (statements / 25).max(1);
    for p in 0..paras {
        s.push_str(&format!("           PERFORM PARA-{}\n", p));
    }
    s.push_str("           DISPLAY \"DONE \" V0 \" \" V1\n           STOP RUN.\n");
    for p in 0..paras {
        s.push_str(&format!("       PARA-{}.\n", p));
        let mut left = 25;
        while left > 0 {
            let (a, b, c) = (
                r.below(items as u64),
                r.below(items as u64),
                r.below(items as u64),
            );
            match r.below(5) {
                0 => {
                    s.push_str(&format!("           IF V{} > V{}\n               ADD 1 TO V{} ON SIZE ERROR CONTINUE END-ADD\n           END-IF\n", a, b, c));
                    left -= 2;
                }
                1 => {
                    s.push_str(&format!(
                        "           PERFORM VARYING I FROM 1 BY 1 UNTIL I > 50\n               ADD V{} TO E(I) ON SIZE ERROR CONTINUE END-ADD\n           END-PERFORM\n",
                        a
                    ));
                    left -= 2;
                }
                2 => {
                    s.push_str(&format!("           COMPUTE V{} ROUNDED = V{} * 1.01 + V{}\n               ON SIZE ERROR MOVE 0 TO V{}\n           END-COMPUTE\n", a, b, c, a));
                    left -= 2;
                }
                _ => {
                    s.push_str(&format!("           MOVE V{} TO V{}\n", a, b));
                    left -= 1;
                }
            }
        }
        s.push_str("           CONTINUE.\n");
    }
    s
}

fn timed<T>(what: &str, limit_s: f64, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = f();
    let took = start.elapsed().as_secs_f64();
    println!("  {}: {:.2} s", what, took);
    assert!(
        took < limit_s,
        "{} took {:.1} s, over the {} s allowed",
        what,
        took,
        limit_s
    );
    out
}

#[test]
fn long_programs_deep_nesting_and_large_tables() {
    let s = strength();
    println!("stress ({}):", s.name);
    let dir = common::workdir("stress-scale");

    // A long program: checked, translated and run.
    let src = long_program(s.statements);
    let lines = src.lines().count();
    let built = timed(
        &format!("a program of {} lines, checked and translated", lines),
        120.0,
        || {
            cobol_neo::build(&src, "long.cbl", Level::Strict)
                .unwrap_or_else(|d| panic!("{:#?}", &d[..d.len().min(5)]))
        },
    );
    assert!(built.output.cobol.lines().count() >= lines);
    let run = timed("the same, run in the reference interpreter", 120.0, || {
        cobol_neo::interp::run(&built.lowered, &dir)
    });
    assert!(
        run.error.is_none() && run.stdout.starts_with(b"DONE "),
        "{:?}",
        run.error
    );

    // IF inside IF: translated, or refused by name; not a crash.
    let mut deep = String::from(
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. DEEP.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n       01  A PIC 9 VALUE 1.\n       PROCEDURE DIVISION.\n       MAIN-PARA.\n",
    );
    for _ in 0..s.depth {
        deep.push_str("           IF A = 1\n");
    }
    deep.push_str("           DISPLAY \"INSIDE\"\n");
    for _ in 0..s.depth {
        deep.push_str("           END-IF\n");
    }
    deep.push_str("           STOP RUN.\n");
    let answer = timed(&format!("IF nested {} deep", s.depth), 60.0, || {
        cobol_neo::build(&deep, "deep.cbl", Level::Strict)
    });
    match answer {
        Ok(b) => {
            let run = cobol_neo::interp::run(&b.lowered, &dir);
            assert_eq!(run.stdout, b"INSIDE\n");
            assert!(b.output.cobol.lines().all(|l| l.len() <= 72));
        }
        Err(d) => {
            assert!(
                s.depth > cobol_neo::parser::NEST_LIMIT,
                "refused below the limit"
            );
            assert!(d[0].msg.contains("nested") && d[0].line > 0, "{:?}", d[0])
        }
    }
    // A condition in parentheses to the same depth.
    let mut cond = String::from(
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. CONDS.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n       01  A PIC 9 VALUE 1.\n       PROCEDURE DIVISION.\n       MAIN-PARA.\n           IF\n",
    );
    let text = format!(
        "{}A + 1{} > 1 AND {}A = 1{}",
        "(".repeat(s.depth / 2),
        ")".repeat(s.depth / 2),
        "(".repeat(s.depth / 2),
        ")".repeat(s.depth / 2)
    );
    for chunk in text.as_bytes().chunks(50) {
        cond.push_str(&format!(
            "               {}\n",
            std::str::from_utf8(chunk).unwrap()
        ));
    }
    cond.push_str("               DISPLAY \"TRUE\"\n           END-IF\n           STOP RUN.\n");
    match timed(
        &format!("a condition in parentheses {} deep", s.depth / 2),
        60.0,
        || cobol_neo::build(&cond, "conds.cbl", Level::Strict),
    ) {
        Ok(b) => assert_eq!(cobol_neo::interp::run(&b.lowered, &dir).stdout, b"TRUE\n"),
        Err(d) => assert!(d[0].msg.contains("nested"), "{:?}", d[0]),
    }
    // An expression in parentheses to the same depth.
    let expr = format!("{}A{}", "(".repeat(s.depth), ")".repeat(s.depth));
    let mut src = String::from(
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. PARENS.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n       01  A PIC 9 VALUE 1.\n       01  B PIC 9.\n       PROCEDURE DIVISION.\n       MAIN-PARA.\n           COMPUTE B =\n",
    );
    for chunk in expr.as_bytes().chunks(50) {
        src.push_str(&format!(
            "               {}\n",
            std::str::from_utf8(chunk).unwrap()
        ));
    }
    src.push_str("           DISPLAY B\n           STOP RUN.\n");
    match timed(
        &format!("parentheses nested {} deep", s.depth),
        60.0,
        || cobol_neo::build(&src, "parens.cbl", Level::Strict),
    ) {
        Ok(b) => assert_eq!(cobol_neo::interp::run(&b.lowered, &dir).stdout, b"1\n"),
        Err(d) => assert!(d[0].msg.contains("nested"), "{:?}", d[0]),
    }

    // Large tables, filled and summed.
    let side = (s.table as f64).sqrt() as usize;
    let src = format!(
        "       IDENTIFICATION DIVISION.
       PROGRAM-ID. BIGTABLE.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  T.
           05  E PIC 9(3) OCCURS {n} TIMES.
       01  M.
           05  ROW OCCURS {side} TIMES.
               10  CELL PIC S9(3) COMP-3 OCCURS {side} TIMES.
       01  I PIC 9(7).
       01  J PIC 9(7).
       01  K PIC 9(7) VALUE 3.
       01  TOTAL PIC S9(12) VALUE 0.
       PROCEDURE DIVISION.
       MAIN-PARA.
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > {n}
               MOVE 7 TO E(I)
           END-PERFORM
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > {side}
               PERFORM VARYING J FROM 1 BY 1 UNTIL J > {side}
                   MOVE -1 TO CELL(I, J)
               END-PERFORM
           END-PERFORM
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > {n}
               ADD E(I) TO TOTAL ON SIZE ERROR CONTINUE END-ADD
           END-PERFORM
           ADD E(K) TO TOTAL ON SIZE ERROR CONTINUE END-ADD
           ADD CELL(K, K) TO TOTAL ON SIZE ERROR CONTINUE END-ADD
           DISPLAY TOTAL
           STOP RUN.
",
        n = s.table,
        side = side
    );
    let built = timed(
        &format!(
            "tables of {} and {} x {} elements, checked and translated",
            s.table, side, side
        ),
        120.0,
        || cobol_neo::build(&src, "big.cbl", Level::Strict).unwrap_or_else(|d| panic!("{:#?}", d)),
    );
    let run = timed("the same, run", 120.0, || {
        cobol_neo::interp::run(&built.lowered, &dir)
    });
    assert!(run.error.is_none(), "{:?}", run.error);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout)
            .trim()
            .parse::<i64>()
            .unwrap(),
        7 * s.table as i64 + 7 - 1
    );
}

// ---- soundness on generated programs that use files ----

/// A program that writes a few records, then reads them back in one of
/// several ways, some careful and some not: with and without a look at
/// the FILE STATUS, with AT END, with GO TO, past the end of the file.
fn file_program(seed: u64) -> String {
    let mut r = Rng::new(seed);
    let mut l: Vec<String> = Vec::new();
    let a = |l: &mut Vec<String>, t: &str| l.push(format!("       {}", t));
    let b = |l: &mut Vec<String>, t: &str| l.push(format!("           {}", t));
    // The way the file is read. Three end on a switch of the program's
    // own, and some of those have no FILE STATUS to go by; the last two
    // set that switch from a result, and the result from the status.
    let pattern = r.below(12);
    let plain = (7..=9).contains(&pattern) && r.chance(40);
    for t in [
        "IDENTIFICATION DIVISION.",
        "PROGRAM-ID. FILED.",
        "ENVIRONMENT DIVISION.",
        "INPUT-OUTPUT SECTION.",
        "FILE-CONTROL.",
        "    SELECT OUT-F ASSIGN TO \"stress.dat\"",
        "        ORGANIZATION IS LINE SEQUENTIAL",
        "        FILE STATUS IS FS1.",
        "    SELECT IN-F ASSIGN TO \"stress.dat\"",
        if plain {
            "        ORGANIZATION IS LINE SEQUENTIAL."
        } else {
            "        ORGANIZATION IS LINE SEQUENTIAL FILE STATUS IS FS2."
        },
        "DATA DIVISION.",
        "FILE SECTION.",
        "FD  OUT-F.",
        "01  OUT-REC.",
        "    05  O-N PIC 9(3).",
        "    05  O-X PIC X(3).",
        "FD  IN-F.",
        "01  IN-REC.",
        "    05  I-N PIC 9(3).",
        "    05  I-X PIC X(3).",
        "WORKING-STORAGE SECTION.",
    ] {
        a(&mut l, t);
    }
    a(&mut l, "01  STATS.");
    a(
        &mut l,
        if r.chance(50) {
            "    05  FS1 PIC XX VALUE SPACES."
        } else {
            "    05  FS1 PIC XX."
        },
    );
    a(&mut l, "        88  OUT-OK VALUE \"00\".");
    a(&mut l, "    05  BESIDE PIC XX VALUE \"--\".");
    a(
        &mut l,
        if r.chance(50) {
            "    05  FS2 PIC XX VALUE SPACES."
        } else {
            "    05  FS2 PIC XX."
        },
    );
    a(&mut l, "        88  IN-OK VALUE \"00\".");
    a(&mut l, "        88  IN-END VALUE \"10\".");
    a(&mut l, "01  KEEP PIC XX.");
    a(&mut l, "01  KEEP1 PIC X.");
    a(&mut l, "01  KEEP4 PIC X(6).");
    a(
        &mut l,
        if r.chance(60) {
            "01  W-N PIC 9(4) VALUE 0."
        } else {
            "01  W-N PIC 9(4)."
        },
    );
    a(
        &mut l,
        if r.chance(60) {
            "01  W-X PIC X(3) VALUE \"...\"."
        } else {
            "01  W-X PIC X(3)."
        },
    );
    a(&mut l, "01  W-REC.");
    a(&mut l, "    05  WR-N PIC 9(3).");
    a(&mut l, "    05  WR-X PIC X(3).");
    a(&mut l, "01  CNT PIC 9(2) VALUE 0.");
    a(
        &mut l,
        r.pick(&[
            "01  SW PIC X VALUE \"N\".",
            "01  SW PIC X VALUE \"N\".",
            "01  SW PIC X.",
            "01  SW PIC X VALUE \"Y\".",
        ]),
    );
    a(&mut l, "    88  SW-END VALUE \"Y\".");
    a(
        &mut l,
        if r.chance(30) {
            "01  RES PIC S9(4) COMP VALUE 0."
        } else {
            "01  RES PIC S9(4) COMP."
        },
    );
    a(&mut l, "    88  RES-OK VALUE 0.");
    a(&mut l, "    88  RES-END VALUE 16.");
    a(&mut l, "01  ABC PIC S9(9) BINARY VALUE 999.");
    a(&mut l, "01  TIM PIC S9(9) BINARY VALUE 0.");
    a(&mut l, "01  SHAPE.");
    a(&mut l, "    05  S-N PIC 9(4) VALUE 1234.");
    a(&mut l, "    05  S-X REDEFINES S-N PIC X(4).");
    // A status handed on, shown, or read with the group it lies in or by
    // one of its characters: a look at it as much as a test is. And what
    // is not one: a store into it, a read of what lies beside it.
    let hand = |r: &mut Rng, fs: &str, may_store: bool| -> String {
        match r.below(9) {
            0 | 1 => format!("MOVE {} TO KEEP", fs),
            2 => format!("DISPLAY \"ST \" {}", fs),
            3 => "MOVE STATS TO KEEP4".to_string(),
            4 => format!("MOVE {}(2:1) TO KEEP1", fs),
            5 => format!("IF {}(1:1) = \"0\" CONTINUE END-IF", fs),
            6 if may_store => format!("MOVE \"00\" TO {}", fs),
            6 => "MOVE \"AB\" TO KEEP".to_string(),
            7 => "MOVE BESIDE TO KEEP".to_string(),
            _ => "MOVE STATS(3:2) TO KEEP".to_string(),
        }
    };
    a(&mut l, "PROCEDURE DIVISION.");
    a(&mut l, "P-WRITE.");
    b(&mut l, "OPEN OUTPUT OUT-F");
    match r.below(10) {
        0..=5 => b(&mut l, "IF NOT OUT-OK STOP RUN END-IF"),
        6 => b(&mut l, &hand(&mut r, "FS1", true)),
        _ => {}
    }
    let records = r.below(4);
    for k in 0..records {
        b(&mut l, &format!("MOVE {} TO O-N", 100 + 7 * k + r.below(5)));
        if r.chance(85) {
            b(&mut l, &format!("MOVE \"R{}\" TO O-X", k));
        }
        b(&mut l, "WRITE OUT-REC");
        match r.below(10) {
            0..=4 => b(&mut l, "IF FS1 NOT = \"00\" STOP RUN END-IF"),
            5 => b(&mut l, &hand(&mut r, "FS1", true)),
            _ => {}
        }
    }
    b(&mut l, "CLOSE OUT-F");
    match r.below(10) {
        0..=4 => b(&mut l, "IF NOT OUT-OK DISPLAY \"CLOSE \" FS1 END-IF"),
        5 => b(&mut l, &hand(&mut r, "FS1", true)),
        _ => {}
    }
    b(&mut l, "OPEN INPUT IN-F");
    match r.below(7) {
        _ if plain => {}
        0 | 1 => b(&mut l, "IF NOT IN-OK STOP RUN END-IF"),
        2 | 3 => b(&mut l, "IF FS2 NOT = \"00\" DISPLAY \"OPEN \" FS2 END-IF"),
        4 => b(&mut l, &hand(&mut r, "FS2", true)),
        _ => {}
    }
    b(&mut l, "CONTINUE.");

    // What is done with a record: reads of its items, and of other things.
    let uses = |r: &mut Rng, depth: &str| -> Vec<String> {
        let mut out = Vec::new();
        for _ in 0..1 + r.below(3) {
            out.push(format!(
                "{}{}",
                depth,
                match r.below(8) {
                    0 => "MOVE I-N TO W-N",
                    1 => "ADD I-N TO W-N ON SIZE ERROR CONTINUE END-ADD",
                    2 => "DISPLAY \"REC \" I-N \" \" I-X",
                    3 => "MOVE I-X TO W-X",
                    4 => "ADD 1 TO CNT ON SIZE ERROR CONTINUE END-ADD",
                    5 => "MOVE I-N TO S-N",
                    6 => "DISPLAY \"S \" S-X \" \" W-N \" \" W-X",
                    _ => "MOVE IN-REC TO W-REC",
                }
            ));
        }
        out
    };

    // The look for an error after a READ, where there is a status to look at.
    let look = |r: &mut Rng, l: &mut Vec<String>, depth: &str| {
        if plain {
            return;
        }
        match r.below(10) {
            0..=5 => b(
                l,
                &format!("{}IF NOT IN-OK AND NOT IN-END STOP RUN END-IF", depth),
            ),
            // Handed on and not tested: the loops here go by the status,
            // so it is not stored into.
            6 => b(l, &format!("{}{}", depth, hand(r, "FS2", false))),
            _ => {}
        }
    };
    let sets = ["MOVE \"Y\" TO SW", "SET SW-END TO TRUE"];
    a(&mut l, "P-READ.");
    match pattern {
        7 => {
            // A first READ, then a loop until the switch.
            if r.chance(80) {
                b(&mut l, "MOVE \"N\" TO SW");
            }
            b(
                &mut l,
                &format!("READ IN-F AT END {} END-READ", r.pick(&sets)),
            );
            look(&mut r, &mut l, "");
            let until = *r.pick(&["SW = \"Y\"", "SW-END", "NOT SW = \"N\""]);
            b(&mut l, &format!("PERFORM UNTIL {}", until));
            if r.chance(10) {
                b(&mut l, "    MOVE \"N\" TO SW");
            }
            for u in uses(&mut r, "    ") {
                b(&mut l, &u);
            }
            b(
                &mut l,
                &format!("    READ IN-F AT END {} END-READ", r.pick(&sets)),
            );
            look(&mut r, &mut l, "    ");
            b(&mut l, "END-PERFORM");
            b(&mut l, "CONTINUE.");
        }
        8 => {
            // READs one after another, each believed or not on the switch,
            // and things in between that make the switch say nothing.
            for _ in 0..1 + r.below(3) {
                let into = r.chance(30);
                b(
                    &mut l,
                    if into {
                        "READ IN-F INTO W-REC"
                    } else {
                        "READ IN-F"
                    },
                );
                let set = *r.pick(&[
                    "MOVE \"Y\" TO SW",
                    "MOVE \"Y\" TO SW",
                    "SET SW-END TO TRUE",
                    "MOVE \"N\" TO SW",
                    "DISPLAY \"END\"",
                ]);
                // Seldom with a READ closed by END-READ as the last
                // statement of AT END: the NOT AT END after it is the
                // outer READ's.
                let closed = r.chance(15);
                if closed {
                    b(&mut l, "    AT END");
                    b(&mut l, &format!("        {}", set));
                    b(&mut l, "        READ IN-F END-READ");
                } else {
                    b(&mut l, &format!("    AT END {}", set));
                }
                if closed || r.chance(30) {
                    b(&mut l, "    NOT AT END");
                    for u in uses(&mut r, "        ") {
                        b(&mut l, &u);
                    }
                }
                b(&mut l, "END-READ");
                look(&mut r, &mut l, "");
                if r.chance(25) {
                    let between = *r.pick(&[
                        "MOVE \"N\" TO SW",
                        "MOVE \"Y\" TO SW",
                        "READ IN-F AT END DISPLAY \"E2\" END-READ",
                        "MOVE W-X TO SW",
                        "CLOSE IN-F OPEN INPUT IN-F",
                    ]);
                    b(&mut l, between);
                }
                let test = *r.pick(&[
                    "IF SW NOT = \"Y\"",
                    "IF NOT SW-END",
                    "IF SW = \"N\"",
                    "IF SW NOT = \"X\"",
                    "IF SW = \"Y\"",
                    "IF SW NOT = \"Y\" OR CNT = 0",
                ]);
                b(&mut l, test);
                if into {
                    b(&mut l, "    DISPLAY \"W \" WR-N \" \" WR-X");
                } else {
                    for u in uses(&mut r, "    ") {
                        b(&mut l, &u);
                    }
                }
                b(&mut l, "END-IF");
            }
            b(&mut l, "CONTINUE.");
        }
        9 => {
            // The loop that reads first and tests the switch inside.
            if r.chance(70) {
                b(&mut l, "MOVE \"N\" TO SW");
            }
            b(&mut l, "PERFORM UNTIL SW-END OR CNT > 9");
            b(&mut l, "    ADD 1 TO CNT ON SIZE ERROR CONTINUE END-ADD");
            b(
                &mut l,
                &format!("    READ IN-F AT END {} END-READ", r.pick(&sets)),
            );
            look(&mut r, &mut l, "    ");
            let test = *r.pick(&["IF NOT SW-END", "IF SW = \"N\"", "IF SW NOT = \"Y\""]);
            b(&mut l, &format!("    {}", test));
            for u in uses(&mut r, "        ") {
                b(&mut l, &u);
            }
            b(&mut l, "    END-IF");
            b(&mut l, "END-PERFORM");
            b(&mut l, "CONTINUE.");
        }
        10 | 11 => {
            // The READ in a paragraph of its own, which makes a result of
            // the status and sets the switch from the result; the loop
            // goes by the switch. Each step is written with care or not.
            let into = r.chance(30);
            if r.chance(80) {
                b(&mut l, "MOVE \"N\" TO SW");
            }
            let until = *r.pick(&["SW = \"Y\"", "SW-END", "NOT SW = \"N\""]);
            b(&mut l, &format!("PERFORM UNTIL {} OR CNT > 9", until));
            b(&mut l, "    ADD 1 TO CNT ON SIZE ERROR CONTINUE END-ADD");
            let guarded = r.chance(80);
            let d = if guarded { "        " } else { "    " };
            if guarded {
                b(&mut l, "    IF SW = \"N\"");
            }
            b(&mut l, &format!("{}PERFORM P-GET", d));
            let record = |r: &mut Rng, depth: &str| -> Vec<String> {
                if into {
                    vec![format!("{}DISPLAY \"W \" WR-N \" \" WR-X", depth)]
                } else {
                    uses(r, depth)
                }
            };
            let test = *r.pick(&[
                "IF SW = \"N\"",
                "IF SW = \"N\"",
                "IF NOT SW-END",
                "IF SW NOT = \"Y\"",
                "IF RES-OK",
                "IF RES = 0",
                "IF RES NOT = 16",
                "",
            ]);
            if test.is_empty() {
                for u in record(&mut r, d) {
                    b(&mut l, &u);
                }
            } else {
                b(&mut l, &format!("{}{}", d, test));
                for u in record(&mut r, &format!("{}    ", d)) {
                    b(&mut l, &u);
                }
                b(&mut l, &format!("{}END-IF", d));
                // As some programs have it: on past the test.
                if r.chance(15) {
                    for u in record(&mut r, d) {
                        b(&mut l, &u);
                    }
                }
            }
            if guarded {
                b(&mut l, "    END-IF");
            }
            b(&mut l, "END-PERFORM");
            b(&mut l, "GO TO P-DONE.");
            a(&mut l, "P-GET.");
            b(
                &mut l,
                if into {
                    "READ IN-F INTO W-REC"
                } else {
                    "READ IN-F"
                },
            );
            match r.below(8) {
                0..=2 => {
                    b(&mut l, "IF FS2 = \"00\"");
                    b(&mut l, "    MOVE 0 TO RES");
                    b(&mut l, "ELSE");
                    b(&mut l, "    IF FS2 = \"10\"");
                    b(&mut l, "        MOVE 16 TO RES");
                    b(&mut l, "    ELSE");
                    b(&mut l, "        MOVE 12 TO RES");
                    b(&mut l, "    END-IF");
                    b(&mut l, "END-IF");
                }
                3 | 4 => {
                    b(&mut l, "EVALUATE FS2");
                    b(&mut l, "    WHEN \"00\" MOVE 0 TO RES");
                    b(&mut l, "    WHEN \"10\" MOVE 16 TO RES");
                    b(&mut l, "    WHEN OTHER MOVE 12 TO RES");
                    b(&mut l, "END-EVALUATE");
                }
                5 => {
                    // An error is taken for the end.
                    b(&mut l, "IF IN-OK MOVE 0 TO RES ELSE MOVE 16 TO RES END-IF");
                }
                6 => {
                    // An error is taken for a record.
                    b(&mut l, "IF IN-END MOVE 16 TO RES ELSE MOVE 0 TO RES END-IF");
                }
                _ => {
                    // The result is set at the end of the file only.
                    b(&mut l, "IF FS2 = \"10\" MOVE 16 TO RES END-IF");
                }
            }
            let error = *r.pick(&[
                "STOP RUN",
                "STOP RUN",
                "CALL \"CEE3ABD\" USING ABC TIM",
                "CALL \"CEE3ABD\" USING ABC TIM",
                "MOVE \"Y\" TO SW",
                "DISPLAY \"ERR \" FS2",
                "CALL \"NOSUCH\" ON EXCEPTION CONTINUE END-CALL",
            ]);
            match r.below(6) {
                0 | 1 => {
                    b(&mut l, "IF RES-OK");
                    b(&mut l, "    CONTINUE");
                    b(&mut l, "ELSE");
                    b(&mut l, "    IF RES-END");
                    b(&mut l, &format!("        {}", r.pick(&sets)));
                    b(&mut l, "    ELSE");
                    b(&mut l, &format!("        {}", error));
                    b(&mut l, "    END-IF");
                    b(&mut l, "END-IF");
                }
                2 => {
                    b(&mut l, "EVALUATE RES");
                    b(&mut l, "    WHEN 0 CONTINUE");
                    b(&mut l, &format!("    WHEN 16 {}", r.pick(&sets)));
                    b(&mut l, &format!("    WHEN OTHER {}", error));
                    b(&mut l, "END-EVALUATE");
                }
                3 => {
                    b(&mut l, "EVALUATE TRUE");
                    b(&mut l, "    WHEN RES-OK CONTINUE");
                    b(&mut l, &format!("    WHEN RES-END {}", r.pick(&sets)));
                    b(&mut l, &format!("    WHEN OTHER {}", error));
                    b(&mut l, "END-EVALUATE");
                }
                4 => {
                    b(&mut l, "IF RES NOT = 0");
                    b(&mut l, &format!("    {}", r.pick(&sets)));
                    b(&mut l, "END-IF");
                }
                _ => {
                    // Only the end sets the switch; an error goes by.
                    b(&mut l, "IF RES = 16");
                    b(&mut l, &format!("    {}", r.pick(&sets)));
                    b(&mut l, "END-IF");
                }
            }
            b(&mut l, "CONTINUE.");
        }
        0 => {
            // The careful loop, with or without the look for errors.
            b(&mut l, "PERFORM P-ONE");
            b(&mut l, "PERFORM UNTIL IN-END");
            for u in uses(&mut r, "    ") {
                b(&mut l, &u);
            }
            b(&mut l, "    PERFORM P-ONE");
            b(&mut l, "END-PERFORM");
            b(&mut l, "GO TO P-DONE.");
            a(&mut l, "P-ONE.");
            b(&mut l, "READ IN-F");
            if r.chance(60) {
                b(&mut l, "IF NOT IN-OK AND NOT IN-END STOP RUN END-IF");
            }
            b(&mut l, "CONTINUE.");
        }
        1 => {
            for _ in 0..1 + r.below(4) {
                b(&mut l, "READ IN-F");
                b(&mut l, "    AT END DISPLAY \"END\"");
                if r.chance(30) {
                    for u in uses(&mut r, "        ") {
                        b(&mut l, &u);
                    }
                }
                b(&mut l, "    NOT AT END");
                for u in uses(&mut r, "        ") {
                    b(&mut l, &u);
                }
                b(&mut l, "END-READ");
            }
            b(&mut l, "CONTINUE.");
        }
        2 => {
            for _ in 0..1 + r.below(4) {
                b(&mut l, "READ IN-F");
                for u in uses(&mut r, "") {
                    b(&mut l, &u);
                }
            }
            b(&mut l, "CONTINUE.");
        }
        3 => {
            b(&mut l, "CONTINUE.");
            a(&mut l, "P-LOOP.");
            b(&mut l, "READ IN-F AT END GO TO P-DONE.");
            for u in uses(&mut r, "") {
                b(&mut l, &u);
            }
            b(&mut l, "GO TO P-LOOP.");
        }
        4 => {
            for _ in 0..1 + r.below(3) {
                b(&mut l, "READ IN-F INTO W-REC");
                if r.chance(50) {
                    b(&mut l, "IF IN-OK");
                    b(&mut l, "    DISPLAY \"W \" WR-N \" \" WR-X");
                    b(&mut l, "END-IF");
                } else {
                    b(&mut l, "DISPLAY \"W \" WR-N \" \" WR-X");
                }
            }
            b(&mut l, "CONTINUE.");
        }
        5 => {
            for _ in 0..1 + r.below(4) {
                b(&mut l, "READ IN-F");
                b(&mut l, "EVALUATE FS2");
                b(&mut l, "    WHEN \"00\"");
                for u in uses(&mut r, "        ") {
                    b(&mut l, &u);
                }
                b(&mut l, "    WHEN \"10\"");
                if r.chance(30) {
                    b(&mut l, "        DISPLAY \"LAST \" I-N");
                } else {
                    b(&mut l, "        DISPLAY \"END\"");
                }
                b(&mut l, "    WHEN OTHER");
                b(&mut l, "        STOP RUN");
                b(&mut l, "END-EVALUATE");
            }
            b(&mut l, "CONTINUE.");
        }
        _ => {
            for _ in 0..1 + r.below(3) {
                b(&mut l, "READ IN-F");
                let test = *r.pick(&[
                    "IF IN-OK",
                    "IF FS2 = \"00\"",
                    "IF NOT IN-END",
                    "IF FS2 NOT = \"10\" AND FS2 NOT = \"35\"",
                    "IF IN-END OR IN-OK",
                ]);
                b(&mut l, test);
                for u in uses(&mut r, "    ") {
                    b(&mut l, &u);
                }
                if r.chance(40) {
                    b(&mut l, "ELSE");
                    for u in uses(&mut r, "    ") {
                        b(&mut l, &u);
                    }
                }
                b(&mut l, "END-IF");
            }
            b(&mut l, "CONTINUE.");
        }
    }
    a(&mut l, "P-DONE.");
    b(&mut l, "CLOSE IN-F");
    match r.below(10) {
        _ if plain => {}
        0..=4 => b(&mut l, "IF NOT IN-OK DISPLAY \"CLOSE \" FS2 END-IF"),
        5 => b(&mut l, &hand(&mut r, "FS2", true)),
        _ => {}
    }
    b(&mut l, "DISPLAY \"DONE \" CNT");
    b(&mut l, "STOP RUN.");
    varying_file(&mut l, seed);
    let mut out = String::new();
    for line in l {
        assert!(
            line.len() <= 72,
            "the generator wrote a line past column 72: {}",
            line
        );
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// Into about half of the programs with files: a file of records of
/// varying length, two to eight characters as VLEN says, written before
/// anything else is done. The record is set whole, in part or not at
/// all, VLEN to a number from none to eight or not at all, and every
/// status is shown, so that NEO6 has nothing to say of this file. Then,
/// in most of them, the file is read back: the record used as long as
/// VLEN says, whole, whole only under "00", after VLEN was changed, by
/// INTO. A record shorter than eight is "04" here (IBM's default
/// VLR(STANDARD)) and "00" under GnuCOBOL, so what is shown goes by
/// "00 or 04" and by AT END alone. It has random numbers of its own, so
/// that the rest of the program is what it was without it.
fn varying_file(l: &mut Vec<String>, seed: u64) {
    let mut r = Rng::new(seed ^ 0x5EED_0000_0000_0001);
    if !r.chance(50) {
        return;
    }
    let at = |l: &[String], what: &str| -> usize {
        l.iter()
            .position(|t| t.trim() == what)
            .unwrap_or_else(|| panic!("the generated program has no {}", what))
    };
    let a = |t: &str| format!("       {}", t);
    let b = |t: &str| format!("           {}", t);
    let k = at(l, "DATA DIVISION.");
    l.splice(
        k..k,
        [
            a("    SELECT V-F ASSIGN TO \"varying.dat\""),
            a("        ORGANIZATION IS SEQUENTIAL FILE STATUS IS FS3."),
        ],
    );
    let k = at(l, "WORKING-STORAGE SECTION.");
    let vlen = if r.chance(70) {
        format!("01  VLEN PIC 9(2) VALUE {}.", r.below(9))
    } else {
        "01  VLEN PIC 9(2).".to_string()
    };
    l.splice(
        k..k + 1,
        [
            a("FD  V-F"),
            a("    RECORD IS VARYING IN SIZE FROM 2 TO 8 DEPENDING ON VLEN."),
            a("01  V-REC PIC X(8)."),
            a("WORKING-STORAGE SECTION."),
            a("01  FS3 PIC XX."),
            a(&vlen),
            a("01  V-INTO PIC X(10)."),
            a("01  V-KEEP PIC X(8)."),
        ],
    );
    let read_back = r.chance(80);
    // Some open it I-O, and rewrite the records of eight characters,
    // which GnuCOBOL rewrites too (a shorter one it refuses: the
    // twenty-fifth of the differences). Their first record is one of
    // eight, and their first READ rewrites what it reads.
    let io = read_back && r.chance(40);
    let mut block = vec![
        b("OPEN OUTPUT V-F"),
        b("IF FS3 NOT = \"00\" DISPLAY \"V OPEN \" FS3 END-IF"),
    ];
    if io {
        block.push(b("MOVE 8 TO VLEN"));
        block.push(b("WRITE V-REC FROM \"zzzzzzzz\""));
        block.push(b("DISPLAY \"V WRITE \" FS3"));
    }
    for _ in 0..1 + r.below(3) {
        match r.below(5) {
            0 | 1 => block.push(b("MOVE \"ABCDEFGH\" TO V-REC")),
            2 => block.push(b("MOVE \"ab\" TO V-REC(1:2)")),
            3 => block.push(b("MOVE \"wxyz\" TO V-REC(3:4)")),
            _ => {}
        }
        if r.chance(70) {
            block.push(b(&format!("MOVE {} TO VLEN", r.below(9))));
        }
        if r.chance(25) {
            block.push(b("WRITE V-REC FROM \"12345678\""));
        } else {
            block.push(b("WRITE V-REC"));
        }
        block.push(b("DISPLAY \"V WRITE \" FS3"));
    }
    if read_back && !io {
        // One record surely written: GnuCOBOL 3.2 does not open for input
        // a file that every WRITE of the run left empty (the
        // twenty-fourth of the differences).
        block.push(b("MOVE 2 TO VLEN"));
        block.push(b("WRITE V-REC FROM \"zz\""));
        block.push(b("DISPLAY \"V WRITE \" FS3"));
    }
    block.push(b("CLOSE V-F"));
    block.push(b("IF FS3 NOT = \"00\" DISPLAY \"V CLOSE \" FS3 END-IF"));
    if read_back {
        block.push(b(if io { "OPEN I-O V-F" } else { "OPEN INPUT V-F" }));
        block.push(b("DISPLAY \"V INPUT \" FS3"));
        for k in 0..1 + r.below(4) {
            let found = "IF FS3 = \"00\" OR FS3 = \"04\"";
            let choice = if io && (k == 0 || r.chance(30)) {
                7
            } else {
                r.below(7)
            };
            match choice {
                7 => {
                    block.push(b("READ V-F"));
                    block.push(b("IF (FS3 = \"00\" OR FS3 = \"04\") AND VLEN = 8"));
                    if r.chance(50) {
                        block.push(b("    MOVE \"RSTUVWXY\" TO V-REC"));
                    }
                    block.push(b("    REWRITE V-REC"));
                    block.push(b("    DISPLAY \"V REWRITE \" FS3 END-IF"));
                }
                0 | 1 => {
                    block.push(b("READ V-F"));
                    block.push(b(found));
                    block.push(b("    DISPLAY \"V GOT \" VLEN \" \" V-REC(1:VLEN)"));
                    block.push(b("ELSE DISPLAY \"V NONE\" END-IF"));
                }
                2 => {
                    block.push(b("READ V-F AT END DISPLAY \"V END\""));
                    block.push(b("    NOT AT END"));
                    block.push(b("    DISPLAY \"V GOT \" VLEN \" \" V-REC(1:VLEN)"));
                    block.push(b("END-READ"));
                    block.push(b("IF FS3 NOT = \"00\" AND FS3 NOT = \"04\""));
                    block.push(b("    AND FS3 NOT = \"10\" DISPLAY \"V ERR\" END-IF"));
                }
                3 => {
                    // Whole: past the length it is undefined.
                    block.push(b("READ V-F"));
                    block.push(b(found));
                    block.push(b("    DISPLAY \"V ALL \" V-REC END-IF"));
                }
                4 => {
                    // Whole under "00" alone, kept and not shown: GnuCOBOL
                    // takes a shorter record for one of "00".
                    block.push(b("READ V-F"));
                    block.push(b("IF FS3 = \"00\" MOVE V-REC TO V-KEEP END-IF"));
                    block.push(b(found));
                    block.push(b("    DISPLAY \"V GOT \" VLEN END-IF"));
                }
                5 => {
                    // VLEN changed: it no longer says what was read.
                    block.push(b("READ V-F"));
                    block.push(b(found));
                    block.push(b(&format!("    MOVE {} TO VLEN", 1 + r.below(8))));
                    block.push(b("    DISPLAY \"V NOW \" V-REC(1:VLEN) END-IF"));
                }
                _ => {
                    block.push(b("READ V-F INTO V-INTO"));
                    block.push(b(found));
                    block.push(b("    DISPLAY \"V GOT \" VLEN \" \" V-INTO END-IF"));
                }
            }
        }
        block.push(b("CLOSE V-F"));
        block.push(b("IF FS3 NOT = \"00\" DISPLAY \"V CLOSE \" FS3 END-IF"));
    }
    let k = at(l, "P-WRITE.");
    l.splice(k + 1..k + 1, block);
}

/// True for a generated program whose input file has no FILE STATUS.
fn plain_file(src: &str) -> bool {
    !src.contains("FILE STATUS IS FS2")
}

#[test]
fn what_a_run_does_with_files_the_checks_have_reported() {
    let s = strength();
    let only: Option<u64> = std::env::var("COBNEO_STRESS_SEED")
        .ok()
        .and_then(|v| v.parse().ok());
    let (mut unset, mut unread, mut compiled, mut clean) = (0u64, 0u64, 0u64, 0u64);
    // Programs that go by a switch set from a result set from the status,
    // and those of them in which NEO5 found nothing to report.
    let (mut chained, mut followed) = (0u64, 0u64);
    // Programs that write a file of records of varying length, and
    // WRITEs of it answered with 44 (a length the file has not).
    let (mut varying, mut refused_lengths) = (0u64, 0u64);
    // Programs that read such a file back, records read shorter than
    // eight ("04" here, "00" under GnuCOBOL), and records rewritten.
    let (mut read_back, mut short_reads, mut rewritten) = (0u64, 0u64, 0u64);
    // Statements whose status is handed on or shown in the next line,
    // where others test it.
    let mut handed = 0u64;
    let start = Instant::now();
    let programs = s.programs / 2;
    for k in 0..programs {
        let seed = 9_000_000 + k;
        if only.is_some_and(|o| o != seed) {
            continue;
        }
        let src = file_program(seed);
        let fail = |what: String| -> ! {
            panic!("seed {}: {}\n---- the program ----\n{}", seed, what, src)
        };
        let built = match cobol_neo::build(&src, "filed.cbl", Level::Warn) {
            Ok(b) => b,
            Err(d) => fail(format!("not translated: {:#?}", d)),
        };
        varying += src.contains("SELECT V-F") as u64;
        if src.contains("\n       P-GET.\n") {
            chained += 1;
            followed += !built.diags.iter().any(|d| d.code == "NEO5") as u64;
        }
        // A status handed on or shown in the line after the statement
        // that set it has been looked at: NEO6 says nothing of that one.
        let text: Vec<&str> = src.lines().map(str::trim).collect();
        for (n, pair) in text.windows(2).enumerate() {
            let fs = match pair[0] {
                t if t.contains("OUT-F") || t == "WRITE OUT-REC" => "FS1",
                t if t.starts_with("READ IN-F") && t.ends_with("END-READ") => "FS2",
                "OPEN INPUT IN-F" | "CLOSE IN-F" | "END-READ" => "FS2",
                _ => continue,
            };
            let reads_it = [
                format!("MOVE {} TO KEEP", fs),
                format!("DISPLAY \"ST \" {}", fs),
                "MOVE STATS TO KEEP4".to_string(),
                format!("MOVE {}(2:1) TO KEEP1", fs),
                format!("IF {}(1:1) = \"0\" CONTINUE END-IF", fs),
            ];
            if plain_file(&src) && fs == "FS2" || !reads_it.iter().any(|t| t == pair[1]) {
                continue;
            }
            handed += 1;
            // The statement, which may have begun some lines before.
            let begun = (0..=n)
                .rev()
                .find(|&k| pair[0] != "END-READ" || text[k].starts_with("READ IN-F"))
                .expect("a READ before its END-READ");
            let said = built
                .diags
                .iter()
                .any(|d| d.code == "NEO6" && d.line as usize == begun + 1);
            if said {
                fail(format!(
                    "line {}: the status is read in the next line, and NEO6 reports it",
                    begun + 1
                ));
            }
        }
        let dir = common::workdir("stress-files");
        let run = cobol_neo::interp::run_limited(&built.lowered, &dir, 200_000);
        let shown = String::from_utf8_lossy(&run.stdout);
        refused_lengths += shown.matches("V WRITE 44").count() as u64;
        read_back += (src.contains("OPEN INPUT V-F") || src.contains("OPEN I-O V-F")) as u64;
        rewritten += shown.matches("V REWRITE 00").count() as u64;
        short_reads += shown
            .lines()
            .filter_map(|l| l.strip_prefix("V GOT "))
            .filter(|l| l.get(..2).is_some_and(|n| n != "08"))
            .count() as u64;
        // An I/O error on a file with no FILE STATUS ends the run, as
        // COBOL has it. What the run did until then is still looked at.
        // So does the abend a program asks for.
        let stopped = match &run.error {
            Some(e) if e.contains("has no FILE STATUS") => true,
            Some(e) if e.contains("ended with an abend") => true,
            Some(e) => fail(format!("the reference interpreter stopped: {}", e)),
            None => false,
        };
        if let Some(d) = read_again(
            &format!("seed {}", seed),
            &built,
            &run,
            &dir,
            "stress-files-again",
            400_000,
        ) {
            fail(d);
        }
        unset += run.trace.uninitialised.len() as u64;
        unread += run.trace.unchecked_status.len() as u64;
        for (seen, code, what) in [
            (&run.trace.truncations, "NEO1", "digits were dropped"),
            (
                &run.trace.uninitialised,
                "NEO5",
                "storage never set, or a record no READ had found, was read",
            ),
            (
                &run.trace.unchecked_status,
                "NEO6",
                "a FILE STATUS was left unread",
            ),
        ] {
            let lost = missed(seen, &built.diags, code);
            if !lost.is_empty() {
                fail(format!(
                    "{} on line(s) {:?} and {} said nothing there",
                    what, lost, code
                ));
            }
        }
        // With GnuCOBOL too, where the run read nothing unset: what a
        // record area holds before any READ is not the same everywhere.
        let quiet = run.trace.uninitialised.is_empty() && !stopped;
        clean += quiet as u64;
        if quiet && (compiled < s.compiled / 2 || only.is_some()) {
            let wd = common::workdir(&format!("stress-files-{}", k));
            std::fs::write(wd.join("prog.source.cbl"), &src).unwrap();
            let mut files = std::collections::BTreeMap::new();
            if let Ok(data) = std::fs::read(dir.join("stress.dat")) {
                files.insert("stress.dat".to_string(), data);
            }
            if src.contains("SELECT V-F") {
                if let Ok(data) = std::fs::read(dir.join("varying.dat")) {
                    files.insert("varying.dat".to_string(), data);
                }
            }
            let reference = common::Ran {
                stdout: run.stdout.clone(),
                code: run.code,
                files,
            };
            let gnu = common::run_cobol(&built.output.cobol, &wd, &[]);
            if reference != gnu {
                common::assert_same(&format!("seed {}", seed), &reference, &gnu);
            }
            compiled += 1;
        }
    }
    if only.is_some() {
        return;
    }
    println!(
        "stress ({}): {} generated programs with files in {:.1} s: {} reads of unset storage or of a record not read and \
         {} FILE STATUS left unread were seen, all reported; {} runs read nothing unset; {} also agreed with GnuCOBOL; \
         of {} programs that go by a switch set from a result, {} had nothing for NEO5 to report; \
         {} statuses were handed on or shown and not tested, and none of those was reported; \
         {} programs write a file of records of varying length, and {} WRITEs of it were answered with 44; \
         {} read it back, {} records read were shorter than their description, and {} were rewritten",
        s.name,
        programs,
        start.elapsed().as_secs_f64(),
        unset,
        unread,
        clean,
        compiled,
        chained,
        followed,
        handed,
        varying,
        refused_lengths,
        read_back,
        short_reads,
        rewritten
    );
    assert!(
        unset > 0
            && unread > 0
            && clean > 0
            && followed > 0
            && followed < chained
            && handed > 0
            && varying > 0
            && refused_lengths > 0
            && read_back > 0
            && short_reads > 0
            && rewritten > 0,
        "the generator should reach every kind of run"
    );
}

// ---- soundness: indexed files ----

/// A program that makes an indexed file of none to three records and then
/// reads it by key, writes to it, rewrites or deletes in it, or reads it
/// through; with the key set or not, the record whole or not, the status
/// looked at or not, INVALID KEY written or not.
fn indexed_program(seed: u64) -> String {
    let mut r = Rng::new(seed);
    let mut l: Vec<String> = Vec::new();
    let a = |l: &mut Vec<String>, t: &str| l.push(format!("       {}", t));
    let b = |l: &mut Vec<String>, t: &str| l.push(format!("           {}", t));
    // Some programs give the file they read by key no FILE STATUS: only
    // INVALID KEY answers a record that is not there.
    let plain = r.chance(25);
    // Some have an alternate key: the second item of the record names
    // one record too, and no value of it may be there twice.
    let alt = r.chance(35);
    for t in [
        "IDENTIFICATION DIVISION.",
        "PROGRAM-ID. KEYED.",
        "ENVIRONMENT DIVISION.",
        "INPUT-OUTPUT SECTION.",
        "FILE-CONTROL.",
        "    SELECT SEQ-F ASSIGN TO \"prog-stress.idx\"",
        "        ORGANIZATION IS INDEXED",
        "        ACCESS MODE IS SEQUENTIAL",
        "        RECORD KEY IS S-KEY",
        if alt {
            "        ALTERNATE RECORD KEY IS S-VAL"
        } else {
            ""
        },
        "        FILE STATUS IS FS1.",
        "    SELECT RND-F ASSIGN TO \"prog-stress.idx\"",
        "        ORGANIZATION IS INDEXED",
        "        ACCESS MODE IS RANDOM",
        if alt {
            "        ALTERNATE RECORD KEY IS R-VAL"
        } else {
            ""
        },
        if plain {
            "        RECORD KEY IS R-KEY."
        } else {
            "        RECORD KEY IS R-KEY FILE STATUS IS FS2."
        },
        "DATA DIVISION.",
        "FILE SECTION.",
        "FD  SEQ-F.",
        "01  SEQ-REC.",
        "    05  S-KEY PIC 9(3).",
        "    05  S-VAL PIC 9(3).",
        "    05  S-X PIC X(2).",
        "FD  RND-F.",
        "01  RND-REC.",
        "    05  R-KEY PIC 9(3).",
        "    05  R-VAL PIC 9(3).",
        "    05  R-X PIC X(2).",
        "WORKING-STORAGE SECTION.",
    ] {
        if !t.is_empty() {
            a(&mut l, t);
        }
    }
    for fs in ["FS1", "FS2"] {
        a(
            &mut l,
            &format!(
                "01  {} PIC XX{}.",
                fs,
                if r.chance(50) { " VALUE SPACES" } else { "" }
            ),
        );
    }
    a(
        &mut l,
        if r.chance(60) {
            "01  W-N PIC 9(5) VALUE 0."
        } else {
            "01  W-N PIC 9(5)."
        },
    );
    a(&mut l, "01  W-X PIC X(8) VALUE SPACES.");
    a(&mut l, "PROCEDURE DIVISION.");
    a(&mut l, "MAIN-PARA.");

    // A test of a status, or none.
    let look = |l: &mut Vec<String>, r: &mut Rng, fs: &str, plain: bool| {
        if plain && fs == "FS2" {
            return;
        }
        match r.below(4) {
            0 => {}
            1 => b(
                l,
                &format!("IF {} NOT = \"00\" DISPLAY \"ST \" {} END-IF", fs, fs),
            ),
            _ => {
                b(l, &format!("IF {} NOT = \"00\"", fs));
                b(l, &format!("    DISPLAY \"STOP \" {}", fs));
                b(l, "    STOP RUN");
                b(l, "END-IF");
            }
        }
    };

    // The file is made: keys 010, 020, 030, in order or (seldom) not.
    b(&mut l, "OPEN OUTPUT SEQ-F");
    look(&mut l, &mut r, "FS1", plain);
    let count = r.below(4);
    let mut keys: Vec<u64> = (1..=count).map(|k| k * 10).collect();
    if count >= 2 && r.chance(12) {
        keys.swap(0, 1);
    }
    for k in &keys {
        b(&mut l, &format!("MOVE {} TO S-KEY", k));
        // With an alternate key, always: the value of the record before
        // would be there twice, and GnuCOBOL 3.2 gives that 21 where the
        // Language Reference has 22 (see tests/gnucobol_differences.rs).
        if r.chance(85) || alt {
            b(&mut l, &format!("MOVE {} TO S-VAL", k * 3));
        }
        if r.chance(85) {
            b(&mut l, "MOVE \"AB\" TO S-X");
        }
        b(&mut l, "WRITE SEQ-REC");
        look(&mut l, &mut r, "FS1", plain);
    }
    b(&mut l, "CLOSE SEQ-F");
    look(&mut l, &mut r, "FS1", plain);

    // Then it is used.
    let pattern = if alt { r.below(10) } else { r.below(8) };
    let key = *r.pick(&[10u64, 10, 20, 30, 40, 55]);
    let open = if (3..=6).contains(&pattern) {
        "I-O"
    } else {
        "INPUT"
    };
    if pattern != 7 {
        b(&mut l, &format!("OPEN {} RND-F", open));
        look(&mut l, &mut r, "FS2", plain);
        // The key the statement looks for: set, most of the time.
        if r.chance(88) {
            if pattern < 7 {
                b(&mut l, &format!("MOVE {} TO R-KEY", key));
            } else {
                b(&mut l, &format!("MOVE {} TO R-VAL", key * 3));
            }
        }
    }
    // What is done when a record was found, and when it was not.
    let found = "ADD R-VAL TO W-N ON SIZE ERROR CONTINUE END-ADD";
    match pattern {
        // READ by key, the record used without a look at anything.
        0 => {
            b(&mut l, "READ RND-F");
            if plain || r.chance(50) {
                b(&mut l, "    INVALID KEY DISPLAY \"NOT THERE\"");
                b(&mut l, "END-READ");
            }
            b(&mut l, found);
            b(&mut l, "MOVE R-X TO W-X");
        }
        // READ by key with both phrases.
        1 => {
            b(&mut l, "READ RND-F");
            b(&mut l, "    INVALID KEY");
            b(&mut l, "        DISPLAY \"NO \" R-KEY");
            if r.chance(30) {
                b(&mut l, "        MOVE R-X TO W-X");
            }
            b(&mut l, "    NOT INVALID KEY");
            b(&mut l, &format!("        {}", found));
            b(
                &mut l,
                "        DISPLAY \"GOT \" R-KEY \" \" R-VAL \" \" R-X",
            );
            b(&mut l, "END-READ");
        }
        // READ by key, then the status says whether a record is there.
        2 => {
            b(&mut l, "READ RND-F");
            if plain {
                b(&mut l, "    INVALID KEY DISPLAY \"NOT THERE\"");
                b(&mut l, "    NOT INVALID KEY DISPLAY \"GOT \" RND-REC");
                b(&mut l, "END-READ");
            } else if r.chance(70) {
                b(&mut l, "IF FS2 = \"00\"");
                b(&mut l, &format!("    {}", found));
                b(&mut l, "    DISPLAY \"GOT \" RND-REC");
                b(&mut l, "ELSE");
                b(&mut l, "    DISPLAY \"NO \" R-KEY \" \" FS2");
                b(&mut l, "END-IF");
            } else {
                // The wrong way round: the record is used where the
                // status says there is none.
                b(&mut l, "IF FS2 NOT = \"00\"");
                b(&mut l, "    DISPLAY \"GOT \" R-VAL");
                b(&mut l, "END-IF");
            }
        }
        // A record found is changed and put back.
        3 => {
            b(&mut l, "READ RND-F");
            b(&mut l, "    INVALID KEY DISPLAY \"NOT THERE\"");
            b(&mut l, "    NOT INVALID KEY");
            b(
                &mut l,
                "        ADD 1 TO R-VAL ON SIZE ERROR CONTINUE END-ADD",
            );
            b(&mut l, "        REWRITE RND-REC");
            if r.chance(50) {
                b(&mut l, "            INVALID KEY DISPLAY \"GONE\"");
                b(&mut l, "        END-REWRITE");
            }
            b(&mut l, "END-READ");
            look(&mut l, &mut r, "FS2", plain);
        }
        // A record is written by key: new, or there already.
        4 => {
            if r.chance(85) {
                b(&mut l, "MOVE 777 TO R-VAL");
            }
            if r.chance(85) {
                b(&mut l, "MOVE \"ZZ\" TO R-X");
            }
            b(&mut l, "WRITE RND-REC");
            if r.chance(20) {
                // A statement closed by its END- word before the NOT
                // phrase, which is the WRITE's.
                b(&mut l, "    INVALID KEY");
                b(&mut l, "        REWRITE RND-REC END-REWRITE");
                b(&mut l, "    NOT INVALID KEY DISPLAY \"WRITTEN\"");
                b(&mut l, "END-WRITE");
            } else if plain || r.chance(60) {
                b(&mut l, "    INVALID KEY DISPLAY \"THERE ALREADY\"");
                b(&mut l, "    NOT INVALID KEY DISPLAY \"WRITTEN\"");
                b(&mut l, "END-WRITE");
            }
            look(&mut l, &mut r, "FS2", plain);
        }
        // A record is deleted by key.
        5 => {
            b(&mut l, "DELETE RND-F");
            if r.chance(25) {
                b(&mut l, "    INVALID KEY");
                b(&mut l, "        MOVE 10 TO R-KEY");
                b(&mut l, "        READ RND-F END-READ");
                b(&mut l, "    NOT INVALID KEY DISPLAY \"DELETED\"");
                b(&mut l, "END-DELETE");
            } else if plain || r.chance(60) {
                b(&mut l, "    INVALID KEY DISPLAY \"NOTHING TO DELETE\"");
                b(&mut l, "    NOT INVALID KEY DISPLAY \"DELETED\"");
                b(&mut l, "END-DELETE");
            }
            look(&mut l, &mut r, "FS2", plain);
        }
        // Two keys one after the other, the second status hiding the first.
        6 => {
            b(&mut l, "READ RND-F");
            b(&mut l, "    INVALID KEY CONTINUE");
            b(&mut l, "END-READ");
            b(&mut l, "MOVE 20 TO R-KEY");
            b(&mut l, "READ RND-F");
            b(&mut l, "    INVALID KEY DISPLAY \"NO 20\"");
            b(&mut l, "    NOT INVALID KEY DISPLAY \"20 IS \" R-VAL");
            b(&mut l, "END-READ");
            look(&mut l, &mut r, "FS2", plain);
        }
        // READ by the alternate key: that key is read, and where no
        // record is found nothing else of the record is there.
        8 | 9 => {
            b(&mut l, "READ RND-F KEY IS R-VAL");
            if plain || r.chance(60) {
                b(&mut l, "    INVALID KEY");
                b(&mut l, "        DISPLAY \"NO \" R-VAL");
                if r.chance(30) {
                    b(&mut l, "        DISPLAY \"KEY \" R-KEY");
                }
                b(&mut l, "    NOT INVALID KEY");
                b(&mut l, "        DISPLAY \"GOT \" R-KEY \" \" R-X");
                b(&mut l, "END-READ");
            } else if r.chance(70) {
                b(&mut l, "IF FS2 = \"00\"");
                b(&mut l, "    DISPLAY \"GOT \" RND-REC");
                b(&mut l, "ELSE");
                b(&mut l, "    DISPLAY \"NO \" R-VAL \" \" FS2");
                b(&mut l, "END-IF");
            } else {
                b(&mut l, "DISPLAY \"GOT \" R-KEY");
            }
        }
        // Read through, in the order of the keys.
        _ => {
            b(&mut l, "OPEN INPUT SEQ-F");
            look(&mut l, &mut r, "FS1", plain);
            b(&mut l, "PERFORM 4 TIMES");
            b(&mut l, "    READ SEQ-F");
            b(&mut l, "        AT END DISPLAY \"END\"");
            b(&mut l, "        NOT AT END");
            b(
                &mut l,
                "            DISPLAY \"REC \" S-KEY \" \" S-VAL \" \" S-X",
            );
            b(&mut l, "    END-READ");
            if r.chance(40) {
                b(
                    &mut l,
                    "    IF FS1 = \"46\" DISPLAY \"PAST THE END\" END-IF",
                );
            }
            b(&mut l, "END-PERFORM");
            if r.chance(30) {
                b(&mut l, "DISPLAY \"LAST \" S-KEY");
            }
            b(&mut l, "CLOSE SEQ-F");
            look(&mut l, &mut r, "FS1", plain);
        }
    }
    if pattern != 7 {
        b(&mut l, "CLOSE RND-F");
        look(&mut l, &mut r, "FS2", plain);
        // What is in the file now.
        if r.chance(60) {
            b(&mut l, "OPEN INPUT SEQ-F");
            b(&mut l, "IF FS1 = \"00\"");
            b(&mut l, "    PERFORM 5 TIMES");
            b(&mut l, "        READ SEQ-F");
            b(&mut l, "            AT END CONTINUE");
            b(
                &mut l,
                "            NOT AT END DISPLAY \"IN FILE \" SEQ-REC",
            );
            b(&mut l, "        END-READ");
            b(&mut l, "    END-PERFORM");
            b(&mut l, "    CLOSE SEQ-F");
            b(&mut l, "END-IF");
        }
    }
    b(&mut l, "DISPLAY \"DONE \" W-N \" \" W-X");
    b(&mut l, "STOP RUN.");
    for line in &l {
        assert!(
            line.len() <= 72,
            "the generator wrote a line past column 72: {}",
            line
        );
    }
    let mut out = l.join("\n");
    out.push('\n');
    out
}

#[test]
fn what_a_run_does_with_indexed_files_the_checks_have_reported() {
    let s = strength();
    let only: Option<u64> = std::env::var("COBNEO_STRESS_SEED")
        .ok()
        .and_then(|v| v.parse().ok());
    let (mut unset, mut unread, mut compiled, mut clean) = (0u64, 0u64, 0u64, 0u64);
    let start = Instant::now();
    let programs = s.programs / 2;
    for k in 0..programs {
        let seed = 21_000_000 + k;
        if only.is_some_and(|o| o != seed) {
            continue;
        }
        let src = indexed_program(seed);
        let fail = |what: String| -> ! {
            panic!("seed {}: {}\n---- the program ----\n{}", seed, what, src)
        };
        let built = match cobol_neo::build(&src, "keyed.cbl", Level::Warn) {
            Ok(b) => b,
            Err(d) => fail(format!("not translated: {:#?}", d)),
        };
        let dir = common::workdir("stress-indexed");
        let run = cobol_neo::interp::run_limited(&built.lowered, &dir, 200_000);
        let stopped = match &run.error {
            Some(e) if e.contains("has no FILE STATUS") => true,
            Some(e) => fail(format!("the reference interpreter stopped: {}", e)),
            None => false,
        };
        if let Some(d) = read_again(
            &format!("seed {}", seed),
            &built,
            &run,
            &dir,
            "stress-indexed-again",
            400_000,
        ) {
            fail(d);
        }
        unset += run.trace.uninitialised.len() as u64;
        unread += run.trace.unchecked_status.len() as u64;
        for (seen, code, what) in [
            (&run.trace.truncations, "NEO1", "digits were dropped"),
            (
                &run.trace.uninitialised,
                "NEO5",
                "storage never set, or a record no READ had found, was read",
            ),
            (
                &run.trace.unchecked_status,
                "NEO6",
                "a FILE STATUS was left unread",
            ),
        ] {
            let lost = missed(seen, &built.diags, code);
            if !lost.is_empty() {
                fail(format!(
                    "{} on line(s) {:?} and {} said nothing there",
                    what, lost, code
                ));
            }
        }
        // With GnuCOBOL too, where the run read nothing unset and was not
        // stopped. The file itself is not compared: each keeps an indexed
        // file in a form of its own.
        let quiet = run.trace.uninitialised.is_empty() && !stopped;
        clean += quiet as u64;
        if quiet && (compiled < s.compiled / 2 || only.is_some()) {
            let wd = common::workdir(&format!("stress-indexed-{}", k));
            std::fs::write(wd.join("prog.source.cbl"), &src).unwrap();
            let reference = common::Ran {
                stdout: run.stdout.clone(),
                code: run.code,
                files: Default::default(),
            };
            let gnu = common::run_cobol(&built.output.cobol, &wd, &[]);
            if reference != gnu {
                common::assert_same(&format!("seed {}", seed), &reference, &gnu);
            }
            compiled += 1;
        }
    }
    if only.is_some() {
        return;
    }
    println!(
        "stress ({}): {} generated programs with indexed files in {:.1} s: {} reads of unset storage or of a record not found and \
         {} FILE STATUS left unread were seen, all reported; {} runs read nothing unset; {} also agreed with GnuCOBOL",
        s.name,
        programs,
        start.elapsed().as_secs_f64(),
        unset,
        unread,
        clean,
        compiled
    );
    assert!(
        unset > 0 && unread > 0 && clean > 0 && compiled > 0,
        "the generator should reach every kind of run"
    );
}

// ---- soundness: VALIDATE and discriminated REDEFINES ----

/// A program with an UNTRUSTED record and storage under a discriminator,
/// loaded from literals (some of them not valid), and read in and out of
/// VALIDATE, IF, EVALUATE, loops and performed paragraphs.
struct Guarded {
    r: Rng,
    l: Vec<String>,
}

impl Guarded {
    fn b(&mut self, ind: usize, t: &str) {
        self.l.push(format!("{}{}", " ".repeat(11 + 4 * ind), t));
    }

    fn all(&mut self, ind: usize, ts: &[&str]) {
        for t in ts {
            self.b(ind, t);
        }
    }

    /// One statement that stores, or reads, without branching.
    fn simple(&mut self, ind: usize) {
        match self.r.below(24) {
            0 | 1 => {
                // Kind, N (1 to 500), Q, text: some are not valid.
                let lit = *self.r.pick(&[
                    "D04207XYZ",
                    "D50099ABC",
                    "R00100DEF",
                    "D00003GHI",
                    "D00012ABC",
                    "D99911ABC",
                    "DA1234ABC",
                    "D0421XABC",
                ]);
                self.b(ind, &format!("MOVE \"{}\" TO IN-REC", lit));
            }
            2 => self.b(ind, "MOVE K TO I-Q"),
            3 | 4 => {
                let lit = *self.r.pick(&["N123456", "T654321", "N000001", "T000900"]);
                self.b(ind, &format!("MOVE \"{}\" TO MSG", lit));
            }
            5 => {
                let k = *self.r.pick(&["N", "T", "X"]);
                self.b(ind, &format!("MOVE \"{}\" TO M-KIND", k));
            }
            6 => self.b(ind, "MOVE 5 TO M-A"),
            7 => self.b(ind, "MOVE I-N TO W-N"),
            8 => self.all(
                ind,
                &["ADD I-Q TO W-N", "    ON SIZE ERROR CONTINUE END-ADD"],
            ),
            9 => self.all(
                ind,
                &[
                    "COMPUTE W-N = I-N + I-Q",
                    "    ON SIZE ERROR CONTINUE",
                    "END-COMPUTE",
                ],
            ),
            10 => self.b(ind, "MOVE IN-REC TO W-T"),
            11 => self.all(ind, &["IF I-N > 100", "    DISPLAY \"BIG\"", "END-IF"]),
            12 => self.b(ind, "DISPLAY \"T \" I-T \" \" I-KIND"),
            13 => self.all(
                ind,
                &["IF I-KIND = \"D\"", "    DISPLAY \"KIND D\"", "END-IF"],
            ),
            14 => self.all(
                ind,
                &["IF I-N IS NUMERIC", "    DISPLAY \"NUMERIC\"", "END-IF"],
            ),
            15 => self.b(ind, "MOVE 1 TO CELL(I-Q)"),
            16 => self.b(ind, "MOVE M-A TO W-N"),
            17 => self.all(
                ind,
                &["ADD M-B TO W-N", "    ON SIZE ERROR CONTINUE END-ADD"],
            ),
            18 => self.b(ind, "DISPLAY \"B \" M-BODY"),
            19 => self.b(ind, "MOVE M-BODY TO W-T"),
            20 => self.b(ind, "DISPLAY \"A \" M-A"),
            21 => self.all(ind, &["IF M-A > 100", "    DISPLAY \"A BIG\"", "END-IF"]),
            22 => self.all(ind, &["IF I-Q IS ZERO", "    DISPLAY \"Q ZERO\"", "END-IF"]),
            _ => self.all(ind, &["ADD 1 TO CNT", "    ON SIZE ERROR CONTINUE END-ADD"]),
        }
    }

    /// One to three statements. `level` is 0 in the first paragraph, 1
    /// and 2 in the performed ones; `looping` inside a PERFORM VARYING.
    fn block(&mut self, ind: usize, depth: u32, level: u32, looping: bool) {
        for _ in 0..1 + self.r.below(3) {
            let pick = self.r.below(100);
            if depth >= 3 || pick < 45 {
                self.simple(ind);
            } else if pick < 60 {
                self.b(ind, "VALIDATE IN-REC");
                // INVALID has to be there; half of them leave.
                self.b(ind + 1, "INVALID");
                self.block(ind + 2, depth + 1, level, looping);
                if self.r.chance(50) {
                    self.b(ind + 2, "GO TO P-END");
                }
                if self.r.chance(75) {
                    self.b(ind + 1, "NOT INVALID");
                    self.block(ind + 2, depth + 1, level, looping);
                }
                self.b(ind, "END-VALIDATE");
            } else if pick < 73 {
                let test = *self.r.pick(&[
                    "IF M-KIND = \"N\"",
                    "IF M-IS-NUM",
                    "IF M-KIND NOT = \"T\"",
                    "IF M-KIND = \"N\" AND M-A > 100",
                    "IF M-A > 100 AND M-KIND = \"N\"",
                    "IF M-KIND = \"T\" OR M-B = 900",
                    "IF CNT < 5",
                    "IF K = 1",
                ]);
                self.b(ind, test);
                self.block(ind + 1, depth + 1, level, looping);
                if self.r.chance(45) {
                    self.b(ind, "ELSE");
                    self.block(ind + 1, depth + 1, level, looping);
                }
                self.b(ind, "END-IF");
            } else if pick < 81 {
                if self.r.chance(60) {
                    self.b(ind, "EVALUATE M-KIND");
                    self.b(ind + 1, "WHEN \"N\"");
                    self.block(ind + 2, depth + 1, level, looping);
                    if self.r.chance(60) {
                        self.b(ind + 1, "WHEN \"T\"");
                        self.block(ind + 2, depth + 1, level, looping);
                    }
                } else {
                    self.b(ind, "EVALUATE TRUE");
                    self.b(ind + 1, "WHEN M-KIND = \"N\"");
                    self.block(ind + 2, depth + 1, level, looping);
                    if self.r.chance(60) {
                        self.b(ind + 1, "WHEN CNT > 3");
                        self.block(ind + 2, depth + 1, level, looping);
                    }
                }
                if self.r.chance(60) {
                    self.b(ind + 1, "WHEN OTHER");
                    self.block(ind + 2, depth + 1, level, looping);
                }
                self.b(ind, "END-EVALUATE");
            } else if pick < 91 && level < 2 {
                let to = if level == 0 && self.r.chance(50) {
                    1
                } else {
                    2
                };
                if self.r.chance(25) {
                    self.b(ind, &format!("PERFORM P-SUB{} 2 TIMES", to));
                } else {
                    self.b(ind, &format!("PERFORM P-SUB{}", to));
                }
            } else if !looping && self.r.chance(50) {
                self.all(
                    ind,
                    &["PERFORM VARYING K FROM 1 BY 1", "        UNTIL K > 2"],
                );
                self.block(ind + 1, depth + 1, level, true);
                self.b(ind, "END-PERFORM");
            } else {
                self.b(ind, "PERFORM 2 TIMES");
                self.block(ind + 1, depth + 1, level, looping);
                self.b(ind, "END-PERFORM");
            }
        }
    }
}

fn guarded_program(seed: u64) -> String {
    let mut g = Guarded {
        r: Rng::new(seed),
        l: Vec::new(),
    };
    for t in [
        "IDENTIFICATION DIVISION.",
        "PROGRAM-ID. GUARDED IS NEO PROGRAM.",
        "DATA DIVISION.",
        "WORKING-STORAGE SECTION.",
        "01  IN-REC UNTRUSTED.",
        "    05  I-KIND PIC X.",
        "    05  I-N PIC 9(3) RANGE 1 THRU 500.",
        "    05  I-Q PIC 9(2).",
        "    05  I-T PIC X(3).",
        "01  MSG.",
        "    05  M-KIND PIC X.",
        "        88  M-IS-NUM VALUE \"N\".",
        "    05  M-BODY PIC X(6).",
        "    05  M-NUM REDEFINES M-BODY DISCRIMINATED BY M-KIND.",
        "        10  M-A PIC 9(3).",
        "        10  M-B PIC 9(3).",
        "01  W-N PIC 9(4) VALUE 0.",
        "01  W-T PIC X(9) VALUE SPACES.",
        "01  K PIC 9 VALUE 1.",
        "01  CNT PIC 9(2) VALUE 0.",
        "01  TAB.",
        "    05  CELL PIC 9 OCCURS 20 TIMES.",
        "PROCEDURE DIVISION.",
        "P-MAIN.",
    ] {
        g.l.push(format!("       {}", t));
    }
    // Most programs load both before anything else; the rest may read
    // what was never set.
    if g.r.chance(85) {
        g.b(0, "MOVE \"D04207XYZ\" TO IN-REC");
    }
    if g.r.chance(85) {
        g.b(0, "MOVE \"N123456\" TO MSG");
    }
    for _ in 0..1 + g.r.below(3) {
        g.block(0, 0, 0, false);
    }
    g.b(0, "GO TO P-END.");
    g.l.push("       P-SUB1.".into());
    g.block(0, 1, 1, false);
    g.b(0, "CONTINUE.");
    g.l.push("       P-SUB2.".into());
    g.block(0, 1, 2, false);
    g.b(0, "CONTINUE.");
    g.l.push("       P-END.".into());
    g.b(0, "DISPLAY \"DONE \" W-N \" \" CNT \" \" W-T");
    g.b(0, "STOP RUN.");
    let mut out = String::new();
    for line in g.l {
        assert!(
            line.len() <= 72,
            "the generator wrote a line past column 72: {}",
            line
        );
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// NEO3 and NEO4 against a monitored run: every use of an item of an
/// UNTRUSTED record that no VALIDATE had passed, and every read of a view
/// outside a test of its discriminator, must have been reported. And a
/// run that takes for a number what is not one must have been warned of.
#[test]
fn what_a_run_uses_unvalidated_or_untested_the_checks_have_reported() {
    let s = strength();
    let only: Option<u64> = std::env::var("COBNEO_STRESS_SEED")
        .ok()
        .and_then(|v| v.parse().ok());
    let (mut unvalidated, mut untested, mut not_numbers, mut clean, mut compiled) =
        (0u64, 0u64, 0u64, 0u64, 0u64);
    let start = Instant::now();
    let programs = s.programs / 2;
    let dir = common::workdir("stress-guarded");
    for k in 0..programs {
        let seed = 12_000_000 + k;
        if only.is_some_and(|o| o != seed) {
            continue;
        }
        let src = guarded_program(seed);
        let fail = |what: String| -> ! {
            panic!("seed {}: {}\n---- the program ----\n{}", seed, what, src)
        };
        let built = match cobol_neo::build(&src, "guarded.cbl", Level::Warn) {
            Ok(b) => b,
            Err(d) => fail(format!("not translated: {:#?}", d)),
        };
        let run = cobol_neo::interp::run_limited(&built.lowered, &dir, 200_000);
        // Digits that are not digits, taken as a number: COBOL does not
        // say what happens then. One of the three checks that guard
        // against it must have spoken at that line.
        let mut stopped = false;
        if let Some(e) = &run.error {
            let line: Option<u32> = e
                .strip_prefix("line ")
                .and_then(|t| t.split(':').next())
                .and_then(|n| n.parse().ok());
            match line {
                Some(l) if e.contains("does not hold a number") => {
                    let warned = ["NEO3", "NEO4", "NEO5"]
                        .iter()
                        .any(|c| missed(&[l], &built.diags, c).is_empty());
                    if !warned {
                        fail(format!(
                            "the run stopped ({}) and no check had said anything there",
                            e
                        ));
                    }
                    not_numbers += 1;
                    stopped = true;
                }
                _ => fail(format!("the reference interpreter stopped: {}", e)),
            }
        }
        if let Some(d) = read_again(
            &format!("seed {}", seed),
            &built,
            &run,
            &dir,
            "stress-guarded-again",
            400_000,
        ) {
            fail(d);
        }
        unvalidated += run.trace.unvalidated.len() as u64;
        untested += run.trace.undiscriminated.len() as u64;
        for (seen, code, what) in [
            (&run.trace.truncations, "NEO1", "digits were dropped"),
            (
                &run.trace.unvalidated,
                "NEO3",
                "an item no VALIDATE had passed was used",
            ),
            (
                &run.trace.undiscriminated,
                "NEO4",
                "a view was read with its discriminator untested",
            ),
            (
                &run.trace.uninitialised,
                "NEO5",
                "storage never set was read",
            ),
        ] {
            let lost = missed(seen, &built.diags, code);
            if !lost.is_empty() {
                fail(format!(
                    "{} on line(s) {:?} and {} said nothing there",
                    what, lost, code
                ));
            }
        }
        // With GnuCOBOL too, where the run did nothing COBOL leaves open.
        let quiet =
            !stopped && run.trace.uninitialised.is_empty() && run.trace.unvalidated.is_empty();
        clean += quiet as u64;
        if quiet && (compiled < s.compiled / 2 || only.is_some()) {
            let wd = common::workdir(&format!("stress-guarded-{}", k));
            std::fs::write(wd.join("prog.source.cbl"), &src).unwrap();
            let reference = common::Ran {
                stdout: run.stdout.clone(),
                code: run.code,
                files: Default::default(),
            };
            let gnu = common::run_cobol(&built.output.cobol, &wd, &[]);
            if reference != gnu {
                common::assert_same(&format!("seed {}", seed), &reference, &gnu);
            }
            compiled += 1;
        }
    }
    if only.is_some() {
        return;
    }
    println!(
        "stress ({}): {} generated programs with VALIDATE and discriminators in {:.1} s: {} uses of unvalidated items and \
         {} reads of a view with its discriminator untested were seen, all reported; {} runs took for a number what was \
         not one, all at a line a check had reported; {} runs did none of these; {} also agreed with GnuCOBOL",
        s.name,
        programs,
        start.elapsed().as_secs_f64(),
        unvalidated,
        untested,
        not_numbers,
        clean,
        compiled
    );
    assert!(
        unvalidated > 0 && untested > 0 && clean > 0,
        "the generator should reach every kind of run"
    );
}

// ---- COPY: a program cut into copybooks is the same program ----

/// A line, with the line of the uncut program it is (0 for a line of a
/// COPY statement that the cutting wrote).
type CutLine = (u32, String);

struct Cut {
    main: Vec<CutLine>,
    /// The copybooks, CUT1 the first.
    books: Vec<Vec<CutLine>>,
    /// Copybooks copied with REPLACING.
    replaced: u64,
    /// Copybooks copied from a copybook.
    nested: u64,
}

fn is_continuation(l: &str) -> bool {
    l.chars().nth(6) == Some('-')
}

/// The words of a line that REPLACING could put back: on a line of plain
/// text only, with no literal and no comment in it.
fn plain_words(l: &str) -> Vec<String> {
    let chars: Vec<char> = l.chars().collect();
    if chars.len() < 8
        || chars.len() > 72
        || chars[6] != ' '
        || l.contains('"')
        || l.contains('\'')
        || l.contains("*>")
        || l.contains('\t')
    {
        return Vec::new();
    }
    let text: String = chars[7..].iter().collect();
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .filter(|w| {
            w.len() >= 5
                && w.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                && !w.ends_with('-')
                && *w != "REPLACING"
        })
        .map(String::from)
        .collect()
}

/// One word of a line for another, where it stands as a whole word.
fn swap_word(l: &str, from: &str, to: &str) -> String {
    if plain_words(l).iter().all(|w| w != from) {
        return l.to_string();
    }
    let mut out = String::new();
    let mut word = String::new();
    for c in l.chars().chain(std::iter::once('\n')) {
        if c.is_ascii_alphanumeric() || c == '-' {
            word.push(c);
            continue;
        }
        out.push_str(if word == from { to } else { &word });
        word.clear();
        if c != '\n' {
            out.push(c);
        }
    }
    out
}

/// Lines of a program taken out into copybooks, a COPY statement left in
/// their place: twice over, so that a copybook can come to hold a COPY.
fn cut_into_books(src: &str, r: &mut Rng) -> Cut {
    let mut cut = Cut {
        main: src
            .lines()
            .enumerate()
            .map(|(n, l)| (n as u32 + 1, l.to_string()))
            .collect(),
        books: Vec::new(),
        replaced: 0,
        nested: 0,
    };
    for _round in 0..2 {
        for _ in 0..1 + r.below(3) {
            let n = cut.main.len();
            let a = r.below(n as u64) as usize;
            let b = (a + r.below(1 + (n as u64) / 3) as usize).min(n - 1);
            let m = &cut.main;
            // A literal is not continued from one file into another, and
            // a COPY statement the cutting wrote stays whole.
            if is_continuation(&m[a].1)
                || (b + 1 < n && is_continuation(&m[b + 1].1))
                || (m[a].0 == 0 && a > 0 && m[a - 1].0 == 0)
                || (m[b].0 == 0 && b + 1 < n && m[b + 1].0 == 0)
            {
                continue;
            }
            let mut book: Vec<CutLine> = cut.main[a..=b].to_vec();
            let name = format!("CUT{}", cut.books.len() + 1);
            let holds_copy = book.iter().any(|l| l.0 == 0);
            // REPLACING of a copybook reaches the copybooks under it, and
            // only one COPY of such a chain may have it: none here.
            let mut copy = vec![(0, format!("       COPY {}.", name))];
            if holds_copy {
                cut.nested += 1;
            } else if r.chance(50) {
                let words: Vec<String> = book.iter().flat_map(|l| plain_words(&l.1)).collect();
                if !words.is_empty() {
                    let word = r.pick(&words).clone();
                    let mut stand_in = format!("ZQ{}", cut.books.len() + 1);
                    while stand_in.len() < word.len() {
                        stand_in.push('Z');
                    }
                    if stand_in.len() == word.len() && !src.contains(&stand_in) {
                        for l in &mut book {
                            l.1 = swap_word(&l.1, &word, &stand_in);
                        }
                        copy = vec![
                            (0, format!("       COPY {}", name)),
                            (0, format!("           REPLACING {} BY {}.", stand_in, word)),
                        ];
                        cut.replaced += 1;
                    }
                }
            }
            cut.books.push(book);
            cut.main.splice(a..=b, copy);
        }
    }
    cut
}

fn text_of(lines: &[CutLine]) -> String {
    let mut s: String = lines
        .iter()
        .map(|l| l.1.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    s.push('\n');
    s
}

impl Cut {
    fn library(&self) -> cobol_neo::copy::Books {
        cobol_neo::copy::Books(
            self.books
                .iter()
                .enumerate()
                .map(|(n, b)| (format!("CUT{}", n + 1), text_of(b)))
                .collect(),
        )
    }

    /// The line of the uncut program that a line of a file is.
    fn uncut(&self, file: &Option<String>, line: u32) -> u32 {
        if line == 0 {
            return 0;
        }
        let lines = match file {
            None => &self.main,
            Some(name) => {
                let n: usize = name
                    .strip_prefix("CUT")
                    .and_then(|n| n.parse().ok())
                    .unwrap_or_else(|| panic!("{} is not a copybook of the test", name));
                &self.books[n - 1]
            }
        };
        lines[line as usize - 1].0
    }
}

/// What is compared of a diagnostic: where it is, what it is; and what it
/// says, unless that names another line (which is then named by its file).
fn told(d: &Diag, line: u32) -> (u32, &'static str, Sev, String) {
    let msg = if d.msg.contains(" line ") {
        String::new()
    } else {
        d.msg.clone()
    };
    (line, d.code, d.sev, msg)
}

/// A translation without what must differ when lines come from a
/// copybook: the message of a generated subscript check names its line,
/// "44" whole and "8 of CUT3" cut (and a longer message is a literal
/// continued on one line more).
fn without_line_names(cobol: &str) -> String {
    // A literal continued over a line ('-' in column 7, then the literal
    // opened again, wherever the statement stands) is one literal.
    let mut joined = String::new();
    for line in cobol.lines() {
        match line.strip_prefix("      -") {
            Some(rest) => {
                let rest = rest.trim_start();
                joined.push_str(rest.strip_prefix('"').unwrap_or(rest));
            }
            None => {
                joined.push('\n');
                joined.push_str(line);
            }
        }
    }
    // A message is written as literals short enough for a line each, and
    // a longer name of a line breaks it elsewhere: the literals are put
    // together again, and the lines.
    let flat = joined
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace("\" \"", "");
    let mut out = String::new();
    let mut rest = flat.as_str();
    while let Some(at) = rest.find("(source line ") {
        out.push_str(&rest[..at]);
        out.push_str("(source line)");
        rest = &rest[at..];
        rest = &rest[rest.find(')').map(|e| e + 1).unwrap_or(rest.len())..];
    }
    out.push_str(rest);
    out
}

#[test]
fn a_program_cut_into_copybooks_is_the_same_program() {
    let s = strength();
    let dir = common::workdir("stress-copy");
    let (whole_dir, cut_dir) = (dir.join("whole"), dir.join("cut"));
    let corpus = corpus();
    let options = cobol_neo::diag::Options::new(Level::Warn);
    let (mut translated, mut refused, mut books, mut replaced, mut nested, mut findings) =
        (0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
    let start = Instant::now();
    let only: Option<u64> = std::env::var("COBNEO_STRESS_SEED")
        .ok()
        .and_then(|v| v.parse().ok());
    for k in 0..s.programs {
        let seed = 15_000_000 + k;
        if only.is_some_and(|o| o != seed) {
            continue;
        }
        let mut r = Rng::new(seed);
        let src = match k % 4 {
            0 => program(seed),
            1 => file_program(seed),
            2 => guarded_program(seed),
            _ => r.pick(&corpus).clone(),
        };
        let cut = cut_into_books(&src, &mut r);
        let fail = |what: String| -> ! {
            let mut shown = format!("---- the source, cut ----\n{}", text_of(&cut.main));
            for (n, b) in cut.books.iter().enumerate() {
                shown.push_str(&format!("---- CUT{} ----\n{}", n + 1, text_of(b)));
            }
            panic!("seed {}: {}\n{}", seed, what, shown)
        };
        books += cut.books.len() as u64;
        replaced += cut.replaced;
        nested += cut.nested;
        let whole = cobol_neo::build(&src, "stressed.cbl", Level::Warn);
        let parts = cobol_neo::build_in(
            &text_of(&cut.main),
            "stressed.cbl",
            &cut.library(),
            &options,
        );
        let back = |d: &Diag| told(d, cut.uncut(&d.file, d.line));
        let (whole, parts) = match (whole, parts) {
            (Ok(w), Ok(p)) => (w, p),
            (Err(w), Err(p)) => {
                // Refused whole, refused cut: for the same reason, at the
                // same place.
                let mut a: Vec<_> = w.iter().map(|d| told(d, d.line)).collect();
                let mut b: Vec<_> = p.iter().map(back).collect();
                a.sort();
                b.sort();
                if a != b {
                    fail(format!(
                        "refused differently:\nwhole {:#?}\ncut {:#?}",
                        w, p
                    ));
                }
                refused += 1;
                continue;
            }
            (Ok(_), Err(p)) => fail(format!("translated whole, refused cut: {:#?}", p)),
            (Err(w), Ok(_)) => fail(format!("refused whole, translated cut: {:#?}", w)),
        };
        translated += 1;
        let (flat_whole, flat_cut) = (
            without_line_names(&whole.output.cobol),
            without_line_names(&parts.output.cobol),
        );
        if flat_whole != flat_cut {
            // Where they part, the names of lines and the breaks aside.
            let at = flat_whole
                .bytes()
                .zip(flat_cut.bytes())
                .position(|(x, y)| x != y)
                .unwrap_or(flat_whole.len().min(flat_cut.len()));
            let from = at.saturating_sub(60);
            let show = |t: &str| {
                String::from_utf8_lossy(&t.as_bytes()[from..t.len().min(at + 60)]).into_owned()
            };
            fail(format!(
                "the translations differ:\n  whole: ...{}...\n  cut:   ...{}...",
                show(&flat_whole),
                show(&flat_cut)
            ));
        }
        // The source map leads to the same lines: compared as runs of
        // lines, since a message that names "8 of CUT3" for "44"
        // may be continued on one line more.
        let runs = |m: Vec<(u32, &'static str)>| -> Vec<(u32, &'static str)> {
            let mut out: Vec<(u32, &'static str)> = Vec::new();
            for e in m {
                if out.last() != Some(&e) {
                    out.push(e);
                }
            }
            out
        };
        let w: Vec<_> = whole
            .output
            .map
            .iter()
            .map(|m| (m.source, m.kind))
            .collect();
        let p: Vec<_> = parts
            .output
            .map
            .iter()
            .map(|m| (cut.uncut(&m.file, m.source), m.kind))
            .collect();
        let (w, p) = (runs(w), runs(p));
        if let Some(i) = (0..w.len().max(p.len())).find(|&i| w.get(i) != p.get(i)) {
            fail(format!(
                "the source maps part at their run {}: whole {:?}, cut {:?}",
                i + 1,
                w.get(i),
                p.get(i)
            ));
        }
        // The same findings, at the same lines.
        let mut a: Vec<_> = whole.diags.iter().map(|d| told(d, d.line)).collect();
        let mut b: Vec<_> = parts.diags.iter().map(back).collect();
        a.sort();
        b.sort();
        if a != b {
            fail(format!(
                "the findings differ:\nwhole {:#?}\ncut {:#?}",
                whole.diags, parts.diags
            ));
        }
        findings += a.len() as u64;
        // And the same run, seen to do the same things at the same lines.
        for d in [&whole_dir, &cut_dir] {
            let _ = std::fs::remove_dir_all(d);
            std::fs::create_dir_all(d).unwrap();
        }
        let rw = cobol_neo::interp::run_limited(&whole.lowered, &whole_dir, 200_000);
        let rp = cobol_neo::interp::run_limited(&parts.lowered, &cut_dir, 200_000);
        let shown = |out: &[u8]| without_line_names(&String::from_utf8_lossy(out));
        if (shown(&rw.stdout), rw.code, rw.error.is_some())
            != (shown(&rp.stdout), rp.code, rp.error.is_some())
        {
            fail(format!(
                "the runs differ: whole ended with {} ({:?}), cut with {} ({:?})",
                rw.code, rw.error, rp.code, rp.error
            ));
        }
        let lines = |t: &[u32]| -> Vec<u32> {
            t.iter()
                .map(|&l| {
                    let at = parts.lowered.sources.locate(l);
                    cut.uncut(&at.file, at.line)
                })
                .collect()
        };
        let (tw, tp) = (&rw.trace, &rp.trace);
        if tw.truncations != lines(&tp.truncations)
            || tw.uninitialised != lines(&tp.uninitialised)
            || tw.unchecked_status != lines(&tp.unchecked_status)
            || tw.unvalidated != lines(&tp.unvalidated)
            || tw.undiscriminated != lines(&tp.undiscriminated)
        {
            fail(format!(
                "the runs were seen to do different things:\nwhole {:#?}\ncut {:#?}",
                tw, tp
            ));
        }
    }
    println!(
        "stress ({}): {} programs cut into {} copybooks ({} copied with REPLACING, {} from a copybook) in {:.1} s: \
         {} translated to the same COBOL with the same source map, the same {} findings and the same run; {} refused whole and cut alike",
        s.name,
        s.programs,
        books,
        replaced,
        nested,
        start.elapsed().as_secs_f64(),
        translated,
        findings,
        refused
    );
    if only.is_some() {
        return;
    }
    assert!(
        translated > 0 && refused > 0 && replaced > 0 && nested > 0,
        "the cutting should reach every kind of COPY"
    );
}

// ---- a run that goes ever deeper is stopped, not followed ----

#[test]
fn a_paragraph_that_performs_itself_from_deep_inside_is_stopped() {
    // 30 IFs one inside the other, and in the innermost the paragraph
    // performs itself: each turn is 30 statements deeper, and the run is
    // stopped for that before it is for the PERFORMs alone.
    let mut src = String::from(
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. DEEP.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n       01  A PIC 9 VALUE 1.\n       PROCEDURE DIVISION.\n       MAIN-PARA.\n           PERFORM P1.\n           STOP RUN.\n       P1.\n",
    );
    for _ in 0..30 {
        src.push_str("           IF A = 1\n");
    }
    src.push_str("           PERFORM P1\n");
    for _ in 0..30 {
        src.push_str("           END-IF\n");
    }
    src.push_str("           .\n");
    let built =
        cobol_neo::build(&src, "deep.cbl", Level::Warn).unwrap_or_else(|d| panic!("{:#?}", d));
    assert!(
        built.diags.iter().any(|d| d.code == "NEO2"),
        "NEO2 reports the PERFORM: {:#?}",
        built.diags
    );
    let dir = common::workdir("stress-deep-run");
    let run = cobol_neo::interp::run(&built.lowered, &dir);
    let e = run.error.expect("the run is stopped");
    assert!(
        e.contains(&format!(
            "statements nested more than {} deep while running",
            cobol_neo::interp::RUN_NEST_LIMIT
        )),
        "{}",
        e
    );
    assert_eq!(run.code, 1);
}

// ---- sections: a program put into sections is the same program ----

/// The name of the paragraph a line is the header of.
fn paragraph_header(l: &str) -> Option<&str> {
    let name = l.strip_prefix("       ")?.strip_suffix('.')?;
    let ok = !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && name.chars().any(|c| c.is_ascii_alphabetic());
    ok.then_some(name)
}

struct Sectioned {
    lines: Vec<CutLine>,
    sections: u64,
    /// PERFORM and GO TO that were turned to name a section.
    turned: u64,
}

/// Section headers put before paragraphs of a program at random. A header
/// has no statements, so nothing changes; and where a section came to
/// hold one paragraph only, PERFORM and GO TO of that paragraph may name
/// the section instead, which is the same.
fn into_sections(src: &str, r: &mut Rng) -> Option<Sectioned> {
    let lines: Vec<&str> = src.lines().collect();
    let start = lines
        .iter()
        .position(|l| l.contains("PROCEDURE DIVISION"))?;
    if lines[start..].iter().any(|l| l.contains(" SECTION")) {
        return None;
    }
    let headers: Vec<usize> = (start + 1..lines.len())
        .filter(|&i| paragraph_header(lines[i]).is_some())
        .collect();
    if headers.is_empty() {
        return None;
    }
    // Which paragraphs get a section header before them.
    let chosen: Vec<bool> = headers.iter().map(|_| r.chance(60)).collect();
    // The paragraphs that are alone in their section, and its name.
    let mut alone: Vec<(String, String)> = Vec::new();
    for (k, &h) in headers.iter().enumerate() {
        if chosen[k] && (k + 1 == headers.len() || chosen[k + 1]) {
            let name = paragraph_header(lines[h]).unwrap().to_string();
            alone.push((name, format!("SEC-{}", k + 1)));
        }
    }
    let mut out = Sectioned {
        lines: Vec::new(),
        sections: 0,
        turned: 0,
    };
    for (i, l) in lines.iter().enumerate() {
        if let Some(k) = headers.iter().position(|&h| h == i) {
            if chosen[k] {
                out.lines
                    .push((0, format!("       SEC-{} SECTION.", k + 1)));
                out.sections += 1;
            }
        }
        let mut l = l.to_string();
        if i > start && !l.contains('"') && l.chars().nth(6) == Some(' ') {
            for (para, section) in &alone {
                for verb in ["PERFORM ", "GO TO "] {
                    let from = format!("{}{}", verb, para);
                    let Some(at) = l.find(&from) else { continue };
                    let rest = &l[at + from.len()..];
                    let whole_word =
                        !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-');
                    let turned = format!("{}{}{}", &l[..at], verb, section);
                    if whole_word
                        && !rest.trim_start().starts_with("THRU")
                        && turned.len() + rest.len() <= 72
                        && r.chance(60)
                    {
                        l = format!("{}{}", turned, rest);
                        out.turned += 1;
                    }
                }
            }
        }
        out.lines.push((i as u32 + 1, l));
    }
    // In a paragraph that is alone in its section and is performed only
    // as that section, the end of the paragraph is the end of the
    // section: EXIT PARAGRAPH and EXIT SECTION are the same there. (Under
    // a PERFORM of the paragraph by its own name they are not: EXIT
    // SECTION leaves that PERFORM for good.)
    let named = |lines: &[CutLine], para: &str| {
        lines.iter().any(|(_, l)| {
            ["PERFORM ", "GO TO ", "THRU "].iter().any(|verb| {
                l.match_indices(&format!("{}{}", verb, para))
                    .any(|(at, m)| {
                        !l[at + m.len()..]
                            .starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-')
                    })
            })
        })
    };
    // All the exits of a paragraph are turned, or none: with some going
    // to one landing and some to the other, the analysis joins them at
    // two places where it joined at one, and what it gives up as still
    // moving (it gives up at the third join in one place) can differ.
    let mut in_para: Option<(String, bool)> = None;
    for k in 0..out.lines.len() {
        if out.lines[k].0 as usize > start {
            if let Some(name) = paragraph_header(&out.lines[k].1) {
                let turn = alone.iter().any(|(p, _)| p == name)
                    && !named(&out.lines, name)
                    && r.chance(70);
                in_para = Some((name.to_string(), turn));
            }
        }
        if let Some((_, true)) = &in_para {
            if out.lines[k].1.trim() == "EXIT PARAGRAPH" {
                out.lines[k].1 = out.lines[k].1.replace("EXIT PARAGRAPH", "EXIT SECTION");
                out.turned += 1;
            }
        }
    }
    Some(out)
}

#[test]
fn a_program_put_into_sections_is_the_same_program() {
    let s = strength();
    let dir = common::workdir("stress-sections");
    let (plain_dir, sect_dir) = (dir.join("plain"), dir.join("sections"));
    let corpus = corpus();
    let (mut done, mut refused, mut sections, mut turned, mut findings, mut compiled) =
        (0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
    let start = Instant::now();
    let only: Option<u64> = std::env::var("COBNEO_STRESS_SEED")
        .ok()
        .and_then(|v| v.parse().ok());
    for k in 0..s.programs {
        let seed = 18_000_000 + k;
        if only.is_some_and(|o| o != seed) {
            continue;
        }
        let mut r = Rng::new(seed);
        let src = match k % 4 {
            0 => program(seed),
            1 => file_program(seed),
            2 => guarded_program(seed),
            _ => r.pick(&corpus).clone(),
        };
        let Some(sect) = into_sections(&src, &mut r) else {
            continue;
        };
        let text = text_of(&sect.lines);
        let fail = |what: String| -> ! {
            panic!("seed {}: {}\n---- in sections ----\n{}", seed, what, text)
        };
        sections += sect.sections;
        turned += sect.turned;
        let uncut = |line: u32| -> u32 {
            if line == 0 {
                0
            } else {
                sect.lines[line as usize - 1].0
            }
        };
        // A message names paragraphs, and a section is another name.
        let told = |d: &Diag, line: u32| (line, d.code, d.sev);
        let plain = cobol_neo::build(&src, "stressed.cbl", Level::Warn);
        let in_sections = cobol_neo::build(&text, "stressed.cbl", Level::Warn);
        let (plain, in_sections) = match (plain, in_sections) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(a), Err(b)) => {
                let mut x: Vec<_> = a.iter().map(|d| told(d, d.line)).collect();
                let mut y: Vec<_> = b.iter().map(|d| told(d, uncut(d.line))).collect();
                x.sort();
                y.sort();
                if x != y {
                    fail(format!(
                        "refused differently:\nplain {:#?}\nin sections {:#?}",
                        a, b
                    ));
                }
                refused += 1;
                continue;
            }
            (Ok(_), Err(b)) => fail(format!("translated plain, refused in sections: {:#?}", b)),
            (Err(a), Ok(_)) => fail(format!("refused plain, translated in sections: {:#?}", a)),
        };
        done += 1;
        let mut x: Vec<_> = plain.diags.iter().map(|d| told(d, d.line)).collect();
        let mut y: Vec<_> = in_sections
            .diags
            .iter()
            .map(|d| told(d, uncut(d.line)))
            .collect();
        x.sort();
        y.sort();
        if x != y {
            fail(format!(
                "the findings differ:\nplain {:#?}\nin sections {:#?}",
                plain.diags, in_sections.diags
            ));
        }
        findings += x.len() as u64;
        // Every header is written. (The number of lines may differ by
        // more: a message that names line 100 for line 99 can need one
        // line more.)
        let headers = in_sections
            .output
            .cobol
            .lines()
            .filter(|l| l.starts_with("       SEC-") && l.ends_with(" SECTION."))
            .count() as u64;
        if headers != sect.sections {
            fail(format!(
                "{} section headers were written for {}",
                headers, sect.sections
            ));
        }
        for d in [&plain_dir, &sect_dir] {
            let _ = std::fs::remove_dir_all(d);
            std::fs::create_dir_all(d).unwrap();
        }
        let ra = cobol_neo::interp::run_limited(&plain.lowered, &plain_dir, 200_000);
        let rb = cobol_neo::interp::run_limited(&in_sections.lowered, &sect_dir, 200_000);
        let shown = |out: &[u8]| without_line_names(&String::from_utf8_lossy(out));
        if (shown(&ra.stdout), ra.code, ra.error.is_some())
            != (shown(&rb.stdout), rb.code, rb.error.is_some())
        {
            fail(format!(
                "the runs differ: plain ended with {} ({:?}), in sections with {} ({:?})",
                ra.code, ra.error, rb.code, rb.error
            ));
        }
        let lines = |t: &[u32]| -> Vec<u32> { t.iter().map(|&l| uncut(l)).collect() };
        let (ta, tb) = (&ra.trace, &rb.trace);
        if ta.truncations != lines(&tb.truncations)
            || ta.uninitialised != lines(&tb.uninitialised)
            || ta.unchecked_status != lines(&tb.unchecked_status)
            || ta.unvalidated != lines(&tb.unvalidated)
            || ta.undiscriminated != lines(&tb.undiscriminated)
        {
            fail(format!(
                "the runs were seen to do different things:\nplain {:#?}\nin sections {:#?}",
                ta, tb
            ));
        }
        // GnuCOBOL takes the sections the same way. Only programs that
        // need no input and end by themselves are given to it.
        if (compiled < s.compiled || only.is_some())
            && k % 4 == 0
            && sect.turned > 0
            && rb.error.is_none()
        {
            let wd = common::workdir(&format!("stress-sections-{}", k));
            let reference = common::Ran {
                stdout: rb.stdout.clone(),
                code: rb.code,
                files: Default::default(),
            };
            let gnu = common::run_cobol(&in_sections.output.cobol, &wd, &[]);
            if reference != gnu {
                common::assert_same(&format!("seed {}", seed), &reference, &gnu);
            }
            compiled += 1;
        }
    }
    println!(
        "stress ({}): {} programs put into {} sections, {} PERFORM and GO TO turned to name a section, in {:.1} s: \
         {} had the same {} findings and the same run as without sections, {} were refused alike; {} also agreed with GnuCOBOL",
        s.name,
        s.programs,
        sections,
        turned,
        start.elapsed().as_secs_f64(),
        done,
        findings,
        refused,
        compiled
    );
    if only.is_some() {
        return;
    }
    assert!(
        done > 0 && turned > 0 && compiled > 0,
        "the sections should be reached, performed and compiled"
    );
}
