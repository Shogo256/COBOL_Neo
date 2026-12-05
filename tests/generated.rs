// SPDX-License-Identifier: AGPL-3.0-only
//! Differential tests on generated programs: arithmetic over zoned and
//! packed decimal fields of every size and sign, with values at the edges,
//! run in the reference interpreter and, translated, under GnuCOBOL.
mod common;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545F4914F6CDD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.below(xs.len() as u64) as usize]
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

#[derive(Clone)]
struct Field {
    name: String,
    digits: u32,
    scale: u32,
    signed: bool,
    packed: bool,
    binary: bool,
}

impl Field {
    fn pic(&self) -> String {
        let int = self.digits - self.scale;
        let mut s = String::new();
        if self.signed {
            s.push('S');
        }
        if int > 0 {
            s.push_str(&format!("9({})", int));
        }
        if self.scale > 0 {
            s.push_str(&format!("V9({})", self.scale));
        }
        if self.packed {
            s.push_str(" COMP-3");
        }
        if self.binary {
            s.push_str(" BINARY");
        }
        s
    }
}

/// A literal that fits the field: an edge value most of the time.
fn value(r: &mut Rng, f: &Field) -> String {
    let max = "9".repeat(f.digits as usize);
    let digits: String = match r.below(8) {
        0 => "0".repeat(f.digits as usize),
        1 => max,
        2 => format!("{}1", "0".repeat(f.digits as usize - 1)),
        3 => format!("{}8", "9".repeat(f.digits as usize - 1)),
        4 => format!("{}5", "0".repeat(f.digits as usize - 1)),
        5 => format!("5{}", "0".repeat(f.digits as usize - 1)),
        _ => (0..f.digits)
            .map(|_| char::from(b'0' + r.below(10) as u8))
            .collect(),
    };
    let (i, fr) = digits.split_at((f.digits - f.scale) as usize);
    let body = match (i.is_empty(), fr.is_empty()) {
        (_, true) => i.to_string(),
        (true, false) => format!("0.{}", fr),
        (false, false) => format!("{}.{}", i, fr),
    };
    let neg = f.signed && r.chance(45) && digits.bytes().any(|b| b != b'0');
    format!("{}{}", if neg { "-" } else { "" }, body)
}

fn literal(r: &mut Rng) -> String {
    let pool = [
        "1",
        "2",
        "3",
        "7",
        "10",
        "100",
        "0.5",
        "0.25",
        "1.5",
        "2.50",
        "0.01",
        "0.001",
        "99.995",
        "12345.6789",
        "999999999",
        "0.333",
    ];
    let l = r.pick(&pool).to_string();
    if r.chance(25) {
        format!("-{}", l)
    } else {
        l
    }
}

fn operand(r: &mut Rng, fs: &[Field]) -> String {
    if r.chance(22) {
        literal(r)
    } else {
        r.pick(fs).name.clone()
    }
}

fn expr(r: &mut Rng, fs: &[Field], depth: u32) -> String {
    if depth == 0 || r.chance(30) {
        return operand(r, fs);
    }
    let a = expr(r, fs, depth - 1);
    let b = expr(r, fs, depth - 1);
    let op = *r.pick(&["+", "-", "*", "*", "/"]);
    let e = format!("{} {} {}", a, op, b);
    match r.below(6) {
        0 => format!("- ({})", e),
        1..=3 => format!("({})", e),
        _ => e,
    }
}

fn rounded(r: &mut Rng) -> String {
    // PROHIBITED is left out: see tests/gnucobol_differences.rs.
    const MODES: [&str; 7] = [
        "AWAY-FROM-ZERO",
        "NEAREST-AWAY-FROM-ZERO",
        "NEAREST-EVEN",
        "NEAREST-TOWARD-ZERO",
        "TOWARD-GREATER",
        "TOWARD-LESSER",
        "TRUNCATION",
    ];
    match r.below(10) {
        0..=4 => String::new(),
        5 | 6 => " ROUNDED".to_string(),
        _ => format!(" ROUNDED MODE IS {}", r.pick(&MODES)),
    }
}

/// One program: declarations, `count` statements each followed by a DISPLAY
/// of what it stored, and at the end the bytes of every field.
/// A statement in area B, wrapped where a line would pass column 72.
fn wrap(s: &mut String, t: &str) {
    // Area B, wrapped where a line would pass column 72.
    let mut cur = String::from("           ");
    // Split at spaces, but not inside a literal.
    let mut words: Vec<String> = vec![String::new()];
    let mut quoted = false;
    for c in t.chars() {
        if c == '"' {
            quoted = !quoted;
        }
        if c == ' ' && !quoted {
            words.push(String::new());
        } else {
            words.last_mut().unwrap().push(c);
        }
    }
    for w in &words {
        if cur.len() + w.len() + 1 > 72 {
            s.push_str(cur.trim_end());
            s.push('\n');
            cur = String::from("               ");
        }
        cur.push_str(w);
        cur.push(' ');
    }
    s.push_str(cur.trim_end());
    s.push('\n');
}

fn parts(seed: u64, count: usize) -> Parts {
    let mut r = Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1);
    for _ in 0..8 {
        r.next();
    }
    let mut fs = Vec::new();
    for k in 0..12 {
        let digits = match r.below(6) {
            0 => 1,
            1 => 18,
            2 => 1 + r.below(4) as u32,
            _ => 1 + r.below(18) as u32,
        };
        let scale = match r.below(5) {
            0 | 1 => 0,
            2 => digits,
            _ => r.below(digits as u64 + 1) as u32,
        };
        let signed = r.chance(60);
        // A third of the items zoned, a third packed, a third binary.
        let usage = r.below(3);
        fs.push(Field {
            name: format!("F{}", k + 1),
            digits,
            scale,
            signed,
            packed: usage == 1,
            binary: usage == 2,
        });
    }
    let mut body: Vec<String> = Vec::new();
    for k in 0..count {
        let t = r.pick(&fs).clone();
        let rd = rounded(&mut r);
        let size = match r.below(4) {
            0 => format!(
                " ON SIZE ERROR DISPLAY \"{} SIZE ERROR\" NOT ON SIZE ERROR DISPLAY \"{} FITS\"",
                k, k
            ),
            1 => format!(" ON SIZE ERROR DISPLAY \"{} SIZE ERROR\"", k),
            _ => String::new(),
        };
        let mut shown = vec![t.name.clone()];
        let a = operand(&mut r, &fs);
        let b = operand(&mut r, &fs);
        // GnuCOBOL 3.2 can leave one digit too many in the bytes of a COMP-3
        // item of an even number of digits after a MOVE, or an ADD or
        // SUBTRACT of one operand (or of literals only, which the compiler
        // adds up first). The generator stays away from that, since the
        // bytes are compared; tests/gnucobol_differences.rs shows it.
        // ROUNDED on such an ADD or SUBTRACT is left in: the translation
        // writes the rounding mode out, and GnuCOBOL then rounds.
        let mut kind = r.below(14);
        let even_packed = t.packed && t.digits.is_multiple_of(2);
        if (kind == 0 || kind == 5 || kind == 7) && even_packed {
            kind = 1;
        }
        let stmt = match kind {
            0 => format!("MOVE {} TO {}", a, t.name),
            1..=4 => {
                let e = expr(&mut r, &fs, 3);
                format!("COMPUTE {}{} = {}{} END-COMPUTE", t.name, rd, e, size)
            }
            5 => format!("ADD {} {} TO {}{}{} END-ADD", a, b, t.name, rd, size),
            6 => format!("ADD {} {} GIVING {}{}{} END-ADD", a, b, t.name, rd, size),
            7 => format!("SUBTRACT {} FROM {}{}{} END-SUBTRACT", a, t.name, rd, size),
            8 => format!(
                "SUBTRACT {} FROM {} GIVING {}{}{} END-SUBTRACT",
                a, b, t.name, rd, size
            ),
            9 => format!("MULTIPLY {} BY {}{}{} END-MULTIPLY", a, t.name, rd, size),
            10 => format!(
                "MULTIPLY {} BY {} GIVING {}{}{} END-MULTIPLY",
                a, b, t.name, rd, size
            ),
            11 => format!("DIVIDE {} INTO {}{}{} END-DIVIDE", a, t.name, rd, size),
            12 => {
                let rem = r.pick(&fs).clone();
                if rem.name == t.name {
                    format!(
                        "DIVIDE {} INTO {} GIVING {}{}{} END-DIVIDE",
                        a, b, t.name, rd, size
                    )
                } else {
                    shown.push(rem.name.clone());
                    format!(
                        "DIVIDE {} INTO {} GIVING {}{} REMAINDER {}{} END-DIVIDE",
                        a, b, t.name, rd, rem.name, size
                    )
                }
            }
            _ => {
                let rem = r.pick(&fs).clone();
                if rem.name == t.name {
                    format!(
                        "DIVIDE {} BY {} GIVING {}{}{} END-DIVIDE",
                        a, b, t.name, rd, size
                    )
                } else {
                    shown.push(rem.name.clone());
                    format!(
                        "DIVIDE {} BY {} GIVING {}{} REMAINDER {}{} END-DIVIDE",
                        a, b, t.name, rd, rem.name, size
                    )
                }
            }
        };
        body.push(stmt);
        body.push(format!("DISPLAY \"{}: \" {}", k, shown.join(" \" \" ")));
    }
    let values: Vec<String> = fs.iter().map(|f| value(&mut r, f)).collect();
    // The sign a zero is stored with is not part of the comparison (GnuCOBOL
    // can leave a negative zero), so every zero is stored afresh first.
    let mut tail: Vec<String> = Vec::new();
    for f in fs.iter().filter(|f| f.signed) {
        tail.push(format!("IF {} = 0 MOVE 0 TO {} END-IF", f.name, f.name));
    }
    tail.push("DISPLAY FIELDS".into());
    tail.push("STOP RUN.".into());
    Parts {
        fs,
        values,
        body,
        tail,
        r,
    }
}

/// What a generated program is made of.
struct Parts {
    fs: Vec<Field>,
    /// The VALUE of each field.
    values: Vec<String>,
    /// The statements, each followed by the DISPLAY of what it stored.
    body: Vec<String>,
    /// What every program ends with: the bytes of all fields.
    tail: Vec<String>,
    r: Rng,
}

impl Parts {
    /// The fields as entries of a group, with their VALUE or without.
    fn fields(&self, with_values: bool) -> String {
        let mut out = String::from("       01  FIELDS.\n");
        for (f, v) in self.fs.iter().zip(&self.values) {
            out.push_str(&format!("           05  {} PIC {}", f.name, f.pic()));
            if with_values {
                out.push_str(&format!(" VALUE {}", v));
            }
            out.push_str(".\n");
        }
        out
    }
}

fn program(seed: u64, count: usize) -> String {
    let parts = parts(seed, count);
    let mut out = String::new();
    out.push_str("       IDENTIFICATION DIVISION.\n       PROGRAM-ID. GENERATED.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n");
    out.push_str(&parts.fields(true));
    out.push_str("       PROCEDURE DIVISION.\n       MAIN-PARA.\n");
    for b in parts.body.iter().chain(&parts.tail) {
        wrap(&mut out, b);
    }
    out
}

/// The same program with its statements shared out between it and a
/// program it calls: runs of statements stay, or go into a paragraph of
/// the called program, which gets the fields BY REFERENCE and the number
/// of the paragraph to perform. Statement for statement the two programs
/// together do what the one does.
fn split(seed: u64, count: usize) -> (String, String) {
    let mut parts = parts(seed, count);
    let mut main = String::new();
    main.push_str("       IDENTIFICATION DIVISION.\n       PROGRAM-ID. GENERATED.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n");
    main.push_str(&parts.fields(true));
    main.push_str("       01  CHUNK-NO PIC 9(4) BINARY VALUE 0.\n");
    main.push_str("       PROCEDURE DIVISION.\n       MAIN-PARA.\n");
    let mut sub = String::new();
    sub.push_str("       IDENTIFICATION DIVISION.\n       PROGRAM-ID. GENSUB.\n       DATA DIVISION.\n       LINKAGE SECTION.\n       01  WHICH PIC 9(4) BINARY.\n");
    sub.push_str(&parts.fields(false));
    sub.push_str("       PROCEDURE DIVISION USING WHICH FIELDS.\n       SUB-MAIN.\n");
    let mut chunks = String::new();
    let mut dispatch: Vec<String> = vec!["EVALUATE WHICH".into()];
    // A statement and the DISPLAY after it stay together.
    let pairs: Vec<&[String]> = parts.body.chunks(2).collect();
    let mut k = 0;
    let mut n = 0;
    while k < pairs.len() {
        let len = (1 + parts.r.below(5) as usize).min(pairs.len() - k);
        let run = &pairs[k..k + len];
        k += len;
        if parts.r.chance(50) {
            for b in run.iter().flat_map(|p| p.iter()) {
                wrap(&mut main, b);
            }
        } else {
            n += 1;
            wrap(&mut main, &format!("MOVE {} TO CHUNK-NO", n));
            let by = *parts.r.pick(&["", "BY CONTENT "]);
            wrap(
                &mut main,
                &format!("CALL \"GENSUB\" USING {}CHUNK-NO BY REFERENCE FIELDS", by),
            );
            dispatch.push(format!("WHEN {} PERFORM CHUNK-{}", n, n));
            chunks.push_str(&format!("       CHUNK-{}.\n", n));
            for b in run.iter().flat_map(|p| p.iter()) {
                wrap(&mut chunks, b);
            }
            wrap(&mut chunks, "CONTINUE.");
        }
    }
    for b in &parts.tail {
        wrap(&mut main, b);
    }
    if n == 0 {
        dispatch.push("WHEN OTHER CONTINUE".into());
    }
    dispatch.push("END-EVALUATE".into());
    for d in &dispatch {
        wrap(&mut sub, d);
    }
    wrap(&mut sub, "GOBACK.");
    sub.push_str(&chunks);
    (main, sub)
}

/// COBNEO_GEN_SCALE multiplies the number of programs, for a longer hunt.
fn batch(name: &str, first_seed: u64, programs: u64, statements: usize) {
    let scale: u64 = std::env::var("COBNEO_GEN_SCALE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    for k in 0..programs * scale {
        let seed = first_seed + k;
        let src = program(seed, statements);
        let what = format!("{}-{}", name, seed);
        common::differential(&what, &src, &[]);
    }
}

#[test]
fn generated_arithmetic_seeds_1000() {
    batch("gen-a", 1000, 20, 30);
}

#[test]
fn generated_arithmetic_seeds_2000() {
    batch("gen-b", 2000, 20, 30);
}

#[test]
fn generated_arithmetic_seeds_20261204() {
    batch("gen-c", 20261204, 20, 30);
}

#[test]
fn generated_arithmetic_seeds_7() {
    batch("gen-d", 7, 20, 30);
}

#[test]
fn generated_arithmetic_seeds_424242() {
    batch("gen-e", 424242, 20, 30);
}

#[test]
fn generated_arithmetic_long_programs() {
    batch("gen-long", 99, 4, 150);
}

/// The generated programs again, each shared out between a program and
/// one it calls. The two together must display what the one displays,
/// bytes of the fields included, in the reference interpreter and,
/// translated, under GnuCOBOL.
#[test]
fn generated_arithmetic_shared_out_over_a_call() {
    let scale: u64 = std::env::var("COBNEO_GEN_SCALE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    let mut calls = 0;
    for k in 0..24 * scale {
        let seed = 31_000 + k;
        let whole = program(seed, 30);
        let (main, sub) = split(seed, 30);
        calls += main.matches("CALL \"GENSUB\"").count();
        let what = format!("gen-call-{}", seed);
        let one = common::differential(&format!("{}-whole", what), &whole, &[]);
        // Translated only: as they stand, these programs have the
        // statements GnuCOBOL rounds wrongly.
        let two = common::differential_calls_how(&what, &main, &[&sub], &[], false);
        assert!(
            one.stdout == two.stdout && one.code == two.code,
            "seed {}: the program and the two it was shared out between display differently\n---- whole ----\n{}\n---- calling ----\n{}\n---- called ----\n{}",
            seed,
            whole,
            main,
            sub
        );
    }
    assert!(
        calls > 24,
        "the statements should be shared out: {} calls",
        calls
    );
}
