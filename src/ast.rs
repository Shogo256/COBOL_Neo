// SPDX-License-Identifier: AGPL-3.0-only
//! The program as COBOL Neo holds it: data items with their layout, and
//! statements. The same tree is used before and after lowering; after it, no
//! Neo construct is left.

use crate::num::{Dec, Round};

pub type Line = u32;
pub type ItemId = usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Usage {
    Display,
    Comp3,
    /// BINARY, COMP and COMP-4: a halfword, a fullword or a doubleword,
    /// by the number of digits, as IBM lays them out.
    Binary,
}

/// The bytes of a binary item of so many digits.
pub fn binary_size(digits: u32) -> usize {
    match digits {
        0..=4 => 2,
        5..=9 => 4,
        _ => 8,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Group,
    Alnum,
    Num {
        digits: u32,
        scale: u32,
        signed: bool,
    },
    /// A numeric-edited item: characters, which a MOVE of a number makes
    /// by the item's PICTURE. As many digit positions, so many of them
    /// after the decimal point, and whether the PICTURE shows a sign.
    Edited {
        digits: u32,
        scale: u32,
        signed: bool,
    },
}

/// An alphanumeric literal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    /// As written between the quotation marks: the characters, or in
    /// hexadecimal notation the digits.
    pub written: String,
    /// Hexadecimal notation, X"C1C2": two digits for each character.
    pub hex: bool,
}

impl Text {
    /// The literal X"digits". The digits are an even number of
    /// hexadecimal digits: the lexer lets no other through.
    pub fn hex(digits: &str) -> Text {
        Text {
            written: digits.to_string(),
            hex: true,
        }
    }

    /// The characters the literal stands for, as the bytes stored.
    pub fn bytes(&self) -> Vec<u8> {
        if !self.hex {
            return self.written.as_bytes().to_vec();
        }
        let digit = |b: u8| (b as char).to_digit(16).unwrap_or(0) as u8;
        self.written
            .as_bytes()
            .chunks(2)
            .map(|pair| digit(pair[0]) << 4 | pair.get(1).map_or(0, |b| digit(*b)))
            .collect()
    }

    /// How many characters it stands for.
    pub fn len(&self) -> usize {
        if self.hex {
            self.written.len() / 2
        } else {
            self.written.len()
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// As a message shows it: between quotation marks, as it stands.
    pub fn shown(&self) -> String {
        if self.hex {
            format!("X\"{}\"", self.written)
        } else {
            format!("\"{}\"", self.written)
        }
    }

    /// As it is written in a program, with its quotation marks.
    pub fn quoted(&self) -> String {
        if self.hex {
            format!("X\"{}\"", self.written)
        } else {
            format!("\"{}\"", self.written.replace('"', "\"\""))
        }
    }
}

impl From<&str> for Text {
    fn from(s: &str) -> Text {
        Text {
            written: s.to_string(),
            hex: false,
        }
    }
}

impl From<String> for Text {
    fn from(s: String) -> Text {
        Text {
            written: s,
            hex: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fig {
    Zero,
    Space,
    High,
    Low,
    Quote,
    All(Text),
}

#[derive(Clone, Debug)]
pub struct NumLit {
    /// As written, with its sign.
    pub text: String,
    pub val: Dec,
}

#[derive(Clone, Debug)]
pub enum Lit {
    Num(NumLit),
    Str(Text),
    Fig(Fig),
}

/// A level-88 condition name.
#[derive(Clone, Debug)]
pub struct Cond88 {
    pub line: Line,
    pub name: String,
    pub parent: ItemId,
    /// Values, each alone or as the start of a THRU range.
    pub values: Vec<(Lit, Option<Lit>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    File(usize),
    Working,
    /// Storage of the program that calls this one.
    Linkage,
}

/// How an argument of CALL is passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// The called program works on the caller's storage.
    Reference,
    /// The called program works on a copy.
    Content,
}

/// Where ACCEPT takes what it gives its item from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcceptFrom {
    /// The system input: a line of it. True when FROM SYSIN is written.
    Sysin(bool),
    /// YYMMDD.
    Date,
    /// YYYYMMDD.
    Date8,
    /// YYDDD: the year and the day of the year.
    Day,
    /// YYYYDDD.
    Day7,
    /// 1 for Monday to 7 for Sunday.
    DayOfWeek,
    /// HHMMSSss: hours, minutes, seconds, hundredths of a second.
    Time,
}

impl AcceptFrom {
    /// The digits the date and time forms have.
    pub fn digits(self) -> u32 {
        match self {
            AcceptFrom::Sysin(_) => 0,
            AcceptFrom::Date => 6,
            AcceptFrom::Date8 | AcceptFrom::Time => 8,
            AcceptFrom::Day => 5,
            AcceptFrom::Day7 => 7,
            AcceptFrom::DayOfWeek => 1,
        }
    }

    /// As written after ACCEPT item.
    pub fn words(self) -> &'static str {
        match self {
            AcceptFrom::Sysin(false) => "",
            AcceptFrom::Sysin(true) => "FROM SYSIN",
            AcceptFrom::Date => "FROM DATE",
            AcceptFrom::Date8 => "FROM DATE YYYYMMDD",
            AcceptFrom::Day => "FROM DAY",
            AcceptFrom::Day7 => "FROM DAY YYYYDDD",
            AcceptFrom::DayOfWeek => "FROM DAY-OF-WEEK",
            AcceptFrom::Time => "FROM TIME",
        }
    }
}

/// The program a CALL or a CANCEL names.
#[derive(Clone, Debug)]
pub enum CallTarget {
    Literal(String),
    /// An item that holds the name when the statement runs.
    Item(Ref),
}

#[derive(Clone, Debug)]
pub struct Item {
    pub line: Line,
    pub level: u32,
    /// As written; "FILLER" when the entry has no name.
    pub name: String,
    pub parent: Option<ItemId>,
    pub children: Vec<ItemId>,
    pub pic: Option<String>,
    pub usage: Usage,
    /// The USAGE clause as written on this entry, if any.
    pub usage_text: Option<String>,
    pub occurs: Option<u32>,
    /// OCCURS ... DEPENDING ON: `occurs` is then the most occurrences
    /// the table can have, and its storage is laid out for that many.
    pub depending: Option<Depending>,
    pub redefines: Option<ItemId>,
    /// Neo: the item that tells which view of the storage is live.
    pub discriminator: Option<ItemId>,
    pub value: Option<Lit>,
    pub conds: Vec<usize>,
    /// Neo: a record that may not be used until VALIDATE has passed it.
    pub untrusted: bool,
    /// Neo: the values VALIDATE accepts.
    pub range: Option<(NumLit, NumLit)>,
    pub section: Section,
    pub kind: Kind,
    /// Byte offset of the first occurrence in the program's storage.
    pub offset: usize,
    /// Bytes of one occurrence.
    pub size: usize,
    /// True for an entry COBOL Neo added.
    pub generated: bool,
    /// For a numeric-edited item: its PICTURE, position by position.
    pub edit: Option<Box<crate::edit::Edit>>,
}

/// OCCURS least TO most TIMES DEPENDING ON object: a table of as many
/// occurrences as the object says when a statement refers to it.
#[derive(Clone, Debug)]
pub struct Depending {
    /// The least occurrences: 0 or more, and fewer than the most.
    pub min: u32,
    /// The object, as written in the clause: an integer item that is in
    /// no table and not in this one.
    pub object: Ref,
}

impl Item {
    pub fn is_filler(&self) -> bool {
        self.name.eq_ignore_ascii_case("FILLER")
    }

    /// Bytes of all occurrences.
    pub fn total(&self) -> usize {
        self.size * self.occurs.unwrap_or(1) as usize
    }

    pub fn is_num(&self) -> bool {
        matches!(self.kind, Kind::Num { .. })
    }

    /// True for a numeric-edited item: not a number to compute with, but
    /// characters that a number was written out as.
    pub fn is_edited(&self) -> bool {
        matches!(self.kind, Kind::Edited { .. })
    }

    /// The digits a number stored into the item can keep, those of them
    /// after the decimal point, and whether a sign is kept: of a numeric
    /// item and of a numeric-edited one.
    pub fn shape(&self) -> Option<(u32, u32, bool)> {
        match self.kind {
            Kind::Num {
                digits,
                scale,
                signed,
            }
            | Kind::Edited {
                digits,
                scale,
                signed,
            } => Some((digits, scale, signed)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Sub {
    Lit(i64),
    /// A data name, plus or minus a constant.
    Var(Box<Ref>, i64),
}

/// A reference to a data item, as written.
#[derive(Clone, Debug)]
pub struct Ref {
    pub item: ItemId,
    /// The name as written (for a condition name, that name).
    pub text: String,
    /// Qualifiers as written, innermost first.
    pub quals: Vec<String>,
    pub subs: Vec<Sub>,
    pub line: Line,
    /// Reference modification as written after qualifiers or subscripts,
    /// name(i)(start:length), the length left out when it runs to the
    /// end. (With neither, `text` holds it: name(start:length).) Either
    /// way `item` is then not the item named but a view of those
    /// characters of it: an alphanumeric item that redefines them (see
    /// `Program::view_base`).
    pub refmod: Option<(u32, Option<u32>)>,
    /// Reference modification whose start or length is an item. `item`
    /// is then a view of all the characters it can take: from the start,
    /// if that is written out, or else from the first, to the last.
    pub part: Option<Box<Part>>,
}

/// name(start:length) with an item for the start, for the length, or for
/// both.
#[derive(Clone, Debug)]
pub struct Part {
    pub start: Sub,
    /// Left out: to the last character.
    pub len: Option<Sub>,
    /// The item named, whose characters these are.
    pub base: ItemId,
    /// Not written by the program: the length a group has that holds a
    /// table of OCCURS DEPENDING ON. `start` is then 1 and `len` the
    /// object of the table, with the bytes of the group before the
    /// table added; the object counts occurrences, each of `each`
    /// bytes.
    pub odo: Option<Odo>,
}

/// The table whose object gives a group its length.
#[derive(Clone, Debug)]
pub struct Odo {
    /// The least and the most occurrences.
    pub min: u32,
    pub max: u32,
    /// Bytes of one occurrence.
    pub each: usize,
    /// The table.
    pub table: ItemId,
    /// The object must lie within the least and the most when the group
    /// is referred to: outside them nothing is defined. Not so for the
    /// record of a file of records of varying length, where a WRITE of
    /// a length outside them is answered by a FILE STATUS.
    pub checked: bool,
}

/// RECORD IS VARYING IN SIZE FROM least TO most DEPENDING ON item: a
/// file whose records are as long as the item says when they are
/// written.
#[derive(Clone, Debug)]
pub struct Varying {
    pub min: usize,
    pub max: usize,
    /// The item that gives the length, as written in the clause.
    pub depending: Ref,
}

impl Part {
    /// As it is written: (start:length). The length of a group that
    /// holds a table of OCCURS DEPENDING ON is not written.
    pub fn text(&self) -> String {
        if self.odo.is_some() {
            return String::new();
        }
        // The item with its qualifiers, as it has to be written.
        let name = |v: &Ref| {
            let mut s = v.text.clone();
            for q in &v.quals {
                s.push_str(" OF ");
                s.push_str(q);
            }
            s
        };
        let one = |s: &Sub| match s {
            Sub::Lit(v) => v.to_string(),
            Sub::Var(v, 0) => name(v),
            Sub::Var(v, off) => format!(
                "{} {} {}",
                name(v),
                if *off < 0 { "-" } else { "+" },
                off.abs()
            ),
        };
        format!(
            "({}:{})",
            one(&self.start),
            self.len.as_ref().map(one).unwrap_or_default()
        )
    }
}

#[derive(Clone, Debug)]
pub enum Operand {
    Ref(Ref),
    Num(NumLit),
    Str(Text),
    Fig(Fig),
}

#[derive(Clone, Debug)]
pub enum Expr {
    Op(Operand),
    Neg(Box<Expr>),
    Bin(Box<Expr>, char, Box<Expr>),
    Paren(Box<Expr>),
    /// FUNCTION MOD of two whole numbers: the first less the second
    /// times the greatest whole number not above their quotient.
    Mod(Box<Expr>, Box<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl RelOp {
    pub fn negate(self) -> RelOp {
        match self {
            RelOp::Eq => RelOp::Ne,
            RelOp::Ne => RelOp::Eq,
            RelOp::Lt => RelOp::Ge,
            RelOp::Le => RelOp::Gt,
            RelOp::Gt => RelOp::Le,
            RelOp::Ge => RelOp::Lt,
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            RelOp::Eq => "=",
            RelOp::Ne => "NOT =",
            RelOp::Lt => "<",
            RelOp::Le => "<=",
            RelOp::Gt => ">",
            RelOp::Ge => ">=",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignKind {
    Positive,
    Negative,
    Zero,
}

#[derive(Clone, Debug)]
pub enum Cond {
    Rel(Expr, RelOp, Expr),
    /// IS [NOT] NUMERIC.
    Numeric(Ref, bool),
    /// IS [NOT] POSITIVE | NEGATIVE | ZERO.
    Sign(Expr, SignKind, bool),
    /// A level-88 name; the reference is to its parent, spelled as the name.
    Name(usize, Ref),
    Not(Box<Cond>),
    And(Box<Cond>, Box<Cond>),
    Or(Box<Cond>, Box<Cond>),
    Paren(Box<Cond>),
}

/// A receiving item of an arithmetic statement.
#[derive(Clone, Debug)]
pub struct Target {
    pub r: Ref,
    pub rounded: Option<Round>,
    /// True when ROUNDED was written with MODE IS.
    pub mode_written: bool,
    /// Neo: digits may be dropped here, on purpose.
    pub truncated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Add,
    Subtract,
    Multiply,
    Divide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenMode {
    Input,
    Output,
    IO,
    Extend,
}

#[derive(Clone, Debug)]
pub enum EvalSubject {
    Expr(Expr),
    True,
    False,
}

#[derive(Clone, Debug)]
pub enum WhenItem {
    Any,
    /// [NOT] value [THRU value].
    Value(bool, Expr, Option<Expr>),
    Cond(Cond),
}

#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)]
pub enum PerfCtl {
    Once,
    Times(Operand),
    /// The condition, and true for WITH TEST AFTER.
    Until(Cond, bool),
    Varying {
        var: Ref,
        from: Operand,
        by: Operand,
        until: Cond,
        test_after: bool,
    },
}

#[derive(Clone, Debug)]
pub struct Arith {
    pub verb: Verb,
    /// The operands before TO, FROM, BY or INTO.
    pub ops: Vec<Operand>,
    /// With GIVING: the operand after TO, FROM, BY or INTO.
    pub second: Option<Operand>,
    /// DIVIDE a BY b rather than DIVIDE a INTO b.
    pub by: bool,
    pub giving: bool,
    pub targets: Vec<Target>,
    pub remainder: Option<Ref>,
    pub on_error: Option<Vec<Stmt>>,
    pub not_error: Option<Vec<Stmt>>,
}

#[derive(Clone, Debug)]
pub enum S {
    /// The source, and each receiver with its TRUNCATED mark.
    Move(Operand, Vec<(Ref, bool)>),
    Compute {
        targets: Vec<Target>,
        expr: Expr,
        on_error: Option<Vec<Stmt>>,
        not_error: Option<Vec<Stmt>>,
    },
    Arith(Arith),
    If(Cond, Vec<Stmt>, Option<Vec<Stmt>>),
    Evaluate {
        subject: EvalSubject,
        whens: Vec<(Vec<WhenItem>, Vec<Stmt>)>,
        other: Option<Vec<Stmt>>,
    },
    /// An out-of-line PERFORM: the first paragraph, and the last when it
    /// is another. A section is performed from its header to its last
    /// paragraph, and so is a THRU that names a section.
    PerformPara(usize, Option<usize>, PerfCtl),
    PerformInline(Vec<Stmt>, PerfCtl),
    GoTo(usize),
    /// EXIT PARAGRAPH, or (true) EXIT SECTION: on to the landing after
    /// the paragraph, or after the section.
    ExitTo(usize, bool),
    Alter(usize, usize),
    Open(Vec<(OpenMode, usize)>),
    /// For a file read one record after the other, `at_end` and
    /// `not_at_end` are AT END and NOT AT END. For a file read by key
    /// (ACCESS RANDOM) they are INVALID KEY and NOT INVALID KEY: what is
    /// done when no record was found, and when one was.
    Read {
        file: usize,
        into: Option<Ref>,
        /// KEY IS, as written.
        key: Option<Ref>,
        at_end: Option<Vec<Stmt>>,
        not_at_end: Option<Vec<Stmt>>,
    },
    /// STRING: the sending fields in groups, each group with what its
    /// fields are DELIMITED BY (nothing for SIZE), put one after the
    /// other into the receiver, from its first character or from the one
    /// the POINTER item names. Nothing else of the receiver is changed.
    StringInto {
        groups: Vec<(Vec<Operand>, Option<Operand>)>,
        into: Ref,
        pointer: Option<Ref>,
        overflow: Option<Vec<Stmt>>,
        not_overflow: Option<Vec<Stmt>>,
    },
    Write {
        rec: Ref,
        from: Option<Operand>,
        /// INVALID KEY and NOT INVALID KEY, for an indexed file.
        invalid: Option<Vec<Stmt>>,
        not_invalid: Option<Vec<Stmt>>,
    },
    Rewrite {
        rec: Ref,
        from: Option<Operand>,
        invalid: Option<Vec<Stmt>>,
        not_invalid: Option<Vec<Stmt>>,
    },
    /// DELETE of a record of an indexed file: the one last read, or with
    /// ACCESS RANDOM the one whose key is in the record area.
    Delete {
        file: usize,
        invalid: Option<Vec<Stmt>>,
        not_invalid: Option<Vec<Stmt>>,
    },
    Close(Vec<usize>),
    Call {
        target: CallTarget,
        args: Vec<(By, Operand)>,
        /// ON EXCEPTION (or ON OVERFLOW): the program could not be called.
        on_exception: Option<Vec<Stmt>>,
        not_exception: Option<Vec<Stmt>>,
    },
    Cancel(Vec<CallTarget>),
    /// ACCEPT: a line of the system input, or the date or the time, into
    /// an item.
    Accept(Ref, AcceptFrom),
    /// INITIALIZE: every elementary item of each operand gets zero if it
    /// is numeric and spaces if it is not; FILLER and what REDEFINES
    /// other storage are left as they are.
    Initialize(Vec<Ref>),
    /// The operands, and true for WITH NO ADVANCING.
    Display(Vec<Operand>, bool),
    StopRun,
    Goback,
    Exit,
    Continue,
    /// NEXT SENTENCE, as what an IF does: on to after the next period,
    /// out of every statement it stands in.
    NextSentence,
    SetTrue(Vec<(usize, Ref)>),
    /// Written by the translation where a VALIDATE has made its tests: the
    /// record, and the item that holds "Y" if it passed. Nothing in the
    /// COBOL that is written; the interpreter's monitor reads it.
    Passed(ItemId, ItemId),
    /// Neo: check an UNTRUSTED record or a part of one.
    Validate {
        target: Ref,
        invalid: Vec<Stmt>,
        not_invalid: Vec<Stmt>,
    },
    /// Only after lowering: MOVE n TO RETURN-CODE, in a check COBOL Neo
    /// wrote.
    ReturnCode(i32),
}

#[derive(Clone, Debug)]
pub struct Stmt {
    /// Unique in the program; survives lowering.
    pub id: usize,
    pub line: Line,
    /// True when a period follows the statement.
    pub period: bool,
    /// True for a statement COBOL Neo generated.
    pub generated: bool,
    pub kind: S,
}

#[derive(Clone, Debug)]
pub struct Para {
    pub line: Line,
    /// As written. Empty for statements before the first paragraph name.
    pub name: String,
    pub stmts: Vec<Stmt>,
    /// For the header of a section (`name SECTION.`, with the statements
    /// before its first paragraph): the last paragraph of the section, or
    /// the header itself when it has none.
    pub section_end: Option<usize>,
    /// The header of the section this paragraph is in.
    pub in_section: Option<usize>,
    /// Not a paragraph of the source: the place EXIT PARAGRAPH or EXIT
    /// SECTION goes to. It has no name and no statements. The landing of
    /// EXIT PARAGRAPH is the end of the paragraph before it, and what
    /// performs that paragraph performs it too. The landing of EXIT
    /// SECTION (`ends_section`) is the unnamed empty paragraph after the
    /// last paragraph of the section, as the Language Reference has it:
    /// what performs the section performs it, and what performs the last
    /// paragraph alone does not.
    pub landing: bool,
    pub ends_section: bool,
}

#[derive(Clone, Debug)]
pub enum Assign {
    Literal(String),
    Name(String),
}

#[derive(Clone, Debug)]
pub struct FileDef {
    pub line: Line,
    pub name: String,
    pub assign: Assign,
    pub line_sequential: bool,
    /// ORGANIZATION IS INDEXED: records are found by their key, and read
    /// one after the other in the order of their keys.
    pub indexed: bool,
    /// ACCESS MODE IS RANDOM: a READ, REWRITE or DELETE names its record
    /// by the key in the record area.
    pub random: bool,
    /// RECORD KEY: an item of the record, for an indexed file.
    pub key: Option<Ref>,
    /// ALTERNATE RECORD KEY, each without DUPLICATES: other items of the
    /// record by which one record, and no more than one, is found.
    pub alternates: Vec<Ref>,
    /// ORGANIZATION, ACCESS and RECORD KEY clauses as written, for the
    /// output.
    pub clauses: Vec<String>,
    pub status: Option<Ref>,
    pub fd_line: Line,
    pub fd_clauses: Vec<String>,
    /// Records of varying length, as long as an item says.
    pub varying: Option<Varying>,
    pub records: Vec<ItemId>,
    pub rec_size: usize,
    pub offset: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Program {
    pub name: String,
    pub line: Line,
    /// Marked NEO: under strict-new, findings here are errors.
    pub neo: bool,
    pub files: Vec<FileDef>,
    pub items: Vec<Item>,
    pub conds: Vec<Cond88>,
    /// Level-01 and level-77 items of WORKING-STORAGE, in order.
    pub working: Vec<ItemId>,
    pub has_working: bool,
    /// Level-01 and level-77 items of the LINKAGE SECTION, in order.
    pub linkage: Vec<ItemId>,
    pub has_linkage: bool,
    /// RETURN-CODE: a binary item of four digits that every program has
    /// and none describes. It is in no section, and is not written out.
    pub return_code: Option<ItemId>,
    /// What FUNCTION CURRENT-DATE gives, where a program asks for it: 21
    /// characters that a MOVE of the function is a MOVE of.
    pub current_date: Option<ItemId>,
    /// PROCEDURE DIVISION USING: the items of the LINKAGE SECTION that
    /// stand for the arguments of the CALL, in order.
    pub using: Vec<ItemId>,
    pub paras: Vec<Para>,
    pub proc_line: Line,
    pub comments: Vec<(Line, String)>,
    /// Lines with text after column 72 that is not a sequence number, and is not read.
    pub cut: Vec<Line>,
    /// Those of them with a tab character in them.
    pub tabbed: Vec<Line>,
    /// Where each line was written, when COPY brought copybooks in: the
    /// lines of a program are then numbered through the text put together.
    pub sources: crate::copy::Sources,
    /// Bytes of storage: file records, then WORKING-STORAGE, then the
    /// LINKAGE SECTION (which stands for storage of the caller).
    pub storage: usize,
    pub next_stmt_id: usize,
}

impl Program {
    /// The level-01 (or 77) item an item belongs to.
    pub fn root(&self, mut id: ItemId) -> ItemId {
        while let Some(p) = self.items[id].parent {
            id = p;
        }
        id
    }

    pub fn ancestors(&self, id: ItemId) -> Vec<ItemId> {
        let mut out = Vec::new();
        let mut cur = self.items[id].parent;
        while let Some(p) = cur {
            out.push(p);
            cur = self.items[p].parent;
        }
        out
    }

    pub fn descendants(&self, id: ItemId) -> Vec<ItemId> {
        let mut out = Vec::new();
        let mut stack = self.items[id].children.clone();
        while let Some(c) = stack.pop() {
            out.push(c);
            stack.extend(self.items[c].children.iter().copied());
        }
        out
    }

    /// The elementary items under an item, or the item itself, in storage order.
    pub fn elementary(&self, id: ItemId) -> Vec<ItemId> {
        if self.items[id].children.is_empty() {
            return vec![id];
        }
        let mut out = Vec::new();
        for &c in &self.items[id].children {
            out.extend(self.elementary(c));
        }
        out
    }

    /// The OCCURS counts that apply to an item, outermost first, each with the
    /// byte size of one of its elements.
    pub fn dims(&self, id: ItemId) -> Vec<(u32, usize)> {
        let mut chain = self.ancestors(id);
        chain.reverse();
        chain.push(id);
        chain
            .iter()
            .filter_map(|&a| self.items[a].occurs.map(|n| (n, self.items[a].size)))
            .collect()
    }

    /// The bytes an item can ever cover: from its first occurrence to the end
    /// of the last one, across every enclosing table.
    pub fn span(&self, id: ItemId) -> (usize, usize) {
        let it = &self.items[id];
        let mut len = it.total();
        let mut top = id;
        for a in self.ancestors(id) {
            if self.items[a].occurs.is_some() {
                top = a;
            }
        }
        if top != id {
            // Inside a table: any byte of the table from this item's offset on.
            let t = &self.items[top];
            len = t.offset + t.total() - it.offset;
        }
        (it.offset, len)
    }

    /// The table of OCCURS DEPENDING ON that lies in a group, if one
    /// does: the group is then as long as the object of the table says.
    pub fn odo_in(&self, id: ItemId) -> Option<ItemId> {
        self.descendants(id)
            .into_iter()
            .find(|&d| self.items[d].depending.is_some())
    }

    /// True when an entry of the source redefines the item. (The views
    /// that reference modification makes lie over an item too, and are
    /// not that.)
    pub fn is_redefined(&self, id: ItemId) -> bool {
        self.items
            .iter()
            .any(|o| o.redefines == Some(id) && !o.generated)
    }

    /// True when the item, or an item it lies in, redefines or is redefined.
    pub fn in_redefinition(&self, id: ItemId) -> bool {
        let mut chain = self.ancestors(id);
        chain.push(id);
        chain
            .iter()
            .any(|&a| self.items[a].redefines.is_some() || self.is_redefined(a))
    }

    /// What VALIDATE of an item covers: the item and what lies under it, but
    /// not storage that is redefined, which has to be validated view by view.
    pub fn validate_set(&self, id: ItemId) -> Vec<ItemId> {
        let mut out = vec![id];
        for &c in &self.items[id].children {
            let family = self.items[c].redefines.is_some() || self.is_redefined(c);
            if !family {
                out.extend(self.validate_set(c));
            }
        }
        out
    }

    /// True when a reference can name this item and no other: no other
    /// item, and no condition name, has its name under the names this one
    /// has above it. COBOL lets two items share a name and what is above
    /// them, as long as no statement names either.
    pub fn nameable(&self, id: ItemId) -> bool {
        let above = |i: ItemId| -> Vec<String> {
            self.ancestors(i)
                .into_iter()
                .filter(|&a| !self.items[a].is_filler())
                .map(|a| self.items[a].name.to_ascii_uppercase())
                .collect()
        };
        let name = &self.items[id].name;
        let mine = above(id);
        // The qualifiers of a reference are found in order among the
        // names above an item, and need not be all of them.
        let fits = |theirs: &[String]| {
            let mut left = theirs.iter();
            mine.iter().all(|q| left.any(|t| t == q))
        };
        let another = self.items.iter().enumerate().any(|(j, it)| {
            j != id && !it.generated && it.name.eq_ignore_ascii_case(name) && fits(&above(j))
        });
        let a_condition = self.conds.iter().any(|c| {
            let mut theirs = vec![self.items[c.parent].name.to_ascii_uppercase()];
            theirs.extend(above(c.parent));
            c.name.eq_ignore_ascii_case(name) && fits(&theirs)
        });
        !another && !a_condition
    }

    /// True for what FUNCTION CURRENT-DATE gives, or some characters of it.
    pub fn is_current_date(&self, id: ItemId) -> bool {
        self.current_date.is_some()
            && (Some(id) == self.current_date || self.view_base(id) == self.current_date)
    }

    /// For the view that reference modification makes of an item: the
    /// item.
    pub fn view_base(&self, id: ItemId) -> Option<ItemId> {
        let it = &self.items[id];
        if it.generated {
            it.redefines
        } else {
            None
        }
    }

    /// The elementary items INITIALIZE of an item sets: those of the item
    /// that have a name, leaving out what redefines other storage (and
    /// all under it).
    pub fn initialize_set(&self, id: ItemId) -> Vec<ItemId> {
        let it = &self.items[id];
        if it.children.is_empty() {
            return if it.is_filler() { Vec::new() } else { vec![id] };
        }
        let mut out = Vec::new();
        for &c in &it.children {
            if self.items[c].redefines.is_none() {
                out.extend(self.initialize_set(c));
            }
        }
        out
    }

    /// Where every occurrence of an item starts.
    pub fn occurrences(&self, id: ItemId) -> Vec<usize> {
        let mut offs = vec![self.items[id].offset];
        for (n, size) in self.dims(id) {
            offs = offs
                .iter()
                .flat_map(|o| (0..n as usize).map(move |k| o + k * size))
                .collect();
        }
        offs
    }

    pub fn para_index(&self, name: &str) -> Option<usize> {
        self.paras
            .iter()
            .position(|p| !p.name.is_empty() && p.name.eq_ignore_ascii_case(name))
    }

    /// The first binary item of one or two digits: GnuCOBOL gives such an
    /// item one byte unless told otherwise, IBM two.
    pub fn short_binary(&self) -> Option<ItemId> {
        (0..self.items.len()).find(|&id| {
            let it = &self.items[id];
            it.usage == Usage::Binary
                && !it.generated
                && matches!(it.kind, Kind::Num { digits, .. } if digits <= 2)
        })
    }

    /// A paragraph or a section as a statement names it: with OF and its
    /// section when another section has a paragraph of the same name.
    pub fn para_words(&self, i: usize) -> Vec<String> {
        let para = &self.paras[i];
        let same = self
            .paras
            .iter()
            .filter(|q| q.name.eq_ignore_ascii_case(&para.name))
            .count();
        match para.in_section {
            Some(s) if same > 1 => vec![
                para.name.clone(),
                "OF".to_string(),
                self.paras[s].name.clone(),
            ],
            _ => vec![para.name.clone()],
        }
    }

    /// PERFORM as it is written: a section alone where the paragraphs
    /// performed are a whole section, THRU otherwise.
    pub fn perform_words(&self, a: usize, z: Option<usize>) -> Vec<String> {
        let mut t = self.para_words(a);
        if let Some(z) = self.thru(a, z) {
            t.push("THRU".to_string());
            t.extend(self.para_words(z));
        }
        t
    }

    /// The paragraph a PERFORM of `a` to `z` names after THRU, if it is
    /// written with THRU: not when what is performed is one paragraph
    /// (with its landing) or a whole section.
    pub fn thru(&self, a: usize, z: Option<usize>) -> Option<usize> {
        let z = z?;
        if self.paras[a].section_end == Some(z) {
            return None;
        }
        let p = &self.paras[z];
        if p.ends_section {
            // Through to the end of a section with an EXIT SECTION: only
            // the section's name says that.
            return p.in_section;
        }
        if p.landing {
            // The landing of EXIT PARAGRAPH stands for its paragraph.
            return if z - 1 == a { None } else { Some(z - 1) };
        }
        Some(z)
    }

    pub fn new_stmt(&mut self, line: Line, kind: S) -> Stmt {
        let id = self.next_stmt_id;
        self.next_stmt_id += 1;
        Stmt {
            id,
            line,
            period: false,
            generated: true,
            kind,
        }
    }
}
