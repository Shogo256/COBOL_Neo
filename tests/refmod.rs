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
    let cases: [(&str, &str, &str); 12] = [
        (
            "DISPLAY X(K:2)",
            UNSUPPORTED,
            "a start or a length that is not a whole number",
        ),
        (
            "DISPLAY X(1:K)",
            UNSUPPORTED,
            "a start or a length that is not a whole number",
        ),
        (
            "DISPLAY X(1 + 1:2)",
            UNSUPPORTED,
            "a start or a length that is not a whole number",
        ),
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
