// SPDX-License-Identifier: AGPL-3.0-only
//! INITIALIZE: every elementary item that has a name gets zero if it is
//! numeric and spaces if it is not; FILLER and what redefines other
//! storage are left as they are.
mod common;

use cobol_neo::diag::{Diag, Level, Sev, UNSUPPORTED};
use cobol_neo::{build, check_source};

fn line_of(text: &str, needle: &str) -> u32 {
    text.lines()
        .position(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("no line has {}", needle)) as u32
        + 1
}

fn findings(src: &str, code: &str) -> Vec<Diag> {
    match check_source(src, Level::Warn) {
        Ok(c) => c
            .analysis
            .diags
            .into_iter()
            .filter(|d| d.code == code && d.sev != Sev::Note)
            .collect(),
        Err(d) => panic!("the test program was refused: {}\n{}", d, src),
    }
}

fn program(data: &str, body: &str) -> String {
    format!(
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. INIT.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n{}       PROCEDURE DIVISION.\n       MAIN-PARA.\n{}           STOP RUN.\n",
        data, body
    )
}

const RECORD: &str = "\
\x20      01  REC.
           05  R-ID            PIC 9(4) VALUE 1234.
           05  FILLER          PIC X(2) VALUE \"**\".
           05  R-NAME          PIC X(6) VALUE \"ABCDEF\".
           05  R-AMT           PIC S9(3)V99 COMP-3 VALUE -12.34.
           05  R-BIN           PIC S9(4) BINARY VALUE 77.
           05  R-GRP.
               10  R-A         PIC X(2) VALUE \"AA\".
               10  FILLER      PIC X VALUE \"/\".
               10  R-N         PIC 9(2) VALUE 55.
           05  R-ALT REDEFINES R-GRP.
               10  R-ALT-X     PIC X(5).
           05  R-TAB OCCURS 3.
               10  R-T1        PIC 9 VALUE 7.
               10  FILLER      PIC X VALUE \"-\".
               10  R-T2        PIC X(2) VALUE \"ZZ\".
           05  FILLER.
               10  R-IN-FILLER PIC X(3) VALUE \"QQQ\".
       01  ALONE               PIC 9(3) VALUE 999.
       01  TEXT-1              PIC X(4) VALUE \"WXYZ\".
       01  I                   PIC 9 VALUE 2.
";

#[test]
fn initialize_sets_what_has_a_name_and_leaves_the_rest() {
    let body = "\
\x20          INITIALIZE R-TAB(I).
           DISPLAY R-TAB(1) R-TAB(2) R-TAB(3) \"|\".
           INITIALIZE REC ALONE TEXT-1.
           DISPLAY R-ID \"|\" R-NAME \"|\" R-AMT \"|\" R-BIN \"|\" R-GRP \"|\".
           DISPLAY R-TAB(1) R-TAB(2) R-TAB(3) \"|\" R-IN-FILLER \"|\".
           DISPLAY ALONE \"|\" TEXT-1 \"|\".
           DISPLAY REC \"|\".
           MOVE \"12345\" TO R-ALT-X.
           INITIALIZE R-ALT.
           DISPLAY R-GRP \"|\".
";
    let src = program(RECORD, body);
    let r = common::differential("initialize", &src, &[]);
    let out = String::from_utf8_lossy(&r.stdout).into_owned();
    let lines: Vec<&str> = out.lines().collect();
    // One occurrence; then every named item of the record. The FILLERs
    // keep \"**\", \"/\" and \"-\"; an item under a FILLER group has a name
    // and is set; the redefinition is passed over, and set when it is
    // itself what INITIALIZE names.
    assert_eq!(lines[0], "7-ZZ0-  7-ZZ|");
    assert_eq!(lines[1], "0000|      |+000.00|+0000|  /00|");
    assert_eq!(lines[2], "0-  0-  0-  |   |");
    assert_eq!(lines[3], "000|    |");
    assert_eq!(lines[5], "     |");
    assert!(lines[4].starts_with("0000**      "), "{}", lines[4]);
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    for l in [
        "           INITIALIZE R-TAB(I).",
        "           INITIALIZE REC ALONE TEXT-1.",
        "           INITIALIZE R-ALT.",
    ] {
        assert!(
            b.output.cobol.lines().any(|c| c == l),
            "{}\n{}",
            l,
            b.output.cobol
        );
    }
}

#[test]
fn initialize_gives_a_value_to_what_it_sets_and_to_no_more() {
    let data = "\
\x20      01  REC.
           05  A               PIC X(2).
           05  FILLER          PIC X.
           05  B               PIC 9(2).
       01  OUT-5               PIC X(5).
       01  OTHER-ONE           PIC 9(2).
";
    let body = "\
\x20          INITIALIZE REC.
           DISPLAY A B.
           DISPLAY OTHER-ONE.
           MOVE REC TO OUT-5.
";
    let src = program(data, body);
    // A and B are set. The FILLER between them is not, so the record as a
    // whole still has a part that nothing has given a value.
    let neo5: Vec<u32> = findings(&src, "NEO5").iter().map(|d| d.line).collect();
    assert_eq!(
        neo5,
        [
            line_of(&src, "DISPLAY OTHER-ONE"),
            line_of(&src, "MOVE REC TO OUT-5")
        ]
    );
    assert!(findings(&src, "NEO5")[1]
        .msg
        .contains("REC (or a part of it)"));
    // And the run is seen to read that part unset, as the check said.
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    let run = cobol_neo::interp::run(&b.lowered, &common::workdir("initialize_unset"));
    assert_eq!(
        run.trace.uninitialised,
        [
            line_of(&src, "DISPLAY OTHER-ONE"),
            line_of(&src, "MOVE REC TO OUT-5")
        ]
    );
}

#[test]
fn what_initialize_sets_is_not_validated() {
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. V IS NEO PROGRAM.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  IN-REC UNTRUSTED.
           05  QTY             PIC 9(3).
       01  TOTAL               PIC 9(4) VALUE 0.
       PROCEDURE DIVISION.
       MAIN-PARA.
           MOVE \"012\" TO IN-REC.
           VALIDATE IN-REC
               INVALID
                   DISPLAY \"BAD\"
               NOT INVALID
                   ADD QTY TO TOTAL
                   INITIALIZE IN-REC
                   ADD QTY TO TOTAL
           END-VALIDATE.
           STOP RUN.
";
    let neo3 = findings(src, "NEO3");
    assert_eq!(neo3.len(), 1, "{:#?}", neo3);
    assert_eq!(neo3[0].line, 17);
}

#[test]
fn initialize_with_a_phrase_is_refused() {
    let data = "       01  A PIC 9 VALUE 1.\n       01  G.\n           05  X PIC X.\n";
    for (stmt, what) in [
        (
            "INITIALIZE G REPLACING ALPHANUMERIC DATA BY \"Q\"",
            "INITIALIZE ... REPLACING",
        ),
        ("INITIALIZE G WITH FILLER", "INITIALIZE ... WITH"),
        ("INITIALIZE G ALL TO VALUE", "INITIALIZE ... ALL"),
        ("INITIALIZE A DEFAULT", "INITIALIZE ... DEFAULT"),
        ("INITIALIZE RETURN-CODE", "INITIALIZE of RETURN-CODE"),
    ] {
        let src = program(data, &format!("           {}.\n", stmt));
        let d = check_source(&src, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} was let through", stmt));
        assert_eq!(d.code, UNSUPPORTED, "{}: {:?}", stmt, d);
        assert!(d.msg.contains(what), "{} expected in: {}", what, d.msg);
        assert_eq!(d.line, line_of(&src, stmt));
    }
}
