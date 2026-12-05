// SPDX-License-Identifier: AGPL-3.0-only
//! Indexed files: records found by their key, and read one after the
//! other in the order of their keys.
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

/// A program with one indexed file under two names: read and written one
/// record after the other as ACCT-FILE, and by key as RAND-FILE.
fn program(body: &str) -> String {
    format!(
        "       IDENTIFICATION DIVISION.
       PROGRAM-ID. IDX.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT ACCT-FILE ASSIGN TO \"prog-acct.idx\"
               ORGANIZATION IS INDEXED
               ACCESS MODE IS SEQUENTIAL
               RECORD KEY IS A-ID
               FILE STATUS IS ST.
           SELECT RAND-FILE ASSIGN TO \"prog-acct.idx\"
               ORGANIZATION IS INDEXED
               ACCESS MODE IS RANDOM
               RECORD KEY IS R-ID OF RAND-REC
               FILE STATUS IS ST.
       DATA DIVISION.
       FILE SECTION.
       FD  ACCT-FILE.
       01  ACCT-REC.
           05  A-ID            PIC 9(4).
           05  A-NAME          PIC X(6).
       FD  RAND-FILE.
       01  RAND-REC.
           05  R-ID            PIC 9(4).
           05  R-NAME          PIC X(6).
       WORKING-STORAGE SECTION.
       01  ST                  PIC X(2).
       01  SHOWN               PIC X(2).
       PROCEDURE DIVISION.
       MAIN-PARA.
{}           STOP RUN.
",
        body
    )
}

/// The statuses of every statement, in every state of the file: what the
/// Language Reference gives each, and GnuCOBOL with it.
const STATUSES: &str = "\
\x20          OPEN INPUT ACCT-FILE. DISPLAY \"OPEN INPUT MISSING \" ST.
           CLOSE ACCT-FILE. DISPLAY \"CLOSE NOT OPEN \" ST.
           OPEN OUTPUT ACCT-FILE. DISPLAY \"OPEN OUTPUT \" ST.
           MOVE 0010 TO A-ID. MOVE \"TEN\" TO A-NAME.
           WRITE ACCT-REC. DISPLAY \"WRITE 10 \" ST.
           MOVE 0030 TO A-ID. MOVE \"THIRTY\" TO A-NAME.
           WRITE ACCT-REC. DISPLAY \"WRITE 30 \" ST.
           MOVE 0020 TO A-ID. MOVE \"TWENTY\" TO A-NAME.
           WRITE ACCT-REC. DISPLAY \"WRITE 20 OUT OF ORDER \" ST.
           MOVE 0030 TO A-ID.
           WRITE ACCT-REC. DISPLAY \"WRITE 30 AGAIN \" ST.
           MOVE 0040 TO A-ID. MOVE \"FORTY\" TO A-NAME.
           WRITE ACCT-REC
               INVALID KEY DISPLAY \"INVALID\"
               NOT INVALID KEY DISPLAY \"NOT INVALID\"
           END-WRITE.
           DISPLAY \"WRITE 40 \" ST.
           MOVE 0005 TO A-ID.
           WRITE ACCT-REC
               INVALID KEY DISPLAY \"INVALID\"
               NOT INVALID KEY DISPLAY \"NOT INVALID\"
           END-WRITE.
           DISPLAY \"WRITE 5 \" ST.
           READ ACCT-FILE. DISPLAY \"READ IN OUTPUT MODE \" ST.
           CLOSE ACCT-FILE. DISPLAY \"CLOSE \" ST.
           OPEN I-O RAND-FILE. DISPLAY \"OPEN I-O \" ST.
           MOVE 0030 TO R-ID.
           READ RAND-FILE. DISPLAY \"READ 30 \" ST \" \" R-NAME.
           MOVE 0020 TO R-ID.
           READ RAND-FILE
               INVALID KEY DISPLAY \"INVALID\"
               NOT INVALID KEY DISPLAY \"NOT INVALID\"
           END-READ.
           DISPLAY \"READ 20 \" ST \" \" R-ID.
           MOVE 0020 TO R-ID. MOVE \"TWENTY\" TO R-NAME.
           WRITE RAND-REC. DISPLAY \"WRITE 20 \" ST.
           WRITE RAND-REC. DISPLAY \"WRITE 20 AGAIN \" ST.
           MOVE \"TWO-0\" TO R-NAME.
           REWRITE RAND-REC. DISPLAY \"REWRITE 20 \" ST.
           MOVE 0099 TO R-ID.
           DELETE RAND-FILE
               INVALID KEY DISPLAY \"INVALID\"
               NOT INVALID KEY DISPLAY \"NOT INVALID\"
           END-DELETE.
           DISPLAY \"DELETE 99 \" ST.
           MOVE 0010 TO R-ID.
           DELETE RAND-FILE. DISPLAY \"DELETE 10 \" ST.
           READ RAND-FILE KEY IS R-ID OF RAND-REC.
           DISPLAY \"READ 10 \" ST.
           CLOSE RAND-FILE.
           OPEN INPUT ACCT-FILE.
           PERFORM 6 TIMES
               READ ACCT-FILE
                   AT END DISPLAY \"AT END \" ST
                   NOT AT END DISPLAY \"READ \" ST \" \" ACCT-REC
               END-READ
               MOVE ST TO SHOWN
           END-PERFORM.
           DISPLAY \"READ PAST THE END \" SHOWN.
           WRITE ACCT-REC. DISPLAY \"WRITE IN INPUT MODE \" ST.
           REWRITE ACCT-REC. DISPLAY \"REWRITE IN INPUT MODE \" ST.
           DELETE ACCT-FILE. DISPLAY \"DELETE IN INPUT MODE \" ST.
           OPEN INPUT ACCT-FILE. DISPLAY \"OPEN TWICE \" ST.
           CLOSE ACCT-FILE.
           OPEN I-O ACCT-FILE.
           REWRITE ACCT-REC. DISPLAY \"REWRITE BEFORE READ \" ST.
           READ ACCT-FILE. DISPLAY \"READ \" ST \" \" ACCT-REC.
           MOVE \"XX\" TO A-NAME.
           REWRITE ACCT-REC. DISPLAY \"REWRITE \" ST.
           REWRITE ACCT-REC. DISPLAY \"REWRITE AGAIN \" ST.
           DELETE ACCT-FILE. DISPLAY \"DELETE AFTER REWRITE \" ST.
           READ ACCT-FILE. DISPLAY \"READ \" ST \" \" ACCT-REC.
           DELETE ACCT-FILE. DISPLAY \"DELETE \" ST.
           WRITE ACCT-REC. DISPLAY \"WRITE IN I-O SEQUENTIAL \" ST.
           CLOSE ACCT-FILE.
           OPEN EXTEND ACCT-FILE. DISPLAY \"OPEN EXTEND \" ST.
           MOVE 0050 TO A-ID. MOVE \"FIFTY\" TO A-NAME.
           WRITE ACCT-REC. DISPLAY \"EXTEND ABOVE THE LAST \" ST.
           CLOSE ACCT-FILE.
           OPEN INPUT ACCT-FILE.
           PERFORM 4 TIMES
               READ ACCT-FILE
                   AT END DISPLAY \"AT END \" ST
                   NOT AT END DISPLAY \"READ \" ST \" \" ACCT-REC
               END-READ
           END-PERFORM.
           CLOSE ACCT-FILE.
";

#[test]
fn every_statement_gives_the_status_it_should() {
    let src = program(STATUSES);
    let r = common::differential("indexed_statuses", &src, &[]);
    let want = "\
OPEN INPUT MISSING 35
CLOSE NOT OPEN 42
OPEN OUTPUT 00
WRITE 10 00
WRITE 30 00
WRITE 20 OUT OF ORDER 21
WRITE 30 AGAIN 21
NOT INVALID
WRITE 40 00
INVALID
WRITE 5 21
READ IN OUTPUT MODE 47
CLOSE 00
OPEN I-O 00
READ 30 00 THIRTY
INVALID
READ 20 23 0020
WRITE 20 00
WRITE 20 AGAIN 22
REWRITE 20 00
INVALID
DELETE 99 23
DELETE 10 00
READ 10 23
READ 00 0020TWO-0 
READ 00 0030THIRTY
READ 00 0040FORTY 
AT END 10
READ PAST THE END 46
WRITE IN INPUT MODE 48
REWRITE IN INPUT MODE 49
DELETE IN INPUT MODE 49
OPEN TWICE 41
REWRITE BEFORE READ 43
READ 00 0020TWO-0 
REWRITE 00
REWRITE AGAIN 43
DELETE AFTER REWRITE 43
READ 00 0030THIRTY
DELETE 00
WRITE IN I-O SEQUENTIAL 48
OPEN EXTEND 00
EXTEND ABOVE THE LAST 00
READ 00 0020XX    
READ 00 0040FORTY 
READ 00 0050FIFTY 
AT END 10
";
    assert_eq!(String::from_utf8_lossy(&r.stdout), want);
}

#[test]
fn the_interpreter_keeps_an_indexed_file_as_its_records_in_key_order() {
    let body = "\
\x20          OPEN OUTPUT RAND-FILE.
           MOVE 0030 TO R-ID. MOVE \"THIRTY\" TO R-NAME. WRITE RAND-REC.
           MOVE 0010 TO R-ID. MOVE \"TEN\" TO R-NAME. WRITE RAND-REC.
           MOVE 0020 TO R-ID. MOVE \"TWENTY\" TO R-NAME. WRITE RAND-REC.
           CLOSE RAND-FILE.
           OPEN INPUT ACCT-FILE.
           DISPLAY \"OPEN \" ST.
";
    let src = program(body);
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    let dir = common::workdir("indexed_on_disk");
    let run = cobol_neo::interp::run(&b.lowered, &dir);
    assert_eq!(run.error, None);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "OPEN 00\n");
    // Written by key in any order; on disk in the order of the keys.
    assert_eq!(
        std::fs::read(dir.join("prog-acct.idx")).unwrap(),
        b"0010TEN   0020TWENTY0030THIRTY"
    );
    // What is not such a file is not opened as one: a length that is no
    // number of records, keys out of order, a key twice.
    for bad in [
        &b"0010TEN   0020TWENT"[..],
        b"0020TWENTY0010TEN   ",
        b"0010TEN   0010AGAIN ",
    ] {
        std::fs::write(dir.join("prog-acct.idx"), bad).unwrap();
        let src = program("           OPEN INPUT ACCT-FILE.\n           DISPLAY \"OPEN \" ST.\n");
        let b = build(&src, "t.cbl", Level::Warn).unwrap();
        let run = cobol_neo::interp::run(&b.lowered, &dir);
        assert_eq!(String::from_utf8_lossy(&run.stdout), "OPEN 39\n");
    }
}

#[test]
fn the_translation_is_the_statements_again() {
    let b = build(&program(STATUSES), "t.cbl", Level::Warn).unwrap();
    let want = [
        "           SELECT RAND-FILE ASSIGN TO \"prog-acct.idx\"",
        "               ORGANIZATION IS INDEXED",
        "               ACCESS MODE IS RANDOM",
        "               RECORD KEY IS R-ID OF RAND-REC",
        "               FILE STATUS IS ST.",
        "           WRITE ACCT-REC",
        "               INVALID KEY",
        "               NOT INVALID KEY",
        "           END-WRITE.",
        "           READ RAND-FILE",
        "           END-READ.",
        "           DELETE RAND-FILE",
        "           END-DELETE.",
        "           DELETE RAND-FILE.",
        "           READ RAND-FILE KEY IS R-ID OF RAND-REC.",
        "           REWRITE RAND-REC.",
        "               READ ACCT-FILE",
        "                   AT END",
        "                   NOT AT END",
    ];
    for l in want {
        assert!(
            b.output.cobol.lines().any(|c| c == l),
            "{:?} is not in the translation:\n{}",
            l,
            b.output.cobol
        );
    }
}

#[test]
fn a_record_is_there_only_when_the_read_found_it() {
    let body = "\
\x20          OPEN INPUT RAND-FILE.
           IF ST NOT = \"00\" STOP RUN.
           READ RAND-FILE.
           MOVE 0020 TO R-ID.
           READ RAND-FILE.
           DISPLAY R-NAME.
           READ RAND-FILE.
           IF ST = \"00\"
               DISPLAY R-NAME
           ELSE
               DISPLAY R-ID
               DISPLAY R-NAME
           END-IF.
           READ RAND-FILE
               INVALID KEY
                   DISPLAY R-ID
                   DISPLAY R-NAME
               NOT INVALID KEY
                   DISPLAY R-NAME
           END-READ.
           IF ST NOT = \"00\" AND ST NOT = \"23\" STOP RUN.
           CLOSE RAND-FILE.
           IF ST NOT = \"00\" STOP RUN.
";
    let src = program(body);
    let neo5 = findings(&src, "NEO5");
    let said: Vec<(u32, String)> = neo5
        .iter()
        .map(|d| {
            (
                d.line,
                d.msg.split(" is read here").next().unwrap().to_string(),
            )
        })
        .collect();
    // The key the READ looks for must have a value; the rest of the
    // record has one only where a record was found. The key the program
    // put there is still there when none was.
    assert_eq!(
        said,
        [
            (33, "R-ID".to_string()),
            (36, "R-NAME".to_string()),
            (42, "R-NAME".to_string()),
            (47, "R-NAME".to_string()),
        ],
        "{:#?}",
        neo5
    );
    // A status that is not looked at before the next statement sets it.
    let neo6: Vec<u32> = findings(&src, "NEO6").iter().map(|d| d.line).collect();
    assert_eq!(neo6, [33, 35]);
}

#[test]
fn a_record_written_or_deleted_by_key_is_checked_like_any_other() {
    let body = "\
\x20          OPEN I-O RAND-FILE.
           IF ST NOT = \"00\" STOP RUN.
           MOVE \"NAME\" TO R-NAME.
           WRITE RAND-REC
               INVALID KEY DISPLAY \"THERE ALREADY\"
           END-WRITE.
           IF ST NOT = \"00\" DISPLAY ST.
           MOVE 5 TO R-ID.
           DELETE RAND-FILE
               INVALID KEY DISPLAY \"NOT THERE \" ST
               NOT INVALID KEY DISPLAY \"DELETED\"
           END-DELETE.
           REWRITE RAND-REC.
           CLOSE RAND-FILE.
";
    let src = program(body);
    // WRITE reads the whole record, and its key was never set.
    let neo5 = findings(&src, "NEO5");
    assert_eq!(neo5.len(), 1, "{:#?}", neo5);
    assert_eq!(neo5[0].line, line_of(&src, "WRITE RAND-REC"));
    // The DELETE's status is looked at on one way out of it and not on
    // the other; the REWRITE's and the CLOSE's are never looked at.
    let neo6: Vec<u32> = findings(&src, "NEO6").iter().map(|d| d.line).collect();
    assert_eq!(
        neo6,
        [
            line_of(&src, "DELETE RAND-FILE"),
            line_of(&src, "REWRITE RAND-REC"),
            line_of(&src, "CLOSE RAND-FILE"),
        ]
    );
}

#[test]
fn what_an_indexed_file_cannot_be_asked_is_refused() {
    let select = |clauses: &str, record: &str, body: &str| {
        format!(
            "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. T.\n       ENVIRONMENT DIVISION.\n       INPUT-OUTPUT SECTION.\n       FILE-CONTROL.\n           SELECT F ASSIGN TO \"prog-f.idx\"\n{}               FILE STATUS IS ST.\n       DATA DIVISION.\n       FILE SECTION.\n       FD  F.\n{}       WORKING-STORAGE SECTION.\n       01  ST PIC XX.\n       01  W PIC 9(4).\n       PROCEDURE DIVISION.\n       MAIN-PARA.\n{}           STOP RUN.\n",
            clauses, record, body
        )
    };
    let rec = "       01  REC.\n           05  K PIC 9(4).\n           05  V PIC X(4).\n";
    let indexed = "               ORGANIZATION IS INDEXED\n               RECORD KEY IS K\n";
    let random = "               ORGANIZATION IS INDEXED\n               ACCESS MODE IS RANDOM\n               RECORD KEY IS K\n";
    let alt = |at: &str| {
        format!(
            "               ORGANIZATION IS INDEXED\n               ACCESS MODE IS RANDOM\n               RECORD KEY IS K\n               ALTERNATE RECORD KEY IS {}\n",
            at
        )
    };
    let cases: [(String, &str, &str); 23] = [
        (
            select("               ORGANIZATION IS INDEXED\n               ACCESS MODE IS DYNAMIC\n               RECORD KEY IS K\n", rec, ""),
            UNSUPPORTED,
            "ACCESS MODE DYNAMIC",
        ),
        (
            select(&alt("V WITH DUPLICATES"), rec, ""),
            UNSUPPORTED,
            "ALTERNATE RECORD KEY WITH DUPLICATES",
        ),
        (
            select("               ORGANIZATION IS INDEXED\n               ALTERNATE RECORD KEY IS V\n", rec, ""),
            SYNTAX,
            "F has an ALTERNATE RECORD KEY and no RECORD KEY",
        ),
        (
            select(&alt("W"), rec, ""),
            SYNTAX,
            "the ALTERNATE RECORD KEY W must be an item of a record of F",
        ),
        // "The leftmost character position of data-name-3 must not be the
        // same as the leftmost character position of the prime record
        // key, or of another alternate record key."
        (
            select(&alt("REC"), rec, ""),
            SYNTAX,
            "the ALTERNATE RECORD KEY REC begins at the same character of the record as the key K",
        ),
        (
            select(
                &alt("V\n               ALTERNATE RECORD KEY IS V2"),
                "       01  REC.\n           05  K PIC 9(4).\n           05  V PIC X(4).\n           05  V2 REDEFINES V PIC 9(4).\n",
                "",
            ),
            SYNTAX,
            "the ALTERNATE RECORD KEY V must be",
        ),
        (
            select(
                &alt("V\n               ALTERNATE RECORD KEY IS V1"),
                "       01  REC.\n           05  K PIC 9(4).\n           05  V.\n               10  V1 PIC X(2).\n               10  V3 PIC X(2).\n",
                "",
            ),
            SYNTAX,
            "the ALTERNATE RECORD KEY V1 begins at the same character of the record as the key V",
        ),
        (
            select(&alt("V"), rec, "           READ F KEY IS W.\n"),
            SYNTAX,
            "KEY IS names the RECORD KEY or an ALTERNATE RECORD KEY",
        ),
        (
            select("               ORGANIZATION IS RELATIVE\n", rec, ""),
            UNSUPPORTED,
            "ORGANIZATION RELATIVE",
        ),
        (
            select("               ORGANIZATION IS INDEXED\n", rec, ""),
            SYNTAX,
            "F is ORGANIZATION INDEXED and has no RECORD KEY",
        ),
        (
            select("               RECORD KEY IS K\n", rec, ""),
            SYNTAX,
            "need ORGANIZATION INDEXED",
        ),
        (
            select("               ACCESS MODE IS RANDOM\n", rec, ""),
            SYNTAX,
            "need ORGANIZATION INDEXED",
        ),
        (
            select("               ORGANIZATION IS INDEXED\n               RECORD KEY IS W\n", rec, ""),
            SYNTAX,
            "the RECORD KEY W must be an item of a record of F",
        ),
        (
            select(indexed, "       01  REC.\n           05  K PIC 9(4) COMP-3.\n           05  V PIC X(4).\n", ""),
            SYNTAX,
            "the RECORD KEY K must be",
        ),
        (
            select(indexed, "       01  REC.\n           05  T OCCURS 2.\n               10  K PIC 9(4).\n", ""),
            SYNTAX,
            "the RECORD KEY K must be",
        ),
        (
            select(indexed, rec, "           START F KEY IS EQUAL TO K.\n"),
            UNSUPPORTED,
            "the START statement",
        ),
        (
            select(indexed, rec, "           READ F KEY IS K.\n"),
            SYNTAX,
            "KEY IS names the RECORD KEY or an ALTERNATE RECORD KEY of a file with ACCESS MODE RANDOM",
        ),
        (
            select(indexed, rec, "           READ F INVALID KEY CONTINUE END-READ.\n"),
            SYNTAX,
            "only a file with ACCESS MODE RANDOM is read by its key",
        ),
        (
            select(random, rec, "           READ F AT END CONTINUE END-READ.\n"),
            SYNTAX,
            "with ACCESS MODE RANDOM a record is not found (INVALID KEY)",
        ),
        (
            select(random, rec, "           READ F KEY IS V.\n"),
            SYNTAX,
            "KEY IS names the RECORD KEY",
        ),
        (
            select(indexed, rec, "           DELETE F INVALID KEY CONTINUE END-DELETE.\n"),
            SYNTAX,
            "the record deleted is the one last read",
        ),
        (
            select("               ORGANIZATION IS SEQUENTIAL\n", rec, "           DELETE F.\n"),
            SYNTAX,
            "only a record of an ORGANIZATION INDEXED file can be deleted",
        ),
        (
            select("               ORGANIZATION IS SEQUENTIAL\n", rec, "           WRITE REC INVALID KEY CONTINUE END-WRITE.\n"),
            SYNTAX,
            "the file is not ORGANIZATION INDEXED and has no key",
        ),
    ];
    for (src, code, what) in cases {
        let d = check_source(&src, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("let through:\n{}", src));
        assert_eq!(d.code, code, "{:?}", d);
        assert!(d.msg.contains(what), "{} expected in: {}", what, d.msg);
    }
}

/// A file of cards, each found by its number or, with an alternate key,
/// by its account: by key as CARD-FILE, one after the other as SEQ-FILE.
fn cards(body: &str) -> String {
    format!(
        "       IDENTIFICATION DIVISION.
       PROGRAM-ID. CARDS.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT CARD-FILE ASSIGN TO \"prog-card.idx\"
               ORGANIZATION IS INDEXED
               ACCESS MODE IS RANDOM
               RECORD KEY IS C-NUM
               ALTERNATE RECORD KEY IS C-ACCT
               FILE STATUS IS ST.
           SELECT SEQ-FILE ASSIGN TO \"prog-card.idx\"
               ORGANIZATION IS INDEXED
               ACCESS MODE IS SEQUENTIAL
               RECORD KEY IS S-NUM
               ALTERNATE RECORD KEY IS S-ACCT OF SEQ-REC
               FILE STATUS IS ST.
       DATA DIVISION.
       FILE SECTION.
       FD  CARD-FILE.
       01  CARD-REC.
           05  C-NUM           PIC X(4).
           05  C-NAME          PIC X(5).
           05  C-ACCT          PIC 9(3).
       FD  SEQ-FILE.
       01  SEQ-REC.
           05  S-NUM           PIC X(4).
           05  S-NAME          PIC X(5).
           05  S-ACCT          PIC 9(3).
       WORKING-STORAGE SECTION.
       01  ST                  PIC X(2).
       PROCEDURE DIVISION.
       MAIN-PARA.
{}           STOP RUN.
",
        body
    )
}

const BY_ACCOUNT: &str = "\
\x20          OPEN OUTPUT CARD-FILE. DISPLAY \"OPEN OUTPUT \" ST.
           MOVE \"C300\" TO C-NUM. MOVE \"THREE\" TO C-NAME.
           MOVE 103 TO C-ACCT.
           WRITE CARD-REC. DISPLAY \"WRITE C300 OF 103 \" ST.
           MOVE \"C100\" TO C-NUM. MOVE \"ONE\" TO C-NAME.
           MOVE 101 TO C-ACCT.
           WRITE CARD-REC. DISPLAY \"WRITE C100 OF 101 \" ST.
           MOVE \"C200\" TO C-NUM. MOVE \"TWO\" TO C-NAME.
           MOVE 103 TO C-ACCT.
           WRITE CARD-REC
               INVALID KEY DISPLAY \"INVALID\"
               NOT INVALID KEY DISPLAY \"NOT INVALID\"
           END-WRITE.
           DISPLAY \"WRITE C200 OF 103, WHICH HAS A CARD \" ST.
           MOVE 102 TO C-ACCT.
           WRITE CARD-REC. DISPLAY \"WRITE C200 OF 102 \" ST.
           CLOSE CARD-FILE.
           OPEN I-O CARD-FILE.
           MOVE SPACES TO CARD-REC. MOVE 103 TO C-ACCT.
           READ CARD-FILE KEY IS C-ACCT.
           DISPLAY \"READ BY 103 \" ST \" \" CARD-REC.
           MOVE SPACES TO CARD-REC. MOVE 101 TO C-ACCT.
           READ CARD-FILE KEY IS C-ACCT
               INVALID KEY DISPLAY \"INVALID\"
               NOT INVALID KEY DISPLAY \"NOT INVALID\"
           END-READ.
           DISPLAY \"READ BY 101 \" ST \" \" CARD-REC.
           MOVE \"C300\" TO C-NUM. MOVE 999 TO C-ACCT.
           READ CARD-FILE KEY IS C-ACCT
               INVALID KEY DISPLAY \"INVALID\"
               NOT INVALID KEY DISPLAY \"NOT INVALID\"
           END-READ.
           DISPLAY \"READ BY 999 \" ST \" \" C-NUM \" \" C-ACCT.
           READ CARD-FILE KEY IS C-NUM.
           DISPLAY \"READ BY C300 \" ST \" \" CARD-REC.
           MOVE 104 TO C-ACCT.
           REWRITE CARD-REC. DISPLAY \"REWRITE C300 OF 104 \" ST.
           MOVE 103 TO C-ACCT.
           READ CARD-FILE KEY IS C-ACCT.
           DISPLAY \"READ BY 103, WHICH HAS NONE NOW \" ST.
           MOVE 104 TO C-ACCT.
           READ CARD-FILE KEY IS C-ACCT.
           DISPLAY \"READ BY 104 \" ST \" \" CARD-REC.
           MOVE 101 TO C-ACCT.
           REWRITE CARD-REC
               INVALID KEY DISPLAY \"INVALID\"
               NOT INVALID KEY DISPLAY \"NOT INVALID\"
           END-REWRITE.
           DISPLAY \"REWRITE C300 OF 101, WHICH HAS A CARD \" ST.
           MOVE 104 TO C-ACCT.
           REWRITE CARD-REC. DISPLAY \"REWRITE C300 OF 104 AGAIN \" ST.
           MOVE \"C100\" TO C-NUM.
           DELETE CARD-FILE. DISPLAY \"DELETE C100 \" ST.
           MOVE 101 TO C-ACCT.
           READ CARD-FILE KEY IS C-ACCT.
           DISPLAY \"READ BY 101, WHOSE CARD IS GONE \" ST.
           MOVE \"C400\" TO C-NUM. MOVE \"FOUR\" TO C-NAME.
           WRITE CARD-REC. DISPLAY \"WRITE C400 OF 101 \" ST.
           CLOSE CARD-FILE.
           OPEN INPUT SEQ-FILE.
           PERFORM 4 TIMES
               READ SEQ-FILE
                   AT END DISPLAY \"AT END \" ST
                   NOT AT END DISPLAY \"READ \" ST \" \" SEQ-REC
               END-READ
           END-PERFORM.
           CLOSE SEQ-FILE.
           OPEN EXTEND SEQ-FILE.
           MOVE \"C500\" TO S-NUM. MOVE \"FIVE\" TO S-NAME.
           MOVE 102 TO S-ACCT.
           WRITE SEQ-REC.
           DISPLAY \"EXTEND C500 OF 102, WHICH HAS A CARD \" ST.
           MOVE 105 TO S-ACCT.
           WRITE SEQ-REC. DISPLAY \"EXTEND C500 OF 105 \" ST.
           CLOSE SEQ-FILE.
           OPEN I-O SEQ-FILE.
           READ SEQ-FILE. DISPLAY \"READ \" ST \" \" SEQ-REC.
           MOVE 105 TO S-ACCT.
           REWRITE SEQ-REC.
           DISPLAY \"REWRITE C200 OF 105, WHICH HAS A CARD \" ST.
           CLOSE SEQ-FILE.
";

#[test]
fn a_record_is_found_by_an_alternate_key_and_no_value_of_it_is_there_twice() {
    let src = cards(BY_ACCOUNT);
    let r = common::differential("indexed_alternate", &src, &[]);
    // No value of the alternate key is taken twice (22), by WRITE or by
    // REWRITE; a value is free again when its record is rewritten or
    // deleted; read one after the other, the records come in the order
    // of the RECORD KEY.
    let want = "\
OPEN OUTPUT 00
WRITE C300 OF 103 00
WRITE C100 OF 101 00
INVALID
WRITE C200 OF 103, WHICH HAS A CARD 22
WRITE C200 OF 102 00
READ BY 103 00 C300THREE103
NOT INVALID
READ BY 101 00 C100ONE  101
INVALID
READ BY 999 23 C300 999
READ BY C300 00 C300THREE103
REWRITE C300 OF 104 00
READ BY 103, WHICH HAS NONE NOW 23
READ BY 104 00 C300THREE104
INVALID
REWRITE C300 OF 101, WHICH HAS A CARD 22
REWRITE C300 OF 104 AGAIN 00
DELETE C100 00
READ BY 101, WHOSE CARD IS GONE 23
WRITE C400 OF 101 00
READ 00 C200TWO  102
READ 00 C300THREE104
READ 00 C400FOUR 101
AT END 10
EXTEND C500 OF 102, WHICH HAS A CARD 22
EXTEND C500 OF 105 00
READ 00 C200TWO  102
REWRITE C200 OF 105, WHICH HAS A CARD 22
";
    assert_eq!(String::from_utf8_lossy(&r.stdout), want);
}

#[test]
fn a_read_by_an_alternate_key_reads_that_key_and_nothing_else_of_the_record() {
    let body = "\
\x20          OPEN INPUT CARD-FILE.
           IF ST NOT = \"00\" STOP RUN.
           READ CARD-FILE KEY IS C-ACCT
               INVALID KEY DISPLAY \"NONE\"
           END-READ.
           MOVE 101 TO C-ACCT.
           READ CARD-FILE KEY IS C-ACCT
               INVALID KEY
                   DISPLAY C-ACCT
                   DISPLAY C-NUM
               NOT INVALID KEY
                   DISPLAY C-NUM
           END-READ.
           IF ST = \"00\"
               DISPLAY C-NAME
           ELSE
               DISPLAY C-NAME
           END-IF.
           CLOSE CARD-FILE.
           IF ST NOT = \"00\" STOP RUN.
";
    let src = cards(body);
    let said: Vec<(u32, String)> = findings(&src, "NEO5")
        .iter()
        .map(|d| {
            (
                d.line,
                d.msg.split(" is read here").next().unwrap().to_string(),
            )
        })
        .collect();
    // The key KEY IS names must have a value, and the RECORD KEY need not;
    // where no record was found, the key looked for is all that is there.
    assert_eq!(
        said,
        [
            (
                line_of(&src, "READ CARD-FILE KEY IS C-ACCT"),
                "C-ACCT".to_string()
            ),
            (line_of(&src, "        DISPLAY C-NUM"), "C-NUM".to_string()),
            (line_of(&src, "DISPLAY C-NAME") + 2, "C-NAME".to_string()),
        ]
    );
}

#[test]
fn the_interpreter_takes_no_file_for_this_one_that_has_a_value_of_an_alternate_key_twice() {
    // Written as a file whose second item is no key, and so with the same
    // account on two cards; then opened as the file of cards.
    let plain = cards("").replace("               ALTERNATE RECORD KEY IS C-ACCT\n", "");
    let write = "\
\x20          OPEN OUTPUT CARD-FILE.
           MOVE \"C100\" TO C-NUM. MOVE \"ONE\" TO C-NAME.
           MOVE 101 TO C-ACCT.
           WRITE CARD-REC.
           MOVE \"C200\" TO C-NUM. MOVE \"TWO\" TO C-NAME.
           WRITE CARD-REC.
           DISPLAY \"WRITE \" ST.
           CLOSE CARD-FILE.
";
    let src = plain.replace(
        "           STOP RUN.\n",
        &format!("{}           STOP RUN.\n", write),
    );
    let dir = common::workdir("indexed_alternate_twice");
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    let run = cobol_neo::interp::run(&b.lowered, &dir);
    assert_eq!(run.error, None);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "WRITE 00\n");
    let open = "\
\x20          OPEN INPUT CARD-FILE.
           DISPLAY \"OPEN \" ST.
";
    let b = build(&cards(open), "t.cbl", Level::Warn).unwrap();
    let run = cobol_neo::interp::run(&b.lowered, &dir);
    assert_eq!(run.error, None);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "OPEN 39\n");
}
