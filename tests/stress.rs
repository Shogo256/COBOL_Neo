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
    for dir in ["tests/programs", "tests/legacy", "tests/crypto", "examples"] {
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

const WORDS: [&str; 60] = [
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
];

fn mutate(src: &str, r: &mut Rng) -> String {
    let mut lines: Vec<String> = src.lines().map(String::from).collect();
    for _ in 0..1 + r.below(3) {
        if lines.is_empty() {
            break;
        }
        let at = r.below(lines.len() as u64) as usize;
        match r.below(9) {
            0 => {
                lines.remove(at);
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

#[test]
fn damaged_sources_get_an_answer_not_a_panic() {
    let s = strength();
    let corpus = corpus();
    let dir = common::workdir("stress-fuzz");
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let mut r = Rng::new(20261205);
    let (mut built, mut refused, mut ran) = (0u64, 0u64, 0u64);
    let mut crashes: Vec<String> = Vec::new();
    let start = Instant::now();
    for n in 0..s.mutants {
        let src = mutate(r.pick(&corpus), &mut r);
        // To find a source that brings the process down (a stack overflow
        // is not a panic), COBNEO_STRESS_DUMP=1 leaves each one on disk.
        if std::env::var("COBNEO_STRESS_DUMP").is_ok() {
            std::fs::write(dir.join("last.cbl"), &src).unwrap();
        }
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            match cobol_neo::build(&src, "fuzz.cbl", Level::Warn) {
                Ok(b) => {
                    // No file is opened for output outside the scratch
                    // directory: the names are those of the corpus.
                    let run = cobol_neo::interp::run_limited(&b.lowered, &dir, 3_000);
                    (true, run.error.is_none())
                }
                Err(d) => {
                    assert!(
                        d.iter()
                            .any(|d| d.sev == Sev::Error && d.line > 0 && !d.msg.is_empty()),
                        "a refusal without an error: {:?}",
                        d
                    );
                    (false, false)
                }
            }
        }));
        match outcome {
            Ok((true, finished)) => {
                built += 1;
                ran += finished as u64;
            }
            Ok((false, _)) => refused += 1,
            Err(_) => {
                if crashes.len() < 3 {
                    crashes.push(format!("mutant {}:\n{}", n, src));
                }
            }
        }
    }
    std::panic::set_hook(quiet);
    println!(
        "stress ({}): {} damaged sources in {:.1} s: {} translated ({} ran to an end), {} refused, {} panics",
        s.name,
        s.mutants,
        start.elapsed().as_secs_f64(),
        built,
        ran,
        refused,
        s.mutants - built - refused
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
    ("N2", "S9(4)", true),
    ("N3", "9(2)V9", true),
    ("N4", "S9(3)V99 COMP-3", true),
    ("N5", "9(5) COMP-3", false),
    ("N6", "S9(2)", false),
    ("N7", "9(1)", true),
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

    fn block(&mut self, depth: usize, count: u64, para: usize) {
        for _ in 0..count {
            self.stmt(depth, para);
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
                if self.r.chance(30) {
                    self.put(depth + 1, "ON SIZE ERROR DISPLAY \"SIZE\"".to_string());
                    self.put(depth, "END-COMPUTE".to_string());
                }
            }
            4 => {
                let (verb, link) = *self.r.pick(&[("ADD", "TO"), ("SUBTRACT", "FROM")]);
                let (o, t) = (self.operand(), self.target());
                self.put(depth, format!("{} {} {} {}", verb, o, link, t));
                if self.r.chance(40) {
                    self.put(depth + 1, "ON SIZE ERROR CONTINUE".to_string());
                    self.put(depth, format!("END-{}", verb));
                }
            }
            5 => {
                let ops: Vec<String> = (0..1 + self.r.below(3)).map(|_| self.operand()).collect();
                self.put(depth, format!("DISPLAY \"D \" {}", ops.join(" \" \" ")));
            }
            6 => match self.r.below(5) {
                0 => self.put(depth, "MOVE \"AB\" TO X1".to_string()),
                1 => self.put(depth, "MOVE X1 TO X2".to_string()),
                2 => self.put(depth, "MOVE \"XYZ042\" TO G1".to_string()),
                3 => self.put(depth, "DISPLAY \"X \" X1 X2 \" \" GA".to_string()),
                _ => self.put(depth, "MOVE X2 TO GA".to_string()),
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
                } else {
                    self.put(depth, "CONTINUE".to_string());
                }
            }
            9 | 10 => {
                let c = self.cond();
                self.put(depth, format!("IF {}", c));
                let n = 1 + self.r.below(3);
                self.block(depth + 1, n, para);
                if self.r.chance(40) {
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
    let v1 = if g.r.chance(50) { " VALUE 7" } else { "" };
    let v2 = if g.r.chance(50) { " VALUE 1.5" } else { "" };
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
         {} lossy stores and {} reads of unset storage were seen, all reported; {} also agreed with GnuCOBOL",
        s.name,
        s.programs,
        start.elapsed().as_secs_f64(),
        ended,
        stopped,
        truncations,
        unset,
        compiled
    );
    if only.is_some() {
        return;
    }
    assert!(
        stopped > 0 && ended > 0 && truncations > 0 && unset > 0,
        "the generator should reach every kind of run"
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
    // The way the file is read; the last three end on a switch of the
    // program's own, and some of those have no FILE STATUS to go by.
    let pattern = r.below(10);
    let plain = pattern >= 7 && r.chance(40);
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
    a(
        &mut l,
        if r.chance(50) {
            "01  FS1 PIC XX VALUE SPACES."
        } else {
            "01  FS1 PIC XX."
        },
    );
    a(&mut l, "    88  OUT-OK VALUE \"00\".");
    a(
        &mut l,
        if r.chance(50) {
            "01  FS2 PIC XX VALUE SPACES."
        } else {
            "01  FS2 PIC XX."
        },
    );
    a(&mut l, "    88  IN-OK VALUE \"00\".");
    a(&mut l, "    88  IN-END VALUE \"10\".");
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
    a(&mut l, "01  SHAPE.");
    a(&mut l, "    05  S-N PIC 9(4) VALUE 1234.");
    a(&mut l, "    05  S-X REDEFINES S-N PIC X(4).");
    a(&mut l, "PROCEDURE DIVISION.");
    a(&mut l, "P-WRITE.");
    b(&mut l, "OPEN OUTPUT OUT-F");
    if r.chance(60) {
        b(&mut l, "IF NOT OUT-OK STOP RUN END-IF");
    }
    let records = r.below(4);
    for k in 0..records {
        b(&mut l, &format!("MOVE {} TO O-N", 100 + 7 * k + r.below(5)));
        if r.chance(85) {
            b(&mut l, &format!("MOVE \"R{}\" TO O-X", k));
        }
        b(&mut l, "WRITE OUT-REC");
        if r.chance(50) {
            b(&mut l, "IF FS1 NOT = \"00\" STOP RUN END-IF");
        }
    }
    b(&mut l, "CLOSE OUT-F");
    if r.chance(50) {
        b(&mut l, "IF NOT OUT-OK DISPLAY \"CLOSE \" FS1 END-IF");
    }
    b(&mut l, "OPEN INPUT IN-F");
    match r.below(3) {
        _ if plain => {}
        0 => b(&mut l, "IF NOT IN-OK STOP RUN END-IF"),
        1 => b(&mut l, "IF FS2 NOT = \"00\" DISPLAY \"OPEN \" FS2 END-IF"),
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
        if !plain && r.chance(60) {
            b(
                l,
                &format!("{}IF NOT IN-OK AND NOT IN-END STOP RUN END-IF", depth),
            );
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
                b(&mut l, &format!("    AT END {}", set));
                if r.chance(30) {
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
    if !plain && r.chance(50) {
        b(&mut l, "IF NOT IN-OK DISPLAY \"CLOSE \" FS2 END-IF");
    }
    b(&mut l, "DISPLAY \"DONE \" CNT");
    b(&mut l, "STOP RUN.");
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

#[test]
fn what_a_run_does_with_files_the_checks_have_reported() {
    let s = strength();
    let only: Option<u64> = std::env::var("COBNEO_STRESS_SEED")
        .ok()
        .and_then(|v| v.parse().ok());
    let (mut unset, mut unread, mut compiled, mut clean) = (0u64, 0u64, 0u64, 0u64);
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
        let dir = common::workdir("stress-files");
        let run = cobol_neo::interp::run_limited(&built.lowered, &dir, 200_000);
        // An I/O error on a file with no FILE STATUS ends the run, as
        // COBOL has it. What the run did until then is still looked at.
        let stopped = match &run.error {
            Some(e) if e.contains("has no FILE STATUS") => true,
            Some(e) => fail(format!("the reference interpreter stopped: {}", e)),
            None => false,
        };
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
        unset > 0 && unread > 0 && clean > 0,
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
