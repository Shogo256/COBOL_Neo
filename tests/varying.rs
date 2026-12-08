// SPDX-License-Identifier: AGPL-3.0-only
//! Records of varying length: RECORD IS VARYING IN SIZE FROM least TO
//! most DEPENDING ON item, for a sequential file that is written. A
//! record is as long as the item says at the WRITE; a length the file
//! has not gets status 44.
mod common;

use cobol_neo::diag::{Diag, Level, Sev, GNUCOBOL, SYNTAX, UNSUPPORTED};
use cobol_neo::{build, check_source};

fn line_of(text: &str, needle: &str) -> u32 {
    text.lines()
        .position(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("no line has {}", needle)) as u32
        + 1
}

fn all(src: &str) -> Vec<Diag> {
    match check_source(src, Level::Warn) {
        Ok(c) => c.analysis.diags,
        Err(d) => panic!("the test program was refused: {}\n{}", d, src),
    }
}

/// A program with one file: the SELECT clauses after ASSIGN, the FD
/// clauses, more data, and statements.
fn program(select: &str, fd: &str, data: &str, body: &str) -> String {
    format!(
        "       IDENTIFICATION DIVISION.
       PROGRAM-ID. VARY.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT F ASSIGN TO \"f.dat\"
               {}
               FILE STATUS IS FS.
       DATA DIVISION.
       FILE SECTION.
       FD  F
           {}.
       01  REC                 PIC X(8).
       WORKING-STORAGE SECTION.
       01  FS                  PIC XX.
       01  LEN                 PIC 9(2).
{}       PROCEDURE DIVISION.
       MAIN-PARA.
{}           STOP RUN.
",
        select, fd, data, body
    )
}

const VARYING: &str = "RECORD IS VARYING IN SIZE FROM 2 TO 8 DEPENDING ON LEN";

#[test]
fn the_checks_read_the_length_and_as_much_of_the_record() {
    // The length known, and the record set as far as it goes: nothing
    // is reported, and the status is looked at.
    let body = "\
\x20          OPEN OUTPUT F.
           IF FS NOT = \"00\" STOP RUN END-IF.
           MOVE 4 TO LEN.
           MOVE \"ABCD\" TO REC(1:LEN).
           WRITE REC.
           IF FS NOT = \"00\" DISPLAY \"WRITE \" FS END-IF.
           CLOSE F.
           IF FS NOT = \"00\" DISPLAY \"CLOSE \" FS END-IF.
";
    let src = program("ORGANIZATION IS SEQUENTIAL", VARYING, "", body);
    assert!(all(&src).is_empty(), "{:#?}", all(&src));
    let r = common::differential("varying_clean", &src, &[]);
    assert_eq!(r.files["f.dat"], b"\x00\x04\x00\x00ABCD");
    // Two characters more than were set, and a length nothing has set.
    let src6 = src.replace("WRITE REC.", "MOVE 6 TO LEN.\n           WRITE REC.");
    let neo5: Vec<Diag> = all(&src6)
        .into_iter()
        .filter(|d| d.code == "NEO5")
        .collect();
    assert_eq!(neo5.len(), 1, "{:#?}", neo5);
    assert_eq!(neo5[0].line, line_of(&src6, "WRITE REC"));
    assert!(
        neo5[0].msg.starts_with("REC is read here"),
        "{}",
        neo5[0].msg
    );
    let b = build(&src6, "t.cbl", Level::Warn).unwrap();
    let run = cobol_neo::interp::run(&b.lowered, &common::workdir("varying_unset"));
    assert_eq!(run.trace.uninitialised, [line_of(&src6, "WRITE REC")]);
    let unset = src.replace("           MOVE 4 TO LEN.\n", "");
    let neo5: Vec<Diag> = all(&unset)
        .into_iter()
        .filter(|d| d.code == "NEO5")
        .collect();
    assert!(
        neo5.iter().any(|d| d.msg.starts_with("LEN is read here")),
        "{:#?}",
        neo5
    );
    // With FROM all of the record is stored into, and the length read.
    let from = src
        .replace("           MOVE \"ABCD\" TO REC(1:LEN).\n", "")
        .replace("WRITE REC.", "WRITE REC FROM \"ABCDEFGH\".");
    assert!(all(&from).is_empty(), "{:#?}", all(&from));
    let r = common::differential("varying_from", &from, &[]);
    assert_eq!(r.files["f.dat"], b"\x00\x04\x00\x00ABCD");
}

#[test]
fn a_length_that_may_pass_the_most_gets_a_note_for_gnucobol() {
    // LEN comes by a way the checks do not follow.
    let data = "       01  PARM.\n           05  P-LEN           PIC 9(2).\n";
    let body = "\
\x20          MOVE \"05\" TO PARM.
           MOVE P-LEN TO LEN.
           OPEN OUTPUT F.
           IF FS NOT = \"00\" STOP RUN END-IF.
           MOVE \"ABCDEFGH\" TO REC.
           WRITE REC.
           DISPLAY \"WRITE \" FS.
           CLOSE F.
           DISPLAY \"CLOSE \" FS.
";
    let src = program("ORGANIZATION IS SEQUENTIAL", VARYING, data, body);
    let notes: Vec<Diag> = all(&src)
        .into_iter()
        .filter(|d| d.code == GNUCOBOL && d.sev == Sev::Note)
        .collect();
    assert_eq!(notes.len(), 1, "{:#?}", notes);
    assert_eq!(notes[0].line, line_of(&src, "WRITE REC"));
    assert!(
        notes[0].msg.starts_with(
            "WRITE REC: LEN is not known to be 8 or less, the most a record of this file has"
        ),
        "{}",
        notes[0].msg
    );
    // Within the most, both write the same.
    let r = common::differential("varying_note", &src, &[]);
    assert_eq!(String::from_utf8_lossy(&r.stdout), "WRITE 00\nCLOSE 00\n");
    assert_eq!(r.files["f.dat"], b"\x00\x05\x00\x00ABCDE");
    // Where the length is tested first, there is no note.
    let tested = src.replace(
        "           WRITE REC.\n",
        "           IF LEN > 8 STOP RUN END-IF.\n           WRITE REC.\n",
    );
    assert!(
        !all(&tested).iter().any(|d| d.code == GNUCOBOL),
        "{:#?}",
        all(&tested)
    );
}

#[test]
fn what_is_not_read_of_such_files_is_refused() {
    // (the SELECT clauses, the FD clauses, statements, the code, what
    // the message says).
    let seq = "ORGANIZATION IS SEQUENTIAL";
    let cases: [(&str, &str, &str, &str, &str); 21] = [
        (seq, VARYING, "OPEN INPUT F", UNSUPPORTED, "OPEN INPUT of F, a file of records of varying length"),
        (seq, VARYING, "OPEN I-O F", UNSUPPORTED, "OPEN I-O of F, a file of records of varying length"),
        (seq, VARYING, "READ F", UNSUPPORTED, "READ of F, a file of records of varying length"),
        (seq, VARYING, "REWRITE REC", UNSUPPORTED, "REWRITE on a file of records of varying length"),
        (
            seq,
            "RECORD IS VARYING IN SIZE FROM 2 TO 8",
            "CONTINUE",
            UNSUPPORTED,
            "RECORD IS VARYING without DEPENDING ON",
        ),
        (
            seq,
            "RECORD CONTAINS 2 TO 8 CHARACTERS",
            "CONTINUE",
            UNSUPPORTED,
            "RECORD CONTAINS n TO m CHARACTERS",
        ),
        (
            "ORGANIZATION IS LINE SEQUENTIAL",
            VARYING,
            "CONTINUE",
            UNSUPPORTED,
            "RECORD IS VARYING for F, which is not ORGANIZATION SEQUENTIAL",
        ),
        (
            "ORGANIZATION IS INDEXED RECORD KEY IS REC",
            VARYING,
            "CONTINUE",
            UNSUPPORTED,
            "RECORD IS VARYING for F, which is not ORGANIZATION SEQUENTIAL",
        ),
        (
            seq,
            "RECORD IS VARYING FROM 2 TO 9 DEPENDING ON LEN",
            "CONTINUE",
            SYNTAX,
            "RECORD IS VARYING ... TO 9, but the record is 8 bytes",
        ),
        (
            seq,
            "RECORD IS VARYING FROM 0 TO 8 DEPENDING ON LEN",
            "CONTINUE",
            SYNTAX,
            "RECORD IS VARYING FROM 0 TO 8: the least must be 1 or more",
        ),
        (
            seq,
            "RECORD IS VARYING FROM 9 DEPENDING ON LEN",
            "CONTINUE",
            SYNTAX,
            "RECORD IS VARYING FROM 9 TO 8: the least must be 1 or more and not above the most",
        ),
        (
            seq,
            "RECORD IS VARYING FROM 2 TO 8 DEPENDING ON NOWHERE",
            "CONTINUE",
            SYNTAX,
            "NOWHERE is not defined",
        ),
        (
            seq,
            "RECORD IS VARYING FROM 2 TO 8 DEPENDING ON L-SET",
            "CONTINUE",
            SYNTAX,
            "L-SET is a condition name",
        ),
        (
            seq,
            "RECORD IS VARYING FROM 2 TO 8 DEPENDING ON SIGNED-LEN",
            "CONTINUE",
            SYNTAX,
            "SIGNED-LEN, which RECORD IS VARYING depends on, must be an unsigned integer item",
        ),
        (
            seq,
            "RECORD IS VARYING FROM 2 TO 8 DEPENDING ON PART-LEN",
            "CONTINUE",
            SYNTAX,
            "PART-LEN, which RECORD IS VARYING depends on, must be an unsigned integer item",
        ),
        (
            seq,
            "RECORD IS VARYING FROM 2 TO 8 DEPENDING ON FS",
            "CONTINUE",
            SYNTAX,
            "FS, which RECORD IS VARYING depends on, must be an unsigned integer item",
        ),
        (
            seq,
            "RECORD IS VARYING FROM 2 TO 8 DEPENDING ON CELL",
            "CONTINUE",
            SYNTAX,
            "CELL, which RECORD IS VARYING depends on, must be an unsigned integer item of WORKING-STORAGE or the LINKAGE SECTION that is in no table",
        ),
        (
            seq,
            "RECORD VARYING DEPENDING ON LEN\n           RECORD VARYING DEPENDING ON LEN",
            "CONTINUE",
            SYNTAX,
            "RECORD IS VARYING appears twice",
        ),
        (
            seq,
            "RECORDING MODE IS V",
            "CONTINUE",
            UNSUPPORTED,
            "RECORDING MODE V without RECORD IS VARYING",
        ),
        (
            seq,
            "RECORDING MODE IS U",
            "CONTINUE",
            UNSUPPORTED,
            "RECORDING MODE U (only F, and V with RECORD IS VARYING)",
        ),
        (
            seq,
            "RECORDING MODE S",
            "CONTINUE",
            UNSUPPORTED,
            "RECORDING MODE S (only F, and V with RECORD IS VARYING)",
        ),
    ];
    let data = "\
\x20      01  L                   PIC 9 VALUE 1.
           88  L-SET           VALUE 1.
       01  SIGNED-LEN          PIC S9(2) VALUE 2.
       01  PART-LEN            PIC 9V9 VALUE 2.
       01  T.
           05  CELL            PIC 9 OCCURS 3.
";
    for (select, fd, stmt, code, what) in cases {
        let src = program(select, fd, data, &format!("           {}.\n", stmt));
        let d = check_source(&src, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} / {} / {} was let through", select, fd, stmt));
        assert_eq!(d.code, code, "{} / {}: {:?}", fd, stmt, d);
        assert!(
            d.msg.contains(what),
            "{} / {}: {} expected in: {}",
            fd,
            stmt,
            what,
            d.msg
        );
        assert!(d.line > 0);
        if stmt != "CONTINUE" {
            assert_eq!(d.line, line_of(&src, stmt), "{}", stmt);
        }
    }
    // The item that gives the length cannot lie in the record.
    let src = program(seq, "RECORD IS VARYING FROM 2 TO 8 DEPENDING ON REC-LEN", "", "")
        .replace(
            "       01  REC                 PIC X(8).\n",
            "       01  REC.\n           05  REC-LEN         PIC 9(2).\n           05  FILLER          PIC X(6).\n",
        );
    let d = check_source(&src, Level::Warn)
        .err()
        .expect("in the record");
    assert_eq!(d.code, SYNTAX, "{:?}", d);
    assert!(
        d.msg
            .contains("REC-LEN, which RECORD IS VARYING depends on"),
        "{}",
        d.msg
    );
}
