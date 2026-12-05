// SPDX-License-Identifier: AGPL-3.0-only
//! Numeric-edited items: a number moved into one is written out by its
//! PICTURE, with zeros suppressed, a sign, a currency symbol and commas
//! put in. The examples are those of the Language Reference.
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
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. EDITED.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n{}       PROCEDURE DIVISION.\n       MAIN-PARA.\n{}           STOP RUN.\n",
        data, body
    )
}

/// The tables of the Language Reference under "PICTURE clause editing":
/// the PICTURE, the value of the data, the edited result.
const EXAMPLES: [(&str, &str, &str); 30] = [
    // Simple insertion editing.
    ("99,B999,B000", "1234", "01, 234, 000"),
    ("99,999", "12345", "12,345"),
    // Special insertion editing.
    ("999.99", "1.234", "001.23"),
    ("999.99", "12.34", "012.34"),
    ("999.99", "123.45", "123.45"),
    ("999.99", "1234.5", "234.50"),
    // Fixed insertion editing.
    ("999.99+", "+6555.556", "555.55+"),
    ("+9999.99", "-6555.555", "-6555.55"),
    ("9999.99", "+1234.56", "1234.56"),
    ("$999.99", "-123.45", "$123.45"),
    ("-$999.99", "-123.456", "-$123.45"),
    ("-$999.99", "+123.456", " $123.45"),
    ("$9999.99CR", "+123.45", "$0123.45  "),
    ("$9999.99CR", "-123.45", "$0123.45CR"),
    // Floating insertion editing.
    ("$$$$.99", "0.123", "   $.12"),
    ("$$$9.99", "0.12", "  $0.12"),
    ("$,$$$,999.99", "-1234.56", "   $1,234.56"),
    ("+,+++,999.99", "-123456.789", " -123,456.78"),
    ("$$,$$$,$$$.99CR", "-1234567", "$1,234,567.00CR"),
    ("++,+++,+++.+++", "0", "              "),
    // Zero suppression and replacement editing.
    ("****.**", "0", "****.**"),
    ("ZZZZ.ZZ", "0", "       "),
    ("ZZZZ.99", "0", "    .00"),
    ("****.99", "0", "****.00"),
    ("ZZ99.99", "0", "  00.00"),
    ("Z,ZZZ.ZZ+", "+123.456", "  123.45+"),
    ("*,***.**+", "-123.45", "**123.45-"),
    ("**,***,***.**+", "+12345678.9", "12,345,678.90+"),
    ("$Z,ZZZ,ZZZ.ZZCR", "+12345.67", "$   12,345.67  "),
    ("$B*,***,***.**BBDB", "-12345.67", "$ ***12,345.67  DB"),
];

/// A program that moves each value into an item of its PICTURE and
/// displays the item, and what the Language Reference has it display.
fn examples(of: &[(&str, &str, &str)]) -> (String, String) {
    let mut data = String::new();
    let mut body = String::new();
    for (n, (pic, value, _)) in of.iter().enumerate() {
        data.push_str(&format!("       01  E{} PIC {}.\n", n, pic));
        body.push_str(&format!(
            "           MOVE {} TO E{}.\n           DISPLAY \"[\" E{} \"]\".\n",
            value, n, n
        ));
    }
    let want: String = of
        .iter()
        .map(|(_, _, result)| format!("[{}]\n", result))
        .collect();
    (program(&data, &body), want)
}

#[test]
fn a_move_writes_the_number_as_the_language_reference_shows() {
    // All thirty, in the reference interpreter.
    let (src, want) = examples(&EXAMPLES);
    let built = build(&src, "edited_examples.cbl", Level::Warn).expect("translated");
    let dir = common::workdir("edited_examples_all");
    let run = cobol_neo::interp::run(&built.lowered, &dir);
    assert!(run.error.is_none(), "{:?}", run.error);
    assert_eq!(String::from_utf8_lossy(&run.stdout), want);
    // And under GnuCOBOL, but for the PICTURE that begins with a sign and
    // has the currency symbol next, which GnuCOBOL 3.2 writes otherwise
    // (see tests/gnucobol_differences.rs): twenty-eight.
    let agreed: Vec<(&str, &str, &str)> = EXAMPLES
        .iter()
        .copied()
        .filter(|(pic, _, _)| !pic.starts_with("-$"))
        .collect();
    assert_eq!(agreed.len(), 28);
    let (src, want) = examples(&agreed);
    let r = common::differential("edited_examples", &src, &[]);
    assert_eq!(String::from_utf8_lossy(&r.stdout), want);
}

const DATA: &str = "\
\x20      01  AMT                 PIC S9(9)V99 VALUE 0.
       01  SMALL               PIC S9(3)V9 COMP-3 VALUE -12.5.
       01  COUNT-B             PIC 9(4) BINARY VALUE 1234.
       01  LINE-1.
           05  FILLER          PIC X(4) VALUE \"AMT \".
           05  L-AMT           PIC -ZZZ,ZZZ,ZZZ.ZZ.
           05  FILLER          PIC X VALUE \"|\".
           05  L-TOT           PIC +ZZZ,ZZZ,ZZZ.ZZ.
           05  FILLER          PIC X VALUE \"|\".
       01  E1                  PIC ZZZ9.
       01  E2                  PIC $$$,$$9.99.
       01  E3                  PIC ***,**9.99CR.
       01  E4                  PIC 99/99/9999.
       01  E5                  PIC ---,--9.
       01  E6                  PIC 9(3).99.
       01  E7                  PIC ZZZ VALUE \"abc\".
       01  E8                  PIC +++9.9.
       01  E9                  PIC $ZZ9.99DB.
       01  T.
           05  CELL            PIC Z9 OCCURS 3.
       01  I                   PIC 9 VALUE 2.
       01  W                   PIC X(12).
       01  OUT                 PIC X(20).
";

const WAYS: &str = "\
\x20          MOVE AMT TO L-AMT L-TOT.
           DISPLAY \"[\" LINE-1 \"]\".
           MOVE 1234567.89 TO AMT.
           MOVE AMT TO L-AMT L-TOT.
           DISPLAY \"[\" LINE-1 \"]\".
           MOVE -0.05 TO AMT.
           MOVE AMT TO L-AMT L-TOT.
           DISPLAY \"[\" LINE-1 \"]\".
           MOVE -999999999.99 TO AMT.
           MOVE AMT TO L-AMT L-TOT.
           DISPLAY \"[\" LINE-1 \"]\".
           DISPLAY \"E7 AS GIVEN [\" E7 \"]\".
           MOVE 42 TO E1 E2 E3 E5 E8 E9.
           DISPLAY \"[\" E1 \"][\" E2 \"][\" E3 \"][\" E5 \"][\" E8 \"][\" E9 \"]\".
           MOVE SMALL TO E1 TRUNCATED E2 TRUNCATED E3 E5 TRUNCATED
               E6 TRUNCATED E8 E9.
           DISPLAY \"[\" E1 \"][\" E2 \"][\" E3 \"][\" E5 \"][\" E6 \"][\" E8 \"][\"
               E9 \"]\".
           MOVE ZERO TO E1 E2 E3 E5 E6 E7 E8 E9.
           DISPLAY \"[\" E1 \"][\" E2 \"][\" E3 \"][\" E5 \"][\" E6 \"][\" E7 \"][\"
               E8 \"][\" E9 \"]\".
           MOVE COUNT-B TO E1 E2.
           DISPLAY \"FROM BINARY [\" E1 \"][\" E2 \"]\".
           MOVE 12052026 TO E4.
           DISPLAY \"[\" E4 \"]\".
           MOVE 123456 TO E1 TRUNCATED.
           DISPLAY \"CUT [\" E1 \"]\".
           MOVE E2 TO W.
           DISPLAY \"AS CHARACTERS [\" W \"]\".
           IF E4 = \"12/05/2026\" DISPLAY \"COMPARED AS CHARACTERS\".
           DISPLAY \"A PART [\" E4(7:4) \"]\".
           MOVE ALL \"*\" TO OUT.
           STRING \"on \" E4 DELIMITED BY SIZE INTO OUT.
           DISPLAY \"STRUNG [\" OUT \"]\".
           MOVE 7 TO CELL(1) CELL(I).
           MOVE 42 TO CELL(3).
           DISPLAY \"IN A TABLE [\" T \"]\".
           MOVE SPACES TO LINE-1.
           DISPLAY \"THE GROUP BLANKED [\" LINE-1 \"]\".
           INITIALIZE LINE-1 E1 E6.
           DISPLAY \"INITIALIZE [\" LINE-1 \"][\" E1 \"][\" E6 \"]\".
";

#[test]
fn every_way_an_edited_item_is_used_runs_the_same() {
    let src = program(DATA, WAYS);
    let r = common::differential("edited_ways", &src, &[]);
    // A zero is no number where every position is a Z; a VALUE is put in
    // as it stands, unedited; INITIALIZE moves ZERO, and leaves FILLER.
    let want = "\
[AMT                |               |]
[AMT    1,234,567.89|+  1,234,567.89|]
[AMT -           .05|-           .05|]
[AMT -999,999,999.99|-999,999,999.99|]
E7 AS GIVEN [abc]
[  42][    $42.00][*****42.00  ][     42][ +42.0][$ 42.00  ]
[  12][    $12.50][*****12.50CR][    -12][012.50][ -12.5][$ 12.50DB]
[   0][     $0.00][******0.00  ][      0][000.00][   ][  +0.0][$  0.00  ]
FROM BINARY [1234][ $1,234.00]
[12/05/2026]
CUT [3456]
AS CHARACTERS [ $1,234.00  ]
COMPARED AS CHARACTERS
A PART [2026]
STRUNG [on 12/05/2026*******]
IN A TABLE [ 7 742]
THE GROUP BLANKED [                                    ]
INITIALIZE [                                    ][   0][000.00]
";
    assert_eq!(String::from_utf8_lossy(&r.stdout), want);
}

#[test]
fn what_the_picture_has_no_place_for_is_reported() {
    let body = "\
\x20          MOVE AMT TO L-AMT.
           MOVE AMT TO E1.
           MOVE AMT TO E1 TRUNCATED.
           MOVE SMALL TO E5.
           MOVE SMALL TO E8.
           MOVE COUNT-B TO E6.
           MOVE COUNT-B TO E1.
           MOVE 12345 TO E1.
           MOVE -1 TO E6.
";
    let src = program(DATA, body);
    let at = |needle: &str| line_of(&src, needle);
    let neo1: Vec<(u32, String)> = findings(&src, "NEO1")
        .iter()
        .map(|d| {
            let what = if d.msg.contains("fraction") {
                "fraction"
            } else if d.msg.contains("integer digit") {
                "digits"
            } else if d.msg.contains("shows no sign") {
                "sign"
            } else {
                "?"
            };
            (d.line, what.to_string())
        })
        .collect();
    // S9(9)V99 into -ZZZ,ZZZ,ZZZ.ZZ fits. Into ZZZ9 it loses its sign,
    // its fraction and digits; TRUNCATED says that is meant. A PICTURE
    // with a sign keeps it, one without shows none.
    let mut want = vec![
        (at("MOVE AMT TO E1."), "digits".to_string()),
        (at("MOVE AMT TO E1."), "fraction".to_string()),
        (at("MOVE AMT TO E1."), "sign".to_string()),
        (at("MOVE SMALL TO E5."), "fraction".to_string()),
        (at("MOVE COUNT-B TO E6."), "digits".to_string()),
        (at("MOVE 12345 TO E1."), "digits".to_string()),
        (at("MOVE -1 TO E6."), "sign".to_string()),
    ];
    let mut got = neo1.clone();
    got.sort();
    want.sort();
    assert_eq!(got, want);
    let d = findings(&src, "NEO1")
        .into_iter()
        .find(|d| d.line == at("MOVE -1 TO E6."))
        .unwrap();
    assert!(
        d.msg.contains("E6 (PIC 9(3).99) shows no sign") && d.fix.contains("+, -, CR or DB"),
        "{:?}",
        d
    );
    // What a run drops, the check had reported.
    let built = build(&src, "edited_lost.cbl", Level::Warn).expect("translated");
    let dir = common::workdir("edited_lost");
    let run = cobol_neo::interp::run(&built.lowered, &dir);
    assert!(run.error.is_none(), "{:?}", run.error);
    let reported: Vec<u32> = neo1.iter().map(|n| n.0).collect();
    assert!(!run.trace.truncations.is_empty());
    assert!(
        run.trace.truncations.iter().all(|l| reported.contains(l)),
        "{:?} {:?}",
        run.trace.truncations,
        reported
    );
}

#[test]
fn an_edited_item_has_a_value_once_something_is_moved_into_it() {
    let body = "\
\x20          DISPLAY E1.
           DISPLAY LINE-1.
           MOVE 5 TO L-AMT.
           DISPLAY LINE-1.
           MOVE 5 TO L-TOT.
           DISPLAY LINE-1.
           DISPLAY E7.
           INITIALIZE E6.
           DISPLAY E6.
";
    let src = program(DATA, body);
    let neo5: Vec<u32> = findings(&src, "NEO5").iter().map(|d| d.line).collect();
    // E7 has a VALUE; the group has one only when both its edited items
    // have been moved into.
    assert_eq!(
        neo5,
        [
            line_of(&src, "DISPLAY E1."),
            line_of(&src, "DISPLAY LINE-1."),
            line_of(&src, "MOVE 5 TO L-AMT.") + 1,
        ]
    );
}

#[test]
fn what_is_not_read_of_edited_items_is_refused() {
    let data = "\
\x20      01  E                   PIC ZZ9.
       01  N                   PIC 9(3) VALUE 7.
       01  X                   PIC X(3) VALUE \"abc\".
       01  G.
           05  GE              PIC Z9.
";
    let entries: [(&str, &str, &str); 9] = [
        ("01  A PIC ZZ9 COMP-3.", SYNTAX, "can only be USAGE DISPLAY"),
        ("01  A PIC ZZ9 VALUE 5.", SYNTAX, "does not fit its PICTURE"),
        ("01  A PIC ZZ*.", SYNTAX, "Z and * cannot both be written"),
        ("01  A PIC 9Z.", SYNTAX, "cannot follow a 9"),
        ("01  A PIC +99-.", SYNTAX, "only one of + - CR and DB"),
        ("01  A PIC ZZV99.", UNSUPPORTED, "V with symbols of editing"),
        (
            "01  A PIC X(5)BX(2).",
            UNSUPPORTED,
            "an alphanumeric-edited item",
        ),
        ("01  A PIC Z(19).", SYNTAX, "more than 18 digits"),
        ("01  A PIC ZZ9 BLANK WHEN ZERO.", UNSUPPORTED, "BLANK"),
    ];
    for (entry, code, what) in entries {
        let src = program(&format!("{}       {}\n", data, entry), "");
        let d = check_source(&src, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} was read", entry));
        assert_eq!(d.code, code, "{}: {}", entry, d.msg);
        assert!(d.msg.contains(what), "{}: {}", entry, d.msg);
    }
    let statements: [(&str, &str, &str); 14] = [
        // "Alphabetic and SPACE sending item ... Numeric-edited: No".
        (
            "MOVE SPACES TO E",
            SYNTAX,
            "SPACE cannot be moved to a numeric-edited item",
        ),
        (
            "MOVE X TO E",
            UNSUPPORTED,
            "MOVE of what is not a number to the numeric-edited item E",
        ),
        (
            "MOVE \"12\" TO E",
            UNSUPPORTED,
            "MOVE of what is not a number to the numeric-edited item E",
        ),
        (
            "MOVE HIGH-VALUES TO E",
            UNSUPPORTED,
            "MOVE of what is not a number to the numeric-edited item E",
        ),
        (
            "MOVE GE TO E",
            UNSUPPORTED,
            "MOVE of what is not a number to the numeric-edited item E",
        ),
        (
            "MOVE E TO N",
            UNSUPPORTED,
            "MOVE of a numeric-edited item to the numeric item N (de-editing)",
        ),
        (
            "COMPUTE E = N + 1",
            UNSUPPORTED,
            "an arithmetic result into the numeric-edited item E",
        ),
        (
            "ADD 1 TO N GIVING E",
            UNSUPPORTED,
            "an arithmetic result into the numeric-edited item E",
        ),
        ("ADD E TO N", SYNTAX, "must be numeric"),
        ("COMPUTE N = E + 1", SYNTAX, "must be numeric"),
        (
            "ACCEPT E",
            UNSUPPORTED,
            "ACCEPT of the numeric-edited item E",
        ),
        (
            "STRING X DELIMITED BY SIZE INTO E",
            SYNTAX,
            "the receiver cannot be a numeric-edited item",
        ),
        ("MOVE X TO X(E:1)", SYNTAX, "must be a whole-number item"),
        ("PERFORM E TIMES CONTINUE END-PERFORM", SYNTAX, "numeric"),
    ];
    for (stmt, code, what) in statements {
        let src = program(data, &format!("           {}.\n", stmt));
        let d = check_source(&src, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} was read", stmt));
        assert_eq!(d.code, code, "{}: {}", stmt, d.msg);
        assert!(d.msg.contains(what), "{}: {}", stmt, d.msg);
    }
}
