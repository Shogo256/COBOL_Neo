// SPDX-License-Identifier: AGPL-3.0-only
//! STRING: sending fields put one after the other into a receiver, each
//! whole or up to its delimiter, from the first character or from the one
//! a POINTER names.
mod common;

use cobol_neo::diag::{Diag, Level, Sev, SYNTAX, UNSUPPORTED};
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
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. STRUNG.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n{}       PROCEDURE DIVISION.\n       MAIN-PARA.\n{}           STOP RUN.\n",
        data, body
    )
}

const DATA: &str = "\
\x20      01  FIRST-NAME          PIC X(8) VALUE \"ADA\".
       01  LAST-NAME           PIC X(10) VALUE \"LOVELACE\".
       01  DOTTED              PIC X(9) VALUE \"A.B..C\".
       01  ACCT                PIC 9(5) VALUE 00042.
       01  DOTS                PIC XX VALUE \"..\".
       01  DATE-G.
           05  YY              PIC 9(4) VALUE 2026.
           05  MM              PIC 9(2) VALUE 12.
       01  OUT                 PIC X(20).
       01  SMALL               PIC X(6).
       01  REC.
           05  R-KEY           PIC X(4).
           05  R-REST          PIC X(4).
       01  T.
           05  ROW OCCURS 2.
               10  CELL        PIC X(6).
       01  I                   PIC 9 VALUE 2.
       01  P                   PIC 9(2).
       01  PB                  PIC S9(4) BINARY.
";

/// Every way the statement is written, in the reference interpreter and
/// under GnuCOBOL.
const WAYS: &str = "\
\x20          MOVE ALL \"*\" TO OUT.
           STRING FIRST-NAME LAST-NAME DELIMITED BY SIZE INTO OUT.
           DISPLAY \"SIZE          [\" OUT \"]\".
           MOVE ALL \"*\" TO OUT.
           STRING FIRST-NAME DELIMITED BY SPACE
                  \" \" DELIMITED BY SIZE
                  LAST-NAME DELIMITED BY \" \"
               INTO OUT
           END-STRING.
           DISPLAY \"SPACE         [\" OUT \"]\".
           MOVE ALL \"*\" TO OUT.
           STRING \"Int. for a/c \", ACCT DELIMITED BY SIZE INTO OUT.
           DISPLAY \"A NUMBER      [\" OUT \"]\".
           MOVE ALL \"*\" TO OUT.
           STRING DOTTED DELIMITED BY \".\" \"/\" DOTTED DELIMITED BY DOTS
               INTO OUT.
           DISPLAY \"TWO KINDS     [\" OUT \"]\".
           MOVE ALL \"*\" TO OUT.
           STRING DOTTED DELIMITED BY \"A\" \"<\" DELIMITED BY SIZE
                  DOTTED DELIMITED BY \"Z\" \">\" DELIMITED BY SIZE
               INTO OUT.
           DISPLAY \"FIRST, NEVER  [\" OUT \"]\".
           MOVE ALL \"*\" TO OUT.
           STRING DATE-G ZERO SPACE QUOTE \"x\" DELIMITED BY SIZE
               INTO OUT.
           DISPLAY \"GROUP, CONSTS [\" OUT \"]\".
           MOVE ALL \"*\" TO OUT.
           STRING FIRST-NAME DELIMITED BY SPACES INTO OUT.
           DISPLAY \"ONE SPACE     [\" OUT \"]\".
           MOVE ALL \"*\" TO REC.
           STRING \"K1\" \"-\" DELIMITED BY SIZE INTO REC.
           DISPLAY \"INTO A GROUP  [\" REC \"]\".
           MOVE ALL \"*\" TO T.
           STRING \"ab\" DELIMITED BY SIZE INTO CELL(I).
           DISPLAY \"INTO A CELL   [\" T \"]\".
           MOVE ALL \"*\" TO OUT.
           STRING \"abc\" DELIMITED BY SIZE INTO OUT(3:4).
           DISPLAY \"INTO A PART   [\" OUT \"]\".
           MOVE ALL \"*\" TO OUT.
           MOVE 5 TO P.
           STRING \"abc\" DELIMITED BY SIZE INTO OUT WITH POINTER P.
           DISPLAY \"POINTER 5     [\" OUT \"] \" P.
           STRING \"def\" DELIMITED BY SIZE INTO OUT POINTER P
               ON OVERFLOW DISPLAY \"OVERFLOW\"
               NOT ON OVERFLOW DISPLAY \"NO OVERFLOW\"
           END-STRING.
           DISPLAY \"AND ON        [\" OUT \"] \" P.
           MOVE ALL \"*\" TO SMALL.
           STRING \"abcdef\" DELIMITED BY SIZE INTO SMALL
               ON OVERFLOW DISPLAY \"OVERFLOW\"
               NOT ON OVERFLOW DISPLAY \"NO OVERFLOW\"
           END-STRING.
           DISPLAY \"JUST FITS     [\" SMALL \"]\".
           MOVE ALL \"*\" TO SMALL.
           MOVE 1 TO PB.
           STRING \"abcd\" \"efgh\" \"ij\" DELIMITED BY SIZE
               INTO SMALL WITH POINTER PB
               ON OVERFLOW DISPLAY \"OVERFLOW\"
               NOT ON OVERFLOW DISPLAY \"NO OVERFLOW\"
           END-STRING.
           DISPLAY \"TOO MUCH      [\" SMALL \"] \" PB.
           MOVE ALL \"*\" TO SMALL.
           STRING \"abcdef\" DOTS DELIMITED BY \".\" INTO SMALL
               ON OVERFLOW DISPLAY \"OVERFLOW\"
               NOT ON OVERFLOW DISPLAY \"NO OVERFLOW\"
           END-STRING.
           DISPLAY \"FULL, NO MORE [\" SMALL \"]\".
           MOVE ALL \"*\" TO SMALL.
           MOVE 7 TO P.
           STRING \"z\" DELIMITED BY SIZE INTO SMALL WITH POINTER P
               ON OVERFLOW DISPLAY \"OVERFLOW\"
               NOT ON OVERFLOW DISPLAY \"NO OVERFLOW\"
           END-STRING.
           DISPLAY \"POINTER PAST  [\" SMALL \"] \" P.
           MOVE 0 TO P.
           STRING \"z\" DELIMITED BY SIZE INTO SMALL WITH POINTER P
               ON OVERFLOW DISPLAY \"OVERFLOW\"
           END-STRING.
           DISPLAY \"POINTER 0     [\" SMALL \"] \" P.
           MOVE 6 TO P.
           STRING DOTS DELIMITED BY \".\" INTO SMALL WITH POINTER P
               ON OVERFLOW DISPLAY \"OVERFLOW\"
               NOT ON OVERFLOW DISPLAY \"NO OVERFLOW\"
           END-STRING.
           DISPLAY \"NOTHING SENT  [\" SMALL \"] \" P.
           MOVE 7 TO P.
           STRING DOTS DELIMITED BY \".\" INTO SMALL WITH POINTER P
               ON OVERFLOW DISPLAY \"OVERFLOW\"
               NOT ON OVERFLOW DISPLAY \"NO OVERFLOW\"
           END-STRING.
           DISPLAY \"NOTHING, PAST [\" SMALL \"] \" P.
           MOVE ALL \"*\" TO SMALL.
           STRING \"abcdefgh\" DELIMITED BY SIZE INTO SMALL.
           DISPLAY \"NOBODY TOLD   [\" SMALL \"]\".
           MOVE ALL \"*\" TO OUT.
           STRING \"a\" DELIMITED BY SIZE INTO OUT
               ON OVERFLOW
                   STRING \"b\" DELIMITED BY SIZE INTO SMALL
                   END-STRING
               NOT ON OVERFLOW
                   DISPLAY \"THE OUTER ONE'S\"
           END-STRING.
";

#[test]
fn every_way_of_writing_it_runs_the_same() {
    let src = program(DATA, WAYS);
    let r = common::differential("string_ways", &src, &[]);
    // What is not moved into stays as it was. A STRING that just fills
    // its receiver has not overflowed, nor one whose last field sends
    // nothing; one whose POINTER is outside the receiver has, though it
    // sends nothing.
    let want = "\
SIZE          [ADA     LOVELACE  **]
SPACE         [ADA LOVELACE********]
A NUMBER      [Int. for a/c 00042**]
TWO KINDS     [A/A.B***************]
FIRST, NEVER  [<A.B..C   >*********]
GROUP, CONSTS [2026120 \"x**********]
ONE SPACE     [ADA*****************]
INTO A GROUP  [K1-*****]
INTO A CELL   [******ab****]
INTO A PART   [**abc***************]
POINTER 5     [****abc*************] 08
NO OVERFLOW
AND ON        [****abcdef**********] 11
NO OVERFLOW
JUST FITS     [abcdef]
OVERFLOW
TOO MUCH      [abcdef] +0007
NO OVERFLOW
FULL, NO MORE [abcdef]
OVERFLOW
POINTER PAST  [******] 07
OVERFLOW
POINTER 0     [******] 00
NO OVERFLOW
NOTHING SENT  [******] 06
OVERFLOW
NOTHING, PAST [******] 07
NOBODY TOLD   [abcdef]
THE OUTER ONE'S
";
    assert_eq!(String::from_utf8_lossy(&r.stdout), want);
    // The STRING inside ON OVERFLOW is closed in the translation as it is
    // in the source: the NOT ON OVERFLOW after it is the outer one's.
    let built = build(&src, "t.cbl", Level::Warn).unwrap();
    assert_eq!(built.output.cobol.matches("END-STRING").count(), 22);
}

/// The lines of a run where the reference interpreter saw characters
/// dropped, and where it saw storage read that nothing had set.
fn seen(src: &str, name: &str) -> (Vec<u32>, Vec<u32>) {
    let built = build(src, name, Level::Warn).expect("translated");
    let dir = common::workdir(name);
    let run = cobol_neo::interp::run(&built.lowered, &dir);
    assert!(run.error.is_none(), "the run stopped: {:?}", run.error);
    (run.trace.truncations, run.trace.uninitialised)
}

#[test]
fn characters_that_may_not_fit_need_on_overflow() {
    let body = "\
\x20          STRING \"abcdefgh\" DELIMITED BY SIZE INTO SMALL.
           STRING \"abcdefgh\" DELIMITED BY SIZE INTO SMALL
               ON OVERFLOW DISPLAY \"CUT\"
           END-STRING.
           STRING FIRST-NAME DELIMITED BY SPACE INTO SMALL.
           STRING FIRST-NAME LAST-NAME DELIMITED BY SIZE INTO OUT.
           STRING LAST-NAME DELIMITED BY \"L\" INTO SMALL
               NOT ON OVERFLOW DISPLAY \"ALL OF IT\"
           END-STRING.
           MOVE 19 TO P.
           STRING \"ab\" DELIMITED BY SIZE INTO OUT WITH POINTER P.
           STRING \"cd\" DELIMITED BY SIZE INTO OUT WITH POINTER P.
           IF P > 0 AND P < 19
               STRING \"ef\" DELIMITED BY SIZE INTO OUT WITH POINTER P
           END-IF.
           MOVE 5 TO PB.
           STRING \"abc\" DELIMITED BY SIZE INTO SMALL WITH POINTER PB.
";
    let src = program(DATA, body);
    let neo1 = findings(&src, "NEO1");
    let at = |needle: &str| line_of(&src, needle);
    // More than fits, or as much as may not; where the POINTER is after
    // a STRING is not known; and from 5 there is no room for three.
    assert_eq!(
        neo1.iter().map(|d| d.line).collect::<Vec<_>>(),
        [
            at("STRING \"abcdefgh\" DELIMITED BY SIZE INTO SMALL."),
            at("STRING FIRST-NAME DELIMITED BY SPACE INTO SMALL."),
            at("STRING LAST-NAME DELIMITED BY \"L\" INTO SMALL"),
            at("STRING \"cd\""),
            at("STRING \"abc\" DELIMITED BY SIZE INTO SMALL WITH"),
        ],
        "{:#?}",
        neo1
    );
    assert!(
        neo1[0]
            .msg
            .contains("can come to 8 characters and SMALL has 6")
            && neo1[0].fix.contains("ON OVERFLOW"),
        "{:?}",
        neo1[0]
    );
    assert!(neo1[3].msg.contains("from where P points"), "{:?}", neo1[3]);
    // What a run drops, the check had reported.
    let (dropped, _) = seen(&src, "string_overflow");
    assert_eq!(
        dropped,
        [
            at("STRING \"abcdefgh\" DELIMITED BY SIZE INTO SMALL."),
            at("STRING \"cd\""),
            at("STRING \"abc\" DELIMITED BY SIZE INTO SMALL WITH"),
        ]
    );
}

#[test]
fn what_is_read_must_have_a_value_and_what_is_moved_into_has_one() {
    let body = "\
\x20          STRING SMALL DELIMITED BY SIZE INTO OUT.
           STRING FIRST-NAME DELIMITED BY R-KEY INTO OUT.
           STRING \"ab\" DELIMITED BY SIZE INTO OUT WITH POINTER P
               ON OVERFLOW CONTINUE
           END-STRING.
           STRING \"abc\" DELIMITED BY SIZE INTO REC.
           DISPLAY R-KEY(1:3).
           DISPLAY R-KEY.
           STRING FIRST-NAME DELIMITED BY SPACE
                  \"abcde\" DELIMITED BY SIZE
               INTO SMALL
               ON OVERFLOW CONTINUE
           END-STRING.
           DISPLAY SMALL(1:1).
           DISPLAY R-KEY(1:1).
           STRING \"abcd\" \"efgh\" DELIMITED BY SIZE INTO REC.
           DISPLAY REC.
           MOVE 2 TO I.
           STRING FIRST-NAME(1:I) \"abcd\" DELIMITED BY SIZE INTO CELL(1).
           DISPLAY CELL(1)(1:2).
           STRING \"ab\" FIRST-NAME(1:I) DELIMITED BY SIZE INTO OUT(11:6).
           DISPLAY OUT(11:2).
           DISPLAY OUT(11:4).
";
    let src = program(DATA, body);
    let at = |needle: &str| line_of(&src, needle);
    let neo5: Vec<(u32, String)> = findings(&src, "NEO5")
        .iter()
        .map(|d| {
            (
                d.line,
                d.msg.split(" is read here").next().unwrap().to_string(),
            )
        })
        .collect();
    // A sending field, a delimiter and the POINTER are read. Of the
    // receiver, the characters moved whatever the fields hold have a
    // value afterwards, and no others: none where the first field goes
    // up to a delimiter, and none after characters whose number an item
    // gives. What had a value before keeps it.
    assert_eq!(
        neo5,
        [
            (at("STRING SMALL"), "SMALL".to_string()),
            (at("DELIMITED BY R-KEY"), "R-KEY".to_string()),
            (at("WITH POINTER P"), "P".to_string()),
            (at("DISPLAY R-KEY."), "R-KEY".to_string()),
            (at("DISPLAY SMALL(1:1)."), "SMALL(1:1)".to_string()),
            (at("DISPLAY CELL(1)(1:2)."), "CELL".to_string()),
            (at("DISPLAY OUT(11:4)."), "OUT(11:4)".to_string()),
        ]
    );
    // What a run reads unset, the check had reported.
    let (_, unset) = seen(&src, "string_unset");
    let reported: Vec<u32> = neo5.iter().map(|n| n.0).collect();
    assert!(!unset.is_empty());
    assert!(
        unset.iter().all(|l| reported.contains(l)),
        "{:?} {:?}",
        unset,
        reported
    );
}

#[test]
fn what_was_known_of_the_receiver_is_known_no_longer() {
    let data = "\
\x20      01  SW                  PIC X.
       01  LATER               PIC X(3).
       01  LATER-2             PIC X(3).
       01  P                   PIC 9(2).
";
    let body = "\
\x20          MOVE \"N\" TO SW.
           STRING \"Y\" DELIMITED BY SIZE INTO SW.
           IF SW = \"N\"
               MOVE \"abc\" TO LATER
           END-IF.
           DISPLAY LATER.
           MOVE 1 TO P.
           STRING \"Y\" DELIMITED BY SIZE INTO SW WITH POINTER P
               ON OVERFLOW CONTINUE
           END-STRING.
           IF P = 1
               MOVE \"abc\" TO LATER-2
           END-IF.
           DISPLAY LATER-2.
";
    let src = program(data, body);
    // The switch is no longer "N" for sure, nor the POINTER 1: the way
    // round the MOVE is one the program can go, and here it does.
    let neo5: Vec<u32> = findings(&src, "NEO5").iter().map(|d| d.line).collect();
    assert_eq!(
        neo5,
        [
            line_of(&src, "DISPLAY LATER."),
            line_of(&src, "DISPLAY LATER-2.")
        ]
    );
    let (_, unset) = seen(&src, "string_forgets");
    assert_eq!(unset, neo5);
}

#[test]
fn a_switch_strung_into_says_nothing_more_of_the_read() {
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. SWITCHED.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT IN-F ASSIGN TO \"in.dat\"
               ORGANIZATION IS LINE SEQUENTIAL.
       DATA DIVISION.
       FILE SECTION.
       FD  IN-F.
       01  IN-REC              PIC X(4).
       WORKING-STORAGE SECTION.
       01  SW                  PIC X VALUE \"N\".
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN INPUT IN-F.
           READ IN-F AT END MOVE \"Y\" TO SW END-READ.
           IF SW NOT = \"Y\" DISPLAY \"1 \" IN-REC END-IF.
           READ IN-F AT END MOVE \"Y\" TO SW END-READ.
           STRING \"N\" DELIMITED BY SIZE INTO SW.
           IF SW NOT = \"Y\" DISPLAY \"2 \" IN-REC END-IF.
           CLOSE IN-F.
           STOP RUN.
";
    // After the first READ the switch tells whether a record is there;
    // after the STRING it is what the STRING made it.
    let neo5: Vec<u32> = findings(src, "NEO5").iter().map(|d| d.line).collect();
    assert_eq!(neo5, [line_of(src, "DISPLAY \"2 \" IN-REC")]);
    let built = build(src, "switched.cbl", Level::Warn).expect("translated");
    let dir = common::workdir("string_switch");
    std::fs::write(dir.join("in.dat"), b"ONE\n").unwrap();
    let run = cobol_neo::interp::run(&built.lowered, &dir);
    assert!(run.error.is_none(), "{:?}", run.error);
    assert_eq!(run.trace.uninitialised, neo5);
}

#[test]
fn what_cannot_be_strung_is_refused() {
    let data = "\
\x20      01  X                   PIC X(4) VALUE \"ABCD\".
       01  OUT                 PIC X(20).
       01  G.
           05  G1              PIC X(4).
           05  G2              PIC 9(2).
       01  PACKED              PIC 9(4) COMP-3 VALUE 1.
       01  RATE                PIC 9(2)V9(2) VALUE 1.
       01  OWED                PIC S9(4) VALUE -1.
       01  N                   PIC 9(4) VALUE 1.
       01  P1                  PIC 9 VALUE 1.
       01  K                   PIC 9(2) VALUE 1.
";
    let cases: [(&str, &str, &str); 20] = [
        (
            "STRING 12 DELIMITED BY SIZE INTO OUT",
            SYNTAX,
            "the numeric literal 12 is not (write it in quotation marks)",
        ),
        (
            "STRING ALL \"-\" DELIMITED BY SIZE INTO OUT",
            SYNTAX,
            "cannot be a figurative constant that begins with ALL",
        ),
        (
            "STRING X DELIMITED BY ALL \"-\" INTO OUT",
            SYNTAX,
            "a delimiter of STRING cannot be a figurative constant that begins with ALL",
        ),
        (
            "STRING PACKED DELIMITED BY SIZE INTO OUT",
            SYNTAX,
            "PACKED must be USAGE DISPLAY and, being numeric, a whole number",
        ),
        (
            "STRING RATE DELIMITED BY SIZE INTO OUT",
            SYNTAX,
            "RATE must be USAGE DISPLAY and, being numeric, a whole number",
        ),
        (
            "STRING OWED DELIMITED BY SIZE INTO OUT",
            UNSUPPORTED,
            "the signed item OWED as a sending field of STRING",
        ),
        (
            "STRING RETURN-CODE DELIMITED BY SIZE INTO OUT",
            SYNTAX,
            "RETURN-CODE is a binary item",
        ),
        (
            "STRING X INTO OUT",
            SYNTAX,
            "DELIMITED BY expected after the sending fields of STRING",
        ),
        (
            "STRING DELIMITED BY SIZE INTO OUT",
            SYNTAX,
            "STRING needs a sending field",
        ),
        (
            "STRING X DELIMITED BY SIZE OUT",
            SYNTAX,
            "DELIMITED BY expected after the sending fields of STRING, found '.'",
        ),
        ("STRING X DELIMITED BY SIZE TO OUT", SYNTAX, "INTO"),
        (
            "STRING X DELIMITED BY SIZE INTO N",
            UNSUPPORTED,
            "STRING ... INTO the numeric item N",
        ),
        (
            "STRING X DELIMITED BY SIZE INTO OUT(K:2)",
            UNSUPPORTED,
            "STRING ... INTO of OUT(K:2)",
        ),
        (
            "STRING X DELIMITED BY SIZE INTO OUT WITH POINTER P1",
            SYNTAX,
            "P1 cannot hold 21",
        ),
        (
            "STRING X DELIMITED BY SIZE INTO OUT WITH POINTER X",
            SYNTAX,
            "the POINTER of STRING, X, must be an item of whole numbers",
        ),
        (
            "STRING X DELIMITED BY SIZE INTO OUT WITH POINTER RATE",
            SYNTAX,
            "the POINTER of STRING, RATE, must be an item of whole numbers",
        ),
        (
            "STRING OUT DELIMITED BY SPACE INTO OUT",
            SYNTAX,
            "OUT shares storage with the receiver OUT",
        ),
        (
            "STRING G1 DELIMITED BY SIZE INTO G",
            SYNTAX,
            "G1 shares storage with the receiver G",
        ),
        (
            "STRING X DELIMITED BY SIZE INTO G WITH POINTER G2",
            SYNTAX,
            "G2 shares storage with the receiver G",
        ),
        ("UNSTRING X INTO OUT", UNSUPPORTED, "the UNSTRING statement"),
    ];
    for (stmt, code, what) in cases {
        let src = program(data, &format!("           {}.\n", stmt));
        let d = check_source(&src, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} was read", stmt));
        assert_eq!(d.code, code, "{}: {}", stmt, d.msg);
        assert!(d.msg.contains(what), "{}: {}", stmt, d.msg);
    }
}
