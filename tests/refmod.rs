// SPDX-License-Identifier: AGPL-3.0-only
//! Reference modification, name(start:length): some characters of an item
//! taken as an alphanumeric item of their own, with the start and the
//! length written out as numbers.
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
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. REFMOD.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n{}       PROCEDURE DIVISION.\n       MAIN-PARA.\n{}           STOP RUN.\n",
        data, body
    )
}

const DATA: &str = "\
\x20      01  IO-STATUS.
           05  IO-STAT1        PIC X VALUE \"9\".
           05  IO-STAT2        PIC X VALUE \"2\".
       01  IO-STATUS-04        PIC 9(4) VALUE 0.
       01  NAME                PIC X(10) VALUE \"ABCDEFGHIJ\".
       01  NUM                 PIC 9(6) VALUE 123456.
       01  G.
           05  G1              PIC X(3) VALUE \"XYZ\".
           05  G2              PIC 9(3) VALUE 789.
       01  H.
           05  G2              PIC X(3) VALUE \"hhh\".
       01  T.
           05  ROW OCCURS 3.
               10  CELL        PIC X(4) VALUE \"abcd\".
       01  I                   PIC 9 VALUE 2.
       01  OUT-4               PIC X(4).
       01  N2                  PIC 9(2).
";

#[test]
fn some_characters_of_an_item_are_an_item() {
    let body = "\
\x20          MOVE IO-STAT1 TO IO-STATUS-04(1:1).
           MOVE IO-STATUS TO IO-STATUS-04(3:2).
           DISPLAY IO-STATUS-04.
           DISPLAY NAME(1:3) \"|\" NAME(4:) \"|\" NAME(10:1) \"|\".
           DISPLAY NUM(2:3) \"|\" G(3:2) \"|\" CELL(I)(2:2) \"|\".
           DISPLAY G2 OF G(2:2) \"|\" G2 OF H(1:1) \"|\".
           MOVE \"12\" TO NAME(5:2).
           MOVE NAME(1:3) TO OUT-4.
           DISPLAY NAME \"|\" OUT-4 \"|\".
           MOVE NAME(5:2) TO N2.
           ADD 1 TO N2 ON SIZE ERROR CONTINUE END-ADD.
           DISPLAY N2.
           MOVE \"QQQQQQ\" TO CELL(3)(2:2).
           MOVE SPACES TO NAME(8:).
           DISPLAY CELL(3) \"|\" NAME \"|\".
           IF NAME(1:2) = \"AB\" DISPLAY \"STARTS AB\".
           IF NUM(1:3) IS NUMERIC DISPLAY \"NUMERIC\".
           IF NAME(5:2) > \"11\" AND NAME(1:1) NOT = SPACE
               DISPLAY \"GREATER\"
           END-IF.
           EVALUATE NAME(1:1)
               WHEN \"A\" DISPLAY \"IS A\"
               WHEN OTHER DISPLAY \"NOT A\"
           END-EVALUATE.
           MOVE NUM(5:2) TO NUM(1:2).
           DISPLAY NUM.
";
    let src = program(DATA, body);
    // Three ways: the translation in the interpreter and under GnuCOBOL,
    // and the source as it stands under GnuCOBOL.
    let r = common::differential_books("refmod", &src, &[], &[]);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "9092\nABC|DEFGHIJ|J|\n234|Z7|bc|\n89|h|\nABCD12GHIJ|ABC |\n13\naQQd|ABCD12G   |\nSTARTS AB\nNUMERIC\nGREATER\nIS A\n563456\n"
    );
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    for l in [
        "MOVE IO-STAT1 TO IO-STATUS-04(1:1).",
        "DISPLAY NAME(1:3) \"|\" NAME(4:) \"|\" NAME(10:1) \"|\".",
        "DISPLAY NUM(2:3) \"|\" G(3:2) \"|\" CELL(I)(2:2) \"|\".",
        "DISPLAY G2 OF G(2:2) \"|\" G2 OF H(1:1) \"|\".",
        "MOVE \"QQQQQQ\" TO CELL(3)(2:2).",
    ] {
        assert!(
            b.output.cobol.lines().any(|c| c.trim() == l),
            "{:?} is not in the translation:\n{}",
            l,
            b.output.cobol
        );
    }
}

#[test]
fn the_checks_see_which_characters_have_a_value() {
    let data =
        "       01  X                   PIC X(4).\n       01  Y                   PIC X(4).\n";
    let body = "\
\x20          MOVE \"AB\" TO X(1:2).
           DISPLAY X(1:2).
           DISPLAY X(2:1).
           DISPLAY X(3:2).
           DISPLAY X.
           MOVE \"CD\" TO X(3:).
           DISPLAY X.
           MOVE X TO Y(1:4).
           DISPLAY Y.
";
    let src = program(data, body);
    let neo5: Vec<u32> = findings(&src, "NEO5").iter().map(|d| d.line).collect();
    assert_eq!(
        neo5,
        [line_of(&src, "DISPLAY X(3:2)"), 13],
        "the third and fourth characters have no value until they are stored into"
    );
    assert!(findings(&src, "NEO5")[0]
        .msg
        .starts_with("X(3:2) is read here"));
    // The run is seen to read unset storage at those two lines and no other.
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    let run = cobol_neo::interp::run(&b.lowered, &common::workdir("refmod_unset"));
    assert_eq!(
        run.trace.uninitialised,
        [line_of(&src, "DISPLAY X(3:2)"), 13]
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).lines().last(),
        Some("ABCD")
    );
}

#[test]
fn characters_of_an_item_are_what_the_item_is_to_the_checks() {
    // Taken as characters, digits are not checked: NEO8, as for any
    // alphanumeric item moved to a numeric one.
    let data = "       01  TEXT-6 PIC X(6) VALUE \"12AB56\".\n       01  N PIC 9(2).\n";
    let src = program(data, "           MOVE TEXT-6(3:2) TO N.\n");
    let neo8 = findings(&src, "NEO8");
    assert_eq!(neo8.len(), 1, "{:#?}", neo8);
    assert!(neo8[0]
        .msg
        .starts_with("TEXT-6(3:2) (PIC X(2)) is moved to the numeric item N"));

    // Characters of an UNTRUSTED record are as validated as the record.
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. V IS NEO PROGRAM.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  IN-REC UNTRUSTED.
           05  CODE-6          PIC X(6).
           05  QTY             PIC 9(3).
       01  KIND                PIC X(2).
       01  HUNDREDS            PIC X.
       PROCEDURE DIVISION.
       MAIN-PARA.
           MOVE \"AB1234005\" TO IN-REC.
           MOVE CODE-6(1:2) TO KIND.
           VALIDATE IN-REC
               INVALID
                   DISPLAY \"BAD\"
               NOT INVALID
                   MOVE CODE-6(1:2) TO KIND
                   MOVE QTY(1:1) TO HUNDREDS
                   MOVE \"X\" TO QTY(1:1)
                   MOVE QTY(2:2) TO KIND
           END-VALIDATE.
           STOP RUN.
";
    let neo3: Vec<u32> = findings(src, "NEO3").iter().map(|d| d.line).collect();
    assert_eq!(
        neo3,
        [13, 21],
        "before VALIDATE, and after a store into the record has undone it"
    );
}

#[test]
fn what_cannot_be_taken_is_refused() {
    let data = "\
\x20      01  X                   PIC X(4) VALUE \"ABCD\".
       01  P                   PIC 9(4) COMP-3 VALUE 1.
       01  B                   PIC 9(4) BINARY VALUE 1.
       01  T.
           05  E               PIC X(2) OCCURS 3 VALUE \"ee\".
       01  K                   PIC 9 VALUE 1.
       01  FLAG                PIC X VALUE \"Y\".
           88  IS-SET          VALUE \"Y\".
";
    let cases: [(&str, &str, &str); 20] = [
        (
            "DISPLAY X(K * 2:2)",
            UNSUPPORTED,
            "a start or a length that is neither a whole number nor an item",
        ),
        (
            "DISPLAY X(1:K + K)",
            UNSUPPORTED,
            "a start or a length that is neither a whole number nor an item",
        ),
        (
            "DISPLAY X(1 + 1:2)",
            UNSUPPORTED,
            "a start or a length that is neither a whole number nor an item",
        ),
        (
            "DISPLAY X(FLAG:1)",
            SYNTAX,
            "FLAG in a reference modification must be a whole-number item",
        ),
        (
            "DISPLAY X(1:E(K))",
            SYNTAX,
            "E in a reference modification must be a whole-number item",
        ),
        ("DISPLAY X(K:5)", SYNTAX, "X(K:5) is outside X"),
        ("DISPLAY X(5:K)", SYNTAX, "X(5:K) is outside X"),
        (
            "ACCEPT X(1:K)",
            UNSUPPORTED,
            "ACCEPT of X(1:K), whose start or length is an item",
        ),
        (
            "INITIALIZE X(K:1)",
            UNSUPPORTED,
            "INITIALIZE of X(K:1), whose start or length is an item",
        ),
        (
            "CALL \"SUB\" USING X(1:K)",
            UNSUPPORTED,
            "passing to a called program of X(1:K)",
        ),
        ("MOVE X TO P(K:1)", SYNTAX, "P is not USAGE DISPLAY"),
        (
            "DISPLAY X(0:2)",
            SYNTAX,
            "X(0:2) is outside X, which has 4 characters",
        ),
        ("DISPLAY X(4:2)", SYNTAX, "X(4:2) is outside X"),
        ("DISPLAY X(5:)", SYNTAX, "X(5:) is outside X"),
        ("DISPLAY X(1:0)", SYNTAX, "X(1:0) is outside X"),
        ("DISPLAY P(1:2)", SYNTAX, "P is not USAGE DISPLAY"),
        ("DISPLAY B(1:1)", SYNTAX, "B is not USAGE DISPLAY"),
        ("DISPLAY E(K)(1:1)", UNSUPPORTED, "which has OCCURS itself"),
        (
            "IF IS-SET(1:1) DISPLAY X",
            SYNTAX,
            "IS-SET is a condition name",
        ),
        (
            "DISPLAY RETURN-CODE(1:1)",
            SYNTAX,
            "RETURN-CODE is not USAGE DISPLAY",
        ),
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

const ITEMS: &str = "\
\x20      01  TEXT-1              PIC X(10) VALUE \"ABCDEFGHIJ\".
       01  OUT-1               PIC X(10) VALUE SPACES.
       01  P1                  PIC 9(2) VALUE 3.
       01  LEN                 PIC 9(2) VALUE 4.
       01  G.
           05  T OCCURS 2 TIMES.
               10  E           PIC X(6).
       01  I                   PIC 9 VALUE 2.
";

#[test]
fn the_start_and_the_length_can_be_items() {
    let body = "\
\x20          MOVE TEXT-1(1:LEN) TO OUT-1.
           DISPLAY \"[\" OUT-1 \"]\".
           MOVE TEXT-1(P1:LEN) TO OUT-1.
           DISPLAY \"[\" OUT-1 \"]\".
           MOVE TEXT-1(P1:) TO OUT-1.
           DISPLAY \"[\" OUT-1 \"]\".
           MOVE TEXT-1(P1 + 1:LEN - 2) TO OUT-1.
           DISPLAY \"[\" OUT-1 \"]\".
           MOVE \"xy\" TO OUT-1(P1:2).
           MOVE \"0123456789\" TO OUT-1(8:LEN - 1).
           DISPLAY \"[\" OUT-1 \"]\".
           MOVE \"AAAAAABBBBBB\" TO G.
           MOVE \"zz\" TO E(I)(LEN:2).
           DISPLAY \"[\" G \"]\" E(1)(1:LEN) \"|\" E(I)(P1:LEN).
           IF TEXT-1(P1:LEN) = \"CDEF\" DISPLAY \"SAME\" END-IF.
           PERFORM VARYING P1 FROM 1 BY 3 UNTIL P1 > 10
               DISPLAY TEXT-1(P1:1) WITH NO ADVANCING
           END-PERFORM.
           DISPLAY \".\".
";
    let src = program(ITEMS, body);
    // Three ways: the translation in the interpreter and under GnuCOBOL,
    // and the source as it stands under GnuCOBOL.
    let r = common::differential_books("refmod_items", &src, &[], &[]);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "[ABCD      ]\n[CDEF      ]\n[CDEFGHIJ  ]\n[DE        ]\n[DExy   012]\n[AAAAAABBBzzB]AAAA|BzzB\nSAME\nADGJ.\n"
    );
    assert_eq!(r.code, 0);
    // Written as it was, behind the check of what the items hold.
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    for l in [
        "IF LEN < 1 OR LEN > 10",
        "MOVE TEXT-1(1:LEN) TO OUT-1.",
        "IF P1 < 1 OR P1 > 10",
        "IF LEN < 1 OR LEN + P1 > 11",
        "IF LEN - 2 < 1 OR LEN - 2 + P1 > 10",
        "MOVE TEXT-1(P1 + 1:LEN - 2) TO OUT-1.",
        "IF P1 < 1 OR P1 > 9",
        "IF LEN - 1 < 1 OR LEN - 1 > 3",
        "MOVE \"zz\" TO E(I)(LEN:2).",
    ] {
        assert!(
            b.output.cobol.lines().any(|c| c.trim() == l),
            "{:?} is not in the translation:\n{}",
            l,
            b.output.cobol
        );
    }
    // The loop keeps its counter within the item: no check is needed.
    assert!(
        !b.output.cobol.contains("IF P1 < 1 OR P1 > 10\n               DISPLAY \"COBOL-NEO: start P1 is outside 1 to 10 of TEXT-1 (source line 24)"),
        "{}",
        b.output.cobol
    );
    let notes: Vec<u32> = b
        .diags
        .iter()
        .filter(|d| d.code == "NEO7")
        .map(|d| d.line)
        .collect();
    assert!(!notes.contains(&line_of(&src, "DISPLAY TEXT-1(P1:1)")));
    assert!(notes.contains(&line_of(&src, "MOVE TEXT-1(1:LEN) TO OUT-1")));
    assert!(b.diags.iter().all(|d| d.sev == Sev::Note), "{:#?}", b.diags);
}

#[test]
fn a_start_or_a_length_outside_the_item_stops_the_run() {
    for (set, shown) in [
        (
            "MOVE 9 TO LEN",
            "COBOL-NEO: length LEN from P1 is outside the 10 characters of TEXT-1 (source line 16)\n",
        ),
        (
            "MOVE 0 TO LEN",
            "COBOL-NEO: length LEN from P1 is outside the 10 characters of TEXT-1 (source line 16)\n",
        ),
        (
            "MOVE 11 TO P1",
            "COBOL-NEO: start P1 is outside 1 to 10 of TEXT-1 (source line 16)\n",
        ),
        (
            "MOVE 0 TO P1",
            "COBOL-NEO: start P1 is outside 1 to 10 of TEXT-1 (source line 16)\n",
        ),
    ] {
        // The value comes by a way the checks do not follow, so that
        // they generate the check and do not report the statement.
        let body = format!(
            "           IF OUT-1 = SPACES {} END-IF.\n           MOVE TEXT-1(P1:LEN) TO OUT-1.\n           DISPLAY \"NOT REACHED\".\n",
            set
        );
        let src = program(ITEMS, &body);
        let r = common::differential(&format!("refmod_stop_{}", set.len()), &src, &[]);
        assert_eq!(String::from_utf8_lossy(&r.stdout), shown, "{}", set);
        assert_eq!(r.code, 16);
    }
    // Where it is known to lie outside, that is a finding (and at warn
    // the program is translated with the check all the same).
    let body = "\
\x20          MOVE 3 TO P1.
           MOVE 9 TO LEN.
           MOVE TEXT-1(P1:LEN) TO OUT-1.
";
    let src = program(ITEMS, body);
    let d = findings(&src, "NEO7");
    assert_eq!(d.len(), 1, "{:#?}", d);
    assert_eq!(d[0].line, line_of(&src, "MOVE TEXT-1(P1:LEN) TO OUT-1"));
    assert_eq!(
        d[0].msg,
        "TEXT-1(P1:LEN) is always outside TEXT-1, which has 10 characters"
    );
    let r = common::differential("refmod_stop_known", &src, &[]);
    assert_eq!(r.code, 16);
    // And where no check can be put before the statement.
    let body = "\
\x20          IF OUT-1 = SPACES AND TEXT-1(P1:LEN) = \"CDEF\"
               DISPLAY \"SAME\"
           END-IF.
";
    let src = program(ITEMS, body);
    let d = findings(&src, "NEO7");
    assert_eq!(d.len(), 1, "{:#?}", d);
    assert!(
        d[0].msg.contains("and no check can be generated here"),
        "{}",
        d[0].msg
    );
}

#[test]
fn the_checks_follow_what_such_characters_can_be() {
    let data = "\
\x20      01  X                   PIC X(6).
       01  Y                   PIC X(6) VALUE \"abcdef\".
       01  L                   PIC 9 VALUE 2.
       01  U                   PIC 9.
       01  N                   PIC 9(4) VALUE 2.
       01  TB.
           05  EL              PIC X OCCURS 3 VALUE \"e\".
";
    // Stored with a length of 2 or 3: the first two characters are set
    // whichever it is, the third may not be.
    let body = "\
\x20          MOVE 2 TO L.
           IF Y = SPACES MOVE 3 TO L END-IF.
           MOVE Y TO X(1:L).
           DISPLAY X(1:2).
           DISPLAY X(1:3).
           DISPLAY X(1:L).
           DISPLAY Y(1:U).
           MOVE \"9\" TO N(L:1).
           DISPLAY EL(N).
";
    let src = program(data, body);
    let neo5: Vec<(u32, String)> = findings(&src, "NEO5")
        .iter()
        .map(|d| {
            (
                d.line,
                d.msg.split(" is read here").next().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        neo5,
        [
            (line_of(&src, "DISPLAY X(1:3)"), "X(1:3)".to_string()),
            (line_of(&src, "DISPLAY X(1:L)"), "X(1:L)".to_string()),
            // The item that says how many is read too.
            (line_of(&src, "DISPLAY Y(1:U)"), "U".to_string()),
        ]
    );
    // And a run in which the length is 2 reads the third character at
    // neither line, since it takes two; the checks speak for the run in
    // which it is 3.
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    let run = cobol_neo::interp::run(&b.lowered, &common::workdir("refmod_items_unset"));
    assert_eq!(
        run.trace.uninitialised,
        [
            line_of(&src, "DISPLAY X(1:3)"),
            line_of(&src, "DISPLAY Y(1:U)")
        ]
    );
    // What was known of an item is known no longer once some of its
    // characters are stored into: N was 2, and is now a subscript that
    // needs its check.
    let notes: Vec<u32> = b
        .diags
        .iter()
        .filter(|d| d.code == "NEO7" && d.msg.starts_with("subscript N"))
        .map(|d| d.line)
        .collect();
    assert_eq!(notes, [line_of(&src, "DISPLAY EL(N)")]);
}
