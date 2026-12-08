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
    let cases: [(&str, &str, &str, &str, &str); 17] = [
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
    // A READ puts the length into the item: one too short for the most
    // is not read. Nor is an UNTRUSTED record of such a file.
    let wide = program(seq, "RECORD IS VARYING FROM 2 TO 12 DEPENDING ON L", "", "")
        .replace(
            "       01  LEN                 PIC 9(2).\n",
            "       01  L                   PIC 9.\n",
        )
        .replace(
            "REC                 PIC X(8)",
            "REC                 PIC X(12)",
        );
    let d = check_source(&wide, Level::Warn).err().expect("one digit");
    assert_eq!((d.code, d.line), (UNSUPPORTED, 12), "{:?}", d);
    assert!(
        d.msg.contains(
            "L, which RECORD IS VARYING depends on, has 1 digit and cannot hold 12, the most"
        ),
        "{}",
        d.msg
    );
    let untrusted = program(seq, VARYING, "", "").replace(
        "       01  REC                 PIC X(8).",
        "       01  REC                 UNTRUSTED PIC X(8).",
    );
    let d = check_source(&untrusted, Level::Warn)
        .err()
        .expect("UNTRUSTED");
    assert_eq!((d.code, d.line), (UNSUPPORTED, 12), "{:?}", d);
    assert!(
        d.msg
            .contains("an UNTRUSTED record of a file of records of varying length"),
        "{}",
        d.msg
    );
}

/// A program that reads a file of records of varying length and uses the
/// record in the usual ways.
const READER: &str = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. READER.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT VF ASSIGN TO \"v.dat\"
               ORGANIZATION IS SEQUENTIAL
               FILE STATUS IS FS.
       DATA DIVISION.
       FILE SECTION.
       FD  VF
           RECORD IS VARYING IN SIZE FROM 3 TO 10
               DEPENDING ON LEN.
       01  V-REC.
           05  V-HEAD          PIC X(3).
           05  V-REST          PIC X(7).
       WORKING-STORAGE SECTION.
       01  FS                  PIC XX.
       01  LEN                 PIC 9(4).
       01  OUT-A               PIC X(10).
       01  SW                  PIC X VALUE \"N\".
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN INPUT VF.
           IF FS NOT = \"00\" STOP RUN END-IF.
           READ VF
               AT END MOVE \"Y\" TO SW
               NOT AT END MOVE V-REC(1:LEN) TO OUT-A
           END-READ.
           IF FS NOT = \"00\" AND FS NOT = \"04\" AND FS NOT = \"10\"
               STOP RUN
           END-IF.
           READ VF.
           IF FS = \"00\"
               MOVE V-REC TO OUT-A
               MOVE V-REST TO OUT-A
           END-IF.
           READ VF.
           IF FS = \"04\"
               MOVE V-REC(1:LEN) TO OUT-A
               MOVE V-REST TO OUT-A
           END-IF.
           READ VF.
           IF FS = \"04\"
               MOVE 5 TO LEN
               MOVE V-REC(1:LEN) TO OUT-A
           END-IF.
           READ VF.
           IF FS = \"00\" OR FS = \"04\"
               MOVE V-HEAD TO OUT-A
               IF LEN >= 3
                   MOVE V-HEAD TO OUT-A
               END-IF
           END-IF.
           CLOSE VF.
           IF FS NOT = \"00\" DISPLAY \"CLOSE \" FS END-IF.
           DISPLAY OUT-A.
           STOP RUN.
";

/// Records as GnuCOBOL lays them out: each after two bytes of its
/// length, the high-order first, and two bytes of zero.
fn records(list: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for r in list {
        out.extend_from_slice(&(r.len() as u16).to_be_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(r);
    }
    out
}

#[test]
fn a_read_fills_as_much_of_the_record_as_its_length_says() {
    let src = READER;
    // As long as its length, under NOT AT END and under "04"; the whole
    // record under "00"; characters within what the length is known to
    // hold at least. Not: what may lie past the length, and the record
    // by the length once the length was changed.
    let neo5: Vec<u32> = all(src)
        .iter()
        .filter(|d| d.code == "NEO5")
        .map(|d| d.line)
        .collect();
    let lines = src.lines().collect::<Vec<_>>();
    let at = |needle: &str, nth: usize| -> u32 {
        lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.contains(needle))
            .nth(nth)
            .unwrap_or_else(|| panic!("no {} of {}", nth, needle))
            .0 as u32
            + 1
    };
    let rest_under_04 = at("MOVE V-REST TO OUT-A", 1);
    let changed = at("MOVE V-REC(1:LEN) TO OUT-A", 2);
    let head = at("MOVE V-HEAD TO OUT-A", 0);
    let out_a = line_of(src, "DISPLAY OUT-A");
    assert_eq!(
        neo5,
        [rest_under_04, changed, head, out_a],
        "{:#?}",
        all(src)
    );
    // A run: a record of the whole length, then of 3, 4 and 2. The run
    // reads undefined characters at those three lines and no other.
    let b = build(src, "t.cbl", Level::Warn).unwrap();
    let dir = common::workdir("varying_read_monitor");
    let data = records(&[b"ABCDEFGHIJ", b"0123456789", b"xyz", b"pqrs", b"AB"]);
    std::fs::write(dir.join("v.dat"), &data).unwrap();
    let run = cobol_neo::interp::run(&b.lowered, &dir);
    assert!(run.error.is_none(), "{:?}", run.error);
    assert_eq!(run.trace.uninitialised, [rest_under_04, changed, head]);
    // The last record is AB: the third character of the head is what
    // the record before left there ("pqrs"), and undefined.
    assert_eq!(String::from_utf8_lossy(&run.stdout), "ABr       \n");
    // The record by its length needs a check of the length, as any
    // reference modification by an item: a record of none is no
    // characters to take.
    let notes: Vec<u32> = all(src)
        .iter()
        .filter(|d| d.code == "NEO7" && d.sev == Sev::Note)
        .map(|d| d.line)
        .collect();
    assert_eq!(
        notes,
        [
            at("MOVE V-REC(1:LEN) TO OUT-A", 0),
            at("MOVE V-REC(1:LEN) TO OUT-A", 1)
        ]
    );
}

#[test]
fn a_file_that_is_not_records_of_varying_length_is_not_opened() {
    let body = "\
\x20          OPEN INPUT F.
           DISPLAY \"OPEN \" FS.
           STOP RUN.
";
    let src = program("ORGANIZATION IS SEQUENTIAL", VARYING, "", body);
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    for (data, status) in [
        (records(&[b"ABCD", b"EF"]), "00"),
        (Vec::new(), "00"),
        // A record cut short, a length cut short, and bytes that are not
        // the two zeros.
        (records(&[b"ABCD"])[..6].to_vec(), "39"),
        (b"\x00".to_vec(), "39"),
        (b"\x00\x04\x01\x02WXYZ".to_vec(), "39"),
    ] {
        let dir = common::workdir("varying_open");
        std::fs::write(dir.join("f.dat"), &data).unwrap();
        let run = cobol_neo::interp::run(&b.lowered, &dir);
        assert!(run.error.is_none(), "{:?}", run.error);
        assert_eq!(
            String::from_utf8_lossy(&run.stdout),
            format!("OPEN {}\n", status),
            "{:?}",
            data
        );
    }
}

#[test]
fn a_record_is_rewritten_at_the_length_it_has() {
    // Records of 4, 3, 8 and 2 characters. Each is read and rewritten:
    // at the length it has; at another length (44); with no READ just
    // before, and after a REWRITE that failed (43); past the most (44).
    let body = "\
\x20          OPEN I-O F.
           DISPLAY \"I-O \" FS.
           REWRITE REC.
           DISPLAY \"NO READ \" FS.
           READ F.
           MOVE \"wxyz\" TO REC.
           REWRITE REC.
           DISPLAY \"AS LONG \" FS \" \" LEN.
           READ F.
           MOVE 4 TO LEN.
           REWRITE REC FROM \"pqrs\".
           DISPLAY \"LONGER \" FS.
           REWRITE REC.
           DISPLAY \"AGAIN \" FS.
           READ F.
           MOVE 9 TO LEN.
           REWRITE REC.
           DISPLAY \"PAST THE MOST \" FS.
           READ F.
           REWRITE REC FROM \"jk\".
           DISPLAY \"FROM \" FS \" \" LEN.
           CLOSE F.
           DISPLAY \"CLOSE \" FS.
";
    let src = program("ORGANIZATION IS SEQUENTIAL", VARYING, "", body);
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    // A note for GnuCOBOL at each REWRITE: it rewrites only records of
    // the record description's length.
    let rewrites: Vec<u32> = src
        .lines()
        .enumerate()
        .filter(|(_, l)| l.contains("REWRITE REC"))
        .map(|(n, _)| n as u32 + 1)
        .collect();
    let noted: Vec<u32> = b
        .diags
        .iter()
        .filter(|d| d.code == GNUCOBOL && d.msg.starts_with("REWRITE REC"))
        .map(|d| d.line)
        .collect();
    assert_eq!(noted, rewrites);
    let dir = common::workdir("varying_rewrite");
    std::fs::write(
        dir.join("f.dat"),
        records(&[b"ABCD", b"EFG", b"HIJKLMNO", b"PQ"]),
    )
    .unwrap();
    let run = cobol_neo::interp::run(&b.lowered, &dir);
    assert!(run.error.is_none(), "{:?}", run.error);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "I-O 00\nNO READ 43\nAS LONG 00 04\nLONGER 44\nAGAIN 43\nPAST THE MOST 44\nFROM 00 02\nCLOSE 00\n"
    );
    assert_eq!(
        std::fs::read(dir.join("f.dat")).unwrap(),
        records(&[b"wxyz", b"EFG", b"HIJKLMNO", b"jk"])
    );
    // To the checks a REWRITE reads the length and as much of the record
    // as it says, as a WRITE does.
    let neo5: Vec<u32> = b
        .diags
        .iter()
        .filter(|d| d.code == "NEO5")
        .map(|d| d.line)
        .collect();
    // Before any READ the length and the record have no value. After the
    // first READ, whose status is not looked at, the length has none at
    // the end of the file (an unsuccessful READ leaves it as it was),
    // for the REWRITE and for the DISPLAY after it. Past the most, the
    // length no longer says what the READ put there.
    assert_eq!(
        neo5,
        [
            rewrites[0],
            rewrites[0],
            rewrites[1],
            rewrites[1] + 1,
            rewrites[4]
        ],
        "{:#?}",
        b.diags
    );
}
