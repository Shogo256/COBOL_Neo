// SPDX-License-Identifier: AGPL-3.0-only
//! Binary items (BINARY, COMP, COMP-4): two, four or eight bytes by the
//! number of digits, the high-order byte first, as IBM lays them out; and
//! stores cut to the digits of the PICTURE, as under TRUNC(STD).
mod common;

use cobol_neo::diag::{Diag, Level, Sev, GNUCOBOL, SYNTAX, UNSUPPORTED};
use cobol_neo::{build, check_source};

fn program(data: &str, body: &str) -> String {
    format!(
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. BIN.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n{}       PROCEDURE DIVISION.\n       MAIN-PARA.\n{}           STOP RUN.\n",
        data, body
    )
}

fn line_of(text: &str, needle: &str) -> u32 {
    text.lines()
        .position(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("no line has {}", needle)) as u32
        + 1
}

fn diags(src: &str) -> Vec<Diag> {
    match check_source(src, Level::Warn) {
        Ok(c) => c.analysis.diags,
        Err(d) => panic!("the test program was refused: {}\n{}", d, src),
    }
}

fn findings(src: &str, code: &str) -> Vec<Diag> {
    diags(src)
        .into_iter()
        .filter(|d| d.code == code && d.sev != Sev::Note)
        .collect()
}

#[test]
fn bytes_are_laid_out_as_ibm_lays_them_out() {
    // Every spelling, every size, written to a file as they are stored.
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. LAYOUT.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT OUT-FILE ASSIGN TO \"bytes.dat\"
               FILE STATUS IS ST.
       DATA DIVISION.
       FILE SECTION.
       FD  OUT-FILE.
       01  OUT-REC.
           05  U1              PIC 9 BINARY.
           05  U2              PIC 9(2) COMP.
           05  S4              PIC S9(4) COMPUTATIONAL.
           05  U5              PIC 9(5) COMP-4.
           05  S9              PIC S9(9) COMPUTATIONAL-4.
           05  U10             PIC 9(10) USAGE IS BINARY.
           05  S18             PIC S9(18) USAGE COMP.
           05  SV              PIC S9(3)V99 BINARY.
           05  GRP BINARY.
               10  G1          PIC 9(4).
               10  G3          PIC S9(5).
       WORKING-STORAGE SECTION.
       01  ST                  PIC X(2).
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN OUTPUT OUT-FILE.
           IF ST NOT = \"00\" STOP RUN.
           MOVE 7 TO U1.
           MOVE 99 TO U2.
           MOVE -1234 TO S4.
           MOVE 65536 TO U5.
           MOVE -1 TO S9.
           MOVE 9999999999 TO U10.
           MOVE -123456789012345678 TO S18.
           MOVE -1.5 TO SV.
           MOVE 258 TO G1.
           MOVE -2 TO G3.
           WRITE OUT-REC.
           IF ST NOT = \"00\" STOP RUN.
           CLOSE OUT-FILE.
           IF ST NOT = \"00\" STOP RUN.
           DISPLAY U1 \" \" U2 \" \" S4 \" \" U5 \" \" S9.
           DISPLAY U10 \" \" S18 \" \" SV.
           DISPLAY G1 \" \" G3.
           STOP RUN.
";
    let r = common::differential("binary_layout", src, &[]);
    let mut want: Vec<u8> = Vec::new();
    want.extend(7u16.to_be_bytes());
    want.extend(99u16.to_be_bytes());
    want.extend((-1234i16).to_be_bytes());
    want.extend(65536u32.to_be_bytes());
    want.extend((-1i32).to_be_bytes());
    want.extend(9_999_999_999u64.to_be_bytes());
    want.extend((-123_456_789_012_345_678i64).to_be_bytes());
    want.extend((-150i32).to_be_bytes());
    want.extend(258u16.to_be_bytes());
    want.extend((-2i32).to_be_bytes());
    assert_eq!(r.files["bytes.dat"], want);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "7 99 -1234 65536 -000000001\n9999999999 -123456789012345678 -001.50\n0258 -00002\n"
    );
}

#[test]
fn stores_are_cut_to_the_digits_of_the_picture() {
    let data = "\
\x20      01  U2                  PIC 9(2) BINARY.
       01  S4                  PIC S9(4) COMP.
       01  SV                  PIC S9(3)V99 BINARY.
       01  D5                  PIC 9(5) VALUE 12345.
";
    let body = "\
\x20          MOVE 123 TO U2. DISPLAY U2.
           MOVE -5 TO U2. DISPLAY U2.
           MOVE D5 TO S4. DISPLAY S4.
           ADD 99 TO U2 ON SIZE ERROR DISPLAY \"SIZE\" END-ADD.
           DISPLAY U2.
           MOVE 90 TO U2. ADD 20 TO U2. DISPLAY U2.
           COMPUTE SV ROUNDED = 2.345. DISPLAY SV.
           COMPUTE SV = -1000.5. DISPLAY SV.
           MULTIPLY S4 BY S4. DISPLAY S4.
           MOVE S4 TO D5. DISPLAY D5.
";
    let src = program(data, body);
    let r = common::differential("binary_stores", &src, &[]);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "23\n05\n+2345\nSIZE\n05\n10\n+002.35\n-000.50\n+9025\n09025\n"
    );
    // And each store that drops digits is a finding of NEO1, as for any
    // other numeric item.
    let neo1: Vec<u32> = findings(&src, "NEO1").iter().map(|d| d.line).collect();
    for l in [
        "MOVE 123 TO U2",
        "MOVE -5 TO U2",
        "MOVE D5 TO S4",
        "MOVE 90 TO U2",
        "COMPUTE SV = -1000.5",
        "MULTIPLY S4 BY S4",
    ] {
        assert!(neo1.contains(&line_of(&src, l)), "{}: {:?}", l, neo1);
    }
    let msg = &findings(&src, "NEO1")[0].msg;
    assert!(msg.contains("U2 (PIC 9(2) BINARY)"), "{}", msg);
}

#[test]
fn a_group_move_carries_the_bytes() {
    // The same four bytes seen as two halfwords and as characters.
    let data = "\
\x20      01  PAIR.
           05  HI              PIC 9(4) BINARY VALUE 8513.
           05  LO              PIC 9(4) BINARY VALUE 9026.
       01  TEXT-4              PIC X(4).
       01  BACK.
           05  B-HI            PIC 9(4) BINARY.
           05  B-LO            PIC 9(4) BINARY.
";
    let body = "\
\x20          MOVE PAIR TO TEXT-4.
           DISPLAY TEXT-4.
           MOVE \"#B!A\" TO TEXT-4.
           MOVE TEXT-4 TO BACK.
           DISPLAY B-HI \" \" B-LO.
";
    let r = common::differential("binary_group", &program(data, body), &[]);
    // 8513 is X'2141' (!A), 9026 X'2342' (#B).
    assert_eq!(String::from_utf8_lossy(&r.stdout), "!A#B\n9026 8513\n");
}

#[test]
fn validate_tests_that_a_binary_item_is_within_its_picture() {
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. VAL IS NEO PROGRAM.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  RAW                 PIC X(6).
       01  IN-REC UNTRUSTED.
           05  QTY             PIC 9(2) BINARY.
           05  DELTA           PIC S9(3) BINARY RANGE -500 THRU 500.
           05  TAG             PIC X(2).
       01  TOTAL               PIC S9(5) VALUE 0.
       PROCEDURE DIVISION.
       MAIN-PARA.
           MOVE X-GOOD TO IN-REC.
           PERFORM TRY-IT.
           MOVE X-QTY-OVER TO IN-REC.
           PERFORM TRY-IT.
           MOVE X-DELTA-OVER TO IN-REC.
           PERFORM TRY-IT.
           MOVE X-DELTA-RANGE TO IN-REC.
           PERFORM TRY-IT.
           DISPLAY TOTAL.
           STOP RUN.
       TRY-IT.
           VALIDATE IN-REC
               INVALID
                   DISPLAY \"INVALID\"
               NOT INVALID
                   COMPUTE TOTAL = QTY + DELTA
                   DISPLAY \"VALID \" QTY \" \" DELTA
           END-VALIDATE.
";
    // The records, made of binary items wide enough for any halfword:
    // QTY 300 is past two digits, DELTA 4000 past three, DELTA 800
    // outside its RANGE.
    let mut data = String::new();
    for (name, qty, delta) in [
        ("X-GOOD", 33, 321),
        ("X-QTY-OVER", 300, 321),
        ("X-DELTA-OVER", 33, 4000),
        ("X-DELTA-RANGE", 33, 800),
    ] {
        data.push_str(&format!(
            "       01  {}.\n           05  FILLER PIC 9(4) BINARY VALUE {}.\n           05  FILLER PIC S9(4) BINARY VALUE {}.\n           05  FILLER PIC X(2) VALUE \"OK\".\n",
            name, qty, delta
        ));
    }
    let src = src.replace("       01  RAW                 PIC X(6).\n", &data);
    let r = common::differential_not_read_again("binary_validate", &src, &[], Level::Strict);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "VALID 33 +321\nINVALID\nINVALID\nINVALID\n+00354\n"
    );
    let b = build(&src, "t.cbl", Level::Strict).unwrap();
    for l in [
        "IF QTY > 99",
        "IF DELTA < -999 OR DELTA > 999",
        "IF DELTA < -500 OR DELTA > 500",
    ] {
        assert!(
            b.output.cobol.lines().any(|c| c.trim() == l),
            "{:?} is not in the translation:\n{}",
            l,
            b.output.cobol
        );
    }
    assert!(!b.output.cobol.contains("QTY IS NOT NUMERIC"));
}

#[test]
fn a_value_past_the_picture_is_not_a_number_to_the_interpreter() {
    // 12336 in an item of two digits: what COBOL does with it is not
    // defined, and the interpreter stops there. (GnuCOBOL goes on with
    // the value as it is, 12336; a compiler that takes the PICTURE at its
    // word may not.)
    let data = "\
\x20      01  CHARS               PIC X(2) VALUE \"00\".
       01  VIEW REDEFINES CHARS.
           05  SMALL           PIC 9(2) BINARY.
       01  N                   PIC 9(5).
";
    let src = program(data, "           MOVE SMALL TO N.\n           DISPLAY N.\n");
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    let dir = common::workdir("binary_past");
    let run = cobol_neo::interp::run(&b.lowered, &dir);
    let e = run.error.expect("the run is stopped");
    assert!(e.contains("SMALL does not hold a number"), "{}", e);
}

#[test]
fn what_cannot_be_said_of_a_binary_item_is_refused() {
    let cases: [(&str, &str, &str, &str); 7] = [
        (
            "       01  G BINARY.\n           05  A PIC 9(4).\n           05  B PIC X(2).\n",
            "",
            UNSUPPORTED,
            "the alphanumeric item B in a group that is BINARY",
        ),
        (
            "       01  A PIC 9(4) BINARY.\n",
            "           IF A IS NUMERIC DISPLAY \"N\".\n",
            UNSUPPORTED,
            "IS NUMERIC of the binary item A",
        ),
        (
            "       01  A PIC X(4) BINARY.\n",
            "",
            SYNTAX,
            "A is alphanumeric and cannot be BINARY",
        ),
        (
            "       01  A PIC 9(4) COMP VALUE 12345.\n",
            "",
            SYNTAX,
            "does not fit",
        ),
        (
            "       01  A PIC 9(4) COMP-5.\n",
            "",
            UNSUPPORTED,
            "USAGE COMP-5 (only DISPLAY, COMP-3 and BINARY)",
        ),
        (
            "       01  A PIC 9(4) USAGE COMP-1.\n",
            "",
            UNSUPPORTED,
            "USAGE COMP-1",
        ),
        (
            "       01  A PIC 9(4) BINARY SYNCHRONIZED.\n",
            "",
            UNSUPPORTED,
            "SYNCHRONIZED",
        ),
    ];
    for (data, body, code, what) in cases {
        let src = program(data, body);
        let d = check_source(&src, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("let through:\n{}", src));
        assert_eq!(d.code, code, "{:?}", d);
        assert!(d.msg.contains(what), "{} expected in: {}", what, d.msg);
    }
}

#[test]
fn an_item_of_one_or_two_digits_is_noted_for_gnucobol() {
    let data = "\
\x20      01  WIDE                PIC 9(4) BINARY VALUE 1.
       01  SHORT-ONE           PIC 9(2) BINARY VALUE 1.
       01  SHORT-TWO           PIC S9 COMP VALUE 1.
";
    let src = program(data, "           DISPLAY WIDE SHORT-ONE SHORT-TWO.\n");
    let notes: Vec<Diag> = diags(&src)
        .into_iter()
        .filter(|d| d.code == GNUCOBOL)
        .collect();
    // Once, at the first of them.
    assert_eq!(notes.len(), 1, "{:#?}", notes);
    assert_eq!(notes[0].sev, Sev::Note);
    assert_eq!(notes[0].line, line_of(&src, "SHORT-ONE"));
    assert!(
        notes[0].msg.contains("-fbinary-size=2-4-8"),
        "{}",
        notes[0].msg
    );
    let b = build(&src, "t.cbl", Level::Strict).unwrap();
    assert!(
        b.output
            .cobol
            .contains("      * -fbinary-size=2-4-8 under GnuCOBOL"),
        "{}",
        b.output.cobol
    );
    // A program with none says nothing.
    let src = program(
        "       01  WIDE                PIC 9(4) BINARY VALUE 1.\n",
        "           DISPLAY WIDE.\n",
    );
    assert!(diags(&src).iter().all(|d| d.code != GNUCOBOL));
    assert!(!build(&src, "t.cbl", Level::Strict)
        .unwrap()
        .output
        .cobol
        .contains("-fbinary-size"));
}
