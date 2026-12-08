// SPDX-License-Identifier: AGPL-3.0-only
//! The eight checks. One walk over the program follows control as COBOL
//! does (falling through paragraphs, into performed ones, round loops and
//! along GO TO) and carries what is known at each statement.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::ast::*;
use crate::diag::{Diag, Level, Options, Sev, CHECKS, GNUCOBOL};
use crate::num::{BigInt, Dec};

/// A range check to be generated before a statement: `var + off` is to
/// lie within 1 to `max`.
#[derive(Clone, Debug)]
pub struct Guard {
    pub var: Ref,
    pub off: i64,
    pub max: u32,
    /// The table, or the item whose characters are taken.
    pub table: String,
    pub kind: GuardKind,
}

/// What a generated check is a check of.
#[derive(Clone, Debug)]
pub enum GuardKind {
    Subscript,
    /// The start of a reference modification.
    Start,
    /// Its length; with a start that is an item too (the item, and what
    /// is added to it), start and length together must not pass `max`.
    Length(Option<(Ref, i64)>),
    /// The object of OCCURS DEPENDING ON, where a group that holds the
    /// table is referred to: it is to lie within the least occurrences
    /// (given here) and `max`.
    Occurrences(u32),
}

impl PartialEq for Guard {
    fn eq(&self, o: &Guard) -> bool {
        let kind = |k: &GuardKind| match k {
            GuardKind::Subscript => (0, None),
            GuardKind::Start => (1, None),
            GuardKind::Length(s) => (2, s.as_ref().map(|(r, off)| (r.item, *off))),
            GuardKind::Occurrences(least) => (3, Some((*least as usize, 0))),
        };
        self.var.item == o.var.item
            && self.off == o.off
            && self.max == o.max
            && self.table == o.table
            && kind(&self.kind) == kind(&o.kind)
    }
}

pub struct Analysis {
    pub diags: Vec<Diag>,
    /// By statement id.
    pub guards: HashMap<usize, Vec<Guard>>,
}

impl Analysis {
    pub fn has_errors(&self) -> bool {
        self.diags.iter().any(|d| d.sev == Sev::Error)
    }
}

#[derive(Clone, PartialEq, Debug)]
struct Bits(Vec<u64>);

impl Bits {
    fn new(n: usize, on: bool) -> Bits {
        Bits(vec![if on { u64::MAX } else { 0 }; n / 64 + 1])
    }
    fn set(&mut self, i: usize, v: bool) {
        if v {
            self.0[i / 64] |= 1 << (i % 64);
        } else {
            self.0[i / 64] &= !(1 << (i % 64));
        }
    }
    fn get(&self, i: usize) -> bool {
        self.0[i / 64] & (1 << (i % 64)) != 0
    }
    fn set_range(&mut self, off: usize, len: usize) {
        for i in off..off + len {
            self.set(i, true);
        }
    }
    fn clear_range(&mut self, off: usize, len: usize) {
        for i in off..off + len {
            self.set(i, false);
        }
    }
    fn all(&self, off: usize, len: usize) -> bool {
        (off..off + len).all(|i| self.get(i))
    }
    fn and(&mut self, o: &Bits) {
        for (a, b) in self.0.iter_mut().zip(&o.0) {
            *a &= *b;
        }
    }
    fn or(&mut self, o: &Bits) {
        for (a, b) in self.0.iter_mut().zip(&o.0) {
            *a |= *b;
        }
    }
    /// Every bit set here is set in `o`.
    fn within(&self, o: &Bits) -> bool {
        self.0.iter().zip(&o.0).all(|(a, b)| a & !b == 0)
    }
}

/// What an item is known to hold: one of these values, or none of them.
/// A value is a key as `value_key` makes it.
#[derive(Clone, PartialEq, Debug)]
enum Known {
    OneOf(BTreeSet<String>),
    NoneOf(BTreeSet<String>),
}

/// More values than this for one item are not kept apart.
const KNOWN_MAX: usize = 8;
/// More conditional facts than this are not kept in one state.
const GIVEN_MAX: usize = 24;

impl Known {
    fn is(v: String) -> Known {
        Known::OneOf(BTreeSet::from([v]))
    }
    /// The one value the item surely holds.
    fn holds(&self) -> Option<&String> {
        match self {
            Known::OneOf(s) if s.len() == 1 => s.iter().next(),
            _ => None,
        }
    }
    /// The item surely does not hold `v`.
    fn excludes(&self, v: &str) -> bool {
        match self {
            Known::OneOf(s) => !s.contains(v),
            Known::NoneOf(s) => s.contains(v),
        }
    }
    /// What is known where control comes together from two ways.
    fn join(&self, o: &Known) -> Option<Known> {
        match (self, o) {
            (Known::OneOf(a), Known::OneOf(b)) => {
                let u: BTreeSet<String> = a.union(b).cloned().collect();
                (u.len() <= KNOWN_MAX).then_some(Known::OneOf(u))
            }
            (Known::NoneOf(a), Known::NoneOf(b)) => {
                let i: BTreeSet<String> = a.intersection(b).cloned().collect();
                (!i.is_empty()).then_some(Known::NoneOf(i))
            }
            (Known::OneOf(a), Known::NoneOf(b)) | (Known::NoneOf(b), Known::OneOf(a)) => {
                let d: BTreeSet<String> = b.difference(a).cloned().collect();
                (!d.is_empty()).then_some(Known::NoneOf(d))
            }
        }
    }
}

/// An item, whether it holds (true) or does not hold (false) a value, and
/// the value.
type When = (ItemId, bool, String);

/// What is known at a point of the program.
#[derive(Clone, PartialEq, Debug)]
struct State {
    /// Control cannot reach here.
    dead: bool,
    /// Storage bytes that hold a value on every path.
    assigned: Bits,
    /// Items of UNTRUSTED records that VALIDATE has passed on every path.
    validated: Bits,
    /// Discriminators that an enclosing branch tests.
    disc: Bits,
    /// FILE STATUS items set by an I/O statement and not looked at since,
    /// on some path: the line and the statement. A statement that reads
    /// the item has looked at it, and a read is given the state as it
    /// stands, not to change: so this one thing can be changed there.
    unchecked: RefCell<BTreeMap<ItemId, BTreeSet<(Line, String)>>>,
    /// Whole-number items known to lie in a range.
    ranges: BTreeMap<ItemId, (i64, i64)>,
    /// Elements of tables stored through a subscript that is not a
    /// literal, on every path: the table item and the subscripts as they
    /// stand. Dropped when a subscript item changes.
    elems: BTreeSet<Elem>,
    /// For a FILE STATUS item an I/O statement has just set: which of
    /// "00" (OK), "10" (END) and anything else (ERR) it can hold.
    status: BTreeMap<ItemId, u8>,
    /// The READ such an item's value speaks for: the file, and the item of
    /// INTO. Once the status is known to be "00", the record was read.
    reads: BTreeMap<ItemId, (usize, Option<ItemId>)>,
    /// Items a literal was moved to, or that a test compared with one:
    /// what the item holds, or does not hold.
    known: BTreeMap<ItemId, Known>,
    /// What an item's value tells of the rest: whenever the item holds
    /// (or does not hold) the value, these storage bytes hold a value,
    /// besides those of `assigned`. This is how a switch is followed: at
    /// the place where two ways come together, one on which the switch was
    /// set and the record read, the other on which it was set otherwise,
    /// the value of the switch still tells which way it was.
    given: BTreeMap<When, Bits>,
    /// A switch that a READ sets AT END: while the item does not hold the
    /// value, and the file's status (if it has one) tells of no error,
    /// the READ of that file found a record (and filled the item of INTO).
    switches: BTreeMap<ItemId, (String, usize, Option<ItemId>)>,
    /// Files of records of varying length whose record holds, from its
    /// first character, as many characters as the item of RECORD IS
    /// VARYING says: a READ found a record, and the item has not been
    /// stored into since.
    lengths: BTreeSet<usize>,
}

impl State {
    /// These bytes no longer hold a value that can be counted on.
    fn unassign(&mut self, off: usize, len: usize) {
        self.assigned.clear_range(off, len);
        for b in self.given.values_mut() {
            b.clear_range(off, len);
        }
    }

    /// The bytes that hold a value here if, besides, the item holds the
    /// value (or does not hold it). None: that cannot be so here.
    fn assigned_if(&self, (x, eq, v): &When) -> Option<Bits> {
        match (self.known.get(x), eq) {
            (Some(k), true) if k.excludes(v) => return None,
            (Some(k), false) if k.holds() == Some(v) => return None,
            _ => {}
        }
        let mut b = self.assigned.clone();
        for ((_, e, w), g) in self
            .given
            .range((*x, false, String::new())..)
            .take_while(|((y, _, _), _)| y == x)
        {
            // Holding `v`, it holds no other value; not holding `v` says
            // only that.
            let applies = if *eq {
                (*e && w == v) || (!*e && w != v)
            } else {
                !*e && w == v
            };
            if applies {
                b.or(g);
            }
        }
        Some(b)
    }
}

const OK: u8 = 1;
const END: u8 = 2;
/// Any other value.
const ERR: u8 = 4;
/// "04": a READ of a file of records of varying length found a record
/// whose length is not that of the record description (IBM's default
/// VLR(STANDARD)): the record is there as far as its length goes.
const SHORT: u8 = 8;
const ANY: u8 = OK | END | ERR | SHORT;

/// A subscript as a store left it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ESub {
    Lit(i64),
    /// An item plus a constant.
    Var(ItemId, i64),
    /// Every element in this dimension.
    All,
}

type Elem = (ItemId, Vec<ESub>);

fn esubs(r: &Ref) -> Vec<ESub> {
    r.subs
        .iter()
        .map(|s| match s {
            Sub::Lit(k) => ESub::Lit(*k),
            Sub::Var(v, off) => ESub::Var(v.item, *off),
        })
        .collect()
}

fn join(a: &State, b: &State) -> State {
    if a.dead {
        return b.clone();
    }
    if b.dead {
        return a.clone();
    }
    let mut s = a.clone();
    s.assigned.and(&b.assigned);
    s.validated.and(&b.validated);
    s.disc.and(&b.disc);
    for (k, v) in b.unchecked.borrow().iter() {
        s.unchecked
            .get_mut()
            .entry(*k)
            .or_default()
            .extend(v.iter().cloned());
    }
    s.elems = a.elems.intersection(&b.elems).cloned().collect();
    s.lengths = a.lengths.intersection(&b.lengths).copied().collect();
    s.status = a
        .status
        .iter()
        .filter_map(|(k, m)| b.status.get(k).map(|m2| (*k, m | m2)))
        .collect();
    s.reads = a
        .reads
        .iter()
        .filter(|(k, v)| b.reads.get(k) == Some(v))
        .map(|(k, v)| (*k, *v))
        .collect();
    s.known = a
        .known
        .iter()
        .filter_map(|(k, x)| Some((*k, x.join(b.known.get(k)?)?)))
        .collect();
    s.given = BTreeMap::new();
    if !(a.given.is_empty() && b.given.is_empty() && a.known == b.known) {
        // A value one way has and the other has not is what can tell the
        // two apart afterwards.
        let mut keys: BTreeSet<When> = a.given.keys().chain(b.given.keys()).cloned().collect();
        for (one, other) in [(a, b), (b, a)] {
            for (x, k) in &one.known {
                if other.known.get(x) == Some(k) {
                    continue;
                }
                if let Known::OneOf(set) = k {
                    for v in set {
                        keys.insert((*x, true, v.clone()));
                    }
                    if let Some(v) = k.holds() {
                        keys.insert((*x, false, v.clone()));
                    }
                }
            }
        }
        for key in keys {
            let bits = match (a.assigned_if(&key), b.assigned_if(&key)) {
                (Some(mut p), Some(q)) => {
                    p.and(&q);
                    p
                }
                (Some(p), None) | (None, Some(p)) => p,
                (None, None) => continue,
            };
            if !bits.within(&s.assigned) && s.given.len() < GIVEN_MAX {
                s.given.insert(key, bits);
            }
        }
    }
    s.switches = a
        .switches
        .iter()
        .filter(|(k, v)| b.switches.get(k) == Some(v))
        .map(|(k, v)| (*k, v.clone()))
        .collect();
    s.ranges = a
        .ranges
        .iter()
        .filter_map(|(k, &(lo, hi))| {
            b.ranges
                .get(k)
                .map(|&(l2, h2)| (*k, (lo.min(l2), hi.max(h2))))
        })
        .collect();
    s
}

/// The values an expression can take.
#[derive(Clone)]
struct Iv {
    lo: Dec,
    hi: Dec,
    /// Fraction digits that may be other than zero.
    scale: u32,
    /// A division: any number of fraction digits.
    inexact: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Use {
    /// The source of a MOVE, an operand of arithmetic, a subscript.
    Source,
    /// An operand of a comparison: a use of a numeric item, whose digits
    /// the comparison takes as a number, and a look at any other.
    Compare,
    Other,
}

enum Body<'a> {
    Inline(&'a [Stmt]),
    Paras(usize, usize),
}

struct C<'a> {
    p: &'a Program,
    sev: Sev,
    keep_gnucobol: bool,
    diags: Vec<Diag>,
    guards: HashMap<usize, Vec<Guard>>,
    /// For each item, the discriminator that guards reading it.
    view_disc: Vec<Option<ItemId>>,
    is_disc: Vec<bool>,
    /// GO TO targets waiting to be walked, with the state they are entered in.
    jumps: Jumps,
    /// The same for each PERFORM being walked: a GO TO that stays inside the
    /// performed paragraphs goes on inside them, and the PERFORM returns.
    frames: Vec<(usize, usize, Jumps)>,
    /// For a paragraph named in ALTER, where its GO TO may be sent.
    altered: HashMap<usize, Vec<usize>>,
    /// What NEXT SENTENCE has sent on to the end of the sentence being
    /// walked, until the paragraph takes it up there.
    sentence_ends: Vec<State>,
    /// Inline PERFORM statements around the statement the syntactic pass
    /// is at.
    loops: usize,
    cur_para: usize,
    /// Statements the walk has reached, by id.
    reached: Vec<bool>,
    stack: Vec<usize>,
    /// Control can run off the end of the program.
    ran_off: bool,
}

#[derive(Default)]
struct Jumps {
    entry: HashMap<usize, State>,
    seen: HashMap<usize, u32>,
    work: Vec<usize>,
}

impl Jumps {
    fn add(&mut self, t: usize, st: &State) {
        let mut next = match self.entry.get(&t) {
            Some(old) => join(old, st),
            None => st.clone(),
        };
        let seen = self.seen.entry(t).or_insert(0);
        *seen += 1;
        if *seen > 2 {
            // A range still moving is given up, so that the walk ends.
            if let Some(old) = self.entry.get(&t) {
                let before = old.ranges.clone();
                next.ranges.retain(|k, v| before.get(k) == Some(v));
            }
        }
        if self.entry.get(&t) != Some(&next) {
            self.entry.insert(t, next);
            if !self.work.contains(&t) {
                self.work.push(t);
            }
        }
    }
}

#[allow(clippy::needless_range_loop)]
pub fn check(p: &Program, level: Level) -> Analysis {
    check_with(p, &Options::new(level))
}

#[allow(clippy::needless_range_loop)]
/// For each item, the discriminator of the storage it is a view of (if it
/// is one), and whether the item is itself a discriminator.
pub fn view_discs(p: &Program) -> (Vec<Option<ItemId>>, Vec<bool>) {
    let n = p.items.len();
    let mut view_disc = vec![None; n];
    let mut is_disc = vec![false; n];
    for id in 0..n {
        let mut chain = p.ancestors(id);
        chain.push(id);
        for a in chain {
            if let Some(d) = p.items[a].discriminator {
                view_disc[id] = Some(d);
            }
            for o in &p.items {
                if o.redefines == Some(a) {
                    if let Some(d) = o.discriminator {
                        view_disc[id] = Some(d);
                    }
                }
            }
        }
        if let Some(d) = p.items[id].discriminator {
            is_disc[d] = true;
        }
    }
    // Some characters of a view are of that view.
    for id in 0..n {
        if let Some(base) = p.view_base(id) {
            view_disc[id] = view_disc[base];
        }
    }
    (view_disc, is_disc)
}

/// The services of IBM Language Environment that end the run with an
/// abend. Of each, the z/OS Language Environment Programming Reference
/// says: "There is no return from this service".
pub const ABEND_SERVICES: [&str; 2] = ["CEE3ABD", "CEE3AB2"];

/// True for a CALL that does not come back: one of those services, named
/// by a literal as IBM names it.
pub fn ends_the_run(target: &CallTarget) -> bool {
    matches!(target, CallTarget::Literal(n) if ABEND_SERVICES.contains(&n.as_str()))
}

/// True when a statement here is GOBACK (or EXIT PROGRAM).
fn goes_back(stmts: &[Stmt]) -> bool {
    stmts
        .iter()
        .any(|s| matches!(s.kind, S::Goback) || blocks(&s.kind).into_iter().any(|b| goes_back(b)))
}

pub fn check_with(p: &Program, options: &Options) -> Analysis {
    // A program that can go back to its caller, by GOBACK or by running
    // off its end, can be entered again with its storage as it was left.
    // Only one that always ends the run starts with what VALUE gave.
    let fresh = !p.paras.iter().any(|q| goes_back(&q.stmts));
    let mut c = walk_program(p, options, fresh);
    if fresh && c.ran_off {
        c = walk_program(p, options, false);
    }
    let mut diags = c.diags;
    for &line in &p.cut {
        diags.push(Diag {
            line,
            sev: Sev::Warning,
            code: crate::diag::SYNTAX,
            msg: "this line has text after column 72 that does not look like a sequence number (it runs on from column 72, or is more than one word of eight characters, or ends in a period or has a quotation mark). Columns 73 and after are not read, in COBOL Neo as in any fixed-format COBOL, so the line was cut at column 72".into(),
            fix: if p.tabbed.contains(&line) {
                "the line has a tab character, and a tab goes on to the next multiple of 8 columns, as GnuCOBOL takes it: write spaces for it, so that the text ends before column 73".into()
            } else {
                "break the line before column 73; if what starts in column 73 is a sequence number, this warning can be ignored".into()
            },
            file: None,
            copied_at: None,
        });
    }
    // A packed or binary item in a record of a LINE SEQUENTIAL file: its
    // bytes are a number, and not characters.
    for fd in &p.files {
        if !fd.line_sequential {
            continue;
        }
        let first = fd
            .records
            .iter()
            .flat_map(|&r| {
                let mut all = p.descendants(r);
                all.push(r);
                all
            })
            .filter(|&i| {
                let it = &p.items[i];
                it.children.is_empty()
                    && it.is_num()
                    && matches!(it.usage, Usage::Comp3 | Usage::Binary)
            })
            .min_by_key(|&i| p.items[i].line);
        let Some(i) = first else { continue };
        let it = &p.items[i];
        diags.push(Diag {
            line: it.line,
            sev: Sev::Note,
            code: GNUCOBOL,
            msg: format!(
                "{} is {} in a record of the LINE SEQUENTIAL file {}: its bytes are a number, not characters, and many values have a byte below a space. GnuCOBOL 3.2 does not WRITE a record with such a byte (status 71) unless it is run with COB_LS_VALIDATE=false, and reads one with status 09. Under any compiler a byte that is the newline character (X\"0A\" here, X\"15\" on z/OS) ends the line when the file is read, and spaces at the end of a record are not written",
                it.name,
                if it.usage == Usage::Comp3 { "packed" } else { "binary" },
                fd.name
            ),
            fix: "keep such numbers in a sequential file, or move them to items of USAGE DISPLAY for the line".to_string(),
            file: None,
            copied_at: None,
        });
    }
    // A file of records of varying length that is read, whose records can
    // be shorter than the record description.
    for (f, fd) in p.files.iter().enumerate() {
        let Some(v) = &fd.varying else { continue };
        if v.min >= fd.rec_size || !p.paras.iter().any(|q| reads_file(&q.stmts, f)) {
            continue;
        }
        diags.push(Diag {
            line: fd.fd_line,
            sev: Sev::Note,
            code: GNUCOBOL,
            msg: format!(
                "{} has records of {} to {} characters, and its record description has {}. A READ of a record shorter than that gives the status \"04\" under the IBM compiler's default VLR(STANDARD), as it does here; GnuCOBOL 3.2 gives \"00\". Under it the translation takes such a record for one of its full length wherever the status is tested",
                fd.name, v.min, v.max, fd.rec_size
            ),
            fix: String::new(),
            file: None,
            copied_at: None,
        });
    }
    if let Some(id) = p.short_binary() {
        diags.push(Diag {
            line: p.items[id].line,
            sev: Sev::Note,
            code: GNUCOBOL,
            msg: format!(
                "{} is a binary item of one or two digits: two bytes, as IBM lays it out. GnuCOBOL gives such an item one byte unless it is compiled with -fbinary-size=2-4-8 (or -std=ibm), so compile the translation with that option; without it, records and groups that hold such items are shorter",
                p.items[id].name
            ),
            fix: String::new(),
            file: None,
            copied_at: None,
        });
    }
    // The shapes of edited PICTURE that GnuCOBOL 3.2 writes otherwise
    // than the Language Reference has them.
    for it in &p.items {
        let Some(edit) = &it.edit else { continue };
        let pic = it.pic.clone().unwrap_or_default();
        let mut note = |msg: String| {
            diags.push(Diag {
                line: it.line,
                sev: Sev::Note,
                code: GNUCOBOL,
                msg,
                fix: String::new(),
                file: None,
                copied_at: None,
            })
        };
        if edit.sign_before_currency() {
            note(format!(
                "{} (PIC {}) begins with a sign and has the currency symbol after it: a + there stands for + or -, and a - for a space or -, by the sign of the number. GnuCOBOL 3.2 writes the sign as it stands in the PICTURE, whatever the number: under it the translation shows {} for every number. With the sign last, or with CR or DB, it writes it rightly",
                it.name,
                pic,
                if matches!(edit.syms.first(), Some(crate::edit::Sym::Plus)) {
                    "+"
                } else {
                    "-"
                }
            ));
        }
        if edit.comma_before_digits() {
            note(format!(
                "{} (PIC {}) has a comma before its first digit position, which is written as a comma; GnuCOBOL 3.2 writes a space there",
                it.name, pic
            ));
        }
        if edit.zero_or_slash_in_string() {
            note(format!(
                "{} (PIC {}) has a 0 or a / inside its string of Z, * or floating characters, or just after it. That 0 or / is part of the string, as a comma or a B there is: it is not written while the number has not begun. GnuCOBOL 3.2 writes it always: under it the translation shows a 0 or a / before a number that has fewer digits",
                it.name, pic
            ));
        }
        if edit.insertion_after_point() {
            note(format!(
                "{} (PIC {}) has a comma or a B after its decimal point, among digit positions that are all Z, * or floating characters. After the point everything is written as it stands. GnuCOBOL 3.2 writes a 0 in place of that comma or B while the digits before it are zeros: under it the translation shows another number (.04 for 0.4 in ZZ.BZ)",
                it.name, pic
            ));
        }
        match edit.currency_before_sign() {
            Some(false) => note(format!(
                "{} (PIC {}) is a floating currency symbol with no 9 and a + or - last. GnuCOBOL 3.2 takes the last $ before the sign for a currency symbol that stands last: under it the translation shows a $ among the digits and no sign ($4$6 for 456 in $$$+). With a 9 before the sign, or with CR or DB, it writes it rightly",
                it.name, pic
            )),
            Some(true) => note(format!(
                "{} (PIC {}) is a floating currency symbol that goes on after the decimal point, with a sign last. GnuCOBOL 3.2 takes the last $ before the sign for a currency symbol that stands last, and refuses this PICTURE: the translation will not compile under it",
                it.name, pic
            )),
            None => {}
        }
    }
    diags.sort_by(|a, b| (a.line, a.code, &a.msg).cmp(&(b.line, b.code, &b.msg)));
    // Until here a line is a line of the text COPY put together.
    let diags = diags.into_iter().map(|d| p.sources.place(d)).collect();
    Analysis {
        diags,
        guards: c.guards,
    }
}

/// One walk over the program. `fresh`: it starts with what VALUE gave.
fn walk_program<'a>(p: &'a Program, options: &Options, fresh: bool) -> C<'a> {
    let level = options.level;
    let n = p.items.len();
    let (view_disc, is_disc) = view_discs(p);
    let mut c = C {
        p,
        sev: level.finding(p.neo),
        keep_gnucobol: options.keep_gnucobol,
        diags: Vec::new(),
        guards: HashMap::new(),
        view_disc,
        is_disc,
        jumps: Jumps::default(),
        frames: Vec::new(),
        altered: HashMap::new(),
        sentence_ends: Vec::new(),
        loops: 0,
        cur_para: 0,
        reached: vec![false; p.next_stmt_id],
        stack: Vec::new(),
        ran_off: false,
    };
    c.syntactic();

    let mut init = State {
        dead: false,
        assigned: Bits::new(p.storage, false),
        validated: Bits::new(n, false),
        disc: Bits::new(n, false),
        unchecked: RefCell::new(BTreeMap::new()),
        ranges: BTreeMap::new(),
        elems: BTreeSet::new(),
        status: BTreeMap::new(),
        reads: BTreeMap::new(),
        known: BTreeMap::new(),
        given: BTreeMap::new(),
        switches: BTreeMap::new(),
        lengths: BTreeSet::new(),
    };
    // RETURN-CODE is zero when a run starts, and in a called program
    // whatever the run has left in it: set, and not known.
    if let Some(rc) = p.return_code {
        init.assigned
            .set_range(p.items[rc].offset, p.items[rc].total());
    }
    // What FUNCTION CURRENT-DATE gives is there whenever it is asked for.
    if let Some(cd) = p.current_date {
        init.assigned
            .set_range(p.items[cd].offset, p.items[cd].total());
    }
    // The LINKAGE SECTION is storage of the caller: what it holds is the
    // caller's to have set.
    for &id in &p.linkage {
        init.assigned
            .set_range(p.items[id].offset, p.items[id].total());
    }
    for (id, it) in p.items.iter().enumerate() {
        if let Some(v) = &it.value {
            for (off, len) in c.cells(id) {
                init.assigned.set_range(off, len);
            }
            // What VALUE gave an item it holds when the program is first
            // entered. A program that goes back to its caller is entered
            // again with its storage as it left it, and there VALUE says
            // nothing of what an item holds.
            if let (true, Some(key)) = (fresh, c.lit_key(id, v)) {
                init.known.insert(id, Known::is(key));
            }
        }
    }
    if !p.paras.is_empty() {
        c.run_from(0, init.clone());
        while let Some(t) = c.jumps.work.pop() {
            let st = c.jumps.entry[&t].clone();
            c.run_from(t, st);
        }
        // Statements the walk never reached are walked on their own, with
        // nothing known of the numbers and nothing taken to be missing, so
        // that every subscript is either decided or given its check.
        let mut top = init.clone();
        top.known.clear();
        top.assigned = Bits::new(p.storage, true);
        top.validated = Bits::new(n, true);
        top.disc = Bits::new(n, true);
        for q in 0..p.paras.len() {
            c.cur_para = q;
            c.sweep(&p.paras[q].stmts, &top);
        }
    }
    c
}

/// True when an expression divides by what is not written out as a number
/// other than zero. What an item holds is not looked at: this is asked
/// where no state is at hand, and errs to the side of "may".
fn may_divide_by_zero(e: &Expr) -> bool {
    match e {
        Expr::Op(_) => false,
        Expr::Neg(e) | Expr::Paren(e) => may_divide_by_zero(e),
        Expr::Bin(a, op, b) => {
            (*op == '/' && !nonzero_number(b)) || may_divide_by_zero(a) || may_divide_by_zero(b)
        }
        // Not a division that keeps a statement from storing.
        Expr::Mod(a, b) => may_divide_by_zero(a) || may_divide_by_zero(b),
    }
}

fn nonzero_number(e: &Expr) -> bool {
    match e {
        Expr::Op(Operand::Num(n)) => !n.val.is_zero(),
        Expr::Neg(e) | Expr::Paren(e) => nonzero_number(e),
        _ => false,
    }
}

/// The same for DIVIDE: its divisor is what comes before INTO, or after
/// BY, and before INTO there may be only one operand.
fn divisor_may_be_zero(a: &Arith) -> bool {
    if a.verb != Verb::Divide {
        return false;
    }
    let number = |o: &Operand| matches!(o, Operand::Num(n) if !n.val.is_zero());
    match (a.by, &a.second, a.ops.as_slice()) {
        (true, Some(o), _) => !number(o),
        (false, _, [o]) => !number(o),
        _ => true,
    }
}

fn prohibited(targets: &[Target]) -> bool {
    targets
        .iter()
        .any(|t| t.rounded == Some(crate::num::Round::Prohibited))
}

/// How many characters a STRING moves into the first positions of its
/// receiver whatever its fields hold: those of the fields DELIMITED BY
/// SIZE that come before any other.
fn surely_first(groups: &[(Vec<Operand>, Option<Operand>)], p: &Program) -> Option<usize> {
    let mut n = 0;
    for (fields, by) in groups {
        if by.is_some() {
            break;
        }
        for o in fields {
            n += match o {
                // Characters whose number an item gives: how many is
                // not known, nor where what follows them goes.
                Operand::Ref(r) if r.part.is_some() => return (n > 0).then_some(n),
                Operand::Ref(r) => p.items[r.item].size,
                Operand::Str(s) => s.len(),
                _ => 1,
            };
        }
    }
    (n > 0).then_some(n)
}

fn overlap(a: (usize, usize), b: (usize, usize)) -> bool {
    a.0 < b.0 + b.1 && b.0 < a.0 + a.1
}

fn pow10(n: u32) -> Dec {
    Dec {
        v: BigInt::pow10(n),
        scale: 0,
    }
}

impl<'a> C<'a> {
    fn report(&mut self, check: usize, line: Line, msg: String, fix: String) {
        let d = Diag {
            line,
            sev: self.sev,
            code: CHECKS[check - 1].0,
            msg,
            fix,
            file: None,
            copied_at: None,
        };
        if !self.diags.contains(&d) {
            self.diags.push(d);
        }
    }

    fn note(&mut self, check: usize, line: Line, msg: String) {
        let d = Diag {
            line,
            sev: Sev::Note,
            code: CHECKS[check - 1].0,
            msg,
            fix: String::new(),
            file: None,
            copied_at: None,
        };
        if !self.diags.contains(&d) {
            self.diags.push(d);
        }
    }

    fn name(&self, id: ItemId) -> &str {
        &self.p.items[id].name
    }

    fn pic(&self, id: ItemId) -> String {
        let it = &self.p.items[id];
        match &it.pic {
            Some(p) => format!(
                "PIC {}{}",
                p,
                match it.usage {
                    Usage::Comp3 => " COMP-3",
                    Usage::Binary => " BINARY",
                    Usage::Display => "",
                }
            ),
            None => "a group".to_string(),
        }
    }

    /// Every place an item occupies, across the tables it lies in.
    fn cells(&self, id: ItemId) -> Vec<(usize, usize)> {
        let it = &self.p.items[id];
        let dims = self.p.dims(id);
        let count: usize = dims.iter().map(|d| d.0 as usize).product();
        if dims.is_empty() {
            return vec![(it.offset, it.size)];
        }
        let _ = count;
        let mut offs = vec![it.offset];
        for (n, size) in dims {
            offs = offs
                .iter()
                .flat_map(|o| (0..n as usize).map(move |k| o + k * size))
                .collect();
        }
        offs.into_iter().map(|o| (o, it.size)).collect()
    }

    // ---- checks that need no flow ----

    fn syntactic(&mut self) {
        for f in &self.p.files {
            if f.status.is_none() {
                self.report(
                    6,
                    f.line,
                    format!("file {} has no FILE STATUS, so no OPEN, READ, WRITE, REWRITE or CLOSE on it can be checked", f.name),
                    format!("add FILE STATUS IS <a PIC XX item> to the SELECT of {}, and test it after each statement", f.name),
                );
            }
        }
        let p = self.p;
        for para in &p.paras {
            self.syntactic_block(&para.stmts);
        }
        self.recursion();
    }

    fn miscompares(&mut self, c: &Cond, line: Line) {
        match c {
            Cond::Rel(l, op, r) => {
                if let Some(Cond::Rel(_, new_op, bound)) = miscompared(self.p, l, *op, r) {
                    let mut was = Vec::new();
                    crate::emit::cond_words(c, &mut was);
                    let mut now = Vec::new();
                    crate::emit::cond_words(&Cond::Rel(l.clone(), new_op, bound), &mut now);
                    let what = format!(
                        "GnuCOBOL 3.2 gets {} wrong: the literal has more integer digits than the item, and it answers the opposite",
                        was.join(" ")
                    );
                    let (msg, fix) = if self.keep_gnucobol {
                        (
                            format!("{}. The comparison is left as written (--keep-gnucobol-behaviour), so compiled by GnuCOBOL 3.2 it will go the wrong way", what),
                            "compare with a value the item can hold".to_string(),
                        )
                    } else {
                        (
                            format!("{}. COBOL Neo writes a comparison that says the same and that GnuCOBOL gets right, so the translation takes the branch COBOL says, where the original compiled by GnuCOBOL 3.2 takes the other", what),
                            "to have the comparison written as it stands, use --keep-gnucobol-behaviour".to_string(),
                        )
                    };
                    let _ = now;
                    let d = Diag {
                        line,
                        sev: Sev::Note,
                        code: GNUCOBOL,
                        msg,
                        fix,
                        file: None,
                        copied_at: None,
                    };
                    if !self.diags.contains(&d) {
                        self.diags.push(d);
                    }
                }
            }
            Cond::Not(c) | Cond::Paren(c) => self.miscompares(c, line),
            Cond::And(a, b) | Cond::Or(a, b) => {
                self.miscompares(a, line);
                self.miscompares(b, line);
            }
            Cond::Name(cid, r) => {
                if let Some(c) = name_as_cond(self.p, *cid, r) {
                    self.miscompares(&c, line);
                }
            }
            _ => {}
        }
    }

    /// A PERFORM that leads back to a paragraph already being performed.
    /// COBOL does not say what that does; compilers differ.
    fn recursion(&mut self) {
        let p = self.p;
        let n = p.paras.len();
        // For each paragraph, the paragraphs its statements perform.
        let mut calls: Vec<Vec<(usize, usize, Line)>> = vec![Vec::new(); n];
        fn collect(stmts: &[Stmt], out: &mut Vec<(usize, usize, Line)>) {
            for s in stmts {
                if let S::PerformPara(a, z, _) = &s.kind {
                    out.push((*a, z.unwrap_or(*a), s.line));
                }
                for b in blocks(&s.kind) {
                    collect(b, out);
                }
            }
        }
        for (q, para) in p.paras.iter().enumerate() {
            collect(&para.stmts, &mut calls[q]);
        }
        for q in 0..n {
            for &(a, z, line) in &calls[q] {
                // Can performing a..=z come to perform q's own statements?
                let mut seen = vec![false; n];
                let mut stack: Vec<usize> = (a..=z).collect();
                let mut back = false;
                while let Some(x) = stack.pop() {
                    if x == q {
                        back = true;
                        break;
                    }
                    if std::mem::replace(&mut seen[x], true) {
                        continue;
                    }
                    for &(a2, z2, _) in &calls[x] {
                        stack.extend(a2..=z2);
                    }
                }
                if back {
                    let (from, to) = (p.para_words(q).join(" "), p.para_words(a).join(" "));
                    let from = if from.is_empty() {
                        "the first statements of the program".to_string()
                    } else {
                        from
                    };
                    self.report(
                        2,
                        line,
                        format!("PERFORM {} leads back into {}, which is still being performed: COBOL does not define a PERFORM that performs itself", to, from),
                        "make the repetition a loop (PERFORM ... UNTIL), not a PERFORM of the paragraph from inside itself".to_string(),
                    );
                }
            }
        }
        // EXIT SECTION goes to the end of the section. A PERFORM of the
        // paragraph it stands in, or of paragraphs that stop short of
        // that end, is then left for good: control runs on into whatever
        // follows the section.
        fn exits(stmts: &[Stmt], out: &mut Vec<(usize, Line)>) {
            for s in stmts {
                if let S::ExitTo(t, true) = &s.kind {
                    out.push((*t, s.line));
                }
                for b in blocks(&s.kind) {
                    exits(b, out);
                }
            }
        }
        for (q, para) in p.paras.iter().enumerate() {
            let mut found = Vec::new();
            exits(&para.stmts, &mut found);
            for (to, line) in found {
                let left = calls
                    .iter()
                    .flatten()
                    .filter(|(a, z, _)| *a <= q && q <= *z && to > *z)
                    .min_by_key(|(_, _, l)| *l);
                if let Some(&(a, z, at)) = left {
                    let z = if z == a { None } else { Some(z) };
                    self.report(
                        2,
                        line,
                        format!(
                            "EXIT SECTION leaves the section, and with it the PERFORM {} at line {}, which ends before the section does: that PERFORM does not come back, and control runs on into what follows the section",
                            p.perform_words(a, z).join(" "),
                            p.sources.show(at)
                        ),
                        "use EXIT PARAGRAPH to leave the paragraph, or PERFORM the section".to_string(),
                    );
                }
            }
        }
    }

    fn syntactic_block(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            for c in conds_of(&s.kind) {
                self.miscompares(c, s.line);
            }
            if let S::Call {
                target: CallTarget::Literal(name),
                ..
            } = &s.kind
            {
                if name.chars().any(|c| c.is_ascii_lowercase()) {
                    let d = Diag {
                        line: s.line,
                        sev: Sev::Note,
                        code: GNUCOBOL,
                        msg: format!(
                            "CALL \"{}\": GnuCOBOL looks for a program whose PROGRAM-ID is written exactly so, small letters and all; the IBM compiler, under its default PGMNAME(COMPAT), folds the name to upper case and calls {}",
                            name,
                            name.to_ascii_uppercase()
                        ),
                        fix: String::new(),
                        file: None,
                        copied_at: None,
                    };
                    if !self.diags.contains(&d) {
                        self.diags.push(d);
                    }
                }
            }
            if let S::Call {
                target: target @ CallTarget::Literal(name),
                ..
            } = &s.kind
            {
                if ends_the_run(target) {
                    let d = Diag {
                        line: s.line,
                        sev: Sev::Note,
                        code: GNUCOBOL,
                        msg: format!(
                            "CALL '{}': a service of IBM Language Environment, which ends the run with an abend and does not come back; the checks take it so. GnuCOBOL has no {}: the translation stops there with \"module '{}' not found\", unless a program of that name is supplied, and one that is supplied must not come back either",
                            name, name, name
                        ),
                        fix: String::new(),
                        file: None,
                        copied_at: None,
                    };
                    if !self.diags.contains(&d) {
                        self.diags.push(d);
                    }
                }
            }
            if let S::Arith(a) = &s.kind {
                if rounds_to_even_wrongly(self.p, a) {
                    let verb = if a.verb == Verb::Add {
                        "ADD"
                    } else {
                        "SUBTRACT"
                    };
                    let what = format!(
                        "GnuCOBOL 3.2 rounds a half away from zero in this {} into a COMP-3 item, where ROUNDED MODE IS NEAREST-EVEN asks for the even digit (0.25 becomes 0.3, not 0.2)",
                        verb
                    );
                    let (msg, fix) = if self.keep_gnucobol {
                        (
                            format!(
                                "{}. The statement is left as written (--keep-gnucobol-behaviour)",
                                what
                            ),
                            "write it with GIVING, or as COMPUTE, to have it rounded to even"
                                .to_string(),
                        )
                    } else if a.targets.len() == 1 {
                        (
                            format!("{}. COBOL Neo writes it with GIVING, which GnuCOBOL rounds as asked, so the translation rounds to even where the original compiled by GnuCOBOL 3.2 does not", what),
                            "to have the statement written as it stands, use --keep-gnucobol-behaviour".to_string(),
                        )
                    } else {
                        (
                            format!("{}. With more than one receiver the statement cannot be written with GIVING, and is left as written", what),
                            "write one statement for each receiver, or COMPUTE".to_string(),
                        )
                    };
                    let d = Diag {
                        line: s.line,
                        sev: Sev::Note,
                        code: GNUCOBOL,
                        msg,
                        fix,
                        file: None,
                        copied_at: None,
                    };
                    if !self.diags.contains(&d) {
                        self.diags.push(d);
                    }
                }
            }
            if let S::Validate { target, .. } = &s.kind {
                for f in self.p.validate_set(target.item) {
                    if let Some((lo, hi)) = self.p.items[f].range.clone() {
                        let me = Expr::Op(Operand::Ref(Ref {
                            item: f,
                            text: self.p.items[f].name.clone(),
                            quals: Vec::new(),
                            subs: Vec::new(),
                            line: s.line,
                            refmod: None,
                            part: None,
                        }));
                        for (op, v) in [(RelOp::Lt, lo), (RelOp::Gt, hi)] {
                            let c = Cond::Rel(me.clone(), op, Expr::Op(Operand::Num(v)));
                            self.miscompares(&c, s.line);
                        }
                    }
                }
            }
            if let S::Evaluate { subject, whens, .. } = &s.kind {
                for w in whens_as_conds(self.p, subject, whens).unwrap_or_default() {
                    for i in w {
                        if let WhenItem::Cond(c) = i {
                            self.miscompares(&c, s.line);
                        }
                    }
                }
            }
            match &s.kind {
                S::GoTo(t) => {
                    let n = self.p.para_words(*t).join(" ");
                    self.report(
                        2,
                        s.line,
                        format!("GO TO {}: control leaves here and does not come back", n),
                        "use PERFORM for a call, an inline PERFORM ... END-PERFORM for a loop, or IF / EVALUATE for a branch".into(),
                    );
                }
                S::NextSentence => {
                    let out_of = if self.loops > 0 {
                        ": here that is out of the PERFORM it stands in, which is not gone round again"
                    } else {
                        ""
                    };
                    self.report(
                        2,
                        s.line,
                        format!(
                            "NEXT SENTENCE: control goes on after the next period, not after END-IF, and leaves every statement it stands in{}",
                            out_of
                        ),
                        "write CONTINUE to go on after the END-IF; to leave what follows undone, put it under the condition".to_string(),
                    );
                }
                S::Alter(a, b) => {
                    self.altered.entry(*a).or_default().push(*b);
                    let (a, b) = (
                        self.p.para_words(*a).join(" "),
                        self.p.para_words(*b).join(" "),
                    );
                    self.report(
                        2,
                        s.line,
                        format!("ALTER {} TO {}: the GO TO in {} goes somewhere its text does not say", a, b, a),
                        format!("keep the choice in a data item and test it with EVALUATE where {} branches", a),
                    );
                }
                S::Arith(a) if needs_rounding_mode(self.p, a) => {
                    let verb = if a.verb == Verb::Add {
                        "ADD"
                    } else {
                        "SUBTRACT"
                    };
                    let names: Vec<String> = a
                        .targets
                        .iter()
                        .filter(|t| rounding_mode_missing(self.p, t))
                        .map(|t| t.r.text.clone())
                        .collect();
                    let what = format!(
                        "GnuCOBOL 3.2 does not round this {} into the COMP-3 item {}: it cuts the fraction off",
                        verb,
                        names.join(", ")
                    );
                    let (msg, fix) = if self.keep_gnucobol {
                        (
                            format!("{}. The statement is left as written (--keep-gnucobol-behaviour), so compiled by GnuCOBOL 3.2 it will not round", what),
                            "write ROUNDED MODE IS NEAREST-AWAY-FROM-ZERO, or use COMPUTE ... ROUNDED, to have it rounded".to_string(),
                        )
                    } else {
                        (
                            format!("{}. COBOL Neo writes it with ROUNDED MODE IS NEAREST-AWAY-FROM-ZERO, which is what ROUNDED means, so the translation rounds where the original compiled by GnuCOBOL 3.2 does not", what),
                            "to have the statement written as it stands, use --keep-gnucobol-behaviour".to_string(),
                        )
                    };
                    let d = Diag {
                        line: s.line,
                        sev: Sev::Note,
                        code: GNUCOBOL,
                        msg,
                        fix,
                        file: None,
                        copied_at: None,
                    };
                    if !self.diags.contains(&d) {
                        self.diags.push(d);
                    }
                }
                // A section is performed whole, as it was written to be;
                // THRU takes whatever stands between two names.
                S::PerformPara(a, z, _) if self.p.thru(*a, *z).is_some() => {
                    let (a, b) = (
                        self.p.para_words(*a).join(" "),
                        self.p
                            .para_words(self.p.thru(*a, *z).expect("a THRU"))
                            .join(" "),
                    );
                    self.report(
                        2,
                        s.line,
                        format!("PERFORM {} THRU {}: what runs depends on the order of the paragraphs in between", a, b),
                        "PERFORM each paragraph by name, or move the statements into one paragraph and PERFORM that".to_string(),
                    );
                }
                _ => {}
            }
            let looped = matches!(s.kind, S::PerformInline(..)) as usize;
            self.loops += looped;
            for b in blocks(&s.kind) {
                self.syntactic_block(b);
            }
            self.loops -= looped;
        }
    }

    // ---- ranges ----

    /// What a numeric item can hold, counted in units of its last digit:
    /// PIC 9V99 runs from 0 to 999 hundredths. Ranges are kept in these
    /// units throughout.
    fn default_range(&self, id: ItemId) -> Option<(i64, i64)> {
        match self.p.items[id].kind {
            Kind::Num { digits, signed, .. } => {
                let hi = 10i64.pow(digits) - 1;
                Some((if signed { -hi } else { 0 }, hi))
            }
            _ => None,
        }
    }

    /// The same for an item with no fraction, where a unit is one.
    fn whole_range(&self, id: ItemId) -> Option<(i64, i64)> {
        match self.p.items[id].kind {
            Kind::Num { scale: 0, .. } => self.default_range(id),
            _ => None,
        }
    }

    fn scale_of(&self, id: ItemId) -> u32 {
        match self.p.items[id].kind {
            Kind::Num { scale, .. } => scale,
            _ => 0,
        }
    }

    /// A relation between an item and a constant, in the item's units.
    fn apply_dec(&self, st: &mut State, var: ItemId, op: RelOp, c: &Dec) {
        // The largest count of units not above the constant, and whether
        // the constant is a whole count.
        let (floor, cut) = c.to_scale(self.scale_of(var), crate::num::Round::TowardLesser);
        let floor = match floor.to_i64() {
            Some(f) => f,
            None => return,
        };
        match (op, cut) {
            (RelOp::Eq, true) => st.dead = true,
            (RelOp::Ne, true) => {}
            (RelOp::Lt, true) | (RelOp::Le, _) => self.apply(st, var, RelOp::Le, floor),
            (RelOp::Ge, true) | (RelOp::Gt, _) => self.apply(st, var, RelOp::Gt, floor),
            (op, false) => self.apply(st, var, op, floor),
        }
    }

    fn range(&self, st: &State, id: ItemId) -> Option<(i64, i64)> {
        st.ranges
            .get(&id)
            .copied()
            .or_else(|| self.default_range(id))
    }

    fn simple_var(&self, e: &Expr) -> Option<ItemId> {
        match e {
            Expr::Paren(e) => self.simple_var(e),
            Expr::Op(Operand::Ref(r))
                if r.subs.is_empty() && self.default_range(r.item).is_some() =>
            {
                Some(r.item)
            }
            _ => None,
        }
    }

    fn apply(&self, st: &mut State, var: ItemId, op: RelOp, c: i64) {
        let (mut lo, mut hi) = match self.range(st, var) {
            Some(r) => r,
            None => return,
        };
        match op {
            RelOp::Eq => {
                lo = lo.max(c);
                hi = hi.min(c);
            }
            RelOp::Ne => {
                if lo == c {
                    lo += 1;
                }
                if hi == c {
                    hi -= 1;
                }
            }
            RelOp::Lt => hi = hi.min(c.saturating_sub(1)),
            RelOp::Le => hi = hi.min(c),
            RelOp::Gt => lo = lo.max(c.saturating_add(1)),
            RelOp::Ge => lo = lo.max(c),
        }
        if lo > hi {
            st.dead = true;
        } else {
            st.ranges.insert(var, (lo, hi));
        }
    }

    /// What an item surely holds once a literal has been stored into it,
    /// as a key to compare: for an elementary item outside any table, and
    /// a literal of its own kind that fits it.
    fn value_key(&self, id: ItemId, o: &Operand) -> Option<String> {
        let it = &self.p.items[id];
        if !it.children.is_empty() || !self.p.dims(id).is_empty() {
            return None;
        }
        match (&it.kind, o) {
            (Kind::Alnum, Operand::Str(s)) if s.len() <= it.size => {
                // By the characters it stands for: X"4142" is "AB".
                let chars: String = s.bytes().iter().map(|b| *b as char).collect();
                Some(format!("S{}", chars.trim_end_matches(' ')))
            }
            (Kind::Num { digits, scale, .. }, Operand::Num(n))
                if n.text.bytes().all(|b| b.is_ascii_digit()) =>
            {
                let t = n.text.trim_start_matches('0');
                (t.len() as u32 <= digits - scale).then(|| format!("N{}", t))
            }
            // ZERO in a number and SPACE in characters are the literals 0
            // and " ".
            (Kind::Num { .. }, Operand::Fig(Fig::Zero)) => Some("N".to_string()),
            (Kind::Alnum, Operand::Fig(Fig::Space)) => Some("S".to_string()),
            _ => None,
        }
    }

    fn lit_key(&self, id: ItemId, l: &Lit) -> Option<String> {
        match lit_expr(l) {
            Expr::Op(o) => self.value_key(id, &o),
            _ => None,
        }
    }

    /// The one value a level-88 name stands for, as a key.
    fn name_key(&self, cid: usize, r: &Ref) -> Option<String> {
        match self.p.conds[cid].values.as_slice() {
            [(v, None)] if r.subs.is_empty() => self.lit_key(r.item, v),
            _ => None,
        }
    }

    /// A test has shown that the item holds the value, or does not. Where
    /// that goes against what was known, the test is what is followed.
    fn know(&self, st: &mut State, id: ItemId, key: String, equal: bool) {
        let next = match (st.known.get(&id), equal) {
            (_, true) => Known::is(key),
            (Some(Known::OneOf(s)), false) => {
                let mut s = s.clone();
                s.remove(&key);
                if s.is_empty() {
                    Known::NoneOf(BTreeSet::from([key]))
                } else {
                    Known::OneOf(s)
                }
            }
            (Some(Known::NoneOf(s)), false) => {
                let mut s = s.clone();
                if s.len() < KNOWN_MAX {
                    s.insert(key);
                }
                Known::NoneOf(s)
            }
            (None, false) => Known::NoneOf(BTreeSet::from([key])),
        };
        st.known.insert(id, next);
        self.apply_given(st, id);
    }

    /// The item is known to hold one of these values.
    fn know_among(&self, st: &mut State, id: ItemId, keys: BTreeSet<String>) {
        let next = match st.known.get(&id) {
            Some(Known::OneOf(s)) => {
                let both: BTreeSet<String> = s.intersection(&keys).cloned().collect();
                if both.is_empty() {
                    keys
                } else {
                    both
                }
            }
            Some(Known::NoneOf(s)) => {
                let left: BTreeSet<String> = keys.difference(s).cloned().collect();
                if left.is_empty() {
                    keys
                } else {
                    left
                }
            }
            None => keys,
        };
        if next.len() <= KNOWN_MAX {
            st.known.insert(id, Known::OneOf(next));
            self.apply_given(st, id);
        }
    }

    /// What the value of the item, as far as it is now known, tells of
    /// the rest.
    fn apply_given(&self, st: &mut State, id: ItemId) {
        let Some(k) = st.known.get(&id) else {
            return;
        };
        let mut more: Vec<Bits> = Vec::new();
        for ((_, eq, v), bits) in st
            .given
            .range((id, false, String::new())..)
            .take_while(|((x, _, _), _)| *x == id)
        {
            let so = if *eq {
                k.holds() == Some(v)
            } else {
                k.excludes(v)
            };
            if so {
                more.push(bits.clone());
            }
        }
        for b in more {
            st.assigned.or(&b);
        }
    }

    /// What a condition, true or false, says an item holds.
    fn refine_known(&self, st: &mut State, c: &Cond, truth: bool) {
        match c {
            Cond::Paren(c) => self.refine_known(st, c, truth),
            Cond::Not(c) => self.refine_known(st, c, !truth),
            Cond::And(a, b) if truth => {
                self.refine_known(st, a, true);
                self.refine_known(st, b, true);
            }
            Cond::Or(a, b) if !truth => {
                self.refine_known(st, a, false);
                self.refine_known(st, b, false);
            }
            Cond::Rel(l, op, r) if matches!(op, RelOp::Eq | RelOp::Ne) => {
                let pair = |x: &Expr, y: &Expr| match (strip_expr(x), strip_expr(y)) {
                    (Expr::Op(Operand::Ref(r)), Expr::Op(o)) if r.subs.is_empty() => {
                        self.value_key(r.item, o).map(|k| (r.item, k))
                    }
                    _ => None,
                };
                if let Some((id, key)) = pair(l, r).or_else(|| pair(r, l)) {
                    self.know(st, id, key, (*op == RelOp::Eq) == truth);
                }
            }
            Cond::Name(cid, r) => {
                if let Some(key) = self.name_key(*cid, r) {
                    self.know(st, r.item, key, truth);
                }
            }
            _ => {}
        }
    }

    /// A switch now known not to hold its end-of-file value: the READ it
    /// speaks for found a record, unless the status can tell of an error.
    fn switches(&self, st: &mut State) {
        // The file, the item of INTO, and whether the whole record is there
        // (or, of a file of records of varying length that may have
        // answered "04", as much as its length says).
        let found: Vec<(usize, Option<ItemId>, bool)> = st
            .switches
            .iter()
            .filter_map(|(x, (v, f, into))| {
                let differs = st.known.get(x).is_some_and(|k| k.excludes(v));
                let mask = match &self.p.files[*f].status {
                    Some(s) => *st.status.get(&s.item)?,
                    None => ANY & !ERR,
                };
                let whole = self.p.files[*f].varying.is_none() || mask & SHORT == 0;
                (differs && mask & ERR == 0).then_some((*f, *into, whole))
            })
            .collect();
        for (f, into, whole) in found {
            if whole {
                self.record_read(st, f);
            } else {
                self.record_found(st, f);
            }
            if let Some(i) = into {
                let it = &self.p.items[i];
                st.assigned.set_range(it.offset, it.total());
            }
        }
    }

    /// Narrow the state by a condition known to be true or false.
    fn refine(&self, st: &mut State, c: &Cond, truth: bool) {
        self.refine_ranges(st, c, truth);
        self.refine_known(st, c, truth);
        // What the condition says of a FILE STATUS item.
        let mut refs = Vec::new();
        cond_refs(c, &mut refs);
        let items: Vec<ItemId> = st
            .status
            .keys()
            .copied()
            .filter(|s| refs.iter().any(|r| r.item == *s))
            .collect();
        for s in items {
            let mut allowed = 0u8;
            for v in [OK, END, ERR, SHORT] {
                let (may_hold, may_fail) = self.status_cond(c, s, v);
                if (truth && may_hold) || (!truth && may_fail) {
                    allowed |= v;
                }
            }
            self.status_is(st, s, allowed);
        }
        self.switches(st);
    }

    /// The status item can only hold what `allowed` says. If that leaves
    /// "00" alone, the READ it speaks for found a record.
    fn status_is(&self, st: &mut State, s: ItemId, allowed: u8) {
        let mask = match st.status.get(&s) {
            Some(m) => m & allowed,
            None => return,
        };
        if mask == 0 {
            st.dead = true;
            return;
        }
        st.status.insert(s, mask);
        // "00" alone: the whole record. "00" or "04" (a file of records of
        // varying length): a record, as long as its length says.
        let found = if mask == OK {
            Some(true)
        } else if mask & !(OK | SHORT) == 0 {
            Some(false)
        } else {
            None
        };
        if let (Some(whole), Some(&(f, into))) = (found, st.reads.get(&s)) {
            if whole {
                self.record_read(st, f);
            } else {
                self.record_found(st, f);
            }
            if let Some(i) = into {
                let it = &self.p.items[i];
                st.assigned.set_range(it.offset, it.total());
            }
        }
    }

    /// A READ found a record, and the whole of it is there. Of a file of
    /// records of varying length that is the status "00": the record is
    /// as long as its description, and so is the length.
    fn record_read(&self, st: &mut State, f: usize) {
        for &r in &self.p.files[f].records {
            let it = &self.p.items[r];
            st.assigned.set_range(it.offset, it.total());
        }
        if let Some(v) = &self.p.files[f].varying {
            self.record_found(st, f);
            let size = self.p.files[f].rec_size as i64;
            st.ranges.insert(v.depending.item, (size, size));
        }
    }

    /// A READ of a file of records of varying length found a record (the
    /// status "00" or "04"): the record holds as many characters as the
    /// item says, and the item holds a value. Of any other file, the
    /// record is there.
    fn record_found(&self, st: &mut State, f: usize) {
        match &self.p.files[f].varying {
            Some(v) => {
                let it = &self.p.items[v.depending.item];
                st.assigned.set_range(it.offset, it.total());
                st.lengths.insert(f);
            }
            None => self.record_read(st, f),
        }
    }

    /// For a reference with no subscript that the bytes assigned do not
    /// cover: true where a READ of a file of records of varying length
    /// put those characters into its record. That is so of
    /// `record(1:item)`, the item being that of RECORD IS VARYING, and of
    /// characters within as many as the item is known to hold at least.
    fn read_by_length(&self, r: &Ref, span: (usize, usize), st: &State) -> bool {
        let (off, len) = span;
        for &f in &st.lengths {
            let fd = &self.p.files[f];
            let Some(v) = &fd.varying else { continue };
            let (rec, size) = (fd.offset, fd.rec_size);
            if off < rec || off + len > rec + size {
                continue;
            }
            if let Some(part) = r.part.as_deref() {
                let by_length = part.odo.is_none()
                    && self.p.items[part.base].offset == rec
                    && matches!(part.start, Sub::Lit(1))
                    && matches!(&part.len, Some(Sub::Var(x, k)) if x.item == v.depending.item && *k <= 0);
                if by_length {
                    return true;
                }
            }
            let least = self
                .range(st, v.depending.item)
                .map(|(lo, _)| lo)
                .unwrap_or(0)
                .clamp(0, size as i64) as usize;
            let known_to = rec + least;
            if off + len <= known_to {
                return true;
            }
            let from = off.max(known_to);
            if st.assigned.all(from, off + len - from) {
                return true;
            }
        }
        false
    }

    /// Which of "00", "10" and the rest a literal is.
    fn status_literal(e: &Expr) -> Option<u8> {
        match e {
            Expr::Paren(e) => Self::status_literal(e),
            Expr::Op(Operand::Str(t)) => Some(match t.bytes().as_slice() {
                b"00" => OK,
                b"10" => END,
                b"04" => SHORT,
                _ => ERR,
            }),
            Expr::Op(Operand::Num(n)) => Some(
                match n.val.to_scale(0, crate::num::Round::Truncation).0.to_i64() {
                    Some(0) => OK,
                    Some(10) => END,
                    Some(4) => SHORT,
                    _ => ERR,
                },
            ),
            _ => None,
        }
    }

    /// For the status item `s` holding a value of kind `v`: can the
    /// condition hold, and can it fail?
    fn status_cond(&self, c: &Cond, s: ItemId, v: u8) -> (bool, bool) {
        let is = |e: &Expr| matches!(strip_expr(e), Expr::Op(Operand::Ref(r)) if r.item == s && r.subs.is_empty());
        match c {
            Cond::Paren(c) => self.status_cond(c, s, v),
            Cond::Not(c) => {
                let (h, f) = self.status_cond(c, s, v);
                (f, h)
            }
            Cond::And(a, b) => {
                let ((ah, af), (bh, bf)) = (self.status_cond(a, s, v), self.status_cond(b, s, v));
                (ah && bh, af || bf)
            }
            Cond::Or(a, b) => {
                let ((ah, af), (bh, bf)) = (self.status_cond(a, s, v), self.status_cond(b, s, v));
                (ah || bh, af && bf)
            }
            Cond::Rel(l, op, r) if matches!(op, RelOp::Eq | RelOp::Ne) => {
                let lit = if is(l) {
                    Self::status_literal(r)
                } else if is(r) {
                    Self::status_literal(l)
                } else {
                    return (true, true);
                };
                let equal = match lit {
                    // One of the values that are not "00" or "10" against
                    // another of them: equal or not, it cannot be told.
                    Some(ERR) if v == ERR => return (true, true),
                    Some(m) => m == v,
                    None => return (true, true),
                };
                if *op == RelOp::Eq {
                    (equal, !equal)
                } else {
                    (!equal, equal)
                }
            }
            Cond::Name(cid, r) if r.item == s && r.subs.is_empty() => {
                let mut mask = 0u8;
                for (lo, hi) in &self.p.conds[*cid].values {
                    let e = match lo {
                        Lit::Num(n) => Expr::Op(Operand::Num(n.clone())),
                        Lit::Str(t) => Expr::Op(Operand::Str(t.clone())),
                        Lit::Fig(_) => return (true, true),
                    };
                    match (Self::status_literal(&e), hi) {
                        (Some(m), None) => mask |= m,
                        _ => return (true, true),
                    }
                }
                if v == ERR {
                    if mask & ERR != 0 {
                        (true, true)
                    } else {
                        (false, true)
                    }
                } else {
                    (mask & v != 0, mask & v == 0)
                }
            }
            _ => (true, true),
        }
    }

    fn refine_ranges(&self, st: &mut State, c: &Cond, truth: bool) {
        match c {
            Cond::Paren(c) => self.refine_ranges(st, c, truth),
            Cond::Not(c) => self.refine_ranges(st, c, !truth),
            Cond::And(a, b) if truth => {
                self.refine_ranges(st, a, true);
                self.refine_ranges(st, b, true);
            }
            Cond::Or(a, b) if !truth => {
                self.refine_ranges(st, a, false);
                self.refine_ranges(st, b, false);
            }
            Cond::Rel(l, op, r) => {
                let op = if truth { *op } else { op.negate() };
                if let (Some(v), Some(k)) = (self.simple_var(l), const_dec(r)) {
                    self.apply_dec(st, v, op, &k);
                } else if let (Some(k), Some(v)) = (const_dec(l), self.simple_var(r)) {
                    let flipped = match op {
                        RelOp::Lt => RelOp::Gt,
                        RelOp::Le => RelOp::Ge,
                        RelOp::Gt => RelOp::Lt,
                        RelOp::Ge => RelOp::Le,
                        o => o,
                    };
                    self.apply_dec(st, v, flipped, &k);
                }
            }
            // IS [NOT] POSITIVE / NEGATIVE / ZERO is a relation with zero.
            Cond::Sign(e, kind, not) => {
                if let Some(v) = self.simple_var(e) {
                    let op = match kind {
                        SignKind::Positive => RelOp::Gt,
                        SignKind::Negative => RelOp::Lt,
                        SignKind::Zero => RelOp::Eq,
                    };
                    let op = if truth != *not { op } else { op.negate() };
                    self.apply(st, v, op, 0);
                }
            }
            _ => {}
        }
    }

    fn add_discs(&self, st: &mut State, c: &Cond) {
        let mut refs = Vec::new();
        cond_refs(c, &mut refs);
        for r in refs {
            if self.is_disc[r.item] {
                st.disc.set(r.item, true);
            }
        }
    }

    fn mark_tested(&self, st: &mut State, c: &Cond) {
        let mut refs = Vec::new();
        cond_refs(c, &mut refs);
        for r in refs {
            st.unchecked.get_mut().remove(&r.item);
        }
    }

    // ---- reading and writing ----

    fn subscripts(&mut self, r: &Ref, st: &State, sid: usize, guardable: bool) {
        if r.subs.is_empty() {
            return;
        }
        let mut chain = self.p.ancestors(r.item);
        chain.reverse();
        chain.push(r.item);
        let tables: Vec<ItemId> = chain
            .into_iter()
            .filter(|&a| self.p.items[a].occurs.is_some())
            .collect();
        for (k, sub) in r.subs.iter().enumerate() {
            let table = tables[k];
            let n = self.p.items[table].occurs.expect("a table") as i64;
            let tname = self.name(table).to_string();
            match sub {
                Sub::Lit(v) => {
                    if *v < 1 || *v > n {
                        self.report(
                            7,
                            r.line,
                            format!(
                                "subscript {} is outside {} (OCCURS {}): 1 to {} are its elements",
                                v, tname, n, n
                            ),
                            format!("use a subscript from 1 to {}, or enlarge the table", n),
                        );
                    }
                }
                Sub::Var(v, off) => {
                    self.read(v, st, sid, guardable, Use::Source);
                    let shown = if *off == 0 {
                        v.text.clone()
                    } else {
                        format!(
                            "{} {} {}",
                            v.text,
                            if *off < 0 { "-" } else { "+" },
                            off.abs()
                        )
                    };
                    let (lo, hi) = match self.range(st, v.item) {
                        Some((lo, hi)) => (lo.saturating_add(*off), hi.saturating_add(*off)),
                        None => continue,
                    };
                    if lo >= 1 && hi <= n {
                        continue;
                    }
                    if hi < 1 || lo > n {
                        self.report(
                            7,
                            r.line,
                            format!("subscript {} is always outside {} (OCCURS {}): here it is {} to {}", shown, tname, n, lo, hi),
                            format!("keep {} within 1 to {}", shown, n),
                        );
                        // Reported, and stopped as well: at warn the program
                        // is translated, and must not run past its table.
                        if guardable {
                            let g = Guard {
                                var: (**v).clone(),
                                off: *off,
                                max: n as u32,
                                table: tname.clone(),
                                kind: GuardKind::Subscript,
                            };
                            let list = self.guards.entry(sid).or_default();
                            if !list.contains(&g) {
                                list.push(g);
                            }
                        }
                    } else if guardable {
                        let g = Guard {
                            var: (**v).clone(),
                            off: *off,
                            max: n as u32,
                            table: tname.clone(),
                            kind: GuardKind::Subscript,
                        };
                        let list = self.guards.entry(sid).or_default();
                        if !list.contains(&g) {
                            list.push(g);
                        }
                        self.note(
                            7,
                            r.line,
                            format!(
                                "subscript {} of {} is not known to be within 1 to {}; a check is generated before this statement",
                                shown, tname, n
                            ),
                        );
                    } else {
                        self.report(
                            7,
                            r.line,
                            format!(
                                "subscript {} of {} is not known to be within 1 to {}, and no check can be generated here: \
                                 this part of the condition is reached only after another part, or is tested again by a loop",
                                shown, tname, n
                            ),
                            format!("test {} first (for example IF {} >= 1 AND {} <= {}) so that its range is known here", v.text, v.text, v.text, n),
                        );
                    }
                }
            }
        }
    }

    /// For name(start:length) with an item in it: the items are read, and
    /// start and length must stay inside the item named (NEO7, as for a
    /// subscript). Gives the bytes they can reach at most, and those they
    /// take whatever the items hold (if any).
    #[allow(clippy::type_complexity)]
    fn part_bounds(
        &mut self,
        r: &Ref,
        st: &State,
        sid: usize,
        guardable: bool,
    ) -> Option<(usize, usize, Option<(usize, usize)>)> {
        let part = r.part.as_deref()?;
        if let Some(odo) = &part.odo {
            return self.odo_bounds(r, part, odo, st, sid, guardable);
        }
        let base = &self.p.items[part.base];
        let (size, bname) = (base.size as i64, base.name.clone());
        let base_off = base.offset;
        // What the start and the length can be, and whether that is known
        // from an item (so that a check could be generated for it).
        let range_of = |c: &mut Self, s: &Sub| -> (i64, i64) {
            match s {
                Sub::Lit(v) => (*v, *v),
                Sub::Var(v, off) => {
                    c.read(v, st, sid, guardable, Use::Source);
                    match c.range(st, v.item) {
                        Some((lo, hi)) => (lo.saturating_add(*off), hi.saturating_add(*off)),
                        None => (i64::MIN, i64::MAX),
                    }
                }
            }
        };
        let (s_lo, s_hi) = range_of(self, &part.start);
        let (l_lo, l_hi) = match &part.len {
            Some(l) => range_of(self, l),
            // To the last character.
            None => (1, 1),
        };
        let to_end = part.len.is_none();
        let sure = s_lo >= 1
            && l_lo >= 1
            && if to_end {
                s_hi <= size
            } else {
                s_hi.saturating_add(l_hi).saturating_sub(1) <= size
            };
        let never = s_hi < 1
            || s_lo > size
            || (!to_end && (l_hi < 1 || s_lo.saturating_add(l_lo).saturating_sub(1) > size));
        let shown = crate::emit::ref_text(r);
        let chars = format!("{} character{}", size, if size == 1 { "" } else { "s" });
        if !sure {
            if never {
                self.report(
                    7,
                    r.line,
                    format!("{} is always outside {}, which has {}", shown, bname, chars),
                    format!(
                        "keep the start and the length within the {} of {}",
                        chars, bname
                    ),
                );
            }
            if guardable {
                // The start within the item, and the length within what
                // is left of it from the start.
                let mut gs = Vec::new();
                if let Sub::Var(v, off) = &part.start {
                    let max = match &part.len {
                        Some(Sub::Lit(l)) => size - l + 1,
                        _ => size,
                    };
                    if !(s_lo >= 1 && s_hi <= max) {
                        gs.push(Guard {
                            var: (**v).clone(),
                            off: *off,
                            max: max as u32,
                            table: bname.clone(),
                            kind: GuardKind::Start,
                        });
                    }
                }
                if let Some(Sub::Var(v, off)) = &part.len {
                    let (max, with) = match &part.start {
                        Sub::Lit(s) => (size - s + 1, None),
                        Sub::Var(sv, soff) => (size, Some(((**sv).clone(), *soff))),
                    };
                    gs.push(Guard {
                        var: (**v).clone(),
                        off: *off,
                        max: max as u32,
                        table: bname.clone(),
                        kind: GuardKind::Length(with),
                    });
                }
                let list = self.guards.entry(sid).or_default();
                for g in gs {
                    if !list.contains(&g) {
                        list.push(g);
                    }
                }
                if !never {
                    self.note(
                        7,
                        r.line,
                        format!(
                            "{} is not known to lie within the {} of {}; a check is generated before this statement",
                            shown, chars, bname
                        ),
                    );
                }
            } else if !never {
                self.report(
                    7,
                    r.line,
                    format!(
                        "{} is not known to lie within the {} of {}, and no check can be generated here: \
                         this part of the condition is reached only after another part, or is tested again by a loop",
                        shown, chars, bname
                    ),
                    "test the start and the length before this statement, or move the characters to an item of their own first".to_string(),
                );
            }
        }
        // What can be reached: from the least start to the greatest end,
        // inside the item (a check, or the finding, answers for the rest).
        let first = s_lo.clamp(1, size);
        let last = if to_end {
            size
        } else {
            s_hi.saturating_add(l_hi)
                .saturating_sub(1)
                .clamp(first, size)
        };
        let reach = (base_off + first as usize - 1, (last - first + 1) as usize);
        // What is taken whatever the items hold: with the start known,
        // as many characters as the length has at least.
        let always = if s_lo == s_hi && s_lo >= 1 && s_lo <= size {
            let n = if to_end {
                size - s_lo + 1
            } else {
                l_lo.min(size - s_lo + 1)
            };
            (n >= 1).then(|| (base_off + s_lo as usize - 1, n as usize))
        } else {
            None
        };
        Some((reach.0, reach.1, always))
    }

    /// For a group that holds a table of OCCURS DEPENDING ON: the object
    /// is read, and "must fall within the range integer-1 through
    /// integer-2" when the group is referred to (NEO7, as for a
    /// subscript). Gives the bytes of the group that can be reached at
    /// most, and those it has whatever the object holds.
    #[allow(clippy::type_complexity)]
    fn odo_bounds(
        &mut self,
        r: &Ref,
        part: &Part,
        odo: &Odo,
        st: &State,
        sid: usize,
        guardable: bool,
    ) -> Option<(usize, usize, Option<(usize, usize)>)> {
        let base = &self.p.items[part.base];
        let (base_off, size) = (base.offset, base.size);
        let Some(Sub::Var(object, before)) = &part.len else {
            return None;
        };
        let before = *before as usize;
        let table = self.p.items[odo.table].name.clone();
        self.read(object, st, sid, guardable, Use::Source);
        let (lo, hi) = self.range(st, object.item).unwrap_or((i64::MIN, i64::MAX));
        let (least, most) = (odo.min as i64, odo.max as i64);
        // (For the record of a file of records of varying length, a
        // length outside them is answered by the FILE STATUS.)
        let sure = (lo >= least && hi <= most) || !odo.checked;
        let never = hi < least || lo > most;
        if !sure {
            if never {
                self.report(
                    7,
                    r.line,
                    format!(
                        "{} is always outside {} to {}, the occurrences of {}: {} then has no length that COBOL defines",
                        object.text, least, most, table, r.text
                    ),
                    format!(
                        "give {} a value from {} to {} before this statement",
                        object.text, least, most
                    ),
                );
            }
            if guardable {
                let g = Guard {
                    var: (**object).clone(),
                    off: 0,
                    max: odo.max,
                    table: table.clone(),
                    kind: GuardKind::Occurrences(odo.min),
                };
                let list = self.guards.entry(sid).or_default();
                if !list.contains(&g) {
                    list.push(g);
                }
                if !never {
                    self.note(
                        7,
                        r.line,
                        format!(
                            "{} is not known to lie within {} to {}, the occurrences of {}, which give {} its length; a check is generated before this statement",
                            object.text, least, most, table, r.text
                        ),
                    );
                }
            } else if !never {
                self.report(
                    7,
                    r.line,
                    format!(
                        "{} is not known to lie within {} to {}, the occurrences of {}, which give {} its length, and no check can be generated here: \
                         this part of the condition is reached only after another part, or is tested again by a loop",
                        object.text, least, most, table, r.text
                    ),
                    format!("test {} before this statement", object.text),
                );
            }
        }
        // What can be reached: the group as long as the object can make
        // it. What it has whatever the object holds: what stands before
        // the table, and as many occurrences as there are at least.
        let longest = before + odo.each * hi.clamp(least, most) as usize;
        let shortest = before + odo.each * lo.clamp(least, most) as usize;
        let always = (shortest >= 1).then_some((base_off, shortest));
        Some((base_off, longest.min(size), always))
    }

    fn read(&mut self, r: &Ref, st: &State, sid: usize, guardable: bool, how: Use) {
        self.subscripts(r, st, sid, guardable);
        let reach = self.part_bounds(r, st, sid, guardable);
        let it = &self.p.items[r.item];
        // 5: read before any value.
        let key = esubs(r);
        let mut has_value = if let (Some((off, len, _)), true) = (reach, r.subs.is_empty()) {
            // Some characters of an item, how many not written out: all
            // that the start and the length can reach.
            st.assigned.all(off, len)
        } else if r.subs.is_empty() {
            st.assigned.all(it.offset, it.total())
        } else if key.iter().all(|k| matches!(k, ESub::Lit(_))) {
            // One element, named by literals. Outside the table is NEO7's.
            match self.cell(r.item, &key) {
                Some((off, len)) => st.assigned.all(off, len) || self.covered(st, r.item, &key),
                None => true,
            }
        } else {
            // Any element: all of them hold a value, or this very one was
            // stored through the same subscripts.
            self.cells(r.item)
                .iter()
                .all(|&(off, len)| st.assigned.all(off, len))
                || self.covered(st, r.item, &key)
        };
        if !has_value && r.subs.is_empty() && !st.lengths.is_empty() {
            let span = match reach {
                Some((off, len, _)) => (off, len),
                None => (it.offset, it.total()),
            };
            has_value = self.read_by_length(r, span, st);
        }
        if !has_value {
            let part = if it.children.is_empty() {
                String::new()
            } else {
                " (or a part of it)".to_string()
            };
            self.report(
                5,
                r.line,
                format!("{}{} is read here, but nothing has given it a value: it has no VALUE and no statement before this stores into it", r.text, part),
                format!("give {} a VALUE, or MOVE to it before this statement", r.text),
            );
        }
        // 6: a statement that reads a FILE STATUS item has looked at it.
        // Only what is read for sure counts: with a start, a length or a
        // subscript that is an item, the characters all of them take.
        if !st.unchecked.borrow().is_empty() {
            let seen = if r.part.is_some() {
                match (reach, r.subs.is_empty()) {
                    (Some((_, _, always)), true) => always,
                    _ => None,
                }
            } else if r.subs.is_empty() {
                Some((it.offset, it.total()))
            } else if key.iter().all(|k| matches!(k, ESub::Lit(_))) {
                self.cell(r.item, &key)
            } else {
                None
            };
            if let Some(seen) = seen {
                let p = self.p;
                st.unchecked
                    .borrow_mut()
                    .retain(|s, _| !overlap(seen, p.span(*s)));
            }
        }
        // 3: an UNTRUSTED record, not yet through VALIDATE.
        let root = self.p.root(r.item);
        let used = how == Use::Source || (how == Use::Compare && self.p.items[r.item].is_num());
        // Some characters of an item are as validated as the item is.
        let whole = self.p.view_base(r.item).unwrap_or(r.item);
        if used && self.p.items[root].untrusted && !st.validated.get(whole) {
            let rn = self.name(root).to_string();
            self.report(
                3,
                r.line,
                format!("{} belongs to the UNTRUSTED record {} and is used here before VALIDATE has passed it", r.text, rn),
                format!("VALIDATE {} first, and use {} only under NOT INVALID (or after an INVALID branch that leaves)", rn, r.text),
            );
        }
        // 4: one view of a discriminated REDEFINES.
        if let Some(d) = self.view_disc[r.item] {
            if !st.disc.get(d) {
                let dn = self.name(d).to_string();
                self.report(
                    4,
                    r.line,
                    format!("{} is one view of storage discriminated by {}, and is read here outside any branch that tests {}", r.text, dn, dn),
                    format!("read {} inside IF or EVALUATE on {}", r.text, dn),
                );
            }
        }
    }

    /// A read that a run may not come to (the BY of a loop that does not
    /// go round, an item after the one VALIDATE stops at): it is checked
    /// as a read, and it is not a look at a FILE STATUS.
    fn no_look<T>(&mut self, st: &State, read: impl FnOnce(&mut Self) -> T) -> T {
        let kept = st.unchecked.borrow().clone();
        let out = read(self);
        *st.unchecked.borrow_mut() = kept;
        out
    }

    fn read_operand(&mut self, o: &Operand, st: &State, sid: usize, guardable: bool, how: Use) {
        if let Operand::Ref(r) = o {
            self.read(r, st, sid, guardable, how);
        }
    }

    fn read_expr(&mut self, e: &Expr, st: &State, sid: usize, guardable: bool, how: Use) {
        match e {
            Expr::Op(o) => self.read_operand(o, st, sid, guardable, how),
            Expr::Neg(e) | Expr::Paren(e) => self.read_expr(e, st, sid, guardable, how),
            Expr::Bin(a, _, b) => {
                self.read_expr(a, st, sid, guardable, how);
                self.read_expr(b, st, sid, guardable, how);
            }
            Expr::Mod(a, b) => {
                // The arguments are used as numbers, wherever it stands.
                self.read_expr(a, st, sid, guardable, Use::Source);
                self.read_expr(b, st, sid, guardable, Use::Source);
                // "argument-2 ... Must not be zero."
                let zero = match self.expr_iv(b, st) {
                    Some(d) => d.lo.is_zero() || d.hi.is_zero() || d.lo.is_neg() != d.hi.is_neg(),
                    None => true,
                };
                if zero {
                    let (line, name) = match strip_expr(b) {
                        Expr::Op(Operand::Ref(r)) => (r.line, r.text.clone()),
                        _ => (0, "the second argument".to_string()),
                    };
                    self.report(
                        1,
                        line,
                        format!(
                            "{} can be zero here, as the second argument of FUNCTION MOD, which must not be zero: what the function then gives is not defined, and nothing says so",
                            name
                        ),
                        format!("test {} before this statement", name),
                    );
                }
            }
        }
    }

    fn eval_cond(&mut self, c: &Cond, st: &State, sid: usize, guardable: bool) {
        match c {
            Cond::Rel(l, _, r) => {
                self.read_expr(l, st, sid, guardable, Use::Compare);
                self.read_expr(r, st, sid, guardable, Use::Compare);
            }
            Cond::Numeric(r, _) => self.read(r, st, sid, guardable, Use::Other),
            Cond::Name(_, r) => self.read(r, st, sid, guardable, Use::Compare),
            Cond::Sign(e, _, _) => self.read_expr(e, st, sid, guardable, Use::Compare),
            Cond::Not(c) | Cond::Paren(c) => self.eval_cond(c, st, sid, guardable),
            Cond::And(a, b) | Cond::Or(a, b) => {
                self.eval_cond(a, st, sid, guardable);
                // The right side is reached only when the left leaves it open.
                let mut s2 = st.clone();
                self.refine(&mut s2, a, matches!(c, Cond::And(..)));
                self.add_discs(&mut s2, a);
                if !s2.dead {
                    self.eval_cond(b, &s2, sid, false);
                }
            }
        }
    }

    /// The place of one element named by literal subscripts, if inside
    /// the table.
    fn cell(&self, id: ItemId, key: &[ESub]) -> Option<(usize, usize)> {
        let it = &self.p.items[id];
        let mut off = it.offset;
        for (k, (n, size)) in key.iter().zip(self.p.dims(id)) {
            match k {
                ESub::Lit(v) if *v >= 1 && *v <= n as i64 => off += (*v as usize - 1) * size,
                _ => return None,
            }
        }
        Some((off, it.size))
    }

    /// True when the element of `id` at these subscripts was stored through
    /// the same subscripts: itself, a group around it, or all its parts.
    fn covered(&self, st: &State, id: ItemId, key: &[ESub]) -> bool {
        let mut chain = vec![id];
        chain.extend(self.p.ancestors(id));
        for a in chain {
            let n = self.p.dims(a).len();
            if n == 0 || n > key.len() {
                continue;
            }
            let hit = st.elems.iter().any(|(i, k)| {
                *i == a && k.len() == n && k.iter().zip(key).all(|(x, y)| *x == ESub::All || x == y)
            });
            if hit {
                return true;
            }
        }
        let kids: Vec<ItemId> = self.p.items[id].children.clone();
        !kids.is_empty()
            && kids.iter().all(|&c| {
                let it = &self.p.items[c];
                it.occurs.is_none()
                    && it.redefines.is_none()
                    && (self.covered(st, c, key)
                        || self
                            .cells(c)
                            .iter()
                            .all(|&(off, len)| st.assigned.all(off, len)))
            })
    }

    /// The effects of storing into an item.
    fn store(&mut self, r: &Ref, st: &mut State, sid: usize) {
        self.subscripts(r, st, sid, true);
        if r.part.is_some() {
            // Some characters of an item, how many not written out: what
            // was known of the item is known no longer, and only the
            // characters that are stored whatever the items hold count as
            // set.
            let reach = self.part_bounds(r, st, sid, true);
            self.forget(r.item, st);
            if let (Some((_, _, Some((off, len)))), true) = (reach, r.subs.is_empty()) {
                st.assigned.set_range(off, len);
            }
            return;
        }
        if r.subs.is_empty() {
            self.store_item(r.item, false, st);
            return;
        }
        // An element of a table. Named by literals, that element holds a
        // value from here on. Named through an item, which element it is
        // is not known: only "the one at these subscripts" is recorded.
        self.forget(r.item, st);
        let key = esubs(r);
        if key.iter().all(|k| matches!(k, ESub::Lit(_))) {
            if let Some((off, len)) = self.cell(r.item, &key) {
                st.assigned.set_range(off, len);
            }
        } else {
            st.elems.insert((r.item, key));
        }
    }

    /// A whole item (every occurrence of it) is stored into.
    fn store_item(&mut self, id: ItemId, _subscripted: bool, st: &mut State) {
        let it = &self.p.items[id];
        st.assigned.set_range(it.offset, it.total());
        self.forget(id, st);
    }

    /// What is no longer known once an item has been stored into.
    fn forget(&mut self, id: ItemId, st: &mut State) {
        let span = self.p.span(id);
        let p = self.p;
        st.ranges.retain(|k, _| !overlap(p.span(*k), span));
        st.status.retain(|k, _| !overlap(p.span(*k), span));
        st.reads.retain(|k, _| !overlap(p.span(*k), span));
        st.known.retain(|k, _| !overlap(p.span(*k), span));
        st.given.retain(|(k, _, _), _| !overlap(p.span(*k), span));
        st.switches.retain(|k, _| !overlap(p.span(*k), span));
        // The item of RECORD IS VARYING given another value: it no longer
        // says how much of the record a READ put there, and what a READ
        // of the file found is not known by its status or a switch.
        let says = |f: usize| {
            p.files[f]
                .varying
                .as_ref()
                .is_some_and(|v| overlap(p.span(v.depending.item), span))
        };
        st.lengths.retain(|f| !says(*f));
        st.reads.retain(|_, (f, _)| !says(*f));
        st.switches.retain(|_, (_, f, _)| !says(*f));
        st.elems.retain(|(_, subs)| {
            !subs
                .iter()
                .any(|s| matches!(s, ESub::Var(v, _) if overlap(p.span(*v), span)))
        });
        for o in 0..p.items.len() {
            if (st.validated.get(o) || st.disc.get(o)) && overlap(p.span(o), span) {
                st.validated.set(o, false);
                st.disc.set(o, false);
            }
        }
    }

    /// For a loop that goes through 1 to n, one at a time, and leaves its
    /// counter alone: the counter and n.
    fn full_count(&self, ctl: &PerfCtl, body: &Body) -> Option<(ItemId, i64)> {
        let (var, from, by, until, test_after) = match ctl {
            PerfCtl::Varying {
                var,
                from,
                by,
                until,
                test_after,
            } => (var, from, by, until, *test_after),
            _ => return None,
        };
        if test_after || !var.subs.is_empty() || self.whole_range(var.item).is_none() {
            return None;
        }
        let stmts = self.body_stmts(body)?;
        if self.assigns(stmts, var.item, &mut Vec::new()) {
            return None;
        }
        let (a, b) = (operand_int(from)?, operand_int(by)?);
        let (l, op, r) = match strip(until) {
            Cond::Rel(l, op, r) => (l, *op, r),
            _ => return None,
        };
        if self.simple_var(l) != Some(var.item) {
            return None;
        }
        let k = const_int(r)?;
        match (a, b, op) {
            // FROM 1 BY 1 UNTIL v > n (or >= n + 1, or = n + 1).
            (1, 1, RelOp::Gt) if k >= 1 => Some((var.item, k)),
            (1, 1, RelOp::Ge) | (1, 1, RelOp::Eq) if k >= 2 => Some((var.item, k - 1)),
            // FROM n BY -1 UNTIL v < 1 (or <= 0, or = 0).
            (n, -1, RelOp::Lt) if k == 1 && n >= 1 => Some((var.item, n)),
            (n, -1, RelOp::Le) | (n, -1, RelOp::Eq) if k == 0 && n >= 1 => Some((var.item, n)),
            _ => None,
        }
    }

    fn body_stmts(&self, body: &Body<'a>) -> Option<&'a [Stmt]> {
        match body {
            Body::Inline(b) => Some(b),
            // One paragraph; or several of which one has statements, as
            // a section whose header has none and that holds one paragraph.
            Body::Paras(a, z) => {
                let mut full = (*a..=*z).filter(|&q| !self.p.paras[q].stmts.is_empty());
                match (full.next(), full.next()) {
                    (None, _) => Some(&self.p.paras[*a].stmts),
                    (Some(q), None) => Some(&self.p.paras[q].stmts),
                    _ => None,
                }
            }
        }
    }

    /// The table elements a loop body stores into every time round, with
    /// the dimensions its loops go through in full marked as such. Only
    /// statements that are sure to run count: those directly in the body,
    /// not under a condition, and before anything that leaves.
    fn fills(
        &self,
        stmts: &'a [Stmt],
        vars: &mut Vec<(ItemId, i64)>,
        seen: &mut Vec<usize>,
        out: &mut Vec<Elem>,
    ) {
        for s in stmts {
            let mut stored: Vec<&Ref> = Vec::new();
            match &s.kind {
                S::Move(_, dst) => stored.extend(dst.iter().map(|(r, _)| r)),
                // Arithmetic stores every time round only if nothing can
                // keep it from storing: no ON SIZE ERROR, no divisor that
                // may be zero (the statement then stores nothing), no
                // rounding that is PROHIBITED.
                S::Compute {
                    targets,
                    expr,
                    on_error: None,
                    ..
                } if !may_divide_by_zero(expr) && !prohibited(targets) => {
                    stored.extend(targets.iter().map(|t| &t.r))
                }
                S::Arith(a)
                    if a.on_error.is_none()
                        && !prohibited(&a.targets)
                        && !divisor_may_be_zero(a) =>
                {
                    stored.extend(a.targets.iter().map(|t| &t.r))
                }
                S::SetTrue(l) => stored.extend(l.iter().map(|(_, r)| r)),
                S::PerformInline(b, ctl) => {
                    self.fills_inner(&Body::Inline(b), ctl, vars, seen, out)
                }
                S::PerformPara(a, z, ctl) => {
                    if !seen.contains(a) {
                        seen.push(*a);
                        self.fills_inner(&Body::Paras(*a, z.unwrap_or(*a)), ctl, vars, seen, out);
                        seen.pop();
                    }
                }
                S::GoTo(_) | S::ExitTo(..) | S::NextSentence | S::StopRun | S::Goback => return,
                _ => {}
            }
            for r in stored {
                if r.subs.is_empty() {
                    continue;
                }
                let dims = self.p.dims(r.item);
                let key: Vec<ESub> = r
                    .subs
                    .iter()
                    .zip(&dims)
                    .map(|(sub, (n, _))| match sub {
                        Sub::Lit(k) => ESub::Lit(*k),
                        Sub::Var(v, 0)
                            if vars.iter().any(|(w, c)| *w == v.item && *c >= *n as i64) =>
                        {
                            ESub::All
                        }
                        Sub::Var(v, off) => ESub::Var(v.item, *off),
                    })
                    .collect();
                out.push((r.item, key));
            }
        }
    }

    fn fills_inner(
        &self,
        body: &Body<'a>,
        ctl: &PerfCtl,
        vars: &mut Vec<(ItemId, i64)>,
        seen: &mut Vec<usize>,
        out: &mut Vec<Elem>,
    ) {
        let stmts = match self.body_stmts(body) {
            Some(s) => s,
            None => return,
        };
        match ctl {
            PerfCtl::Once => self.fills(stmts, vars, seen, out),
            _ => {
                if let Some(full) = self.full_count(ctl, body) {
                    vars.push(full);
                    self.fills(stmts, vars, seen, out);
                    vars.pop();
                }
            }
        }
    }

    /// At the end of a loop that goes through a table in full: what it has
    /// stored into every time round now holds a value.
    fn filled(&self, ctl: &PerfCtl, body: &Body<'a>, st: &mut State) {
        let (full, stmts) = match (self.full_count(ctl, body), self.body_stmts(body)) {
            (Some(f), Some(s)) => (f, s),
            _ => return,
        };
        let mut found = Vec::new();
        self.fills(stmts, &mut vec![full], &mut Vec::new(), &mut found);
        for (id, key) in found {
            // A subscript the body itself changes says nothing afterwards.
            let stale = key.iter().any(|k| match k {
                ESub::Var(v, _) => self.assigns(stmts, *v, &mut Vec::new()),
                _ => false,
            });
            if stale {
                continue;
            }
            if key.iter().any(|k| matches!(k, ESub::Var(..))) {
                st.elems.insert((id, key));
                continue;
            }
            let it = &self.p.items[id];
            let mut offs = vec![it.offset];
            let mut inside = true;
            for (k, (n, size)) in key.iter().zip(self.p.dims(id)) {
                let idx: Vec<usize> = match k {
                    ESub::All => (0..n as usize).collect(),
                    ESub::Lit(v) if *v >= 1 && *v <= n as i64 => vec![*v as usize - 1],
                    _ => {
                        inside = false;
                        break;
                    }
                };
                offs = offs
                    .iter()
                    .flat_map(|o| idx.iter().map(move |i| o + i * size))
                    .collect();
            }
            if inside {
                for o in offs {
                    st.assigned.set_range(o, it.size);
                }
            }
        }
    }

    // ---- 1 and 8: what a store loses ----

    fn operand_iv(&self, o: &Operand, st: &State) -> Option<Iv> {
        match o {
            Operand::Num(n) => {
                let mut scale = n.val.scale;
                let digits = n.val.v.digits();
                for ch in digits.bytes().rev() {
                    if scale > 0 && ch == b'0' {
                        scale -= 1;
                    } else {
                        break;
                    }
                }
                Some(Iv {
                    lo: n.val.clone(),
                    hi: n.val.clone(),
                    scale,
                    inexact: false,
                })
            }
            Operand::Fig(Fig::Zero) => Some(Iv {
                lo: Dec::zero(),
                hi: Dec::zero(),
                scale: 0,
                inexact: false,
            }),
            Operand::Ref(r) => match self.p.items[r.item].kind {
                Kind::Num {
                    digits,
                    scale,
                    signed,
                } => {
                    if r.subs.is_empty() {
                        if let Some((lo, hi)) = self.range(st, r.item) {
                            return Some(Iv {
                                lo: Dec {
                                    v: BigInt::from_i64(lo),
                                    scale,
                                },
                                hi: Dec {
                                    v: BigInt::from_i64(hi),
                                    scale,
                                },
                                scale,
                                inexact: false,
                            });
                        }
                    }
                    let hi = Dec {
                        v: BigInt::pow10(digits).sub(&BigInt::from_i64(1)),
                        scale,
                    };
                    let lo = if signed { hi.neg() } else { Dec::zero() };
                    Some(Iv {
                        lo,
                        hi,
                        scale,
                        inexact: false,
                    })
                }
                _ => None,
            },
            _ => None,
        }
    }

    fn expr_iv(&self, e: &Expr, st: &State) -> Option<Iv> {
        match e {
            Expr::Op(o) => self.operand_iv(o, st),
            Expr::Paren(e) => self.expr_iv(e, st),
            Expr::Neg(e) => {
                let a = self.expr_iv(e, st)?;
                Some(Iv {
                    lo: a.hi.neg(),
                    hi: a.lo.neg(),
                    ..a
                })
            }
            Expr::Bin(a, op, b) => {
                let (a, b) = (self.expr_iv(a, st)?, self.expr_iv(b, st)?);
                Some(combine(&a, *op, &b))
            }
            // Between zero and the second argument, short of it: so far
            // from zero at most, on either side.
            Expr::Mod(_, b) => {
                let b = self.expr_iv(b, st)?;
                let far = if b.lo.abs().sub(&b.hi.abs()).is_neg() {
                    b.hi.abs()
                } else {
                    b.lo.abs()
                };
                let far = far.sub(&Dec::from_i64(1));
                let far = if far.is_neg() { Dec::zero() } else { far };
                Some(Iv {
                    lo: if b.lo.is_neg() {
                        far.neg()
                    } else {
                        Dec::zero()
                    },
                    hi: if b.hi.is_neg() || b.hi.is_zero() {
                        Dec::zero()
                    } else {
                        far
                    },
                    scale: 0,
                    inexact: false,
                })
            }
        }
    }

    /// The range a whole-number item is known to have after a value in
    /// `iv` is stored into it whole: none if anything could be cut off.
    fn kept_range(&self, iv: Option<&Iv>, t: &Ref) -> Option<(i64, i64)> {
        let (iv, (lo, hi)) = (iv?, self.default_range(t.item)?);
        let scale = self.scale_of(t.item);
        if iv.scale > scale || iv.inexact || !t.subs.is_empty() {
            return None;
        }
        let whole = |d: &Dec| d.to_scale(scale, crate::num::Round::Truncation).0.to_i64();
        match (whole(&iv.lo), whole(&iv.hi)) {
            (Some(a), Some(b)) if a >= lo && b <= hi => Some((a, b)),
            _ => None,
        }
    }

    /// Report what storing `iv` into `t` can lose. `how` names the statement.
    #[allow(clippy::too_many_arguments)]
    fn check_store(
        &mut self,
        iv: &Iv,
        t: &Ref,
        line: Line,
        rounded: bool,
        truncated: bool,
        size_error: Option<bool>,
        what: &str,
    ) {
        // A numeric item, or a numeric-edited one: what its PICTURE has
        // no place for is dropped the same way.
        let (digits, scale, signed) = match self.p.items[t.item].shape() {
            Some(shape) => shape,
            None => return,
        };
        let edited = self.p.items[t.item].is_edited();
        let tn = t.text.clone();
        let pic = self.pic(t.item);
        let frac_loss = iv.inexact || iv.scale > scale;
        if truncated {
            // Digits dropped on purpose. Of an edited item what is left is
            // then edited; GnuCOBOL 3.2 edits some such items by the digits
            // it dropped, and nothing else says so here.
            if let Some(edit) = self.p.items[t.item].edit.as_deref() {
                let limit = pow10(digits - scale);
                let over = iv.hi.cmp(&limit) != Ordering::Less
                    || iv.lo.cmp(&limit.neg()) != Ordering::Greater;
                let gives_way = edit
                    .syms
                    .iter()
                    .any(|s| matches!(s, crate::edit::Sym::Supp | crate::edit::Sym::Float));
                if (over || frac_loss) && (gives_way || edit.signed) {
                    let d = Diag {
                        line,
                        sev: Sev::Note,
                        code: GNUCOBOL,
                        msg: format!(
                            "{} ({}) is given {} cut to its digit positions, as TRUNCATED says. What is left is then edited: zeros in front are left out, and a number of which no digit is left is zero. GnuCOBOL 3.2 edits some such items by the digits it dropped: under it the translation can show a zero in front, or a sign, where there is none (-Z999 given 90521 shows 0521, and 999- given -0.5 shows 000-)",
                            tn, pic, what
                        ),
                        fix: String::new(),
                        file: None,
                        copied_at: None,
                    };
                    if !self.diags.contains(&d) {
                        self.diags.push(d);
                    }
                }
            }
            return;
        }
        if frac_loss && !rounded {
            let have = if iv.inexact {
                "a quotient with any number of fraction digits".to_string()
            } else {
                format!(
                    "{} fraction digit{}",
                    iv.scale,
                    if iv.scale == 1 { "" } else { "s" }
                )
            };
            let fix = if size_error.is_some() {
                format!("give {} more fraction digits, or write ROUNDED after {} (with MODE IS ... if the default is not wanted), or TRUNCATED to cut them off on purpose", tn, tn)
            } else {
                format!("give {} more fraction digits, or write TRUNCATED after {} to cut them off on purpose (to round, use COMPUTE {} ROUNDED = ...)", tn, tn, tn)
            };
            self.report(
                1,
                line,
                format!(
                    "{} can produce {}, but {} ({}) keeps {}: the rest are cut off without notice",
                    what, have, tn, pic, scale
                ),
                fix,
            );
        }
        let limit = pow10(digits - scale);
        let (mut lo, mut hi) = (iv.lo.clone(), iv.hi.clone());
        if frac_loss && rounded {
            // Rounding can carry into the next digit.
            let ulp = Dec {
                v: BigInt::from_i64(1),
                scale,
            };
            hi = hi.add(&ulp);
            if lo.is_neg() {
                lo = lo.sub(&ulp);
            }
        }
        let over = hi.cmp(&limit) != Ordering::Less || lo.cmp(&limit.neg()) != Ordering::Greater;
        if over && size_error != Some(true) {
            let extreme = if hi.abs().cmp(&lo.abs()) == Ordering::Less {
                lo.clone()
            } else {
                hi.clone()
            };
            let (shown, _) = extreme.to_scale(
                extreme.scale.min(scale.max(iv.scale.min(4))),
                crate::num::Round::Truncation,
            );
            let shown = Dec {
                v: shown,
                scale: extreme.scale.min(scale.max(iv.scale.min(4))),
            }
            .text();
            let fix = if size_error.is_some() {
                format!("widen {}, or add ON SIZE ERROR, or write TRUNCATED after {} to drop the digits on purpose", tn, tn)
            } else {
                format!(
                    "widen {}, or write TRUNCATED after {} to drop the digits on purpose",
                    tn, tn
                )
            };
            self.report(
                1,
                line,
                format!(
                    "{} can reach {}, but {} ({}) holds {} integer digit{}: the high-order digits are dropped without notice",
                    what,
                    shown,
                    tn,
                    pic,
                    digits - scale,
                    if digits - scale == 1 { "" } else { "s" }
                ),
                fix,
            );
        }
        if !signed && lo.is_neg() {
            let (how, fix) = if edited {
                (
                    "shows no sign",
                    format!("give the PICTURE of {} a sign (+, -, CR or DB), or write TRUNCATED after {} to drop the sign on purpose", tn, tn),
                )
            } else {
                (
                    "is unsigned",
                    format!("declare {} with S, or write TRUNCATED after {} to drop the sign on purpose", tn, tn),
                )
            };
            self.report(
                1,
                line,
                format!(
                    "{} can be negative, but {} ({}) {}: the sign is dropped without notice",
                    what, tn, pic, how
                ),
                fix,
            );
        }
    }

    fn check_move_types(&mut self, src: &Operand, dst: &Ref) {
        // The first 16 characters of FUNCTION CURRENT-DATE are digits: the
        // date and the time. Only the sign of the last five is not.
        if let (Operand::Ref(r), Some(cd)) = (src, self.p.current_date) {
            let (it, base) = (&self.p.items[r.item], &self.p.items[cd]);
            if self.p.view_base(r.item) == Some(cd) && it.offset + it.size <= base.offset + 16 {
                return;
            }
        }
        let d = &self.p.items[dst.item];
        let dn = dst.text.clone();
        let src_kind: Option<(&Item, String)> = match src {
            Operand::Ref(r) => Some((&self.p.items[r.item], r.text.clone())),
            _ => None,
        };
        let src_pic = match src {
            Operand::Ref(r) => self.pic(r.item),
            _ => String::new(),
        };
        let (msg, fix): (String, String) = match (&d.kind, src, src_kind) {
            (Kind::Num { .. }, Operand::Ref(_), Some((s, sn))) if !s.is_num() => (
                format!(
                    "{} ({}) is moved to the numeric item {} ({}): its characters are taken for digits without being checked",
                    sn,
                    src_pic,
                    dn,
                    self.pic(dst.item)
                ),
                format!("test it first (IF {} IS NUMERIC), or describe the data as numeric where it is defined (REDEFINES with a 9 picture)", sn),
            ),
            (Kind::Num { .. }, Operand::Str(s), _) => (
                format!("the alphanumeric literal {} is moved to the numeric item {} ({})", s.shown(), dn, self.pic(dst.item)),
                "write a numeric literal (no quotation marks)".to_string(),
            ),
            (Kind::Num { .. }, Operand::Fig(f), _) if *f != Fig::Zero => (
                format!("{} is moved to the numeric item {} ({}): it is left holding characters that are not digits", fig_text(f), dn, self.pic(dst.item)),
                format!("MOVE ZERO TO {}, or keep such a marker in an alphanumeric item", dn),
            ),
            (Kind::Alnum, Operand::Ref(_), Some((s, sn))) | (Kind::Group, Operand::Ref(_), Some((s, sn))) if s.is_num() => {
                let (scale, signed) = match s.kind {
                    Kind::Num { scale, signed, .. } => (scale, signed),
                    _ => (0, false),
                };
                let mut how = Vec::new();
                if d.kind == Kind::Group {
                    how.push("its bytes are copied as they are stored, with no conversion");
                } else {
                    if scale > 0 {
                        how.push("the decimal point is lost");
                    }
                    if signed {
                        how.push("the sign is lost");
                    }
                    if s.usage == Usage::Comp3 {
                        how.push("the packed digits are converted to characters");
                    }
                    if s.usage == Usage::Binary {
                        how.push("the binary value is converted to characters");
                    }
                    if how.is_empty() {
                        how.push("the digits are copied as characters, left-justified");
                    }
                }
                (
                    format!(
                        "the numeric item {} is moved to the {} {}: {}",
                        sn,
                        if d.kind == Kind::Group { "group" } else { "alphanumeric item" },
                        dn,
                        how.join(", ")
                    ),
                    format!("move {} to a numeric item of the picture you mean, inside {} or redefining it", sn, dn),
                )
            }
            (Kind::Alnum, Operand::Num(n), _) | (Kind::Group, Operand::Num(n), _) => (
                format!("the numeric literal {} is moved to {}, which is not numeric", n.text, dn),
                format!("write it as an alphanumeric literal (\"{}\")", n.text),
            ),
            _ => return,
        };
        self.report(8, dst.line, msg, fix);
    }

    // ---- the walk ----

    fn run_from(&mut self, start: usize, mut st: State) {
        for q in start..self.p.paras.len() {
            st = self.walk_para(q, st);
            if st.dead {
                return;
            }
        }
        // Control ran off the end of the program.
        self.ran_off = true;
        let line = self
            .p
            .paras
            .last()
            .and_then(|p| p.stmts.last())
            .map(|s| s.line)
            .unwrap_or(self.p.proc_line);
        self.program_end(&st, line);
    }

    fn program_end(&mut self, st: &State, _line: Line) {
        let left: Vec<(ItemId, Line, String)> = st
            .unchecked
            .borrow()
            .iter()
            .flat_map(|(i, set)| set.iter().map(|(l, w)| (*i, *l, w.clone())))
            .collect();
        for (item, line, what) in left {
            let sn = self.name(item).to_string();
            self.report(
                6,
                line,
                format!(
                    "{}: the program can end without {} having been looked at",
                    what, sn
                ),
                format!(
                    "test {} after the statement (IF {} NOT = \"00\" ...)",
                    sn, sn
                ),
            );
        }
    }

    fn walk_para(&mut self, q: usize, mut st: State) -> State {
        let saved = self.cur_para;
        self.cur_para = q;
        let p = self.p;
        // A paragraph is sentences: after the period that ends one, what
        // NEXT SENTENCE sent on from inside it comes together with what
        // ran through.
        let first = self.sentence_ends.len();
        for s in &p.paras[q].stmts {
            if !st.dead {
                st = self.walk_stmt(s, st);
            }
            if s.period {
                for sent in self.sentence_ends.split_off(first) {
                    st = join(&st, &sent);
                }
            }
        }
        for sent in self.sentence_ends.split_off(first) {
            st = join(&st, &sent);
        }
        self.cur_para = saved;
        st
    }

    fn walk_block(&mut self, stmts: &[Stmt], mut st: State) -> State {
        for s in stmts {
            if st.dead {
                break;
            }
            st = self.walk_stmt(s, st);
        }
        st
    }

    /// Walk what the main walk did not reach.
    fn sweep(&mut self, stmts: &[Stmt], top: &State) {
        for s in stmts {
            if !self.reached[s.id] {
                let sent = self.sentence_ends.len();
                self.walk_stmt(s, top.clone());
                // A NEXT SENTENCE met here goes nowhere that is walked.
                self.sentence_ends.truncate(sent);
            }
            for b in blocks(&s.kind) {
                self.sweep(b, top);
            }
        }
    }

    /// Paragraphs `a` to `z` in order, and again from wherever a GO TO
    /// inside them leads, until control comes out at the end of `z`.
    fn walk_range(&mut self, a: usize, z: usize, st: State) -> State {
        self.frames.push((a, z, Jumps::default()));
        let mut exit = State {
            dead: true,
            ..st.clone()
        };
        let mut start = Some((a, st));
        while let Some((from, mut st)) = start.take() {
            for q in from..=z {
                st = self.walk_para(q, st);
                if st.dead {
                    break;
                }
            }
            exit = join(&exit, &st);
            let frame = &mut self.frames.last_mut().expect("pushed above").2;
            if let Some(t) = frame.work.pop() {
                start = Some((t, frame.entry[&t].clone()));
            }
        }
        self.frames.pop();
        exit
    }

    fn run_body(&mut self, b: &Body, st: State) -> State {
        match b {
            Body::Inline(stmts) => self.walk_block(stmts, st),
            Body::Paras(a, z) => {
                if self.stack.contains(a) {
                    return st;
                }
                self.stack.push(*a);
                let out = self.walk_range(*a, *z, st);
                self.stack.pop();
                out
            }
        }
    }

    /// Control goes to paragraph `t`: inside the innermost PERFORM whose
    /// paragraphs hold it, or else onward through the program.
    fn jump(&mut self, t: usize, st: &State) {
        for (a, z, jumps) in self.frames.iter_mut().rev() {
            if *a <= t && t <= *z {
                jumps.add(t, st);
                return;
            }
        }
        self.jumps.add(t, st);
    }

    /// After a WRITE, REWRITE or DELETE: the statements of INVALID KEY run
    /// with the status an error, those of NOT INVALID KEY with it "00".
    fn keyed(
        &mut self,
        f: usize,
        st: State,
        invalid: &Option<Vec<Stmt>>,
        not_invalid: &Option<Vec<Stmt>>,
    ) -> State {
        if invalid.is_none() && not_invalid.is_none() {
            return st;
        }
        let status = self.p.files[f].status.as_ref().map(|r| r.item);
        let mut done = st.clone();
        let mut failed = st;
        if let Some(si) = status {
            done.status.insert(si, OK);
            failed.status.insert(si, ERR);
        }
        let done = self.branch(not_invalid, &done);
        let failed = match invalid {
            Some(b) => self.walk_block(b, failed),
            None if status.is_some() => failed,
            // No INVALID KEY and no FILE STATUS: the run stops there.
            None => State {
                dead: true,
                ..failed
            },
        };
        join(&failed, &done)
    }

    fn io(&mut self, f: usize, line: Line, what: String, st: &mut State) {
        self.io_sets(f, line, what, st, OK | ERR)
    }

    /// An I/O statement on a file: its FILE STATUS item is set, to one of
    /// the kinds of value in `can_be`.
    fn io_sets(&mut self, f: usize, line: Line, what: String, st: &mut State, can_be: u8) {
        // What a switch said of a READ of this file, or of a file with the
        // same status item, it says no longer.
        let p = self.p;
        let status_of = |f: usize| p.files[f].status.as_ref().map(|s| s.item);
        st.switches
            .retain(|_, v| v.1 != f && (status_of(f).is_none() || status_of(v.1) != status_of(f)));
        let status = match &self.p.files[f].status {
            Some(s) => s.item,
            None => return,
        };
        for (l0, w0) in st.unchecked.get_mut().remove(&status).unwrap_or_default() {
            let sn = self.name(status).to_string();
            self.report(
                6,
                l0,
                format!(
                    "{}: {} is not looked at before {} at line {} sets it again",
                    w0,
                    sn,
                    what,
                    self.p.sources.show(line)
                ),
                format!(
                    "test {} after the statement (IF {} NOT = \"00\" ...)",
                    sn, sn
                ),
            );
        }
        self.store_item(status, false, st);
        st.status.insert(status, can_be);
        st.unchecked
            .get_mut()
            .insert(status, BTreeSet::from([(line, what)]));
    }

    fn walk_loop(&mut self, s: &Stmt, ctl: &PerfCtl, body: &Body, mut st: State) -> State {
        let sid = s.id;
        let (cond, test_after) = match ctl {
            PerfCtl::Once => return self.run_body(body, st),
            PerfCtl::Times(n) => {
                self.read_operand(n, &st, sid, true, Use::Other);
                (None, false)
            }
            PerfCtl::Until(c, after) => (Some(c), *after),
            PerfCtl::Varying {
                until, test_after, ..
            } => (Some(until), *test_after),
        };
        // For VARYING: the bound the start value gives the loop variable.
        let mut bound: Option<(ItemId, i64, bool)> = None;
        if let PerfCtl::Varying { var, from, by, .. } = ctl {
            self.read_operand(from, &st, sid, true, Use::Source);
            self.no_look(&st, |c| c.read_operand(by, &st, sid, true, Use::Source));
            if let Some(iv) = self.operand_iv(from, &st) {
                self.check_store(
                    &iv,
                    var,
                    s.line,
                    false,
                    false,
                    None,
                    &format!("the FROM value of PERFORM VARYING {}", var.text),
                );
            }
            self.store(var, &mut st, sid);
            let kept = match body {
                Body::Inline(b) => !self.assigns(b, var.item, &mut Vec::new()),
                Body::Paras(a, z) => {
                    !(*a..=*z).any(|q| self.assigns(&self.p.paras[q].stmts, var.item, &mut vec![q]))
                }
            };
            let stored = match body {
                Body::Inline(b) => self.assigns_how(b, var.item, &mut Vec::new(), false),
                Body::Paras(a, z) => (*a..=*z).any(|q| {
                    self.assigns_how(&self.p.paras[q].stmts, var.item, &mut vec![q], false)
                }),
            };
            if stored {
                self.report(
                    2,
                    s.line,
                    format!("the statements this PERFORM VARYING repeats store into its own counter, {}: where the loop is, and whether it ends, no longer shows in its heading", var.text),
                    format!("leave {} to the PERFORM, and use another item for what the statements store", var.text),
                );
            }
            if let (Some(a), Some(b), true, true) = (
                operand_int(from),
                operand_int(by),
                kept,
                var.subs.is_empty(),
            ) {
                if b != 0 && self.whole_range(var.item).is_some() {
                    bound = Some((var.item, a, b > 0));
                }
            }
        }
        // Whether the body is sure to run: a loop that may run no times
        // assigns nothing that can be counted on after it.
        let surely_once = match (ctl, cond) {
            (PerfCtl::Times(n), _) => operand_int(n).map(|k| k >= 1).unwrap_or(false),
            (_, Some(_)) if test_after => true,
            (_, Some(c)) => {
                let mut first = st.clone();
                if let PerfCtl::Varying { var, from, .. } = ctl {
                    if let (Some(a), true, Some((lo, hi))) = (
                        operand_int(from),
                        var.subs.is_empty(),
                        self.whole_range(var.item),
                    ) {
                        if lo <= a && a <= hi {
                            first.ranges.insert(var.item, (a, a));
                        }
                    }
                }
                // Sure only if the condition cannot hold on the way in.
                self.refine(&mut first, c, true);
                first.dead
            }
            _ => false,
        };
        let mut entry = st;
        let mut result = entry.clone();
        for round in 0..12 {
            let mut head = entry.clone();
            if let Some((v, a, up)) = bound {
                if let Some((lo, hi)) = self.default_range(v) {
                    let r = if up { (lo.max(a), hi) } else { (lo, hi.min(a)) };
                    if r.0 <= r.1 {
                        head.ranges.insert(v, r);
                    }
                }
            }
            let mut body_in = head.clone();
            let mut exit = head.clone();
            match cond {
                Some(c) if !test_after => {
                    self.mark_tested(&mut head, c);
                    self.eval_cond(c, &head, sid, false);
                    body_in = head.clone();
                    self.refine(&mut body_in, c, false);
                    exit = head.clone();
                    self.refine(&mut exit, c, true);
                }
                Some(_) => exit.dead = true,
                None => {}
            }
            let mut out = self.run_body(body, body_in);
            if !out.dead {
                if let PerfCtl::Varying { var, by, .. } = ctl {
                    // The step can carry the counter past what it holds: a
                    // PIC 9 counter never gets beyond 9, and the loop that
                    // waits for it to never ends.
                    let stepped = match (
                        self.operand_iv(&Operand::Ref(var.clone()), &out),
                        self.operand_iv(by, &out),
                    ) {
                        (Some(v), Some(b)) => Some(combine(&v, '+', &b)),
                        _ => None,
                    };
                    if let Some(iv) = stepped {
                        self.check_store(
                            &iv,
                            var,
                            s.line,
                            false,
                            false,
                            None,
                            &format!(
                                "the counter of PERFORM VARYING {}, after its BY step,",
                                var.text
                            ),
                        );
                    }
                    self.store_item(var.item, false, &mut out);
                }
                if let (Some(c), true) = (cond, test_after) {
                    if let Some((v, a, up)) = bound {
                        if let Some((lo, hi)) = self.default_range(v) {
                            out.ranges
                                .insert(v, if up { (lo.max(a), hi) } else { (lo, hi.min(a)) });
                        }
                    }
                    self.mark_tested(&mut out, c);
                    self.eval_cond(c, &out, sid, false);
                    let mut ex = out.clone();
                    self.refine(&mut ex, c, true);
                    exit = join(&exit, &ex);
                    self.refine(&mut out, c, false);
                }
                if surely_once && !exit.dead {
                    exit.assigned = out.assigned.clone();
                }
            }
            result = exit;
            let mut next = join(&entry, &out);
            if next == entry {
                break;
            }
            if round >= 2 {
                // A range still moving after two rounds is given up, so that
                // the rounds come to an end.
                let before = entry.ranges.clone();
                next.ranges.retain(|k, v| before.get(k) == Some(v));
            }
            entry = next;
        }
        if surely_once && !result.dead {
            self.filled(ctl, body, &mut result);
        }
        result
    }

    /// True when the statements can store into the item.
    fn assigns(&self, stmts: &[Stmt], item: ItemId, seen: &mut Vec<usize>) -> bool {
        self.assigns_how(stmts, item, seen, true)
    }

    /// `leaving`: whether a GO TO, after which anything may run, counts.
    fn assigns_how(
        &self,
        stmts: &[Stmt],
        item: ItemId,
        seen: &mut Vec<usize>,
        leaving: bool,
    ) -> bool {
        let span = self.p.span(item);
        let hits = |r: &Ref| overlap(self.p.span(r.item), span);
        for s in stmts {
            let direct = match &s.kind {
                S::Move(_, dst) => dst.iter().any(|(r, _)| hits(r)),
                S::Compute { targets, .. } => targets.iter().any(|t| hits(&t.r)),
                S::Arith(a) => {
                    a.targets.iter().any(|t| hits(&t.r))
                        || a.remainder.as_ref().map(hits).unwrap_or(false)
                }
                S::Read { file, into, .. } => {
                    into.as_ref().map(hits).unwrap_or(false)
                        || self.p.files[*file]
                            .records
                            .iter()
                            .any(|&r| overlap(self.p.span(r), span))
                        || self.p.files[*file]
                            .status
                            .as_ref()
                            .map(hits)
                            .unwrap_or(false)
                }
                S::Open(l) => l
                    .iter()
                    .any(|(_, f)| self.p.files[*f].status.as_ref().map(hits).unwrap_or(false)),
                S::Close(l) => l
                    .iter()
                    .any(|f| self.p.files[*f].status.as_ref().map(hits).unwrap_or(false)),
                S::Delete { file, .. } => self.p.files[*file]
                    .status
                    .as_ref()
                    .map(hits)
                    .unwrap_or(false),
                S::Write { rec, from, .. } | S::Rewrite { rec, from, .. } => {
                    (from.is_some() && hits(rec))
                        || match self.p.items[rec.item].section {
                            Section::File(f) => {
                                self.p.files[f].status.as_ref().map(hits).unwrap_or(false)
                            }
                            _ => false,
                        }
                }
                S::SetTrue(l) => l.iter().any(|(_, r)| hits(r)),
                S::Call { args, .. } => args
                    .iter()
                    .any(|(by, o)| matches!((by, o), (By::Reference, Operand::Ref(r)) if hits(r))),
                S::Initialize(l) => l.iter().any(hits),
                S::StringInto { into, pointer, .. } => hits(into) || pointer.iter().any(hits),
                S::Accept(r, _) => hits(r),
                S::PerformInline(_, PerfCtl::Varying { var, .. })
                | S::PerformPara(_, _, PerfCtl::Varying { var, .. }) => hits(var),
                S::GoTo(_) | S::ExitTo(..) | S::NextSentence => leaving,
                _ => false,
            };
            if direct {
                return true;
            }
            if let S::PerformPara(a, z, _) = &s.kind {
                for q in *a..=z.unwrap_or(*a) {
                    if !seen.contains(&q) {
                        seen.push(q);
                        if self.assigns_how(&self.p.paras[q].stmts, item, seen, leaving) {
                            return true;
                        }
                    }
                }
            }
            if blocks(&s.kind)
                .into_iter()
                .any(|b| self.assigns_how(b, item, seen, leaving))
            {
                return true;
            }
        }
        false
    }

    /// After the stores of an arithmetic statement. Where the statement can
    /// meet a size error (a result too large with ON SIZE ERROR, a divisor
    /// of zero, a value ROUNDED MODE IS PROHIBITED refuses) the receivers
    /// are left as they were: on that path nothing was stored.
    fn after_stores(
        &mut self,
        before: (Bits, BTreeSet<Elem>),
        may_fail: bool,
        st: State,
        on_error: &Option<Vec<Stmt>>,
        not_error: &Option<Vec<Stmt>>,
    ) -> State {
        let stored = self.branch(not_error, &st);
        if !may_fail {
            return stored;
        }
        let mut failed = st;
        failed.assigned = before.0;
        failed.elems = before.1;
        let failed = self.branch(on_error, &failed);
        join(&failed, &stored)
    }

    fn divides_by_zero(&self, e: &Expr, st: &State) -> bool {
        match e {
            Expr::Op(_) => false,
            Expr::Neg(e) | Expr::Paren(e) => self.divides_by_zero(e, st),
            Expr::Bin(a, op, b) => {
                let here = *op == '/'
                    && match self.expr_iv(b, st) {
                        Some(d) => {
                            d.lo.is_zero() || d.hi.is_zero() || d.lo.is_neg() != d.hi.is_neg()
                        }
                        None => true,
                    };
                here || self.divides_by_zero(a, st) || self.divides_by_zero(b, st)
            }
            Expr::Mod(a, b) => self.divides_by_zero(a, st) || self.divides_by_zero(b, st),
        }
    }

    fn zero_divisor(&mut self, line: Line, receivers: &[String]) {
        let names = receivers.join(", ");
        self.report(
            1,
            line,
            format!("the divisor can be zero, and there is no ON SIZE ERROR: the statement then stores nothing, and {} keeps what it held, without notice", names),
            "add ON SIZE ERROR, or test the divisor first (IF ... NOT = 0) so that it is known not to be zero here".to_string(),
        );
    }

    fn branch(&mut self, b: &Option<Vec<Stmt>>, st: &State) -> State {
        match b {
            Some(b) => self.walk_block(b, st.clone()),
            None => st.clone(),
        }
    }

    fn walk_stmt(&mut self, s: &Stmt, mut st: State) -> State {
        let sid = s.id;
        self.reached[sid] = true;
        match &s.kind {
            S::Move(src, dst) => {
                self.read_operand(src, &st, sid, true, Use::Source);
                for (d, truncated) in dst {
                    self.check_move_types(src, d);
                    if let Some(iv) = self.operand_iv(src, &st) {
                        let what = match src {
                            Operand::Ref(r) => format!("{} ({})", r.text, self.pic(r.item)),
                            Operand::Num(n) => format!("the literal {}", n.text),
                            _ => "ZERO".to_string(),
                        };
                        self.check_store(&iv, d, s.line, false, *truncated, None, &what);
                    }
                    let keep = self.kept_range(self.operand_iv(src, &st).as_ref(), d);
                    self.store(d, &mut st, sid);
                    if let Some(r) = keep {
                        st.ranges.insert(d.item, r);
                    }
                }
                if let [(d, _)] = dst.as_slice() {
                    if d.subs.is_empty() {
                        if let Some(key) = self.value_key(d.item, src) {
                            st.known.insert(d.item, Known::is(key));
                        }
                    }
                }
                st
            }
            S::Compute {
                targets,
                expr,
                on_error,
                not_error,
            } => {
                self.read_expr(expr, &st, sid, true, Use::Source);
                let iv = self.expr_iv(expr, &st);
                let zero = self.divides_by_zero(expr, &st);
                let names: Vec<String> = targets.iter().map(|t| t.r.text.clone()).collect();
                if zero && on_error.is_none() {
                    self.zero_divisor(s.line, &names);
                }
                let may_fail = zero
                    || on_error.is_some()
                    || targets
                        .iter()
                        .any(|t| t.rounded == Some(crate::num::Round::Prohibited));
                let before = (st.assigned.clone(), st.elems.clone());
                for t in targets {
                    if let Some(iv) = &iv {
                        self.check_store(
                            iv,
                            &t.r,
                            s.line,
                            t.rounded.is_some(),
                            t.truncated,
                            Some(on_error.is_some()),
                            "the expression",
                        );
                    }
                    let keep = self.kept_range(iv.as_ref(), &t.r);
                    self.store(&t.r, &mut st, sid);
                    if let (Some(r), false) = (keep, may_fail) {
                        st.ranges.insert(t.r.item, r);
                    }
                }
                self.after_stores(before, may_fail, st, on_error, not_error)
            }
            S::Arith(a) => {
                for o in &a.ops {
                    self.read_operand(o, &st, sid, true, Use::Source);
                }
                if let Some(o) = &a.second {
                    self.read_operand(o, &st, sid, true, Use::Source);
                }
                let mut sum: Option<Iv> = None;
                for o in &a.ops {
                    let iv = self.operand_iv(o, &st);
                    sum = match (sum, iv) {
                        (None, iv) => iv,
                        (Some(x), Some(y)) => Some(combine(&x, '+', &y)),
                        (Some(_), None) => None,
                    };
                }
                let second = a.second.as_ref().and_then(|o| self.operand_iv(o, &st));
                let verb = match a.verb {
                    Verb::Add => "the sum",
                    Verb::Subtract => "the difference",
                    Verb::Multiply => "the product",
                    Verb::Divide => "the quotient",
                };
                // The divisor of a DIVIDE: what comes before INTO, or after BY.
                let divisor = match (a.verb, a.by) {
                    (Verb::Divide, true) => Some(second.clone()),
                    (Verb::Divide, false) => Some(sum.clone()),
                    _ => None,
                };
                let zero = match &divisor {
                    Some(Some(d)) => {
                        !d.lo.is_zero() && d.lo.is_neg() != d.hi.is_neg()
                            || d.lo.is_zero()
                            || d.hi.is_zero()
                    }
                    Some(None) => true,
                    None => false,
                };
                if zero && a.on_error.is_none() {
                    let names: Vec<String> = a.targets.iter().map(|t| t.r.text.clone()).collect();
                    self.zero_divisor(s.line, &names);
                }
                let may_fail = zero
                    || a.on_error.is_some()
                    || a.targets
                        .iter()
                        .any(|t| t.rounded == Some(crate::num::Round::Prohibited));
                let before = (st.assigned.clone(), st.elems.clone());
                let mut kept: Vec<Option<(i64, i64)>> = Vec::new();
                for t in &a.targets {
                    let other = if a.giving {
                        second.clone()
                    } else {
                        self.read(&t.r, &st, sid, true, Use::Source);
                        self.operand_iv(&Operand::Ref(t.r.clone()), &st)
                    };
                    let iv = match (&sum, other, a.verb) {
                        (Some(x), Some(y), Verb::Add) => Some(combine(x, '+', &y)),
                        (Some(x), None, Verb::Add) if a.giving && a.second.is_none() => {
                            Some(x.clone())
                        }
                        (Some(x), Some(y), Verb::Subtract) => Some(combine(&y, '-', x)),
                        (Some(x), Some(y), Verb::Multiply) => Some(combine(x, '*', &y)),
                        (Some(x), Some(y), Verb::Divide) => Some(if a.by {
                            combine(x, '/', &y)
                        } else {
                            combine(&y, '/', x)
                        }),
                        _ => None,
                    };
                    if let Some(iv) = &iv {
                        self.check_store(
                            iv,
                            &t.r,
                            s.line,
                            t.rounded.is_some(),
                            t.truncated,
                            Some(a.on_error.is_some()),
                            verb,
                        );
                    }
                    kept.push(if may_fail {
                        None
                    } else {
                        self.kept_range(iv.as_ref(), &t.r)
                    });
                }
                for (t, keep) in a.targets.iter().zip(kept) {
                    self.store(&t.r, &mut st, sid);
                    // With several receivers a later one may be read after
                    // an earlier one changed; only a single one is tracked.
                    if let (Some(r), 1) = (keep, a.targets.len()) {
                        st.ranges.insert(t.r.item, r);
                    }
                }
                if let Some(r) = &a.remainder {
                    self.store(r, &mut st, sid);
                }
                self.after_stores(before, may_fail, st, &a.on_error, &a.not_error)
            }
            S::If(c, then, els) => {
                self.mark_tested(&mut st, c);
                self.eval_cond(c, &st, sid, true);
                let mut t = st.clone();
                self.refine(&mut t, c, true);
                self.add_discs(&mut t, c);
                let mut e = st.clone();
                self.refine(&mut e, c, false);
                self.add_discs(&mut e, c);
                let t = self.walk_block(then, t);
                let e = match els {
                    Some(b) => self.walk_block(b, e),
                    None => e,
                };
                let mut out = join(&t, &e);
                // The discriminators were tested inside the branches only.
                if !out.dead {
                    let mut d = st.disc.clone();
                    d.and(&out.disc);
                    out.disc = d;
                }
                out
            }
            S::Evaluate {
                subject,
                whens,
                other,
            } => {
                // The subject is read before the ways part: a look at a
                // FILE STATUS there is a look on all of them.
                if let EvalSubject::Expr(e) = subject {
                    self.read_expr(e, &st, sid, true, Use::Compare);
                }
                let mut inner = st.clone();
                if let EvalSubject::Expr(e) = subject {
                    let mut refs = Vec::new();
                    expr_refs(e, &mut refs);
                    for r in refs {
                        st.unchecked.get_mut().remove(&r.item);
                        inner.unchecked.get_mut().remove(&r.item);
                        if self.is_disc[r.item] {
                            inner.disc.set(r.item, true);
                        }
                    }
                }
                for (items, _) in whens {
                    for it in items {
                        match it {
                            WhenItem::Cond(c) => {
                                self.mark_tested(&mut inner, c);
                                self.mark_tested(&mut st, c);
                                self.add_discs(&mut inner, c);
                            }
                            WhenItem::Value(_, lo, hi) => {
                                self.read_expr(lo, &inner, sid, false, Use::Compare);
                                if let Some(hi) = hi {
                                    self.read_expr(hi, &inner, sid, false, Use::Compare);
                                }
                            }
                            WhenItem::Any => {}
                        }
                    }
                }
                // EVALUATE of a FILE STATUS item: each WHEN says what it holds.
                let status_subject = match subject {
                    EvalSubject::Expr(e) => match strip_expr(e) {
                        Expr::Op(Operand::Ref(r))
                            if r.subs.is_empty() && inner.status.contains_key(&r.item) =>
                        {
                            Some(r.item)
                        }
                        _ => None,
                    },
                    _ => None,
                };
                // EVALUATE of an item against literals: under a WHEN the
                // item holds one of its values, under WHEN OTHER none of
                // those any WHEN names.
                let plain_subject = match subject {
                    EvalSubject::Expr(e) => match strip_expr(e) {
                        Expr::Op(Operand::Ref(r)) if r.subs.is_empty() => Some(r.item),
                        _ => None,
                    },
                    _ => None,
                };
                let values: Vec<Option<BTreeSet<String>>> = whens
                    .iter()
                    .map(|(items, _)| {
                        let x = plain_subject?;
                        items
                            .iter()
                            .map(|it| match it {
                                WhenItem::Value(false, lo, None) => match strip_expr(lo) {
                                    Expr::Op(o) => self.value_key(x, o),
                                    _ => None,
                                },
                                _ => None,
                            })
                            .collect()
                    })
                    .collect();
                let mut named = 0u8;
                let mut out: Option<State> = None;
                for ((items, body), keys) in whens.iter().zip(&values) {
                    let mut b = inner.clone();
                    if let (Some(x), Some(keys)) = (plain_subject, keys) {
                        self.know_among(&mut b, x, keys.clone());
                    }
                    if let Some(si) = status_subject {
                        let mut allowed = 0u8;
                        for it in items {
                            allowed |= match it {
                                WhenItem::Value(false, lo, None) => {
                                    match Self::status_literal(lo) {
                                        Some(m) => {
                                            if m != ERR {
                                                named |= m;
                                            }
                                            m
                                        }
                                        None => ANY,
                                    }
                                }
                                _ => ANY,
                            };
                        }
                        self.status_is(&mut b, si, allowed);
                    }
                    for it in items {
                        if let WhenItem::Cond(c) = it {
                            self.eval_cond(c, &inner, sid, false);
                            if items.len() == 1 {
                                self.refine(&mut b, c, matches!(subject, EvalSubject::True));
                            }
                        }
                    }
                    let b = self.walk_block(body, b);
                    out = Some(match out {
                        Some(o) => join(&o, &b),
                        None => b,
                    });
                }
                let mut rest = inner.clone();
                if let Some(si) = status_subject {
                    self.status_is(&mut rest, si, ANY & !named);
                }
                for ((items, _), keys) in whens.iter().zip(&values) {
                    if let (Some(x), Some(keys)) = (plain_subject, keys) {
                        for k in keys {
                            self.know(&mut rest, x, k.clone(), false);
                        }
                    }
                    // EVALUATE TRUE (or FALSE): none of the conditions held.
                    if !matches!(subject, EvalSubject::Expr(_)) {
                        for it in items {
                            if let WhenItem::Cond(c) = it {
                                self.refine(&mut rest, c, !matches!(subject, EvalSubject::True));
                            }
                        }
                    }
                }
                let o = match other {
                    Some(b) => self.walk_block(b, rest),
                    None => rest,
                };
                let mut out = match out {
                    Some(x) => join(&x, &o),
                    None => o,
                };
                if !out.dead {
                    let mut d = st.disc.clone();
                    d.and(&out.disc);
                    out.disc = d;
                }
                out
            }
            S::PerformPara(a, z, ctl) => {
                self.walk_loop(s, ctl, &Body::Paras(*a, z.unwrap_or(*a)), st)
            }
            S::PerformInline(body, ctl) => self.walk_loop(s, ctl, &Body::Inline(body), st),
            S::GoTo(t) => {
                self.jump(*t, &st);
                // An ALTER may have sent this GO TO elsewhere.
                for other in self
                    .altered
                    .get(&self.cur_para)
                    .cloned()
                    .unwrap_or_default()
                {
                    self.jump(other, &st);
                }
                st.dead = true;
                st
            }
            // On to the end of the paragraph or of the section: a place in
            // the program like any other, with nothing in it.
            S::ExitTo(t, _) => {
                self.jump(*t, &st);
                st.dead = true;
                st
            }
            S::Alter(..) | S::Exit | S::Continue => st,
            S::NextSentence => {
                // On to after the period that ends this sentence: the
                // paragraph takes it up there.
                self.sentence_ends.push(st.clone());
                st.dead = true;
                st
            }
            S::ReturnCode(_) => {
                if let Some(rc) = self.p.return_code {
                    self.store_item(rc, false, &mut st);
                }
                st
            }
            S::Open(list) => {
                for (_, f) in list {
                    let what = format!("OPEN {}", self.p.files[*f].name);
                    self.io(*f, s.line, what, &mut st);
                }
                st
            }
            S::Close(list) => {
                for f in list {
                    let what = format!("CLOSE {}", self.p.files[*f].name);
                    self.io(*f, s.line, what, &mut st);
                }
                st
            }
            S::Read {
                file,
                into,
                key: key_is,
                at_end,
                not_at_end,
            } => {
                let random = self.p.files[*file].random;
                // Read by key, the key is read out of the record area:
                // the one KEY IS names, or else the RECORD KEY.
                let key = key_is
                    .clone()
                    .or_else(|| self.p.files[*file].key.clone())
                    .filter(|_| random)
                    .map(|k| Ref { line: s.line, ..k });
                if let Some(k) = &key {
                    self.read(k, &st, sid, true, Use::Other);
                }
                let what = format!("READ {}", self.p.files[*file].name);
                // By key there is no end to meet: a record is found, or it
                // is not (an invalid key, which is one of the errors).
                let varying = self.p.files[*file].varying.clone();
                let can_be = if random {
                    OK | ERR
                } else if varying.is_some() {
                    ANY
                } else {
                    OK | END | ERR
                };
                self.io_sets(*file, s.line, what, &mut st, can_be);
                let status = self.p.files[*file].status.as_ref().map(|r| r.item);
                // Until the READ is known to have found a record, the
                // record area holds nothing that can be counted on: at the
                // end of the file, or after an error, it was not filled.
                // (Of a record that was not found by its key, the key is
                // what the program put there.)
                let kept = key.as_ref().map(|k| {
                    let it = &self.p.items[k.item];
                    (
                        it.offset,
                        it.total(),
                        st.assigned.all(it.offset, it.total()),
                    )
                });
                for r in self.p.files[*file].records.clone() {
                    self.forget(r, &mut st);
                    let it = &self.p.items[r];
                    st.unassign(it.offset, it.total());
                }
                st.lengths.remove(file);
                if let Some((off, len, true)) = kept {
                    st.assigned.set_range(off, len);
                }
                if let Some(r) = into {
                    self.subscripts(r, &st, sid, true);
                }
                let whole_into = into
                    .as_ref()
                    .filter(|r| r.subs.is_empty() && r.part.is_none())
                    .map(|r| r.item);
                if let Some(si) = status {
                    st.reads.insert(si, (*file, whole_into));
                }
                let dead = State {
                    dead: true,
                    ..st.clone()
                };
                // A record was found.
                let mut found = st.clone();
                if let Some(v) = &varying {
                    // The item of RECORD IS VARYING is given the length
                    // of the record read.
                    self.store_item(v.depending.item, false, &mut found);
                }
                if let Some(si) = status {
                    found.status.insert(si, OK);
                    found.reads.insert(si, (*file, whole_into));
                }
                self.record_read(&mut found, *file);
                if let Some(v) = &varying {
                    // Or "04" (IBM's default VLR(STANDARD)): a record of
                    // another length than the record description. As far
                    // as its length goes it is there; the rest of the
                    // record area is undefined.
                    let mut short = found.clone();
                    for r in self.p.files[*file].records.clone() {
                        let it = &self.p.items[r];
                        short.unassign(it.offset, it.total());
                    }
                    if let Some(si) = status {
                        short.status.insert(si, SHORT);
                    }
                    let size = self.p.files[*file].rec_size as i64;
                    short.ranges.insert(v.depending.item, (0, size));
                    found = join(&found, &short);
                }
                if let Some(r) = into {
                    self.store(r, &mut found, sid);
                }
                let found = self.branch(not_at_end, &found);
                // The end of the file, or no record of that key. With no
                // FILE STATUS and no AT END or INVALID KEY, the run stops
                // there.
                let mut ended = st.clone();
                if let Some(si) = status {
                    ended.status.insert(si, if random { ERR } else { END });
                }
                let ended = match at_end {
                    Some(b) => self.walk_block(b, ended),
                    None if status.is_some() => ended,
                    None => dead.clone(),
                };
                // An error: only a FILE STATUS lets the run go on.
                let failed = match status {
                    Some(si) => {
                        let mut e = st.clone();
                        e.status.insert(si, ERR);
                        e
                    }
                    None => dead,
                };
                let mut out = join(&join(&found, &ended), &failed);
                // A switch the AT END statements set: from here on, while it
                // does not hold that value, a record was found. This is so
                // on each of the three ways out (after an error, as long as
                // the status still says so), if the record is there on the
                // way where one was found.
                let filled = |s: &State| {
                    let whole = |i: ItemId| {
                        let it = &self.p.items[i];
                        s.assigned.all(it.offset, it.total())
                    };
                    let record = if varying.is_some() {
                        s.lengths.contains(file)
                    } else {
                        self.p.files[*file].records.iter().all(|&r| whole(r))
                    };
                    record && whole_into.is_none_or(whole)
                };
                if at_end.is_some() && !ended.dead && !out.dead && (found.dead || filled(&found)) {
                    for (x, k) in &ended.known {
                        if let Some(v) = k.holds() {
                            if st.known.get(x).and_then(|k| k.holds()) != Some(v) {
                                out.switches.insert(*x, (v.clone(), *file, whole_into));
                            }
                        }
                    }
                }
                out
            }
            S::Delete {
                file,
                invalid,
                not_invalid,
            } => {
                // By key, the key in the record area says which record.
                if self.p.files[*file].random {
                    if let Some(k) = self.p.files[*file].key.clone() {
                        let k = Ref { line: s.line, ..k };
                        self.read(&k, &st, sid, true, Use::Other);
                    }
                }
                let what = format!("DELETE {}", self.p.files[*file].name);
                self.io(*file, s.line, what, &mut st);
                self.keyed(*file, st, invalid, not_invalid)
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
                // The record of a file of records of varying length is
                // written as long as an item says: that item is read, and
                // of the record as many characters as it can say.
                let varying = match self.p.items[rec.item].section {
                    Section::File(f) => self.p.files[f].varying.clone(),
                    _ => None,
                };
                let length = varying.as_ref().map(|v| {
                    let mut len = v.depending.clone();
                    len.line = s.line;
                    len
                });
                match from {
                    Some(o) => {
                        // Not a use that NEO3 reports: a record that failed
                        // VALIDATE, or never had it, goes to a reject file
                        // this way, whole and as it came.
                        self.read_operand(o, &st, sid, true, Use::Other);
                        self.store(rec, &mut st, sid);
                        if let Some(len) = &length {
                            self.read(len, &st, sid, true, Use::Source);
                        }
                    }
                    None => match (&varying, &length) {
                        (Some(v), Some(len)) => {
                            let mut written = rec.clone();
                            written.part = Some(Box::new(Part {
                                start: Sub::Lit(1),
                                len: Some(Sub::Var(Box::new(len.clone()), 0)),
                                base: rec.item,
                                odo: Some(Odo {
                                    min: v.min as u32,
                                    max: v.max as u32,
                                    each: 1,
                                    table: rec.item,
                                    checked: false,
                                }),
                            }));
                            self.read(&written, &st, sid, true, Use::Other);
                        }
                        _ => self.read(rec, &st, sid, true, Use::Other),
                    },
                }
                let rewrite = matches!(s.kind, S::Rewrite { .. });
                if let (Some(v), true) = (&varying, rewrite) {
                    // GnuCOBOL 3.2 rewrites a record of varying length
                    // only where it is as long as the record description.
                    let size = self.p.files[f_of(self.p, rec)].rec_size;
                    if v.min < size {
                        let d = Diag {
                            line: s.line,
                            sev: Sev::Note,
                            code: GNUCOBOL,
                            msg: format!(
                                "REWRITE {}: a record as long as the record it replaces is rewritten, and one shorter than the record description ({} characters) can be. GnuCOBOL 3.2 rewrites only a record of {} characters, and refuses a shorter one with 44",
                                rec.text, size, size
                            ),
                            fix: String::new(),
                            file: None,
                            copied_at: None,
                        };
                        if !self.diags.contains(&d) {
                            self.diags.push(d);
                        }
                    }
                }
                if let (Some(v), Some(len), false) = (&varying, &length, rewrite) {
                    // GnuCOBOL 3.2 writes a record of more than the most
                    // at the most, where the Language Reference has
                    // status 44 and no record.
                    let (_, hi) = self.range(&st, len.item).unwrap_or((i64::MIN, i64::MAX));
                    if hi > v.max as i64 {
                        let d = Diag {
                            line: s.line,
                            sev: Sev::Note,
                            code: GNUCOBOL,
                            msg: format!(
                                "WRITE {}: {} is not known to be {} or less, the most a record of this file has. Past it the WRITE writes nothing and the FILE STATUS is 44; GnuCOBOL 3.2 writes the record cut to {} characters, with status 00",
                                rec.text, len.text, v.max, v.max
                            ),
                            fix: format!("test {} before the WRITE", len.text),
                            file: None,
                            copied_at: None,
                        };
                        if !self.diags.contains(&d) {
                            self.diags.push(d);
                        }
                    }
                }
                if let Section::File(f) = self.p.items[rec.item].section {
                    let verb = if matches!(s.kind, S::Write { .. }) {
                        "WRITE"
                    } else {
                        "REWRITE"
                    };
                    self.io(f, s.line, format!("{} {}", verb, rec.text), &mut st);
                    return self.keyed(f, st, invalid, not_invalid);
                }
                st
            }
            S::Display(ops, _) => {
                for o in ops {
                    self.read_operand(o, &st, sid, true, Use::Other);
                }
                st
            }
            S::Call {
                target,
                args,
                on_exception,
                not_exception,
            } => {
                if let CallTarget::Item(r) = target {
                    self.read(r, &st, sid, true, Use::Other);
                }
                if ends_the_run(target) {
                    // It takes what it is given and does not come back:
                    // the run ends here as it does at STOP RUN.
                    for (by, o) in args {
                        // A program given under that name takes what is
                        // passed BY REFERENCE as it is, unread.
                        if *by == By::Reference {
                            self.no_look(&st, |c| c.read_operand(o, &st, sid, true, Use::Other));
                        } else {
                            self.read_operand(o, &st, sid, true, Use::Other);
                        }
                    }
                    self.program_end(&st, s.line);
                    return match on_exception {
                        Some(b) => self.walk_block(b, st),
                        None => {
                            st.dead = true;
                            st
                        }
                    };
                }
                let unlooked = st.unchecked.borrow().clone();
                for (by, o) in args {
                    match (by, o) {
                        // A copy is made: the item is read. The storage
                        // itself is handed over unread: it may be there
                        // for the called program to fill.
                        (By::Reference, Operand::Ref(r)) => self.subscripts(r, &st, sid, true),
                        (_, o) => self.read_operand(o, &st, sid, true, Use::Other),
                    }
                }
                // What the called program does is not followed. An item
                // passed BY REFERENCE is taken to have been given a value
                // by it, and nothing that was known of the item is known
                // any longer: not its range, not that VALIDATE passed it.
                let mut called = st.clone();
                // A CALL that finds no program made no copy: on that way
                // no FILE STATUS was looked at.
                *st.unchecked.get_mut() = unlooked;
                for (by, o) in args {
                    if let (By::Reference, Operand::Ref(r)) = (by, o) {
                        self.store(r, &mut called, sid);
                    }
                }
                // And RETURN-CODE is what the called program left in it.
                if let Some(rc) = self.p.return_code {
                    self.store_item(rc, false, &mut called);
                }
                let called = match not_exception {
                    Some(b) => self.walk_block(b, called),
                    None => called,
                };
                match on_exception {
                    // The program could not be called: nothing was touched.
                    Some(b) => {
                        let failed = self.walk_block(b, st);
                        join(&failed, &called)
                    }
                    None => called,
                }
            }
            S::Cancel(list) => {
                for t in list {
                    if let CallTarget::Item(r) = t {
                        self.read(r, &st, sid, true, Use::Other);
                    }
                }
                st
            }
            S::StringInto {
                groups,
                into,
                pointer,
                overflow,
                not_overflow,
            } => {
                // The sending fields, the delimiters and the POINTER are
                // read, all of them before a character is moved.
                let mut most = 0usize;
                for (fields, by) in groups {
                    for o in fields {
                        self.read_operand(o, &st, sid, true, Use::Source);
                        let n = match o {
                            Operand::Ref(r) => self.p.items[r.item].size,
                            Operand::Str(s) => s.len(),
                            _ => 1,
                        };
                        most += n;
                    }
                    if let Some(o) = by {
                        self.read_operand(o, &st, sid, true, Use::Other);
                    }
                }
                if let Some(p) = pointer {
                    self.read(p, &st, sid, true, Use::Source);
                }
                self.subscripts(into, &st, sid, true);
                let room = self.p.items[into.item].size;
                // Where the first character can go: the first of the
                // receiver, or what the POINTER can hold.
                let from = match pointer {
                    None => Some((1, 1)),
                    Some(p) if p.subs.is_empty() => st
                        .ranges
                        .get(&p.item)
                        .copied()
                        .or_else(|| self.whole_range(p.item)),
                    Some(_) => None,
                };
                let fits = from.is_some_and(|(lo, hi)| {
                    lo >= 1 && hi <= room as i64 && hi - 1 + most as i64 <= room as i64
                });
                // 1: characters that do not fit are dropped, and without
                // ON OVERFLOW nothing says so.
                if !fits && overflow.is_none() {
                    let why = match pointer {
                        Some(p) => format!(
                            "from where {} points there may not be room in {} for the sending fields (or {} may point outside it)",
                            p.text, into.text, p.text
                        ),
                        None => format!(
                            "the sending fields can come to {} characters and {} has {}",
                            most, into.text, room
                        ),
                    };
                    self.report(
                        1,
                        s.line,
                        format!(
                            "STRING ... INTO {}: {}, and there is no ON OVERFLOW: what does not fit is dropped and nothing says so",
                            into.text, why
                        ),
                        format!(
                            "add ON OVERFLOW, or give {} room for all the sending fields",
                            into.text
                        ),
                    );
                }
                // Only the characters that were moved are changed. What is
                // known of the receiver is known no longer; the characters
                // moved whatever the fields hold have a value.
                self.forget(into.item, &mut st);
                if let (None, true, Some(n)) =
                    (pointer, into.subs.is_empty(), surely_first(groups, self.p))
                {
                    let it = &self.p.items[into.item];
                    st.assigned.set_range(it.offset, n.min(it.size));
                }
                if let Some(p) = pointer {
                    self.store(p, &mut st, sid);
                }
                let over = if fits {
                    // There is always room: ON OVERFLOW is not come to.
                    State {
                        dead: true,
                        ..st.clone()
                    }
                } else {
                    self.branch(overflow, &st)
                };
                let done = self.branch(not_overflow, &st);
                join(&over, &done)
            }
            S::Accept(target, from) => {
                self.store(target, &mut st, sid);
                // The date and the time are numbers of so many digits,
                // moved as MOVE moves them: into fewer, the high-order
                // digits are dropped.
                if let Kind::Num { digits, scale, .. } = self.p.items[target.item].kind {
                    let (has, holds) = (from.digits(), digits - scale);
                    if has > holds {
                        let (tn, tp) = (target.text.clone(), self.pic(target.item));
                        self.report(
                            1,
                            s.line,
                            format!(
                                "ACCEPT ... {} gives {} digits, but {} ({}) holds {} integer digit{}: the high-order digits are dropped without notice",
                                from.words(),
                                has,
                                tn,
                                tp,
                                holds,
                                if holds == 1 { "" } else { "s" }
                            ),
                            format!("widen {}, or accept an item of {} digits and take from it what is wanted", tn, has),
                        );
                    }
                }
                st
            }
            S::Initialize(list) => {
                for r in list {
                    self.subscripts(r, &st, sid, true);
                    if !r.subs.is_empty() {
                        // One occurrence of a table: as a store into it.
                        self.store(r, &mut st, sid);
                        continue;
                    }
                    // Every named elementary item is set, wherever it
                    // occurs; FILLER and redefinitions are not touched.
                    for e in self.p.initialize_set(r.item) {
                        self.forget(e, &mut st);
                        let size = self.p.items[e].size;
                        for off in self.p.occurrences(e) {
                            st.assigned.set_range(off, size);
                        }
                    }
                }
                st
            }
            S::StopRun | S::Goback => {
                self.program_end(&st, s.line);
                st.dead = true;
                st
            }
            // Written by the translation only; a program being checked has none.
            S::Passed(..) => st,
            S::SetTrue(list) => {
                for (_, r) in list {
                    self.store(r, &mut st, sid);
                }
                if let [(cid, r)] = list.as_slice() {
                    // SET stores the first value of the name.
                    let first = self.p.conds[*cid].values.first().map(|(v, _)| v.clone());
                    if let Some(key) = first.and_then(|v| self.lit_key(r.item, &v)) {
                        if r.subs.is_empty() {
                            st.known.insert(r.item, Known::is(key));
                        }
                    }
                }
                st
            }
            S::Validate {
                target,
                invalid,
                not_invalid,
            } => {
                // VALIDATE reads the numeric items it tests.
                for f in self.p.validate_set(target.item) {
                    let it = &self.p.items[f];
                    if it.is_num() && !it.is_filler() {
                        let r = Ref {
                            item: f,
                            text: it.name.clone(),
                            quals: Vec::new(),
                            subs: Vec::new(),
                            line: s.line,
                            refmod: None,
                            part: None,
                        };
                        self.no_look(&st, |c| c.read(&r, &st, sid, false, Use::Other));
                    }
                }
                let bad = self.walk_block(invalid, st.clone());
                let mut ok = st.clone();
                for id in self.p.validate_set(target.item) {
                    ok.validated.set(id, true);
                    // A RANGE that VALIDATE has tested is known from here on.
                    if let (Some((lo, hi)), Some(_)) =
                        (&self.p.items[id].range, self.default_range(id))
                    {
                        // In the item's units: the low bound rounded up, the
                        // high bound down.
                        let scale = self.scale_of(id);
                        let (a, _) = lo.val.to_scale(scale, crate::num::Round::TowardGreater);
                        let (b, _) = hi.val.to_scale(scale, crate::num::Round::TowardLesser);
                        if let (Some(a), Some(b)) = (a.to_i64(), b.to_i64()) {
                            if a <= b {
                                ok.ranges.insert(id, (a, b));
                            }
                        }
                    }
                }
                let ok = self.walk_block(not_invalid, ok);
                join(&bad, &ok)
            }
        }
    }
}

/// A relation GnuCOBOL 3.2 decides wrongly, and the relation that says the
/// same and that it decides rightly.
///
/// The case: a zoned (DISPLAY) item compared, by <, <=, > or >=, with a
/// negative literal that has more integer digits than the item. No value
/// of the item is that far below zero, so the answer is the same for all
/// of them, and GnuCOBOL gives the opposite one. Compared instead with the
/// lowest value the item's digits allow (-99 for two digits), by < in
/// place of < and <=, and >= in place of > and >=, the answer is the same
/// and GnuCOBOL gets it right.
pub fn miscompared(p: &Program, l: &Expr, op: RelOp, r: &Expr) -> Option<Cond> {
    fn item<'e>(p: &Program, e: &'e Expr) -> Option<(&'e Ref, u32)> {
        match e {
            Expr::Paren(e) => item(p, e),
            Expr::Op(Operand::Ref(r)) => match p.items[r.item].kind {
                Kind::Num { digits, scale, .. }
                    if p.items[r.item].usage == Usage::Display && digits > scale =>
                {
                    Some((r, digits - scale))
                }
                _ => None,
            },
            _ => None,
        }
    }
    // A literal, with a minus sign in front or not: -250 is read as the
    // negation of 250.
    fn literal(e: &Expr) -> Option<Dec> {
        const_dec(e)
    }
    let ((it, int_digits), lit, op) = match (item(p, l), literal(r), item(p, r), literal(l)) {
        (Some(i), Some(n), _, _) => (i, n, op),
        (_, _, Some(i), Some(n)) => (
            i,
            n,
            match op {
                RelOp::Lt => RelOp::Gt,
                RelOp::Le => RelOp::Ge,
                RelOp::Gt => RelOp::Lt,
                RelOp::Ge => RelOp::Le,
                o => o,
            },
        ),
        _ => return None,
    };
    let whole = lit.to_scale(0, crate::num::Round::Truncation).0;
    let too_long = lit.is_neg() && whole.digits().trim_start_matches('0').len() as u32 > int_digits;
    let op = match op {
        RelOp::Lt | RelOp::Le if too_long => RelOp::Lt,
        RelOp::Gt | RelOp::Ge if too_long => RelOp::Ge,
        _ => return None,
    };
    let text = format!("-{}", "9".repeat(int_digits as usize));
    let bound = NumLit {
        val: Dec::parse(&text).expect("a number"),
        text,
    };
    Some(Cond::Rel(
        Expr::Op(Operand::Ref(it.clone())),
        op,
        Expr::Op(Operand::Num(bound)),
    ))
}

fn lit_expr(l: &Lit) -> Expr {
    Expr::Op(match l {
        Lit::Num(n) => Operand::Num(n.clone()),
        Lit::Str(s) => Operand::Str(s.clone()),
        Lit::Fig(f) => Operand::Fig(f.clone()),
    })
}

/// A value, or a range of values, as the comparison it stands for.
fn range_cond(subject: &Expr, lo: &Expr, hi: Option<&Expr>) -> Cond {
    let rel = |op, v: &Expr| Cond::Rel(subject.clone(), op, v.clone());
    match hi {
        None => rel(RelOp::Eq, lo),
        Some(hi) => Cond::Paren(Box::new(Cond::And(
            Box::new(rel(RelOp::Ge, lo)),
            Box::new(rel(RelOp::Le, hi)),
        ))),
    }
}

/// A THRU range has the two comparisons of `miscompared` in it, unwritten.
fn range_miscompared(p: &Program, subject: &Expr, lo: &Expr, hi: Option<&Expr>) -> bool {
    hi.is_some_and(|hi| {
        miscompared(p, subject, RelOp::Ge, lo).is_some()
            || miscompared(p, subject, RelOp::Le, hi).is_some()
    })
}

/// A level-88 name with a THRU range GnuCOBOL 3.2 decides wrongly, as the
/// comparisons with its item that the name stands for. None for any other.
pub fn name_as_cond(p: &Program, cid: usize, r: &Ref) -> Option<Cond> {
    let name = p.items[r.item].name.clone();
    let mut me = Ref {
        text: name.clone(),
        ..r.clone()
    };
    // NAME OF ITEM names the item itself.
    if me
        .quals
        .first()
        .is_some_and(|q| q.eq_ignore_ascii_case(&name))
    {
        me.quals.remove(0);
    }
    let me = Expr::Op(Operand::Ref(me));
    let values = &p.conds[cid].values;
    if !values.iter().any(|(lo, hi)| {
        range_miscompared(p, &me, &lit_expr(lo), hi.as_ref().map(lit_expr).as_ref())
    }) {
        return None;
    }
    let mut all: Option<Cond> = None;
    for (lo, hi) in values {
        let c = range_cond(&me, &lit_expr(lo), hi.as_ref().map(lit_expr).as_ref());
        all = Some(match all {
            None => c,
            Some(a) => Cond::Or(Box::new(a), Box::new(c)),
        });
    }
    all.map(|c| match c {
        Cond::Or(..) => Cond::Paren(Box::new(c)),
        c => c,
    })
}

/// The WHENs of an EVALUATE of an item, when one has a THRU range GnuCOBOL
/// 3.2 decides wrongly: each as the condition it stands for, for an
/// EVALUATE TRUE that says the same. None for any other EVALUATE.
pub fn whens_as_conds(
    p: &Program,
    subject: &EvalSubject,
    whens: &[(Vec<WhenItem>, Vec<Stmt>)],
) -> Option<Vec<Vec<WhenItem>>> {
    let EvalSubject::Expr(e) = subject else {
        return None;
    };
    let hit = whens.iter().flat_map(|(w, _)| w.iter()).any(|i| match i {
        WhenItem::Value(_, lo, hi) => range_miscompared(p, e, lo, hi.as_ref()),
        _ => false,
    });
    if !hit {
        return None;
    }
    Some(
        whens
            .iter()
            .map(|(w, _)| {
                w.iter()
                    .map(|i| match i {
                        WhenItem::Value(not, lo, hi) => {
                            let c = range_cond(e, lo, hi.as_ref());
                            WhenItem::Cond(if *not {
                                Cond::Not(Box::new(Cond::Paren(Box::new(c))))
                            } else {
                                c
                            })
                        }
                        i => i.clone(),
                    })
                    .collect()
            })
            .collect(),
    )
}

/// The conditions a statement tests itself (not those of statements in it).
pub fn conds_of(k: &S) -> Vec<&Cond> {
    match k {
        S::If(c, _, _) => vec![c],
        S::Evaluate { whens, .. } => whens
            .iter()
            .flat_map(|(items, _)| items.iter())
            .filter_map(|i| match i {
                WhenItem::Cond(c) => Some(c),
                _ => None,
            })
            .collect(),
        S::PerformPara(_, _, PerfCtl::Until(c, _)) | S::PerformInline(_, PerfCtl::Until(c, _)) => {
            vec![c]
        }
        S::PerformPara(_, _, PerfCtl::Varying { until, .. })
        | S::PerformInline(_, PerfCtl::Varying { until, .. }) => {
            vec![until]
        }
        _ => Vec::new(),
    }
}

/// ROUNDED with no MODE on a COMP-3 receiver: what GnuCOBOL 3.2 does not
/// round in an ADD or SUBTRACT without GIVING.
pub fn rounding_mode_missing(p: &Program, t: &Target) -> bool {
    p.items[t.r.item].usage == Usage::Comp3
        && t.rounded == Some(crate::num::Round::NearestAwayFromZero)
        && !t.mode_written
}

/// ROUNDED MODE IS NEAREST-EVEN on a COMP-3 receiver of an ADD or SUBTRACT
/// without GIVING: GnuCOBOL 3.2 rounds a half away from zero there.
pub fn rounds_to_even_wrongly(p: &Program, a: &Arith) -> bool {
    matches!(a.verb, Verb::Add | Verb::Subtract)
        && !a.giving
        && a.targets.iter().any(|t| {
            p.items[t.r.item].usage == Usage::Comp3
                && t.rounded == Some(crate::num::Round::NearestEven)
        })
}

pub fn needs_rounding_mode(p: &Program, a: &Arith) -> bool {
    matches!(a.verb, Verb::Add | Verb::Subtract)
        && !a.giving
        && a.targets.iter().any(|t| rounding_mode_missing(p, t))
}

fn fig_text(f: &Fig) -> String {
    match f {
        Fig::Zero => "ZERO".into(),
        Fig::Space => "SPACES".into(),
        Fig::High => "HIGH-VALUES".into(),
        Fig::Low => "LOW-VALUES".into(),
        Fig::Quote => "QUOTE".into(),
        Fig::All(s) => format!("ALL {}", s.shown()),
    }
}

fn strip_expr(e: &Expr) -> &Expr {
    match e {
        Expr::Paren(e) => strip_expr(e),
        e => e,
    }
}

fn strip(c: &Cond) -> &Cond {
    match c {
        Cond::Paren(c) => strip(c),
        c => c,
    }
}

fn operand_int(o: &Operand) -> Option<i64> {
    match o {
        Operand::Num(n) if n.val.scale == 0 => n.val.v.to_i64(),
        Operand::Fig(Fig::Zero) => Some(0),
        _ => None,
    }
}

fn const_dec(e: &Expr) -> Option<Dec> {
    match e {
        Expr::Paren(e) => const_dec(e),
        Expr::Neg(e) => const_dec(e).map(|v| v.neg()),
        Expr::Op(Operand::Num(n)) => Some(n.val.clone()),
        Expr::Op(Operand::Fig(Fig::Zero)) => Some(Dec::zero()),
        _ => None,
    }
}

fn const_int(e: &Expr) -> Option<i64> {
    match e {
        Expr::Paren(e) => const_int(e),
        Expr::Neg(e) => const_int(e).map(|v| -v),
        Expr::Op(o) => operand_int(o),
        _ => None,
    }
}

fn combine(a: &Iv, op: char, b: &Iv) -> Iv {
    let pick = |c: Vec<Dec>| -> (Dec, Dec) {
        let mut lo = c[0].clone();
        let mut hi = c[0].clone();
        for x in &c[1..] {
            if x.cmp(&lo) == Ordering::Less {
                lo = x.clone();
            }
            if x.cmp(&hi) == Ordering::Greater {
                hi = x.clone();
            }
        }
        (lo, hi)
    };
    let inexact = a.inexact || b.inexact;
    match op {
        '+' => Iv {
            lo: a.lo.add(&b.lo),
            hi: a.hi.add(&b.hi),
            scale: a.scale.max(b.scale),
            inexact,
        },
        '-' => Iv {
            lo: a.lo.sub(&b.hi),
            hi: a.hi.sub(&b.lo),
            scale: a.scale.max(b.scale),
            inexact,
        },
        '*' => {
            let (lo, hi) = pick(vec![
                a.lo.mul(&b.lo),
                a.lo.mul(&b.hi),
                a.hi.mul(&b.lo),
                a.hi.mul(&b.hi),
            ]);
            Iv {
                lo,
                hi,
                scale: a.scale + b.scale,
                inexact,
            }
        }
        _ => {
            // The largest quotient: the largest dividend over the smallest
            // divisor that is not zero.
            let big = if a.lo.abs().cmp(&a.hi.abs()) == Ordering::Greater {
                a.lo.abs()
            } else {
                a.hi.abs()
            };
            let fixed = b.lo.cmp(&b.hi) == Ordering::Equal && !b.lo.is_zero();
            let m = if fixed {
                let q = big.div(&b.lo.abs()).unwrap_or_else(Dec::zero);
                // One unit above, since the division itself truncates.
                q.add(&Dec {
                    v: BigInt::from_i64(1),
                    scale: q.scale,
                })
            } else {
                let spans_small = b.lo.cmp(&Dec::from_i64(1)) != Ordering::Greater
                    && b.hi.cmp(&Dec::from_i64(-1)) != Ordering::Less;
                if spans_small {
                    big.mul(&pow10(b.scale.max(b.lo.scale).max(b.hi.scale)))
                } else {
                    let small = if b.lo.abs().cmp(&b.hi.abs()) == Ordering::Less {
                        b.lo.abs()
                    } else {
                        b.hi.abs()
                    };
                    let q = big.div(&small).unwrap_or_else(Dec::zero);
                    q.add(&Dec {
                        v: BigInt::from_i64(1),
                        scale: q.scale,
                    })
                }
            };
            let nonneg = !a.lo.is_neg() && !b.lo.is_neg();
            Iv {
                lo: if nonneg { Dec::zero() } else { m.neg() },
                hi: m,
                scale: a.scale.max(b.scale),
                inexact: true,
            }
        }
    }
}

fn some<'a>(b: &'a Option<Vec<Stmt>>, out: &mut Vec<&'a Vec<Stmt>>) {
    if let Some(b) = b {
        out.push(b);
    }
}

/// The statement lists nested in a statement.
/// The file whose record a reference names.
fn f_of(p: &Program, r: &Ref) -> usize {
    match p.items[r.item].section {
        Section::File(f) => f,
        _ => unreachable!("WRITE and REWRITE name a record of a file"),
    }
}

/// True when a statement among these, or among those inside them, is a
/// READ of the file.
fn reads_file(stmts: &[Stmt], f: usize) -> bool {
    stmts.iter().any(|s| {
        matches!(&s.kind, S::Read { file, .. } if *file == f)
            || blocks(&s.kind).into_iter().any(|b| reads_file(b, f))
    })
}

pub fn blocks(k: &S) -> Vec<&Vec<Stmt>> {
    let mut out: Vec<&Vec<Stmt>> = Vec::new();
    match k {
        S::Compute {
            on_error,
            not_error,
            ..
        } => {
            some(on_error, &mut out);
            some(not_error, &mut out);
        }
        S::Arith(a) => {
            some(&a.on_error, &mut out);
            some(&a.not_error, &mut out);
        }
        S::If(_, t, e) => {
            out.push(t);
            some(e, &mut out);
        }
        S::Evaluate { whens, other, .. } => {
            for (_, b) in whens {
                out.push(b);
            }
            some(other, &mut out);
        }
        S::PerformInline(b, _) => out.push(b),
        S::Read {
            at_end, not_at_end, ..
        } => {
            some(at_end, &mut out);
            some(not_at_end, &mut out);
        }
        S::Write {
            invalid,
            not_invalid,
            ..
        }
        | S::Rewrite {
            invalid,
            not_invalid,
            ..
        }
        | S::Delete {
            invalid,
            not_invalid,
            ..
        } => {
            some(invalid, &mut out);
            some(not_invalid, &mut out);
        }
        S::Validate {
            invalid,
            not_invalid,
            ..
        } => {
            out.push(invalid);
            out.push(not_invalid);
        }
        S::Call {
            on_exception,
            not_exception,
            ..
        } => {
            some(on_exception, &mut out);
            some(not_exception, &mut out);
        }
        S::StringInto {
            overflow,
            not_overflow,
            ..
        } => {
            some(overflow, &mut out);
            some(not_overflow, &mut out);
        }
        _ => {}
    }
    out
}

pub fn expr_refs<'e>(e: &'e Expr, out: &mut Vec<&'e Ref>) {
    match e {
        Expr::Op(Operand::Ref(r)) => out.push(r),
        Expr::Op(_) => {}
        Expr::Neg(e) | Expr::Paren(e) => expr_refs(e, out),
        Expr::Bin(a, _, b) | Expr::Mod(a, b) => {
            expr_refs(a, out);
            expr_refs(b, out);
        }
    }
}

pub fn cond_refs<'e>(c: &'e Cond, out: &mut Vec<&'e Ref>) {
    match c {
        Cond::Rel(l, _, r) => {
            expr_refs(l, out);
            expr_refs(r, out);
        }
        Cond::Numeric(r, _) | Cond::Name(_, r) => out.push(r),
        Cond::Sign(e, _, _) => expr_refs(e, out),
        Cond::Not(c) | Cond::Paren(c) => cond_refs(c, out),
        Cond::And(a, b) | Cond::Or(a, b) => {
            cond_refs(a, out);
            cond_refs(b, out);
        }
    }
}
