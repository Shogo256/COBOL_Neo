// SPDX-License-Identifier: AGPL-3.0-only
//! A lowered program as fixed-format COBOL, laid out to be read: the
//! original names and level numbers, one statement to a line, nesting shown
//! by indentation, comments kept. Every line written is tied to the line of
//! the source it came from.

use crate::ast::*;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq)]
pub struct MapLine {
    /// The line this came from, in the file it was written in; 0 for a
    /// line with no origin.
    pub source: u32,
    /// The copybook that line is in. None: the source itself.
    pub file: Option<String>,
    /// "source": carried over. "generated": written by COBOL Neo for a Neo
    /// construct on that line. "comment": a comment carried over.
    /// "structure": a header COBOL Neo writes around the program.
    pub kind: &'static str,
}

pub struct Output {
    pub cobol: String,
    /// One entry for each line of `cobol`, in order.
    pub map: Vec<MapLine>,
}

const AREA_A: usize = 7;
const AREA_B: usize = 11;
const WIDTH: usize = 72;

struct E<'a> {
    p: &'a Program,
    lines: Vec<String>,
    map: Vec<MapLine>,
    next_comment: usize,
}

pub fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

fn call_target(t: &CallTarget) -> String {
    match t {
        CallTarget::Literal(name) => quote(name),
        CallTarget::Item(r) => ref_text(r),
    }
}

fn fig(f: &Fig) -> Vec<String> {
    match f {
        Fig::Zero => vec!["ZERO".into()],
        Fig::Space => vec!["SPACES".into()],
        Fig::High => vec!["HIGH-VALUES".into()],
        Fig::Low => vec!["LOW-VALUES".into()],
        Fig::Quote => vec!["QUOTE".into()],
        Fig::All(s) => vec!["ALL".into(), s.quoted()],
    }
}

fn lit(l: &Lit) -> Vec<String> {
    match l {
        Lit::Num(n) => vec![n.text.clone()],
        Lit::Str(s) => vec![s.quoted()],
        Lit::Fig(f) => fig(f),
    }
}

pub fn ref_text(r: &Ref) -> String {
    let mut s = r.text.clone();
    for q in &r.quals {
        s.push_str(" OF ");
        s.push_str(q);
    }
    if !r.subs.is_empty() {
        let subs: Vec<String> = r
            .subs
            .iter()
            .map(|sub| match sub {
                Sub::Lit(v) => v.to_string(),
                Sub::Var(v, 0) => ref_text(v),
                Sub::Var(v, off) => format!(
                    "{} {} {}",
                    ref_text(v),
                    if *off < 0 { "-" } else { "+" },
                    off.abs()
                ),
            })
            .collect();
        s.push_str(&format!("({})", subs.join(", ")));
    }
    if let Some((start, len)) = r.refmod {
        match len {
            Some(len) => s.push_str(&format!("({}:{})", start, len)),
            None => s.push_str(&format!("({}:)", start)),
        }
    }
    // With neither qualifiers nor subscripts, `text` holds it already.
    if let (Some(part), false) = (&r.part, r.quals.is_empty() && r.subs.is_empty()) {
        // (Nothing, for the length OCCURS DEPENDING ON gives a group.)
        s.push_str(&part.text());
    }
    s
}

fn operand(o: &Operand) -> Vec<String> {
    match o {
        Operand::Ref(r) => vec![ref_text(r)],
        Operand::Num(n) => vec![n.text.clone()],
        Operand::Str(s) => vec![s.quoted()],
        Operand::Fig(f) => fig(f),
    }
}

fn expr(e: &Expr, out: &mut Vec<String>) {
    match e {
        Expr::Op(o) => out.extend(operand(o)),
        Expr::Neg(e) => {
            out.push("-".into());
            expr(e, out);
        }
        Expr::Paren(e) => {
            out.push("(".into());
            expr(e, out);
            out.push(")".into());
        }
        Expr::Bin(a, op, b) => {
            expr(a, out);
            out.push(op.to_string());
            expr(b, out);
        }
        Expr::Mod(a, b) => {
            out.extend(words("FUNCTION MOD"));
            out.push("(".into());
            expr(a, out);
            expr(b, out);
            out.push(")".into());
        }
    }
}

/// A condition as the words it is written with.
pub fn cond_words(c: &Cond, out: &mut Vec<String>) {
    cond(c, out)
}

fn cond(c: &Cond, out: &mut Vec<String>) {
    match c {
        Cond::Rel(l, op, r) => {
            expr(l, out);
            out.extend(op.text().split(' ').map(String::from));
            expr(r, out);
        }
        Cond::Numeric(r, not) => {
            out.push(ref_text(r));
            out.push("IS".into());
            if *not {
                out.push("NOT".into());
            }
            out.push("NUMERIC".into());
        }
        Cond::Sign(e, k, not) => {
            expr(e, out);
            out.push("IS".into());
            if *not {
                out.push("NOT".into());
            }
            out.push(
                match k {
                    SignKind::Positive => "POSITIVE",
                    SignKind::Negative => "NEGATIVE",
                    SignKind::Zero => "ZERO",
                }
                .into(),
            );
        }
        Cond::Name(_, r) => out.push(ref_text(r)),
        Cond::Not(c) => {
            out.push("NOT".into());
            cond(c, out);
        }
        Cond::And(a, b) => {
            cond(a, out);
            out.push("AND".into());
            cond(b, out);
        }
        Cond::Or(a, b) => {
            cond(a, out);
            out.push("OR".into());
            cond(b, out);
        }
        Cond::Paren(c) => {
            out.push("(".into());
            cond(c, out);
            out.push(")".into());
        }
    }
}

/// "(" joins what follows it, ")" what precedes it, and a unary minus its
/// operand, so that a line never breaks inside them.
fn glue(toks: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut join_next = false;
    let mut prev_operator = true;
    for t in toks {
        let is_operator = matches!(
            t.as_str(),
            "+" | "-"
                | "*"
                | "/"
                | "="
                | "<"
                | ">"
                | "<="
                | ">="
                | "("
                | "AND"
                | "OR"
                | "NOT"
                | "THRU"
                | "UNTIL"
                | "BY"
                | "FROM"
                | "WHEN"
        );
        let unary = t == "-" && prev_operator;
        if join_next || (t == ")" && !out.is_empty()) {
            let last = out.last_mut().expect("a token before");
            last.push_str(&t);
        } else {
            out.push(t.clone());
        }
        join_next = t == "(" || unary;
        prev_operator = is_operator;
    }
    out
}

fn words(s: &str) -> Vec<String> {
    s.split(' ')
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

pub fn emit(p: &Program, source_name: &str) -> Output {
    let mut e = E {
        p,
        lines: Vec::new(),
        map: Vec::new(),
        next_comment: 0,
    };
    // The file name alone: a path would differ from one machine to the next,
    // and could pass column 72.
    let base = source_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(source_name);
    let head = format!("      * Generated by COBOL Neo {} from {}.", VERSION, base);
    if head.chars().count() <= WIDTH {
        e.raw(head, 0, "structure");
    } else {
        e.raw(
            format!("      * Generated by COBOL Neo {} from", VERSION),
            0,
            "structure",
        );
        e.raw(
            format!("      * {}", base).chars().take(WIDTH).collect(),
            0,
            "structure",
        );
    }
    e.raw(
        "      * Plain COBOL: it needs no COBOL Neo library to run.".into(),
        0,
        "structure",
    );
    if p.short_binary().is_some() {
        for l in [
            "      * It has binary items of one or two digits: compile it with",
            "      * -fbinary-size=2-4-8 under GnuCOBOL, which otherwise gives",
            "      * them one byte where IBM gives two.",
        ] {
            e.raw(l.into(), 0, "structure");
        }
    }
    e.put(AREA_A, words("IDENTIFICATION DIVISION."), 0, "structure");
    let plain = p
        .name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !p.name.is_empty();
    let name = if plain {
        p.name.clone()
    } else {
        quote(&p.name)
    };
    e.put(
        AREA_A,
        vec!["PROGRAM-ID.".into(), format!("{}.", name)],
        p.line,
        "source",
    );

    if !p.files.is_empty() {
        e.comments(p.files[0].line);
        e.put(AREA_A, words("ENVIRONMENT DIVISION."), 0, "structure");
        e.put(AREA_A, words("INPUT-OUTPUT SECTION."), 0, "structure");
        e.put(AREA_A, words("FILE-CONTROL."), 0, "structure");
        for f in &p.files {
            e.comments(f.line);
            let to = match &f.assign {
                Assign::Literal(s) => quote(s),
                Assign::Name(n) => n.clone(),
            };
            let mut clauses: Vec<Vec<String>> = f.clauses.iter().map(|c| words(c)).collect();
            if let Some(s) = &f.status {
                clauses.push(vec![
                    "FILE".into(),
                    "STATUS".into(),
                    "IS".into(),
                    ref_text(s),
                ]);
            }
            let mut first = vec![
                "SELECT".to_string(),
                f.name.clone(),
                "ASSIGN".into(),
                "TO".into(),
                to,
            ];
            if clauses.is_empty() {
                first.last_mut().expect("a token").push('.');
            }
            e.put(AREA_B, first, f.line, "source");
            let n = clauses.len();
            for (k, mut c) in clauses.into_iter().enumerate() {
                if k + 1 == n {
                    c.last_mut().expect("a token").push('.');
                }
                e.put(AREA_B + 4, c, f.line, "source");
            }
        }
    }

    if !p.items.is_empty() {
        let first = p
            .files
            .first()
            .map(|f| f.fd_line)
            .or(p.working.first().map(|&w| p.items[w].line))
            .unwrap_or(0);
        e.comments(first);
        e.put(AREA_A, words("DATA DIVISION."), 0, "structure");
        if !p.files.is_empty() {
            e.put(AREA_A, words("FILE SECTION."), 0, "structure");
            for f in &p.files {
                e.comments(f.fd_line);
                let mut head = vec!["FD ".to_string(), f.name.clone()];
                if f.fd_clauses.is_empty() {
                    head.last_mut().expect("a token").push('.');
                }
                e.put(AREA_A, head, f.fd_line, "source");
                let n = f.fd_clauses.len();
                for (k, c) in f.fd_clauses.iter().enumerate() {
                    let mut c = words(c);
                    if k + 1 == n {
                        c.last_mut().expect("a token").push('.');
                    }
                    e.put(AREA_B, c, f.fd_line, "source");
                }
                for &r in &f.records {
                    e.item(r, 0);
                }
            }
        }
        if p.has_working {
            if let Some(&w) = p.working.iter().find(|&&w| !p.items[w].generated) {
                e.comments(p.items[w].line);
            }
            e.put(AREA_A, words("WORKING-STORAGE SECTION."), 0, "structure");
            for &r in &p.working {
                e.item(r, 0);
            }
        }
        if p.has_linkage {
            if let Some(&l) = p.linkage.first() {
                e.comments(p.items[l].line);
            }
            e.put(AREA_A, words("LINKAGE SECTION."), 0, "structure");
            for &r in &p.linkage {
                e.item(r, 0);
            }
        }
    }

    e.comments(p.proc_line);
    let mut header = words("PROCEDURE DIVISION");
    if !p.using.is_empty() {
        header.push("USING".into());
        header.extend(p.using.iter().map(|&u| p.items[u].name.clone()));
    }
    header.last_mut().expect("words").push('.');
    e.put(AREA_A, header, p.proc_line, "source");
    for para in &p.paras {
        if !para.name.is_empty() {
            e.comments(para.line);
            let header = match para.section_end {
                Some(_) => vec![para.name.clone(), "SECTION.".to_string()],
                None => vec![format!("{}.", para.name)],
            };
            e.put(AREA_A, header, para.line, "source");
        }
        if !para.stmts.is_empty() {
            e.block(&para.stmts, AREA_B);
        }
    }
    e.comments(u32::MAX);
    let mut cobol = e.lines.join("\n");
    cobol.push('\n');
    Output { cobol, map: e.map }
}

impl<'a> E<'a> {
    fn raw(&mut self, line: String, source: u32, kind: &'static str) {
        self.lines.push(line);
        let at = self.p.sources.locate(source);
        self.map.push(MapLine {
            source: at.line,
            file: at.file,
            kind,
        });
    }

    /// Comments of the source that come before `upto`.
    fn comments(&mut self, upto: Line) {
        while self.next_comment < self.p.comments.len()
            && self.p.comments[self.next_comment].0 < upto
        {
            let (line, text) = self.p.comments[self.next_comment].clone();
            self.next_comment += 1;
            let mut s = format!("      *{}", text);
            if s.chars().count() > WIDTH {
                s = s.chars().take(WIDTH).collect();
            }
            self.raw(s, line, "comment");
        }
    }

    /// One statement or entry, wrapped at column 72.
    fn put(&mut self, col: usize, toks: Vec<String>, source: u32, kind: &'static str) {
        let cont = (col + 4).min(40);
        let mut cur = " ".repeat(col);
        let mut empty = true;
        for t in toks {
            let need = t.chars().count() + if empty { 0 } else { 1 };
            if cur.chars().count() + need <= WIDTH {
                if !empty {
                    cur.push(' ');
                }
                cur.push_str(&t);
                empty = false;
                continue;
            }
            if cont + t.chars().count() <= WIDTH {
                self.raw(std::mem::replace(&mut cur, " ".repeat(cont)), source, kind);
                cur.push_str(&t);
                empty = false;
                continue;
            }
            // A literal too long for a line: continued with '-' in column 7.
            // The text before the break runs to column 72 exactly, so the
            // start is shifted right where a break would fall inside a
            // doubled quotation mark or leave the closing one alone.
            if !empty {
                self.raw(std::mem::replace(&mut cur, " ".repeat(cont)), source, kind);
            }
            let chars: Vec<char> = t.chars().collect();
            let mut i = 0;
            while i < chars.len() {
                let lead = if i == 0 {
                    " ".repeat(cont)
                } else {
                    format!("      -{}", " ".repeat(cont - 7))
                };
                let open = if i == 0 { 0 } else { 1 };
                let mut pad = 0;
                let take = loop {
                    let room = WIDTH - lead.len() - pad - open;
                    let left = chars.len() - i;
                    if left <= room {
                        break left;
                    }
                    let run = chars[i..i + room]
                        .iter()
                        .rev()
                        .take_while(|c| **c == '"')
                        .count();
                    let content = if i == 0 && run == room { run - 1 } else { run };
                    if content % 2 == 1 || left - room == 1 {
                        pad += 1;
                        continue;
                    }
                    break room;
                };
                cur = format!(
                    "{}{}{}",
                    lead,
                    " ".repeat(pad),
                    if open == 1 { "\"" } else { "" }
                );
                cur.extend(&chars[i..i + take]);
                i += take;
                if i < chars.len() {
                    self.raw(std::mem::take(&mut cur), source, kind);
                }
            }
            empty = false;
        }
        self.raw(cur, source, kind);
    }

    fn item(&mut self, id: ItemId, depth: usize) {
        let it = &self.p.items[id];
        let kind = if it.generated { "generated" } else { "source" };
        self.comments(it.line);
        let col = if depth == 0 {
            AREA_A
        } else {
            (AREA_A + 4 * depth).min(40)
        };
        let mut t = vec![format!("{:02} ", it.level), it.name.clone()];
        if let Some(r) = it.redefines {
            t.push("REDEFINES".into());
            t.push(self.p.items[r].name.clone());
        }
        if let Some(pic) = &it.pic {
            t.push("PIC".into());
            t.push(pic.clone());
        }
        if let Some(u) = &it.usage_text {
            t.push(u.clone());
        }
        match (it.occurs, &it.depending) {
            (Some(n), Some(d)) => {
                t.extend(words(&format!(
                    "OCCURS {} TO {} TIMES DEPENDING ON",
                    d.min, n
                )));
                t.extend(words(&ref_text(&d.object)));
            }
            (Some(n), None) => t.extend(words(&format!("OCCURS {} TIMES", n))),
            (None, _) => {}
        }
        if let Some(v) = &it.value {
            t.push("VALUE".into());
            t.extend(lit(v));
        }
        t.last_mut().expect("a token").push('.');
        self.put(col, t, it.line, kind);
        for &c in &it.conds {
            let c = &self.p.conds[c];
            self.comments(c.line);
            let mut t = vec!["88 ".to_string(), c.name.clone(), "VALUE".into()];
            for (lo, hi) in &c.values {
                t.extend(lit(lo));
                if let Some(hi) = hi {
                    t.push("THRU".into());
                    t.extend(lit(hi));
                }
            }
            t.last_mut().expect("a token").push('.');
            self.put((col + 4).min(44), t, c.line, kind);
        }
        for &c in &it.children {
            self.item(c, depth + 1);
        }
    }

    fn block(&mut self, stmts: &[Stmt], col: usize) {
        if stmts.is_empty() {
            let src = self.map.last().map(|m| m.source).unwrap_or(0);
            self.put(col, vec!["CONTINUE".into()], src, "generated");
            return;
        }
        for s in stmts {
            self.stmt(s, col);
        }
    }

    /// The last statement before a NOT phrase of the statement around it
    /// is closed, if it could take that phrase and was written without
    /// one: left open, it would take the phrase for its own, where the
    /// source had closed it.
    fn close_last(&mut self, b: &[Stmt], not_text: &str, col: usize, kind: &'static str) {
        let Some(last) = b.last().filter(|s| !s.period) else {
            return;
        };
        let end = match (&last.kind, not_text) {
            (
                S::Compute {
                    on_error: None,
                    not_error: None,
                    ..
                },
                "NOT ON SIZE ERROR",
            ) => "END-COMPUTE",
            (S::Arith(a), "NOT ON SIZE ERROR") if a.on_error.is_none() && a.not_error.is_none() => {
                match a.verb {
                    Verb::Add => "END-ADD",
                    Verb::Subtract => "END-SUBTRACT",
                    Verb::Multiply => "END-MULTIPLY",
                    Verb::Divide => "END-DIVIDE",
                }
            }
            (
                S::Call {
                    on_exception: None,
                    not_exception: None,
                    ..
                },
                "NOT ON EXCEPTION" | "NOT ON OVERFLOW",
            ) => "END-CALL",
            // GnuCOBOL's DISPLAY and ACCEPT have exception phrases of
            // their own; IBM's have none.
            (S::Display(..), "NOT ON EXCEPTION") => "END-DISPLAY",
            (S::Accept(..), "NOT ON EXCEPTION") => "END-ACCEPT",
            (
                S::Read {
                    at_end: None,
                    not_at_end: None,
                    ..
                },
                "NOT AT END" | "NOT INVALID KEY",
            ) => "END-READ",
            (
                S::Write {
                    invalid: None,
                    not_invalid: None,
                    ..
                },
                "NOT INVALID KEY",
            ) => "END-WRITE",
            (
                S::Rewrite {
                    invalid: None,
                    not_invalid: None,
                    ..
                },
                "NOT INVALID KEY",
            ) => "END-REWRITE",
            (
                S::Delete {
                    invalid: None,
                    not_invalid: None,
                    ..
                },
                "NOT INVALID KEY",
            ) => "END-DELETE",
            _ => return,
        };
        self.put(col, vec![end.into()], last.line, kind);
    }

    #[allow(clippy::too_many_arguments)]
    fn handlers(
        &mut self,
        on: &Option<Vec<Stmt>>,
        not: &Option<Vec<Stmt>>,
        on_text: &str,
        not_text: &str,
        end: &str,
        col: usize,
        s: &Stmt,
        kind: &'static str,
    ) {
        if let Some(b) = on {
            self.put(col + 4, words(on_text), s.line, kind);
            self.block(b, col + 8);
            if not.is_some() {
                self.close_last(b, not_text, col + 8, kind);
            }
        }
        if let Some(b) = not {
            self.put(col + 4, words(not_text), s.line, kind);
            self.block(b, col + 8);
        }
        if on.is_some() || not.is_some() {
            self.put(col, vec![end.into()], s.line, kind);
        }
    }

    fn targets(ts: &[Target], out: &mut Vec<String>) {
        for t in ts {
            out.push(ref_text(&t.r));
            if let Some(m) = t.rounded {
                out.push("ROUNDED".into());
                if t.mode_written {
                    out.extend(words(&format!("MODE IS {}", m.name())));
                }
            }
        }
    }

    fn ctl(ctl: &PerfCtl, out: &mut Vec<String>) {
        match ctl {
            PerfCtl::Once => {}
            PerfCtl::Times(n) => {
                out.extend(operand(n));
                out.push("TIMES".into());
            }
            PerfCtl::Until(c, after) => {
                if *after {
                    out.extend(words("WITH TEST AFTER"));
                }
                out.push("UNTIL".into());
                cond(c, out);
            }
            PerfCtl::Varying {
                var,
                from,
                by,
                until,
                test_after,
            } => {
                if *test_after {
                    out.extend(words("WITH TEST AFTER"));
                }
                out.push("VARYING".into());
                out.push(ref_text(var));
                out.push("FROM".into());
                out.extend(operand(from));
                out.push("BY".into());
                out.extend(operand(by));
                out.push("UNTIL".into());
                cond(until, out);
            }
        }
    }

    fn stmt(&mut self, s: &Stmt, col: usize) {
        let col = col.min(48);
        let kind = if s.generated { "generated" } else { "source" };
        if !s.generated {
            self.comments(s.line);
        }
        let line = s.line;
        let mut t: Vec<String> = Vec::new();
        match &s.kind {
            S::Move(src, dst) => {
                t.push("MOVE".into());
                t.extend(operand(src));
                t.push("TO".into());
                t.extend(dst.iter().map(|(r, _)| ref_text(r)));
                self.put(col, t, line, kind);
            }
            S::Compute {
                targets,
                expr: e,
                on_error,
                not_error,
            } => {
                t.push("COMPUTE".into());
                Self::targets(targets, &mut t);
                t.push("=".into());
                expr(e, &mut t);
                self.put(col, glue(t), line, kind);
                self.handlers(
                    on_error,
                    not_error,
                    "ON SIZE ERROR",
                    "NOT ON SIZE ERROR",
                    "END-COMPUTE",
                    col,
                    s,
                    kind,
                );
            }
            S::Arith(a) => {
                let (verb, link) = match a.verb {
                    Verb::Add => ("ADD", "TO"),
                    Verb::Subtract => ("SUBTRACT", "FROM"),
                    Verb::Multiply => ("MULTIPLY", "BY"),
                    Verb::Divide => ("DIVIDE", if a.by { "BY" } else { "INTO" }),
                };
                t.push(verb.into());
                for o in &a.ops {
                    t.extend(operand(o));
                }
                if a.giving {
                    if let Some(o) = &a.second {
                        t.push(link.into());
                        t.extend(operand(o));
                    }
                    t.push("GIVING".into());
                } else {
                    t.push(link.into());
                }
                Self::targets(&a.targets, &mut t);
                if let Some(r) = &a.remainder {
                    t.push("REMAINDER".into());
                    t.push(ref_text(r));
                }
                self.put(col, t, line, kind);
                self.handlers(
                    &a.on_error,
                    &a.not_error,
                    "ON SIZE ERROR",
                    "NOT ON SIZE ERROR",
                    &format!("END-{}", verb),
                    col,
                    s,
                    kind,
                );
            }
            S::If(c, then, els) => {
                t.push("IF".into());
                cond(c, &mut t);
                self.put(col, glue(t), line, kind);
                self.block(then, col + 4);
                if let Some(b) = els {
                    self.put(col, vec!["ELSE".into()], line, kind);
                    self.block(b, col + 4);
                }
                self.put(col, vec!["END-IF".into()], line, kind);
            }
            S::Evaluate {
                subject,
                whens,
                other,
            } => {
                t.push("EVALUATE".into());
                match subject {
                    EvalSubject::Expr(e) => expr(e, &mut t),
                    EvalSubject::True => t.push("TRUE".into()),
                    EvalSubject::False => t.push("FALSE".into()),
                }
                self.put(col, glue(t), line, kind);
                for (items, body) in whens {
                    let wl = body.first().map(|b| b.line).unwrap_or(line);
                    for it in items {
                        let mut w = vec!["WHEN".to_string()];
                        match it {
                            WhenItem::Any => w.push("ANY".into()),
                            WhenItem::Value(not, lo, hi) => {
                                if *not {
                                    w.push("NOT".into());
                                }
                                expr(lo, &mut w);
                                if let Some(hi) = hi {
                                    w.push("THRU".into());
                                    expr(hi, &mut w);
                                }
                            }
                            WhenItem::Cond(c) => cond(c, &mut w),
                        }
                        self.put(col + 4, glue(w), wl.min(line.max(wl)), kind);
                    }
                    self.block(body, col + 8);
                }
                if let Some(b) = other {
                    self.put(
                        col + 4,
                        words("WHEN OTHER"),
                        b.first().map(|x| x.line).unwrap_or(line),
                        kind,
                    );
                    self.block(b, col + 8);
                }
                self.put(col, vec!["END-EVALUATE".into()], line, kind);
            }
            S::PerformPara(a, z, ctl) => {
                t.push("PERFORM".into());
                t.extend(self.p.perform_words(*a, *z));
                Self::ctl(ctl, &mut t);
                self.put(col, glue(t), line, kind);
            }
            S::PerformInline(body, ctl) => {
                t.push("PERFORM".into());
                Self::ctl(ctl, &mut t);
                self.put(col, glue(t), line, kind);
                self.block(body, col + 4);
                self.put(col, vec!["END-PERFORM".into()], line, kind);
            }
            S::GoTo(p) => {
                t.extend(words("GO TO"));
                t.extend(self.p.para_words(*p));
                self.put(col, t, line, kind);
            }
            S::Alter(a, b) => {
                t.push("ALTER".into());
                t.extend(self.p.para_words(*a));
                t.extend(words("TO PROCEED TO"));
                t.extend(self.p.para_words(*b));
                self.put(col, t, line, kind);
            }
            S::Open(list) => {
                t.push("OPEN".into());
                let mut last: Option<OpenMode> = None;
                for (m, f) in list {
                    if last != Some(*m) {
                        t.push(
                            match m {
                                OpenMode::Input => "INPUT",
                                OpenMode::Output => "OUTPUT",
                                OpenMode::IO => "I-O",
                                OpenMode::Extend => "EXTEND",
                            }
                            .into(),
                        );
                        last = Some(*m);
                    }
                    t.push(self.p.files[*f].name.clone());
                }
                self.put(col, t, line, kind);
            }
            S::Read {
                file,
                into,
                key,
                at_end,
                not_at_end,
            } => {
                t.push("READ".into());
                t.push(self.p.files[*file].name.clone());
                if let Some(r) = into {
                    t.push("INTO".into());
                    t.push(ref_text(r));
                }
                if let Some(k) = key {
                    t.extend(words("KEY IS"));
                    t.push(ref_text(k));
                }
                self.put(col, t, line, kind);
                // Read by key, a record is not found; read one after the
                // other, the end is met.
                let (on, not) = if self.p.files[*file].random {
                    ("INVALID KEY", "NOT INVALID KEY")
                } else {
                    ("AT END", "NOT AT END")
                };
                self.handlers(at_end, not_at_end, on, not, "END-READ", col, s, kind);
            }
            S::Delete {
                file,
                invalid,
                not_invalid,
            } => {
                t.push("DELETE".into());
                t.push(self.p.files[*file].name.clone());
                self.put(col, t, line, kind);
                self.handlers(
                    invalid,
                    not_invalid,
                    "INVALID KEY",
                    "NOT INVALID KEY",
                    "END-DELETE",
                    col,
                    s,
                    kind,
                );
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
                t.push(
                    if matches!(s.kind, S::Write { .. }) {
                        "WRITE"
                    } else {
                        "REWRITE"
                    }
                    .into(),
                );
                t.push(ref_text(rec));
                if let Some(o) = from {
                    t.push("FROM".into());
                    t.extend(operand(o));
                }
                self.put(col, t, line, kind);
                let end = if matches!(s.kind, S::Write { .. }) {
                    "END-WRITE"
                } else {
                    "END-REWRITE"
                };
                self.handlers(
                    invalid,
                    not_invalid,
                    "INVALID KEY",
                    "NOT INVALID KEY",
                    end,
                    col,
                    s,
                    kind,
                );
            }
            S::Close(list) => {
                t.push("CLOSE".into());
                t.extend(list.iter().map(|f| self.p.files[*f].name.clone()));
                self.put(col, t, line, kind);
            }
            S::Call {
                target,
                args,
                on_exception,
                not_exception,
            } => {
                t.push("CALL".into());
                t.push(call_target(target));
                let mut by = By::Reference;
                for (k, (b, o)) in args.iter().enumerate() {
                    if k == 0 {
                        t.push("USING".into());
                    }
                    if *b != by {
                        by = *b;
                        t.extend(words(match by {
                            By::Reference => "BY REFERENCE",
                            By::Content => "BY CONTENT",
                        }));
                    }
                    t.extend(operand(o));
                }
                self.put(col, t, line, kind);
                if let Some(b) = on_exception {
                    self.put(col + 4, words("ON EXCEPTION"), line, kind);
                    self.block(b, col + 8);
                    if not_exception.is_some() {
                        self.close_last(b, "NOT ON EXCEPTION", col + 8, kind);
                    }
                }
                if let Some(b) = not_exception {
                    self.put(col + 4, words("NOT ON EXCEPTION"), line, kind);
                    self.block(b, col + 8);
                }
                if on_exception.is_some() || not_exception.is_some() {
                    self.put(col, vec!["END-CALL".into()], line, kind);
                }
            }
            S::StringInto {
                groups,
                into,
                pointer,
                overflow,
                not_overflow,
            } => {
                t.push("STRING".into());
                for (fields, by) in groups {
                    for o in fields {
                        t.extend(operand(o));
                    }
                    t.extend(words("DELIMITED BY"));
                    match by {
                        Some(o) => t.extend(operand(o)),
                        None => t.push("SIZE".into()),
                    }
                }
                t.push("INTO".into());
                t.push(ref_text(into));
                if let Some(p) = pointer {
                    t.extend(words("WITH POINTER"));
                    t.push(ref_text(p));
                }
                self.put(col, t, line, kind);
                if let Some(b) = overflow {
                    self.put(col + 4, words("ON OVERFLOW"), line, kind);
                    self.block(b, col + 8);
                    if not_overflow.is_some() {
                        self.close_last(b, "NOT ON OVERFLOW", col + 8, kind);
                    }
                }
                if let Some(b) = not_overflow {
                    self.put(col + 4, words("NOT ON OVERFLOW"), line, kind);
                    self.block(b, col + 8);
                }
                // Always closed: a NOT ON OVERFLOW written after it is
                // another statement's.
                self.put(col, vec!["END-STRING".into()], line, kind);
            }
            S::Accept(target, from) => {
                t.push("ACCEPT".into());
                t.push(ref_text(target));
                t.extend(words(from.words()));
                self.put(col, t, line, kind);
            }
            S::Initialize(list) => {
                t.push("INITIALIZE".into());
                t.extend(list.iter().map(ref_text));
                self.put(col, t, line, kind);
            }
            S::Cancel(list) => {
                t.push("CANCEL".into());
                t.extend(list.iter().map(call_target));
                self.put(col, t, line, kind);
            }
            S::Display(ops, no_adv) => {
                t.push("DISPLAY".into());
                for o in ops {
                    t.extend(operand(o));
                }
                if *no_adv {
                    t.extend(words("WITH NO ADVANCING"));
                }
                self.put(col, t, line, kind);
            }
            S::StopRun => self.put(col, words("STOP RUN"), line, kind),
            S::Goback => self.put(col, words("GOBACK"), line, kind),
            S::Exit => self.put(col, words("EXIT"), line, kind),
            S::ExitTo(_, section) => self.put(
                col,
                words(if *section {
                    "EXIT SECTION"
                } else {
                    "EXIT PARAGRAPH"
                }),
                line,
                kind,
            ),
            S::Continue => self.put(col, words("CONTINUE"), line, kind),
            S::NextSentence => self.put(col, words("NEXT SENTENCE"), line, kind),
            S::SetTrue(list) => {
                t.push("SET".into());
                t.extend(list.iter().map(|(_, r)| ref_text(r)));
                t.extend(words("TO TRUE"));
                self.put(col, t, line, kind);
            }
            S::ReturnCode(n) => self.put(
                col,
                words(&format!("MOVE {} TO RETURN-CODE", n)),
                line,
                kind,
            ),
            S::Validate { .. } => unreachable!("VALIDATE is lowered before a program is written"),
            // A mark for the interpreter's monitor: nothing to write.
            S::Passed(..) => return,
        }
        if s.period {
            let last = self.lines.last_mut().expect("a line");
            if last.chars().count() < WIDTH {
                last.push('.');
            } else {
                self.raw(format!("{}.", " ".repeat(col)), line, kind);
            }
        }
    }
}

pub fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The source map as JSON: for each generated line, the source line.
pub fn map_json(o: &Output, source: &str, generated: &str) -> String {
    let mut s = String::new();
    s.push_str("{\n");
    s.push_str("  \"version\": 1,\n");
    s.push_str(&format!(
        "  \"tool\": {},\n",
        json_string(&format!("cobneo {}", VERSION))
    ));
    s.push_str(&format!("  \"source\": {},\n", json_string(source)));
    s.push_str(&format!("  \"generated\": {},\n", json_string(generated)));
    s.push_str("  \"lines\": [\n");
    for (i, m) in o.map.iter().enumerate() {
        let file = match &m.file {
            Some(f) => format!("\"file\": {}, ", json_string(f)),
            None => String::new(),
        };
        s.push_str(&format!(
            "    {{\"generated\": {}, \"source\": {}, {}\"kind\": {}}}{}\n",
            i + 1,
            m.source,
            file,
            json_string(m.kind),
            if i + 1 == o.map.len() { "" } else { "," }
        ));
    }
    s.push_str("  ]\n}\n");
    s
}
