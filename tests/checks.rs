// SPDX-License-Identifier: AGPL-3.0-only
//! The eight checks: each finds what it should, stays quiet on code that is
//! sound, and is a warning or an error as the level says.

use cobol_neo::diag::{Diag, Level, Sev, UNSUPPORTED};
use cobol_neo::{build, check_source};

/// A program from data entries and statements. A line starting with '@' is
/// a paragraph name; `files` goes into FILE-CONTROL and `fd` into the FILE
/// SECTION.
struct Src {
    neo: bool,
    files: Vec<&'static str>,
    fd: Vec<&'static str>,
    data: Vec<&'static str>,
    body: Vec<&'static str>,
}

fn src(data: &[&'static str], body: &[&'static str]) -> Src {
    Src {
        neo: false,
        files: Vec::new(),
        fd: Vec::new(),
        data: data.to_vec(),
        body: body.to_vec(),
    }
}

impl Src {
    fn text(&self) -> String {
        let mut s = String::new();
        s.push_str("       IDENTIFICATION DIVISION.\n");
        s.push_str(&format!(
            "       PROGRAM-ID. T{}.\n",
            if self.neo { " IS NEO PROGRAM" } else { "" }
        ));
        if !self.files.is_empty() {
            s.push_str("       ENVIRONMENT DIVISION.\n       INPUT-OUTPUT SECTION.\n       FILE-CONTROL.\n");
            for l in &self.files {
                s.push_str(&format!("           {}\n", l));
            }
        }
        s.push_str("       DATA DIVISION.\n");
        if !self.fd.is_empty() {
            s.push_str("       FILE SECTION.\n");
            for l in &self.fd {
                s.push_str(&format!("       {}\n", l));
            }
        }
        s.push_str("       WORKING-STORAGE SECTION.\n");
        for l in &self.data {
            s.push_str(&format!("       {}\n", l));
        }
        s.push_str("       PROCEDURE DIVISION.\n");
        if !self
            .body
            .first()
            .map(|l| l.starts_with('@'))
            .unwrap_or(false)
        {
            s.push_str("       MAIN-PARA.\n");
        }
        for l in &self.body {
            match l.strip_prefix('@') {
                Some(name) => s.push_str(&format!("       {}.\n", name)),
                None => s.push_str(&format!("           {}\n", l)),
            }
        }
        s
    }

    /// The line of the source (1-based) holding `needle`.
    fn line_of(&self, needle: &str) -> u32 {
        self.text()
            .lines()
            .position(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("no line has {}", needle)) as u32
            + 1
    }

    fn diags(&self, level: Level) -> Vec<Diag> {
        match check_source(&self.text(), level) {
            Ok(c) => c.analysis.diags,
            Err(d) => panic!("the test program was refused: {}\n{}", d, self.text()),
        }
    }

    /// The findings of one check, notes aside.
    fn findings(&self, code: &str) -> Vec<Diag> {
        self.diags(Level::Warn)
            .into_iter()
            .filter(|d| d.code == code && d.sev != Sev::Note)
            .collect()
    }

    #[track_caller]
    fn finds(&self, code: &str, on: &str) -> Diag {
        let line = self.line_of(on);
        let all = self.findings(code);
        let hit = all.iter().find(|d| d.line == line);
        let d = hit.unwrap_or_else(|| {
            panic!(
                "{} was not reported on line {} ({}); reported: {:#?}\n{}",
                code,
                line,
                on,
                all,
                self.text()
            )
        });
        assert!(
            !d.msg.is_empty() && !d.fix.is_empty(),
            "a finding gives its reason and a way to fix it: {:?}",
            d
        );
        d.clone()
    }

    #[track_caller]
    fn clean(&self, code: &str) {
        let all = self.findings(code);
        assert!(
            all.is_empty(),
            "{} was reported on sound code: {:#?}\n{}",
            code,
            all,
            self.text()
        );
    }

    /// No finding of any check, and no note.
    #[track_caller]
    fn spotless(&self) {
        let all = self.diags(Level::Strict);
        assert!(
            all.is_empty(),
            "sound code was reported: {:#?}\n{}",
            all,
            self.text()
        );
    }
}

// ---- 1: silent truncation ----

#[test]
fn neo1_move_drops_integer_digits() {
    let s = src(
        &["01  A PIC 9(5) VALUE 12345.", "01  B PIC 9(3)."],
        &["MOVE A TO B", "STOP RUN."],
    );
    let d = s.finds("NEO1", "MOVE A TO B");
    assert!(d.msg.contains("high-order digits"), "{}", d.msg);
    assert!(d.fix.contains("TRUNCATED"), "{}", d.fix);
}

#[test]
fn neo1_move_drops_fraction_digits() {
    let s = src(
        &["01  A PIC 9V99 VALUE 1.25.", "01  B PIC 9V9."],
        &["MOVE A TO B", "STOP RUN."],
    );
    assert!(s
        .finds("NEO1", "MOVE A TO B")
        .msg
        .contains("fraction digit"));
}

#[test]
fn neo1_move_drops_the_sign() {
    let s = src(
        &["01  A PIC S9(3) VALUE -5.", "01  B PIC 9(3)."],
        &["MOVE A TO B", "STOP RUN."],
    );
    assert!(s
        .finds("NEO1", "MOVE A TO B")
        .msg
        .contains("sign is dropped"));
}

#[test]
fn neo1_literal_too_long_for_its_receiver() {
    let s = src(
        &["01  B PIC 9(3)."],
        &["MOVE 1000 TO B", "MOVE 1.5 TO B", "STOP RUN."],
    );
    s.finds("NEO1", "MOVE 1000 TO B");
    s.finds("NEO1", "MOVE 1.5 TO B");
}

#[test]
fn neo1_compute_overflows() {
    let s = src(
        &[
            "01  A PIC 9(3) VALUE 999.",
            "01  B PIC 9(3) VALUE 999.",
            "01  C PIC 9(4).",
        ],
        &["COMPUTE C = A * B", "STOP RUN."],
    );
    let d = s.finds("NEO1", "COMPUTE C = A * B");
    assert!(d.fix.contains("ON SIZE ERROR"), "{}", d.fix);
}

#[test]
fn neo1_compute_division_loses_the_fraction() {
    let s = src(
        &[
            "01  A PIC 9(3) VALUE 10.",
            "01  B PIC 9(3) VALUE 3.",
            "01  C PIC 9(3)V99.",
        ],
        &["COMPUTE C = A / 3", "STOP RUN."],
    );
    let d = s.finds("NEO1", "COMPUTE C = A / 3");
    assert!(d.fix.contains("ROUNDED"), "{}", d.fix);
}

#[test]
fn neo1_arithmetic_statements() {
    let s = src(
        &[
            "01  N PIC 9(3) VALUE 1.",
            "01  M PIC 9(3) VALUE 2.",
            "01  Q PIC 9(3).",
            "01  S PIC S9(3) VALUE 1.",
        ],
        &[
            "ADD 1 TO N",
            "SUBTRACT M FROM N",
            "MULTIPLY N BY M",
            "DIVIDE M INTO N",
            "ADD N M GIVING Q",
            "DIVIDE N BY M GIVING Q",
            "STOP RUN.",
        ],
    );
    assert!(s.finds("NEO1", "ADD 1 TO N").msg.contains("the sum"));
    assert!(s
        .finds("NEO1", "SUBTRACT M FROM N")
        .msg
        .contains("negative"));
    s.finds("NEO1", "MULTIPLY N BY M");
    let on_divide: Vec<String> = s
        .findings("NEO1")
        .into_iter()
        .filter(|d| d.line == s.line_of("DIVIDE M INTO N"))
        .map(|d| d.msg)
        .collect();
    assert!(
        on_divide.iter().any(|m| m.contains("quotient")),
        "{:#?}",
        on_divide
    );
    assert!(
        on_divide.iter().any(|m| m.contains("divisor can be zero")),
        "{:#?}",
        on_divide
    );
    s.finds("NEO1", "ADD N M GIVING Q");
    s.finds("NEO1", "DIVIDE N BY M GIVING Q");
}

#[test]
fn neo1_rounding_can_carry_into_a_digit_that_is_not_there() {
    // 99.5 rounds to 100, which PIC 99 cannot hold.
    let s = src(
        &["01  A PIC 99V9 VALUE 99.5.", "01  B PIC 99."],
        &["COMPUTE B ROUNDED = A", "STOP RUN."],
    );
    assert!(s
        .finds("NEO1", "COMPUTE B ROUNDED = A")
        .msg
        .contains("high-order"));
}

#[test]
fn neo1_quiet_when_nothing_can_be_lost() {
    src(
        &[
            "01  A PIC 9(3) VALUE 7.",
            "01  B PIC 9(5).",
            "01  C PIC S9(7)V99.",
            "01  D PIC 9(3)V9 VALUE 1.5.",
            "01  E PIC 9(4)V9.",
        ],
        &[
            "MOVE A TO B",
            "MOVE 123 TO A",
            "MOVE 12.50 TO D",
            "MOVE ZERO TO C",
            "COMPUTE C = A * A - D",
            "ADD A D GIVING E",
            "MULTIPLY A BY D GIVING C",
            "SUBTRACT A FROM D GIVING C",
            "STOP RUN.",
        ],
    )
    .spotless();
}

#[test]
fn neo1_quiet_when_the_loss_is_handled_or_meant() {
    src(
        &[
            "01  A PIC 9(3) VALUE 999.",
            "01  B PIC 9(3) VALUE 3.",
            "01  C PIC 9(3).",
            "01  D PIC 9(3)V9.",
            "01  S PIC S9(3) VALUE -1.",
        ],
        &[
            "MOVE A TO C",
            "COMPUTE C ROUNDED = A / B",
            "    ON SIZE ERROR DISPLAY \"TOO BIG\"",
            "END-COMPUTE",
            "COMPUTE D ROUNDED MODE IS NEAREST-EVEN = A / B",
            "    ON SIZE ERROR DISPLAY \"TOO BIG\"",
            "END-COMPUTE",
            "COMPUTE C TRUNCATED = A * B / 7",
            "ADD 1 TO C ON SIZE ERROR DISPLAY \"FULL\" END-ADD",
            "MOVE S TO C TRUNCATED",
            "MOVE 12.345 TO D TRUNCATED",
            "DIVIDE 3 INTO A GIVING D TRUNCATED",
            "STOP RUN.",
        ],
    )
    .clean("NEO1");
}

#[test]
fn neo1_rounded_alone_does_not_excuse_an_overflow() {
    let s = src(
        &["01  A PIC 9(3) VALUE 999.", "01  C PIC 9(3)."],
        &["COMPUTE C ROUNDED = A * 2.5", "STOP RUN."],
    );
    assert!(s
        .finds("NEO1", "COMPUTE C ROUNDED")
        .msg
        .contains("high-order"));
    let s = src(
        &["01  A PIC 9(3) VALUE 999.", "01  C PIC 9(4)."],
        &[
            "COMPUTE C = A / 3",
            "    ON SIZE ERROR DISPLAY \"X\"",
            "END-COMPUTE",
            "STOP RUN.",
        ],
    );
    assert!(s.finds("NEO1", "COMPUTE C = A / 3").msg.contains("cut off"));
}

#[test]
fn neo1_a_tested_range_is_used() {
    src(
        &["01  N PIC 9(3) VALUE 5.", "01  B PIC 9(2)."],
        &[
            "IF N < 99",
            "    ADD 1 TO N",
            "    MOVE N TO B",
            "END-IF",
            "STOP RUN.",
        ],
    )
    .spotless();
    let s = src(
        &["01  N PIC 9(3) VALUE 5.", "01  B PIC 9(2)."],
        &["IF N < 500", "    MOVE N TO B", "END-IF", "STOP RUN."],
    );
    s.finds("NEO1", "MOVE N TO B");
}

// ---- 2: control flow ----

#[test]
fn neo2_go_to_alter_and_perform_thru() {
    let s = src(
        &["01  A PIC 9 VALUE 1."],
        &[
            "@P0",
            "ALTER P1 TO PROCEED TO P3",
            "PERFORM P2 THRU P3",
            "GO TO P1.",
            "@P1",
            "GO TO P2.",
            "@P2",
            "DISPLAY \"TWO\".",
            "@P3",
            "DISPLAY \"THREE\"",
            "STOP RUN.",
        ],
    );
    assert!(s.finds("NEO2", "ALTER P1").msg.contains("ALTER"));
    assert!(s.finds("NEO2", "PERFORM P2 THRU P3").msg.contains("THRU"));
    assert!(s.finds("NEO2", "GO TO P1").msg.contains("GO TO"));
    s.finds("NEO2", "GO TO P2");
    assert_eq!(s.findings("NEO2").len(), 4);
}

#[test]
fn neo2_quiet_on_structured_control() {
    src(
        &["01  I PIC 9(2) VALUE 0.", "01  T PIC 9(4) VALUE 0."],
        &[
            "@P0",
            "PERFORM P1",
            "PERFORM P1 3 TIMES",
            "PERFORM VARYING I FROM 1 BY 1 UNTIL I > 5",
            "    ADD I TO T ON SIZE ERROR DISPLAY \"FULL\" END-ADD",
            "END-PERFORM",
            "EVALUATE TRUE",
            "    WHEN T > 20 DISPLAY \"BIG\"",
            "    WHEN OTHER DISPLAY \"SMALL\"",
            "END-EVALUATE",
            "STOP RUN.",
            "@P1",
            "ADD 1 TO T ON SIZE ERROR DISPLAY \"FULL\" END-ADD.",
        ],
    )
    .spotless();
}

// ---- 3: unvalidated input ----

fn input(body: &[&'static str]) -> Src {
    Src {
        neo: false,
        files: vec![
            "SELECT F ASSIGN TO \"in.dat\"",
            "    ORGANIZATION IS LINE SEQUENTIAL",
            "    FILE STATUS IS FS.",
        ],
        fd: vec![
            "FD  F.",
            "01  REC UNTRUSTED.",
            "    05  QTY PIC 9(3) RANGE 1 THRU 500.",
            "    05  NAME PIC X(10).",
        ],
        data: vec![
            "01  FS PIC XX.",
            "01  TOTAL PIC 9(6) VALUE 0.",
            "01  W-QTY PIC 9(3).",
            "01  W-NAME PIC X(10).",
            "01  TAB.",
            "    05  SLOT PIC X OCCURS 500 TIMES.",
        ],
        body: {
            let mut b = vec![
                "OPEN INPUT F",
                "IF FS NOT = \"00\" STOP RUN END-IF",
                "READ F",
                "IF FS NOT = \"00\" STOP RUN END-IF",
            ];
            b.extend_from_slice(body);
            b.extend_from_slice(&[
                "CLOSE F",
                "IF FS NOT = \"00\" DISPLAY \"CLOSE\" END-IF",
                "STOP RUN.",
            ]);
            b
        },
    }
}

#[test]
fn neo3_use_before_validate() {
    let s = input(&[
        "MOVE QTY TO W-QTY",
        "ADD QTY TO TOTAL",
        "COMPUTE TOTAL = QTY * 2",
        "MOVE NAME TO W-NAME",
        "MOVE REC TO W-NAME",
        "MOVE \"X\" TO SLOT(QTY)",
    ]);
    let d = s.finds("NEO3", "MOVE QTY TO W-QTY");
    assert!(
        d.msg.contains("UNTRUSTED") && d.fix.contains("VALIDATE REC"),
        "{:?}",
        d
    );
    s.finds("NEO3", "ADD QTY TO TOTAL");
    s.finds("NEO3", "COMPUTE TOTAL = QTY * 2");
    s.finds("NEO3", "MOVE NAME TO W-NAME");
    s.finds("NEO3", "MOVE REC TO W-NAME");
    s.finds("NEO3", "MOVE \"X\" TO SLOT(QTY)");
}

#[test]
fn neo3_quiet_under_not_invalid() {
    input(&[
        "VALIDATE REC",
        "    INVALID DISPLAY \"BAD RECORD\"",
        "    NOT INVALID",
        "        MOVE QTY TO W-QTY",
        "        ADD QTY TO TOTAL ON SIZE ERROR DISPLAY \"FULL\" END-ADD",
        "        MOVE NAME TO W-NAME",
        "        MOVE \"X\" TO SLOT(QTY)",
        "END-VALIDATE",
    ])
    .spotless();
}

#[test]
fn neo3_quiet_after_an_invalid_branch_that_leaves() {
    input(&[
        "VALIDATE REC",
        "    INVALID",
        "        DISPLAY \"BAD RECORD\"",
        "        STOP RUN",
        "END-VALIDATE",
        "ADD QTY TO TOTAL",
    ])
    .clean("NEO3");
}

#[test]
fn neo3_reported_after_an_invalid_branch_that_goes_on() {
    let s = input(&[
        "VALIDATE REC",
        "    INVALID DISPLAY \"BAD RECORD\"",
        "END-VALIDATE",
        "ADD QTY TO TOTAL",
    ]);
    s.finds("NEO3", "ADD QTY TO TOTAL");
}

#[test]
fn neo3_a_new_read_needs_a_new_validate() {
    let s = input(&[
        "VALIDATE REC",
        "    INVALID STOP RUN",
        "END-VALIDATE",
        "ADD QTY TO TOTAL",
        "READ F",
        "IF FS NOT = \"00\" STOP RUN END-IF",
        "MOVE QTY TO W-QTY",
    ]);
    s.finds("NEO3", "MOVE QTY TO W-QTY");
    assert_eq!(s.findings("NEO3").len(), 1);
}

#[test]
fn neo3_looking_is_allowed_using_is_not() {
    input(&[
        "IF QTY IS NUMERIC DISPLAY \"NUMERIC \" QTY END-IF",
        "DISPLAY NAME",
    ])
    .clean("NEO3");
}

#[test]
fn neo3_validate_reaches_performed_paragraphs() {
    let mut s = input(&[
        "VALIDATE REC",
        "    INVALID DISPLAY \"BAD\"",
        "    NOT INVALID PERFORM USE-IT",
        "END-VALIDATE",
    ]);
    s.body.extend_from_slice(&["@USE-IT", "ADD QTY TO TOTAL."]);
    s.clean("NEO3");
    let mut s = input(&["PERFORM USE-IT"]);
    s.body.extend_from_slice(&["@USE-IT", "ADD QTY TO TOTAL."]);
    s.finds("NEO3", "ADD QTY TO TOTAL.");
}

#[test]
fn neo3_validate_must_be_able_to_name_each_number_it_tests() {
    let refused = |data: &[&'static str], named: &str| {
        let s = Src {
            neo: true,
            files: Vec::new(),
            fd: Vec::new(),
            data: data.to_vec(),
            body: vec![
                "VALIDATE REC",
                "    INVALID DISPLAY \"BAD\"",
                "END-VALIDATE",
                "STOP RUN.",
            ],
        };
        let d = check_source(&s.text(), Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("read:\n{}", s.text()));
        assert_eq!(d.code, cobol_neo::diag::SYNTAX, "{:?}", d);
        assert_eq!(d.line, s.line_of("VALIDATE REC"));
        assert!(
            d.msg.contains(&format!(
                "VALIDATE REC: {} is the name of more than one item there",
                named
            )),
            "{}",
            d.msg
        );
        s
    };
    // The same name twice in one group; under two groups with no name;
    // and under a group and again under a group of that group, where the
    // first cannot be named without naming the second too.
    refused(
        &[
            "01  REC UNTRUSTED.",
            "    05  QTY PIC 9(3).",
            "    05  QTY PIC 9(3).",
        ],
        "QTY",
    );
    refused(
        &[
            "01  REC UNTRUSTED.",
            "    05  FILLER.",
            "        10  QTY PIC 9(3).",
            "    05  FILLER.",
            "        10  QTY PIC 9(3).",
        ],
        "QTY",
    );
    refused(
        &[
            "01  REC UNTRUSTED.",
            "    05  PART.",
            "        10  QTY PIC 9(3).",
            "        10  INNER.",
            "            15  QTY PIC 9(3).",
        ],
        "QTY",
    );
    // Told apart by the groups they are in, or not numbers at all, or
    // outside the record: these are read, and each test names its item.
    let s = Src {
        neo: true,
        files: Vec::new(),
        fd: Vec::new(),
        data: vec![
            "01  REC UNTRUSTED.",
            "    05  FIRST-HALF.",
            "        10  QTY PIC 9(3).",
            "    05  SECOND-HALF.",
            "        10  QTY PIC 9(3).",
            "    05  NOTE-X PIC X.",
            "    05  NOTE-X PIC X.",
            "01  ELSEWHERE.",
            "    05  QTY PIC 9(3) VALUE 7.",
        ],
        body: vec![
            "VALIDATE REC",
            "    INVALID DISPLAY \"BAD\"",
            "END-VALIDATE",
            "STOP RUN.",
        ],
    };
    let built = build(&s.text(), "named.cbl", Level::Warn).expect("translated");
    for test in [
        "IF QTY OF FIRST-HALF OF REC IS NOT NUMERIC",
        "IF QTY OF SECOND-HALF OF REC IS NOT NUMERIC",
    ] {
        assert!(built.output.cobol.contains(test), "{}", built.output.cobol);
    }
}

#[test]
fn neo2_next_sentence_leaves_what_it_stands_in() {
    let data = ["01  A PIC 9 VALUE 1.", "01  X PIC 9."];
    let s = src(
        &data,
        &[
            "IF A = 1 NEXT SENTENCE END-IF",
            "MOVE 2 TO X.",
            "PERFORM 3 TIMES",
            "    IF A = 2 CONTINUE ELSE NEXT SENTENCE END-IF",
            "    DISPLAY A",
            "END-PERFORM.",
            "STOP RUN.",
        ],
    );
    let d = s.finds("NEO2", "IF A = 1 NEXT SENTENCE END-IF");
    assert!(
        d.msg.contains("after the next period, not after END-IF") && !d.msg.contains("PERFORM"),
        "{}",
        d.msg
    );
    assert!(d.fix.contains("CONTINUE"), "{}", d.fix);
    let d = s.finds("NEO2", "IF A = 2 CONTINUE ELSE NEXT SENTENCE END-IF");
    assert!(
        d.msg
            .contains("out of the PERFORM it stands in, which is not gone round again"),
        "{}",
        d.msg
    );
}

#[test]
fn neo5_follows_next_sentence_to_after_the_period() {
    let data = [
        "01  A PIC 9 VALUE 1.",
        "01  X PIC 9.",
        "01  Y PIC 9.",
        "01  Z PIC 9.",
    ];
    // X is given a value only where the IF goes through; Y on both ways;
    // Z in the next sentence, which both ways come to.
    let s = src(
        &data,
        &[
            "MOVE 3 TO Y",
            "IF A = 1 NEXT SENTENCE END-IF",
            "MOVE 2 TO X.",
            "MOVE 4 TO Z.",
            "DISPLAY X",
            "DISPLAY Y",
            "DISPLAY Z",
            "STOP RUN.",
        ],
    );
    let neo5: Vec<u32> = s.findings("NEO5").iter().map(|d| d.line).collect();
    assert_eq!(neo5, [s.line_of("DISPLAY X")]);
    // And so it is in a run.
    let built = build(&s.text(), "sentence.cbl", Level::Warn).expect("translated");
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("neo5_sentence");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let run = cobol_neo::interp::run(&built.lowered, &dir);
    assert!(run.error.is_none(), "{:?}", run.error);
    assert_eq!(run.trace.uninitialised, neo5);
    // Both ways of an IF going on after the period: what follows in the
    // sentence is not come to, and what follows the period is.
    let s = src(
        &data,
        &[
            "IF A = 1 NEXT SENTENCE ELSE NEXT SENTENCE END-IF",
            "DISPLAY X.",
            "DISPLAY Y",
            "STOP RUN.",
        ],
    );
    let neo5: Vec<u32> = s.findings("NEO5").iter().map(|d| d.line).collect();
    assert!(neo5.contains(&s.line_of("DISPLAY Y")), "{:?}", neo5);
}

#[test]
fn function_mod_is_a_whole_number_short_of_its_second_argument() {
    let data = [
        "01  N PIC 9(4) VALUE 17.",
        "01  D PIC 9(2) VALUE 5.",
        "01  I PIC 9(2).",
        "01  R PIC S9(4).",
        "01  RATE PIC 9V9 VALUE 1.5.",
        "01  X PIC X VALUE \"A\".",
        "01  T.",
        "    05  E PIC 9 OCCURS 5 VALUE 0.",
    ];
    // From 1 to 5, whatever N holds: no check is generated for E(I).
    let s = src(
        &data,
        &[
            "COMPUTE I = FUNCTION MOD(N, 5) + 1",
            "MOVE 1 TO E(I)",
            "STOP RUN.",
        ],
    );
    assert!(
        s.diags(Level::Warn).is_empty(),
        "{:#?}",
        s.diags(Level::Warn)
    );
    // From 1 to 7 it can leave the table: a check is generated.
    let s = src(
        &data,
        &[
            "COMPUTE I = FUNCTION MOD(N, 7) + 1",
            "MOVE 1 TO E(I)",
            "STOP RUN.",
        ],
    );
    let notes: Vec<Diag> = s
        .diags(Level::Warn)
        .into_iter()
        .filter(|d| d.code == "NEO7")
        .collect();
    assert_eq!(notes.len(), 1, "{:#?}", notes);
    // Up to 6 with a second argument of 7, and E has five: with the zero
    // tested away, a check is still generated; with 6 for 7, none.
    for (by, checks) in [("7", 1), ("6", 0)] {
        let s = Src {
            neo: false,
            files: Vec::new(),
            fd: Vec::new(),
            data: data.to_vec(),
            body: vec![
                if by == "7" {
                    "COMPUTE I = FUNCTION MOD(N, 7)"
                } else {
                    "COMPUTE I = FUNCTION MOD(N, 6)"
                },
                "IF I > 0",
                "    MOVE 1 TO E(I)",
                "END-IF",
                "STOP RUN.",
            ],
        };
        let notes = s
            .diags(Level::Warn)
            .into_iter()
            .filter(|d| d.code == "NEO7")
            .count();
        assert_eq!(notes, checks, "MOD by {}", by);
    }
    // With a second argument below zero it is zero or below.
    let s = src(&data, &["COMPUTE I = FUNCTION MOD(N, -4)", "STOP RUN."]);
    assert!(s
        .finds("NEO1", "COMPUTE I = FUNCTION MOD(N, -4)")
        .msg
        .contains("can be negative"),);
    src(&data, &["COMPUTE R = FUNCTION MOD(N, -4)", "STOP RUN."]).clean("NEO1");
    // A second argument that can be zero: "Must not be zero".
    let s = src(&data, &["COMPUTE R = FUNCTION MOD(N, D)", "STOP RUN."]);
    let d = s.finds("NEO1", "COMPUTE R = FUNCTION MOD(N, D)");
    assert!(d.msg.contains("D can be zero here"), "{}", d.msg);
    src(
        &data,
        &[
            "IF D > 0",
            "    COMPUTE R = FUNCTION MOD(N, D)",
            "END-IF",
            "STOP RUN.",
        ],
    )
    .clean("NEO1");
    // What is no argument of it.
    for (stmt, code, what) in [
        (
            "COMPUTE R = FUNCTION MOD(RATE, 2)",
            cobol_neo::diag::SYNTAX,
            "must be a whole number or an item of whole numbers",
        ),
        (
            "COMPUTE R = FUNCTION MOD(N, 1.5)",
            cobol_neo::diag::SYNTAX,
            "must be a whole number or an item of whole numbers",
        ),
        (
            "COMPUTE R = FUNCTION MOD(N, X)",
            cobol_neo::diag::SYNTAX,
            "must be a whole number or an item of whole numbers",
        ),
        (
            "COMPUTE R = FUNCTION MOD(N, 0)",
            cobol_neo::diag::SYNTAX,
            "the second argument of FUNCTION MOD must not be zero",
        ),
        (
            "COMPUTE R = FUNCTION MOD(N + 1, 2)",
            UNSUPPORTED,
            "FUNCTION MOD with an argument that is not a whole number or an item",
        ),
        (
            "MOVE FUNCTION MOD(N, 2) TO R",
            UNSUPPORTED,
            "intrinsic functions",
        ),
    ] {
        let s = src(&data, &[stmt, "STOP RUN."]);
        let d = check_source(&s.text(), Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} was read", stmt));
        assert_eq!(d.code, code, "{}: {}", stmt, d.msg);
        assert!(d.msg.contains(what), "{}: {}", stmt, d.msg);
    }
}

// ---- 4: discriminated REDEFINES ----

fn tagged(body: &[&'static str]) -> Src {
    let mut b = vec!["MOVE \"A\" TO KIND", "MOVE 12345 TO AMOUNT"];
    b.extend_from_slice(body);
    b.push("STOP RUN.");
    src(
        &[
            "01  REC.",
            "    05  KIND PIC X.",
            "        88  IS-AMOUNT VALUE \"A\".",
            "    05  AS-AMOUNT.",
            "        10  AMOUNT PIC 9(5).",
            "    05  AS-TEXT REDEFINES AS-AMOUNT DISCRIMINATED BY KIND.",
            "        10  NOTE PIC X(5).",
            "01  W-N PIC 9(5).",
            "01  W-X PIC X(5).",
        ],
        &b,
    )
}

#[test]
fn neo4_read_outside_a_branch_on_the_discriminator() {
    let s = tagged(&["MOVE AMOUNT TO W-N", "MOVE NOTE TO W-X", "DISPLAY AS-TEXT"]);
    let d = s.finds("NEO4", "MOVE AMOUNT TO W-N");
    assert!(d.msg.contains("KIND"), "{}", d.msg);
    s.finds("NEO4", "MOVE NOTE TO W-X");
    s.finds("NEO4", "DISPLAY AS-TEXT");
}

#[test]
fn neo4_quiet_inside_if_and_evaluate() {
    tagged(&[
        "IF KIND = \"A\"",
        "    MOVE AMOUNT TO W-N",
        "ELSE",
        "    MOVE NOTE TO W-X",
        "END-IF",
        "IF IS-AMOUNT MOVE AMOUNT TO W-N END-IF",
        "EVALUATE KIND",
        "    WHEN \"A\" MOVE AMOUNT TO W-N",
        "    WHEN OTHER MOVE NOTE TO W-X",
        "END-EVALUATE",
        "EVALUATE TRUE",
        "    WHEN IS-AMOUNT MOVE AMOUNT TO W-N",
        "END-EVALUATE",
        "IF KIND = \"A\" AND AMOUNT > 100 DISPLAY \"LARGE\" END-IF",
    ])
    .clean("NEO4");
}

#[test]
fn neo4_the_branch_ends_where_it_ends() {
    let s = tagged(&[
        "IF KIND = \"A\"",
        "    DISPLAY \"AMOUNT\"",
        "END-IF",
        "MOVE AMOUNT TO W-N",
    ]);
    s.finds("NEO4", "MOVE AMOUNT TO W-N");
}

#[test]
fn neo4_changing_the_discriminator_closes_the_branch() {
    let s = tagged(&[
        "IF KIND = \"A\"",
        "    MOVE \"T\" TO KIND",
        "    MOVE AMOUNT TO W-N",
        "END-IF",
    ]);
    s.finds("NEO4", "MOVE AMOUNT TO W-N");
}

#[test]
fn neo4_storing_is_not_reading() {
    tagged(&[
        "MOVE 7 TO AMOUNT",
        "MOVE \"HELLO\" TO NOTE",
        "MOVE REC TO W-X TRUNCATED",
    ])
    .clean("NEO4");
}

#[test]
fn neo4_plain_redefines_is_left_alone() {
    src(
        &[
            "01  A.",
            "    05  N PIC 9(4) VALUE 1234.",
            "    05  X REDEFINES N PIC X(4).",
            "01  W PIC X(4).",
        ],
        &["MOVE X TO W", "STOP RUN."],
    )
    .spotless();
}

// ---- 5: read before any value ----

#[test]
fn neo5_read_with_no_value_and_no_store() {
    let s = src(
        &["01  A PIC 9(3).", "01  B PIC 9(3)."],
        &["MOVE A TO B", "STOP RUN."],
    );
    let d = s.finds("NEO5", "MOVE A TO B");
    assert!(
        d.msg.contains("A is read") && d.fix.contains("VALUE"),
        "{:?}",
        d
    );
}

#[test]
fn neo5_in_expressions_conditions_and_display() {
    let s = src(
        &["01  A PIC 9(3).", "01  B PIC 9(5).", "01  C PIC X(3)."],
        &[
            "COMPUTE B = A + 1",
            "IF A > 5 DISPLAY \"BIG\" END-IF",
            "DISPLAY C",
            "STOP RUN.",
        ],
    );
    s.finds("NEO5", "COMPUTE B = A + 1");
    s.finds("NEO5", "IF A > 5");
    s.finds("NEO5", "DISPLAY C");
}

#[test]
fn neo5_stored_on_one_path_only() {
    let s = src(
        &[
            "01  FLAG PIC X VALUE \"Y\".",
            "01  A PIC 9(3).",
            "01  B PIC 9(3).",
        ],
        &[
            "IF FLAG = \"Y\"",
            "    MOVE 5 TO A",
            "END-IF",
            "MOVE A TO B",
            "STOP RUN.",
        ],
    );
    s.finds("NEO5", "MOVE A TO B");
}

#[test]
fn neo5_a_group_with_a_part_never_stored() {
    let s = src(
        &[
            "01  OUT-LINE.",
            "    05  O-NAME PIC X(5).",
            "    05  FILLER PIC X(3).",
            "01  W PIC X(8).",
        ],
        &[
            "MOVE \"ABCDE\" TO O-NAME",
            "MOVE OUT-LINE TO W",
            "STOP RUN.",
        ],
    );
    assert!(s
        .finds("NEO5", "MOVE OUT-LINE TO W")
        .msg
        .contains("or a part of it"));
}

#[test]
fn neo5_quiet_when_a_value_is_there() {
    src(
        &[
            "01  FLAG PIC X VALUE \"Y\".",
            "01  A PIC 9(3).",
            "01  B PIC 9(3).",
            "01  C PIC 9(3) VALUE 7.",
            "01  G.",
            "    05  G1 PIC X(2).",
            "    05  G2 PIC 9(2).",
            "01  T.",
            "    05  E PIC 9(2) OCCURS 3 TIMES.",
            "01  I PIC 9.",
            "01  W PIC X(4).",
        ],
        &[
            "@P0",
            "IF FLAG = \"Y\"",
            "    MOVE 5 TO A",
            "ELSE",
            "    MOVE 6 TO A",
            "END-IF",
            "MOVE A TO B",
            "MOVE C TO B",
            "PERFORM SET-G",
            "MOVE G TO W",
            "PERFORM VARYING I FROM 1 BY 1 UNTIL I > 3",
            "    MOVE I TO E(I)",
            "END-PERFORM",
            "DISPLAY E(2) B",
            "STOP RUN.",
            "@SET-G",
            "MOVE SPACES TO G",
            "MOVE 12 TO G2.",
        ],
    )
    .spotless();
}

#[test]
fn neo5_a_redefinition_shares_what_was_stored() {
    src(
        &[
            "01  A.",
            "    05  N PIC 9(4).",
            "    05  X REDEFINES N PIC X(4).",
            "01  W PIC X(4).",
        ],
        &["MOVE 1234 TO N", "MOVE X TO W", "STOP RUN."],
    )
    .clean("NEO5");
}

// ---- 6: FILE STATUS ----

fn io(select_status: bool, body: &[&'static str]) -> Src {
    let mut files = vec![
        "SELECT F ASSIGN TO \"f.dat\"",
        "    ORGANIZATION IS LINE SEQUENTIAL",
    ];
    if select_status {
        files.push("    FILE STATUS IS FS");
    }
    files.push("    .");
    Src {
        neo: false,
        files,
        fd: vec!["FD  F.", "01  REC PIC X(10)."],
        data: vec![
            "01  FS PIC XX.",
            "    88  FS-OK VALUE \"00\".",
            "    88  FS-EOF VALUE \"10\".",
            "01  W PIC X(10).",
        ],
        body: body.to_vec(),
    }
}

#[test]
fn neo6_status_never_looked_at() {
    let s = io(
        true,
        &[
            "OPEN INPUT F",
            "READ F",
            "MOVE REC TO W",
            "CLOSE F",
            "STOP RUN.",
        ],
    );
    let d = s.finds("NEO6", "OPEN INPUT F");
    assert!(
        d.msg.contains("FS") && d.msg.contains("READ F"),
        "{}",
        d.msg
    );
    s.finds("NEO6", "READ F");
    assert!(s.finds("NEO6", "CLOSE F").msg.contains("program can end"));
}

#[test]
fn neo6_write_and_rewrite() {
    let mut s = io(
        true,
        &[
            "OPEN OUTPUT F",
            "IF NOT FS-OK STOP RUN END-IF",
            "MOVE \"A\" TO REC",
            "WRITE REC",
            "WRITE REC",
            "CLOSE F",
            "IF NOT FS-OK DISPLAY \"CLOSE\" END-IF",
            "STOP RUN.",
        ],
    );
    assert_eq!(s.findings("NEO6").len(), 2, "{:#?}", s.findings("NEO6"));
    s.files = vec!["SELECT F ASSIGN TO \"f.dat\"", "    FILE STATUS IS FS."];
    s.body = vec![
        "OPEN I-O F",
        "IF NOT FS-OK STOP RUN END-IF",
        "READ F",
        "IF NOT FS-OK STOP RUN END-IF",
        "REWRITE REC",
        "CLOSE F",
        "IF NOT FS-OK DISPLAY \"CLOSE\" END-IF",
        "STOP RUN.",
    ];
    assert!(s.finds("NEO6", "REWRITE REC").msg.contains("REWRITE REC"));
    assert_eq!(s.findings("NEO6").len(), 1);
}

#[test]
fn neo6_at_end_is_not_a_check_of_the_status() {
    let s = io(
        true,
        &[
            "OPEN INPUT F",
            "IF NOT FS-OK STOP RUN END-IF",
            "READ F",
            "    AT END DISPLAY \"EMPTY\"",
            "END-READ",
            "CLOSE F",
            "IF NOT FS-OK DISPLAY \"CLOSE\" END-IF",
            "STOP RUN.",
        ],
    );
    s.finds("NEO6", "READ F");
}

#[test]
fn neo6_no_file_status_at_all() {
    let s = io(false, &["OPEN INPUT F", "READ F", "CLOSE F", "STOP RUN."]);
    let d = s.finds("NEO6", "SELECT F");
    assert!(d.fix.contains("FILE STATUS IS"), "{}", d.fix);
    assert_eq!(s.findings("NEO6").len(), 1);
}

#[test]
fn neo6_quiet_when_every_status_is_tested() {
    io(
        true,
        &[
            "@P0",
            "OPEN INPUT F",
            "IF FS NOT = \"00\"",
            "    DISPLAY \"OPEN \" FS",
            "    STOP RUN",
            "END-IF",
            "PERFORM READ-ONE",
            "PERFORM UNTIL FS-EOF",
            "    DISPLAY REC",
            "    PERFORM READ-ONE",
            "END-PERFORM",
            "CLOSE F",
            "EVALUATE FS",
            "    WHEN \"00\" CONTINUE",
            "    WHEN OTHER DISPLAY \"CLOSE \" FS",
            "END-EVALUATE",
            "STOP RUN.",
            "@READ-ONE",
            "READ F",
            "IF NOT FS-OK AND NOT FS-EOF",
            "    DISPLAY \"READ \" FS",
            "    STOP RUN",
            "END-IF.",
        ],
    )
    .spotless();
}

/// A program that opens F, does `after`, and closes it with the status
/// tested. FS lies in a group, with a second item beside it.
fn looks(after: &[&'static str]) -> Src {
    let mut s = io(true, &[]);
    s.data = vec![
        "01  G.",
        "    05  FS PIC XX.",
        "        88  FS-OK VALUE \"00\".",
        "    05  BESIDE PIC XX VALUE \"AB\".",
        "01  W PIC X(10).",
        "01  W2 PIC XX.",
        "01  N PIC 9 VALUE 1.",
    ];
    s.body = vec!["OPEN INPUT F"];
    s.body.extend_from_slice(after);
    s.body.extend_from_slice(&[
        "CLOSE F",
        "IF NOT FS-OK DISPLAY \"CLOSE\" END-IF",
        "STOP RUN.",
    ]);
    s
}

/// The lines where the reference interpreter saw a status left unread.
fn unread_in_a_run(s: &Src, name: &str) -> Vec<u32> {
    let built = build(&s.text(), name, Level::Warn).expect("translated");
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("f.dat"), b"ABC\n").unwrap();
    let run = cobol_neo::interp::run(&built.lowered, &dir);
    assert!(run.error.is_none(), "the run stopped: {:?}", run.error);
    let mut lines = run.trace.unchecked_status;
    lines.sort();
    lines
}

#[test]
fn neo6_a_statement_that_reads_the_status_has_looked_at_it() {
    // Handed on, shown, or read as a part of its group or by one of its
    // characters: the program has looked at it.
    for (n, look) in [
        &["MOVE FS TO W2"][..],
        &["DISPLAY \"OPEN \" FS"],
        &["MOVE G TO W"],
        &["MOVE FS(2:1) TO W2"],
        &["STRING \"ST \" FS DELIMITED BY SIZE INTO W"],
        &["MOVE 1 TO N", "IF FS(1:N) = \"0\" CONTINUE END-IF"],
        &[
            "IF W = SPACES",
            "    MOVE FS TO W2",
            "ELSE",
            "    DISPLAY FS",
            "END-IF",
        ],
    ]
    .into_iter()
    .enumerate()
    {
        let s = looks(look);
        s.clean("NEO6");
        assert_eq!(
            unread_in_a_run(&s, &format!("LOOK{}", n)),
            Vec::<u32>::new(),
            "{}",
            s.text()
        );
    }
    // To a program called with a copy of it, too; but a CALL that finds
    // no program has made no copy.
    looks(&["CALL \"SUB\" USING BY CONTENT FS"]).clean("NEO6");
    looks(&[
        "CALL \"SUB\" USING BY CONTENT FS",
        "    ON EXCEPTION CONTINUE",
        "END-CALL",
    ])
    .finds("NEO6", "OPEN INPUT F");
}

#[test]
fn neo6_what_does_not_read_the_status_has_not_looked_at_it() {
    for (n, (no_look, runs)) in [
        // A store into it, and a read of what lies beside it.
        (&["MOVE \"00\" TO FS"][..], true),
        (&["MOVE BESIDE TO W2"], true),
        // One way of two.
        (&["IF W = SPACES", "    MOVE FS TO W2", "END-IF"], true),
        // The storage handed to a called program, which may fill it.
        (&["CALL \"SUB\" USING FS"], false),
        // Characters taken by a start or a length that is an item, of
        // which nothing more is known: they may be another's, or none.
        (&["MOVE G(N:2) TO W2"], true),
        (&["IF FS(1:N) = \"0\" CONTINUE END-IF"], true),
    ]
    .into_iter()
    .enumerate()
    {
        let s = looks(no_look);
        let d = s.finds("NEO6", "OPEN INPUT F");
        assert!(d.msg.contains("CLOSE F"), "{}", d.msg);
        if runs {
            // W has no value in the third: it is read as it is, spaces
            // or not, and either way the status is left on one way.
            let seen = unread_in_a_run(&s, &format!("NOLOOK{}", n));
            assert!(
                seen.is_empty() || seen == [s.line_of("OPEN INPUT F")],
                "{:?}\n{}",
                seen,
                s.text()
            );
        }
    }
    // A look before the statement is not a look at what it leaves.
    let s = io(
        true,
        &[
            "MOVE \"00\" TO FS",
            "MOVE FS TO W",
            "OPEN INPUT F",
            "CLOSE F",
            "IF NOT FS-OK DISPLAY \"CLOSE\" END-IF",
            "STOP RUN.",
        ],
    );
    s.finds("NEO6", "OPEN INPUT F");
    assert_eq!(s.findings("NEO6").len(), 1);
}

// ---- 7: subscripts ----

fn table(body: &[&'static str]) -> Src {
    let mut b = body.to_vec();
    b.push("STOP RUN.");
    src(
        &[
            "01  T.",
            "    05  E PIC 9(2) OCCURS 10 TIMES VALUE 0.",
            "01  M.",
            "    05  ROW OCCURS 3 TIMES.",
            "        10  CELL PIC X OCCURS 4 TIMES VALUE \"-\".",
            "01  I PIC 9(2) VALUE 1.",
            "01  J PIC 9 VALUE 1.",
            "01  K PIC 9(4) VALUE 1.",
            "01  W PIC 9(2).",
        ],
        &b,
    )
}

#[test]
fn neo7_a_literal_outside_the_table() {
    let s = table(&[
        "MOVE E(11) TO W",
        "MOVE 5 TO E(0)",
        "MOVE \"X\" TO CELL(4, 4)",
    ]);
    assert!(s.finds("NEO7", "MOVE E(11) TO W").msg.contains("1 to 10"));
    s.finds("NEO7", "MOVE 5 TO E(0)");
    assert!(s.finds("NEO7", "CELL(4, 4)").msg.contains("ROW"));
}

#[test]
fn neo7_a_variable_that_is_always_outside() {
    let s = table(&[
        "MOVE 20 TO I",
        "MOVE E(I) TO W",
        "IF K > 10",
        "    MOVE E(K) TO W",
        "END-IF",
    ]);
    assert!(s
        .finds("NEO7", "MOVE E(I) TO W")
        .msg
        .contains("always outside"));
    s.finds("NEO7", "MOVE E(K) TO W");
}

#[test]
fn neo7_undecided_gets_a_generated_check_not_a_finding() {
    let s = table(&["MOVE E(I) TO W", "MOVE 5 TO E(K + 1)"]);
    s.clean("NEO7");
    let notes: Vec<Diag> = s
        .diags(Level::Strict)
        .into_iter()
        .filter(|d| d.code == "NEO7")
        .collect();
    assert_eq!(notes.len(), 2);
    assert!(notes
        .iter()
        .all(|d| d.sev == Sev::Note && d.msg.contains("a check is generated")));
    // Under strict it still builds, and the check is in the COBOL.
    let built = build(&s.text(), "t.cbl", Level::Strict).unwrap_or_else(|d| panic!("{:#?}", d));
    let cobol = built.output.cobol;
    assert!(cobol.contains("IF I < 1 OR I > 10"), "{}", cobol);
    assert!(cobol.contains("IF K + 1 < 1 OR K + 1 > 10"), "{}", cobol);
    assert!(cobol.contains("MOVE 16 TO RETURN-CODE"), "{}", cobol);
}

#[test]
fn neo7_quiet_when_the_range_is_known() {
    table(&[
        "MOVE E(1) TO W",
        "MOVE E(10) TO W",
        "MOVE \"X\" TO CELL(3, 4)",
        "MOVE 4 TO I",
        "MOVE E(I) TO W",
        "MOVE E(I + 6) TO W",
        "PERFORM VARYING I FROM 1 BY 1 UNTIL I > 10",
        "    MOVE I TO E(I)",
        "END-PERFORM",
        "PERFORM VARYING I FROM 10 BY -1 UNTIL I < 1",
        "    MOVE I TO E(I)",
        "END-PERFORM",
        "PERFORM VARYING I FROM 1 BY 1 UNTIL I > 10 OR E(I) = 5",
        "    CONTINUE",
        "END-PERFORM",
        "IF K >= 1 AND K <= 10",
        "    MOVE E(K) TO W",
        "END-IF",
        "IF K < 1 OR K > 10",
        "    DISPLAY \"OUT\"",
        "ELSE",
        "    MOVE E(K) TO W",
        "END-IF",
        "IF K > 0 AND K < 11 AND E(K) = 5 DISPLAY \"FIVE\" END-IF",
        "IF J >= 1 AND J <= 3",
        "    PERFORM VARYING K FROM 1 BY 1 UNTIL K > 4",
        "        MOVE \"*\" TO CELL(J, K)",
        "    END-PERFORM",
        "END-IF",
    ])
    .clean("NEO7");
}

#[test]
fn neo7_no_notes_when_nothing_was_undecided() {
    let s = table(&[
        "PERFORM VARYING I FROM 1 BY 1 UNTIL I > 10",
        "    MOVE I TO E(I)",
        "END-PERFORM",
    ]);
    assert!(s.diags(Level::Warn).iter().all(|d| d.code != "NEO7"));
}

#[test]
fn neo7_where_no_check_can_be_generated() {
    // The subscript is reached only after the left side of the OR, and a
    // check in front of the IF would stop a program that is sound.
    let s = table(&["IF K = 0 OR E(K) = 5 DISPLAY \"X\" END-IF"]);
    assert!(s
        .finds("NEO7", "IF K = 0 OR E(K) = 5")
        .msg
        .contains("no check can be generated"));
    let s = table(&[
        "PERFORM UNTIL E(K) = 5",
        "    ADD 1 TO K ON SIZE ERROR STOP RUN END-ADD",
        "END-PERFORM",
    ]);
    s.finds("NEO7", "PERFORM UNTIL E(K) = 5");
}

#[test]
fn neo7_a_loop_that_stores_into_its_own_counter_proves_nothing() {
    let s = table(&[
        "PERFORM VARYING I FROM 1 BY 1 UNTIL I > 10",
        "    MOVE W TO I",
        "    MOVE 5 TO E(I)",
        "END-PERFORM",
    ]);
    let d = s.diags(Level::Warn);
    assert!(
        d.iter().any(|d| d.code == "NEO7" && d.sev == Sev::Note),
        "{:#?}",
        d
    );
}

// ---- 8: mismatched MOVE ----

#[test]
fn neo8_alphanumeric_to_numeric() {
    let s = src(
        &[
            "01  X PIC X(3) VALUE \"12A\".",
            "01  G.",
            "    05  G1 PIC X(3) VALUE \"123\".",
            "01  N PIC 9(3).",
            "01  P PIC S9(3) COMP-3.",
        ],
        &[
            "MOVE X TO N",
            "MOVE G TO N",
            "MOVE \"123\" TO N",
            "MOVE SPACES TO N",
            "MOVE X TO P",
            "MOVE HIGH-VALUES TO P",
            "STOP RUN.",
        ],
    );
    let d = s.finds("NEO8", "MOVE X TO N");
    assert!(
        d.msg.contains("without being checked") && d.fix.contains("IS NUMERIC"),
        "{:?}",
        d
    );
    s.finds("NEO8", "MOVE G TO N");
    s.finds("NEO8", "MOVE \"123\" TO N");
    s.finds("NEO8", "MOVE SPACES TO N");
    s.finds("NEO8", "MOVE X TO P");
    s.finds("NEO8", "MOVE HIGH-VALUES TO P");
}

#[test]
fn neo8_numeric_to_alphanumeric() {
    let s = src(
        &[
            "01  N PIC 9(3) VALUE 7.",
            "01  S PIC S9(3) VALUE -7.",
            "01  D PIC 9V99 VALUE 1.25.",
            "01  P PIC 9(3) COMP-3 VALUE 7.",
            "01  X PIC X(5).",
            "01  G.",
            "    05  G1 PIC X(5).",
        ],
        &[
            "MOVE N TO X",
            "MOVE S TO X",
            "MOVE D TO X",
            "MOVE P TO X",
            "MOVE P TO G",
            "MOVE 12 TO X",
            "STOP RUN.",
        ],
    );
    s.finds("NEO8", "MOVE N TO X");
    assert!(s.finds("NEO8", "MOVE S TO X").msg.contains("sign is lost"));
    assert!(s
        .finds("NEO8", "MOVE D TO X")
        .msg
        .contains("decimal point is lost"));
    assert!(s.finds("NEO8", "MOVE P TO X").msg.contains("packed"));
    assert!(s.finds("NEO8", "MOVE P TO G").msg.contains("no conversion"));
    assert!(s.finds("NEO8", "MOVE 12 TO X").fix.contains("\"12\""));
}

#[test]
fn neo8_quiet_within_a_kind() {
    src(
        &[
            "01  N PIC 9(3) VALUE 7.",
            "01  P PIC S9(5) COMP-3.",
            "01  X PIC X(5) VALUE \"AB\".",
            "01  Y PIC X(5).",
            "01  G.",
            "    05  G1 PIC X(5).",
            "01  H.",
            "    05  H1 PIC X(5).",
        ],
        &[
            "MOVE N TO P",
            "MOVE ZERO TO N",
            "MOVE X TO Y",
            "MOVE SPACES TO Y",
            "MOVE \"HI\" TO Y",
            "MOVE X TO G",
            "MOVE G TO H",
            "MOVE G TO Y",
            "MOVE ALL \"*\" TO Y",
            "STOP RUN.",
        ],
    )
    .spotless();
}

// ---- the three levels ----

fn legacy_with_findings(neo: bool) -> Src {
    let mut s = src(
        &[
            "01  A PIC 9(5) VALUE 12345.",
            "01  B PIC 9(3).",
            "01  X PIC X(3) VALUE \"123\".",
        ],
        &[
            "@P0",
            "MOVE A TO B",
            "MOVE X TO B",
            "GO TO P1.",
            "@P1",
            "STOP RUN.",
        ],
    );
    s.neo = neo;
    s
}

#[test]
fn level_warn_reports_warnings_and_builds() {
    for neo in [false, true] {
        let s = legacy_with_findings(neo);
        let d = s.diags(Level::Warn);
        assert_eq!(d.len(), 3, "{:#?}", d);
        assert!(d.iter().all(|d| d.sev == Sev::Warning));
        let built = build(&s.text(), "t.cbl", Level::Warn).expect("warn builds");
        assert_eq!(built.diags.len(), 3);
        assert!(built.output.cobol.contains("GO TO P1"));
    }
}

#[test]
fn level_strict_new_is_strict_for_neo_programs_only() {
    let old = legacy_with_findings(false);
    assert!(old
        .diags(Level::StrictNew)
        .iter()
        .all(|d| d.sev == Sev::Warning));
    assert!(build(&old.text(), "t.cbl", Level::StrictNew).is_ok());

    let new = legacy_with_findings(true);
    let d = new.diags(Level::StrictNew);
    assert_eq!(d.len(), 3);
    assert!(d.iter().all(|d| d.sev == Sev::Error));
    let refused = build(&new.text(), "t.cbl", Level::StrictNew)
        .err()
        .expect("errors stop the build");
    assert_eq!(refused.len(), 3);
}

#[test]
fn level_strict_makes_every_finding_an_error() {
    for neo in [false, true] {
        let s = legacy_with_findings(neo);
        let d = s.diags(Level::Strict);
        assert_eq!(d.len(), 3);
        assert!(d.iter().all(|d| d.sev == Sev::Error));
        assert!(build(&s.text(), "t.cbl", Level::Strict).is_err());
    }
}

#[test]
fn the_default_level_is_warn() {
    assert_eq!(Level::parse("warn"), Some(Level::Warn));
    assert_eq!(Level::parse("strict-new"), Some(Level::StrictNew));
    assert_eq!(Level::parse("strict"), Some(Level::Strict));
    assert_eq!(Level::parse("lenient"), None);
}

#[test]
fn every_check_switches_with_the_level() {
    // One program for each check, each with exactly that check's finding.
    let cases: Vec<(&str, Src)> = vec![
        (
            "NEO1",
            src(
                &["01  A PIC 9(5) VALUE 1.", "01  B PIC 9(3)."],
                &["MOVE A TO B", "STOP RUN."],
            ),
        ),
        (
            "NEO2",
            src(
                &["01  A PIC 9 VALUE 1."],
                &["@P0", "GO TO P1.", "@P1", "STOP RUN."],
            ),
        ),
        (
            "NEO3",
            input(&["ADD QTY TO TOTAL ON SIZE ERROR STOP RUN END-ADD"]),
        ),
        ("NEO4", tagged(&["DISPLAY NOTE"])),
        (
            "NEO5",
            src(&["01  A PIC 9(3)."], &["DISPLAY A", "STOP RUN."]),
        ),
        ("NEO6", io(true, &["OPEN INPUT F", "STOP RUN."])),
        ("NEO7", table(&["MOVE 5 TO E(11)"])),
        (
            "NEO8",
            src(
                &["01  X PIC X(3) VALUE \"123\".", "01  N PIC 9(3)."],
                &["MOVE X TO N", "STOP RUN."],
            ),
        ),
    ];
    for (code, mut s) in cases {
        for (level, neo, want) in [
            (Level::Warn, false, Sev::Warning),
            (Level::Warn, true, Sev::Warning),
            (Level::StrictNew, false, Sev::Warning),
            (Level::StrictNew, true, Sev::Error),
            (Level::Strict, false, Sev::Error),
            (Level::Strict, true, Sev::Error),
        ] {
            s.neo = neo;
            let d = s.diags(level);
            assert_eq!(
                d.len(),
                1,
                "{} alone was expected: {:#?}\n{}",
                code,
                d,
                s.text()
            );
            assert_eq!(d[0].code, code);
            assert_eq!(d[0].sev, want, "{} at {:?}, NEO {}", code, level, neo);
            assert_eq!(build(&s.text(), "t.cbl", level).is_ok(), want != Sev::Error);
        }
    }
}

// ---- what is outside the supported range is refused, with its line ----

#[test]
fn unsupported_constructs_are_errors_with_their_line() {
    let data: [(&str, &str); 16] = [
        ("01  A PIC 9(4) COMP-5.", "COMP-5"),
        ("01  A COMP-1.", "COMP-1"),
        ("01  A PIC XXBXX.", "an alphanumeric-edited item"),
        ("01  A PIC ZZV99.", "V with symbols of editing is not read"),
        ("01  A PIC 9(3)V99 SIGN IS LEADING SEPARATE.", "SIGN"),
        ("01  A PIC X(3) JUSTIFIED RIGHT.", "JUSTIFIED"),
        ("01  A PIC 9(19).", "more than 18 digits"),
        ("01  A PIC A(3).", "PICTURE A(3)"),
        ("66  B RENAMES A.", "level 66"),
        (
            "01  G. 05 E PIC 9 OCCURS 1 TO UNBOUNDED DEPENDING ON N.",
            "UNBOUNDED",
        ),
        ("01  G. 05 E PIC 9 OCCURS 5 INDEXED BY IX.", "INDEXED"),
        ("01  A PIC N(2) VALUE N\"AB\".", "N literals"),
        ("01  A PIC X(2) VALUE NX\"00410042\".", "NX literals"),
        ("01  A PIC X(2) VALUE G\"AB\".", "G literals"),
        ("01  A PIC X(3) VALUE Z\"AB\".", "Z literals"),
        ("01  A PIC X(2) VALUE B\"01\".", "B literals"),
    ];
    for (entry, what) in data {
        let s = src(&["01  N PIC 9 VALUE 1.", entry], &["STOP RUN."]);
        let d = check_source(&s.text(), Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} was let through", entry));
        assert_eq!(d.code, UNSUPPORTED, "{}: {:?}", entry, d);
        assert_eq!(d.sev, Sev::Error);
        assert_eq!(d.line, s.line_of(entry), "{}", entry);
        assert!(
            d.msg.contains(what),
            "{} should name {}: {}",
            entry,
            what,
            d.msg
        );
    }
    let stmts: [(&str, &str); 17] = [
        ("CALL \"SUB\" USING BY VALUE A", "BY VALUE"),
        ("ACCEPT B FROM CONSOLE", "ACCEPT"),
        ("INITIALIZE A REPLACING NUMERIC DATA BY 1", "INITIALIZE"),
        ("UNSTRING B INTO B", "UNSTRING"),
        ("INSPECT B TALLYING A FOR ALL \"X\"", "INSPECT"),
        ("EXEC SQL COMMIT END-EXEC", "EXEC"),
        ("MOVE B(A * 2:2) TO B", "reference modification"),
        ("COMPUTE A = A ** 2", "exponentiation"),
        ("MOVE CORRESPONDING B TO B", "MOVE CORRESPONDING"),
        (
            "EVALUATE A ALSO A WHEN 1 ALSO 1 CONTINUE END-EVALUATE",
            "ALSO",
        ),
        (
            "PERFORM 2 TIMES NEXT SENTENCE END-PERFORM",
            "NEXT SENTENCE other than in place of the statements of an IF",
        ),
        ("SET A TO 1", "SET"),
        ("MOVE FUNCTION LENGTH(B) TO A", "intrinsic functions"),
        ("GO TO P1 P1 DEPENDING ON A", "DEPENDING"),
        ("IF B IS ALPHABETIC CONTINUE END-IF", "ALPHABETIC"),
        ("DISPLAY A UPON SYSERR", "UPON SYSERR"),
        ("SORT A", "SORT"),
    ];
    for (stmt, what) in stmts {
        let s = src(
            &["01  A PIC 9 VALUE 1.", "01  B PIC X(4) VALUE \"ABCD\"."],
            &["@P1", stmt, "STOP RUN."],
        );
        let d = check_source(&s.text(), Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} was let through", stmt));
        assert_eq!(d.code, UNSUPPORTED, "{}: {:?}", stmt, d);
        assert_eq!(d.line, s.line_of(stmt), "{}", stmt);
        assert!(
            d.msg.contains(what),
            "{} should name {}: {}",
            stmt,
            what,
            d.msg
        );
    }
}

// ---- hexadecimal literals ----

#[test]
fn a_hexadecimal_literal_is_an_alphanumeric_literal_to_the_checks() {
    // NEO8, as for "123".
    let s = src(
        &["01  N PIC 9(3).", "01  A PIC X(3)."],
        &[
            "MOVE X\"313233\" TO N",
            "MOVE X\"313233\" TO A",
            "DISPLAY N A",
            "STOP RUN.",
        ],
    );
    let d = s.finds("NEO8", "MOVE X\"313233\" TO N");
    assert!(
        d.msg
            .contains("the alphanumeric literal X\"313233\" is moved to the numeric item N"),
        "{:?}",
        d
    );
    assert_eq!(s.findings("NEO8").len(), 1, "{}", s.text());
    s.clean("NEO5");
    // X"3030" is "00" and X"3130" is "10": a FILE STATUS tested with
    // them has been looked at, and the record is there where they say
    // so. The usual loop, with no finding.
    let usual = |ok: &'static str, eof: &'static str, open: &'static str| Src {
        neo: false,
        files: vec![
            "SELECT F ASSIGN TO \"f.dat\"",
            "    ORGANIZATION IS LINE SEQUENTIAL",
            "    FILE STATUS IS FS.",
        ],
        fd: vec!["FD  F.", "01  REC PIC X(10)."],
        data: vec!["01  FS PIC XX.", ok, eof, "01  W PIC X(10)."],
        body: vec![
            "@P0",
            "OPEN INPUT F",
            open,
            "PERFORM READ-ONE",
            "PERFORM UNTIL FS-EOF",
            "    MOVE REC TO W",
            "    PERFORM READ-ONE",
            "END-PERFORM",
            "CLOSE F",
            "IF FS NOT = X\"3030\" DISPLAY \"CLOSE \" FS END-IF",
            "STOP RUN.",
            "@READ-ONE",
            "READ F",
            "IF NOT FS-OK AND NOT FS-EOF",
            "    STOP RUN",
            "END-IF.",
        ],
    };
    usual(
        "    88  FS-OK VALUE X\"3030\".",
        "    88  FS-EOF VALUE X\"3130\".",
        "IF FS NOT = X\"3030\" STOP RUN END-IF",
    )
    .spotless();
    // Written in hexadecimal on one side and in characters on the other.
    usual(
        "    88  FS-OK VALUE \"00\".",
        "    88  FS-EOF VALUE X\"3130\".",
        "IF FS NOT = \"00\" STOP RUN END-IF",
    )
    .spotless();
    // X"F0F0" is "00" in EBCDIC and not here: the bytes are what is
    // written, so this tests for another status, and the record is not
    // known to be there.
    let ebcdic = usual(
        "    88  FS-OK VALUE X\"F0F0\".",
        "    88  FS-EOF VALUE X\"3130\".",
        "IF FS NOT = X\"3030\" STOP RUN END-IF",
    );
    ebcdic.finds("NEO5", "MOVE REC TO W");
}

#[test]
fn hexadecimal_literals_that_are_not_read_are_refused_with_their_line() {
    // Not a literal of the Language Reference: "An even number of
    // hexadecimal digits must be specified", of "'0' to '9', 'a' to
    // 'f', and 'A' to 'F'", and 320 of them at most.
    let syntax: [(&str, &str); 8] = [
        ("MOVE X\"414\" TO B", "has 3 hexadecimal digits"),
        (
            "MOVE X\"4G\" TO B",
            "'G' in X\"4G\" is not a hexadecimal digit",
        ),
        (
            "MOVE X\"41 42\" TO B",
            "' ' in X\"41 42\" is not a hexadecimal digit",
        ),
        ("MOVE X\"\" TO B", "has no digits"),
        ("MOVE ALL X'' TO B", "has no digits"),
        // Characters, not a number.
        (
            "COMPUTE A = X\"31\" + 1",
            "an operand of arithmetic must be numeric",
        ),
        (
            "PERFORM X\"02\" TIMES CONTINUE END-PERFORM",
            "TIMES must be numeric",
        ),
        (
            "STRING B DELIMITED BY ALL X\"20\" INTO B",
            "cannot be a figurative constant that begins with ALL",
        ),
    ];
    for (stmt, what) in syntax {
        let s = src(
            &["01  A PIC 9 VALUE 1.", "01  B PIC X(4) VALUE \"ABCD\"."],
            &[stmt, "DISPLAY \"NEXT\"", "STOP RUN."],
        );
        let d = check_source(&s.text(), Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} was let through", stmt));
        assert_eq!(d.code, "NEO-SYNTAX", "{}: {:?}", stmt, d);
        assert_eq!(d.sev, Sev::Error);
        assert_eq!(d.line, s.line_of(stmt), "{}", stmt);
        assert!(
            d.msg.contains(what),
            "{} should say {}: {}",
            stmt,
            what,
            d.msg
        );
    }
    // More than 320 digits, continued over six lines: the line is the
    // one the literal begins on. With 320 it is read.
    let head = src(&["01  B PIC X(4)."], &[]).text();
    let first = head.lines().count() as u32 + 1;
    let continued = |pairs: usize| {
        let digits = "41".repeat(pairs);
        let mut text = format!("{}           DISPLAY X\"{}\n", head, &digits[..51]);
        let mut rest = &digits[51..];
        while rest.len() > 60 {
            text.push_str(&format!("      -    \"{}\n", &rest[..60]));
            rest = &rest[60..];
        }
        text.push_str(&format!("      -    \"{}\".\n           STOP RUN.\n", rest));
        text
    };
    let d = check_source(&continued(161), Level::Warn)
        .err()
        .expect("322 digits");
    assert_eq!((d.code, d.line), ("NEO-SYNTAX", first), "{:?}", d);
    assert!(d.msg.contains("has 322 hexadecimal digits"), "{}", d.msg);
    if let Err(d) = check_source(&continued(160), Level::Warn) {
        panic!("320 digits were refused: {}", d);
    }

    // A VALUE that is characters, on a number.
    let s = src(&["01  N PIC 9(2) VALUE X\"3132\"."], &["STOP RUN."]);
    let d = check_source(&s.text(), Level::Warn).err().expect("VALUE");
    assert_eq!((d.code, d.line), ("NEO-SYNTAX", s.line_of("VALUE X")));
    assert!(d.msg.contains("does not fit its PICTURE"), "{}", d.msg);

    // Where a literal is a name, one in hexadecimal is not read.
    let names: [(&str, &str); 2] = [
        (
            "CALL X\"C1C2\"",
            "a hexadecimal literal as the name of a program",
        ),
        (
            "CANCEL X\"C1C2\"",
            "a hexadecimal literal as the name of a program",
        ),
    ];
    for (stmt, what) in names {
        let s = src(&["01  A PIC 9 VALUE 1."], &[stmt, "STOP RUN."]);
        let d = check_source(&s.text(), Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} was let through", stmt));
        assert_eq!(d.code, UNSUPPORTED, "{}: {:?}", stmt, d);
        assert_eq!(d.line, s.line_of(stmt), "{}", stmt);
        assert!(d.msg.contains(what), "{}: {}", stmt, d.msg);
    }
    let base = src(&["01  A PIC 9 VALUE 1."], &["STOP RUN."]).text();
    let d = check_source(
        &base.replace("PROGRAM-ID. T.", "PROGRAM-ID. X\"E3\"."),
        Level::Warn,
    )
    .err()
    .expect("PROGRAM-ID");
    assert_eq!((d.code, d.line), (UNSUPPORTED, 2), "{:?}", d);
    assert!(d
        .msg
        .contains("a hexadecimal literal as the name of a program"));
    let s = Src {
        neo: false,
        files: vec!["SELECT F ASSIGN TO X\"C6\"."],
        fd: vec!["FD  F.", "01  REC PIC X(10)."],
        data: vec!["01  A PIC 9."],
        body: vec!["STOP RUN."],
    };
    let d = check_source(&s.text(), Level::Warn).err().expect("ASSIGN");
    assert_eq!(
        (d.code, d.line),
        (UNSUPPORTED, s.line_of("SELECT F")),
        "{:?}",
        d
    );
    assert!(d
        .msg
        .contains("a hexadecimal literal as the name of a file"));
}

#[test]
fn unsupported_program_structure() {
    let base = src(&["01  A PIC 9 VALUE 1."], &["STOP RUN."]).text();
    let cases: [(String, &str); 6] = [
        (base.replace("       WORKING-STORAGE SECTION.", "       LOCAL-STORAGE SECTION.\n       01  L PIC X.\n       WORKING-STORAGE SECTION."), "LOCAL-STORAGE"),
        (base.replace("PROCEDURE DIVISION.", "PROCEDURE DIVISION RETURNING A."), "RETURNING"),
        (base.replace("       MAIN-PARA.", "       MAIN SECTION 10.\n       MAIN-PARA."), "segment number"),
        (base.replace("       MAIN-PARA.", "       DECLARATIVES.\n       MAIN-PARA."), "DECLARATIVES"),
        (format!("{}       IDENTIFICATION DIVISION.\n       PROGRAM-ID. U.\n       PROCEDURE DIVISION.\n           STOP RUN.\n", base), "more than one program"),
        (
            base.replace("       DATA DIVISION.", "       ENVIRONMENT DIVISION.\n       CONFIGURATION SECTION.\n       SPECIAL-NAMES.\n           DECIMAL-POINT IS COMMA.\n       DATA DIVISION."),
            "SPECIAL-NAMES",
        ),
    ];
    for (text, what) in cases {
        let d = check_source(&text, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} was let through", what));
        assert_eq!(d.code, UNSUPPORTED, "{:?}", d);
        assert!(d.msg.contains(what), "{} expected in: {}", what, d.msg);
        assert!(d.line > 0);
    }
    let files = Src {
        neo: false,
        files: vec!["SELECT F ASSIGN TO \"f\" ORGANIZATION IS RELATIVE."],
        fd: vec!["FD  F.", "01  REC PIC X(10)."],
        data: vec!["01  A PIC 9."],
        body: vec!["STOP RUN."],
    };
    let d = check_source(&files.text(), Level::Warn)
        .err()
        .expect("relative files are refused");
    assert_eq!(d.code, UNSUPPORTED);
    assert!(d.msg.contains("ORGANIZATION RELATIVE"), "{}", d.msg);
}

#[test]
fn syntax_errors_name_their_line() {
    let s = src(
        &["01  A PIC 9 VALUE 1."],
        &["MOVE A TO NOWHERE", "STOP RUN."],
    );
    let d = check_source(&s.text(), Level::Warn)
        .err()
        .expect("an undefined name");
    assert_eq!(d.code, "NEO-SYNTAX");
    assert_eq!(d.line, s.line_of("NOWHERE"));
    assert!(d.msg.contains("NOWHERE"));
}

// ---- the walk itself ----

#[test]
fn a_go_to_inside_performed_paragraphs_does_not_end_the_perform() {
    // Every path through A ends in GO TO, yet the PERFORM returns, and what
    // follows it is still checked.
    let s = src(
        &["01  X PIC 9.", "01  Y PIC 9."],
        &[
            "@P0",
            "PERFORM A THRU A-EXIT",
            "MOVE X TO Y",
            "STOP RUN.",
            "@A",
            "GO TO A-EXIT.",
            "@A-EXIT",
            "EXIT.",
        ],
    );
    s.finds("NEO5", "MOVE X TO Y");
}

#[test]
fn statements_the_walk_cannot_reach_still_get_their_checks() {
    let s = table(&["STOP RUN.", "MOVE 5 TO E(K)"]);
    let built = build(&s.text(), "t.cbl", Level::Warn).expect("builds");
    assert!(
        built.output.cobol.contains("IF K < 1 OR K > 10"),
        "{}",
        built.output.cobol
    );
}

#[test]
fn alter_carries_what_is_known_to_where_the_go_to_now_leads() {
    let s = src(
        &[
            "01  T.",
            "    05  E PIC 9 OCCURS 10 TIMES VALUE 0.",
            "01  I PIC 9(2) VALUE 1.",
        ],
        &[
            "@P0",
            "MOVE 20 TO I",
            "ALTER SWITCH-PARA TO PROCEED TO USE-IT",
            "GO TO SWITCH-PARA.",
            "@SWITCH-PARA",
            "GO TO SAFE-PARA.",
            "@SAFE-PARA",
            "STOP RUN.",
            "@USE-IT",
            "MOVE 1 TO E(I)",
            "STOP RUN.",
        ],
    );
    assert!(s
        .finds("NEO7", "MOVE 1 TO E(I)")
        .msg
        .contains("always outside"));
}

#[test]
fn a_loop_made_with_go_to_comes_to_an_end() {
    // The counter grows each time round; the walk must not grow with it.
    let s = src(
        &[
            "01  N PIC 9(4) VALUE 0.",
            "01  T.",
            "    05  E PIC 9 OCCURS 10 TIMES VALUE 0.",
        ],
        &[
            "@P0",
            "MOVE 1 TO N.",
            "@AGAIN",
            "IF N > 10 STOP RUN.",
            "MOVE 1 TO E(N)",
            "ADD 1 TO N",
            "GO TO AGAIN.",
        ],
    );
    // N is 1 to 10 where it is used, the first time round; later rounds
    // give up the lower bound, so a check is generated.
    let d = s.diags(Level::Warn);
    assert!(
        d.iter().all(|d| !(d.code == "NEO7" && d.sev != Sev::Note)),
        "{:#?}",
        d
    );
}

#[test]
fn neo5_a_loop_that_may_run_no_times_assigns_nothing_for_sure() {
    // N may be 0: the loops below may not run, and A is then read unset.
    let data = [
        "01  N PIC 9 VALUE 0.",
        "01  I PIC 9(2).",
        "01  A PIC 9(3).",
        "01  B PIC 9(3).",
    ];
    for head in [
        "PERFORM VARYING I FROM 1 BY 1 UNTIL I > N",
        "PERFORM N TIMES",
        "PERFORM UNTIL N > 5",
    ] {
        let s = src(
            &data,
            &[
                head,
                "    MOVE 7 TO A",
                "    MOVE 9 TO N",
                "END-PERFORM",
                "MOVE A TO B",
                "STOP RUN.",
            ],
        );
        s.finds("NEO5", "MOVE A TO B");
    }
}

#[test]
fn neo5_a_loop_sure_to_run_once_does_assign() {
    let data = [
        "01  N PIC 9 VALUE 0.",
        "01  I PIC 9(2).",
        "01  A PIC 9(3).",
        "01  B PIC 9(3).",
    ];
    for head in [
        "PERFORM VARYING I FROM 1 BY 1 UNTIL I > 3",
        "PERFORM 2 TIMES",
        "PERFORM WITH TEST AFTER UNTIL N > 5",
        "PERFORM WITH TEST AFTER VARYING I FROM 1 BY 1 UNTIL I > N",
    ] {
        let s = src(
            &data,
            &[
                head,
                "    MOVE 7 TO A",
                "    MOVE 9 TO N",
                "END-PERFORM",
                "MOVE A TO B",
                "STOP RUN.",
            ],
        );
        s.clean("NEO5");
    }
}

// ---- 5, in tables: element by element ----

const UNSET_TABLE: [&str; 9] = [
    "01  T.",
    "    05  E PIC 9(2) OCCURS 5 TIMES.",
    "01  M.",
    "    05  ROW OCCURS 2 TIMES.",
    "        10  CELL PIC 9 OCCURS 3 TIMES.",
    "        10  ROW-SUM PIC 9(3).",
    "01  I PIC 9(2) VALUE 1.",
    "01  J PIC 9(2) VALUE 1.",
    "01  W PIC 9(3).",
];

fn unset(body: &[&'static str]) -> Src {
    let mut b = body.to_vec();
    b.push("STOP RUN.");
    src(&UNSET_TABLE, &b)
}

#[test]
fn neo5_an_element_named_by_a_literal_is_followed_by_itself() {
    let s = unset(&["MOVE 7 TO E(1)", "MOVE E(1) TO W", "MOVE E(2) TO W"]);
    s.finds("NEO5", "MOVE E(2) TO W");
    assert_eq!(
        s.findings("NEO5").len(),
        1,
        "E(1) holds a value, E(2) does not"
    );
}

#[test]
fn neo5_one_element_stored_through_an_item_does_not_set_the_table() {
    // Which element E(I) is, is not known: the others may be unset.
    let s = unset(&[
        "MOVE 7 TO E(I)",
        "MOVE E(I) TO W",
        "MOVE E(3) TO W",
        "MOVE E(J) TO W",
        "DISPLAY T",
    ]);
    s.finds("NEO5", "MOVE E(3) TO W");
    s.finds("NEO5", "MOVE E(J) TO W");
    s.finds("NEO5", "DISPLAY T");
    assert_eq!(
        s.findings("NEO5").len(),
        3,
        "E(I) itself was just stored: {:#?}",
        s.findings("NEO5")
    );
}

#[test]
fn neo5_the_element_just_stored_is_forgotten_when_its_subscript_moves() {
    let s = unset(&["MOVE 7 TO E(I)", "ADD 1 TO I", "MOVE E(I) TO W"]);
    s.finds("NEO5", "MOVE E(I) TO W");
}

#[test]
fn neo5_a_loop_through_part_of_a_table_does_not_set_it() {
    for head in [
        "PERFORM VARYING I FROM 1 BY 1 UNTIL I > 4",
        "PERFORM VARYING I FROM 2 BY 1 UNTIL I > 5",
        "PERFORM VARYING I FROM 1 BY 2 UNTIL I > 5",
        "PERFORM VARYING I FROM 1 BY 1 UNTIL I > J",
    ] {
        let s = unset(&[head, "    MOVE 0 TO E(I)", "END-PERFORM", "MOVE E(5) TO W"]);
        s.finds("NEO5", "MOVE E(5) TO W");
    }
    // Under a condition, or where the store may not happen, neither.
    let s = unset(&[
        "PERFORM VARYING I FROM 1 BY 1 UNTIL I > 5",
        "    IF I NOT = 3",
        "        MOVE 0 TO E(I)",
        "    END-IF",
        "END-PERFORM",
        "MOVE E(3) TO W",
    ]);
    s.finds("NEO5", "MOVE E(3) TO W");
    let s = unset(&[
        "PERFORM VARYING I FROM 1 BY 1 UNTIL I > 5",
        "    COMPUTE E(I) = I * 30",
        "        ON SIZE ERROR CONTINUE",
        "    END-COMPUTE",
        "END-PERFORM",
        "MOVE E(4) TO W",
    ]);
    s.finds("NEO5", "MOVE E(4) TO W");
}

#[test]
fn neo5_a_loop_through_the_whole_table_sets_it() {
    for head in [
        "PERFORM VARYING I FROM 1 BY 1 UNTIL I > 5",
        "PERFORM VARYING I FROM 1 BY 1 UNTIL I >= 6",
        "PERFORM VARYING I FROM 1 BY 1 UNTIL I = 6",
        "PERFORM VARYING I FROM 5 BY -1 UNTIL I < 1",
        "PERFORM VARYING I FROM 5 BY -1 UNTIL I = 0",
    ] {
        let s = unset(&[
            head,
            "    MOVE 0 TO E(I)",
            "    ADD E(I) TO W ON SIZE ERROR CONTINUE END-ADD",
            "END-PERFORM",
            "MOVE E(5) TO W",
            "MOVE E(J) TO W TRUNCATED",
            "DISPLAY T",
        ]);
        // W is read before it is set; nothing is said of the table.
        let about_e: Vec<_> = s
            .findings("NEO5")
            .into_iter()
            .filter(|d| d.msg.starts_with("E") || d.msg.starts_with("T "))
            .collect();
        assert!(about_e.is_empty(), "{}: {:#?}", head, about_e);
    }
}

#[test]
fn neo5_a_loop_fills_a_table_only_by_stores_that_are_sure_to_happen() {
    let data = [
        "01  T.",
        "    05  E PIC 9(3) OCCURS 5.",
        "01  D PIC 9 VALUE 0.",
        "01  I PIC 9(2).",
        "01  W PIC 9(3).",
    ];
    let looped = |store: &[&'static str]| {
        let mut body = vec!["PERFORM VARYING I FROM 1 BY 1 UNTIL I > 5"];
        body.extend_from_slice(store);
        body.extend_from_slice(&["END-PERFORM", "MOVE E(3) TO W", "STOP RUN."]);
        src(&data, &body)
    };
    // A divisor that may be zero, with no ON SIZE ERROR: the statement
    // then stores nothing, and the loop has not filled the table. So
    // with rounding that is PROHIBITED, where the result is not exact.
    for store in [
        &["    COMPUTE E(I) = 9 / D"][..],
        &["    COMPUTE E(I) = 1 + (9 / D)"],
        &["    DIVIDE D INTO 9 GIVING E(I)"],
        &["    DIVIDE 9 BY D GIVING E(I)"],
        &["    COMPUTE E(I) ROUNDED MODE IS PROHIBITED = 1 / 3"],
        &[
            "    COMPUTE E(I) = 9 / D",
            "        ON SIZE ERROR CONTINUE",
            "    END-COMPUTE",
        ],
    ] {
        let s = looped(store);
        let d = s.finds("NEO5", "MOVE E(3) TO W");
        assert!(d.msg.starts_with("E "), "{}", d.msg);
    }
    // Where nothing can keep the statement from storing, it has.
    for store in [
        &["    COMPUTE E(I) = 9 / 3"][..],
        &["    DIVIDE 3 INTO 9 GIVING E(I)"],
        &["    DIVIDE 9 BY 3 GIVING E(I)"],
        &["    COMPUTE E(I) = I + 1"],
    ] {
        looped(store).clean("NEO5");
    }
    // And in a run the table is read with nothing in it.
    let s = looped(&["    COMPUTE E(I) = 9 / D"]);
    let built = build(&s.text(), "unfilled.cbl", Level::Warn).expect("translated");
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("neo5_unfilled");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let run = cobol_neo::interp::run(&built.lowered, &dir);
    assert!(run.error.is_none(), "{:?}", run.error);
    assert_eq!(run.trace.uninitialised, [s.line_of("MOVE E(3) TO W")]);
}

#[test]
fn neo5_two_dimensions_and_performed_paragraphs() {
    let s = src(
        &UNSET_TABLE,
        &[
            "@P0",
            "PERFORM VARYING I FROM 1 BY 1 UNTIL I > 2",
            "    PERFORM VARYING J FROM 1 BY 1 UNTIL J > 3",
            "        MOVE 0 TO CELL(I, J)",
            "    END-PERFORM",
            "    MOVE CELL(I, 2) TO W",
            "    PERFORM SET-SUM",
            "END-PERFORM",
            "MOVE CELL(2, 3) TO W",
            "MOVE ROW-SUM(1) TO W",
            "DISPLAY M",
            "STOP RUN.",
            "@SET-SUM",
            "MOVE 0 TO ROW-SUM(I).",
        ],
    );
    s.clean("NEO5");
    // The inner loop stops one short: the last column is never set.
    let s = src(
        &UNSET_TABLE,
        &[
            "PERFORM VARYING I FROM 1 BY 1 UNTIL I > 2",
            "    PERFORM VARYING J FROM 1 BY 1 UNTIL J > 2",
            "        MOVE 0 TO CELL(I, J)",
            "    END-PERFORM",
            "END-PERFORM",
            "MOVE CELL(1, 3) TO W",
            "STOP RUN.",
        ],
    );
    s.finds("NEO5", "MOVE CELL(1, 3) TO W");
}

#[test]
fn neo5_a_group_element_set_part_by_part() {
    let data = [
        "01  P.",
        "    05  PERSON OCCURS 3 TIMES.",
        "        10  P-NAME PIC X(4).",
        "        10  P-AGE PIC 9(2).",
        "01  I PIC 9 VALUE 2.",
        "01  W PIC X(6).",
    ];
    src(
        &data,
        &[
            "MOVE \"ANNA\" TO P-NAME(I)",
            "MOVE 30 TO P-AGE(I)",
            "MOVE PERSON(I) TO W",
            "STOP RUN.",
        ],
    )
    .clean("NEO5");
    let s = src(
        &data,
        &[
            "MOVE \"ANNA\" TO P-NAME(I)",
            "MOVE PERSON(I) TO W",
            "STOP RUN.",
        ],
    );
    s.finds("NEO5", "MOVE PERSON(I) TO W");
    src(
        &data,
        &[
            "MOVE SPACES TO PERSON(1)",
            "MOVE PERSON(1) TO PERSON(I)",
            "MOVE P-NAME(I) TO W TRUNCATED",
            "STOP RUN.",
        ],
    )
    .clean("NEO5");
}

#[test]
fn neo2_a_perform_that_performs_itself() {
    let s = src(
        &["01  N PIC 9 VALUE 0."],
        &[
            "@P0",
            "PERFORM A",
            "STOP RUN.",
            "@A",
            "IF N < 5",
            "    PERFORM B",
            "END-IF.",
            "@B",
            "PERFORM A.",
            "@C",
            "PERFORM C.",
        ],
    );
    assert!(s
        .finds("NEO2", "PERFORM A.")
        .msg
        .contains("leads back into B"));
    s.finds("NEO2", "PERFORM B");
    s.finds("NEO2", "PERFORM C.");
    assert_eq!(
        s.findings("NEO2").len(),
        3,
        "PERFORM A from P0 is not one: {:#?}",
        s.findings("NEO2")
    );
}

#[test]
fn neo1_a_divisor_that_can_be_zero() {
    let data = [
        "01  A PIC 9(3) VALUE 10.",
        "01  B PIC 9(3) VALUE 0.",
        "01  S PIC S9(3) VALUE 0.",
        "01  C PIC 9(3)V99 VALUE 0.",
    ];
    // Nothing is stored, and nothing says so.
    for stmt in [
        "COMPUTE C ROUNDED = A / B",
        "COMPUTE C ROUNDED = A / (B - 1)",
        "DIVIDE B INTO A GIVING C ROUNDED",
        "DIVIDE A BY S GIVING C TRUNCATED",
    ] {
        let s = src(&data, &[stmt, "STOP RUN."]);
        let d = s.findings("NEO1");
        assert!(
            d.iter()
                .any(|d| d.msg.contains("divisor can be zero") && d.fix.contains("ON SIZE ERROR")),
            "{}: {:#?}",
            stmt,
            d
        );
    }
    // Caught, tested for, or not a variable at all.
    src(
        &data,
        &[
            "COMPUTE C ROUNDED = A / B",
            "    ON SIZE ERROR DISPLAY \"NO DIVISOR\"",
            "END-COMPUTE",
            "IF B NOT = 0",
            "    COMPUTE C ROUNDED = A / B",
            "END-IF",
            "IF B > 0",
            "    DIVIDE B INTO A GIVING C ROUNDED",
            "END-IF",
            "COMPUTE C ROUNDED = A / 7",
            "COMPUTE C ROUNDED = A / (B + 1)",
            "STOP RUN.",
        ],
    )
    .clean("NEO1");
}

#[test]
fn neo5_a_store_that_may_not_happen_sets_nothing_for_sure() {
    // With ON SIZE ERROR the receiver is left alone when the result does
    // not fit; with a divisor of zero, whether or not anything catches it.
    let data = [
        "01  A PIC 9(3) VALUE 999.",
        "01  B PIC 9 VALUE 0.",
        "01  C PIC 9(3).",
        "01  W PIC 9(3).",
    ];
    let s = src(
        &data,
        &[
            "COMPUTE C = A * 2",
            "    ON SIZE ERROR DISPLAY \"TOO BIG\"",
            "END-COMPUTE",
            "MOVE C TO W",
            "STOP RUN.",
        ],
    );
    s.finds("NEO5", "MOVE C TO W");
    let s = src(
        &data,
        &[
            "DIVIDE B INTO A GIVING C TRUNCATED",
            "MOVE C TO W",
            "STOP RUN.",
        ],
    );
    s.finds("NEO5", "MOVE C TO W");
    // The handler stores, or leaves: then C holds a value afterwards.
    src(
        &data,
        &[
            "COMPUTE C = A * 2",
            "    ON SIZE ERROR MOVE 0 TO C",
            "END-COMPUTE",
            "MOVE C TO W",
            "STOP RUN.",
        ],
    )
    .clean("NEO5");
    src(
        &data,
        &[
            "COMPUTE C = A * 2",
            "    ON SIZE ERROR STOP RUN",
            "END-COMPUTE",
            "MOVE C TO W",
            "STOP RUN.",
        ],
    )
    .clean("NEO5");
    src(
        &data,
        &["COMPUTE C TRUNCATED = A * 2", "MOVE C TO W", "STOP RUN."],
    )
    .clean("NEO5");
}

#[test]
fn neo1_a_counter_too_small_for_its_loop() {
    // I never gets past 9, so I > 9 never holds: the loop does not end.
    let s = src(
        &["01  I PIC 9.", "01  T PIC 9(4) VALUE 0."],
        &[
            "PERFORM VARYING I FROM 1 BY 1 UNTIL I > 9",
            "    ADD 1 TO T ON SIZE ERROR CONTINUE END-ADD",
            "END-PERFORM",
            "STOP RUN.",
        ],
    );
    assert!(s.finds("NEO1", "PERFORM VARYING I").msg.contains("BY step"));
    src(
        &["01  I PIC 9(2).", "01  T PIC 9(4) VALUE 0."],
        &[
            "PERFORM VARYING I FROM 1 BY 1 UNTIL I > 9",
            "    ADD 1 TO T ON SIZE ERROR CONTINUE END-ADD",
            "END-PERFORM",
            "STOP RUN.",
        ],
    )
    .spotless();
}

#[test]
fn neo2_a_loop_whose_statements_move_its_counter() {
    let data = ["01  I PIC 9(2).", "01  N PIC 9(4) VALUE 0."];
    let s = src(
        &data,
        &[
            "@P0",
            "PERFORM VARYING I FROM 1 BY 1 UNTIL I > 5",
            "    PERFORM RESET-IT",
            "END-PERFORM",
            "STOP RUN.",
            "@RESET-IT",
            "MOVE 1 TO I.",
        ],
    );
    assert!(s
        .finds("NEO2", "PERFORM VARYING I")
        .msg
        .contains("its own counter"));
    src(
        &data,
        &[
            "PERFORM VARYING I FROM 1 BY 1 UNTIL I > 5",
            "    ADD I TO N ON SIZE ERROR CONTINUE END-ADD",
            "END-PERFORM",
            "STOP RUN.",
        ],
    )
    .clean("NEO2");
}

#[test]
fn neo1_a_range_with_a_fraction_is_used() {
    // The rate is at most 0.2000 once tested, so the product fits.
    let data = [
        "01  AMOUNT PIC 9(5)V99 VALUE 100.",
        "01  RATE PIC 9V9(4) VALUE 0.05.",
        "01  S PIC S9(5)V99 VALUE 0.",
        "01  OUT-A PIC 9(5)V99.",
    ];
    let s = src(
        &data,
        &["COMPUTE OUT-A ROUNDED = AMOUNT * RATE", "STOP RUN."],
    );
    s.finds("NEO1", "COMPUTE OUT-A ROUNDED");
    src(
        &data,
        &[
            "IF RATE <= 0.2",
            "    COMPUTE OUT-A ROUNDED = AMOUNT * RATE",
            "END-IF",
            "IF RATE < 0.99995",
            "    COMPUTE OUT-A ROUNDED = AMOUNT * RATE",
            "END-IF",
            "STOP RUN.",
        ],
    )
    .clean("NEO1");
    // A sign test is a test against zero.
    let s = src(&data, &["MOVE S TO OUT-A", "STOP RUN."]);
    s.finds("NEO1", "MOVE S TO OUT-A");
    src(
        &data,
        &[
            "IF S IS NOT NEGATIVE",
            "    MOVE S TO OUT-A",
            "END-IF",
            "IF S IS NEGATIVE",
            "    CONTINUE",
            "ELSE",
            "    MOVE S TO OUT-A",
            "END-IF",
            "IF S >= 0.005",
            "    MOVE S TO OUT-A",
            "END-IF",
            "STOP RUN.",
        ],
    )
    .clean("NEO1");
}

#[test]
fn return_code_is_an_item_every_program_has() {
    let s = src(
        &["01  A PIC 9 VALUE 1."],
        &["MOVE 8 TO RETURN-CODE", "STOP RUN."],
    );
    s.spotless();
    let built = build(&s.text(), "t.cbl", Level::Strict).unwrap();
    assert!(
        built
            .output
            .cobol
            .contains("           MOVE 8 TO RETURN-CODE\n"),
        "{}",
        built.output.cobol
    );
    // It is not described in the COBOL that is written.
    assert_eq!(built.output.cobol.matches("RETURN-CODE").count(), 1);
    assert_eq!(
        cobol_neo::interp::run(&built.lowered, std::path::Path::new(".")).code,
        8
    );

    // PIC S9(4) BINARY: it is read and stored like any such item, and the
    // checks say what they say of one.
    let s = src(
        &[
            "01  A PIC 9 VALUE 1.",
            "01  WIDE PIC 9(6) VALUE 123456.",
            "01  UNSET PIC 9(4).",
            "01  KEPT PIC S9(4) VALUE 0.",
        ],
        &[
            "MOVE RETURN-CODE TO KEPT",
            "MOVE RETURN-CODE TO A",
            "MOVE WIDE TO RETURN-CODE",
            "MOVE UNSET TO RETURN-CODE",
            "ADD 1 TO RETURN-CODE",
            "    ON SIZE ERROR CONTINUE",
            "END-ADD",
            "IF RETURN-CODE > 4 OR RETURN-CODE IS NEGATIVE",
            "    COMPUTE RETURN-CODE = KEPT / 2",
            "END-IF",
            "STOP RUN.",
        ],
    );
    let neo1: Vec<u32> = s.findings("NEO1").iter().map(|d| d.line).collect();
    assert_eq!(
        neo1,
        [
            s.line_of("MOVE RETURN-CODE TO A"),
            s.line_of("MOVE RETURN-CODE TO A"),
            s.line_of("MOVE WIDE TO RETURN-CODE"),
            s.line_of("COMPUTE RETURN-CODE = KEPT / 2"),
        ],
        "{:#?}",
        s.findings("NEO1")
    );
    assert!(
        s.findings("NEO1")[2]
            .msg
            .contains("RETURN-CODE (PIC S9(4) BINARY) holds 4 integer digits"),
        "{}",
        s.findings("NEO1")[2].msg
    );
    // Reading it is no read of unset storage: it is zero when a run starts.
    let neo5: Vec<u32> = s.findings("NEO5").iter().map(|d| d.line).collect();
    assert_eq!(neo5, [s.line_of("MOVE UNSET TO RETURN-CODE")]);

    // What the IBM compiler and GnuCOBOL lay out differently is refused.
    for (stmt, what) in [
        ("DISPLAY RETURN-CODE", "DISPLAY of RETURN-CODE"),
        ("DISPLAY \"RC \" RETURN-CODE", "DISPLAY of RETURN-CODE"),
        (
            "MOVE RETURN-CODE TO X",
            "MOVE of RETURN-CODE to an item that is not numeric",
        ),
        (
            "CALL \"SUB\" USING RETURN-CODE",
            "RETURN-CODE as an argument of CALL",
        ),
        (
            "CALL \"SUB\" USING BY CONTENT RETURN-CODE",
            "RETURN-CODE as an argument of CALL",
        ),
    ] {
        let s = src(
            &["01  A PIC 9 VALUE 1.", "01  X PIC X(4)."],
            &[stmt, "STOP RUN."],
        );
        let d = check_source(&s.text(), Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("{} was let through", stmt));
        assert!(
            d.code == UNSUPPORTED && d.msg.contains(what),
            "{}: {:?}",
            stmt,
            d
        );
        assert_eq!(d.line, s.line_of(stmt));
    }
    // And it cannot be described: the name is the compiler's.
    let s = src(&["01  RETURN-CODE PIC 9."], &["STOP RUN."]);
    assert!(check_source(&s.text(), Level::Warn).is_err());
}

#[test]
fn a_name_is_a_paragraph_or_data_not_both() {
    let s = src(
        &["01  TOTAL-UP PIC 9 VALUE 1."],
        &[
            "@P0",
            "PERFORM TOTAL-UP",
            "STOP RUN.",
            "@TOTAL-UP",
            "CONTINUE.",
        ],
    );
    let d = check_source(&s.text(), Level::Warn).err().expect("refused");
    assert!(
        d.code == "NEO-SYNTAX"
            && d.msg.contains("TOTAL-UP")
            && d.line == s.line_of("       TOTAL-UP."),
        "{:?}",
        d
    );
}

// ---- 5: the record after a READ ----

fn reading(body: &[&'static str]) -> Src {
    let mut b = vec!["@P0", "OPEN INPUT F", "IF NOT FS-OK STOP RUN END-IF"];
    b.extend_from_slice(body);
    Src {
        neo: false,
        files: vec![
            "SELECT F ASSIGN TO \"f.dat\"",
            "    ORGANIZATION IS LINE SEQUENTIAL",
            "    FILE STATUS IS FS.",
        ],
        fd: vec!["FD  F.", "01  REC PIC X(10)."],
        data: vec![
            "01  FS PIC XX.",
            "    88  FS-OK VALUE \"00\".",
            "    88  FS-EOF VALUE \"10\".",
            "01  W PIC X(10).",
            "01  INTO-W PIC X(10).",
        ],
        body: b,
    }
}

#[test]
fn neo5_the_record_is_not_there_until_the_read_is_known_to_have_found_one() {
    // Straight after a READ nothing says it found a record.
    let s = reading(&["READ F", "MOVE REC TO W", "STOP RUN."]);
    s.finds("NEO5", "MOVE REC TO W");
    // At the end of the file there is none, whatever was read before.
    let s = reading(&[
        "READ F",
        "IF FS-OK",
        "    MOVE REC TO W",
        "END-IF",
        "READ F",
        "IF FS-EOF",
        "    MOVE REC TO W TRUNCATED",
        "END-IF",
        "STOP RUN.",
    ]);
    assert_eq!(s.findings("NEO5").len(), 1, "{:#?}", s.findings("NEO5"));
    s.finds("NEO5", "MOVE REC TO W TRUNCATED");
    let s = reading(&[
        "READ F",
        "    AT END MOVE REC TO W",
        "END-READ",
        "STOP RUN.",
    ]);
    s.finds("NEO5", "AT END MOVE REC TO W");
    // An error that is not the end leaves none either.
    let s = reading(&[
        "READ F",
        "IF NOT FS-EOF",
        "    MOVE REC TO W",
        "END-IF",
        "STOP RUN.",
    ]);
    s.finds("NEO5", "MOVE REC TO W");
    // INTO is filled only when the record is.
    let s = reading(&["READ F INTO INTO-W", "MOVE INTO-W TO W", "STOP RUN."]);
    s.finds("NEO5", "MOVE INTO-W TO W");
}

#[test]
fn neo5_quiet_where_the_read_is_known_to_have_found_a_record() {
    for body in [
        // The usual loop: errors stop the run, the end stops the loop.
        vec![
            "PERFORM READ-ONE",
            "PERFORM UNTIL FS-EOF",
            "    MOVE REC TO W",
            "    PERFORM READ-ONE",
            "END-PERFORM",
            "STOP RUN.",
            "@READ-ONE",
            "READ F",
            "IF NOT FS-OK AND NOT FS-EOF",
            "    STOP RUN",
            "END-IF.",
        ],
        vec![
            "READ F",
            "IF FS = \"00\"",
            "    MOVE REC TO W",
            "END-IF",
            "STOP RUN.",
        ],
        vec![
            "READ F",
            "IF FS NOT = \"00\"",
            "    STOP RUN",
            "END-IF",
            "MOVE REC TO W",
            "STOP RUN.",
        ],
        vec![
            "READ F",
            "    NOT AT END MOVE REC TO W",
            "END-READ",
            "STOP RUN.",
        ],
        vec![
            "READ F",
            "EVALUATE FS",
            "    WHEN \"00\" MOVE REC TO W",
            "    WHEN \"10\" CONTINUE",
            "    WHEN OTHER STOP RUN",
            "END-EVALUATE",
            "STOP RUN.",
        ],
        vec![
            "READ F",
            "EVALUATE TRUE",
            "    WHEN FS-OK MOVE REC TO W",
            "    WHEN OTHER CONTINUE",
            "END-EVALUATE",
            "STOP RUN.",
        ],
        vec![
            "READ F INTO INTO-W",
            "IF FS-OK",
            "    MOVE INTO-W TO W",
            "    MOVE REC TO W",
            "END-IF",
            "STOP RUN.",
        ],
        vec![
            "READ F",
            "IF FS-EOF OR NOT FS-OK",
            "    STOP RUN",
            "END-IF",
            "MOVE REC TO W",
            "STOP RUN.",
        ],
    ] {
        let s = reading(&body);
        let about: Vec<_> = s.findings("NEO5");
        assert!(about.is_empty(), "{:?}: {:#?}", body, about);
    }
}

#[test]
fn neo5_a_file_with_no_status_goes_on_only_with_a_record() {
    // With no FILE STATUS an error stops the run, and so does the end of
    // the file unless AT END takes it.
    let mut s = reading(&[
        "READ F",
        "    AT END GO TO DONE",
        "END-READ",
        "MOVE REC TO W.",
        "@DONE",
        "STOP RUN.",
    ]);
    s.files = vec![
        "SELECT F ASSIGN TO \"f.dat\"",
        "    ORGANIZATION IS LINE SEQUENTIAL.",
    ];
    s.body = vec![
        "@P0",
        "OPEN INPUT F",
        "READ F",
        "    AT END GO TO DONE",
        "END-READ",
        "MOVE REC TO W.",
        "@DONE",
        "STOP RUN.",
    ];
    s.clean("NEO5");
    s.body = vec![
        "@P0",
        "OPEN INPUT F",
        "READ F",
        "    AT END DISPLAY \"END\"",
        "END-READ",
        "MOVE REC TO W",
        "STOP RUN.",
    ];
    s.finds("NEO5", "MOVE REC TO W");
}

#[test]
fn text_cut_at_column_72_is_reported() {
    let src = "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. CUT.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n       01  TOTAL-AMOUNT PIC 9(4) VALUE 1.\n       01  OTHER-AMOUNT PIC 9(4) VALUE 2.                               PAY00010\n       PROCEDURE DIVISION.\n       MAIN-PARA.\n           IF TOTAL-AMOUNT = 1 DISPLAY \"ONE\" ELSE DISPLAY \"NOT ONE, BUT\" OTHER-AMOUNT\n           END-IF.\n           DISPLAY TOTAL-AMOUNT                                          UPON X.\n           STOP RUN.\n";
    let c = cobol_neo::check_source(src, cobol_neo::diag::Level::Warn).unwrap();
    let cut: Vec<u32> = c
        .analysis
        .diags
        .iter()
        .filter(|d| d.msg.contains("column 72"))
        .map(|d| d.line)
        .collect();
    assert_eq!(
        cut,
        [9, 11],
        "the cut line, and not the sequence number in 73 to 80"
    );
}

#[test]
fn a_tab_that_takes_text_past_column_72_is_named() {
    // A tab goes on to the next multiple of 8 columns, as GnuCOBOL takes
    // it. Two of them before a data description written for a tab of 4
    // push its PICTURE past column 72.
    let data = "\t\t     05  B                                       PIC X(25).\n";
    let program = |procedure: &str| {
        format!(
            "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. TABS.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n       01  REC.\n           05  A                                       PIC 9(09).\n{}{}           STOP RUN.\n",
            data, procedure
        )
    };
    // The period was cut off with the rest: the error comes at the next
    // line, and is told where to look.
    let src = program("       PROCEDURE DIVISION.\n           MOVE 1 TO A.\n");
    let d = match cobol_neo::check_source(&src, Level::Warn) {
        Err(d) => d,
        Ok(_) => panic!("read all the same"),
    };
    assert_eq!(d.line, 8);
    assert!(
        d.fix.contains("line 7 has text after column 72"),
        "{}",
        d.fix
    );
    assert!(d.fix.contains("tab character"), "{}", d.fix);
    // With no tab, the same error is told of the line and not of a tab.
    let spaces = src.replace("\t\t", "                ");
    let d = match cobol_neo::check_source(&spaces, Level::Warn) {
        Err(d) => d,
        Ok(_) => panic!("read all the same"),
    };
    assert!(
        d.fix.contains("line 7 has text after column 72"),
        "{}",
        d.fix
    );
    assert!(!d.fix.contains("tab"), "{}", d.fix);
    // Where what is cut off is not missed, the line gets the warning,
    // and the warning names the tab.
    let src = "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. TABS.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n       01  A PIC 9 VALUE 1.\n       PROCEDURE DIVISION.\n           DISPLAY A\t\t\t\t\t\t\t  UPON X.\n           STOP RUN.\n";
    let c = cobol_neo::check_source(src, Level::Warn).unwrap();
    let cut: Vec<&Diag> = c
        .analysis
        .diags
        .iter()
        .filter(|d| d.msg.contains("column 72"))
        .collect();
    assert_eq!(cut.len(), 1);
    assert_eq!(cut[0].line, 7);
    assert!(cut[0].fix.contains("tab character"), "{}", cut[0].fix);
    // A tab that leaves the text before column 73 is as good as spaces.
    let src = "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. TABS.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n\t01  A PIC 9 VALUE 1.\n       PROCEDURE DIVISION.\n\t    DISPLAY A.\n\t    STOP RUN.\n";
    let c = cobol_neo::check_source(src, Level::Warn).unwrap();
    assert!(c.analysis.diags.is_empty(), "{:#?}", c.analysis.diags);
}

#[test]
fn neo3_lets_an_unvalidated_record_out_by_write_from_and_no_other_way() {
    let src = "       IDENTIFICATION DIVISION.
       PROGRAM-ID. WF IS NEO PROGRAM.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT OUT-F ASSIGN TO \"out.dat\"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS.
       DATA DIVISION.
       FILE SECTION.
       FD  OUT-F.
       01  OUT-REC PIC X(4).
       WORKING-STORAGE SECTION.
       01  FS PIC XX.
       01  IN-REC UNTRUSTED.
           05  IN-N PIC 9(4) RANGE 1 THRU 500.
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN OUTPUT OUT-F.
           IF FS NOT = \"00\" STOP RUN END-IF.
           MOVE \"0042\" TO IN-REC.
           WRITE OUT-REC FROM IN-REC.
           IF FS NOT = \"00\" STOP RUN END-IF.
           MOVE IN-REC TO OUT-REC.
           VALIDATE IN-REC
               INVALID DISPLAY \"BAD\"
               NOT INVALID
                   WRITE OUT-REC FROM IN-REC
                   IF FS NOT = \"00\" STOP RUN END-IF
           END-VALIDATE.
           CLOSE OUT-F.
           IF FS NOT = \"00\" STOP RUN END-IF.
           STOP RUN.
";
    let c = cobol_neo::check_source(src, cobol_neo::diag::Level::Warn).unwrap();
    let lines: Vec<u32> = c
        .analysis
        .diags
        .iter()
        .filter(|d| d.code == "NEO3")
        .map(|d| d.line)
        .collect();
    assert_eq!(
        lines,
        [24],
        "the MOVE, not the WRITE FROM: {:#?}",
        c.analysis.diags
    );
}

/// A program that reads a file with its own end-of-file switch. `sel` is
/// the rest of the SELECT, `data` more WORKING-STORAGE, `body` the
/// statements after the OPEN.
fn switched(sel: &str, data: &str, body: &str) -> Vec<(String, u32)> {
    let text = format!(
        "       IDENTIFICATION DIVISION.
       PROGRAM-ID. SW.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT IN-F ASSIGN TO \"in.dat\"
               ORGANIZATION IS LINE SEQUENTIAL{}.
       DATA DIVISION.
       FILE SECTION.
       FD  IN-F.
       01  IN-REC PIC X(4).
       WORKING-STORAGE SECTION.
       01  FS PIC XX.
       01  W PIC X(4).
{}       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN INPUT IN-F.
{}           STOP RUN.
",
        sel, data, body
    );
    let c = cobol_neo::check_source(&text, cobol_neo::diag::Level::Warn).unwrap();
    c.analysis
        .diags
        .iter()
        .filter(|d| d.code == "NEO5")
        .map(|d| (d.msg.clone(), d.line))
        .collect()
}

const SWITCH: &str = "       01  EOF-SW PIC X VALUE \"N\".\n           88  AT-EOF VALUE \"Y\".\n";

#[test]
fn neo5_quiet_on_a_loop_that_ends_on_its_own_switch() {
    // No FILE STATUS: an error stops the run, so the switch says it all.
    let priming = "           READ IN-F AT END MOVE \"Y\" TO EOF-SW END-READ.
           PERFORM UNTIL EOF-SW = \"Y\"
               MOVE IN-REC TO W
               READ IN-F AT END MOVE \"Y\" TO EOF-SW END-READ
           END-PERFORM.
";
    assert_eq!(switched("", SWITCH, priming), []);
    // The level-88 name, SET, and the test inside the loop.
    let inside = "           PERFORM UNTIL AT-EOF
               READ IN-F INTO W AT END SET AT-EOF TO TRUE END-READ
               IF NOT AT-EOF
                   DISPLAY IN-REC W
               END-IF
           END-PERFORM.
";
    assert_eq!(switched("", SWITCH, inside), []);
    // With a FILE STATUS that is tested for an error first.
    let careful = "           IF FS NOT = \"00\" STOP RUN END-IF.
           READ IN-F AT END MOVE \"Y\" TO EOF-SW END-READ.
           IF FS NOT = \"00\" AND FS NOT = \"10\" STOP RUN END-IF.
           PERFORM UNTIL EOF-SW = \"Y\"
               MOVE IN-REC TO W
               READ IN-F AT END MOVE \"Y\" TO EOF-SW END-READ
               IF FS NOT = \"00\" AND FS NOT = \"10\" STOP RUN END-IF
           END-PERFORM.
";
    assert_eq!(
        switched("\n               FILE STATUS IS FS", SWITCH, careful),
        []
    );
}

#[test]
fn neo5_a_switch_is_believed_only_as_far_as_it_holds() {
    let lines = |sel: &str, body: &str| -> Vec<u32> {
        switched(sel, SWITCH, body)
            .into_iter()
            .map(|(_, l)| l)
            .collect()
    };
    // The switch is put back after the READ: it says nothing of the record.
    let reset = "           READ IN-F AT END MOVE \"Y\" TO EOF-SW END-READ.
           MOVE \"N\" TO EOF-SW.
           IF EOF-SW NOT = \"Y\"
               MOVE IN-REC TO W
           END-IF.
";
    assert_eq!(lines("", reset), [23]);
    // Another READ, with no AT END that sets it.
    let again = "           READ IN-F AT END MOVE \"Y\" TO EOF-SW END-READ.
           IF EOF-SW NOT = \"Y\"
               READ IN-F AT END DISPLAY \"END\" END-READ
               MOVE IN-REC TO W
           END-IF.
";
    assert_eq!(lines("", again), [23]);
    // A FILE STATUS that may tell of an error, never looked at: after an
    // error the switch is as it was and the record was not read.
    let unseen = "           READ IN-F AT END MOVE \"Y\" TO EOF-SW END-READ.
           IF EOF-SW NOT = \"Y\"
               MOVE IN-REC TO W
           END-IF.
";
    assert_eq!(lines("\n               FILE STATUS IS FS", unseen), [23]);
    // AT END sets it to what it already was: it tells nothing apart.
    let same = "           MOVE \"Y\" TO EOF-SW.
           READ IN-F AT END MOVE \"Y\" TO EOF-SW END-READ.
           IF EOF-SW NOT = \"N\"
               MOVE IN-REC TO W
           END-IF.
";
    assert_eq!(lines("", same), [23]);
    // The test is of some other value.
    let other = "           READ IN-F AT END MOVE \"Y\" TO EOF-SW END-READ.
           IF EOF-SW NOT = \"X\"
               MOVE IN-REC TO W
           END-IF.
";
    assert_eq!(lines("", other), [22]);
}

#[test]
fn neo3_comparing_an_unvalidated_number_is_a_use() {
    // A comparison takes the digits of a numeric item as a number; if
    // they are not digits, what happens is not defined. Text is looked at.
    let s = input(&[
        "IF QTY > 100 DISPLAY \"BIG\" END-IF",
        "IF QTY IS ZERO DISPLAY \"NONE\" END-IF",
        "EVALUATE QTY WHEN 1 THRU 9 DISPLAY \"FEW\" END-EVALUATE",
        "IF NAME = SPACES DISPLAY \"NO NAME\" END-IF",
        "IF QTY IS NUMERIC DISPLAY \"NUMERIC\" END-IF",
        "DISPLAY QTY NAME",
    ]);
    s.finds("NEO3", "IF QTY > 100");
    s.finds("NEO3", "IF QTY IS ZERO");
    s.finds("NEO3", "EVALUATE QTY");
    let lines: Vec<u32> = s.findings("NEO3").iter().map(|d| d.line).collect();
    for looked in ["IF NAME = SPACES", "IF QTY IS NUMERIC", "DISPLAY QTY NAME"] {
        assert!(!lines.contains(&s.line_of(looked)), "{} is a look", looked);
    }
}

#[test]
fn neo5_validate_reads_the_numbers_it_tests() {
    let s = src(
        &[
            "01  REC UNTRUSTED.",
            "    05  QTY PIC 9(3) RANGE 1 THRU 500.",
            "    05  NAME PIC X(10).",
        ],
        &[
            "VALIDATE REC",
            "    INVALID DISPLAY \"BAD\"",
            "END-VALIDATE",
            "MOVE \"042\" TO QTY",
            "VALIDATE REC",
            "    INVALID DISPLAY \"BAD AGAIN\"",
            "END-VALIDATE",
            "STOP RUN.",
        ],
    );
    let lines: Vec<u32> = s.findings("NEO5").iter().map(|d| d.line).collect();
    assert_eq!(
        lines,
        [s.line_of("VALIDATE REC")],
        "the first VALIDATE only"
    );
}
