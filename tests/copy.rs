// SPDX-License-Identifier: AGPL-3.0-only
//! COPY: the text of a copybook is read where the statement stands, with
//! what REPLACING asks for changed; every line keeps the file and the line
//! it was written at; and what cannot be read is refused, never passed over.
mod common;

use cobol_neo::copy::NoLibrary;
use cobol_neo::diag::{Diag, Level, Options, Sev, SYNTAX, UNSUPPORTED};
use cobol_neo::{build, build_in, check_source_in};

fn options() -> Options {
    Options::new(Level::Warn)
}

fn checked(src: &str, books: &[(&str, &str)]) -> Vec<Diag> {
    match check_source_in(src, &common::library(books), &options()) {
        Ok(c) => c.analysis.diags,
        Err(d) => panic!("the test program was refused: {}\n{}", d, src),
    }
}

fn refused(src: &str, books: &[(&str, &str)]) -> Diag {
    match check_source_in(src, &common::library(books), &options()) {
        Ok(_) => panic!("the test program was let through:\n{}", src),
        Err(d) => d,
    }
}

/// The line of a text (1-based) holding `needle`.
fn line_of(text: &str, needle: &str) -> u32 {
    text.lines()
        .position(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("no line has {}", needle)) as u32
        + 1
}

const ACCT: &str = "\
\x20     * The account record.
       01  :P:-REC.
           05  :P:-ID          PIC 9(4).
           05  :P:-BALANCE     PIC S9(5)V99 COMP-3.
           05  :P:-NAME        PIC X(10).
";

const SHOW: &str = "\
\x20          DISPLAY WS-ID \" \" WS-NAME.
           ADD 1 TO COUNTER.
";

const MAIN: &str = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. COPYT.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       COPY ACCT REPLACING ==:P:== BY ==WS==.
       01  COUNTER             PIC 9(2) VALUE 0.
       01  SMALL               PIC 9(2).
       PROCEDURE DIVISION.
       MAIN-PARA.
           MOVE 12 TO WS-ID.
           MOVE \"ABC\" TO WS-NAME.
           MOVE 100.5 TO WS-BALANCE.
           COPY SHOW.
           MOVE WS-BALANCE TO SMALL.
           DISPLAY COUNTER \" \" SMALL.
           STOP RUN.
";

#[test]
fn copy_brings_in_data_and_statements() {
    let r = common::differential_books("copy_basic", MAIN, &[("ACCT", ACCT), ("SHOW", SHOW)], &[]);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "0012 ABC       \n01 00\n"
    );
}

#[test]
fn a_finding_names_the_copybook_its_line_and_the_copy() {
    let d = checked(MAIN, &[("ACCT", ACCT), ("SHOW", SHOW)]);
    let neo1: Vec<&Diag> = d.iter().filter(|d| d.code == "NEO1").collect();
    assert_eq!(neo1.len(), 3, "{:#?}", d);
    // ADD 1 TO COUNTER is line 2 of SHOW, which line 13 of the source copies.
    let add = neo1[0];
    assert_eq!(add.file.as_deref(), Some("SHOW"));
    assert_eq!(add.line, 2);
    assert_eq!(add.copied_at, Some(line_of(MAIN, "COPY SHOW")));
    assert!(add.msg.contains("COUNTER"), "{}", add.msg);
    let shown = add.render("main.cbl");
    assert!(
        shown.starts_with("SHOW:2: warning[NEO1]:")
            && shown.contains("\n    copied by main.cbl:13"),
        "{}",
        shown
    );
    // The lines of the source after a COPY keep their own numbers.
    for m in &neo1[1..] {
        assert_eq!(m.file, None);
        assert_eq!(m.copied_at, None);
        assert_eq!(m.line, line_of(MAIN, "MOVE WS-BALANCE TO SMALL"));
        assert!(m.render("main.cbl").starts_with("main.cbl:14: "));
    }
}

#[test]
fn the_source_map_names_the_copybook_of_each_line() {
    let b = build_in(
        MAIN,
        "main.cbl",
        &common::library(&[("ACCT", ACCT), ("SHOW", SHOW)]),
        &options(),
    )
    .unwrap_or_else(|d| panic!("{:#?}", d));
    let lines: Vec<&str> = b.output.cobol.lines().collect();
    assert_eq!(lines.len(), b.output.map.len());
    let at = |needle: &str| {
        let i = lines
            .iter()
            .position(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("{} is not in the translation", needle));
        &b.output.map[i]
    };
    let id = at("05  WS-ID");
    assert_eq!((id.file.as_deref(), id.source), (Some("ACCT"), 3));
    let comment = at("The account record");
    assert_eq!(
        (comment.file.as_deref(), comment.source, comment.kind),
        (Some("ACCT"), 1, "comment")
    );
    let add = at("ADD 1 TO COUNTER");
    assert_eq!((add.file.as_deref(), add.source), (Some("SHOW"), 2));
    let counter = at("01  COUNTER");
    assert_eq!((counter.file.as_deref(), counter.source), (None, 6));
    let stop = at("STOP RUN");
    assert_eq!((stop.file.as_deref(), stop.source), (None, 16));
    let json = cobol_neo::emit::map_json(&b.output, "main.cbl", "main.cob");
    assert!(
        json.contains("\"source\": 2, \"file\": \"SHOW\", \"kind\": \"source\""),
        "{}",
        json
    );
    assert!(
        json.contains("\"source\": 16, \"kind\": \"source\""),
        "{}",
        json
    );
}

/// A program whose WORKING-STORAGE and PROCEDURE DIVISION are given.
fn program(data: &str, body: &str) -> String {
    format!(
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. T.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n{}       PROCEDURE DIVISION.\n       MAIN-PARA.\n{}           STOP RUN.\n",
        data, body
    )
}

/// The translation of a source, which must be translated.
fn cobol(src: &str, books: &[(&str, &str)]) -> String {
    match build_in(src, "t.cbl", &common::library(books), &options()) {
        Ok(b) => b.output.cobol,
        Err(d) => panic!("not translated: {:#?}\n{}", d, src),
    }
}

#[test]
fn replacing_changes_the_text_as_cobol_defines_it() {
    // The book, the REPLACING phrase, and the text the book then stands for.
    let cases: [(&str, &str, &str); 15] = [
        // A word by a word, whatever the case it is written in.
        (
            "       01  OLD-NAME PIC 9(3) VALUE 5.\n",
            "old-name BY NEW-NAME",
            "       01  NEW-NAME PIC 9(3) VALUE 5.\n",
        ),
        // A literal by a literal.
        (
            "       01  A PIC X(3) VALUE \"ABC\".\n       01  B PIC 9(3) VALUE 5.\n",
            "\"ABC\" BY \"XYZ\" 5 BY 7",
            "       01  A PIC X(3) VALUE \"XYZ\".\n       01  B PIC 9(3) VALUE 7.\n",
        ),
        // A literal is not a word of the same spelling.
        (
            "       01  ABC PIC X(3) VALUE \"ABC\".\n",
            "\"ABC\" BY \"XYZ\"",
            "       01  ABC PIC X(3) VALUE \"XYZ\".\n",
        ),
        // Pseudo-text of several words.
        (
            "       01  A PIC X(10).\n       01  B PIC X(5).\n",
            "==PIC X(10)== BY ==PIC X(20) VALUE SPACES==",
            "       01  A PIC X(20) VALUE SPACES.\n       01  B PIC X(5).\n",
        ),
        // A picture is words too: its parentheses stand alone.
        (
            "       01  A PIC X(10).\n       01  B PIC 9(10).\n",
            "==X(10)== BY ==X(20)==",
            "       01  A PIC X(20).\n       01  B PIC 9(10).\n",
        ),
        (
            "       01  A PIC 9(LEN).\n",
            "LEN BY 4",
            "       01  A PIC 9(4).\n",
        ),
        // Part of a word, marked off by colons.
        (
            "       01  :T:-A PIC 9.\n       01  WS-:T:-B PIC 9.\n       01  C:T: PIC 9.\n",
            "==:T:== BY ==X==",
            "       01  X-A PIC 9.\n       01  WS-X-B PIC 9.\n       01  CX PIC 9.\n",
        ),
        // Text replaced by nothing.
        (
            "       01  A PIC 9(3) VALUE 5.\n",
            "==VALUE 5== BY ====",
            "       01  A PIC 9(3).\n",
        ),
        // The first phrase that matches is carried out, and what it put
        // in is not looked at again.
        (
            "       01  A PIC 9.\n       01  B PIC 9.\n",
            "A BY B B BY C",
            "       01  B PIC 9.\n       01  C PIC 9.\n",
        ),
        (
            "       01  A PIC 9.\n",
            "==A PIC== BY ==B PIC== A BY C",
            "       01  B PIC 9.\n",
        ),
        // Text that matches from its first word only is left alone.
        (
            "       01  A PIC 9 VALUE 5.\n       01  B PIC 9 VALUE 6.\n",
            "==VALUE 6== BY ==VALUE 7==",
            "       01  A PIC 9 VALUE 5.\n       01  B PIC 9 VALUE 7.\n",
        ),
        // Commas and semicolons count as spaces.
        (
            "       01  A PIC 9, VALUE 5.\n",
            "==PIC 9 VALUE 5== BY ==PIC 99 VALUE 6==",
            "       01  A PIC 99 VALUE 6.\n",
        ),
        // A literal in hexadecimal notation goes through as it is.
        (
            "       01  A PIC X(2) VALUE X\"0D0A\".\n       01  B PIC 9 VALUE 5.\n",
            "5 BY 7",
            "       01  A PIC X(2) VALUE X\"0D0A\".\n       01  B PIC 9 VALUE 7.\n",
        ),
        // One by another, in pseudo-text as well.
        (
            "       01  A PIC X(2) VALUE X\"0D0A\".\n       01  B PIC X VALUE X'00'.\n",
            "X'0D0A' BY X\"4142\" ==X\"00\"== BY ==X\"FF\"==",
            "       01  A PIC X(2) VALUE X\"4142\".\n       01  B PIC X VALUE X\"FF\".\n",
        ),
        // It is not the literal that has its digits for characters.
        (
            "       01  A PIC X(4) VALUE \"4142\".\n       01  B PIC X(2) VALUE X\"4142\".\n",
            "\"4142\" BY \"WXYZ\"",
            "       01  A PIC X(4) VALUE \"WXYZ\".\n       01  B PIC X(2) VALUE X\"4142\".\n",
        ),
    ];
    for (book, replacing, stands_for) in cases {
        let with_copy = program(
            &format!("       COPY BOOK\n           REPLACING {}.\n", replacing),
            "",
        );
        let written_out = program(stands_for, "");
        assert_eq!(
            cobol(&with_copy, &[("BOOK", book)]),
            cobol(&written_out, &[]),
            "REPLACING {}",
            replacing
        );
    }
}

#[test]
fn replacing_agrees_with_gnucobol() {
    let book = "\
\x20      01  :P:-TOTAL           PIC 9(LEN) VALUE START-AT.
       01  :P:-TEXT            PIC X(8) VALUE \"OLD\".
";
    let step = "\
\x20          ADD STEP TO :P:-TOTAL.
           DISPLAY :P:-TEXT \" \" :P:-TOTAL.
";
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. REPL.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       COPY BOOK REPLACING ==:P:== BY ==A==
                           LEN BY 4
                           START-AT BY 10
                           \"OLD\" BY \"FIRST\".
       COPY BOOK REPLACING ==:P:== BY ==B==
                           LEN BY 6
                           ==VALUE START-AT== BY ==VALUE 200==
                           \"OLD\" BY \"SECOND\".
       PROCEDURE DIVISION.
       MAIN-PARA.
           COPY STEP REPLACING ==:P:== BY ==A== STEP BY 5.
           COPY STEP REPLACING ==:P:== BY ==B== STEP BY 70.
           COPY STEP REPLACING ==:P:== BY ==A==
                               ==ADD STEP== BY ==SUBTRACT 3==
                               TO BY FROM.
           STOP RUN.
";
    let r = common::differential_books(
        "copy_replacing",
        src,
        &[("BOOK", book), ("STEP", step)],
        &[],
    );
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "FIRST    0015\nSECOND   000270\nFIRST    0012\n"
    );
}

#[test]
fn a_copybook_may_copy_another() {
    let outer = "\
\x20      01  OUTER-A             PIC 9(2) VALUE 1.
       COPY INNER.
       01  OUTER-B             PIC 9(2) VALUE 3.
";
    let inner = "\
\x20      01  INNER-A             PIC 9(2) VALUE 2.
       01  TINY                PIC 9.
";
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. NEST.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       COPY OUTER.
       01  LAST-ONE            PIC 9(2) VALUE 4.
       PROCEDURE DIVISION.
       MAIN-PARA.
           DISPLAY OUTER-A INNER-A OUTER-B LAST-ONE.
           MOVE OUTER-B TO TINY.
           STOP RUN.
";
    let books = [("OUTER", outer), ("INNER", inner)];
    let r = common::differential_books("copy_nested", src, &books, &[]);
    assert_eq!(String::from_utf8_lossy(&r.stdout), "01020304\n");

    // A finding about an item of the inner book is on the MOVE, in the
    // source; one in the inner book names the COPY of the source.
    let with_finding = [
        ("OUTER", outer),
        (
            "INNER",
            "       01  INNER-A             PIC 9(2) VALUE 2.\n       01  TINY                PIC 9.\n       01  G. 05 E PIC 9 OCCURS 5 INDEXED BY IX.\n",
        ),
    ];
    let d = refused(src, &with_finding);
    assert_eq!(d.code, UNSUPPORTED);
    assert_eq!(d.file.as_deref(), Some("INNER"));
    assert_eq!(d.line, 3);
    assert_eq!(d.copied_at, Some(5), "the COPY OUTER of the source");
}

#[test]
fn files_can_be_described_in_copybooks() {
    let select = "\
\x20          SELECT OUT-FILE ASSIGN TO \"out.dat\"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS OUT-STATUS.
";
    let fd = "\
\x20      FD  OUT-FILE.
       01  OUT-REC             PIC X(12).
";
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. FILES.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           COPY SEL.
       DATA DIVISION.
       FILE SECTION.
       COPY FD-OUT.
       WORKING-STORAGE SECTION.
       01  OUT-STATUS          PIC X(2).
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN OUTPUT OUT-FILE.
           IF OUT-STATUS NOT = \"00\"
               DISPLAY \"OPEN \" OUT-STATUS
               STOP RUN
           END-IF.
           MOVE \"FROM A BOOK\" TO OUT-REC.
           WRITE OUT-REC.
           IF OUT-STATUS NOT = \"00\"
               DISPLAY \"WRITE \" OUT-STATUS
           END-IF.
           CLOSE OUT-FILE.
           IF OUT-STATUS NOT = \"00\"
               DISPLAY \"CLOSE \" OUT-STATUS
           END-IF.
           STOP RUN.
";
    let r = common::differential_books("copy_files", src, &[("SEL", select), ("FD-OUT", fd)], &[]);
    assert_eq!(r.files["out.dat"], b"FROM A BOOK\n");
}

#[test]
fn a_copy_may_stand_anywhere_a_word_may() {
    // In the middle of a statement, and with text after it on its line.
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. MID.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  A PIC 9(2) VALUE 7. COPY ITEM. 01  C PIC 9.
       PROCEDURE DIVISION.
       MAIN-PARA.
           DISPLAY COPY WHAT. .
           MOVE A TO C.
           STOP RUN.
";
    let books = [
        ("ITEM", "       01  B PIC 9(2) VALUE 8.\n"),
        ("WHAT", "           A \"-\" B\n"),
    ];
    let r = common::differential_books("copy_anywhere", src, &books, &[]);
    assert_eq!(String::from_utf8_lossy(&r.stdout), "07-08\n");
    // C is on line 5 of the source, after the copybook; so is A.
    let d = checked(src, &books);
    let neo1: Vec<&Diag> = d.iter().filter(|d| d.code == "NEO1").collect();
    assert_eq!(neo1.len(), 1, "{:#?}", d);
    assert_eq!((neo1[0].file.as_deref(), neo1[0].line), (None, 9));
    let b = build_in(src, "t.cbl", &common::library(&books), &options()).unwrap();
    let lines: Vec<&str> = b.output.cobol.lines().collect();
    for (needle, file, line) in [
        ("01  A ", None, 5),
        ("01  B ", Some("ITEM"), 1),
        ("01  C ", None, 5),
    ] {
        let i = lines.iter().position(|l| l.contains(needle)).unwrap();
        assert_eq!(
            (b.output.map[i].file.as_deref(), b.output.map[i].source),
            (file, line),
            "{}",
            needle
        );
    }
}

#[test]
fn a_copy_that_cannot_be_carried_out_is_refused_with_its_line() {
    let data = |entry: &str| program(&format!("       01  N PIC 9 VALUE 1.\n{}", entry), "");
    let book = ("BOOK", "       01  B PIC 9.\n");
    // The entry, the books, the code, and what the message says.
    type Case<'a> = (&'a str, Vec<(&'a str, &'a str)>, &'a str, &'a str);
    let cases: [Case; 12] = [
        (
            "       COPY NOWHERE.\n",
            vec![book],
            SYNTAX,
            "COPY NOWHERE: the copybook was not found",
        ),
        (
            "       COPY NOWHERE OF LIB.\n",
            vec![book],
            SYNTAX,
            "COPY NOWHERE OF LIB: the copybook was not found",
        ),
        ("       COPY.\n", vec![book], SYNTAX, "name of a copybook"),
        (
            "       COPY BOOK\n       01  X PIC 9.\n",
            vec![book],
            SYNTAX,
            "must end with a period",
        ),
        (
            "       COPY BOOK REPLACING B BY.\n",
            vec![book],
            SYNTAX,
            "expected in COPY ... REPLACING",
        ),
        (
            "       COPY BOOK REPLACING B C.\n",
            vec![book],
            SYNTAX,
            "BY expected",
        ),
        (
            "       COPY BOOK REPLACING ==== BY ==C==.\n",
            vec![book],
            SYNTAX,
            "cannot be empty",
        ),
        (
            "       COPY BOOK REPLACING ==B== BY ==C.\n",
            vec![book],
            SYNTAX,
            "not closed",
        ),
        (
            "       COPY BOOK REPLACING LEADING ==B== BY ==C==.\n",
            vec![book],
            UNSUPPORTED,
            "LEADING",
        ),
        (
            "       COPY SELF.\n",
            vec![("SELF", "       01  S PIC 9.\n       COPY SELF.\n")],
            SYNTAX,
            "copies itself",
        ),
        (
            "       COPY ONE.\n",
            vec![("ONE", "       COPY TWO.\n"), ("TWO", "       COPY one.\n")],
            SYNTAX,
            "copies itself",
        ),
        (
            "       COPY OUTER REPLACING A BY B.\n",
            vec![("OUTER", "       COPY BOOK REPLACING B BY C.\n"), book],
            SYNTAX,
            "only one may have REPLACING",
        ),
    ];
    for (entry, books, code, what) in cases {
        let src = data(entry);
        let d = refused(&src, &books);
        assert_eq!(d.code, code, "{}: {:?}", entry, d);
        assert_eq!(d.sev, Sev::Error);
        assert!(
            d.msg.contains(what),
            "{} should say {}: {}",
            entry,
            what,
            d.msg
        );
        if d.file.is_none() {
            assert!(
                d.line >= line_of(&src, "COPY"),
                "{}: line {}",
                entry,
                d.line
            );
        } else {
            assert_eq!(d.copied_at, Some(line_of(&src, "COPY")), "{}", entry);
        }
        assert!(build_in(&src, "t.cbl", &common::library(&books), &options()).is_err());
    }
    // Without a library every COPY is refused: none is passed over.
    let src = data("       COPY BOOK.\n");
    let d = cobol_neo::check_source(&src, Level::Warn).err().unwrap();
    assert_eq!((d.code, d.line), (SYNTAX, line_of(&src, "COPY BOOK")));
    assert!(d.msg.contains("no place to look"), "{}", d.msg);
    assert!(!d.fix.is_empty());
    assert!(build(&src, "t.cbl", Level::Warn).is_err());
    assert!(check_source_in(&src, &NoLibrary, &options()).is_err());
}

#[test]
fn what_is_wrong_in_a_copybook_is_reported_there() {
    let src = program("       01  N PIC 9 VALUE 1.\n       COPY BOOK.\n", "");
    let at = line_of(&src, "COPY BOOK");
    // The book, the code, the line in the book.
    let cases: [(&str, &str, u32); 5] = [
        // A literal that is not closed: found as the book is read.
        ("       01  A PIC X(3) VALUE \"AB.\n", SYNTAX, 1),
        // Outside what is read.
        (
            "       01  A PIC 9.\n       01  B PIC 9(4) COMP-5.\n",
            UNSUPPORTED,
            2,
        ),
        ("      D01  A PIC 9.\n", UNSUPPORTED, 1),
        // Not COBOL.
        (
            "       01  A PIC 9.\n\n       01  B PIC 9 VALUE.\n",
            SYNTAX,
            3,
        ),
        (
            "       01  A PIC 9.\n       REPLACE ==A== BY ==B==.\n",
            UNSUPPORTED,
            2,
        ),
    ];
    for (book, code, line) in cases {
        let d = refused(&src, &[("BOOK", book)]);
        assert_eq!(d.code, code, "{}: {:?}", book, d);
        assert_eq!(d.file.as_deref(), Some("BOOK"), "{}: {:?}", book, d);
        assert_eq!(d.line, line, "{}: {:?}", book, d);
        assert_eq!(d.copied_at, Some(at), "{}", book);
        assert!(
            d.render("main.cbl")
                .contains(&format!("\n    copied by main.cbl:{}", at)),
            "{}",
            d.render("main.cbl")
        );
    }
    // And what is wrong in the source after a COPY is on its own line.
    let src = program(
        "       COPY BOOK.\n       01  N PIC 9 VALUE 1.\n       01  B PIC 9(4) COMP-5.\n",
        "",
    );
    let d = refused(
        &src,
        &[(
            "BOOK",
            "       01  A PIC 9.\n       01  A2 PIC 9.\n       01  A3 PIC 9.\n",
        )],
    );
    assert_eq!((d.file.clone(), d.line), (None, line_of(&src, "COMP")));
}

#[test]
fn text_past_column_72_in_a_copybook_is_reported_there() {
    let long = format!(
        "           MOVE 1 TO A.{}MOVE 2 TO A.\n",
        " ".repeat(72 - 23)
    );
    let src = program("       01  A PIC 9.\n", "           COPY STEPS.\n");
    let d = checked(&src, &[("STEPS", &long)]);
    let cut: Vec<&Diag> = d.iter().filter(|d| d.code == SYNTAX).collect();
    assert_eq!(cut.len(), 1, "{:#?}", d);
    assert_eq!(
        (cut[0].file.as_deref(), cut[0].line, cut[0].sev),
        (Some("STEPS"), 1, Sev::Warning)
    );
}

#[test]
fn messages_that_name_a_line_name_the_copybook_too() {
    // NEO6 says where the status was set again; the generated check of a
    // subscript says which line it guards.
    let io = "\
\x20          WRITE OUT-REC.
           WRITE OUT-REC.
";
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. MSG.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT OUT-FILE ASSIGN TO \"out.dat\"
               FILE STATUS IS ST.
       DATA DIVISION.
       FILE SECTION.
       FD  OUT-FILE.
       01  OUT-REC             PIC X(4).
       WORKING-STORAGE SECTION.
       01  ST                  PIC X(2).
       01  I                   PIC 9(2) VALUE 3.
       01  T.
           05  E               PIC 9 OCCURS 5.
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN OUTPUT OUT-FILE.
           IF ST NOT = \"00\" STOP RUN.
           MOVE \"DATA\" TO OUT-REC.
           COPY IO.
           IF ST NOT = \"00\" STOP RUN.
           COPY TABLE-USE.
           CLOSE OUT-FILE.
           IF ST NOT = \"00\" STOP RUN.
           STOP RUN.
";
    let books = [("IO", io), ("TABLE-USE", "\n           MOVE 1 TO E(I).\n")];
    let d = checked(src, &books);
    let neo6: Vec<&Diag> = d.iter().filter(|d| d.code == "NEO6").collect();
    assert_eq!(neo6.len(), 1, "{:#?}", d);
    assert_eq!((neo6[0].file.as_deref(), neo6[0].line), (Some("IO"), 1));
    assert!(
        neo6[0].msg.contains("at line 2 of IO sets it again"),
        "{}",
        neo6[0].msg
    );
    let b = build_in(src, "t.cbl", &common::library(&books), &options()).unwrap();
    assert!(
        b.output
            .cobol
            .replace("\n      -    \"", "")
            .contains("(source line 2 of TABLE-USE)"),
        "{}",
        b.output.cobol
    );
}

#[test]
fn replacing_reaches_the_copybooks_copied_under_it() {
    let outer = "\
\x20      01  :P:-A               PIC 9(2) VALUE 1.
       COPY INNER.
";
    let inner = "\
\x20      01  :P:-B               PIC 9(2) VALUE 2.
";
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. CHAIN.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       COPY OUTER REPLACING ==:P:== BY ==X==.
       COPY OUTER REPLACING ==:P:== BY ==Y== 2 BY 3.
       PROCEDURE DIVISION.
       MAIN-PARA.
           DISPLAY X-A X-B Y-A Y-B.
           STOP RUN.
";
    let r = common::differential_books(
        "copy_chain",
        src,
        &[("OUTER", outer), ("INNER", inner)],
        &[],
    );
    // 2 BY 3 reaches the pictures as well: 9(2) became 9(3).
    assert_eq!(String::from_utf8_lossy(&r.stdout), "0102001003\n");
}
