// SPDX-License-Identifier: AGPL-3.0-only
//! Neo to plain COBOL, still as a tree: VALIDATE becomes class and range
//! tests, subscripts that could not be decided get a range check in front
//! of their statement, and the Neo marks are dropped. What comes out uses
//! nothing but COBOL: no runtime library, no CALL.

use crate::ast::*;
use crate::check::Analysis;
use crate::num::Dec;

/// The exit status of a program stopped by a generated subscript check.
pub const GUARD_RETURN_CODE: i32 = 16;

pub fn lower(p: &Program, a: &Analysis) -> Program {
    lower_with(p, a, false)
}

/// `keep_rounding`: leave ROUNDED on ADD and SUBTRACT into COMP-3 as written.
pub fn lower_with(p: &Program, a: &Analysis, keep_rounding: bool) -> Program {
    let mut out = p.clone();
    let mut l = L {
        a,
        flag: None,
        keep_rounding,
    };
    let paras = std::mem::take(&mut out.paras);
    let mut lowered = Vec::new();
    for mut para in paras {
        let stmts = std::mem::take(&mut para.stmts);
        para.stmts = l.block(&mut out, stmts);
        lowered.push(para);
    }
    out.paras = lowered;
    out.neo = false;
    // UNTRUSTED and the discriminators stay on the items: the writer does
    // not print them, and the interpreter's monitor goes by them.
    for it in out.items.iter_mut() {
        it.range = None;
    }
    out
}

struct L<'a> {
    a: &'a Analysis,
    flag: Option<ItemId>,
    keep_rounding: bool,
}

fn name_taken(p: &Program, name: &str) -> bool {
    p.items.iter().any(|i| i.name.eq_ignore_ascii_case(name))
        || p.conds.iter().any(|c| c.name.eq_ignore_ascii_case(name))
        || p.paras.iter().any(|q| q.name.eq_ignore_ascii_case(name))
        || p.files.iter().any(|f| f.name.eq_ignore_ascii_case(name))
        || p.name.eq_ignore_ascii_case(name)
}

/// A reference to an item by name, qualified if the name alone is not enough.
pub fn name_ref(p: &Program, id: ItemId, line: Line) -> Ref {
    let name = p.items[id].name.clone();
    let same = p
        .items
        .iter()
        .filter(|i| i.name.eq_ignore_ascii_case(&name))
        .count()
        + p.conds
            .iter()
            .filter(|c| c.name.eq_ignore_ascii_case(&name))
            .count();
    let quals = if same > 1 {
        p.ancestors(id)
            .into_iter()
            .filter(|&a| !p.items[a].is_filler())
            .map(|a| p.items[a].name.clone())
            .collect()
    } else {
        Vec::new()
    };
    Ref {
        item: id,
        text: name,
        quals,
        subs: Vec::new(),
        line,
        refmod: None,
        part: None,
    }
}

fn num(v: i64) -> Expr {
    Expr::Op(Operand::Num(NumLit {
        text: v.to_string(),
        val: Dec::from_i64(v),
    }))
}

impl<'a> L<'a> {
    fn flag(&mut self, p: &mut Program) -> ItemId {
        if let Some(f) = self.flag {
            return f;
        }
        let mut name = "NEO-VALID-FLAG".to_string();
        let mut k = 1;
        while name_taken(p, &name) {
            k += 1;
            name = format!("NEO-VALID-FLAG-{}", k);
        }
        let id = p.items.len();
        p.items.push(Item {
            line: 0,
            level: 1,
            name,
            parent: None,
            children: Vec::new(),
            pic: Some("X".into()),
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
            offset: p.storage,
            size: 1,
            generated: true,
            edit: None,
        });
        p.storage += 1;
        p.working.push(id);
        p.has_working = true;
        self.flag = Some(id);
        id
    }

    /// A comparison GnuCOBOL 3.2 decides wrongly is written as one that
    /// says the same and that it decides rightly, unless asked not to.
    fn cond(&self, p: &Program, c: Cond) -> Cond {
        if self.keep_rounding {
            return c;
        }
        match c {
            Cond::Rel(l, op, r) => match crate::check::miscompared(p, &l, op, &r) {
                Some(better) => better,
                None => Cond::Rel(l, op, r),
            },
            Cond::Not(c) => Cond::Not(Box::new(self.cond(p, *c))),
            Cond::Paren(c) => Cond::Paren(Box::new(self.cond(p, *c))),
            Cond::And(a, b) => Cond::And(Box::new(self.cond(p, *a)), Box::new(self.cond(p, *b))),
            Cond::Or(a, b) => Cond::Or(Box::new(self.cond(p, *a)), Box::new(self.cond(p, *b))),
            Cond::Name(cid, r) => match crate::check::name_as_cond(p, cid, &r) {
                Some(c) => self.cond(p, c),
                None => Cond::Name(cid, r),
            },
            c => c,
        }
    }

    fn ctl(&self, p: &Program, ctl: PerfCtl) -> PerfCtl {
        match ctl {
            PerfCtl::Until(c, after) => PerfCtl::Until(self.cond(p, c), after),
            PerfCtl::Varying {
                var,
                from,
                by,
                until,
                test_after,
            } => PerfCtl::Varying {
                var,
                from,
                by,
                until: self.cond(p, until),
                test_after,
            },
            ctl => ctl,
        }
    }

    fn opt(&mut self, p: &mut Program, b: Option<Vec<Stmt>>) -> Option<Vec<Stmt>> {
        b.map(|b| self.block(p, b))
    }

    fn block(&mut self, p: &mut Program, stmts: Vec<Stmt>) -> Vec<Stmt> {
        let mut out = Vec::new();
        for mut s in stmts {
            if let Some(gs) = self.a.guards.get(&s.id) {
                for g in gs {
                    out.push(guard(p, g, s.line));
                }
            }
            let line = s.line;
            s.kind = match s.kind {
                S::Validate {
                    target,
                    invalid,
                    not_invalid,
                } => {
                    let invalid = self.block(p, invalid);
                    let not_invalid = self.block(p, not_invalid);
                    let mut seq = self.validate(p, &target, invalid, not_invalid, line);
                    if let Some(last) = seq.last_mut() {
                        last.period = s.period;
                    }
                    out.extend(seq);
                    continue;
                }
                S::Move(src, dst) => S::Move(src, dst),
                S::Compute {
                    targets,
                    expr,
                    on_error,
                    not_error,
                } => S::Compute {
                    targets: plain(targets),
                    expr,
                    on_error: self.opt(p, on_error),
                    not_error: self.opt(p, not_error),
                },
                S::Arith(mut a) => {
                    a.targets = plain(a.targets);
                    // GnuCOBOL 3.2 does not round an ADD or SUBTRACT into a
                    // COMP-3 item when ROUNDED has no MODE (it cuts the
                    // fraction off). Unless asked to leave it, the mode
                    // ROUNDED means is written out, which it does honour.
                    if !self.keep_rounding && crate::check::needs_rounding_mode(p, &a) {
                        for t in a.targets.iter_mut() {
                            if crate::check::rounding_mode_missing(p, t) {
                                t.mode_written = true;
                            }
                        }
                    }
                    // Nor does it round to even there: a half goes away
                    // from zero. With GIVING it rounds as asked, and
                    // `ADD a TO t` is `ADD a TO t GIVING t`.
                    if !self.keep_rounding
                        && a.targets.len() == 1
                        && crate::check::rounds_to_even_wrongly(p, &a)
                    {
                        a.second = Some(Operand::Ref(a.targets[0].r.clone()));
                        a.giving = true;
                    }
                    a.on_error = self.opt(p, a.on_error);
                    a.not_error = self.opt(p, a.not_error);
                    S::Arith(a)
                }
                S::If(c, t, e) => S::If(self.cond(p, c), self.block(p, t), self.opt(p, e)),
                S::Evaluate {
                    subject,
                    whens,
                    other,
                } => {
                    // A WHEN with a range GnuCOBOL 3.2 decides wrongly: the
                    // whole EVALUATE is written as EVALUATE TRUE over the
                    // comparisons, which `cond` then puts right.
                    let rewritten = if self.keep_rounding {
                        None
                    } else {
                        crate::check::whens_as_conds(p, &subject, &whens)
                    };
                    let (subject, whens) = match rewritten {
                        Some(ws) => (
                            EvalSubject::True,
                            ws.into_iter()
                                .zip(whens)
                                .map(|(w, (_, b))| (w, b))
                                .collect::<Vec<_>>(),
                        ),
                        None => (subject, whens),
                    };
                    S::Evaluate {
                        subject,
                        whens: whens
                            .into_iter()
                            .map(|(w, b)| {
                                let w = w
                                    .into_iter()
                                    .map(|i| match i {
                                        WhenItem::Cond(c) => WhenItem::Cond(self.cond(p, c)),
                                        i => i,
                                    })
                                    .collect();
                                (w, self.block(p, b))
                            })
                            .collect(),
                        other: self.opt(p, other),
                    }
                }
                S::PerformInline(b, ctl) => {
                    let ctl = self.ctl(p, ctl);
                    S::PerformInline(self.block(p, b), ctl)
                }
                S::PerformPara(a, z, ctl) => S::PerformPara(a, z, self.ctl(p, ctl)),
                S::Read {
                    file,
                    into,
                    key,
                    at_end,
                    not_at_end,
                } => S::Read {
                    file,
                    into,
                    key,
                    at_end: self.opt(p, at_end),
                    not_at_end: self.opt(p, not_at_end),
                },
                S::Write {
                    rec,
                    from,
                    invalid,
                    not_invalid,
                } => S::Write {
                    rec,
                    from,
                    invalid: self.opt(p, invalid),
                    not_invalid: self.opt(p, not_invalid),
                },
                S::Rewrite {
                    rec,
                    from,
                    invalid,
                    not_invalid,
                } => S::Rewrite {
                    rec,
                    from,
                    invalid: self.opt(p, invalid),
                    not_invalid: self.opt(p, not_invalid),
                },
                S::Delete {
                    file,
                    invalid,
                    not_invalid,
                } => S::Delete {
                    file,
                    invalid: self.opt(p, invalid),
                    not_invalid: self.opt(p, not_invalid),
                },
                S::Call {
                    target,
                    args,
                    on_exception,
                    not_exception,
                } => S::Call {
                    target,
                    args,
                    on_exception: self.opt(p, on_exception),
                    not_exception: self.opt(p, not_exception),
                },
                S::StringInto {
                    groups,
                    into,
                    pointer,
                    overflow,
                    not_overflow,
                } => S::StringInto {
                    groups,
                    into,
                    pointer,
                    overflow: self.opt(p, overflow),
                    not_overflow: self.opt(p, not_overflow),
                },
                k => k,
            };
            out.push(s);
        }
        out
    }

    /// VALIDATE as COBOL: every numeric item must be NUMERIC, and then every
    /// item with a RANGE must lie in it.
    fn validate(
        &mut self,
        p: &mut Program,
        target: &Ref,
        invalid: Vec<Stmt>,
        not_invalid: Vec<Stmt>,
        line: Line,
    ) -> Vec<Stmt> {
        let flag = self.flag(p);
        let flag_ref = name_ref(p, flag, line);
        let set = |p: &mut Program, v: &str| {
            p.new_stmt(
                line,
                S::Move(Operand::Str(v.into()), vec![(flag_ref.clone(), false)]),
            )
        };
        let fields: Vec<ItemId> = p
            .validate_set(target.item)
            .into_iter()
            .filter(|&id| p.items[id].is_num() && !p.items[id].is_filler())
            .collect();
        let mut out = vec![set(p, "Y")];
        for &f in &fields {
            let no = set(p, "N");
            let test = match (p.items[f].usage, &p.items[f].kind) {
                // Every value of the bytes of a binary item is a number,
                // but not every one is a number its PICTURE has digits
                // for: that is what is tested.
                (
                    Usage::Binary,
                    Kind::Num {
                        digits,
                        scale,
                        signed,
                    },
                ) => {
                    let (int, frac) = ((digits - scale) as usize, *scale as usize);
                    let mut top = "9".repeat(int.max(1));
                    if int == 0 {
                        top = "0".to_string();
                    }
                    if frac > 0 {
                        top.push('.');
                        top.push_str(&"9".repeat(frac));
                    }
                    let lit = |text: String| {
                        Expr::Op(Operand::Num(NumLit {
                            val: crate::num::Dec::parse(&text).expect("a number"),
                            text,
                        }))
                    };
                    let r = || Expr::Op(Operand::Ref(name_ref(p, f, line)));
                    let above = Cond::Rel(r(), RelOp::Gt, lit(top.clone()));
                    if *signed {
                        Cond::Or(
                            Box::new(Cond::Rel(r(), RelOp::Lt, lit(format!("-{}", top)))),
                            Box::new(above),
                        )
                    } else {
                        above
                    }
                }
                _ => Cond::Numeric(name_ref(p, f, line), true),
            };
            out.push(p.new_stmt(line, S::If(test, vec![no], None)));
        }
        let mut ranges = Vec::new();
        for &f in &fields {
            if let Some((lo, hi)) = p.items[f].range.clone() {
                let r = || Expr::Op(Operand::Ref(name_ref(p, f, line)));
                let test = Cond::Or(
                    Box::new(Cond::Rel(r(), RelOp::Lt, Expr::Op(Operand::Num(lo)))),
                    Box::new(Cond::Rel(r(), RelOp::Gt, Expr::Op(Operand::Num(hi)))),
                );
                let test = self.cond(p, test);
                let no = set(p, "N");
                ranges.push(p.new_stmt(line, S::If(test, vec![no], None)));
            }
        }
        let is = |v: &str| {
            Cond::Rel(
                Expr::Op(Operand::Ref(flag_ref.clone())),
                RelOp::Eq,
                Expr::Op(Operand::Str(v.into())),
            )
        };
        if !ranges.is_empty() {
            out.push(p.new_stmt(line, S::If(is("Y"), ranges, None)));
        }
        out.push(p.new_stmt(line, S::Passed(target.item, flag)));
        let els = if not_invalid.is_empty() {
            None
        } else {
            Some(not_invalid)
        };
        out.push(p.new_stmt(line, S::If(is("N"), invalid, els)));
        out
    }
}

/// The TRUNCATED marks stay on the tree: the writer does not print them,
/// and the interpreter needs them to tell a loss that was asked for.
fn plain(ts: Vec<Target>) -> Vec<Target> {
    ts
}

/// The text a generated check displays before it stops the program.
pub fn guard_message(g: &Guard, line: &str) -> String {
    let sub = if g.off == 0 {
        g.var.text.clone()
    } else {
        format!(
            "{} {} {}",
            g.var.text,
            if g.off < 0 { "-" } else { "+" },
            g.off.abs()
        )
    };
    let plus = |v: &Ref, off: i64| {
        if off == 0 {
            v.text.clone()
        } else {
            format!(
                "{} {} {}",
                v.text,
                if off < 0 { "-" } else { "+" },
                off.abs()
            )
        }
    };
    match &g.kind {
        GuardKind::Subscript => format!(
            "COBOL-NEO: subscript {} is outside 1 to {} of {} (source line {})",
            sub, g.max, g.table, line
        ),
        GuardKind::Start => format!(
            "COBOL-NEO: start {} is outside 1 to {} of {} (source line {})",
            sub, g.max, g.table, line
        ),
        GuardKind::Length(None) => format!(
            "COBOL-NEO: length {} is outside 1 to {} of {} (source line {})",
            sub, g.max, g.table, line
        ),
        GuardKind::Length(Some((s, off))) => format!(
            "COBOL-NEO: length {} from {} is outside the {} characters of {} (source line {})",
            sub,
            plus(s, *off),
            g.max,
            g.table,
            line
        ),
        GuardKind::Occurrences(least) => format!(
            "COBOL-NEO: {} is outside {} to {}, the occurrences of {} (source line {})",
            sub, least, g.max, g.table, line
        ),
    }
}

use crate::check::{Guard, GuardKind};

/// A message as literals short enough that none has to be continued over
/// a line: DISPLAY joins them again.
fn message_parts(msg: &str) -> Vec<Operand> {
    let mut parts: Vec<String> = Vec::new();
    for word in msg.split_inclusive(' ') {
        match parts.last_mut() {
            Some(last) if last.len() + word.len() <= 40 => last.push_str(word),
            _ => parts.push(word.to_string()),
        }
    }
    parts.into_iter().map(|s| Operand::Str(s.into())).collect()
}

fn guard(p: &mut Program, g: &Guard, line: Line) -> Stmt {
    let sub = || {
        let v = Expr::Op(Operand::Ref(g.var.clone()));
        if g.off == 0 {
            v
        } else {
            Expr::Bin(
                Box::new(v),
                if g.off < 0 { '-' } else { '+' },
                Box::new(num(g.off.abs())),
            )
        }
    };
    // With a start that is an item, the length is held against what is
    // left of the item from there: start + length - 1 within `max`.
    let past = match &g.kind {
        GuardKind::Length(Some((s, off))) => {
            let start = Expr::Op(Operand::Ref(s.clone()));
            let sum = Expr::Bin(Box::new(sub()), '+', Box::new(start));
            Cond::Rel(sum, RelOp::Gt, num(g.max as i64 + 1 - off))
        }
        _ => Cond::Rel(sub(), RelOp::Gt, num(g.max as i64)),
    };
    // The object of OCCURS DEPENDING ON is held against the least
    // occurrences; an item with no sign is never below none.
    let test = match &g.kind {
        GuardKind::Occurrences(0)
            if matches!(p.items[g.var.item].kind, Kind::Num { signed: false, .. }) =>
        {
            past
        }
        GuardKind::Occurrences(least) => Cond::Or(
            Box::new(Cond::Rel(sub(), RelOp::Lt, num(*least as i64))),
            Box::new(past),
        ),
        _ => Cond::Or(
            Box::new(Cond::Rel(sub(), RelOp::Lt, num(1))),
            Box::new(past),
        ),
    };
    let body = vec![
        p.new_stmt(
            line,
            S::Display(
                message_parts(&guard_message(g, &p.sources.show(line))),
                false,
            ),
        ),
        p.new_stmt(line, S::ReturnCode(GUARD_RETURN_CODE)),
        p.new_stmt(line, S::StopRun),
    ];
    p.new_stmt(line, S::If(test, body, None))
}
