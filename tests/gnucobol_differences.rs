// SPDX-License-Identifier: AGPL-3.0-only
//! Where GnuCOBOL 3.2 and the reference interpreter part. The differential
//! tests found these; the generated tests stay away from them, and the
//! README lists them. Each test here shows one difference as it stands, so
//! that a GnuCOBOL that behaves otherwise is noticed.
mod common;

use cobol_neo::diag::Level;

fn source(data: &[&str], body: &[&str]) -> String {
    let mut src = String::from(
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. DIFFERS.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n",
    );
    for l in data {
        src.push_str(&format!("       {}\n", l));
    }
    src.push_str("       PROCEDURE DIVISION.\n       MAIN-PARA.\n");
    for l in body {
        src.push_str(&format!("           {}\n", l));
    }
    src.push_str("           STOP RUN.\n");
    assert!(
        src.lines().all(|l| l.len() <= 72),
        "a line of the test program passes column 72"
    );
    src
}

/// What a program displays in the reference interpreter and, translated,
/// under GnuCOBOL.
fn both(name: &str, data: &[&str], body: &[&str]) -> (String, String) {
    let src = source(data, body);
    let built = cobol_neo::build(&src, name, Level::Warn).unwrap_or_else(|d| panic!("{:#?}", d));
    let dir = common::workdir(name);
    let (rd, gd) = (dir.join("reference"), dir.join("gnucobol"));
    std::fs::create_dir_all(&rd).unwrap();
    std::fs::create_dir_all(&gd).unwrap();
    let r = common::run_reference(&built.lowered, &rd, &[]);
    let g = common::run_cobol(&built.output.cobol, &gd, &[]);
    (
        String::from_utf8_lossy(&r.stdout).into_owned(),
        String::from_utf8_lossy(&g.stdout).into_owned(),
    )
}

/// What the program displays compiled by GnuCOBOL as it is written, with
/// no translation.
fn untranslated(name: &str, data: &[&str], body: &[&str]) -> String {
    let dir = common::workdir(&format!("{}-as-written", name));
    let g = common::run_cobol(&source(data, body), &dir, &[]);
    String::from_utf8_lossy(&g.stdout).into_owned()
}

/// ADD or SUBTRACT of one operand into a COMP-3 item, with ROUNDED and no
/// MODE: GnuCOBOL 3.2 cuts the fraction off instead of rounding. Literals
/// alone count as one operand, since the compiler adds them up first. A
/// zoned receiver, a MODE, GIVING and COMPUTE all round.
///
/// This one does not reach a translated program: COBOL Neo writes the
/// rounding mode out on such a statement, and GnuCOBOL then rounds.
#[test]
fn rounded_is_ignored_adding_one_operand_to_comp_3() {
    let data = [
        "01  P PIC 9 COMP-3 VALUE 2.",
        "01  Z PIC 9 VALUE 2.",
        "01  Q PIC 9 COMP-3 VALUE 2.",
        "01  M PIC 9 COMP-3 VALUE 2.",
        "01  C PIC 9 COMP-3 VALUE 2.",
    ];
    let body = [
        "SUBTRACT 0.333 FROM P ROUNDED",
        "SUBTRACT 0.333 FROM Z ROUNDED",
        "ADD 0.25 0.25 TO Q ROUNDED",
        "SUBTRACT 0.333 FROM M ROUNDED MODE IS NEAREST-AWAY-FROM-ZERO",
        "COMPUTE C ROUNDED = C - 0.333",
        "DISPLAY P \" \" Z \" \" Q \" \" M \" \" C",
    ];
    let as_written = untranslated("differs-rounded", &data, &body);
    assert_eq!(
        as_written, "1 2 2 2 2\n",
        "GnuCOBOL 3.2: no rounding into COMP-3 in the first and third"
    );
    let (r, g) = both("differs-rounded", &data, &body);
    assert_eq!(r, "2 2 3 2 2\n", "1.667 rounds to 2, and 2.5 to 3");
    assert_eq!(g, r, "the translation rounds under GnuCOBOL too");
    let built = cobol_neo::build(&source(&data, &body), "t.cbl", Level::Warn).unwrap();
    let cobol = built.output.cobol;
    assert!(
        cobol.contains("SUBTRACT 0.333 FROM P ROUNDED MODE IS NEAREST-AWAY-FROM-ZERO"),
        "{}",
        cobol
    );
    assert!(
        cobol.contains("SUBTRACT 0.333 FROM Z ROUNDED\n"),
        "a zoned receiver is left as written:\n{}",
        cobol
    );
    assert!(
        cobol.contains("COMPUTE C ROUNDED = C - 0.333\n"),
        "COMPUTE is left as written:\n{}",
        cobol
    );
}

/// A COMP-3 item of an even number of digits has room for one more in its
/// bytes. MOVE, and ADD or SUBTRACT of one operand, can leave a digit there
/// under GnuCOBOL 3.2. The value read back is the same (the digit is
/// ignored); the bytes are not, which a group move or a file would show.
#[test]
fn comp_3_of_even_length_keeps_a_digit_in_its_bytes() {
    let (r, g) = both(
        "differs-even",
        &[
            "01  G.",
            "    05  P PIC S9(2) COMP-3 VALUE 5.",
            "01  H.",
            "    05  Q PIC S9(2) COMP-3 VALUE 5.",
            "01  W PIC S9(4).",
        ],
        &[
            "ADD 123 TO P",
            "COMPUTE Q = Q + 123",
            "MOVE P TO W",
            "DISPLAY P \" \" Q \" \" W",
            "IF G = H DISPLAY \"SAME BYTES\" END-IF",
            "MOVE 123 TO P",
            "MOVE 23 TO Q",
            "IF G = H DISPLAY \"SAME BYTES AFTER MOVE\" END-IF",
        ],
    );
    assert_eq!(
        r, "+28 +28 +0028\nSAME BYTES\nSAME BYTES AFTER MOVE\n",
        "128 and 123 cut to two digits"
    );
    assert_eq!(
        g, "+28 +28 +0028\n",
        "GnuCOBOL 3.2: the same values, but a third digit in the bytes"
    );
}

/// ROUNDED MODE IS PROHIBITED: a result that fits exactly is stored. Under
/// GnuCOBOL 3.2 the item is left alone whenever the expression has more
/// fraction digits than the item, even if they are all zero.
#[test]
fn prohibited_refuses_an_exact_result() {
    let (r, g) = both(
        "differs-prohibited",
        &[
            "01  A PIC 9V9 VALUE 5.5.",
            "01  R PIC 99 VALUE 10.",
            "01  S PIC 99 VALUE 10.",
            "01  T PIC 99 VALUE 10.",
        ],
        &[
            "COMPUTE R ROUNDED MODE IS PROHIBITED = A * 2",
            "COMPUTE S ROUNDED MODE IS PROHIBITED = A",
            "COMPUTE T ROUNDED MODE IS PROHIBITED = A * 200",
            "DISPLAY R \" \" S \" \" T",
        ],
    );
    assert_eq!(
        r, "11 10 10\n",
        "11.0 is exact and is stored; 5.5 and 1100 do not fit and are not"
    );
    assert_eq!(g, "10 10 10\n", "GnuCOBOL 3.2: 11.0 is refused as well");
}

/// A product with the literal 0 is worked out by GnuCOBOL 3.2 when it
/// compiles, so a division by zero in the other factor is never seen.
#[test]
fn a_product_with_literal_zero_hides_a_division_by_zero() {
    let (r, g) = both(
        "differs-zero",
        &[
            "01  N PIC 9 VALUE 5.",
            "01  Z PIC 9 VALUE 0.",
            "01  R PIC 99 VALUE 77.",
        ],
        &[
            "COMPUTE R = N / Z * 0",
            "    ON SIZE ERROR DISPLAY \"SIZE ERROR\"",
            "END-COMPUTE",
            "DISPLAY R",
        ],
    );
    assert_eq!(r, "SIZE ERROR\n77\n");
    assert_eq!(g, "00\n", "GnuCOBOL 3.2: no size error, and zero is stored");
}

/// The sign of a zero. A negative value whose digits are all dropped is
/// stored by GnuCOBOL 3.2 as zero with a negative sign; the reference
/// interpreter stores zero positive. The two compare and display alike; the
/// difference shows only in the bytes.
#[test]
fn a_zero_can_carry_a_negative_sign() {
    let (r, g) = both(
        "differs-negative-zero",
        &[
            "01  G.",
            "    05  S PIC S9(2) VALUE 5.",
            "01  T PIC S9(4) VALUE -1000.",
        ],
        &[
            "MOVE T TO S",
            "IF S = 0 DISPLAY \"ZERO\" END-IF",
            "DISPLAY S \" [\" G \"]\"",
        ],
    );
    assert_eq!(r, "ZERO\n+00 [00]\n");
    assert_eq!(
        g, "ZERO\n+00 [0p]\n",
        "GnuCOBOL 3.2: the zone of the last digit says negative"
    );
}

/// A zoned item compared with a negative literal that has more integer
/// digits than the item: GnuCOBOL 3.2 answers <, <=, > and >= the wrong
/// way round (6 < -250 is true to it). Equality, packed items, and
/// literals the item's digits could hold are compared rightly.
///
/// Like the rounding, this does not reach a translated program: COBOL Neo
/// writes a comparison that says the same and that GnuCOBOL gets right.
#[test]
fn a_negative_literal_longer_than_the_item_is_compared_backwards() {
    let data = [
        "01  U PIC 9(2) VALUE 6.",
        "01  S PIC S9(2) VALUE -6.",
        "01  P PIC S9(2) COMP-3 VALUE 6.",
    ];
    let body = [
        "IF U < -250 DISPLAY \"U < -250\" END-IF",
        "IF U > -250 DISPLAY \"U > -250\" END-IF",
        "IF S <= -100 DISPLAY \"S <= -100\" END-IF",
        "IF S >= -100 DISPLAY \"S >= -100\" END-IF",
        "IF -1000 > U DISPLAY \"-1000 > U\" END-IF",
        "IF U = -250 DISPLAY \"U = -250\" END-IF",
        "IF S > -99 DISPLAY \"S > -99\" END-IF",
        "IF P < -250 DISPLAY \"P < -250\" END-IF",
        "IF P > -250 DISPLAY \"P > -250\" END-IF",
        "IF U > 2 AND (S < -250 OR U < 7) DISPLAY \"NESTED\" END-IF",
    ];
    let right = "U > -250\nS >= -100\nS > -99\nP > -250\nNESTED\n";
    let as_written = untranslated("differs-compare", &data, &body);
    assert_ne!(as_written, right, "GnuCOBOL 3.2 as it is");
    assert!(
        as_written.contains("U < -250\n")
            && as_written.contains("-1000 > U\n")
            && !as_written.contains("U > -250\n"),
        "{}",
        as_written
    );
    let (r, g) = both("differs-compare", &data, &body);
    assert_eq!(r, right);
    assert_eq!(g, r, "the translation compares rightly under GnuCOBOL too");
    let built = cobol_neo::build(&source(&data, &body), "t.cbl", Level::Warn).unwrap();
    let cobol = &built.output.cobol;
    assert!(
        cobol.contains("IF U < -99\n")
            && cobol.contains("IF U >= -99\n")
            && cobol.contains("IF S < -99\n"),
        "{}",
        cobol
    );
    assert!(
        cobol.contains("IF U = -250\n") && cobol.contains("IF P < -250\n"),
        "what GnuCOBOL gets right is left as written:\n{}",
        cobol
    );
    let notes = built
        .diags
        .iter()
        .filter(|d| d.code == "NEO-GNUCOBOL")
        .count();
    assert_eq!(
        notes, 6,
        "one for each comparison rewritten: {:#?}",
        built.diags
    );
    // Kept as written on request: then the translation goes wrong with the original.
    let kept = cobol_neo::build_with(
        &source(&data, &body),
        "t.cbl",
        &cobol_neo::diag::Options {
            level: Level::Warn,
            keep_gnucobol: true,
        },
    )
    .unwrap();
    assert!(kept.output.cobol.contains("IF U < -250\n"));
    let dir = common::workdir("differs-compare-kept");
    let run = common::run_cobol(&kept.output.cobol, &dir, &[]);
    assert_eq!(String::from_utf8_lossy(&run.stdout), as_written);
}

/// The same comparisons, unwritten: in a THRU range of EVALUATE, of a
/// level-88 name, and of the RANGE that VALIDATE tests.
#[test]
fn a_range_from_such_a_literal_is_decided_backwards_too() {
    let data = [
        "01  S PIC S9(2) VALUE -6.",
        "    88  S-LOW VALUE -250 THRU -1, 7.",
        "    88  S-NEVER VALUE -300 THRU -250.",
        "    88  S-SIX VALUE -6.",
        "01  R UNTRUSTED.",
        "    05  R-N PIC S9(2) RANGE -250 THRU 50.",
    ];
    let body = [
        "EVALUATE S",
        "    WHEN -250 THRU -1 DISPLAY \"WHEN -250 THRU -1\"",
        "    WHEN OTHER DISPLAY \"WHEN OTHER\"",
        "END-EVALUATE",
        "EVALUATE S",
        "    WHEN NOT -300 THRU -250 DISPLAY \"WHEN NOT -300 THRU -250\"",
        "    WHEN OTHER DISPLAY \"WHEN OTHER 2\"",
        "END-EVALUATE",
        "EVALUATE S",
        "    WHEN -9 THRU -1 DISPLAY \"WHEN -9 THRU -1\"",
        "END-EVALUATE",
        "IF S-LOW DISPLAY \"S-LOW\" END-IF",
        "IF S-NEVER DISPLAY \"S-NEVER\" END-IF",
        "IF S-SIX DISPLAY \"S-SIX\" END-IF",
        "MOVE -1 TO R-N",
        "VALIDATE R",
        "    INVALID DISPLAY \"INVALID\"",
        "    NOT INVALID DISPLAY \"VALID\"",
        "END-VALIDATE",
    ];
    let right =
        "WHEN -250 THRU -1\nWHEN NOT -300 THRU -250\nWHEN -9 THRU -1\nS-LOW\nS-SIX\nVALID\n";
    let (r, g) = both("differs-range", &data, &body);
    assert_eq!(r, right);
    assert_eq!(g, r, "the translation decides rightly under GnuCOBOL too");
    let built = cobol_neo::build(&source(&data, &body), "t.cbl", Level::Warn).unwrap();
    let cobol = &built.output.cobol;
    assert!(
        cobol.contains("WHEN (S >= -99 AND S <= -1)")
            && cobol.contains("IF ((S >= -99 AND S <= -1) OR S = 7)")
            && cobol.contains("IF R-N < -99 OR R-N > 50"),
        "{}",
        cobol
    );
    assert!(
        cobol.contains("WHEN -9 THRU -1") && cobol.contains("IF S-SIX"),
        "what GnuCOBOL gets right is left as written:\n{}",
        cobol
    );
    assert!(built.diags.iter().any(|d| d.code == "NEO-GNUCOBOL"));
    // Kept as written on request: then GnuCOBOL 3.2 decides them wrongly.
    let kept = cobol_neo::build_with(
        &source(&data, &body),
        "t.cbl",
        &cobol_neo::diag::Options {
            level: Level::Warn,
            keep_gnucobol: true,
        },
    )
    .unwrap();
    assert!(kept.output.cobol.contains("WHEN -250 THRU -1"));
    let dir = common::workdir("differs-range-kept");
    let run = common::run_cobol(&kept.output.cobol, &dir, &[]);
    let wrong = String::from_utf8_lossy(&run.stdout).into_owned();
    assert!(
        wrong.contains("WHEN OTHER\n") && wrong.contains("INVALID\n") && !wrong.contains("S-LOW"),
        "GnuCOBOL 3.2 as it is:\n{}",
        wrong
    );
}

/// DISPLAY has exception phrases of its own in GnuCOBOL (for a screen),
/// and none in the IBM compiler. So a NOT ON EXCEPTION that follows a
/// DISPLAY inside the ON EXCEPTION of a CALL belongs to the CALL as IBM
/// reads it, and to the DISPLAY as GnuCOBOL reads it: there it is run
/// when the DISPLAY went well, that is, when the CALL did not.
///
/// This one does not reach a translated program: COBOL Neo closes such a
/// DISPLAY with END-DISPLAY, and GnuCOBOL then reads what was written.
#[test]
fn not_on_exception_after_a_display_is_taken_for_the_displays() {
    let body = [
        "CALL \"NOBODY\"",
        "    ON EXCEPTION DISPLAY \"NOT CALLED\"",
        "    NOT ON EXCEPTION DISPLAY \"CALLED\"",
        "END-CALL.",
    ];
    let (reference, translated) = both("diff-call-display", &[], &body);
    assert_eq!(reference, "NOT CALLED\n");
    assert_eq!(translated, "NOT CALLED\n");
    assert_eq!(
        untranslated("diff-call-display", &[], &body),
        "NOT CALLED\nCALLED\n",
        "GnuCOBOL reads this as it did in 3.2"
    );
}

/// ROUNDED MODE IS NEAREST-EVEN on an ADD or SUBTRACT of one operand (or
/// of literals only) into a COMP-3 item: GnuCOBOL 3.2 rounds a half away
/// from zero. A zoned or binary receiver, two operands of which one is an
/// item, GIVING and COMPUTE all round to the even digit.
///
/// This one does not reach a translated program: COBOL Neo writes such a
/// statement with GIVING, and GnuCOBOL then rounds as asked.
#[test]
fn a_half_is_not_rounded_to_even_adding_one_operand_to_comp_3() {
    let data = [
        "01  P PIC S9V9 COMP-3 VALUE 0.5.",
        "01  N PIC S9V9 COMP-3 VALUE -0.5.",
        "01  Z PIC S9V9 VALUE 0.5.",
        "01  B PIC S9V9 BINARY VALUE 0.5.",
        "01  G PIC S9V9 COMP-3 VALUE 0.5.",
        "01  C PIC S9V9 COMP-3 VALUE 0.5.",
        "01  U PIC S9V9 COMP-3 VALUE 0.5.",
        "01  T1 PIC S9V9 COMP-3 VALUE 0.5.",
        "01  T2 PIC S9V9 COMP-3 VALUE 0.5.",
    ];
    let body = [
        "SUBTRACT 0.25 FROM P ROUNDED MODE IS NEAREST-EVEN",
        "ADD 0.25 TO N ROUNDED MODE IS NEAREST-EVEN",
        "SUBTRACT 0.25 FROM Z ROUNDED MODE IS NEAREST-EVEN",
        "SUBTRACT 0.25 FROM B ROUNDED MODE IS NEAREST-EVEN",
        "SUBTRACT 0.25 FROM G GIVING G",
        "    ROUNDED MODE IS NEAREST-EVEN",
        "COMPUTE C ROUNDED MODE IS NEAREST-EVEN = C - 0.25",
        "ADD 0.25 TO U ROUNDED MODE IS NEAREST-EVEN",
        "SUBTRACT 0.25 FROM T1 ROUNDED MODE IS NEAREST-EVEN",
        "    T2 ROUNDED MODE IS NEAREST-EVEN",
        "DISPLAY P \" \" N \" \" Z \" \" B \" \" G \" \" C \" \" U",
        "DISPLAY T1 \" \" T2",
    ];
    assert_eq!(
        untranslated("differs-round-even", &data, &body),
        "+0.3 -0.3 +0.2 +0.2 +0.2 +0.2 +0.8\n+0.3 +0.3\n",
        "GnuCOBOL 3.2: 0.25 and -0.25 go to 0.3 and -0.3 in the first two"
    );
    let (r, g) = both("differs-round-even", &data, &body);
    assert_eq!(
        r, "+0.2 -0.2 +0.2 +0.2 +0.2 +0.2 +0.8\n+0.2 +0.2\n",
        "a half goes to the even digit: 0.25 to 0.2, 0.75 to 0.8"
    );
    // With one receiver the translation is right under GnuCOBOL; with two
    // it is left as written, and noted.
    assert_eq!(g, "+0.2 -0.2 +0.2 +0.2 +0.2 +0.2 +0.8\n+0.3 +0.3\n");
    let built = cobol_neo::build(&source(&data, &body), "t.cbl", Level::Warn).unwrap();
    let cobol = built.output.cobol;
    for l in [
        "SUBTRACT 0.25 FROM P GIVING P ROUNDED MODE IS NEAREST-EVEN",
        "ADD 0.25 TO N GIVING N ROUNDED MODE IS NEAREST-EVEN",
        "SUBTRACT 0.25 FROM Z ROUNDED MODE IS NEAREST-EVEN\n",
        "SUBTRACT 0.25 FROM B ROUNDED MODE IS NEAREST-EVEN\n",
    ] {
        assert!(cobol.contains(l), "{:?} is not in:\n{}", l, cobol);
    }
    let notes: Vec<&cobol_neo::diag::Diag> = built
        .diags
        .iter()
        .filter(|d| d.code == cobol_neo::diag::GNUCOBOL && d.msg.contains("NEAREST-EVEN"))
        .collect();
    assert_eq!(notes.len(), 4, "P, N, U, and T1 with T2: {:#?}", notes);
    assert!(notes[0].msg.contains("COBOL Neo writes it with GIVING"));
    assert!(notes[3].msg.contains("left as written"), "{}", notes[3].msg);
    // Asked to keep what GnuCOBOL does, the translation does it.
    let options = cobol_neo::diag::Options {
        level: Level::Warn,
        keep_gnucobol: true,
    };
    let kept = cobol_neo::build_with(&source(&data, &body), "t.cbl", &options).unwrap();
    assert!(
        kept.output
            .cobol
            .contains("SUBTRACT 0.25 FROM P ROUNDED MODE IS NEAREST-EVEN\n"),
        "{}",
        kept.output.cobol
    );
}

/// A program with one indexed file under two names, as in
/// tests/indexed.rs: one record after the other as SEQ-F, by key as RND-F.
fn keyed(body: &[&str]) -> String {
    let mut src = String::from(
        "       IDENTIFICATION DIVISION.
       PROGRAM-ID. DIFFERS.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT SEQ-F ASSIGN TO \"prog-differs.idx\"
               ORGANIZATION IS INDEXED
               ACCESS MODE IS SEQUENTIAL
               RECORD KEY IS S-KEY
               FILE STATUS IS ST.
           SELECT RND-F ASSIGN TO \"prog-differs.idx\"
               ORGANIZATION IS INDEXED
               ACCESS MODE IS RANDOM
               RECORD KEY IS R-KEY
               FILE STATUS IS ST.
       DATA DIVISION.
       FILE SECTION.
       FD  SEQ-F.
       01  SEQ-REC.
           05  S-KEY           PIC 9(2).
           05  S-VAL           PIC X(3).
       FD  RND-F.
       01  RND-REC.
           05  R-KEY           PIC 9(2).
           05  R-VAL           PIC X(3).
       WORKING-STORAGE SECTION.
       01  ST                  PIC X(2).
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN OUTPUT SEQ-F.
           MOVE 10 TO S-KEY. MOVE \"TEN\" TO S-VAL. WRITE SEQ-REC.
           MOVE 30 TO S-KEY. MOVE \"THR\" TO S-VAL. WRITE SEQ-REC.
           CLOSE SEQ-F.
",
    );
    for l in body {
        src.push_str(&format!("           {}\n", l));
    }
    src.push_str(
        "           OPEN INPUT SEQ-F.
           PERFORM 4 TIMES
               READ SEQ-F
                   AT END CONTINUE
                   NOT AT END DISPLAY \"IN FILE \" SEQ-REC
               END-READ
           END-PERFORM.
           CLOSE SEQ-F.
           STOP RUN.
",
    );
    src
}

/// What a keyed program displays in the reference interpreter and,
/// translated, under GnuCOBOL.
fn both_keyed(name: &str, body: &[&str]) -> (String, String) {
    both_of(name, keyed(body))
}

/// The same with the second item of the record as an alternate key.
fn both_keyed_twice(name: &str, body: &[&str]) -> (String, String) {
    let src = keyed(body)
        .replace(
            "RECORD KEY IS S-KEY\n",
            "RECORD KEY IS S-KEY\n               ALTERNATE RECORD KEY IS S-VAL\n",
        )
        .replace(
            "RECORD KEY IS R-KEY\n",
            "RECORD KEY IS R-KEY\n               ALTERNATE RECORD KEY IS R-VAL\n",
        );
    assert!(src.matches("ALTERNATE").count() == 2);
    both_of(name, src)
}

fn both_of(name: &str, src: String) -> (String, String) {
    let built = cobol_neo::build(&src, name, Level::Warn).unwrap_or_else(|d| panic!("{:#?}", d));
    let dir = common::workdir(name);
    let (rd, gd) = (dir.join("reference"), dir.join("gnucobol"));
    std::fs::create_dir_all(&rd).unwrap();
    std::fs::create_dir_all(&gd).unwrap();
    let r = common::run_reference(&built.lowered, &rd, &[]);
    let g = common::run_cobol(&built.output.cobol, &gd, &[]);
    (
        String::from_utf8_lossy(&r.stdout).into_owned(),
        String::from_utf8_lossy(&g.stdout).into_owned(),
    )
}

/// REWRITE by key of a record that is not in the file: the Language
/// Reference has status 23 for a record that does not exist; GnuCOBOL 3.2
/// gives 21. Neither changes the file. Translated as written.
#[test]
fn rewrite_of_a_key_that_is_not_there_is_a_sequence_error_to_gnucobol() {
    let body = [
        "OPEN I-O RND-F.",
        "MOVE 20 TO R-KEY. MOVE \"NEW\" TO R-VAL.",
        "REWRITE RND-REC",
        "    INVALID KEY DISPLAY \"INVALID KEY \" ST",
        "    NOT INVALID KEY DISPLAY \"REWRITTEN \" ST",
        "END-REWRITE.",
        "CLOSE RND-F.",
    ];
    let (r, g) = both_keyed("differs-rewrite-missing", &body);
    let in_file = "IN FILE 10TEN\nIN FILE 30THR\n";
    assert_eq!(r, format!("INVALID KEY 23\n{}", in_file));
    assert_eq!(
        g,
        format!("INVALID KEY 21\n{}", in_file),
        "GnuCOBOL gives this as it did in 3.2"
    );
}

/// REWRITE of the record last read, in a file read one record after the
/// other, with the key changed in between: the Language Reference has
/// status 21 and the file left as it was. GnuCOBOL 3.2 gives 00 and puts
/// the record under the new key. Translated as written.
#[test]
fn rewrite_with_the_key_changed_moves_the_record_under_gnucobol() {
    let body = [
        "OPEN I-O SEQ-F.",
        "READ SEQ-F.",
        "MOVE 20 TO S-KEY.",
        "REWRITE SEQ-REC.",
        "DISPLAY \"REWRITE \" ST.",
        "CLOSE SEQ-F.",
    ];
    let (r, g) = both_keyed("differs-rewrite-key", &body);
    assert_eq!(r, "REWRITE 21\nIN FILE 10TEN\nIN FILE 30THR\n");
    assert_eq!(
        g, "REWRITE 00\nIN FILE 20TEN\nIN FILE 30THR\n",
        "GnuCOBOL does this as it did in 3.2"
    );
}

/// OPEN EXTEND of an indexed file, then a WRITE with a key below the
/// highest in the file. The Language Reference puts the file after the
/// record with the highest key and has WRITE add records as if the file
/// were opened OUTPUT, in ascending order: the interpreter takes the lower
/// key for a sequence error (21). GnuCOBOL 3.2 writes the record where
/// its key puts it. Translated as written.
#[test]
fn a_key_below_the_last_is_written_after_open_extend_under_gnucobol() {
    let body = [
        "OPEN EXTEND SEQ-F.",
        "MOVE 20 TO S-KEY. MOVE \"LOW\" TO S-VAL.",
        "WRITE SEQ-REC.",
        "DISPLAY \"WRITE 20 \" ST.",
        "MOVE 40 TO S-KEY. MOVE \"FOR\" TO S-VAL.",
        "WRITE SEQ-REC.",
        "DISPLAY \"WRITE 40 \" ST.",
        "CLOSE SEQ-F.",
    ];
    let (r, g) = both_keyed("differs-extend", &body);
    assert_eq!(
        r,
        "WRITE 20 21\nWRITE 40 00\nIN FILE 10TEN\nIN FILE 30THR\nIN FILE 40FOR\n"
    );
    assert_eq!(
        g, "WRITE 20 00\nWRITE 40 00\nIN FILE 10TEN\nIN FILE 20LOW\nIN FILE 30THR\nIN FILE 40FOR\n",
        "GnuCOBOL does this as it did in 3.2"
    );
}

/// CALL 'CEE3ABD', the service of IBM Language Environment that ends the
/// run with an abend. GnuCOBOL has no such service. Without ON EXCEPTION
/// the run ends there either way; with it, GnuCOBOL takes the exception
/// and goes on, where under IBM there is none to take. Translated as
/// written, with a note.
#[test]
fn cee3abd_is_an_exception_to_gnucobol_and_the_end_of_the_run_to_ibm() {
    let src = source(
        &[
            "01  ABCODE PIC S9(9) BINARY VALUE 999.",
            "01  TIMING PIC S9(9) BINARY VALUE 0.",
        ],
        &[
            "DISPLAY \"BEFORE\".",
            "CALL 'CEE3ABD' USING ABCODE, TIMING",
            "    ON EXCEPTION DISPLAY \"NO SERVICE\"",
            "END-CALL.",
            "DISPLAY \"AFTER\".",
        ],
    );
    let built =
        cobol_neo::build(&src, "differs-abend", Level::Warn).unwrap_or_else(|d| panic!("{:#?}", d));
    assert!(built
        .diags
        .iter()
        .any(|d| d.code == cobol_neo::diag::GNUCOBOL && d.msg.contains("CEE3ABD")));
    let dir = common::workdir("differs-abend");
    let run = cobol_neo::interp::run(&built.lowered, &dir);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "BEFORE\n");
    assert!(run.error.is_some_and(|e| e.contains("abend, code 999")));
    let g = common::run_cobol(&built.output.cobol, &dir, &[]);
    assert_eq!(
        String::from_utf8_lossy(&g.stdout),
        "BEFORE\nNO SERVICE\nAFTER\n",
        "GnuCOBOL does this as it did in 3.2"
    );
    assert_eq!(g.code, 0);
}

/// WRITE, one record after the other into a file opened OUTPUT, of a
/// record whose alternate key holds a value that a record of the file has
/// already, the key being without DUPLICATES. The Language Reference has
/// status 22 for a record "that would create ... a duplicate alternate
/// record key"; GnuCOBOL 3.2 gives 21, the status of a key out of order.
/// Neither writes the record. In a file opened EXTEND or written by key,
/// GnuCOBOL gives 22 too. Translated as written.
#[test]
fn an_alternate_key_twice_is_a_sequence_error_to_gnucobol_writing_a_new_file() {
    let body = [
        "OPEN OUTPUT SEQ-F.",
        "MOVE 10 TO S-KEY. MOVE \"TEN\" TO S-VAL. WRITE SEQ-REC.",
        "MOVE 20 TO S-KEY.",
        "WRITE SEQ-REC",
        "    INVALID KEY DISPLAY \"INVALID KEY \" ST",
        "    NOT INVALID KEY DISPLAY \"WRITTEN \" ST",
        "END-WRITE.",
        "MOVE 30 TO S-KEY. MOVE \"THR\" TO S-VAL. WRITE SEQ-REC.",
        "DISPLAY \"WRITE 30 \" ST.",
        "CLOSE SEQ-F.",
        "OPEN EXTEND SEQ-F.",
        "MOVE 40 TO S-KEY.",
        "WRITE SEQ-REC.",
        "DISPLAY \"EXTEND 40 \" ST.",
        "CLOSE SEQ-F.",
        "OPEN I-O RND-F.",
        "MOVE 50 TO R-KEY. MOVE \"TEN\" TO R-VAL.",
        "WRITE RND-REC.",
        "DISPLAY \"WRITE 50 BY KEY \" ST.",
        "CLOSE RND-F.",
    ];
    let (r, g) = both_keyed_twice("differs-alternate-twice", &body);
    let rest = "WRITE 30 00\nEXTEND 40 22\nWRITE 50 BY KEY 22\nIN FILE 10TEN\nIN FILE 30THR\n";
    assert_eq!(r, format!("INVALID KEY 22\n{}", rest));
    assert_eq!(
        g,
        format!("INVALID KEY 21\n{}", rest),
        "GnuCOBOL gives this as it did in 3.2"
    );
}

/// The notes of a translation that speak of GnuCOBOL, by the item they
/// name first.
fn gnucobol_notes(data: &[&str], body: &[&str]) -> Vec<String> {
    let built = cobol_neo::build(&source(data, body), "notes.cbl", Level::Warn)
        .unwrap_or_else(|d| panic!("{:#?}", d));
    built
        .diags
        .iter()
        .filter(|d| d.code == cobol_neo::diag::GNUCOBOL)
        .map(|d| d.msg.split(' ').next().unwrap_or("").to_string())
        .collect()
}

/// A PICTURE that begins with + or - and has the currency symbol after
/// it, next (-$999.99, +$$$9.99) or further on (-/$$9). The sign is an
/// editing sign control symbol: a - stands for a space or -, a + for +
/// or -, by the sign of the number; the Language Reference has -$999.99
/// write +123.456 as " $123.45". GnuCOBOL 3.2 writes the sign as it
/// stands in the PICTURE, whatever the number. With the sign last, with
/// CR or DB, or with no currency symbol after the sign, it writes it
/// rightly. Translated as written, with a note at each such item.
#[test]
fn a_sign_before_the_currency_symbol_is_written_as_it_stands_by_gnucobol() {
    let data = [
        "01  E1 PIC -$999.99.",
        "01  E2 PIC +$$$9.99.",
        "01  E3 PIC $999.99-.",
        "01  E4 PIC -999.99.",
        "01  E5 PIC -/$$9.",
    ];
    let body = [
        "MOVE 12.3 TO E1 E2 E3 E4.",
        "MOVE 5 TO E5.",
        "DISPLAY \"[\" E1 \"][\" E2 \"][\" E3 \"][\" E4 \"][\" E5 \"]\".",
        "MOVE -12.3 TO E1 E2 E3 E4.",
        "MOVE -5 TO E5.",
        "DISPLAY \"[\" E1 \"][\" E2 \"][\" E3 \"][\" E4 \"][\" E5 \"]\".",
    ];
    let (r, g) = both("differs-sign-currency", &data, &body);
    assert_eq!(
        r,
        "[ $012.30][+ $12.30][$012.30 ][ 012.30][ / $5]\n[-$012.30][- $12.30][$012.30-][-012.30][-/ $5]\n"
    );
    assert_eq!(
        g, "[-$012.30][+ $12.30][$012.30 ][ 012.30][-/ $5]\n[-$012.30][+ $12.30][$012.30-][-012.30][-/ $5]\n",
        "GnuCOBOL writes this as it did in 3.2"
    );
    assert_eq!(gnucobol_notes(&data, &body), ["E1", "E2", "E5"]);
}

/// A comma that stands before the first digit position of an edited
/// PICTURE (-,999). A comma is a simple insertion symbol, "the position
/// within the item where the equivalent character is to be inserted";
/// GnuCOBOL 3.2 writes a space there. Translated as written, with a note
/// at each such item.
#[test]
fn a_comma_before_the_first_digit_is_a_space_to_gnucobol() {
    let data = ["01  E1 PIC -,999.", "01  E2 PIC 9,999."];
    let body = [
        "MOVE -12 TO E1.",
        "MOVE 1234 TO E2.",
        "DISPLAY \"[\" E1 \"][\" E2 \"]\".",
    ];
    let (r, g) = both("differs-leading-comma", &data, &body);
    assert_eq!(r, "[-,012][1,234]\n");
    assert_eq!(
        g, "[- 012][1,234]\n",
        "GnuCOBOL writes this as it did in 3.2"
    );
    assert_eq!(gnucobol_notes(&data, &body), ["E1"]);
}

/// A 0 or a / inside the string of Z, * or floating characters of an
/// edited PICTURE, or just after it (ZZ/ZZ/ZZ, ZZ0ZZ9). "Any simple
/// insertion symbols (B 0 / ,) within or to the immediate right of the
/// string of floating editing symbols are considered part of the string":
/// while the number has not begun they are not written, the 0 and the /
/// no more than the comma. GnuCOBOL 3.2 leaves the comma and the B out,
/// and writes the 0 and the / always. Where a 9 or the decimal point
/// stands before them (Z9/99/99), or no digit position after them (ZZZ0),
/// both write the same. Translated as written, with a note at each such
/// item.
#[test]
fn a_zero_or_a_slash_inside_the_string_is_always_written_by_gnucobol() {
    let data = [
        "01  E1 PIC ZZ/ZZ/ZZ.",
        "01  E2 PIC ZZ0ZZ9.",
        "01  E3 PIC --/--9.",
        "01  E4 PIC $$0$$9.",
        "01  E5 PIC ZZ,ZZ9.",
        "01  E6 PIC Z9/99/99.",
        "01  E7 PIC ZZZ0.",
    ];
    let body = [
        "MOVE 123 TO E1 E2 E3 E4 E5 E6 E7.",
        "DISPLAY \"[\" E1 \"][\" E2 \"][\" E3 \"][\" E4 \"]\".",
        "DISPLAY \"[\" E5 \"][\" E6 \"][\" E7 \"]\".",
        "MOVE 123456 TO E1 E6.",
        "MOVE 12345 TO E2.",
        "DISPLAY \"[\" E1 \"][\" E2 \"][\" E6 \"]\".",
    ];
    let (r, g) = both("differs-zero-slash", &data, &body);
    assert_eq!(
        r,
        "[    1/23][   123][   123][  $123]\n[   123][ 0/01/23][1230]\n[12/34/56][120345][12/34/56]\n"
    );
    assert_eq!(
        g,
        "[  / 1/23][  0123][  /123][ $0123]\n[   123][ 0/01/23][1230]\n[12/34/56][120345][12/34/56]\n",
        "GnuCOBOL writes this as it did in 3.2"
    );
    assert_eq!(gnucobol_notes(&data, &body), ["E1", "E2", "E3", "E4"]);
}

/// What GnuCOBOL makes of the COBOL as it is written, when it does not
/// compile it.
fn refused_by_gnucobol(name: &str, data: &[&str], body: &[&str]) -> String {
    let src = source(data, body);
    let built = cobol_neo::build(&src, name, Level::Warn).unwrap_or_else(|d| panic!("{:#?}", d));
    let dir = common::workdir(name);
    let ran = std::panic::catch_unwind(|| common::run_cobol(&built.output.cobol, &dir, &[]));
    match ran {
        Ok(_) => panic!("{}: GnuCOBOL compiled it", name),
        Err(e) => e
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| e.downcast_ref::<&str>().map(|m| m.to_string()))
            .unwrap_or_default(),
    }
}

/// A floating currency symbol with no 9 after it and a sign last ($$$+,
/// $$$,$$$-). GnuCOBOL 3.2 has a currency symbol of another kind, one
/// that stands last, and takes the last $ before the sign for it: it
/// writes a $ among the digits and no sign. Where the string goes on
/// after the decimal point ($$$.$$+, and with CR or DB) it refuses the
/// PICTURE. With a 9 before the sign, or with CR or DB and no point in
/// the string, it writes the item rightly. Translated as written, with a
/// note at each such item.
#[test]
fn a_floating_currency_symbol_up_to_a_sign_is_not_one_to_gnucobol() {
    let data = [
        "01  E1 PIC $$$+.",
        "01  E2 PIC $$$,$$$-.",
        "01  E3 PIC $$$9+.",
        "01  E4 PIC $$$CR.",
    ];
    let body = [
        "MOVE -23 TO E1 E2 E3 E4.",
        "DISPLAY \"[\" E1 \"][\" E2 \"][\" E3 \"][\" E4 \"]\".",
        "MOVE 1 TO E1 E2 E3 E4.",
        "DISPLAY \"[\" E1 \"][\" E2 \"][\" E3 \"][\" E4 \"]\".",
    ];
    let (r, g) = both("differs-currency-sign", &data, &body);
    assert_eq!(
        r,
        "[$23-][    $23-][ $23-][$23CR]\n[ $1+][     $1 ][  $1+][ $1  ]\n"
    );
    assert_eq!(
        g, "[ $$3][  $  $23][ $23-][$23CR]\n[ $$1][  $   $1][  $1+][ $1  ]\n",
        "GnuCOBOL writes this as it did in 3.2"
    );
    assert_eq!(gnucobol_notes(&data, &body), ["E1", "E2"]);

    let data = ["01  E1 PIC $$$.$$+.", "01  E2 PIC $$$.$$CR."];
    let body = ["MOVE -2.3 TO E1 E2.", "DISPLAY \"[\" E1 \"][\" E2 \"]\"."];
    let src = source(&data, &body);
    let built =
        cobol_neo::build(&src, "refused.cbl", Level::Warn).unwrap_or_else(|d| panic!("{:#?}", d));
    let ran = cobol_neo::interp::run_limited(
        &built.lowered,
        &common::workdir("differs-refused-run"),
        1000,
    );
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "[ $2.30-][ $2.30CR]\n"
    );
    let why = refused_by_gnucobol("differs-currency-refused", &data, &body);
    assert!(
        why.contains("GnuCOBOL refused the COBOL") && why.contains("trailing currency symbol"),
        "GnuCOBOL refuses this as it did in 3.2: {}",
        why
    );
    assert_eq!(gnucobol_notes(&data, &body), ["E1", "E2"]);
}

/// A comma or a B after the decimal point of an edited PICTURE whose
/// digit positions are all Z, * or floating characters (ZZ.BZ, --.-,-).
/// Of such an item that is not zero, suppression "stops at the leftmost
/// character ... that is the decimal point", and what follows the point
/// is written as it stands. GnuCOBOL 3.2 writes a 0 for the comma or the
/// B while the digits before it are zeros: 0.4 comes out of ZZ.BZ as
/// .04. Where the positions after the point are 9s, both write the same.
/// Translated as written, with a note at each such item.
#[test]
fn a_comma_or_a_b_after_the_point_is_a_zero_to_gnucobol() {
    let data = [
        "01  E1 PIC ZZ.BZ.",
        "01  E2 PIC --.-,-.",
        "01  E3 PIC ZZ.9B9.",
    ];
    let body = [
        "MOVE 0.4 TO E1 E3.",
        "MOVE 0.04 TO E2.",
        "DISPLAY \"[\" E1 \"][\" E2 \"][\" E3 \"]\".",
        "MOVE 5.4 TO E1 E3.",
        "MOVE 5.04 TO E2.",
        "DISPLAY \"[\" E1 \"][\" E2 \"][\" E3 \"]\".",
    ];
    let (r, g) = both("differs-after-point", &data, &body);
    assert_eq!(r, "[  . 4][  .0,4][  .4 0]\n[ 5. 4][ 5.0,4][ 5.4 0]\n");
    assert_eq!(
        g, "[  .04][  .004][  .4 0]\n[ 5. 4][ 5.0,4][ 5.4 0]\n",
        "GnuCOBOL writes this as it did in 3.2"
    );
    assert_eq!(gnucobol_notes(&data, &body), ["E1", "E2"]);
}

/// A number moved into an edited item that has no place for all of it.
/// The digits the item has no place for are dropped, on the left and on
/// the right, and what is left is edited: 7004.26 in ++++.99 is 004.26,
/// written "  +4.26", and 0.5 in ZZZZ+ is zero, written as spaces.
/// GnuCOBOL 3.2 goes by the digits it dropped: a digit dropped on the
/// left ends the suppression of zeros (+004.26), and an item whose own
/// digits are all zero is not taken for zero when a dropped digit was
/// not. The same with an item as the sending field. NEO1 reports every
/// such MOVE, so this is translated as written, with no note of its own.
#[test]
fn gnucobol_edits_by_the_digits_a_move_dropped() {
    let data = [
        "01  E1 PIC ++++.99.",
        "01  E2 PIC -Z999.",
        "01  E3 PIC ZZZZ+.",
        "01  E4 PIC ***-.",
        "01  E5 PIC -Z999.",
        "01  N PIC 9(5)V9 VALUE 90521.3.",
    ];
    let body = [
        "MOVE 7004.26 TO E1.",
        "MOVE 90521 TO E2.",
        "MOVE 0.5 TO E3.",
        "MOVE 0.9 TO E4.",
        "MOVE N TO E5.",
        "DISPLAY \"[\" E1 \"][\" E2 \"][\" E3 \"][\" E4 \"][\" E5 \"]\".",
        "MOVE 4.26 TO E1.",
        "MOVE 521 TO E2 E5.",
        "MOVE 0 TO E3 E4.",
        "DISPLAY \"[\" E1 \"][\" E2 \"][\" E3 \"][\" E4 \"][\" E5 \"]\".",
    ];
    let (r, g) = both("differs-dropped", &data, &body);
    assert_eq!(
        r,
        "[  +4.26][  521][     ][****][  521]\n[  +4.26][  521][     ][****][  521]\n"
    );
    assert_eq!(
        g, "[+004.26][ 0521][    +][*** ][ 0521]\n[  +4.26][  521][     ][****][  521]\n",
        "GnuCOBOL writes this as it did in 3.2"
    );
    assert!(gnucobol_notes(&data, &body).is_empty());
    // Each of the five is a store that NEO1 has reported.
    let built = cobol_neo::build(&source(&data, &body), "dropped.cbl", Level::Warn)
        .unwrap_or_else(|d| panic!("{:#?}", d));
    for line in 13..=17u32 {
        assert!(
            built
                .diags
                .iter()
                .any(|d| d.code == "NEO1" && d.line == line),
            "line {}: {:#?}",
            line,
            built.diags
        );
    }
    assert!(!built.diags.iter().any(|d| d.code == "NEO1" && d.line > 17));
    // Written with TRUNCATED the digits are dropped on purpose, and NEO1
    // has nothing to report: a note says what GnuCOBOL can make of it.
    let body = [
        "MOVE 90521 TO E2 TRUNCATED.",
        "MOVE 0.5 TO E3 TRUNCATED.",
        "MOVE 521 TO E5 TRUNCATED.",
        "DISPLAY \"[\" E2 \"][\" E3 \"][\" E5 \"]\".",
    ];
    let (r, g) = both("differs-dropped-on-purpose", &data, &body);
    assert_eq!(r, "[  521][     ][  521]\n");
    assert_eq!(
        g, "[ 0521][    +][  521]\n",
        "GnuCOBOL writes this as it did in 3.2"
    );
    assert_eq!(gnucobol_notes(&data, &body), ["E2", "E3"]);
    let built = cobol_neo::build(&source(&data, &body), "dropped.cbl", Level::Warn)
        .unwrap_or_else(|d| panic!("{:#?}", d));
    assert!(!built.diags.iter().any(|d| d.code == "NEO1"));
}

/// A record of a LINE SEQUENTIAL file with a byte below a space in it,
/// X"00" to X"1F": a control character. The Programming Guide has it
/// that "control characters other than newline are treated as data and
/// are part of the record", and the interpreter writes and reads them
/// so, with status 00. GnuCOBOL 3.2 does not WRITE such a record:
/// status 71, and nothing goes to the file. It reads one, with status
/// 09, but for a backspace, a tab, a form feed, X"0F" and X"1B", which
/// it reads with 00. Told not to look (COB_LS_VALIDATE=false, a setting
/// of its runtime), it writes and reads them all as the interpreter
/// does.
///
/// LOW-VALUES makes such bytes, and so do a packed or a binary item in
/// the record; a literal in hexadecimal notation writes them out. The
/// program is translated as written, with no note.
#[test]
fn a_control_character_in_a_line_of_text_is_refused_by_gnucobol() {
    let mut src = String::from(
        "       IDENTIFICATION DIVISION.
       PROGRAM-ID. DIFFERS.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT OUT-F ASSIGN TO \"out.txt\"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS.
           SELECT IN-F ASSIGN TO \"in.txt\"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS.
       DATA DIVISION.
       FILE SECTION.
       FD  OUT-F.
       01  OUT-REC.
           05  O-A             PIC X.
           05  O-BYTE          PIC X.
           05  O-B             PIC X.
       FD  IN-F.
       01  IN-REC              PIC X(3).
       WORKING-STORAGE SECTION.
       01  FS                  PIC XX.
       01  I                   PIC 9(3).
       01  EVERY-BYTE.
",
    );
    for row in 0..16u32 {
        let digits: String = (0..16).map(|c| format!("{:02X}", row * 16 + c)).collect();
        src.push_str(&format!(
            "           05  FILLER          PIC X(16) VALUE\n               X\"{}\".\n",
            digits
        ));
    }
    // A record for each byte, 00 to FF; then a line for each is read,
    // but for the line feed, which ends a line and is no part of one.
    src.push_str(
        "       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN OUTPUT OUT-F.
           IF FS NOT = \"00\" DISPLAY \"OPEN \" FS END-IF.
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > 256
               MOVE \"A\" TO O-A
               MOVE EVERY-BYTE(I:1) TO O-BYTE
               MOVE \"B\" TO O-B
               WRITE OUT-REC
               IF FS NOT = \"00\" DISPLAY \"WRITE \" I \" \" FS END-IF
           END-PERFORM.
           CLOSE OUT-F.
           IF FS NOT = \"00\" DISPLAY \"CLOSE \" FS END-IF.
           OPEN INPUT IN-F.
           IF FS NOT = \"00\" DISPLAY \"OPEN \" FS END-IF.
           PERFORM VARYING I FROM 1 BY 1 UNTIL I > 256
               IF I NOT = 11
                   READ IN-F
                   IF FS NOT = \"00\" DISPLAY \"READ \" I \" \" FS END-IF
                   IF IN-REC(2:1) NOT = EVERY-BYTE(I:1)
                       DISPLAY \"READ \" I \" ANOTHER BYTE\"
                   END-IF
               END-IF
           END-PERFORM.
           READ IN-F.
           DISPLAY \"AT THE END \" FS.
           CLOSE IN-F.
           STOP RUN.
",
    );
    assert!(src.lines().all(|l| l.len() <= 72));
    let line = |b: u8| [b'A', b, b'B', b'\n'];
    let input: Vec<u8> = (0..=255u8).filter(|b| *b != b'\n').flat_map(line).collect();
    let all: Vec<u8> = (0..=255u8).flat_map(line).collect();

    let name = "differs-control-characters";
    let built = cobol_neo::build(&src, name, Level::Warn).unwrap_or_else(|d| panic!("{:#?}", d));
    assert!(
        !built
            .diags
            .iter()
            .any(|d| d.code == cobol_neo::diag::GNUCOBOL),
        "{:#?}",
        built.diags
    );
    let dir = common::workdir(name);
    let (rd, gd) = (dir.join("reference"), dir.join("gnucobol"));
    std::fs::create_dir_all(&rd).unwrap();
    std::fs::create_dir_all(&gd).unwrap();
    let inputs: [(&str, &[u8]); 1] = [("in.txt", &input)];

    // The interpreter: every byte is data, written and read.
    let r = common::run_reference(&built.lowered, &rd, &inputs);
    assert_eq!(String::from_utf8_lossy(&r.stdout), "AT THE END 10\n");
    assert_eq!(r.files["out.txt"], all);

    // GnuCOBOL: the 32 bytes below a space are not written, and 26 of
    // them are read with status 09 (the record is there all the same).
    let g = common::run_cobol(&built.output.cobol, &gd, &inputs);
    let mut expected = String::new();
    for b in 0..32u32 {
        expected.push_str(&format!("WRITE {:03} 71\n", b + 1));
    }
    for b in 0..32u32 {
        // Read with 00: backspace, tab, form feed, X"0F" and X"1B". The
        // line feed is not in the file.
        if ![0x08, 0x09, 0x0A, 0x0C, 0x0F, 0x1B].contains(&b) {
            expected.push_str(&format!("READ {:03} 09\n", b + 1));
        }
    }
    expected.push_str("AT THE END 10\n");
    assert_eq!(
        String::from_utf8_lossy(&g.stdout),
        expected,
        "GnuCOBOL does this as it did in 3.2"
    );
    let from_space: Vec<u8> = (32..=255u8).flat_map(line).collect();
    assert_eq!(g.files["out.txt"], from_space);

    // The same executable, told not to look: as the interpreter.
    let again = std::process::Command::new(gd.join("prog"))
        .current_dir(&gd)
        .env("COB_LS_VALIDATE", "false")
        .output()
        .expect("run the compiled program again");
    assert_eq!(String::from_utf8_lossy(&again.stdout), "AT THE END 10\n");
    assert_eq!(std::fs::read(gd.join("out.txt")).unwrap(), all);
}

/// A group of no length, which a table of OCCURS DEPENDING ON makes
/// when its object is zero, compared with ZERO. The Language Reference
/// gives a figurative constant that is compared with an item "1 or the
/// number of character positions in the associated data item, whichever
/// is greater", and has the shorter operand of a comparison "extended
/// to the right with enough spaces": one space against one "0", which
/// is below it. So the interpreter has it, and so has GnuCOBOL 3.2 for
/// SPACE, QUOTE, LOW-VALUE, HIGH-VALUE and ALL of a literal. For ZERO
/// GnuCOBOL answers that they are equal. Translated as written.
#[test]
fn a_group_of_no_length_is_equal_to_zero_for_gnucobol() {
    let data = [
        "01  N PIC 9 VALUE 0.",
        "01  REC.",
        "    05  TXT.",
        "        10  C1 PIC X OCCURS 0 TO 4 TIMES DEPENDING ON N.",
    ];
    let mut body: Vec<String> = Vec::new();
    for fig in [
        "SPACES",
        "ZERO",
        "QUOTE",
        "LOW-VALUES",
        "HIGH-VALUES",
        "ALL \"A\"",
        "ALL \"  A\"",
    ] {
        let shown = fig.replace('"', "'");
        body.push(format!("IF TXT = {} DISPLAY \"= {}\" END-IF.", fig, shown));
        body.push(format!("IF TXT < {} DISPLAY \"< {}\" END-IF.", fig, shown));
        body.push(format!("IF TXT > {} DISPLAY \"> {}\" END-IF.", fig, shown));
    }
    // With one occurrence both go by the character.
    body.push("MOVE 1 TO N.".to_string());
    body.push("MOVE \"0\" TO TXT.".to_string());
    body.push("IF TXT = ZERO DISPLAY \"ONE 0 = ZERO\" END-IF.".to_string());
    let body: Vec<&str> = body.iter().map(String::as_str).collect();
    let (r, g) = both("differs-no-length", &data, &body);
    assert_eq!(
        r,
        "= SPACES\n< ZERO\n< QUOTE\n> LOW-VALUES\n< HIGH-VALUES\n< ALL 'A'\n= ALL '  A'\nONE 0 = ZERO\n"
    );
    assert_eq!(
        g,
        "= SPACES\n= ZERO\n< QUOTE\n> LOW-VALUES\n< HIGH-VALUES\n< ALL 'A'\n= ALL '  A'\nONE 0 = ZERO\n",
        "GnuCOBOL does this as it did in 3.2"
    );
    assert!(gnucobol_notes(&data, &body).is_empty());
}

/// A WRITE to a file of records of varying length, of a record longer
/// than the most the file has. The Language Reference has status 44
/// for "an attempt ... to write or rewrite a record that was larger
/// than the largest or smaller than the smallest record allowed by the
/// RECORD IS VARYING clause", and so the interpreter answers both ends,
/// writing nothing. GnuCOBOL 3.2 answers a record that is too short
/// with 44, and writes one that is too long cut to the most, with
/// status 00. A note stands at a WRITE whose length is not known to be
/// within the most.
#[test]
fn a_record_longer_than_the_most_is_written_cut_by_gnucobol() {
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. DIFFERS.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT F ASSIGN TO \"f.dat\"
               ORGANIZATION IS SEQUENTIAL
               FILE STATUS IS FS.
       DATA DIVISION.
       FILE SECTION.
       FD  F
           RECORD IS VARYING IN SIZE FROM 3 TO 6 DEPENDING ON LEN.
       01  REC                 PIC X(6).
       WORKING-STORAGE SECTION.
       01  FS                  PIC XX.
       01  LEN                 PIC 9(2).
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN OUTPUT F.
           DISPLAY \"OPEN \" FS.
           MOVE \"ABCDEF\" TO REC.
           MOVE 2 TO LEN.
           WRITE REC.
           DISPLAY \"TWO \" FS.
           MOVE 7 TO LEN.
           WRITE REC.
           DISPLAY \"SEVEN \" FS.
           MOVE 99 TO LEN.
           WRITE REC.
           DISPLAY \"NINETY-NINE \" FS.
           MOVE 4 TO LEN.
           WRITE REC.
           DISPLAY \"FOUR \" FS.
           CLOSE F.
           DISPLAY \"CLOSE \" FS.
           STOP RUN.
";
    let name = "differs-too-long";
    let built = cobol_neo::build(src, name, Level::Warn).unwrap_or_else(|d| panic!("{:#?}", d));
    let noted: Vec<u32> = built
        .diags
        .iter()
        .filter(|d| d.code == cobol_neo::diag::GNUCOBOL)
        .map(|d| d.line)
        .collect();
    assert_eq!(
        noted,
        [26, 29],
        "the two WRITEs past the most: {:#?}",
        built.diags
    );
    let dir = common::workdir(name);
    let (rd, gd) = (dir.join("reference"), dir.join("gnucobol"));
    std::fs::create_dir_all(&rd).unwrap();
    std::fs::create_dir_all(&gd).unwrap();
    let r = common::run_reference(&built.lowered, &rd, &[]);
    let g = common::run_cobol(&built.output.cobol, &gd, &[]);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "OPEN 00\nTWO 44\nSEVEN 44\nNINETY-NINE 44\nFOUR 00\nCLOSE 00\n"
    );
    assert_eq!(r.files["f.dat"], b"\x00\x04\x00\x00ABCD");
    assert_eq!(
        String::from_utf8_lossy(&g.stdout),
        "OPEN 00\nTWO 44\nSEVEN 00\nNINETY-NINE 00\nFOUR 00\nCLOSE 00\n",
        "GnuCOBOL does this as it did in 3.2"
    );
    assert_eq!(
        g.files["f.dat"],
        b"\x00\x06\x00\x00ABCDEF\x00\x06\x00\x00ABCDEF\x00\x04\x00\x00ABCD"
    );
}

/// A READ of a record shorter than its record description, from a file
/// of records of varying length. IBM's compiler, under its default
/// VLR(STANDARD), gives the status "04": the length of the record read
/// does not conform to the record description, and the record area past
/// it is undefined. The interpreter follows that default, as it follows
/// TRUNC(STD). GnuCOBOL 3.2 gives "00" for a record within the least and
/// the most of RECORD IS VARYING; past them it gives "04" as well. The
/// length, the characters read and what INTO gets are the same under
/// both. A note stands at the FD of such a file that is read.
#[test]
fn a_record_shorter_than_its_description_is_04_to_ibm_and_00_to_gnucobol() {
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. DIFFERS.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT F ASSIGN TO \"f.dat\"
               ORGANIZATION IS SEQUENTIAL
               FILE STATUS IS FS.
       DATA DIVISION.
       FILE SECTION.
       FD  F
           RECORD IS VARYING IN SIZE FROM 3 TO 6 DEPENDING ON LEN.
       01  REC                 PIC X(6).
       WORKING-STORAGE SECTION.
       01  FS                  PIC XX.
       01  LEN                 PIC 9(2).
       01  INTO-AREA           PIC X(8).
       01  K                   PIC 9.
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN INPUT F.
           DISPLAY \"OPEN \" FS.
           PERFORM VARYING K FROM 1 BY 1 UNTIL K > 5
               READ F INTO INTO-AREA
                   AT END DISPLAY \"AT END\"
                   NOT AT END
                       DISPLAY FS \" \" LEN \" [\" REC(1:LEN) \"] [\"
                           INTO-AREA \"]\"
               END-READ
           END-PERFORM.
           CLOSE F.
           STOP RUN.
";
    // Records of 6, 4, 3, 2 and 6 characters, as GnuCOBOL lays them out.
    let mut data: Vec<u8> = Vec::new();
    for r in [&b"ABCDEF"[..], b"WXYZ", b"pqr", b"st", b"123456"] {
        data.extend_from_slice(&(r.len() as u16).to_be_bytes());
        data.extend_from_slice(&[0, 0]);
        data.extend_from_slice(r);
    }
    let name = "differs-short-record";
    let built = cobol_neo::build(src, name, Level::Warn).unwrap_or_else(|d| panic!("{:#?}", d));
    let noted: Vec<u32> = built
        .diags
        .iter()
        .filter(|d| d.code == cobol_neo::diag::GNUCOBOL)
        .map(|d| d.line)
        .collect();
    assert_eq!(noted, [11], "the FD: {:#?}", built.diags);
    let dir = common::workdir(name);
    let (rd, gd) = (dir.join("reference"), dir.join("gnucobol"));
    std::fs::create_dir_all(&rd).unwrap();
    std::fs::create_dir_all(&gd).unwrap();
    let inputs: [(&str, &[u8]); 1] = [("f.dat", &data)];
    let r = common::run_reference(&built.lowered, &rd, &inputs);
    let g = common::run_cobol(&built.output.cobol, &gd, &inputs);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "OPEN 00\n00 06 [ABCDEF] [ABCDEF  ]\n04 04 [WXYZ] [WXYZ    ]\n04 03 [pqr] [pqr     ]\n\
         04 02 [st] [st      ]\n00 06 [123456] [123456  ]\n"
    );
    assert_eq!(
        String::from_utf8_lossy(&g.stdout),
        "OPEN 00\n00 06 [ABCDEF] [ABCDEF  ]\n00 04 [WXYZ] [WXYZ    ]\n00 03 [pqr] [pqr     ]\n\
         04 02 [st] [st      ]\n00 06 [123456] [123456  ]\n",
        "GnuCOBOL does this as it did in 3.2"
    );
}

/// OPEN INPUT of a file of records of varying length. GnuCOBOL 3.2 looks
/// into the file as it opens it, and gives 39 where the first record is
/// shorter than the least or longer than the most of RECORD IS VARYING;
/// and, of a file the same run opened for output and every WRITE left
/// empty (each refused with 44), it gives 39 too. The interpreter opens
/// both: the first is records, the first of them read with "04" (IBM's
/// default VLR(STANDARD)), and the second an empty file. Translated as
/// written; the generated tests write a record before they read such a
/// file back.
#[test]
fn a_file_of_varying_records_is_opened_otherwise_by_gnucobol() {
    let program = |before: &str| {
        format!(
            "       IDENTIFICATION DIVISION.
       PROGRAM-ID. DIFFERS.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT F ASSIGN TO \"f.dat\"
               ORGANIZATION IS SEQUENTIAL
               FILE STATUS IS FS.
       DATA DIVISION.
       FILE SECTION.
       FD  F
           RECORD IS VARYING IN SIZE FROM 3 TO 6 DEPENDING ON LEN.
       01  REC                 PIC X(6).
       WORKING-STORAGE SECTION.
       01  FS                  PIC XX.
       01  LEN                 PIC 9(2).
       PROCEDURE DIVISION.
       MAIN-PARA.
{}           OPEN INPUT F.
           DISPLAY \"INPUT \" FS.
           READ F.
           DISPLAY \"READ \" FS.
           STOP RUN.
",
            before
        )
    };
    let both_of = |name: &str, src: &str, inputs: &[(&str, &[u8])]| {
        let built = cobol_neo::build(src, name, Level::Warn).unwrap_or_else(|d| panic!("{:#?}", d));
        let dir = common::workdir(name);
        let (rd, gd) = (dir.join("reference"), dir.join("gnucobol"));
        std::fs::create_dir_all(&rd).unwrap();
        std::fs::create_dir_all(&gd).unwrap();
        let r = common::run_reference(&built.lowered, &rd, inputs);
        let g = common::run_cobol(&built.output.cobol, &gd, inputs);
        (
            String::from_utf8_lossy(&r.stdout).into_owned(),
            String::from_utf8_lossy(&g.stdout).into_owned(),
        )
    };
    // The first record of two characters, below the least.
    let mut data: Vec<u8> = Vec::new();
    for rec in [&b"ab"[..], b"cdef"] {
        data.extend_from_slice(&(rec.len() as u16).to_be_bytes());
        data.extend_from_slice(&[0, 0]);
        data.extend_from_slice(rec);
    }
    let (r, g) = both_of("differs-first-short", &program(""), &[("f.dat", &data)]);
    assert_eq!(r, "INPUT 00\nREAD 04\n");
    assert_eq!(
        g, "INPUT 39\nREAD 47\n",
        "GnuCOBOL does this as it did in 3.2"
    );
    // Every WRITE of the run refused.
    let src = program(
        "           OPEN OUTPUT F.
           MOVE 1 TO LEN.
           WRITE REC FROM \"X\".
           DISPLAY \"WRITE \" FS.
           CLOSE F.
",
    );
    let (r, g) = both_of("differs-left-empty", &src, &[]);
    assert_eq!(r, "WRITE 44\nINPUT 00\nREAD 10\n");
    assert_eq!(
        g, "WRITE 44\nINPUT 39\nREAD 47\n",
        "GnuCOBOL does this as it did in 3.2"
    );
    // The same file, made empty by another run, it opens.
    let (r, g) = both_of("differs-empty", &program(""), &[("f.dat", b"")]);
    assert_eq!(r, "INPUT 00\nREAD 10\n");
    assert_eq!(g, r);
}

/// The twentieth difference as a program meets it: a packed number in a
/// record of a LINE SEQUENTIAL file. 123 packed is X"123C", and X"12" is
/// below a space: GnuCOBOL 3.2 does not write the record (71), and the
/// interpreter does (00). A note stands at the item.
#[test]
fn a_packed_item_in_a_line_of_text_gets_a_note() {
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. DIFFERS.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT F ASSIGN TO \"f.txt\"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS.
       DATA DIVISION.
       FILE SECTION.
       FD  F.
       01  REC.
           05  R-NAME          PIC X(4).
           05  R-AMOUNT        PIC S9(3) COMP-3.
           05  R-COUNT         PIC 9(4) BINARY.
       WORKING-STORAGE SECTION.
       01  FS                  PIC XX.
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN OUTPUT F.
           DISPLAY \"OPEN \" FS.
           MOVE \"ABCD\" TO R-NAME.
           MOVE 123 TO R-AMOUNT.
           MOVE 100 TO R-COUNT.
           WRITE REC.
           DISPLAY \"WRITE \" FS.
           CLOSE F.
           DISPLAY \"CLOSE \" FS.
           STOP RUN.
";
    let name = "differs-packed-line";
    let built = cobol_neo::build(src, name, Level::Warn).unwrap_or_else(|d| panic!("{:#?}", d));
    let notes: Vec<&cobol_neo::diag::Diag> = built
        .diags
        .iter()
        .filter(|d| d.code == cobol_neo::diag::GNUCOBOL)
        .collect();
    assert_eq!(notes.len(), 1, "{:#?}", built.diags);
    assert_eq!(notes[0].line, 14, "the first such item: {:#?}", notes);
    assert!(
        notes[0]
            .msg
            .starts_with("R-AMOUNT is packed in a record of the LINE SEQUENTIAL file F"),
        "{}",
        notes[0].msg
    );
    let dir = common::workdir(name);
    let (rd, gd) = (dir.join("reference"), dir.join("gnucobol"));
    std::fs::create_dir_all(&rd).unwrap();
    std::fs::create_dir_all(&gd).unwrap();
    let r = common::run_reference(&built.lowered, &rd, &[]);
    let g = common::run_cobol(&built.output.cobol, &gd, &[]);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "OPEN 00\nWRITE 00\nCLOSE 00\n"
    );
    assert_eq!(r.files["f.txt"], b"ABCD\x12\x3C\x00\x64\n");
    assert_eq!(
        String::from_utf8_lossy(&g.stdout),
        "OPEN 00\nWRITE 71\nCLOSE 00\n",
        "GnuCOBOL does this as it did in 3.2"
    );
    // The same record in a sequential file: no note.
    let plain = src.replace("               ORGANIZATION IS LINE SEQUENTIAL\n", "");
    let built = cobol_neo::build(&plain, name, Level::Warn).unwrap();
    assert!(!built
        .diags
        .iter()
        .any(|d| d.code == cobol_neo::diag::GNUCOBOL));
}

/// REWRITE of a record of a file of records of varying length that is
/// shorter than the record description, at the length it has. The
/// Language Reference has 44 only where "the record was not the same
/// size as the record being replaced"; so the interpreter rewrites it.
/// GnuCOBOL 3.2 rewrites only a record as long as the record
/// description, and refuses a shorter one with 44 even at its own
/// length. Where both refuse, they give the same status: 49 for a file
/// not open I-O, 43 with no READ just before (or after a REWRITE that
/// failed), 44 for another length. A note stands at each REWRITE of
/// such a file.
#[test]
fn a_record_shorter_than_its_description_is_not_rewritten_by_gnucobol() {
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. DIFFERS.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT F ASSIGN TO \"f.dat\"
               ORGANIZATION IS SEQUENTIAL
               FILE STATUS IS FS.
       DATA DIVISION.
       FILE SECTION.
       FD  F
           RECORD IS VARYING IN SIZE FROM 3 TO 6 DEPENDING ON LEN.
       01  REC                 PIC X(6).
       WORKING-STORAGE SECTION.
       01  FS                  PIC XX.
       01  LEN                 PIC 9(2) VALUE 0.
       PROCEDURE DIVISION.
       MAIN-PARA.
           REWRITE REC.
           DISPLAY \"CLOSED \" FS.
           OPEN I-O F.
           REWRITE REC.
           DISPLAY \"NO READ \" FS.
           READ F.
           MOVE \"wxyz\" TO REC.
           REWRITE REC.
           DISPLAY \"FOUR AT FOUR \" FS.
           READ F.
           MOVE 4 TO LEN.
           REWRITE REC.
           DISPLAY \"THREE AT FOUR \" FS.
           REWRITE REC.
           DISPLAY \"AGAIN \" FS.
           READ F.
           REWRITE REC FROM \"uvwxyz\".
           DISPLAY \"SIX AT SIX \" FS.
           CLOSE F.
           STOP RUN.
";
    let mut data: Vec<u8> = Vec::new();
    for r in [&b"ABCD"[..], b"EFG", b"HIJKLM"] {
        data.extend_from_slice(&(r.len() as u16).to_be_bytes());
        data.extend_from_slice(&[0, 0]);
        data.extend_from_slice(r);
    }
    let name = "differs-short-rewrite";
    let built = cobol_neo::build(src, name, Level::Warn).unwrap_or_else(|d| panic!("{:#?}", d));
    let notes = built
        .diags
        .iter()
        .filter(|d| d.code == cobol_neo::diag::GNUCOBOL && d.msg.starts_with("REWRITE REC"))
        .count();
    assert_eq!(notes, 6, "one at each REWRITE: {:#?}", built.diags);
    let dir = common::workdir(name);
    let (rd, gd) = (dir.join("reference"), dir.join("gnucobol"));
    std::fs::create_dir_all(&rd).unwrap();
    std::fs::create_dir_all(&gd).unwrap();
    let inputs: [(&str, &[u8]); 1] = [("f.dat", &data)];
    let r = common::run_reference(&built.lowered, &rd, &inputs);
    let g = common::run_cobol(&built.output.cobol, &gd, &inputs);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "CLOSED 49\nNO READ 43\nFOUR AT FOUR 00\nTHREE AT FOUR 44\nAGAIN 43\nSIX AT SIX 00\n"
    );
    assert_eq!(
        String::from_utf8_lossy(&g.stdout),
        "CLOSED 49\nNO READ 43\nFOUR AT FOUR 44\nTHREE AT FOUR 44\nAGAIN 43\nSIX AT SIX 00\n",
        "GnuCOBOL does this as it did in 3.2"
    );
    let file = |recs: &[&[u8]]| {
        let mut out = Vec::new();
        for r in recs {
            out.extend_from_slice(&(r.len() as u16).to_be_bytes());
            out.extend_from_slice(&[0, 0]);
            out.extend_from_slice(r);
        }
        out
    };
    assert_eq!(r.files["f.dat"], file(&[b"wxyz", b"EFG", b"uvwxyz"]));
    assert_eq!(g.files["f.dat"], file(&[b"ABCD", b"EFG", b"uvwxyz"]));
}
