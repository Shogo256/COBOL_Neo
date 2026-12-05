// SPDX-License-Identifier: AGPL-3.0-only
//! ACCEPT: the date and the time, as numbers of so many digits moved as
//! MOVE moves them; and a line of the system input, moved as characters.
mod common;

use cobol_neo::diag::{Diag, Level, Sev, UNSUPPORTED};
use cobol_neo::interp::Now;
use cobol_neo::{build, check_source};
use common::Outside;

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
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. ACC.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n{}       PROCEDURE DIVISION.\n       MAIN-PARA.\n{}           STOP RUN.\n",
        data, body
    )
}

fn at(year: u32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> Now {
    Now {
        year,
        month,
        day,
        hour,
        minute,
        second,
        hundredths: 0,
    }
}

const DATA: &str = "\
\x20      01  D6                  PIC 9(6).
       01  D8                  PIC 9(8).
       01  J5                  PIC 9(5).
       01  J7                  PIC 9(7).
       01  W1                  PIC 9.
       01  T8                  PIC 9(8).
       01  X8                  PIC X(8).
       01  X4                  PIC X(4).
       01  X12                 PIC X(12).
       01  N4                  PIC 9(4).
       01  S5                  PIC S9(3)V99 COMP-3.
       01  B9                  PIC 9(9) BINARY.
";

const DATES: &str = "\
\x20          ACCEPT D6 FROM DATE.
           ACCEPT D8 FROM DATE YYYYMMDD.
           ACCEPT J5 FROM DAY.
           ACCEPT J7 FROM DAY YYYYDDD.
           ACCEPT W1 FROM DAY-OF-WEEK.
           ACCEPT T8 FROM TIME.
           DISPLAY D6 \" \" D8 \" \" J5 \" \" J7 \" \" W1 \" \" T8.
           ACCEPT X8 FROM DATE.
           ACCEPT X4 FROM DATE YYYYMMDD.
           ACCEPT X12 FROM TIME.
           ACCEPT N4 FROM DATE YYYYMMDD.
           ACCEPT S5 FROM TIME.
           ACCEPT B9 FROM DAY YYYYDDD.
           DISPLAY X8 \"|\" X4 \"|\" X12 \"|\" N4 \"|\" S5 \"|\" B9 \"|\".
";

#[test]
fn the_date_and_the_time_are_moved_as_numbers() {
    let src = program(DATA, DATES);
    // A Saturday; the day a leap year adds; the last second of a year;
    // the first day of a century; a Sunday in the first days of a year.
    let cases = [
        (
            at(2026, 12, 5, 13, 37, 42),
            "261205 20261205 26339 2026339 6 13374200\n261205  |2026|13374200    |1205|+200.00|002026339|\n",
        ),
        (
            at(2024, 2, 29, 0, 0, 7),
            "240229 20240229 24060 2024060 4 00000700\n240229  |2024|00000700    |0229|+700.00|002024060|\n",
        ),
        (
            at(2023, 12, 31, 23, 59, 59),
            "231231 20231231 23365 2023365 7 23595900\n231231  |2023|23595900    |1231|+900.00|002023365|\n",
        ),
        (
            at(2000, 1, 1, 9, 5, 0),
            "000101 20000101 00001 2000001 6 09050000\n000101  |2000|09050000    |0101|+000.00|002000001|\n",
        ),
        (
            at(2027, 1, 3, 12, 0, 0),
            "270103 20270103 27003 2027003 7 12000000\n270103  |2027|12000000    |0103|+000.00|002027003|\n",
        ),
    ];
    for (k, (now, shown)) in cases.iter().enumerate() {
        let outside = Outside {
            now: Some(*now),
            input: Vec::new(),
        };
        let r = common::differential_outside(&format!("accept_date_{}", k), &src, &outside);
        assert_eq!(String::from_utf8_lossy(&r.stdout), *shown, "{:?}", now);
    }
    // The digits that do not fit are dropped, and NEO1 says so.
    let neo1 = findings(&src, "NEO1");
    let lines: Vec<u32> = neo1.iter().map(|d| d.line).collect();
    assert_eq!(
        lines,
        [
            line_of(&src, "ACCEPT N4 FROM DATE YYYYMMDD"),
            line_of(&src, "ACCEPT S5 FROM TIME"),
        ]
    );
    assert!(
        neo1[0].msg.starts_with(
            "ACCEPT ... FROM DATE YYYYMMDD gives 8 digits, but N4 (PIC 9(4)) holds 4 integer digits"
        ),
        "{}",
        neo1[0].msg
    );
    // And the run is seen to drop them there.
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    let world = Outside {
        now: Some(at(2026, 12, 5, 13, 37, 42)),
        input: Vec::new(),
    }
    .world();
    let run = cobol_neo::interp::run_in(
        &b.lowered,
        &[],
        &common::workdir("accept_trace"),
        cobol_neo::interp::MAX_STEPS,
        &world,
    );
    assert_eq!(run.trace.truncations, lines);
    assert!(
        run.trace.uninitialised.is_empty(),
        "ACCEPT gives its item a value"
    );
}

#[test]
fn without_a_date_given_the_clock_is_read() {
    // Not the same instant in the interpreter and under GnuCOBOL, so only
    // the shape is looked at: eight digits of a date in this century.
    let src = program(
        DATA,
        "           ACCEPT D8 FROM DATE YYYYMMDD.\n           DISPLAY D8.\n",
    );
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    let run = cobol_neo::interp::run(&b.lowered, &common::workdir("accept_clock"));
    let out = String::from_utf8_lossy(&run.stdout).into_owned();
    let d = out.trim();
    assert_eq!(d.len(), 8, "{}", out);
    let (y, m, day): (u32, u32, u32) = (
        d[..4].parse().unwrap(),
        d[4..6].parse().unwrap(),
        d[6..].parse().unwrap(),
    );
    assert!((2026..2100).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&day));
}

#[test]
fn a_line_of_the_input_is_moved_as_characters() {
    let data = "\
\x20      01  LINE-1              PIC X(10) VALUE \"UNCHANGED!\".
       01  LINE-2              PIC X(5) VALUE \"?????\".
       01  G.
           05  GA              PIC X(3) VALUE \"aaa\".
           05  GN              PIC 9(3) VALUE 111.
       01  LINE-3              PIC X(10) VALUE \"UNCHANGED!\".
       01  LINE-4              PIC X(10) VALUE \"UNCHANGED!\".
";
    let body = "\
\x20          ACCEPT LINE-1.
           ACCEPT LINE-2 FROM SYSIN.
           ACCEPT G.
           ACCEPT LINE-3.
           ACCEPT LINE-4.
           DISPLAY LINE-1 \"|\" LINE-2 \"|\" GA \"|\" G \"|\" LINE-3 \"|\"
               LINE-4 \"|\".
";
    let src = program(data, body);
    // A line as it is, cut or filled out with spaces; an empty line; and
    // past the end of the input, spaces (as GnuCOBOL gives; the Language
    // Reference leaves the item as it was).
    for (k, (input, shown)) in [
        (
            "first line\nlonger than five\nXY7\n\n",
            "first line|longe|XY7|XY7   |          |          |\n",
        ),
        ("", "          |     |   |      |          |          |\n"),
        (
            "only one",
            "only one  |     |   |      |          |          |\n",
        ),
        (
            "a\r\nb\r\n",
            "a\r        |b\r   |   |      |          |          |\n",
        ),
    ]
    .iter()
    .enumerate()
    {
        let outside = Outside {
            now: None,
            input: input.as_bytes().to_vec(),
        };
        let r = common::differential_outside(&format!("accept_input_{}", k), &src, &outside);
        assert_eq!(String::from_utf8_lossy(&r.stdout), *shown, "{:?}", input);
    }
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    for l in [
        "           ACCEPT LINE-1.",
        "           ACCEPT LINE-2 FROM SYSIN.",
    ] {
        assert!(b.output.cobol.lines().any(|c| c == l), "{}", b.output.cobol);
    }
}

#[test]
fn what_is_accepted_into_an_untrusted_record_is_not_validated() {
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. V IS NEO PROGRAM.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  CARD UNTRUSTED.
           05  QTY             PIC 9(3).
           05  FILLER          PIC X(77).
       01  TOTAL               PIC 9(4) VALUE 0.
       PROCEDURE DIVISION.
       MAIN-PARA.
           ACCEPT CARD.
           ADD QTY TO TOTAL.
           VALIDATE CARD
               INVALID
                   DISPLAY \"NOT A NUMBER\"
               NOT INVALID
                   ADD QTY TO TOTAL
                   ACCEPT CARD
                   ADD QTY TO TOTAL
           END-VALIDATE.
           DISPLAY TOTAL.
           STOP RUN.
";
    let neo3: Vec<u32> = findings(src, "NEO3").iter().map(|d| d.line).collect();
    assert_eq!(neo3, [12, 19], "before VALIDATE, and after the next ACCEPT");
    assert!(
        findings(src, "NEO5").is_empty(),
        "ACCEPT gives the record a value"
    );
}

#[test]
fn what_accept_cannot_take_is_refused() {
    let data = "       01  X PIC X(8).\n       01  N PIC 9(4).\n";
    for (stmt, what) in [
        (
            "ACCEPT N",
            "ACCEPT of the numeric item N from the system input",
        ),
        (
            "ACCEPT N FROM SYSIN",
            "ACCEPT of the numeric item N from the system input",
        ),
        ("ACCEPT X FROM CONSOLE", "ACCEPT ... FROM CONSOLE"),
        (
            "ACCEPT X FROM ENVIRONMENT-NAME",
            "ACCEPT ... FROM ENVIRONMENT-NAME",
        ),
        ("ACCEPT X ON EXCEPTION CONTINUE", "ACCEPT ... ON"),
        (
            "ACCEPT RETURN-CODE FROM DAY-OF-WEEK",
            "ACCEPT of RETURN-CODE",
        ),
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

#[test]
fn the_current_date_function_is_moved_as_21_characters() {
    let data = "\
\x20      01  TS.
           05  T-DATE          PIC 9(8).
           05  T-TIME          PIC X(8).
           05  T-OFF           PIC X(5).
       01  X4                  PIC X(4).
       01  X30                 PIC X(30) VALUE ALL \"*\".
       01  N8                  PIC 9(8).
       01  N4                  PIC 9(4).
       01  ZONE                PIC X(5).
";
    let body = "\
\x20          MOVE FUNCTION CURRENT-DATE TO TS.
           DISPLAY \"[\" T-DATE \"][\" T-TIME \"][\" T-OFF \"]\".
           MOVE FUNCTION CURRENT-DATE TO X4 X30.
           DISPLAY \"[\" X4 \"][\" X30 \"]\".
           MOVE FUNCTION CURRENT-DATE (1:8) TO N8.
           MOVE FUNCTION CURRENT-DATE (9:4) TO N4.
           MOVE FUNCTION CURRENT-DATE (17:) TO ZONE.
           DISPLAY \"[\" N8 \"][\" N4 \"][\" ZONE \"]\".
";
    let src = program(data, body);
    let cases = [
        (
            at(2026, 12, 5, 13, 37, 42),
            "[20261205][13374200][+0000]\n[2026][2026120513374200+0000         ]\n[20261205][1337][+0000]\n",
        ),
        (
            at(2024, 2, 29, 0, 0, 7),
            "[20240229][00000700][+0000]\n[2024][2024022900000700+0000         ]\n[20240229][0000][+0000]\n",
        ),
        (
            at(1999, 12, 31, 23, 59, 59),
            "[19991231][23595900][+0000]\n[1999][1999123123595900+0000         ]\n[19991231][2359][+0000]\n",
        ),
    ];
    for (k, (now, shown)) in cases.iter().enumerate() {
        let outside = Outside {
            now: Some(*now),
            input: Vec::new(),
        };
        let r = common::differential_outside(&format!("current_date_{}", k), &src, &outside);
        assert_eq!(String::from_utf8_lossy(&r.stdout), *shown, "{:?}", now);
    }
    // The first 16 characters are digits, and may go to a number; the
    // five that say how far from Greenwich start with a sign.
    assert!(findings(&src, "NEO8").is_empty());
    assert!(
        findings(&src, "NEO5").is_empty(),
        "what it is moved to is set"
    );
    let signed = src.replace("(9:4) TO N4", "(14:4) TO N4");
    let neo8 = findings(&signed, "NEO8");
    assert_eq!(neo8.len(), 1, "{:#?}", neo8);
    assert_eq!(neo8[0].line, line_of(&signed, "(14:4) TO N4"));
    // Without a date given, the clock: a date of this century.
    let b = build(&src, "t.cbl", Level::Warn).unwrap();
    let run = cobol_neo::interp::run(&b.lowered, &common::workdir("current_date_clock"));
    let out = String::from_utf8_lossy(&run.stdout).into_owned();
    assert!(out.starts_with("[20"), "{}", out);
    assert!(out.ends_with("[+0000]\n"), "{}", out);
    // The function stands only where a MOVE takes its characters from,
    // and no other function is read.
    for (stmt, what) in [
        ("DISPLAY FUNCTION CURRENT-DATE", "intrinsic functions"),
        ("MOVE X4 TO FUNCTION CURRENT-DATE", "intrinsic functions"),
        (
            "IF FUNCTION CURRENT-DATE = X30 CONTINUE END-IF",
            "intrinsic functions",
        ),
        ("MOVE FUNCTION UPPER-CASE(X4) TO X30", "intrinsic functions"),
        ("COMPUTE N4 = FUNCTION LENGTH(X4)", "intrinsic functions"),
    ] {
        let src = program(data, &format!("           {}.\n", stmt));
        let d = check_source(&src, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} was let through", stmt));
        assert_eq!(d.code, UNSUPPORTED, "{}: {:?}", stmt, d);
        assert!(d.msg.contains(what), "{} expected in: {}", what, d.msg);
    }
    for (stmt, what) in [
        ("MOVE FUNCTION CURRENT-DATE (1) TO X4", "takes no argument"),
        ("MOVE FUNCTION CURRENT-DATE (20:5) TO X4", "is outside"),
        ("MOVE FUNCTION CURRENT-DATE (0:5) TO X4", "is outside"),
    ] {
        let src = program(data, &format!("           {}.\n", stmt));
        let d = check_source(&src, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} was let through", stmt));
        assert!(d.msg.contains(what), "{} expected in: {}", what, d.msg);
    }
}
