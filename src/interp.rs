// SPDX-License-Identifier: AGPL-3.0-only
//! The reference interpreter: the meaning of a lowered program, with COBOL's
//! decimal arithmetic done exactly. It keeps the program's storage as bytes
//! (zoned and packed decimal as GnuCOBOL lays them out on an ASCII machine),
//! so what it displays and writes can be compared byte for byte with the
//! generated COBOL compiled by GnuCOBOL.
//!
//! Where COBOL leaves the result open (data that is not numeric in a numeric
//! item, a subscript out of range) it stops with an error rather than guess.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use crate::ast::*;
use crate::num::{BigInt, Dec, Round};

/// A date and a time, as ACCEPT ... FROM DATE, DAY, DAY-OF-WEEK and TIME
/// give them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub hundredths: u32,
}

/// Days from 1970-01-01 to a date of the Gregorian calendar.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

impl Now {
    /// The clock of the machine, in UTC: the standard library does not
    /// know the time zone.
    pub fn utc() -> Now {
        let since = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let secs = since.as_secs() as i64;
        let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
        // The date of a day number (the inverse of `days_from_civil`).
        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
        Now {
            year: year as u32,
            month: month as u32,
            day: day as u32,
            hour: (rem / 3600) as u32,
            minute: (rem % 3600 / 60) as u32,
            second: (rem % 60) as u32,
            hundredths: since.subsec_millis() / 10,
        }
    }

    /// The day of the year, 1 for the first of January.
    pub fn day_of_year(&self) -> u32 {
        let (y, m, d) = (self.year as i64, self.month as i64, self.day as i64);
        (days_from_civil(y, m, d) - days_from_civil(y, 1, 1) + 1) as u32
    }

    /// 1 for Monday to 7 for Sunday.
    pub fn day_of_week(&self) -> u32 {
        let days = days_from_civil(self.year as i64, self.month as i64, self.day as i64);
        // 1970-01-01 was a Thursday.
        ((days + 3).rem_euclid(7) + 1) as u32
    }

    /// What FUNCTION CURRENT-DATE gives: the date, the time to the
    /// hundredth of a second, and how far the time is from Greenwich. The
    /// time here is UTC, so that is "+0000".
    pub fn current_date(&self) -> String {
        format!(
            "{:04}{:02}{:02}{:02}{:02}{:02}{:02}+0000",
            self.year, self.month, self.day, self.hour, self.minute, self.second, self.hundredths
        )
    }

    /// The digits ACCEPT gives for each of its forms.
    pub fn digits(&self, from: AcceptFrom) -> String {
        match from {
            AcceptFrom::Sysin(_) => String::new(),
            AcceptFrom::Date => {
                format!("{:02}{:02}{:02}", self.year % 100, self.month, self.day)
            }
            AcceptFrom::Date8 => format!("{:04}{:02}{:02}", self.year, self.month, self.day),
            AcceptFrom::Day => format!("{:02}{:03}", self.year % 100, self.day_of_year()),
            AcceptFrom::Day7 => format!("{:04}{:03}", self.year, self.day_of_year()),
            AcceptFrom::DayOfWeek => self.day_of_week().to_string(),
            AcceptFrom::Time => format!(
                "{:02}{:02}{:02}{:02}",
                self.hour, self.minute, self.second, self.hundredths
            ),
        }
    }
}

/// What a run finds outside itself.
#[derive(Clone, Debug, Default)]
pub struct World {
    /// The date and the time. None: the clock of the machine, in UTC.
    pub now: Option<Now>,
    /// What ACCEPT reads, a line at a time. None: there is nothing to
    /// read, and every ACCEPT finds the end of the input.
    pub input: Option<Vec<u8>>,
    /// Read the standard input of the process instead, a line when an
    /// ACCEPT asks for one.
    pub stdin: bool,
}

pub struct RunResult {
    pub stdout: Vec<u8>,
    pub code: i32,
    /// Set when the interpreter refused to go on.
    pub error: Option<String>,
    /// What the run was seen to do that the checks are there to find.
    pub trace: Trace,
}

/// What happened in a run, by the line of the statement. The checks say
/// what can happen; this is what did. A line here that the matching check
/// did not report is something the check missed. Where COPY brought
/// copybooks in, the lines are those of the text put together, which
/// `Program::sources` turns into a file and a line there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trace {
    /// A store dropped integer digits, fraction digits or a sign, with
    /// nothing in the statement to allow it (NEO1).
    pub truncations: Vec<Line>,
    /// A statement read storage that nothing had stored into and that has
    /// no VALUE (NEO5).
    pub uninitialised: Vec<Line>,
    /// An I/O statement whose FILE STATUS was set again, or left at the
    /// end of the run, without having been read (NEO6).
    pub unchecked_status: Vec<Line>,
    /// A statement used (as the source of a MOVE, in arithmetic, as a
    /// subscript) an item of an UNTRUSTED record that no VALIDATE had
    /// passed since it was last stored into (NEO3).
    pub unvalidated: Vec<Line>,
    /// A statement read a view of storage with a discriminator, outside
    /// any IF or EVALUATE on that discriminator (NEO4).
    pub undiscriminated: Vec<Line>,
}

enum Flow {
    Next,
    /// NEXT SENTENCE: on to after the period that ends the sentence, out
    /// of every statement on the way.
    Sentence,
    Goto(usize),
    /// STOP RUN: the run is over, whichever program said so.
    Stop,
    /// GOBACK, or the end of the program: back to the caller, and for
    /// the program that was run first the end of the run.
    Back,
}

type R<T> = Result<T, String>;

enum Mode {
    Closed,
    Input {
        data: Vec<u8>,
        pos: usize,
        at_end: bool,
    },
    Output {
        path: PathBuf,
        data: Vec<u8>,
    },
    IO {
        path: PathBuf,
        data: Vec<u8>,
        pos: usize,
        last: Option<usize>,
        at_end: bool,
    },
    /// An indexed file, whatever it was opened for: its records by their
    /// keys. On disk it is those records in the order of their keys, one
    /// after the other, which is no format a COBOL runtime reads.
    Indexed {
        path: PathBuf,
        recs: BTreeMap<Vec<u8>, Vec<u8>>,
        open: OpenMode,
        /// Read one after the other: the key of the record last read.
        after: Option<Vec<u8>>,
        at_end: bool,
        /// The record a REWRITE or a DELETE acts on when the file is not
        /// read by key: the one the statement before, a READ, found.
        last: Option<Vec<u8>>,
        /// Written one after the other: the key last written, which the
        /// next must be greater than.
        high: Option<Vec<u8>>,
    },
}

struct I<'a> {
    p: &'a Program,
    /// The programs a CALL can reach, by their PROGRAM-ID.
    lib: &'a [&'a Program],
    /// The called programs that have been entered and not cancelled, with
    /// their storage as they left it. While a program runs it is not
    /// here, and neither is any program that waits for it to come back.
    loaded: HashMap<String, I<'a>>,
    /// The programs that wait for this one to come back, and this one.
    active: Vec<String>,
    mem: Vec<u8>,
    out: Vec<u8>,
    files: Vec<Mode>,
    altered: HashMap<usize, usize>,
    steps: u64,
    depth: usize,
    /// Statements being run, one inside the other.
    nest: usize,
    /// The program the last CALL ran ended the run with STOP RUN.
    flow_after_call: bool,
    cur_para: usize,
    dir: PathBuf,
    max_steps: u64,
    /// The date and the time, if they were given.
    now: Option<Now>,
    /// What is left of the input ACCEPT reads, and whether the standard
    /// input of the process is read when that is used up.
    input: Vec<u8>,
    stdin: bool,
    trace: Trace,
    /// Storage that has been stored into, or has a VALUE.
    written: Vec<bool>,
    /// The line of the statement being run.
    cur_line: Line,
    /// The store under way is allowed to drop digits (TRUNCATED), or is
    /// one the checks do not look at.
    quiet: bool,
    /// FILE STATUS items set and not read since: the line that set each.
    pending: HashMap<ItemId, Line>,
    /// The statement under way uses what it reads (a MOVE, arithmetic, a
    /// subscript) rather than looking at it (a condition, DISPLAY).
    using: bool,
    /// A comparison of numbers is under way: what it reads as a number,
    /// it uses. Not so in a statement the translation wrote (the tests
    /// VALIDATE itself makes).
    comparing: bool,
    generated: bool,
    /// Storage of UNTRUSTED records, and what of it VALIDATE has passed
    /// and nothing has stored into since.
    untrusted: Vec<bool>,
    passed: Vec<bool>,
    /// For each item, the discriminator it is a view under.
    view_disc: Vec<Option<ItemId>>,
    is_disc: Vec<bool>,
    /// Discriminators an IF or EVALUATE now being run tests, by item.
    open: Vec<bool>,
}

pub const MAX_STEPS: u64 = 50_000_000;

pub fn run(p: &Program, dir: &Path) -> RunResult {
    run_limited(p, dir, MAX_STEPS)
}

/// Statements running one inside the other (a statement in an IF in a
/// performed paragraph in a loop ...), and no more: beyond it the run is
/// stopped with an error, not followed until the stack gives out.
pub const RUN_NEST_LIMIT: usize = 2_000;

/// The stack the interpreter runs on: room for `RUN_NEST_LIMIT` statements
/// one inside the other, whatever stack the caller has left.
const STACK: usize = 512 * 1024 * 1024;

/// The same, stopping with an error after `max_steps` statements.
pub fn run_limited(p: &Program, dir: &Path, max_steps: u64) -> RunResult {
    run_with(p, &[], dir, max_steps)
}

/// Run a program that may CALL others: `called` are the programs it and
/// they can reach, found by PROGRAM-ID. A CALL of any other program is an
/// exception (ON EXCEPTION is taken, or the run stops). The trace is of
/// the first program only: what the called programs do is run, not
/// watched.
pub fn run_with(p: &Program, called: &[&Program], dir: &Path, max_steps: u64) -> RunResult {
    run_in(p, called, dir, max_steps, &World::default())
}

/// The same, in a world that is given: the date and the time ACCEPT
/// finds, and the input it reads.
pub fn run_in(
    p: &Program,
    called: &[&Program],
    dir: &Path,
    max_steps: u64,
    world: &World,
) -> RunResult {
    std::thread::scope(|s| {
        match std::thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(s, || run_here(p, called, dir, max_steps, world))
        {
            Ok(h) => match h.join() {
                Ok(r) => r,
                Err(panic) => std::panic::resume_unwind(panic),
            },
            // No room for such a stack: on the caller's, then.
            Err(_) => run_here(p, called, dir, max_steps, world),
        }
    })
}

/// A program ready to run: its storage as its VALUE clauses leave it.
fn load<'a>(p: &'a Program, lib: &'a [&'a Program], dir: &Path, max_steps: u64) -> R<I<'a>> {
    let mut i = I {
        p,
        lib,
        loaded: HashMap::new(),
        active: vec![p.name.clone()],
        mem: vec![b' '; p.storage],
        out: Vec::new(),
        files: p.files.iter().map(|_| Mode::Closed).collect(),
        altered: HashMap::new(),
        steps: 0,
        depth: 0,
        nest: 0,
        flow_after_call: false,
        cur_para: 0,
        dir: dir.to_path_buf(),
        max_steps,
        now: None,
        input: Vec::new(),
        stdin: false,
        trace: Trace::default(),
        written: vec![false; p.storage],
        cur_line: 0,
        quiet: false,
        pending: HashMap::new(),
        using: false,
        comparing: false,
        generated: false,
        untrusted: vec![false; p.storage],
        passed: vec![false; p.storage],
        view_disc: Vec::new(),
        is_disc: Vec::new(),
        open: vec![false; p.items.len()],
    };
    (i.view_disc, i.is_disc) = crate::check::view_discs(p);
    for id in 0..p.items.len() {
        if p.items[p.root(id)].untrusted {
            let (off, len) = p.span(id);
            i.untrusted[off..off + len].fill(true);
        }
    }
    if let Some(rc) = p.return_code {
        let (off, len) = p.span(rc);
        i.written[off..off + len].fill(true);
    }
    if let Some(cd) = p.current_date {
        let (off, len) = p.span(cd);
        i.written[off..off + len].fill(true);
    }
    // The LINKAGE SECTION is the caller's storage, and the caller's to
    // have set.
    for &l in &p.linkage {
        let (off, len) = p.span(l);
        i.written[off..off + len].fill(true);
    }
    i.init()?;
    Ok(i)
}

fn run_here(p: &Program, lib: &[&Program], dir: &Path, max_steps: u64, world: &World) -> RunResult {
    let mut i = match load(p, lib, dir, max_steps) {
        Ok(i) => i,
        Err(e) => {
            return RunResult {
                trace: Trace::default(),
                stdout: Vec::new(),
                code: 1,
                error: Some(in_file(p, e)),
            }
        }
    };
    i.now = world.now;
    i.input = world.input.clone().unwrap_or_default();
    i.stdin = world.stdin;
    let error = i.enter().err();
    let mut flush = i.close_all();
    // The files of the called programs are closed with the run.
    let mut names: Vec<String> = i.loaded.keys().cloned().collect();
    names.sort();
    for n in names {
        let closed = i.loaded.get_mut(&n).expect("loaded").close_all();
        flush = flush.and(closed);
    }
    if error.is_none() {
        let mut left: Vec<Line> = i.pending.values().copied().collect();
        left.sort();
        i.trace.unchecked_status.extend(left);
    }
    let code = if error.is_some() { 1 } else { i.rc() };
    RunResult {
        trace: i.trace,
        stdout: i.out,
        code,
        error: error.or(flush.err()).map(|e| in_file(p, e)),
    }
}

/// A message that starts with "line N:", N a line of the text COPY put
/// together, with the line as the file it was written in numbers it.
fn in_file(p: &Program, e: String) -> String {
    let Some(rest) = e.strip_prefix("line ") else {
        return e;
    };
    let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    match rest[..digits].parse::<u32>() {
        Ok(n) => format!("line {}{}", p.sources.show(n), &rest[digits..]),
        Err(_) => e,
    }
}

fn pow10(n: u32) -> BigInt {
    BigInt::pow10(n)
}

/// A value as it sits in a numeric item: the digits and the sign.
fn encode(kind: &Kind, usage: Usage, size: usize, mag: &BigInt, neg: bool) -> Vec<u8> {
    let (digits, signed) = match kind {
        Kind::Num { digits, signed, .. } => (*digits as usize, *signed),
        _ => unreachable!("only numeric items are encoded"),
    };
    let d = mag.digits();
    let d = format!("{}{}", "0".repeat(digits.saturating_sub(d.len())), d);
    let d = &d.as_bytes()[d.len() - digits..];
    match usage {
        Usage::Display => {
            let mut out = d.to_vec();
            if signed && neg {
                let last = out.len() - 1;
                out[last] += 0x40;
            }
            out
        }
        Usage::Comp3 => {
            let mut nibbles: Vec<u8> = vec![0; size * 2 - 1 - digits];
            nibbles.extend(d.iter().map(|b| b - b'0'));
            nibbles.push(if !signed {
                0xF
            } else if neg {
                0xD
            } else {
                0xC
            });
            nibbles.chunks(2).map(|c| (c[0] << 4) | c[1]).collect()
        }
        Usage::Binary => {
            // Two's complement, the high-order byte first.
            let text: String = d.iter().map(|&b| b as char).collect();
            let mut v: i128 = text.parse().expect("digits");
            if neg && signed {
                v = -v;
            }
            v.to_be_bytes()[16 - size..].to_vec()
        }
    }
}

/// The digits and sign in a numeric item, or None when it does not hold a number.
fn decode(kind: &Kind, usage: Usage, bytes: &[u8]) -> Option<(String, bool)> {
    let signed = matches!(kind, Kind::Num { signed: true, .. });
    match usage {
        Usage::Display => {
            let mut s = String::new();
            let mut neg = false;
            for (i, &b) in bytes.iter().enumerate() {
                if b.is_ascii_digit() {
                    s.push(b as char);
                } else if signed && i + 1 == bytes.len() && (0x70..=0x79).contains(&b) {
                    s.push((b - 0x40) as char);
                    neg = true;
                } else {
                    return None;
                }
            }
            Some((s, neg))
        }
        Usage::Comp3 => {
            let mut s = String::new();
            for (i, &b) in bytes.iter().enumerate() {
                let (hi, lo) = (b >> 4, b & 0xF);
                if hi > 9 {
                    return None;
                }
                s.push((b'0' + hi) as char);
                if i + 1 == bytes.len() {
                    // F in a signed item is what a MOVE from an unsigned
                    // packed item leaves there; it reads as positive.
                    return match (lo, signed) {
                        (0xC, true) | (0xF, true) => Some((s, false)),
                        (0xD, true) => Some((s, true)),
                        (0xF, false) => Some((s, false)),
                        _ => None,
                    };
                }
                if lo > 9 {
                    return None;
                }
                s.push((b'0' + lo) as char);
            }
            None
        }
        Usage::Binary => {
            let digits = match kind {
                Kind::Num { digits, .. } => *digits as usize,
                _ => return None,
            };
            let v = binary_value(signed, bytes);
            // A value its PICTURE has no digits for: what COBOL does with
            // it is not defined (the compiler may take the PICTURE at its
            // word), so it is no number here.
            if v.unsigned_abs() >= 10u128.pow(digits as u32) {
                return None;
            }
            Some((
                format!("{:0width$}", v.unsigned_abs(), width = digits),
                v < 0,
            ))
        }
    }
}

/// The number in the bytes of a binary item, whatever its PICTURE says.
fn binary_value(signed: bool, bytes: &[u8]) -> i128 {
    let mut v: i128 = if signed && bytes[0] & 0x80 != 0 {
        -1
    } else {
        0
    };
    for &b in bytes {
        v = (v << 8) | b as i128;
    }
    v
}

enum Val {
    Bytes(Vec<u8>),
    /// A figurative constant: repeated to whatever length is needed.
    Fill(Vec<u8>),
}

impl<'a> I<'a> {
    fn init(&mut self) -> R<()> {
        for id in 0..self.p.items.len() {
            let it = &self.p.items[id];
            if !it.children.is_empty() {
                continue;
            }
            let mut chain = self.p.ancestors(id);
            chain.push(id);
            if chain.iter().any(|&a| self.p.items[a].redefines.is_some()) {
                continue;
            }
            let bytes: Vec<u8> = match (&it.kind, &it.value) {
                (Kind::Num { scale, .. }, v) => {
                    let val = match v {
                        Some(Lit::Num(n)) => n.val.clone(),
                        _ => Dec::zero(),
                    };
                    let (scaled, _) = val.to_scale(*scale, Round::Truncation);
                    encode(&it.kind, it.usage, it.size, &scaled.abs(), scaled.is_neg())
                }
                (_, Some(Lit::Str(s))) => pad(&s.bytes(), it.size),
                (_, Some(Lit::Fig(f))) => fill(&fig_bytes(f), it.size),
                // With no VALUE a numeric-edited item starts as zero
                // written by its PICTURE, as GnuCOBOL has it; it is storage
                // that nothing has set, all the same.
                (Kind::Edited { digits, .. }, None) => match &it.edit {
                    Some(edit) => edit.write("0".repeat(*digits as usize).as_bytes(), false),
                    None => vec![b' '; it.size],
                },
                _ => vec![b' '; it.size],
            };
            let mut offs = vec![it.offset];
            for (n, size) in self.p.dims(id) {
                offs = offs
                    .iter()
                    .flat_map(|o| (0..n as usize).map(move |k| o + k * size))
                    .collect();
            }
            for o in offs {
                if it.value.is_some() {
                    self.wr(o, it.size);
                }
                self.mem[o..o + it.size].copy_from_slice(&bytes);
            }
        }
        Ok(())
    }

    // ---- storage ----

    fn addr(&mut self, r: &Ref) -> R<usize> {
        let mut off = self.p.items[r.item].offset;
        if r.subs.is_empty() {
            return Ok(off);
        }
        let dims = self.p.dims(r.item);
        for (k, sub) in r.subs.iter().enumerate() {
            let v = match sub {
                Sub::Lit(v) => *v,
                Sub::Var(v, o) => {
                    // A subscript is used wherever it stands.
                    let was = std::mem::replace(&mut self.using, true);
                    let d = self.num_of(v);
                    self.using = was;
                    let d = d?;
                    let (n, _) = d.to_scale(0, Round::Truncation);
                    n.to_i64().ok_or_else(|| {
                        format!("line {}: subscript {} is out of range", r.line, v.text)
                    })? + o
                }
            };
            if v < 1 || v > dims[k].0 as i64 {
                return Err(format!(
                    "line {}: subscript {} of {} is outside 1 to {}",
                    r.line, v, r.text, dims[k].0
                ));
            }
            off += (v as usize - 1) * dims[k].1;
        }
        Ok(off)
    }

    /// A statement reads this item: is it a view, with its discriminator
    /// untested?
    fn view(&mut self, id: ItemId) {
        if let Some(d) = self.view_disc[id] {
            if !self.open[d] && !self.trace.undiscriminated.contains(&self.cur_line) {
                self.trace.undiscriminated.push(self.cur_line);
            }
        }
    }

    /// The discriminators among these items are tested from here on.
    /// Gives back what to hand to `close` at the end of the branch.
    fn open_discs(&mut self, refs: &[&Ref]) -> Vec<(ItemId, bool)> {
        let mut saved = Vec::new();
        for r in refs {
            if self.is_disc[r.item] {
                saved.push((r.item, self.open[r.item]));
                self.open[r.item] = true;
            }
        }
        saved
    }

    /// The end of a branch: a discriminator is tested as it was before,
    /// unless the branch stored into it.
    fn close_discs(&mut self, saved: Vec<(ItemId, bool)>) {
        for (d, was) in saved.into_iter().rev() {
            self.open[d] = was && self.open[d];
        }
    }

    /// Where the characters a reference names are, and how many: for
    /// name(start:length) with an item in it, as the items now say.
    fn extent(&mut self, r: &Ref) -> R<(usize, usize)> {
        let off = self.addr(r)?;
        let it = &self.p.items[r.item];
        let Some(part) = r.part.as_deref() else {
            return Ok((
                off,
                if r.subs.is_empty() {
                    it.total()
                } else {
                    it.size
                },
            ));
        };
        if let (Some(odo), Some(Sub::Var(object, before))) = (&part.odo, &part.len) {
            // A group that holds a table of OCCURS DEPENDING ON: what
            // stands before the table, and as many occurrences as the
            // object says now.
            let n = self.position(&Sub::Var(object.clone(), 0), r.line)?;
            if n < odo.min as i64 || n > odo.max as i64 {
                return Err(format!(
                    "line {}: {} is {}, outside {} to {}, the occurrences of {}: COBOL does not define the length of {}",
                    r.line,
                    object.text,
                    n,
                    odo.min,
                    odo.max,
                    self.p.items[odo.table].name,
                    r.text
                ));
            }
            return Ok((off, *before as usize + odo.each * n as usize));
        }
        let size = self.p.items[part.base].size as i64;
        // The view starts where the start does, if that is written out.
        let from = match &part.start {
            Sub::Lit(s) => *s,
            Sub::Var(..) => 1,
        };
        let start = self.position(&part.start, r.line)?;
        let len = match &part.len {
            Some(l) => self.position(l, r.line)?,
            None => size - start + 1,
        };
        if start < 1 || len < 1 || start + len - 1 > size {
            return Err(format!(
                "line {}: {}: start {} and length {} are outside the {} character{} of {}",
                r.line,
                r.text,
                start,
                len,
                size,
                if size == 1 { "" } else { "s" },
                self.p.items[part.base].name
            ));
        }
        Ok((off + (start - from) as usize, len as usize))
    }

    /// The start or the length of a reference modification, now.
    fn position(&mut self, s: &Sub, line: Line) -> R<i64> {
        match s {
            Sub::Lit(v) => Ok(*v),
            Sub::Var(v, o) => {
                // Used as a subscript is, wherever it stands.
                let was = std::mem::replace(&mut self.using, true);
                let d = self.num_of(v);
                self.using = was;
                let (n, _) = d?.to_scale(0, Round::Truncation);
                Ok(n.to_i64().ok_or_else(|| {
                    format!(
                        "line {}: {} in a reference modification is out of range",
                        line, v.text
                    )
                })? + o)
            }
        }
    }

    fn bytes_of(&mut self, r: &Ref) -> R<Vec<u8>> {
        self.view(r.item);
        let (off, len) = self.extent(r)?;
        self.rd(off, len);
        Ok(self.mem[off..off + len].to_vec())
    }

    /// A statement reads these bytes.
    fn rd(&mut self, off: usize, len: usize) {
        if !self.written[off..off + len].iter().all(|w| *w)
            && !self.trace.uninitialised.contains(&self.cur_line)
        {
            self.trace.uninitialised.push(self.cur_line);
        }
        if self.using
            && (off..off + len).any(|b| self.untrusted[b] && !self.passed[b])
            && !self.trace.unvalidated.contains(&self.cur_line)
        {
            self.trace.unvalidated.push(self.cur_line);
        }
        let p = self.p;
        self.pending.retain(|item, _| {
            let it = &p.items[*item];
            !(it.offset < off + len && off < it.offset + it.size)
        });
    }

    /// A statement stores into these bytes.
    fn wr(&mut self, off: usize, len: usize) {
        for w in &mut self.written[off..off + len] {
            *w = true;
        }
        self.passed[off..off + len].fill(false);
        for d in 0..self.is_disc.len() {
            if self.is_disc[d] && self.open[d] {
                let (o, l) = self.p.span(d);
                if o < off + len && off < o + l {
                    self.open[d] = false;
                }
            }
        }
    }

    fn num_at(&self, id: ItemId, off: usize, line: Line) -> R<Dec> {
        let it = &self.p.items[id];
        let scale = match it.kind {
            Kind::Num { scale, .. } => scale,
            _ => return Err(format!("line {}: {} is not numeric", line, it.name)),
        };
        match decode(&it.kind, it.usage, &self.mem[off..off + it.size]) {
            Some((digits, neg)) => {
                let v = BigInt::parse(&digits).expect("digits");
                Ok(Dec {
                    v: if neg { v.neg() } else { v },
                    scale,
                })
            }
            // The test VALIDATE makes of a binary item is whether its
            // value is one its PICTURE has digits for: that test reads
            // the value as it is.
            None if it.usage == Usage::Binary && self.generated => {
                let signed = matches!(it.kind, Kind::Num { signed: true, .. });
                let v = binary_value(signed, &self.mem[off..off + it.size]);
                let mag = BigInt::parse(&v.unsigned_abs().to_string()).expect("digits");
                Ok(Dec {
                    v: if v < 0 { mag.neg() } else { mag },
                    scale,
                })
            }
            None => Err(format!(
                "line {}: {} does not hold a number; what COBOL does with it is not defined",
                line, it.name
            )),
        }
    }

    fn num_of(&mut self, r: &Ref) -> R<Dec> {
        self.view(r.item);
        let off = self.addr(r)?;
        let was = self.using;
        self.using |= self.comparing && !self.generated;
        self.rd(off, self.p.items[r.item].size);
        self.using = was;
        self.num_at(r.item, off, r.line)
    }

    /// Store into a numeric item as COBOL does. True means a size error:
    /// the item is left as it was.
    fn store(&mut self, v: &Dec, r: &Ref, mode: Option<Round>, on_size_error: bool) -> R<bool> {
        let off = self.addr(r)?;
        let it = &self.p.items[r.item];
        // A numeric item, or a numeric-edited one: the number is cut to
        // its digit positions the same way, and then written out.
        let (digits, scale, signed) = match it.shape() {
            Some(shape) => shape,
            None => return Err(format!("line {}: {} is not numeric", r.line, it.name)),
        };
        let (scaled, inexact) = v.to_scale(scale, mode.unwrap_or(Round::Truncation));
        // ROUNDED MODE IS PROHIBITED: a value that does not fit exactly is a
        // size error, with or without ON SIZE ERROR.
        let prohibited = mode == Some(Round::Prohibited);
        if prohibited && inexact {
            return Ok(true);
        }
        let neg = scaled.is_neg();
        let mut mag = scaled.abs();
        let limit = pow10(digits);
        let mut lost = inexact && mode.is_none();
        if mag.cmp(&limit) != Ordering::Less {
            if on_size_error || prohibited {
                return Ok(true);
            }
            mag = mag.divrem(&limit).expect("not zero").1;
            lost = true;
        }
        lost |= neg && !signed;
        if lost && !self.quiet && !self.trace.truncations.contains(&self.cur_line) {
            self.trace.truncations.push(self.cur_line);
        }
        // Zero is stored with a positive sign, whatever sign the value had
        // before its digits were dropped. (GnuCOBOL can store a negative
        // zero there; the two compare and display alike.)
        let bytes = match &it.edit {
            Some(edit) => {
                let text = mag.digits();
                let all = format!(
                    "{}{}",
                    "0".repeat((digits as usize).saturating_sub(text.len())),
                    text
                );
                edit.write(all.as_bytes(), neg && signed)
            }
            None => encode(
                &it.kind,
                it.usage,
                it.size,
                &mag,
                neg && signed && !mag.is_zero(),
            ),
        };
        self.mem[off..off + it.size].copy_from_slice(&bytes);
        self.wr(off, it.size);
        Ok(false)
    }

    fn put_bytes(&mut self, r: &Ref, src: &Val) -> R<()> {
        let (off, len) = self.extent(r)?;
        let bytes = match src {
            Val::Bytes(b) => pad(b, len),
            Val::Fill(f) => fill(f, len),
        };
        self.mem[off..off + len].copy_from_slice(&bytes);
        self.wr(off, len);
        Ok(())
    }

    /// The characters of a sending field or of a delimiter of STRING. A
    /// figurative constant is one character.
    fn string_chars(&mut self, o: &Operand, line: Line) -> R<Vec<u8>> {
        match o {
            Operand::Str(s) => Ok(s.bytes()),
            Operand::Fig(f) => Ok(fig_bytes(f)[..1].to_vec()),
            Operand::Ref(r) => self.bytes_of(r),
            Operand::Num(n) => Err(format!(
                "line {}: {} in STRING, which takes characters",
                line, n.text
            )),
        }
    }

    // ---- values ----

    fn operand_num(&mut self, o: &Operand, line: Line) -> R<Dec> {
        match o {
            Operand::Num(n) => Ok(n.val.clone()),
            Operand::Fig(Fig::Zero) => Ok(Dec::zero()),
            Operand::Ref(r) => self.num_of(r),
            _ => Err(format!(
                "line {}: an operand of arithmetic is not numeric",
                line
            )),
        }
    }

    /// None is a size error: a division by zero.
    fn eval(&mut self, e: &Expr, line: Line) -> R<Option<Dec>> {
        Ok(match e {
            Expr::Op(o) => Some(self.operand_num(o, line)?),
            Expr::Paren(e) => self.eval(e, line)?,
            Expr::Neg(e) => self.eval(e, line)?.map(|v| v.neg()),
            Expr::Bin(a, op, b) => {
                let (a, b) = match (self.eval(a, line)?, self.eval(b, line)?) {
                    (Some(a), Some(b)) => (a, b),
                    _ => return Ok(None),
                };
                match op {
                    '+' => Some(a.add(&b)),
                    '-' => Some(a.sub(&b)),
                    '*' => Some(a.mul(&b)),
                    _ => a.div(&b),
                }
            }
            Expr::Mod(a, b) => {
                let (a, b) = match (self.eval(a, line)?, self.eval(b, line)?) {
                    (Some(a), Some(b)) => (a, b),
                    _ => return Ok(None),
                };
                // "argument-1 - (argument-2 * FUNCTION INTEGER (argument-1
                // / argument-2))", INTEGER being the greatest whole number
                // not above: what is left has the sign of the second.
                let (x, _) = a.to_scale(0, Round::Truncation);
                let (y, _) = b.to_scale(0, Round::Truncation);
                let (_, r) = x.divrem(&y).ok_or_else(|| {
                    format!(
                        "line {}: FUNCTION MOD with a second argument of zero, which it must not be: what it gives is not defined",
                        line
                    )
                })?;
                let r = if !r.is_zero() && r.is_neg() != y.is_neg() {
                    r.add(&y)
                } else {
                    r
                };
                Some(Dec { v: r, scale: 0 })
            }
        })
    }

    fn is_numeric_expr(&self, e: &Expr) -> bool {
        match e {
            Expr::Op(Operand::Num(_)) | Expr::Op(Operand::Fig(Fig::Zero)) => true,
            Expr::Op(Operand::Ref(r)) => self.p.items[r.item].is_num(),
            Expr::Op(_) => false,
            _ => true,
        }
    }

    fn alnum_val(&mut self, e: &Expr, line: Line) -> R<Val> {
        match e {
            Expr::Paren(e) => self.alnum_val(e, line),
            Expr::Op(Operand::Str(s)) => Ok(Val::Bytes(s.bytes())),
            Expr::Op(Operand::Fig(f)) => Ok(Val::Fill(fig_bytes(f))),
            Expr::Op(Operand::Num(n)) => {
                if n.val.scale != 0 || n.val.is_neg() {
                    return Err(format!(
                        "line {}: {} compared with an alphanumeric operand",
                        line, n.text
                    ));
                }
                Ok(Val::Bytes(
                    n.text.trim_start_matches('+').as_bytes().to_vec(),
                ))
            }
            Expr::Op(Operand::Ref(r)) => {
                let it = &self.p.items[r.item];
                if let Kind::Num { scale, signed, .. } = it.kind {
                    if scale != 0 || signed || it.usage != Usage::Display {
                        return Err(format!(
                            "line {}: {} compared with an alphanumeric operand",
                            line, r.text
                        ));
                    }
                }
                Ok(Val::Bytes(self.bytes_of(r)?))
            }
            _ => Err(format!(
                "line {}: arithmetic compared with an alphanumeric operand",
                line
            )),
        }
    }

    fn compare(&mut self, l: &Expr, r: &Expr, line: Line) -> R<Ordering> {
        if self.is_numeric_expr(l) && self.is_numeric_expr(r) {
            self.comparing = true;
            let both = self
                .eval(l, line)
                .and_then(|a| Ok((a, self.eval(r, line)?)));
            self.comparing = false;
            return match both? {
                (Some(a), Some(b)) => Ok(a.cmp(&b)),
                _ => Err(format!("line {}: division by zero in a condition", line)),
            };
        }
        let (a, b) = (self.alnum_val(l, line)?, self.alnum_val(r, line)?);
        let (a, b) = match (a, b) {
            (Val::Bytes(a), Val::Bytes(b)) => {
                let n = a.len().max(b.len());
                (pad(&a, n), pad(&b, n))
            }
            // "The length of the figurative constant character-string
            // is equal to 1 or the number of character positions in the
            // associated data item, whichever is greater": against a
            // group of no length it is one character, and the group is
            // "extended to the right with enough spaces".
            (Val::Bytes(a), Val::Fill(f)) => {
                let n = a.len().max(1);
                (pad(&a, n), fill(&f, n))
            }
            (Val::Fill(f), Val::Bytes(b)) => {
                let n = b.len().max(1);
                (fill(&f, n), pad(&b, n))
            }
            _ => return Err(format!("line {}: two figurative constants compared", line)),
        };
        Ok(a.cmp(&b))
    }

    fn rel(ord: Ordering, op: RelOp) -> bool {
        match op {
            RelOp::Eq => ord == Ordering::Equal,
            RelOp::Ne => ord != Ordering::Equal,
            RelOp::Lt => ord == Ordering::Less,
            RelOp::Le => ord != Ordering::Greater,
            RelOp::Gt => ord == Ordering::Greater,
            RelOp::Ge => ord != Ordering::Less,
        }
    }

    fn lit_expr(l: &Lit) -> Expr {
        Expr::Op(match l {
            Lit::Num(n) => Operand::Num(n.clone()),
            Lit::Str(s) => Operand::Str(s.clone()),
            Lit::Fig(f) => Operand::Fig(f.clone()),
        })
    }

    fn cond(&mut self, c: &Cond, line: Line) -> R<bool> {
        Ok(match c {
            Cond::Rel(l, op, r) => Self::rel(self.compare(l, r, line)?, *op),
            Cond::Numeric(r, not) => {
                let it = &self.p.items[r.item];
                let bytes = self.bytes_of(r)?;
                let yes = match it.kind {
                    Kind::Num { .. } => decode(&it.kind, it.usage, &bytes).is_some(),
                    _ => bytes.iter().all(|b| b.is_ascii_digit()),
                };
                yes != *not
            }
            Cond::Sign(e, k, not) => {
                self.comparing = true;
                let v = self.eval(e, line);
                self.comparing = false;
                let v =
                    v?.ok_or_else(|| format!("line {}: division by zero in a condition", line))?;
                let yes = match k {
                    SignKind::Positive => !v.is_neg() && !v.is_zero(),
                    SignKind::Negative => v.is_neg(),
                    SignKind::Zero => v.is_zero(),
                };
                yes != *not
            }
            Cond::Name(cid, r) => {
                let me = Expr::Op(Operand::Ref(Ref {
                    text: self.p.items[r.item].name.clone(),
                    ..r.clone()
                }));
                let mut hit = false;
                for (lo, hi) in &self.p.conds[*cid].values {
                    let lo_e = Self::lit_expr(lo);
                    hit = match hi {
                        None => self.compare(&me, &lo_e, line)? == Ordering::Equal,
                        Some(hi) => {
                            self.compare(&me, &lo_e, line)? != Ordering::Less
                                && self.compare(&me, &Self::lit_expr(hi), line)?
                                    != Ordering::Greater
                        }
                    };
                    if hit {
                        break;
                    }
                }
                hit
            }
            Cond::Not(c) => !self.cond(c, line)?,
            Cond::Paren(c) => self.cond(c, line)?,
            // The right side is evaluated with the discriminators the left
            // side names tested.
            Cond::And(a, b) | Cond::Or(a, b) => {
                let left = self.cond(a, line)?;
                if left != matches!(c, Cond::And(..)) {
                    return Ok(left);
                }
                let mut refs = Vec::new();
                crate::check::cond_refs(a, &mut refs);
                let saved = self.open_discs(&refs);
                let right = self.cond(b, line);
                self.close_discs(saved);
                right?
            }
        })
    }

    // ---- MOVE ----

    fn do_move(&mut self, src: &Operand, dst: &Ref, line: Line) -> R<()> {
        let d = &self.p.items[dst.item];
        let undefined = |what: &str| -> R<()> {
            Err(format!(
                "line {}: MOVE of {} to {}: COBOL does not define the result",
                line, what, dst.text
            ))
        };
        match (&d.kind, src) {
            (Kind::Num { .. }, Operand::Num(_)) | (Kind::Num { .. }, Operand::Fig(Fig::Zero)) => {
                let v = self.operand_num(src, line)?;
                self.store(&v, dst, None, false)?;
            }
            // Into a numeric-edited item a number is moved, and written
            // out by the PICTURE.
            (Kind::Edited { .. }, Operand::Num(_))
            | (Kind::Edited { .. }, Operand::Fig(Fig::Zero)) => {
                let v = self.operand_num(src, line)?;
                self.store(&v, dst, None, false)?;
            }
            (Kind::Edited { .. }, Operand::Ref(r)) if self.p.items[r.item].is_num() => {
                let v = self.num_of(r)?;
                self.store(&v, dst, None, false)?;
            }
            (Kind::Edited { .. }, _) => return undefined("what is not a number"),
            (Kind::Num { .. }, Operand::Ref(r)) => match self.p.items[r.item].kind {
                Kind::Num { .. } => {
                    let v = self.num_of(r)?;
                    // Packed to packed, a sign of F in the source (an
                    // unsigned item, or a signed one that was itself moved
                    // from one) is carried into a signed receiver, as
                    // GnuCOBOL does.
                    let s = &self.p.items[r.item];
                    let from = self.addr(r)? + s.size - 1;
                    let carry = s.usage == Usage::Comp3
                        && d.usage == Usage::Comp3
                        && matches!(d.kind, Kind::Num { signed: true, .. })
                        && self.mem[from] & 0x0F == 0x0F;
                    self.store(&v, dst, None, false)?;
                    if carry {
                        let end = self.addr(dst)? + d.size - 1;
                        self.mem[end] |= 0x0F;
                    }
                }
                Kind::Alnum => {
                    let b = self.bytes_of(r)?;
                    if !b.iter().all(|c| c.is_ascii_digit()) {
                        return undefined("characters that are not all digits");
                    }
                    let v = Dec {
                        v: BigInt::parse(std::str::from_utf8(&b).expect("digits")).expect("digits"),
                        scale: 0,
                    };
                    // A mismatched MOVE: NEO8 reports it, not NEO1.
                    let was = std::mem::replace(&mut self.quiet, true);
                    let stored = self.store(&v, dst, None, false);
                    self.quiet = was;
                    stored?;
                }
                Kind::Group => {
                    let b = self.bytes_of(r)?;
                    self.put_bytes(dst, &Val::Bytes(b))?;
                }
                Kind::Edited { .. } => {
                    return undefined("a numeric-edited item (de-editing is not read)")
                }
            },
            (Kind::Num { .. }, Operand::Str(s)) => {
                // By the characters it stands for: X"3132" is "12".
                let digits = String::from_utf8(s.bytes()).unwrap_or_default();
                if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
                    return undefined("a literal that is not all digits");
                }
                let v = Dec {
                    v: BigInt::parse(&digits).expect("digits"),
                    scale: 0,
                };
                self.store(&v, dst, None, false)?;
            }
            (Kind::Num { .. }, Operand::Fig(_)) => return undefined("a figurative constant"),
            (_, Operand::Str(s)) => self.put_bytes(dst, &Val::Bytes(s.bytes()))?,
            (_, Operand::Fig(f)) => self.put_bytes(dst, &Val::Fill(fig_bytes(f)))?,
            (k, Operand::Num(n)) => {
                if n.val.scale != 0 || *k == Kind::Group {
                    return undefined("a numeric literal");
                }
                let digits = n.text.trim_start_matches(['+', '-']).as_bytes().to_vec();
                self.put_bytes(dst, &Val::Bytes(digits))?;
            }
            (k, Operand::Ref(r)) => {
                let s = &self.p.items[r.item];
                let bytes = match s.kind {
                    Kind::Num { scale, .. } if *k == Kind::Alnum => {
                        if scale != 0 {
                            return undefined("a number with a fraction");
                        }
                        self.view(r.item);
                        let off = self.addr(r)?;
                        self.rd(off, self.p.items[r.item].size);
                        let v = self.num_at(r.item, off, line)?;
                        let (digits, _) = match self.p.items[r.item].kind {
                            Kind::Num { digits, .. } => (digits as usize, 0),
                            _ => unreachable!(),
                        };
                        let text = v.v.digits();
                        format!("{}{}", "0".repeat(digits.saturating_sub(text.len())), text)
                            .into_bytes()
                    }
                    _ => self.bytes_of(r)?,
                };
                self.put_bytes(dst, &Val::Bytes(bytes))?;
            }
        }
        Ok(())
    }

    // ---- DISPLAY ----

    fn display(&mut self, o: &Operand, line: Line) -> R<Vec<u8>> {
        Ok(match o {
            Operand::Str(s) => s.bytes(),
            Operand::Num(n) => n.text.as_bytes().to_vec(),
            Operand::Fig(f) => fig_bytes(f),
            Operand::Ref(r) => {
                let it = &self.p.items[r.item];
                match it.kind {
                    Kind::Num {
                        digits,
                        scale,
                        signed,
                    } => {
                        self.view(r.item);
                        let off = self.addr(r)?;
                        self.rd(off, it.size);
                        let (text, neg) =
                            match decode(&it.kind, it.usage, &self.mem[off..off + it.size]) {
                                Some(x) => x,
                                None => {
                                    return Err(format!(
                                "line {}: {} does not hold a number; DISPLAY of it is not defined",
                                line, r.text
                            ))
                                }
                            };
                        let text = &text[text.len() - digits as usize..];
                        let mut s = String::new();
                        if signed {
                            let zero = text.bytes().all(|b| b == b'0');
                            s.push(if neg && !zero { '-' } else { '+' });
                        }
                        let int = (digits - scale) as usize;
                        s.push_str(&text[..int]);
                        if scale > 0 {
                            s.push('.');
                            s.push_str(&text[int..]);
                        }
                        s.into_bytes()
                    }
                    _ => self.bytes_of(r)?,
                }
            }
        })
    }

    // ---- files ----

    fn path(&self, f: usize) -> PathBuf {
        match &self.p.files[f].assign {
            Assign::Literal(s) => self.dir.join(s),
            Assign::Name(n) => {
                for key in [format!("DD_{}", n), format!("dd_{}", n), n.clone()] {
                    if let Ok(v) = std::env::var(&key) {
                        return self.dir.join(v);
                    }
                }
                self.dir.join(n)
            }
        }
    }

    /// Record the status. An error with no FILE STATUS item stops the run,
    /// as the COBOL runtime does.
    /// READ of a file of records of varying length. A record found ("00"
    /// or "04") fills as many characters of the record area as it has,
    /// and the rest is undefined: "the portion of the record area which
    /// is to the right of the last valid character read is undefined". It
    /// keeps what it held (as under GnuCOBOL), but is storage nothing has
    /// set. The item of RECORD IS VARYING is given the length, and INTO
    /// gets that many characters by a group move.
    fn read_varying_stmt(
        &mut self,
        f: usize,
        into: &Option<Ref>,
        at_end: &Option<Vec<Stmt>>,
        not_at_end: &Option<Vec<Stmt>>,
        line: Line,
    ) -> R<Flow> {
        let (base, size) = (self.p.files[f].offset, self.p.files[f].rec_size);
        let (st, kept) = self.read_varying(f);
        let found = st == "00" || st == "04";
        if found {
            self.wr(base, kept);
            self.written[base + kept..base + size].fill(false);
            let v = self.p.files[f]
                .varying
                .clone()
                .expect("a file of varying records");
            let mut len = v.depending.clone();
            len.line = line;
            let n = Dec {
                v: BigInt::parse(&kept.to_string()).expect("digits"),
                scale: 0,
            };
            self.store(&n, &len, None, false)?;
        } else {
            self.written[base..base + size].fill(false);
        }
        let answered = at_end.is_some() && st == "10";
        self.status(f, st, line, answered)?;
        if found {
            if let Some(r) = into {
                self.rd(base, kept);
                let bytes = self.mem[base..base + kept].to_vec();
                self.put_bytes(r, &Val::Bytes(bytes))?;
            }
            return self.opt(not_at_end);
        }
        if answered {
            return self.opt(at_end);
        }
        Ok(Flow::Next)
    }

    fn status(&mut self, f: usize, code: &str, line: Line, handled: bool) -> R<()> {
        if let Some(s) = &self.p.files[f].status {
            let (item, off) = (s.item, self.p.items[s.item].offset);
            self.mem[off..off + 2].copy_from_slice(code.as_bytes());
            self.wr(off, 2);
            // The status the last statement left there was never read.
            if let Some(earlier) = self.pending.insert(item, line) {
                if !self.trace.unchecked_status.contains(&earlier) {
                    self.trace.unchecked_status.push(earlier);
                }
            }
            return Ok(());
        }
        if code.as_bytes()[0] >= b'1' && !handled {
            return Err(format!(
                "line {}: I/O status {} on {}, which has no FILE STATUS",
                line, code, self.p.files[f].name
            ));
        }
        Ok(())
    }

    fn flush(&mut self, f: usize) -> R<()> {
        match std::mem::replace(&mut self.files[f], Mode::Closed) {
            Mode::Output { path, data } | Mode::IO { path, data, .. } => {
                std::fs::write(&path, data)
                    .map_err(|e| format!("writing {}: {}", path.display(), e))
            }
            Mode::Indexed {
                path, recs, open, ..
            } if open != OpenMode::Input => {
                let data: Vec<u8> = recs.into_values().flatten().collect();
                std::fs::write(&path, data)
                    .map_err(|e| format!("writing {}: {}", path.display(), e))
            }
            _ => Ok(()),
        }
    }

    /// Where the key lies in a record of an indexed file, and how long.
    fn key_span(&self, f: usize) -> (usize, usize) {
        let fd = &self.p.files[f];
        self.span_in_record(f, fd.key.as_ref().expect("an indexed file has a key").item)
    }

    /// Where an item of the record of a file lies in it, and how long.
    fn span_in_record(&self, f: usize, item: ItemId) -> (usize, usize) {
        let k = &self.p.items[item];
        (k.offset - self.p.files[f].offset, k.size)
    }

    /// Where the alternate keys lie in a record of an indexed file.
    fn alternate_spans(&self, f: usize) -> Vec<(usize, usize)> {
        let fd = &self.p.files[f];
        fd.alternates
            .iter()
            .map(|k| self.span_in_record(f, k.item))
            .collect()
    }

    /// The key as it stands in the record area.
    fn key_now(&self, f: usize) -> Vec<u8> {
        let (at, len) = self.key_span(f);
        let base = self.p.files[f].offset + at;
        self.mem[base..base + len].to_vec()
    }

    fn open_indexed(&mut self, mode: OpenMode, f: usize, path: PathBuf) -> &'static str {
        let size = self.p.files[f].rec_size;
        let (at, len) = self.key_span(f);
        let mut recs = BTreeMap::new();
        if mode != OpenMode::Output {
            let data = match std::fs::read(&path) {
                Ok(d) => d,
                Err(_) => return "35",
            };
            // What is there must be records of this length, in the order
            // of their keys and no key twice: else it is not this file.
            if size == 0 || data.len() % size != 0 {
                return "39";
            }
            let mut before: Option<Vec<u8>> = None;
            for rec in data.chunks(size) {
                let key = rec[at..at + len].to_vec();
                if before.as_ref().is_some_and(|b| *b >= key) {
                    return "39";
                }
                before = Some(key.clone());
                recs.insert(key, rec.to_vec());
            }
            // And no value of an alternate key twice.
            for (at, len) in self.alternate_spans(f) {
                let mut seen = std::collections::BTreeSet::new();
                if !recs.values().all(|r| seen.insert(&r[at..at + len])) {
                    return "39";
                }
            }
        }
        let high = recs.keys().next_back().cloned();
        self.files[f] = Mode::Indexed {
            path,
            recs,
            open: mode,
            after: None,
            at_end: false,
            last: None,
            high,
        };
        "00"
    }

    /// READ of an indexed file: by the key in the record area (the
    /// RECORD KEY, or the alternate key at `by`), or the next record in
    /// the order of the keys.
    fn read_indexed(&mut self, f: usize, by: Option<(usize, usize)>) -> &'static str {
        let (random, base) = (self.p.files[f].random, self.p.files[f].offset);
        let key = self.key_now(f);
        let wanted = by.map(|(at, len)| (at, self.mem[base + at..base + at + len].to_vec()));
        let Mode::Indexed {
            recs,
            open,
            after,
            at_end,
            last,
            ..
        } = &mut self.files[f]
        else {
            return "47";
        };
        if !matches!(open, OpenMode::Input | OpenMode::IO) {
            return "47";
        }
        *last = None;
        let rec = if random {
            // "until the first record having an equal value is found":
            // of an alternate key without DUPLICATES there is one at most.
            let hit = match &wanted {
                Some((at, v)) => recs.values().find(|r| r[*at..*at + v.len()] == v[..]),
                None => recs.get(&key),
            };
            match hit {
                Some(r) => r.clone(),
                None => return "23",
            }
        } else {
            if *at_end {
                return "46";
            }
            use std::ops::Bound::{Excluded, Unbounded};
            let from = match after {
                Some(k) => Excluded(k.clone()),
                None => Unbounded,
            };
            match recs.range((from, Unbounded)).next() {
                Some((k, r)) => {
                    *after = Some(k.clone());
                    *last = Some(k.clone());
                    r.clone()
                }
                None => {
                    *at_end = true;
                    return "10";
                }
            }
        };
        self.mem[base..base + rec.len()].copy_from_slice(&rec);
        "00"
    }

    /// WRITE or REWRITE of a record of an indexed file.
    fn write_indexed(&mut self, f: usize, rewrite: bool) -> &'static str {
        let fd = &self.p.files[f];
        let (random, rec) = (
            fd.random,
            self.mem[fd.offset..fd.offset + fd.rec_size].to_vec(),
        );
        let key = self.key_now(f);
        let alternates = self.alternate_spans(f);
        let Mode::Indexed {
            recs,
            open,
            last,
            high,
            ..
        } = &mut self.files[f]
        else {
            return if rewrite { "49" } else { "48" };
        };
        // "a record that would create ... a duplicate alternate record
        // key without the DUPLICATES phrase": another record, not the one
        // of this key, holds the value already.
        let twice = |recs: &BTreeMap<Vec<u8>, Vec<u8>>| {
            alternates.iter().any(|&(at, len)| {
                recs.iter()
                    .any(|(k, r)| *k != key && r[at..at + len] == rec[at..at + len])
            })
        };
        let was = last.take();
        if rewrite {
            if *open != OpenMode::IO {
                return "49";
            }
            if random {
                // The record of that key, which must be there.
                if !recs.contains_key(&key) {
                    return "23";
                }
                if twice(recs) {
                    return "22";
                }
                recs.insert(key, rec);
                return "00";
            }
            // The record last read, whose key must not have been changed.
            return match was {
                None => "43",
                Some(k) if k != key => "21",
                Some(_) if twice(recs) => "22",
                Some(k) => {
                    recs.insert(k, rec);
                    "00"
                }
            };
        }
        if random {
            if !matches!(open, OpenMode::Output | OpenMode::IO) {
                return "48";
            }
            if recs.contains_key(&key) {
                return "22";
            }
        } else {
            // One after the other: only into a file being made or added
            // to, and in the order of the keys.
            if !matches!(open, OpenMode::Output | OpenMode::Extend) {
                return "48";
            }
            if high.as_ref().is_some_and(|h| *h >= key) {
                return "21";
            }
        }
        if twice(recs) {
            return "22";
        }
        if !random {
            *high = Some(key.clone());
        }
        recs.insert(key, rec);
        "00"
    }

    /// DELETE of a record of an indexed file.
    fn delete_indexed(&mut self, f: usize) -> &'static str {
        let random = self.p.files[f].random;
        let key = self.key_now(f);
        let Mode::Indexed {
            recs, open, last, ..
        } = &mut self.files[f]
        else {
            return "49";
        };
        let was = last.take();
        if *open != OpenMode::IO {
            return "49";
        }
        let gone = if random {
            key
        } else {
            match was {
                Some(k) => k,
                None => return "43",
            }
        };
        match recs.remove(&gone) {
            Some(_) => "00",
            None => "23",
        }
    }

    fn close_all(&mut self) -> R<()> {
        for f in 0..self.files.len() {
            self.flush(f)?;
        }
        Ok(())
    }

    fn open(&mut self, mode: OpenMode, f: usize, line: Line) -> R<()> {
        if !matches!(self.files[f], Mode::Closed) {
            return self.status(f, "41", line, false);
        }
        let path = self.path(f);
        if self.p.files[f].indexed {
            let st = self.open_indexed(mode, f, path);
            return self.status(f, st, line, false);
        }
        match mode {
            OpenMode::Output => {
                self.files[f] = Mode::Output {
                    path,
                    data: Vec::new(),
                }
            }
            OpenMode::Extend => match std::fs::read(&path) {
                Ok(data) => self.files[f] = Mode::Output { path, data },
                Err(_) => return self.status(f, "35", line, false),
            },
            OpenMode::Input | OpenMode::IO => match std::fs::read(&path) {
                // A file of records of varying length is records each
                // after its length, as GnuCOBOL lays them out (two bytes,
                // the high-order first, and two bytes of zero). What is
                // not that is not such a file.
                Ok(data) if self.p.files[f].varying.is_some() && !varying_records(&data) => {
                    return self.status(f, "39", line, false)
                }
                Ok(data) => {
                    self.files[f] = if mode == OpenMode::Input {
                        Mode::Input {
                            data,
                            pos: 0,
                            at_end: false,
                        }
                    } else {
                        Mode::IO {
                            path,
                            data,
                            pos: 0,
                            last: None,
                            at_end: false,
                        }
                    }
                }
                Err(_) => return self.status(f, "35", line, false),
            },
        }
        self.status(f, "00", line, false)
    }

    /// READ of the next record of a file of records of varying length:
    /// the status, and how many characters of the record area it filled.
    /// A record as long as the record description is "00"; any other is
    /// "04", as under IBM's default VLR(STANDARD): a shorter one fills
    /// that much, a longer one is cut to the record area.
    fn read_varying(&mut self, f: usize) -> (&'static str, usize) {
        let (size, base) = (self.p.files[f].rec_size, self.p.files[f].offset);
        let (data, pos, at_end, last) = match &mut self.files[f] {
            Mode::Input { data, pos, at_end } => (data, pos, at_end, None),
            Mode::IO {
                data,
                pos,
                at_end,
                last,
                ..
            } => (data, pos, at_end, Some(last)),
            _ => return ("47", 0),
        };
        if *at_end {
            return ("46", 0);
        }
        if *pos >= data.len() {
            *at_end = true;
            if let Some(l) = last {
                *l = None;
            }
            return ("10", 0);
        }
        // The record a REWRITE replaces.
        if let Some(l) = last {
            *l = Some(*pos);
        }
        // OPEN found every record whole.
        let n = u16::from_be_bytes([data[*pos], data[*pos + 1]]) as usize;
        let start = *pos + 4;
        let kept = n.min(size);
        let rec = data[start..start + kept].to_vec();
        *pos = start + n;
        self.mem[base..base + kept].copy_from_slice(&rec);
        (if n == size { "00" } else { "04" }, kept)
    }

    /// The status of the READ: "00", "10" at the end, or an error. `by`
    /// is where the alternate key that KEY IS names lies in the record.
    fn read(&mut self, f: usize, by: Option<(usize, usize)>) -> &'static str {
        if self.p.files[f].indexed {
            return self.read_indexed(f, by);
        }
        let fd = &self.p.files[f];
        let (size, base, line_seq) = (fd.rec_size, fd.offset, fd.line_sequential);
        let (data, pos, at_end, last) = match &mut self.files[f] {
            Mode::Input { data, pos, at_end } => (data, pos, at_end, None),
            Mode::IO {
                data,
                pos,
                at_end,
                last,
                ..
            } => (data, pos, at_end, Some(last)),
            _ => return "47",
        };
        if *at_end {
            return "46";
        }
        if *pos >= data.len() {
            *at_end = true;
            if let Some(l) = last {
                *l = None;
            }
            return "10";
        }
        let rec: Vec<u8> = if line_seq {
            let end = data[*pos..]
                .iter()
                .position(|b| *b == b'\n')
                .map(|p| *pos + p)
                .unwrap_or(data.len());
            let mut l = data[*pos..end].to_vec();
            if l.last() == Some(&b'\r') {
                l.pop();
            }
            *pos = (end + 1).min(data.len());
            pad(&l, size)
        } else {
            let end = (*pos + size).min(data.len());
            let r = pad(&data[*pos..end], size);
            if let Some(l) = last {
                *l = Some(*pos);
            }
            *pos = end;
            r
        };
        self.mem[base..base + size].copy_from_slice(&rec);
        "00"
    }

    /// `varying`: of a file of records of varying length, the length its
    /// item says if that lies within the least and the most of the file,
    /// or None if it does not (the record is not written: 44). A file
    /// not open for the statement is 48 or 49 first, and a REWRITE with
    /// no READ before it 43, as GnuCOBOL 3.2 has them.
    fn write(&mut self, f: usize, rewrite: bool, varying: Option<Option<usize>>) -> &'static str {
        if self.p.files[f].indexed {
            return self.write_indexed(f, rewrite);
        }
        let fd = &self.p.files[f];
        let rec = self.mem[fd.offset..fd.offset + fd.rec_size].to_vec();
        match (&mut self.files[f], rewrite) {
            (Mode::Output { data, .. }, false) => {
                if let Some(n) = varying {
                    let Some(n) = n else { return "44" };
                    // As GnuCOBOL lays such a file out: before each
                    // record its length in two bytes, the high-order
                    // first, and two bytes of zero.
                    data.extend_from_slice(&(n as u16).to_be_bytes());
                    data.extend_from_slice(&[0, 0]);
                    data.extend_from_slice(&rec[..n]);
                } else if fd.line_sequential {
                    let end = rec
                        .iter()
                        .rposition(|b| *b != b' ')
                        .map(|p| p + 1)
                        .unwrap_or(0);
                    data.extend_from_slice(&rec[..end]);
                    data.push(b'\n');
                } else {
                    data.extend_from_slice(&rec);
                }
                "00"
            }
            (Mode::IO { data, last, .. }, true) => match (last.take(), varying) {
                (None, _) => "43",
                // A record of varying length: "44 ... an attempt was made
                // to rewrite a record to a file and the record was not
                // the same size as the record being replaced", or one the
                // file cannot have.
                (Some(_), Some(None)) => "44",
                (Some(at), Some(Some(n))) => {
                    let old = u16::from_be_bytes([data[at], data[at + 1]]) as usize;
                    if n != old {
                        return "44";
                    }
                    data[at + 4..at + 4 + n].copy_from_slice(&rec[..n]);
                    "00"
                }
                (Some(at), None) if at + rec.len() <= data.len() => {
                    data[at..at + rec.len()].copy_from_slice(&rec);
                    "00"
                }
                _ => "43",
            },
            (_, false) => "48",
            (_, true) => "49",
        }
    }

    // ---- control ----

    fn run_range(&mut self, start: usize, end: usize) -> R<Flow> {
        self.depth += 1;
        if self.depth > 200 {
            return Err(
                "PERFORM nested more than 200 deep: a paragraph that performs itself".into(),
            );
        }
        let saved = self.cur_para;
        let mut pc = start;
        let p = self.p;
        let flow = loop {
            if pc >= p.paras.len() {
                break Flow::Back;
            }
            self.cur_para = pc;
            match self.sentences(&p.paras[pc].stmts)? {
                Flow::Next | Flow::Sentence => {
                    if pc == end {
                        break Flow::Next;
                    }
                    pc += 1;
                }
                Flow::Goto(t) => pc = t,
                Flow::Stop => break Flow::Stop,
                Flow::Back => break Flow::Back,
            }
        };
        self.cur_para = saved;
        self.depth -= 1;
        Ok(flow)
    }

    /// The statements of a paragraph, which are sentences: NEXT SENTENCE
    /// goes on after the statement that the period follows.
    fn sentences(&mut self, stmts: &[Stmt]) -> R<Flow> {
        let mut k = 0;
        while k < stmts.len() {
            match self.stmt(&stmts[k])? {
                Flow::Next => k += 1,
                Flow::Sentence => {
                    while k < stmts.len() && !stmts[k].period {
                        k += 1;
                    }
                    k += 1;
                }
                other => return Ok(other),
            }
        }
        Ok(Flow::Next)
    }

    fn block(&mut self, stmts: &[Stmt]) -> R<Flow> {
        for s in stmts {
            match self.stmt(s)? {
                Flow::Next => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Next)
    }

    /// The next line of what ACCEPT reads, without its end of line. At
    /// the end of the input, nothing.
    fn input_line(&mut self) -> Vec<u8> {
        if self.input.is_empty() && self.stdin {
            let mut line = String::new();
            let _ = std::io::stdin().read_line(&mut line);
            self.input = line.into_bytes();
        }
        let end = self
            .input
            .iter()
            .position(|&b| b == b'\n')
            .unwrap_or(self.input.len());
        // A line ends at its line feed, and at nothing else: a carriage
        // return before it is a character of the line, as to GnuCOBOL.
        let line: Vec<u8> = self.input[..end].to_vec();
        self.input.drain(..(end + 1).min(self.input.len()));
        line
    }

    /// RETURN-CODE as it stands. It is one for the whole run: a called
    /// program finds what its caller had, and leaves its own.
    fn rc(&self) -> i32 {
        match self.p.return_code {
            Some(id) => {
                let it = &self.p.items[id];
                binary_value(true, &self.mem[it.offset..it.offset + it.size]) as i32
            }
            None => 0,
        }
    }

    fn set_rc(&mut self, v: i32) {
        if let Some(id) = self.p.return_code {
            let it = &self.p.items[id];
            let bytes = (v as i16).to_be_bytes();
            self.mem[it.offset..it.offset + it.size].copy_from_slice(&bytes);
            self.written[it.offset..it.offset + it.size].fill(true);
        }
    }

    /// Run the program from its first statement.
    fn enter(&mut self) -> R<Flow> {
        if self.p.paras.is_empty() {
            Ok(Flow::Back)
        } else {
            self.run_range(0, usize::MAX)
        }
    }

    /// The name a CALL or CANCEL means. It is the PROGRAM-ID letter for
    /// letter, as GnuCOBOL takes it. (IBM, under its default
    /// PGMNAME(COMPAT), folds names to upper case.)
    fn program_name(&mut self, t: &CallTarget) -> R<String> {
        Ok(match t {
            CallTarget::Literal(n) => n.clone(),
            CallTarget::Item(r) => {
                let b = self.bytes_of(r)?;
                String::from_utf8_lossy(&b).trim_end().to_string()
            }
        })
    }

    /// Where an argument is, and how long.
    fn arg_span(&mut self, r: &Ref) -> R<(usize, usize)> {
        let off = self.addr(r)?;
        let it = &self.p.items[r.item];
        Ok((
            off,
            if r.subs.is_empty() {
                it.total()
            } else {
                it.size
            },
        ))
    }

    /// CALL a program. False: no program of that name was given. True:
    /// it was run, and `flow_after_call` says whether it ended the run
    /// with STOP RUN.
    fn call(&mut self, name: &str, args: &[(By, Operand)], line: Line) -> R<bool> {
        if self.active.iter().any(|a| a == name) {
            return Err(format!(
                "line {}: CALL of {}, which is still running: COBOL does not define a program that calls itself",
                line, name
            ));
        }
        let mut sub = match self.loaded.remove(name) {
            Some(sub) => sub,
            None => {
                let lib = self.lib;
                match lib.iter().find(|q| q.name == name) {
                    Some(q) => load(q, lib, &self.dir, self.max_steps)
                        .map_err(|e| format!("in {}, {}", name, in_file(q, e)))?,
                    None => return Ok(false),
                }
            }
        };
        let params = sub.p.using.clone();
        if params.len() != args.len() {
            return Err(format!(
                "line {}: CALL of {} with {} argument{}, and its PROCEDURE DIVISION USING names {}: what it then works on is not defined",
                line,
                name,
                args.len(),
                if args.len() == 1 { "" } else { "s" },
                params.len()
            ));
        }
        // The arguments are copied in, and those passed BY REFERENCE
        // copied back: the same as working on the caller's storage, as
        // long as no storage is passed twice.
        let mut back: Vec<(usize, usize, usize)> = Vec::new();
        for ((by, o), &param) in args.iter().zip(&params) {
            let (poff, plen) = sub.p.span(param);
            let bytes = match o {
                Operand::Ref(r) => {
                    let (off, len) = self.arg_span(r)?;
                    if *by == By::Reference {
                        if back
                            .iter()
                            .any(|&(o2, l2, _)| o2 < off + len && off < o2 + l2)
                        {
                            return Err(format!(
                                "line {}: CALL of {}: {} is passed BY REFERENCE in storage that another argument has too; that is not followed here",
                                line, name, r.text
                            ));
                        }
                        back.push((off, len.min(plen), poff));
                    } else {
                        self.view(r.item);
                        self.rd(off, len);
                    }
                    self.mem[off..off + len].to_vec()
                }
                Operand::Str(s) => s.bytes(),
                _ => {
                    return Err(format!(
                    "line {}: an argument of CALL that is not an item or an alphanumeric literal",
                    line
                ))
                }
            };
            if bytes.len() < plen {
                return Err(format!(
                    "line {}: CALL of {}: {} there is {} bytes, and the argument {}: what lies past the argument is not defined",
                    line,
                    name,
                    sub.p.items[param].name,
                    plen,
                    bytes.len()
                ));
            }
            sub.mem[poff..poff + plen].copy_from_slice(&bytes[..plen]);
        }
        sub.out = std::mem::take(&mut self.out);
        sub.steps = self.steps;
        sub.now = self.now;
        sub.input = std::mem::take(&mut self.input);
        sub.stdin = self.stdin;
        sub.nest = self.nest;
        sub.depth = 0;
        let rc = self.rc();
        sub.set_rc(rc);
        sub.loaded = std::mem::take(&mut self.loaded);
        sub.active = self.active.clone();
        sub.active.push(name.to_string());
        let flow = sub.enter();
        self.out = std::mem::take(&mut sub.out);
        self.steps = sub.steps;
        self.input = std::mem::take(&mut sub.input);
        self.set_rc(sub.rc());
        self.loaded = std::mem::take(&mut sub.loaded);
        let flow = flow.map_err(|e| {
            if e.starts_with("in ") {
                e
            } else {
                format!("in {}, {}", name, in_file(sub.p, e))
            }
        });
        for (off, len, poff) in back {
            let bytes = sub.mem[poff..poff + len].to_vec();
            self.mem[off..off + len].copy_from_slice(&bytes);
            self.wr(off, len);
        }
        self.loaded.insert(name.to_string(), sub);
        self.flow_after_call = matches!(flow?, Flow::Stop);
        Ok(true)
    }

    fn opt(&mut self, b: &Option<Vec<Stmt>>) -> R<Flow> {
        match b {
            Some(b) => self.block(b),
            None => Ok(Flow::Next),
        }
    }

    fn body(&mut self, inline: Option<&[Stmt]>, paras: Option<(usize, usize)>) -> R<Flow> {
        match (inline, paras) {
            (Some(b), _) => self.block(b),
            (None, Some((a, z))) => self.run_range(a, z),
            _ => Ok(Flow::Next),
        }
    }

    fn perform(
        &mut self,
        ctl: &PerfCtl,
        inline: Option<&[Stmt]>,
        paras: Option<(usize, usize)>,
        line: Line,
    ) -> R<Flow> {
        macro_rules! go {
            () => {{
                self.tick(line)?;
                match self.body(inline, paras)? {
                    Flow::Next => self.cur_line = line,
                    other => return Ok(other),
                }
            }};
        }
        match ctl {
            PerfCtl::Once => go!(),
            PerfCtl::Times(n) => {
                let v = self.operand_num(n, line)?;
                let (count, _) = v.to_scale(0, Round::Truncation);
                let count = count.to_i64().unwrap_or(0);
                for _ in 0..count.max(0) {
                    go!();
                }
            }
            PerfCtl::Until(c, after) => loop {
                if !*after && self.cond(c, line)? {
                    break;
                }
                go!();
                if *after && self.cond(c, line)? {
                    break;
                }
            },
            PerfCtl::Varying {
                var,
                from,
                by,
                until,
                test_after,
            } => {
                self.using = true;
                let v = self.operand_num(from, line);
                self.using = false;
                self.store(&v?, var, None, false)?;
                loop {
                    if !*test_after && self.cond(until, line)? {
                        break;
                    }
                    go!();
                    if *test_after && self.cond(until, line)? {
                        break;
                    }
                    self.using = true;
                    let step = self.operand_num(by, line);
                    self.using = false;
                    let step = step?;
                    let cur = self.num_of(var)?;
                    self.store(&cur.add(&step), var, None, false)?;
                }
            }
        }
        Ok(Flow::Next)
    }

    fn after_arith(
        &mut self,
        error: bool,
        on: &Option<Vec<Stmt>>,
        not: &Option<Vec<Stmt>>,
    ) -> R<Flow> {
        if error {
            self.opt(on)
        } else {
            self.opt(not)
        }
    }

    /// One more statement, or one more turn of a loop: a loop with nothing
    /// in it must come to the limit too.
    fn tick(&mut self, line: Line) -> R<()> {
        self.steps += 1;
        if self.steps > self.max_steps {
            return Err(format!(
                "line {}: more than {} statements run; the program does not seem to end",
                line, self.max_steps
            ));
        }
        Ok(())
    }

    fn stmt(&mut self, s: &Stmt) -> R<Flow> {
        self.nest += 1;
        if self.nest > RUN_NEST_LIMIT {
            return Err(format!(
                "line {}: statements nested more than {} deep while running: a paragraph that performs itself",
                s.line, RUN_NEST_LIMIT
            ));
        }
        let flow = self.stmt_inside(s);
        self.nest -= 1;
        flow
    }

    fn stmt_inside(&mut self, s: &Stmt) -> R<Flow> {
        // An EVALUATE tests the discriminators its subject and its WHENs
        // name, for all of its branches.
        let saved = match &s.kind {
            S::Evaluate { subject, whens, .. } => {
                let mut refs = Vec::new();
                if let EvalSubject::Expr(e) = subject {
                    crate::check::expr_refs(e, &mut refs);
                }
                for (items, _) in whens {
                    for it in items {
                        if let WhenItem::Cond(c) = it {
                            crate::check::cond_refs(c, &mut refs);
                        }
                    }
                }
                self.open_discs(&refs)
            }
            _ => Vec::new(),
        };
        // What a MOVE or an arithmetic statement reads, it uses.
        self.using = matches!(s.kind, S::Move(..) | S::Compute { .. } | S::Arith(_));
        let outer = std::mem::replace(&mut self.generated, s.generated);
        let flow = self.run_stmt(s);
        self.generated = outer;
        let flow = flow?;
        self.using = false;
        if matches!(flow, Flow::Next) {
            self.close_discs(saved);
        }
        Ok(flow)
    }

    fn run_stmt(&mut self, s: &Stmt) -> R<Flow> {
        self.tick(s.line)?;
        let line = s.line;
        self.cur_line = line;
        match &s.kind {
            S::Move(src, dst) => {
                // FUNCTION CURRENT-DATE is worked out when it is moved.
                if let (Operand::Ref(r), Some(cd)) = (src, self.p.current_date) {
                    if self.p.is_current_date(r.item) {
                        let stamp = self.now.unwrap_or_else(Now::utc).current_date();
                        let off = self.p.items[cd].offset;
                        self.mem[off..off + 21].copy_from_slice(stamp.as_bytes());
                    }
                }
                for (d, truncated) in dst {
                    self.quiet = *truncated;
                    let done = self.do_move(src, d, line);
                    self.quiet = false;
                    done?;
                }
            }
            S::Compute {
                targets,
                expr,
                on_error,
                not_error,
            } => {
                let v = self.eval(expr, line)?;
                let mut error = v.is_none();
                // A division by zero with nothing to catch it: the
                // statement silently does nothing.
                if error && on_error.is_none() && !self.trace.truncations.contains(&line) {
                    self.trace.truncations.push(line);
                }
                if let Some(v) = v {
                    for t in targets {
                        self.quiet = t.truncated;
                        let stored = self.store(&v, &t.r, t.rounded, on_error.is_some());
                        self.quiet = false;
                        error |= stored?;
                    }
                }
                self.using = false;
                return self.after_arith(error, on_error, not_error);
            }
            S::Arith(a) => {
                let mut sum = Dec::zero();
                for (k, o) in a.ops.iter().enumerate() {
                    let v = self.operand_num(o, line)?;
                    sum = if k == 0 { v } else { sum.add(&v) };
                }
                let second = match &a.second {
                    Some(o) => Some(self.operand_num(o, line)?),
                    None => None,
                };
                let mut error = false;
                let keep = a.on_error.is_some();
                for t in &a.targets {
                    let other = match (&second, a.giving) {
                        (Some(v), _) => Some(v.clone()),
                        (None, true) => None,
                        (None, false) => Some(self.num_of(&t.r)?),
                    };
                    let (dividend, divisor) = match (&other, a.by) {
                        (Some(o), true) => (sum.clone(), o.clone()),
                        (Some(o), false) => (o.clone(), sum.clone()),
                        (None, _) => (sum.clone(), sum.clone()),
                    };
                    let v = match (a.verb, &other) {
                        (Verb::Add, Some(o)) => Some(sum.add(o)),
                        (Verb::Add, None) => Some(sum.clone()),
                        (Verb::Subtract, Some(o)) => Some(o.sub(&sum)),
                        (Verb::Multiply, Some(o)) => Some(sum.mul(o)),
                        (Verb::Divide, Some(_)) => dividend.div(&divisor),
                        _ => {
                            return Err(format!(
                                "line {}: an arithmetic statement without its second operand",
                                line
                            ))
                        }
                    };
                    match v {
                        None => {
                            error = true;
                            if !keep && !self.trace.truncations.contains(&line) {
                                self.trace.truncations.push(line);
                            }
                        }
                        Some(q) => {
                            self.quiet = t.truncated;
                            let stored = self.store(&q, &t.r, t.rounded, keep);
                            self.quiet = false;
                            error |= stored?;
                            if let Some(r) = &a.remainder {
                                // The remainder is taken from the quotient
                                // cut to the scale of its item, before any
                                // rounding.
                                let qs = match self.p.items[t.r.item].kind {
                                    Kind::Num { scale, .. } => scale,
                                    _ => 0,
                                };
                                let (cut, _) = q.to_scale(qs, Round::Truncation);
                                let rem = dividend.sub(&Dec { v: cut, scale: qs }.mul(&divisor));
                                // NEO1 does not look at the remainder.
                                self.quiet = true;
                                let stored = self.store(&rem, r, None, keep);
                                self.quiet = false;
                                error |= stored?;
                            }
                        }
                    }
                }
                self.using = false;
                return self.after_arith(error, &a.on_error, &a.not_error);
            }
            S::If(c, then, els) => {
                let yes = self.cond(c, line)?;
                // Either branch runs with the discriminators the
                // condition names tested.
                let mut refs = Vec::new();
                crate::check::cond_refs(c, &mut refs);
                let saved = self.open_discs(&refs);
                let flow = if yes { self.block(then) } else { self.opt(els) }?;
                if matches!(flow, Flow::Next) {
                    self.close_discs(saved);
                }
                return Ok(flow);
            }
            S::Evaluate {
                subject,
                whens,
                other,
            } => {
                for (items, body) in whens {
                    let mut hit = false;
                    for it in items {
                        hit = match (it, subject) {
                            (WhenItem::Any, _) => true,
                            (WhenItem::Value(not, lo, hi), EvalSubject::Expr(e)) => {
                                let yes = match hi {
                                    None => self.compare(e, lo, line)? == Ordering::Equal,
                                    Some(hi) => {
                                        self.compare(e, lo, line)? != Ordering::Less
                                            && self.compare(e, hi, line)? != Ordering::Greater
                                    }
                                };
                                yes != *not
                            }
                            (WhenItem::Cond(c), EvalSubject::True) => self.cond(c, line)?,
                            (WhenItem::Cond(c), EvalSubject::False) => !self.cond(c, line)?,
                            _ => {
                                return Err(format!(
                                    "line {}: a WHEN that does not match its EVALUATE",
                                    line
                                ))
                            }
                        };
                        if hit {
                            break;
                        }
                    }
                    if hit {
                        return self.block(body);
                    }
                }
                return self.opt(other);
            }
            S::PerformPara(a, z, ctl) => {
                return self.perform(ctl, None, Some((*a, z.unwrap_or(*a))), line)
            }
            S::PerformInline(body, ctl) => return self.perform(ctl, Some(body), None, line),
            S::GoTo(t) => {
                let target = self.altered.get(&self.cur_para).copied().unwrap_or(*t);
                return Ok(Flow::Goto(target));
            }
            S::Alter(a, b) => {
                self.altered.insert(*a, *b);
            }
            S::Open(list) => {
                for (m, f) in list {
                    self.open(*m, *f, line)?;
                }
            }
            S::Close(list) => {
                for f in list {
                    if matches!(self.files[*f], Mode::Closed) {
                        self.status(*f, "42", line, false)?;
                    } else {
                        self.flush(*f)?;
                        self.status(*f, "00", line, false)?;
                    }
                }
            }
            S::Read {
                file,
                into,
                key: key_is,
                at_end,
                not_at_end,
            } => {
                let random = self.p.files[*file].random;
                let (base, size) = (self.p.files[*file].offset, self.p.files[*file].rec_size);
                // An alternate key that KEY IS names: where it lies.
                let prime = self.p.files[*file].key.as_ref().map(|k| k.item);
                let by = key_is
                    .as_ref()
                    .filter(|k| Some(k.item) != prime)
                    .map(|k| self.span_in_record(*file, k.item));
                // Read by key, the key is read out of the record area.
                let key = if random {
                    let (at, len) = by.unwrap_or_else(|| self.key_span(*file));
                    self.rd(base + at, len);
                    let set = self.written[base + at..base + at + len].iter().all(|w| *w);
                    Some((base + at, len, set))
                } else {
                    None
                };
                if self.p.files[*file].varying.is_some() {
                    return self.read_varying_stmt(*file, into, at_end, not_at_end, line);
                }
                let st = self.read(*file, by);
                // A READ that finds a record fills the record area. One
                // that does not (the end, an error, no record of that
                // key) leaves nothing there that can be counted on,
                // whatever was read before; but for the key it looked for.
                if st == "00" {
                    self.wr(base, size);
                } else {
                    for w in &mut self.written[base..base + size] {
                        *w = false;
                    }
                    if let Some((at, len, true)) = key {
                        self.written[at..at + len].fill(true);
                    }
                }
                // AT END answers the end, INVALID KEY a record not found.
                let answered = at_end.is_some()
                    && if random {
                        st.starts_with('2')
                    } else {
                        st == "10"
                    };
                self.status(*file, st, line, answered)?;
                if st == "00" {
                    if let Some(r) = into {
                        let rec = self.p.files[*file].records[0];
                        let src = Operand::Ref(Ref {
                            item: rec,
                            text: self.p.items[rec].name.clone(),
                            quals: Vec::new(),
                            subs: Vec::new(),
                            line,
                            refmod: None,
                            part: None,
                        });
                        self.do_move(&src, r, line)?;
                    }
                    return self.opt(not_at_end);
                }
                if answered {
                    return self.opt(at_end);
                }
            }
            S::Delete {
                file,
                invalid,
                not_invalid,
            } => {
                if self.p.files[*file].random {
                    let (at, len) = self.key_span(*file);
                    self.rd(self.p.files[*file].offset + at, len);
                }
                let st = self.delete_indexed(*file);
                let answered = st.starts_with('2') && invalid.is_some();
                self.status(*file, st, line, answered)?;
                if answered {
                    return self.opt(invalid);
                }
                if st == "00" {
                    return self.opt(not_invalid);
                }
            }
            S::Write {
                rec,
                from,
                invalid,
                not_invalid,
            }
            | S::Rewrite {
                rec,
                from,
                invalid,
                not_invalid,
            } => {
                if let Some(o) = from {
                    self.do_move(o, rec, line)?;
                }
                let f = match self.p.items[rec.item].section {
                    Section::File(f) => f,
                    _ => {
                        return Err(format!(
                            "line {}: {} is not a record of a file",
                            line, rec.text
                        ))
                    }
                };
                // Every record of a file shares its record area.
                let (base, own) = (self.p.files[f].offset, self.p.items[rec.item].offset);
                debug_assert_eq!(base, own);
                // A record of varying length is as long as its item
                // says: outside the least and the most it is not
                // written, and the status says so.
                let varying = match self.p.files[f].varying.clone() {
                    Some(v) => {
                        let mut len = v.depending.clone();
                        len.line = line;
                        let (n, _) = self.num_of(&len)?.to_scale(0, Round::Truncation);
                        let n = n.to_i64().unwrap_or(i64::MAX);
                        Some(((v.min as i64..=v.max as i64).contains(&n)).then_some(n as usize))
                    }
                    None => None,
                };
                self.rd(
                    base,
                    match varying {
                        Some(Some(n)) => n,
                        Some(None) => 0,
                        None => self.p.files[f].rec_size,
                    },
                );
                let st = self.write(f, matches!(s.kind, S::Rewrite { .. }), varying);
                let answered = st.starts_with('2') && invalid.is_some();
                self.status(f, st, line, answered)?;
                if answered {
                    return self.opt(invalid);
                }
                if st == "00" {
                    return self.opt(not_invalid);
                }
            }
            S::Display(ops, no_adv) => {
                for o in ops {
                    let b = self.display(o, line)?;
                    self.out.extend(b);
                }
                if !*no_adv {
                    self.out.push(b'\n');
                }
            }
            S::ExitTo(t, _) => return Ok(Flow::Goto(*t)),
            S::StopRun => return Ok(Flow::Stop),
            S::Goback => return Ok(Flow::Back),
            S::Call {
                target,
                args,
                on_exception,
                not_exception,
            } => {
                let name = self.program_name(target)?;
                // A service of IBM Language Environment that ends the run
                // with an abend, and from which there is no return.
                let abend = crate::check::ends_the_run(target);
                return if self.call(&name, args, line)? {
                    match self.flow_after_call {
                        true => Ok(Flow::Stop),
                        false if abend => Err(format!(
                            "line {}: CALL of {}: the program given under that name came back. {} is a service of IBM Language Environment that ends the run with an abend, and there is no return from it",
                            line, name, name
                        )),
                        false => self.opt(not_exception),
                    }
                } else if abend {
                    // What it is given is read: the abend code first.
                    let mut code = None;
                    for (n, (_, o)) in args.iter().enumerate() {
                        if let Operand::Ref(r) = o {
                            let (off, len) = self.arg_span(r)?;
                            self.view(r.item);
                            self.rd(off, len);
                            if n == 0 && self.p.items[r.item].is_num() {
                                code = self.num_of(r).ok().map(|d| d.text());
                            }
                        }
                    }
                    Err(format!(
                        "line {}: CALL of {}: the program asks to be ended with an abend{}; the run ends here",
                        line,
                        name,
                        match code {
                            Some(c) => format!(", code {}", c),
                            None => String::new(),
                        }
                    ))
                } else {
                    match on_exception {
                        Some(b) => self.block(b),
                        None => Err(format!(
                            "line {}: CALL of {}: no program of that name was given, and there is no ON EXCEPTION",
                            line, name
                        )),
                    }
                };
            }
            S::Accept(target, from) => {
                if let AcceptFrom::Sysin(_) = from {
                    // A line of the input, moved as characters. At the
                    // end of the input the item gets spaces, as under
                    // GnuCOBOL.
                    let text = self.input_line();
                    self.put_bytes(target, &Val::Bytes(text))?;
                } else {
                    let digits = self.now.unwrap_or_else(Now::utc).digits(*from);
                    if self.p.items[target.item].is_num() {
                        // As MOVE moves a number of so many digits.
                        let v = Dec {
                            v: BigInt::parse(&digits).expect("digits"),
                            scale: 0,
                        };
                        self.store(&v, target, None, false)?;
                    } else {
                        self.put_bytes(target, &Val::Bytes(digits.into_bytes()))?;
                    }
                }
            }
            S::Initialize(list) => {
                for r in list {
                    let (base, len) = self.arg_span(r)?;
                    for e in self.p.initialize_set(r.item) {
                        let it = &self.p.items[e];
                        let bytes = match (&it.kind, &it.edit) {
                            (Kind::Num { .. }, _) => encode(
                                &it.kind,
                                it.usage,
                                it.size,
                                &BigInt::parse("0").expect("zero"),
                                false,
                            ),
                            // "ZERO is the implied sending item for
                            // receiving items of category numeric or
                            // numeric-edited": zero, as the PICTURE
                            // writes it.
                            (Kind::Edited { digits, .. }, Some(edit)) => {
                                edit.write("0".repeat(*digits as usize).as_bytes(), false)
                            }
                            _ => vec![b' '; it.size],
                        };
                        for off in self.p.occurrences(e) {
                            if off >= base && off + it.size <= base + len {
                                self.mem[off..off + it.size].copy_from_slice(&bytes);
                                self.wr(off, it.size);
                            }
                        }
                    }
                }
            }
            S::Cancel(list) => {
                for t in list {
                    let name = self.program_name(t)?;
                    if self.active.contains(&name) {
                        return Err(format!(
                            "line {}: CANCEL of {}, which is still running",
                            line, name
                        ));
                    }
                    if let Some(mut gone) = self.loaded.remove(&name) {
                        gone.close_all()?;
                    }
                }
            }
            S::Exit | S::Continue => {}
            S::NextSentence => return Ok(Flow::Sentence),
            S::SetTrue(list) => {
                for (cid, r) in list {
                    let target = Ref {
                        text: self.p.items[r.item].name.clone(),
                        ..r.clone()
                    };
                    let src = match &self.p.conds[*cid].values[0].0 {
                        Lit::Num(n) => Operand::Num(n.clone()),
                        Lit::Str(s) => Operand::Str(s.clone()),
                        Lit::Fig(f) => Operand::Fig(f.clone()),
                    };
                    self.do_move(&src, &target, line)?;
                }
            }
            S::ReturnCode(n) => self.set_rc(*n),
            S::Passed(target, flag) => {
                if self.mem[self.p.items[*flag].offset] == b'Y' {
                    for id in self.p.validate_set(*target) {
                        let (off, len) = self.p.span(id);
                        self.passed[off..off + len].fill(true);
                    }
                }
            }
            S::StringInto {
                groups,
                into,
                pointer,
                overflow,
                not_overflow,
            } => {
                // What the statement works on is settled once, before a
                // character is moved: the fields, as far as each goes.
                let mut parts: Vec<Vec<u8>> = Vec::new();
                for (fields, by) in groups {
                    let by = match by {
                        Some(o) => Some(self.string_chars(o, line)?),
                        None => None,
                    };
                    for o in fields {
                        let was = std::mem::replace(&mut self.using, true);
                        let chars = self.string_chars(o, line);
                        self.using = was;
                        let mut chars = chars?;
                        // Up to the delimiter, which is not moved.
                        if let Some(d) = by.as_ref().filter(|d| !d.is_empty()) {
                            if let Some(at) = chars.windows(d.len()).position(|w| w == &d[..]) {
                                chars.truncate(at);
                            }
                        }
                        parts.push(chars);
                    }
                }
                let (off, room) = self.extent(into)?;
                let mut at = match pointer {
                    Some(p) => {
                        let was = std::mem::replace(&mut self.using, true);
                        let d = self.num_of(p);
                        self.using = was;
                        let (n, _) = d?.to_scale(0, Round::Truncation);
                        n.to_i64().ok_or_else(|| {
                            format!("line {}: the POINTER {} is out of range", line, p.text)
                        })?
                    }
                    None => 1,
                };
                // "an overflow condition exists, and no more data is
                // transferred": the pointer below 1 or past the receiver.
                let first = at;
                let mut over = at < 1 || at > room as i64;
                if !over {
                    'moved: for part in &parts {
                        for &c in part {
                            if at > room as i64 {
                                over = true;
                                break 'moved;
                            }
                            self.mem[off + at as usize - 1] = c;
                            at += 1;
                        }
                    }
                    if at > first {
                        self.wr(off + first as usize - 1, (at - first) as usize);
                    }
                }
                if let Some(p) = pointer {
                    self.store(&Dec::from_i64(at), p, None, false)?;
                }
                if over && overflow.is_none() && !self.trace.truncations.contains(&line) {
                    self.trace.truncations.push(line);
                }
                return if over {
                    self.opt(overflow)
                } else {
                    self.opt(not_overflow)
                };
            }
            S::Validate { .. } => {
                return Err(format!(
                    "line {}: VALIDATE reached the interpreter; lower the program first",
                    line
                ))
            }
        }
        Ok(Flow::Next)
    }
}

fn pad(b: &[u8], n: usize) -> Vec<u8> {
    let mut out = b[..b.len().min(n)].to_vec();
    out.resize(n, b' ');
    out
}

/// True for bytes that are records each after its length: two bytes, the
/// high-order first, and two bytes of zero.
fn varying_records(data: &[u8]) -> bool {
    let mut pos = 0;
    while pos < data.len() {
        if pos + 4 > data.len() || data[pos + 2] != 0 || data[pos + 3] != 0 {
            return false;
        }
        let n = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        pos += 4 + n;
    }
    pos == data.len()
}

fn fill(pattern: &[u8], n: usize) -> Vec<u8> {
    pattern.iter().cycle().take(n).copied().collect()
}

fn fig_bytes(f: &Fig) -> Vec<u8> {
    match f {
        Fig::Zero => vec![b'0'],
        Fig::Space => vec![b' '],
        Fig::High => vec![0xFF],
        Fig::Low => vec![0x00],
        Fig::Quote => vec![b'"'],
        Fig::All(s) => s.bytes(),
    }
}
