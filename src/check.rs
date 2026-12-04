// SPDX-License-Identifier: AGPL-3.0-only
//! The eight checks. One walk over the program follows control as COBOL
//! does (falling through paragraphs, into performed ones, round loops and
//! along GO TO) and carries what is known at each statement.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::ast::*;
use crate::diag::{Diag, Level, Options, Sev, CHECKS, GNUCOBOL};
use crate::num::{BigInt, Dec};

/// A range check to be generated before a statement.
#[derive(Clone, Debug)]
pub struct Guard {
    pub var: Ref,
    pub off: i64,
    pub max: u32,
    pub table: String,
}

impl PartialEq for Guard {
    fn eq(&self, o: &Guard) -> bool {
        self.var.item == o.var.item
            && self.off == o.off
            && self.max == o.max
            && self.table == o.table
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
    fn all(&self, off: usize, len: usize) -> bool {
        (off..off + len).all(|i| self.get(i))
    }
    fn and(&mut self, o: &Bits) {
        for (a, b) in self.0.iter_mut().zip(&o.0) {
            *a &= *b;
        }
    }
}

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
    /// on some path: the line and the statement.
    unchecked: BTreeMap<ItemId, (Line, String)>,
    /// Whole-number items known to lie in a range.
    ranges: BTreeMap<ItemId, (i64, i64)>,
    /// Elements of tables stored through a subscript that is not a
    /// literal, on every path: the table item and the subscripts as they
    /// stand. Dropped when a subscript item changes.
    elems: BTreeSet<Elem>,
}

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
    for (k, v) in &b.unchecked {
        let e = s.unchecked.entry(*k).or_insert_with(|| v.clone());
        if v.0 < e.0 {
            *e = v.clone();
        }
    }
    s.elems = a.elems.intersection(&b.elems).cloned().collect();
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
    Other,
}

enum Body<'a> {
    Inline(&'a [Stmt]),
    Paras(usize, usize),
}

struct C<'a> {
    p: &'a Program,
    sev: Sev,
    keep_gnucobol_rounding: bool,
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
    cur_para: usize,
    /// Statements the walk has reached, by id.
    reached: Vec<bool>,
    stack: Vec<usize>,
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
pub fn check_with(p: &Program, options: &Options) -> Analysis {
    let level = options.level;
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
    let mut c = C {
        p,
        sev: level.finding(p.neo),
        keep_gnucobol_rounding: options.keep_gnucobol_rounding,
        diags: Vec::new(),
        guards: HashMap::new(),
        view_disc,
        is_disc,
        jumps: Jumps::default(),
        frames: Vec::new(),
        altered: HashMap::new(),
        cur_para: 0,
        reached: vec![false; p.next_stmt_id],
        stack: Vec::new(),
    };
    c.syntactic();

    let mut init = State {
        dead: false,
        assigned: Bits::new(p.storage, false),
        validated: Bits::new(n, false),
        disc: Bits::new(n, false),
        unchecked: BTreeMap::new(),
        ranges: BTreeMap::new(),
        elems: BTreeSet::new(),
    };
    for (id, it) in p.items.iter().enumerate() {
        if it.value.is_some() {
            for (off, len) in c.cells(id) {
                init.assigned.set_range(off, len);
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
        top.assigned = Bits::new(p.storage, true);
        top.validated = Bits::new(n, true);
        top.disc = Bits::new(n, true);
        for q in 0..p.paras.len() {
            c.cur_para = q;
            c.sweep(&p.paras[q].stmts, &top);
        }
    }
    let mut diags = c.diags;
    diags.sort_by(|a, b| (a.line, a.code, &a.msg).cmp(&(b.line, b.code, &b.msg)));
    Analysis {
        diags,
        guards: c.guards,
    }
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
                if it.usage == Usage::Comp3 {
                    " COMP-3"
                } else {
                    ""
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
    }

    fn syntactic_block(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            match &s.kind {
                S::GoTo(t) => {
                    let n = self.p.paras[*t].name.clone();
                    self.report(
                        2,
                        s.line,
                        format!("GO TO {}: control leaves here and does not come back", n),
                        "use PERFORM for a call, an inline PERFORM ... END-PERFORM for a loop, or IF / EVALUATE for a branch".into(),
                    );
                }
                S::Alter(a, b) => {
                    self.altered.entry(*a).or_default().push(*b);
                    let (a, b) = (self.p.paras[*a].name.clone(), self.p.paras[*b].name.clone());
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
                    let (msg, fix) = if self.keep_gnucobol_rounding {
                        (
                            format!("{}. The statement is left as written (--keep-gnucobol-rounding), so compiled by GnuCOBOL 3.2 it will not round", what),
                            "write ROUNDED MODE IS NEAREST-AWAY-FROM-ZERO, or use COMPUTE ... ROUNDED, to have it rounded".to_string(),
                        )
                    } else {
                        (
                            format!("{}. COBOL Neo writes it with ROUNDED MODE IS NEAREST-AWAY-FROM-ZERO, which is what ROUNDED means, so the translation rounds where the original compiled by GnuCOBOL 3.2 does not", what),
                            "to have the statement written as it stands, use --keep-gnucobol-rounding".to_string(),
                        )
                    };
                    let d = Diag {
                        line: s.line,
                        sev: Sev::Note,
                        code: GNUCOBOL,
                        msg,
                        fix,
                    };
                    if !self.diags.contains(&d) {
                        self.diags.push(d);
                    }
                }
                S::PerformPara(a, Some(b), _) => {
                    let (a, b) = (self.p.paras[*a].name.clone(), self.p.paras[*b].name.clone());
                    self.report(
                        2,
                        s.line,
                        format!("PERFORM {} THRU {}: what runs depends on the order of the paragraphs in between", a, b),
                        "PERFORM each paragraph by name, or move the statements into one paragraph and PERFORM that".to_string(),
                    );
                }
                _ => {}
            }
            for b in blocks(&s.kind) {
                self.syntactic_block(b);
            }
        }
    }

    // ---- ranges ----

    fn default_range(&self, id: ItemId) -> Option<(i64, i64)> {
        match self.p.items[id].kind {
            Kind::Num {
                digits,
                scale: 0,
                signed,
            } => {
                let hi = 10i64.pow(digits) - 1;
                Some((if signed { -hi } else { 0 }, hi))
            }
            _ => None,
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

    /// Narrow the state by a condition known to be true or false.
    fn refine(&self, st: &mut State, c: &Cond, truth: bool) {
        match c {
            Cond::Paren(c) => self.refine(st, c, truth),
            Cond::Not(c) => self.refine(st, c, !truth),
            Cond::And(a, b) if truth => {
                self.refine(st, a, true);
                self.refine(st, b, true);
            }
            Cond::Or(a, b) if !truth => {
                self.refine(st, a, false);
                self.refine(st, b, false);
            }
            Cond::Rel(l, op, r) => {
                let op = if truth { *op } else { op.negate() };
                if let (Some(v), Some(k)) = (self.simple_var(l), const_int(r)) {
                    self.apply(st, v, op, k);
                } else if let (Some(k), Some(v)) = (const_int(l), self.simple_var(r)) {
                    let flipped = match op {
                        RelOp::Lt => RelOp::Gt,
                        RelOp::Le => RelOp::Ge,
                        RelOp::Gt => RelOp::Lt,
                        RelOp::Ge => RelOp::Le,
                        o => o,
                    };
                    self.apply(st, v, flipped, k);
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
            st.unchecked.remove(&r.item);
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
                    } else if guardable {
                        let g = Guard {
                            var: (**v).clone(),
                            off: *off,
                            max: n as u32,
                            table: tname.clone(),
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

    fn read(&mut self, r: &Ref, st: &State, sid: usize, guardable: bool, how: Use) {
        self.subscripts(r, st, sid, guardable);
        let it = &self.p.items[r.item];
        // 5: read before any value.
        let key = esubs(r);
        let has_value = if r.subs.is_empty() {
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
        // 3: an UNTRUSTED record, not yet through VALIDATE.
        let root = self.p.root(r.item);
        if how == Use::Source && self.p.items[root].untrusted && !st.validated.get(r.item) {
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
        }
    }

    fn eval_cond(&mut self, c: &Cond, st: &State, sid: usize, guardable: bool) {
        match c {
            Cond::Rel(l, _, r) => {
                self.read_expr(l, st, sid, guardable, Use::Other);
                self.read_expr(r, st, sid, guardable, Use::Other);
            }
            Cond::Numeric(r, _) | Cond::Name(_, r) => self.read(r, st, sid, guardable, Use::Other),
            Cond::Sign(e, _, _) => self.read_expr(e, st, sid, guardable, Use::Other),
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
        if test_after || !var.subs.is_empty() || self.default_range(var.item).is_none() {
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
            Body::Paras(a, z) if a == z => Some(&self.p.paras[*a].stmts),
            _ => None,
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
                S::Compute {
                    targets,
                    on_error: None,
                    ..
                } => stored.extend(targets.iter().map(|t| &t.r)),
                S::Arith(a) if a.on_error.is_none() => {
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
                S::GoTo(_) | S::StopRun | S::Goback => return,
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
                    if scale == 0 && r.subs.is_empty() {
                        if let Some((lo, hi)) = self.range(st, r.item) {
                            return Some(Iv {
                                lo: Dec::from_i64(lo),
                                hi: Dec::from_i64(hi),
                                scale: 0,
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
        }
    }

    /// The range a whole-number item is known to have after a value in
    /// `iv` is stored into it whole: none if anything could be cut off.
    fn kept_range(&self, iv: Option<&Iv>, t: &Ref) -> Option<(i64, i64)> {
        let (iv, (lo, hi)) = (iv?, self.default_range(t.item)?);
        if iv.scale != 0 || iv.inexact || !t.subs.is_empty() {
            return None;
        }
        let whole = |d: &Dec| d.to_scale(0, crate::num::Round::Truncation).0.to_i64();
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
        let (digits, scale, signed) = match self.p.items[t.item].kind {
            Kind::Num {
                digits,
                scale,
                signed,
            } => (digits, scale, signed),
            _ => return,
        };
        if truncated {
            return;
        }
        let tn = t.text.clone();
        let pic = self.pic(t.item);
        let frac_loss = iv.inexact || iv.scale > scale;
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
            self.report(
                1,
                line,
                format!("{} can be negative, but {} ({}) is unsigned: the sign is dropped without notice", what, tn, pic),
                format!("declare {} with S, or write TRUNCATED after {} to drop the sign on purpose", tn, tn),
            );
        }
    }

    fn check_move_types(&mut self, src: &Operand, dst: &Ref) {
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
                format!("the alphanumeric literal \"{}\" is moved to the numeric item {} ({})", s, dn, self.pic(dst.item)),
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
        for (item, (line, what)) in st.unchecked.clone() {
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

    fn walk_para(&mut self, q: usize, st: State) -> State {
        let saved = self.cur_para;
        self.cur_para = q;
        let p = self.p;
        let out = self.walk_block(&p.paras[q].stmts, st);
        self.cur_para = saved;
        out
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
                self.walk_stmt(s, top.clone());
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

    fn io(&mut self, f: usize, line: Line, what: String, st: &mut State) {
        let status = match &self.p.files[f].status {
            Some(s) => s.item,
            None => return,
        };
        if let Some((l0, w0)) = st.unchecked.get(&status).cloned() {
            let sn = self.name(status).to_string();
            self.report(
                6,
                l0,
                format!(
                    "{}: {} is not looked at before {} at line {} sets it again",
                    w0, sn, what, line
                ),
                format!(
                    "test {} after the statement (IF {} NOT = \"00\" ...)",
                    sn, sn
                ),
            );
        }
        self.store_item(status, false, st);
        st.unchecked.insert(status, (line, what));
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
            self.read_operand(by, &st, sid, true, Use::Source);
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
            if let (Some(a), Some(b), true, true) = (
                operand_int(from),
                operand_int(by),
                kept,
                var.subs.is_empty(),
            ) {
                if b != 0 && self.default_range(var.item).is_some() {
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
                        self.default_range(var.item),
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
                if let PerfCtl::Varying { var, .. } = ctl {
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
                S::Write { rec, from } | S::Rewrite { rec, from } => {
                    (from.is_some() && hits(rec))
                        || match self.p.items[rec.item].section {
                            Section::File(f) => {
                                self.p.files[f].status.as_ref().map(hits).unwrap_or(false)
                            }
                            _ => false,
                        }
                }
                S::SetTrue(l) => l.iter().any(|(_, r)| hits(r)),
                S::PerformInline(_, PerfCtl::Varying { var, .. })
                | S::PerformPara(_, _, PerfCtl::Varying { var, .. }) => hits(var),
                S::GoTo(_) => true,
                _ => false,
            };
            if direct {
                return true;
            }
            if let S::PerformPara(a, z, _) = &s.kind {
                for q in *a..=z.unwrap_or(*a) {
                    if !seen.contains(&q) {
                        seen.push(q);
                        if self.assigns(&self.p.paras[q].stmts, item, seen) {
                            return true;
                        }
                    }
                }
            }
            if blocks(&s.kind)
                .into_iter()
                .any(|b| self.assigns(b, item, seen))
            {
                return true;
            }
        }
        false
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
                    if let (Some(r), None) = (keep, on_error) {
                        st.ranges.insert(t.r.item, r);
                    }
                }
                let a = self.branch(on_error, &st);
                let b = self.branch(not_error, &st);
                join(&a, &b)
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
                    kept.push(if a.on_error.is_none() {
                        self.kept_range(iv.as_ref(), &t.r)
                    } else {
                        None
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
                let x = self.branch(&a.on_error, &st);
                let y = self.branch(&a.not_error, &st);
                join(&x, &y)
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
                let mut inner = st.clone();
                if let EvalSubject::Expr(e) = subject {
                    self.read_expr(e, &st, sid, true, Use::Other);
                    let mut refs = Vec::new();
                    expr_refs(e, &mut refs);
                    for r in refs {
                        st.unchecked.remove(&r.item);
                        inner.unchecked.remove(&r.item);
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
                                self.read_expr(lo, &inner, sid, false, Use::Other);
                                if let Some(hi) = hi {
                                    self.read_expr(hi, &inner, sid, false, Use::Other);
                                }
                            }
                            WhenItem::Any => {}
                        }
                    }
                }
                let mut out: Option<State> = None;
                for (items, body) in whens {
                    let mut b = inner.clone();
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
                let o = match other {
                    Some(b) => self.walk_block(b, inner.clone()),
                    None => inner.clone(),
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
            S::Alter(..) | S::Exit | S::Continue | S::ReturnCode(_) => st,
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
                at_end,
                not_at_end,
            } => {
                let what = format!("READ {}", self.p.files[*file].name);
                self.io(*file, s.line, what, &mut st);
                for r in self.p.files[*file].records.clone() {
                    self.store_item(r, false, &mut st);
                }
                if let Some(r) = into {
                    self.store(r, &mut st, sid);
                }
                let a = self.branch(at_end, &st);
                let b = self.branch(not_at_end, &st);
                join(&a, &b)
            }
            S::Write { rec, from } | S::Rewrite { rec, from } => {
                match from {
                    Some(o) => {
                        self.read_operand(o, &st, sid, true, Use::Other);
                        self.store(rec, &mut st, sid);
                    }
                    None => self.read(rec, &st, sid, true, Use::Other),
                }
                if let Section::File(f) = self.p.items[rec.item].section {
                    let verb = if matches!(s.kind, S::Write { .. }) {
                        "WRITE"
                    } else {
                        "REWRITE"
                    };
                    self.io(f, s.line, format!("{} {}", verb, rec.text), &mut st);
                }
                st
            }
            S::Display(ops, _) => {
                for o in ops {
                    self.read_operand(o, &st, sid, true, Use::Other);
                }
                st
            }
            S::StopRun | S::Goback => {
                self.program_end(&st, s.line);
                st.dead = true;
                st
            }
            S::SetTrue(list) => {
                for (_, r) in list {
                    self.store(r, &mut st, sid);
                }
                st
            }
            S::Validate {
                target,
                invalid,
                not_invalid,
            } => {
                let bad = self.walk_block(invalid, st.clone());
                let mut ok = st.clone();
                for id in self.p.validate_set(target.item) {
                    ok.validated.set(id, true);
                    // A RANGE that VALIDATE has tested is known from here on.
                    if let (Some((lo, hi)), Some(_)) =
                        (&self.p.items[id].range, self.default_range(id))
                    {
                        let whole = |d: &Dec| d.to_scale(0, crate::num::Round::Truncation);
                        let ((a, cut), (b, _)) = (whole(&lo.val), whole(&hi.val));
                        if let (Some(a), Some(b)) = (a.to_i64(), b.to_i64()) {
                            // A low bound with a fraction rounds up.
                            ok.ranges
                                .insert(id, (if cut && !lo.val.is_neg() { a + 1 } else { a }, b));
                        }
                    }
                }
                let ok = self.walk_block(not_invalid, ok);
                join(&bad, &ok)
            }
        }
    }
}

/// ROUNDED with no MODE on a COMP-3 receiver: what GnuCOBOL 3.2 does not
/// round in an ADD or SUBTRACT without GIVING.
pub fn rounding_mode_missing(p: &Program, t: &Target) -> bool {
    p.items[t.r.item].usage == Usage::Comp3
        && t.rounded == Some(crate::num::Round::NearestAwayFromZero)
        && !t.mode_written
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
        Fig::All(s) => format!("ALL \"{}\"", s),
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
        S::Validate {
            invalid,
            not_invalid,
            ..
        } => {
            out.push(invalid);
            out.push(not_invalid);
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
        Expr::Bin(a, _, b) => {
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
