// SPDX-License-Identifier: AGPL-3.0-only
//! OCCURS DEPENDING ON: a table of as many occurrences as its object
//! says, the last item of its record. A group that holds the table is as
//! long as the object makes it when a statement refers to it; the object
//! must then lie within the least and the most the clause gives, and
//! where that is not known a check is written before the statement.
//! And LENGTH OF, as what a MOVE moves to a numeric item.
mod common;

use cobol_neo::diag::{Diag, Level, Sev, SYNTAX, UNSUPPORTED};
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

fn findings(src: &str, code: &str) -> Vec<Diag> {
    all(src)
        .into_iter()
        .filter(|d| d.code == code && d.sev != Sev::Note)
        .collect()
}

fn notes(src: &str, code: &str) -> Vec<Diag> {
    all(src)
        .into_iter()
        .filter(|d| d.code == code && d.sev == Sev::Note)
        .collect()
}

fn program(data: &str, body: &str) -> String {
    format!(
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. VARYING.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n{}       PROCEDURE DIVISION.\n       MAIN-PARA.\n{}           STOP RUN.\n",
        data, body
    )
}

/// A record with its object in it, and a table whose object is in
/// another record.
const DATA: &str = "\
\x20      01  REC.
           05  N               PIC 9(2).
           05  TXT.
               10  C1          PIC X OCCURS 0 TO 6 TIMES
                               DEPENDING ON N.
       01  USED                PIC S9(4) BINARY.
       01  LIST-REC.
           05  HEAD            PIC X(2).
           05  SLOTS.
               10  SLOT       PIC X(3) OCCURS 1 TO 4 TIMES
                               DEPENDING ON USED.
       01  OUT-8               PIC X(8).
       01  WORK.
           05  W-N             PIC 9(2).
           05  W-TEXT          PIC X(6).
       01  K                   PIC 9(2).
";

#[test]
fn where_the_object_is_known_nothing_is_added() {
    let body = "\
\x20          MOVE 4 TO N.
           MOVE \"ABCDEF\" TO TXT.
           MOVE TXT TO OUT-8.
           DISPLAY \"[\" OUT-8 \"][\" TXT \"]\".
           MOVE 2 TO USED.
           MOVE \"<<\" TO HEAD.
           MOVE \"aaabbbccc\" TO SLOTS.
           DISPLAY \"[\" LIST-REC \"]\".
           IF SLOTS = \"aaabbb\" DISPLAY \"TWO SLOTS\" END-IF.
";
    let src = program(DATA, body);
    assert!(all(&src).is_empty(), "{:#?}", all(&src));
    let b = build(&src, "t.cbl", Level::Strict).expect("no finding");
    assert!(!b.output.cobol.contains("COBOL-NEO"), "{}", b.output.cobol);
    let r = common::differential("odo_known", &src, &[]);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "[ABCD    ][ABCD]\n[<<aaabbb]\nTWO SLOTS\n"
    );
}

#[test]
fn where_the_object_is_not_known_a_check_is_written() {
    // The object comes by a MOVE to the group it lies in, which the
    // checks do not follow: every reference to a group above the table
    // gets a check, and the note says so.
    let body = "\
\x20          MOVE \"03ABCDEF\" TO WORK.
           MOVE WORK TO REC.
           DISPLAY \"[\" TXT \"]\".
           MOVE TXT TO OUT-8.
           DISPLAY \"[\" OUT-8 \"]\".
";
    let src = program(DATA, body);
    let at: Vec<u32> = notes(&src, "NEO7").iter().map(|d| d.line).collect();
    assert_eq!(
        at,
        [
            line_of(&src, "DISPLAY \"[\" TXT"),
            line_of(&src, "MOVE TXT TO OUT-8")
        ],
        "{:#?}",
        notes(&src, "NEO7")
    );
    assert!(
        notes(&src, "NEO7")[0].msg.starts_with(
            "N is not known to lie within 0 to 6, the occurrences of C1, which give TXT its length; a check is generated"
        ),
        "{}",
        notes(&src, "NEO7")[0].msg
    );
    assert!(findings(&src, "NEO7").is_empty());
    // "The maximum length of the group item is used" for the MOVE to
    // REC, which holds its own object: all six characters are stored,
    // and no check stands before it.
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    assert_eq!(b.output.cobol.matches("IF N < 0 OR N > 6").count(), 0);
    assert_eq!(
        b.output.cobol.matches("IF N > 6").count(),
        2,
        "{}",
        b.output.cobol
    );
    let r = common::differential("odo_unknown", &src, &[]);
    assert_eq!(String::from_utf8_lossy(&r.stdout), "[ABC]\n[ABC     ]\n");
    assert_eq!(r.code, 0);
    // Past the most the table has, the check stops the run, under
    // GnuCOBOL as in the interpreter.
    let src = src.replace("03ABCDEF", "07ABCDEF");
    let r = common::differential("odo_past", &src, &[]);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        format!(
            "COBOL-NEO: N is outside 0 to 6, the occurrences of C1 (source line {})\n",
            line_of(&src, "DISPLAY \"[\" TXT")
        )
    );
    assert_eq!(r.code, 16);
    // A signed object below the least: the check tests that end too.
    let body = "\
\x20          IF OUT-8 = SPACES MOVE -1 TO USED ELSE MOVE 2 TO USED END-IF.
           MOVE SLOTS TO OUT-8.
           DISPLAY \"NOT REACHED\".
";
    let src = program(
        &DATA.replace(
            "OUT-8               PIC X(8).",
            "OUT-8               PIC X(8) VALUE SPACES.",
        ),
        body,
    );
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    assert!(
        b.output.cobol.contains("IF USED < 1 OR USED > 4"),
        "{}",
        b.output.cobol
    );
    let r = common::differential("odo_below", &src, &[]);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        format!(
            "COBOL-NEO: USED is outside 1 to 4, the occurrences of SLOT (source line {})\n",
            line_of(&src, "MOVE SLOTS TO OUT-8")
        )
    );
    assert_eq!(r.code, 16);
}

#[test]
fn an_object_that_is_always_outside_is_reported() {
    let body = "\
\x20          MOVE 9 TO N.
           DISPLAY TXT.
           MOVE 0 TO USED.
           MOVE \"x\" TO SLOTS.
";
    let src = program(DATA, body);
    let f = findings(&src, "NEO7");
    let at: Vec<u32> = f.iter().map(|d| d.line).collect();
    assert_eq!(
        at,
        [
            line_of(&src, "DISPLAY TXT"),
            line_of(&src, "MOVE \"x\" TO SLOTS")
        ],
        "{:#?}",
        f
    );
    assert!(
        f[0].msg
            .starts_with("N is always outside 0 to 6, the occurrences of C1"),
        "{}",
        f[0].msg
    );
    assert!(
        f[1].msg
            .starts_with("USED is always outside 1 to 4, the occurrences of SLOT"),
        "{}",
        f[1].msg
    );
    // An object that nothing has set is read with the group.
    let src = program(DATA, "           DISPLAY TXT.\n");
    let f = findings(&src, "NEO5");
    assert!(
        f.iter().any(|d| d.msg.starts_with("N is read here")),
        "{:#?}",
        f
    );
}

#[test]
fn the_checks_count_as_set_what_is_stored_whatever_the_object_holds() {
    // With four occurrences, a MOVE to the group stores four
    // characters. The fifth has no value when the object is raised.
    let body = "\
\x20          MOVE 4 TO N.
           MOVE \"ABCDEF\" TO TXT.
           DISPLAY TXT.
           MOVE 5 TO N.
           DISPLAY TXT.
           DISPLAY C1(5).
           MOVE \"E\" TO C1(5).
           DISPLAY TXT.
           MOVE 6 TO N.
           DISPLAY TXT.
";
    let src = program(DATA, body);
    let neo5: Vec<u32> = findings(&src, "NEO5").iter().map(|d| d.line).collect();
    let raised = line_of(&src, "MOVE 5 TO N");
    let fifth = [raised + 1, raised + 2, line_of(&src, "MOVE 6 TO N") + 1];
    assert_eq!(neo5, fifth, "{:#?}", findings(&src, "NEO5"));
    // The run is seen to read unset storage at those lines and no other.
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    let run = cobol_neo::interp::run(&b.lowered, &common::workdir("odo_unset"));
    assert!(run.error.is_none(), "{:?}", run.error);
    assert_eq!(run.trace.uninitialised, fifth);
    // Where the object is not known, a MOVE to the group is taken to
    // have stored its least, and a read to reach its most.
    let body = "\
\x20          MOVE \"02\" TO WORK.
           MOVE W-N TO USED.
           MOVE \"aaabbbcccddd\" TO SLOTS.
           DISPLAY SLOT(1).
           DISPLAY SLOT(2).
           DISPLAY SLOTS.
";
    let src = program(DATA, body);
    let neo5: Vec<u32> = findings(&src, "NEO5").iter().map(|d| d.line).collect();
    assert_eq!(
        neo5,
        [
            line_of(&src, "DISPLAY SLOT(2)"),
            line_of(&src, "DISPLAY SLOTS")
        ],
        "{:#?}",
        findings(&src, "NEO5")
    );
}

#[test]
fn a_record_that_holds_such_a_table_is_passed_whole() {
    // "The maximum length of the group is used when it appears as the
    // identifier in CALL ... USING BY REFERENCE": the called program
    // has all of it, and what it leaves there the caller finds.
    let main = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. VCALL.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  REC.
           05  N               PIC S9(4) BINARY.
           05  TXT.
               10  C1          PIC X OCCURS 0 TO 8 TIMES
                               DEPENDING ON N.
       PROCEDURE DIVISION.
       MAIN-PARA.
           MOVE 8 TO N.
           MOVE \"........\" TO TXT.
           MOVE 3 TO N.
           MOVE \"abc\" TO TXT.
           CALL \"VSUB\" USING REC.
           DISPLAY \"BACK \" N \" [\" TXT \"]\".
           STOP RUN.
";
    let sub = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. VSUB.
       DATA DIVISION.
       LINKAGE SECTION.
       01  P.
           05  PN              PIC S9(4) BINARY.
           05  PT              PIC X(8).
       PROCEDURE DIVISION USING P.
       MAIN-PARA.
           DISPLAY \"SUB \" PN \" [\" PT \"]\".
           MOVE 7 TO PN.
           MOVE \"1234567\" TO PT.
           GOBACK.
";
    let r = common::differential_calls("odo_call", main, &[sub], &[]);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "SUB +0003 [abc.....]\nBACK +0007 [1234567]\n"
    );
    // After the CALL nothing is known of the object: a check is written.
    let notes = notes(main, "NEO7");
    assert_eq!(notes.len(), 1, "{:#?}", notes);
    assert_eq!(notes[0].line, line_of(main, "DISPLAY \"BACK \""));
}

#[test]
fn such_a_table_in_the_linkage_section_is_the_callers_storage() {
    // The called program describes what it is passed as a string that
    // carries its length: its groups are as long as the caller's
    // length says, and what it stores the caller finds.
    let main = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. LK.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  AREA-1.
           05  A-LEN           PIC S9(4) BINARY VALUE 3.
           05  A-TEXT          PIC X(8) VALUE \"ABCDEFGH\".
       PROCEDURE DIVISION.
       MAIN-PARA.
           CALL \"LKSUB\" USING AREA-1.
           DISPLAY \"BACK \" A-LEN \" [\" A-TEXT \"]\".
           MOVE 8 TO A-LEN.
           CALL \"LKSUB\" USING AREA-1.
           DISPLAY \"BACK \" A-LEN \" [\" A-TEXT \"]\".
           STOP RUN.
";
    let sub = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. LKSUB.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  SHOWN               PIC X(10).
       LINKAGE SECTION.
       01  V.
           05  V-LEN           PIC S9(4) BINARY.
           05  V-TEXT.
               10  V-CHAR      PIC X OCCURS 0 TO 8 TIMES
                               DEPENDING ON V-LEN.
       PROCEDURE DIVISION USING V.
       MAIN-PARA.
           MOVE ALL \"-\" TO SHOWN.
           MOVE V-TEXT TO SHOWN.
           DISPLAY \"SUB \" V-LEN \" [\" V-TEXT \"] [\" SHOWN \"]\".
           MOVE \"xyz\" TO V-TEXT.
           GOBACK.
";
    let r = common::differential_calls("odo_linkage", main, &[sub], &[]);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "SUB +0003 [ABC] [ABC       ]\nBACK +0003 [xyzDEFGH]\n\
         SUB +0008 [xyzDEFGH] [xyzDEFGH  ]\nBACK +0008 [xyz     ]\n"
    );
    // What the caller has put there is not known to the called program:
    // each reference gets its check.
    assert_eq!(notes(sub, "NEO7").len(), 3, "{:#?}", notes(sub, "NEO7"));
}

#[test]
fn what_is_not_read_of_such_tables_is_refused() {
    // In the DATA DIVISION: (the entries, the code, what the message says).
    let data: [(&str, &str, &str); 17] = [
        (
            "       01  G.\n           05  E PIC X OCCURS 1 TO UNBOUNDED DEPENDING ON K.\n",
            UNSUPPORTED,
            "UNBOUNDED",
        ),
        (
            "       01  G.\n           05  E PIC X OCCURS 1 TO 5 TIMES.\n",
            SYNTAX,
            "OCCURS ... TO ... needs DEPENDING ON",
        ),
        (
            "       01  G.\n           05  E PIC X OCCURS 5 TO 5 DEPENDING ON K.\n",
            SYNTAX,
            "OCCURS 5 TO 5: the least occurrences must be fewer than the most",
        ),
        (
            "       01  G.\n           05  E PIC X OCCURS 1 DEPENDING ON K.\n",
            SYNTAX,
            "OCCURS 1 TO 1: the least occurrences must be fewer than the most",
        ),
        (
            "       01  G.\n           05  E PIC X OCCURS 1 TO 5 DEPENDING ON NOWHERE.\n",
            SYNTAX,
            "NOWHERE is not defined",
        ),
        (
            "       01  G.\n           05  E PIC X OCCURS 1 TO 5 DEPENDING ON K-SET.\n",
            SYNTAX,
            "K-SET is a condition name",
        ),
        (
            "       01  G.\n           05  E PIC X OCCURS 1 TO 5 DEPENDING ON AMOUNT.\n",
            SYNTAX,
            "the object AMOUNT of OCCURS DEPENDING ON must be an integer item",
        ),
        (
            "       01  G.\n           05  E PIC X OCCURS 1 TO 5 DEPENDING ON NAME.\n",
            SYNTAX,
            "the object NAME of OCCURS DEPENDING ON must be an integer item",
        ),
        (
            "       01  G.\n           05  E PIC X OCCURS 1 TO 5 DEPENDING ON CELL.\n",
            SYNTAX,
            "the object CELL of OCCURS DEPENDING ON must be an integer item that is in no table",
        ),
        (
            "       01  G.\n           05  E OCCURS 1 TO 5 DEPENDING ON INNER.\n               10  INNER PIC 9.\n",
            SYNTAX,
            "the object INNER of OCCURS DEPENDING ON must be an integer item that is in no table and not in the table E",
        ),
        (
            "       01  G.\n           05  E PIC X OCCURS 1 TO 5 DEPENDING ON K.\n           05  AFTER-IT PIC X.\n",
            UNSUPPORTED,
            "an item after the table E of OCCURS DEPENDING ON",
        ),
        (
            "       01  G.\n           05  ROW OCCURS 2.\n               10  E PIC X OCCURS 1 TO 5 DEPENDING ON K.\n",
            UNSUPPORTED,
            "OCCURS DEPENDING ON inside a table",
        ),
        (
            "       01  G.\n           05  E PIC X OCCURS 1 TO 5 DEPENDING ON K.\n       01  H REDEFINES G PIC X(5).\n",
            UNSUPPORTED,
            "OCCURS DEPENDING ON in storage that is redefined or redefines",
        ),
        (
            "       01  G UNTRUSTED.\n           05  E PIC X OCCURS 1 TO 5 DEPENDING ON K.\n",
            UNSUPPORTED,
            "OCCURS DEPENDING ON in an UNTRUSTED record",
        ),
        (
            "       01  G.\n           05  E PIC X OCCURS 1 TO 5 DEPENDING ON K VALUE \"e\".\n",
            UNSUPPORTED,
            "VALUE in a table of OCCURS DEPENDING ON",
        ),
        (
            "       01  G.\n           88  G-EMPTY VALUE SPACES.\n           05  E PIC X OCCURS 1 TO 5 DEPENDING ON K.\n",
            UNSUPPORTED,
            "a level-88 name on G, a group whose length the table E gives",
        ),
        (
            "       01  G.\n           05  E PIC X OCCURS 1 TO 5 DEPENDING ON K INDEXED BY IX.\n",
            UNSUPPORTED,
            "INDEXED",
        ),
    ];
    let common_data = "\
\x20      01  K                   PIC 9 VALUE 2.
           88  K-SET           VALUE 1.
       01  AMOUNT              PIC 9V9 VALUE 1.
       01  NAME                PIC X(2) VALUE \"AB\".
       01  T.
           05  CELL            PIC 9 OCCURS 3.
";
    for (entries, code, what) in data {
        let src = program(&format!("{}{}", common_data, entries), "");
        let d = check_source(&src, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} was let through", entries));
        assert_eq!(d.code, code, "{}: {:?}", entries, d);
        assert!(
            d.msg.contains(what),
            "{}: {} expected in: {}",
            entries,
            what,
            d.msg
        );
        assert!(d.line >= 11, "{}: {:?}", entries, d);
    }
    // In the FILE SECTION such a table makes records of varying length.
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. VFILE.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT F ASSIGN TO \"f.dat\".
       DATA DIVISION.
       FILE SECTION.
       FD  F.
       01  REC.
           05  E PIC X OCCURS 1 TO 5 DEPENDING ON K.
       WORKING-STORAGE SECTION.
       01  K                   PIC 9 VALUE 2.
       PROCEDURE DIVISION.
       MAIN-PARA.
           STOP RUN.
";
    let d = check_source(src, Level::Warn).err().expect("in a file");
    assert_eq!((d.code, d.line), (UNSUPPORTED, 11), "{:?}", d);
    assert!(d.msg.contains("OCCURS DEPENDING ON in the FILE SECTION"));

    // A record of a file read into such a group, or written from one.
    let with_file = |stmt: &str| {
        format!(
            "       IDENTIFICATION DIVISION.
       PROGRAM-ID. VFILE.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT F ASSIGN TO \"f.dat\".
       DATA DIVISION.
       FILE SECTION.
       FD  F.
       01  F-REC               PIC X(8).
       WORKING-STORAGE SECTION.
{}       PROCEDURE DIVISION.
       MAIN-PARA.
           MOVE 2 TO N.
           {}.
           STOP RUN.
",
            DATA, stmt
        )
    };
    for (stmt, what) in [
        (
            "READ F INTO TXT",
            "READ ... INTO of TXT, a group whose length",
        ),
        (
            "WRITE F-REC FROM TXT",
            "WRITE ... FROM of TXT, a group whose length",
        ),
    ] {
        let src = with_file(stmt);
        let d = check_source(&src, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} was let through", stmt));
        assert_eq!(d.code, UNSUPPORTED, "{}: {:?}", stmt, d);
        assert!(d.msg.contains(what), "{}: {}", stmt, d.msg);
        assert_eq!(d.line, line_of(&src, stmt), "{}", stmt);
    }

    // In the PROCEDURE DIVISION: what such a group is not read as.
    let stmts: [(&str, &str); 9] = [
        (
            "DISPLAY TXT(1:2)",
            "reference modification of TXT, a group whose length",
        ),
        ("ACCEPT TXT", "ACCEPT of TXT, a group whose length"),
        ("INITIALIZE REC", "INITIALIZE of REC, a group whose length"),
        (
            "STRING \"AB\" DELIMITED BY SIZE INTO TXT",
            "STRING ... INTO of TXT, a group whose length",
        ),
        (
            "CALL \"SUB\" USING BY CONTENT REC",
            "passing BY CONTENT to a called program of REC, a group whose length",
        ),
        (
            "MOVE LENGTH OF TXT TO K",
            "LENGTH OF TXT, a group whose length",
        ),
        (
            "MOVE LENGTH OF REC TO K",
            "LENGTH OF REC, a group whose length",
        ),
        ("DISPLAY C1", "C1 needs 1 subscript"),
        ("MOVE 1 TO N(1)", "N is not in a table"),
    ];
    for (stmt, what) in stmts {
        let src = program(
            DATA,
            &format!("           MOVE 2 TO N.\n           {}.\n", stmt),
        );
        let d = check_source(&src, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} was let through", stmt));
        assert!(
            d.msg.contains(what),
            "{}: {} expected in: {}",
            stmt,
            what,
            d.msg
        );
        assert_eq!(d.line, line_of(&src, stmt), "{}", stmt);
    }
}

#[test]
fn length_of_is_what_a_move_moves_to_a_number() {
    let data = "\
\x20      01  NAME                PIC X(10) VALUE \"ABCDEFGHIJ\".
       01  REC.
           05  A               PIC S9(4) BINARY VALUE 1.
           05  B               PIC S9(7) COMP-3 VALUE 2.
           05  ROW OCCURS 3.
               10  CELL        PIC X(4) VALUE \"abcd\".
               10  QTY         PIC 9(2) VALUE 7.
       01  EDITED              PIC ZZ9.
       01  L                   PIC 9(3).
       01  S                   PIC S9(4) BINARY.
       01  ONE                 PIC 9.
       01  K                   PIC 9 VALUE 1.
           88  K-ONE           VALUE 1.
";
    let body = "\
\x20          MOVE LENGTH OF NAME TO L.
           DISPLAY L.
           MOVE LENGTH OF REC TO L S.
           DISPLAY L \" \" S.
           MOVE LENGTH OF B OF REC TO L.
           DISPLAY L.
           MOVE LENGTH OF ROW TO L.
           DISPLAY L.
           MOVE LENGTH OF CELL TO L.
           DISPLAY L.
           MOVE LENGTH OF QTY IN REC TO EDITED.
           DISPLAY \"[\" EDITED \"]\".
";
    let src = program(data, body);
    assert!(all(&src).is_empty(), "{:#?}", all(&src));
    let r = common::differential("length_of", &src, &[]);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "010\n024 +0024\n004\n006\n004\n[  2]\n"
    );
    // It is written as it stands.
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    for text in [
        "MOVE LENGTH OF NAME TO L.",
        "MOVE LENGTH OF B OF REC TO L.",
        "MOVE LENGTH OF QTY OF REC TO EDITED.",
    ] {
        assert!(b.output.cobol.contains(text), "{}", b.output.cobol);
    }
    // To the checks it is the number: ten does not go into one digit.
    let src = program(data, "           MOVE LENGTH OF NAME TO ONE.\n");
    let f = findings(&src, "NEO1");
    assert_eq!(f.len(), 1, "{:#?}", f);
    assert_eq!(f[0].line, line_of(&src, "MOVE LENGTH OF NAME TO ONE"));
    // Not read: anywhere else, and of what has no one length.
    let cases: [(&str, &str, &str); 8] = [
        (
            "MOVE LENGTH OF NAME TO NAME",
            UNSUPPORTED,
            "LENGTH OF moved to NAME, which is not numeric",
        ),
        (
            "MOVE LENGTH OF CELL(1) TO L",
            UNSUPPORTED,
            "LENGTH OF CELL with subscripts or reference modification",
        ),
        (
            "MOVE LENGTH OF NAME(1:2) TO L",
            UNSUPPORTED,
            "LENGTH OF NAME with subscripts or reference modification",
        ),
        (
            "MOVE LENGTH OF K-ONE TO L",
            SYNTAX,
            "K-ONE is a condition name and has no length",
        ),
        (
            "MOVE LENGTH OF NOWHERE TO L",
            SYNTAX,
            "NOWHERE is not defined",
        ),
        (
            "MOVE LENGTH OF RETURN-CODE TO L",
            UNSUPPORTED,
            "LENGTH OF RETURN-CODE",
        ),
        ("DISPLAY LENGTH OF NAME", UNSUPPORTED, "LENGTH OF"),
        ("COMPUTE L = LENGTH OF NAME + 1", UNSUPPORTED, "LENGTH OF"),
    ];
    for (stmt, code, what) in cases {
        let src = program(data, &format!("           {}.\n", stmt));
        let d = check_source(&src, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} was let through", stmt));
        assert_eq!(d.code, code, "{}: {:?}", stmt, d);
        assert!(
            d.msg.contains(what),
            "{}: {} expected in: {}",
            stmt,
            what,
            d.msg
        );
        assert_eq!(d.line, line_of(&src, stmt), "{}", stmt);
    }
}
