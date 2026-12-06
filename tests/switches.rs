// SPDX-License-Identifier: AGPL-3.0-only
//! Switches: an item a program sets to say what happened, and tests later.
//! NEO5 follows one set from the FILE STATUS, and one set from that one,
//! and stays with what it reports where a way round the switch is left.
mod common;

use cobol_neo::check_source;
use cobol_neo::diag::{Diag, Level, Sev, GNUCOBOL};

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

fn lines(src: &str, code: &str) -> Vec<u32> {
    findings(src, code).iter().map(|d| d.line).collect()
}

/// What the reference interpreter saw a run read before it was set.
fn seen_unset(src: &str, name: &str, inputs: &[(&str, &[u8])]) -> Vec<u32> {
    let built = cobol_neo::build(src, name, Level::Warn).expect("translated");
    let dir = common::workdir(name);
    for (file, data) in inputs {
        std::fs::write(dir.join(file), data).unwrap();
    }
    let run = cobol_neo::interp::run(&built.lowered, &dir);
    assert!(run.error.is_none(), "the run stopped: {:?}", run.error);
    run.trace.uninitialised
}

/// A program that reads a file through, in the way of many a batch
/// program: the READ is in a paragraph of its own, which turns the FILE
/// STATUS into a result, and the result into the switch the loop goes by.
/// `result` sets RES from FS, `switch` sets SW from RES, `loop_body` is
/// what the loop does with a record.
fn reader(result: &str, switch: &str, loop_body: &str, more: &str, end: &str) -> String {
    format!(
        "       IDENTIFICATION DIVISION.
       PROGRAM-ID. READER.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT IN-F ASSIGN TO \"in.dat\"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS FS.
       DATA DIVISION.
       FILE SECTION.
       FD  IN-F.
       01  IN-REC.
           05  I-N             PIC 9(3).
           05  I-X             PIC X(3).
       WORKING-STORAGE SECTION.
       01  FS                  PIC XX.
       01  RES                 PIC S9(4) COMP.
           88  RES-OK          VALUE 0.
           88  RES-END         VALUE 16.
       01  SW                  PIC X VALUE \"N\".
       01  CNT                 PIC 9(2) VALUE 0.
       01  W-N                 PIC 9(3).
       01  ABCODE              PIC S9(9) BINARY.
       01  TIMING              PIC S9(9) BINARY.
       PROCEDURE DIVISION.
       MAIN-PARA.
           OPEN INPUT IN-F.
           IF FS NOT = \"00\" DISPLAY \"OPEN \" FS END-IF.
           PERFORM UNTIL SW = \"Y\" OR CNT > 4
               ADD 1 TO CNT
               IF SW = \"N\"
                   PERFORM GET-NEXT
{}               END-IF
           END-PERFORM.
           CLOSE IN-F.
           IF FS NOT = \"00\" DISPLAY \"CLOSE \" FS END-IF.
           DISPLAY \"DONE\".
           {}.
       GET-NEXT.
           READ IN-F.
{}{}           CONTINUE.
{}",
        loop_body, end, result, switch, more
    )
}

const BY_IF: &str = "\
\x20          IF FS = \"00\"
               MOVE 0 TO RES
           ELSE
               IF FS = \"10\"
                   MOVE 16 TO RES
               ELSE
                   MOVE 12 TO RES
               END-IF
           END-IF
";

const BY_EVALUATE: &str = "\
\x20          EVALUATE FS
               WHEN \"00\" MOVE 0 TO RES
               WHEN \"10\" MOVE 16 TO RES
               WHEN OTHER MOVE 12 TO RES
           END-EVALUATE
";

/// The switch from the result; `{}` is what an error is answered with.
fn switch_by_if(error: &str) -> String {
    format!(
        "\x20          IF RES-OK
               CONTINUE
           ELSE
               IF RES-END
                   MOVE \"Y\" TO SW
               ELSE
                   DISPLAY \"READ ERROR \" FS
                   {}
               END-IF
           END-IF
",
        error
    )
}

fn switch_by_evaluate(error: &str) -> String {
    format!(
        "\x20          EVALUATE RES
               WHEN 0 CONTINUE
               WHEN 16 MOVE \"Y\" TO SW
               WHEN OTHER
                   DISPLAY \"READ ERROR \" FS
                   {}
           END-EVALUATE
",
        error
    )
}

fn switch_by_evaluate_true(error: &str) -> String {
    format!(
        "\x20          EVALUATE TRUE
               WHEN RES-OK CONTINUE
               WHEN RES-END SET RES-END TO TRUE MOVE \"Y\" TO SW
               WHEN OTHER
                   DISPLAY \"READ ERROR \" FS
                   {}
           END-EVALUATE
",
        error
    )
}

const USE_UNDER_THE_SWITCH: &str = "\
\x20                  IF SW = \"N\"
                       DISPLAY \"REC \" I-N \" \" I-X
                   END-IF
";

const ABEND: &str = "\
\x20      ABEND-PARA.
           MOVE 999 TO ABCODE.
           MOVE 0 TO TIMING.
           CALL 'CEE3ABD' USING ABCODE, TIMING.
";

const TWO_RECORDS: &[u8] = b"001AAA\n002BBB\n";

#[test]
fn a_switch_set_from_a_switch_set_from_the_status_is_followed() {
    for (n, (result, switch)) in [
        (BY_IF, switch_by_if("STOP RUN")),
        (BY_EVALUATE, switch_by_if("STOP RUN")),
        (BY_IF, switch_by_evaluate("STOP RUN")),
        (BY_EVALUATE, switch_by_evaluate_true("STOP RUN")),
    ]
    .into_iter()
    .enumerate()
    {
        // Whether the program ends the run or goes back to a caller.
        for end in ["STOP RUN", "GOBACK"] {
            let src = reader(result, &switch, USE_UNDER_THE_SWITCH, "", end);
            assert_eq!(lines(&src, "NEO5"), Vec::<u32>::new(), "{}", src);
            assert_eq!(lines(&src, "NEO6"), Vec::<u32>::new(), "{}", src);
            let name = format!("switch-chain-{}-{}", n, end.len());
            let out = common::differential(&name, &src, &[("in.dat", TWO_RECORDS)]);
            assert_eq!(
                String::from_utf8_lossy(&out.stdout),
                "REC 001 AAA\nREC 002 BBB\nDONE\n"
            );
            let out = common::differential(&name, &src, &[("in.dat", b"")]);
            assert_eq!(String::from_utf8_lossy(&out.stdout), "DONE\n");
        }
    }
}

#[test]
fn a_switch_written_in_hexadecimal_is_followed_as_one_in_characters() {
    // X"59" is "Y", X"4E" is "N", X"3030" is "00" and X"3130" is "10":
    // the checks go by the characters a literal stands for.
    let plain = reader(
        BY_IF,
        &switch_by_if("STOP RUN"),
        USE_UNDER_THE_SWITCH,
        "",
        "STOP RUN",
    );
    let hex = |s: &str| {
        s.replace("\"Y\"", "X\"59\"")
            .replace("\"N\"", "X\"4E\"")
            .replace("\"00\"", "X\"3030\"")
            .replace("\"10\"", "X\"3130\"")
    };
    // All of it in hexadecimal; then only the tests, the stores and the
    // VALUE left in characters.
    let all = hex(&plain);
    assert_eq!(all.matches("X\"").count(), 9, "{}", all);
    let tests_only = plain
        .replace("SW = \"Y\"", "SW = X\"59\"")
        .replace("SW = \"N\"", "SW = X\"4E\"")
        .replace("FS = \"00\"", "FS = X\"3030\"")
        .replace("FS = \"10\"", "FS = X\"3130\"");
    assert_eq!(tests_only.matches("X\"").count(), 5, "{}", tests_only);
    for (n, src) in [all, tests_only].iter().enumerate() {
        assert_eq!(lines(src, "NEO5"), Vec::<u32>::new(), "{}", src);
        assert_eq!(lines(src, "NEO6"), Vec::<u32>::new(), "{}", src);
        let name = format!("switch-hex-{}", n);
        let out = common::differential(&name, src, &[("in.dat", TWO_RECORDS)]);
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "REC 001 AAA\nREC 002 BBB\nDONE\n"
        );
    }
    // X"D5" is N in EBCDIC, and here it is the byte written: a switch
    // tested for it is not tested for "N". The checks see that it never
    // holds that byte, and report nothing under the test; a run shows
    // the same: no record is read.
    let ebcdic = plain.replace("SW = \"N\"", "SW = X\"D5\"");
    assert_eq!(lines(&ebcdic, "NEO5"), Vec::<u32>::new(), "{}", ebcdic);
    let out = common::differential("switch-hex-ebcdic", &ebcdic, &[("in.dat", TWO_RECORDS)]);
    assert_eq!(String::from_utf8_lossy(&out.stdout), "DONE\n");
}

#[test]
fn an_error_that_is_not_answered_leaves_the_switch_saying_nothing() {
    // The error is displayed and the paragraph ends: the switch is still
    // "N", and no record was read.
    let src = reader(
        BY_IF,
        &switch_by_if("CONTINUE"),
        USE_UNDER_THE_SWITCH,
        "",
        "STOP RUN",
    );
    let at = line_of(&src, "DISPLAY \"REC \"");
    assert_eq!(lines(&src, "NEO5"), vec![at, at], "{}", src);
    // And a run shows it: with no file there, OPEN gives 35 and each READ
    // 47, and the record area is displayed with nothing in it.
    assert_eq!(seen_unset(&src, "switch-unanswered", &[]), vec![at]);
    // The same where the result is 0 for anything but the end.
    let careless = "\
\x20          IF FS = \"10\"
               MOVE 16 TO RES
           ELSE
               MOVE 0 TO RES
           END-IF
";
    let src = reader(
        careless,
        &switch_by_if("STOP RUN"),
        USE_UNDER_THE_SWITCH,
        "",
        "STOP RUN",
    );
    let at = line_of(&src, "DISPLAY \"REC \"");
    assert_eq!(lines(&src, "NEO5"), vec![at, at], "{}", src);
    assert_eq!(seen_unset(&src, "switch-careless", &[]), vec![at]);
}

#[test]
fn a_record_used_outside_the_test_of_the_switch_is_still_found() {
    // After the end of the file the switch is "Y", and the statement
    // after END-IF runs all the same.
    let body = "\
\x20                  IF SW = \"N\"
                       DISPLAY \"REC \" I-N \" \" I-X
                   END-IF
                   MOVE I-N TO W-N
";
    let src = reader(BY_IF, &switch_by_if("STOP RUN"), body, "", "STOP RUN");
    let at = line_of(&src, "MOVE I-N TO W-N");
    assert_eq!(lines(&src, "NEO5"), vec![at], "{}", src);
    // A file with nothing in it: the first READ meets the end, and I-N is
    // moved with no record ever read.
    assert_eq!(
        seen_unset(&src, "switch-outside", &[("in.dat", b"")]),
        vec![at]
    );
    // With records in it, the same statement moves the last one again
    // once the end is met; the first time round, the record is there.
    assert_eq!(
        seen_unset(&src, "switch-outside-2", &[("in.dat", TWO_RECORDS)]),
        vec![at]
    );
}

#[test]
fn what_is_stored_into_the_switch_or_read_again_ends_what_it_said() {
    // The switch is set again by hand: it no longer says a record was read.
    let body = "\
\x20                  MOVE \"N\" TO SW
                   IF SW = \"N\"
                       DISPLAY \"REC \" I-N \" \" I-X
                   END-IF
";
    let src = reader(BY_IF, &switch_by_if("STOP RUN"), body, "", "STOP RUN");
    let at = line_of(&src, "DISPLAY \"REC \"");
    assert_eq!(lines(&src, "NEO5"), vec![at, at], "{}", src);
    // Another READ, not looked at: the record the switch spoke for is gone.
    let body = "\
\x20                  READ IN-F
                   IF SW = \"N\"
                       DISPLAY \"REC \" I-N \" \" I-X
                   END-IF
";
    let src = reader(BY_IF, &switch_by_if("STOP RUN"), body, "", "STOP RUN");
    let at = line_of(&src, "DISPLAY \"REC \"");
    assert_eq!(lines(&src, "NEO5"), vec![at, at], "{}", src);
    // The result stored into between the READ and its test.
    let switch = format!("           MOVE 0 TO RES\n{}", switch_by_if("STOP RUN"));
    let src = reader(BY_IF, &switch, USE_UNDER_THE_SWITCH, "", "STOP RUN");
    let at = line_of(&src, "DISPLAY \"REC \"");
    assert_eq!(lines(&src, "NEO5"), vec![at, at], "{}", src);
}

#[test]
fn a_switch_of_three_values() {
    let program = |test: &str| {
        format!(
            "       IDENTIFICATION DIVISION.
       PROGRAM-ID. THREE.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  KIND                PIC X.
       01  SW                  PIC X.
       01  X                   PIC 9(3).
       PROCEDURE DIVISION.
       MAIN-PARA.
           ACCEPT KIND.
           EVALUATE KIND
               WHEN \"A\" MOVE 1 TO X MOVE \"A\" TO SW
               WHEN \"B\" MOVE 2 TO X MOVE \"B\" TO SW
               WHEN OTHER MOVE \"C\" TO SW
           END-EVALUATE.
           {}
               DISPLAY \"X \" X
           END-IF.
           STOP RUN.
",
            test
        )
    };
    for quiet in [
        "IF SW = \"A\"",
        "IF SW = \"B\"",
        "IF SW NOT = \"C\"",
        "IF NOT SW = \"C\"",
        "IF SW = \"A\" AND KIND = \"A\"",
        // SW is never "D": the statement under it cannot be reached.
        "IF SW = \"D\"",
    ] {
        let src = program(quiet);
        assert_eq!(lines(&src, "NEO5"), Vec::<u32>::new(), "{}", src);
    }
    for told in [
        "IF SW = \"C\"",
        "IF SW NOT = \"A\"",
        "IF SW NOT = \"B\"",
        "IF KIND = \"A\" OR SW = \"A\"",
    ] {
        let src = program(told);
        assert_eq!(
            lines(&src, "NEO5"),
            vec![line_of(&src, "DISPLAY \"X \"")],
            "{}",
            src
        );
    }
}

#[test]
fn zero_and_space_are_values_of_a_switch_too() {
    let program = |set: &str, test: &str| {
        format!(
            "       IDENTIFICATION DIVISION.
       PROGRAM-ID. FIGS.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  KIND                PIC X.
       01  RES                 PIC S9(4) COMP.
           88  RES-OK          VALUE ZERO.
       01  FLAG                PIC X(3).
           88  FLAG-OFF        VALUE SPACES.
       01  X                   PIC 9(3).
       PROCEDURE DIVISION.
       MAIN-PARA.
           ACCEPT KIND.
           IF KIND = \"A\"
               MOVE 1 TO X
               {}
           ELSE
               MOVE 8 TO RES
               MOVE \"ON\" TO FLAG
           END-IF.
           {}
               DISPLAY \"X \" X
           END-IF.
           STOP RUN.
",
            set, test
        )
    };
    for (set, test) in [
        ("MOVE ZERO TO RES", "IF RES = 0"),
        ("MOVE 0 TO RES", "IF RES = ZERO"),
        ("MOVE ZEROS TO RES", "IF RES-OK"),
        ("SET RES-OK TO TRUE", "IF RES = 00"),
        ("MOVE SPACES TO FLAG", "IF FLAG = SPACE"),
        ("MOVE \" \" TO FLAG", "IF FLAG-OFF"),
        ("SET FLAG-OFF TO TRUE", "IF FLAG NOT = \"ON\""),
    ] {
        let src = program(set, test);
        assert_eq!(lines(&src, "NEO5"), Vec::<u32>::new(), "{}", src);
    }
    for (set, test) in [
        ("MOVE ZERO TO RES", "IF RES = 8"),
        ("MOVE ZERO TO RES", "IF RES NOT = 0"),
        ("MOVE SPACES TO FLAG", "IF FLAG = \"ON\""),
        ("MOVE SPACES TO FLAG", "IF NOT FLAG-OFF"),
    ] {
        let src = program(set, test);
        assert_eq!(
            lines(&src, "NEO5"),
            vec![line_of(&src, "DISPLAY \"X \"")],
            "{}",
            src
        );
    }
}

#[test]
fn value_says_what_an_item_holds_only_in_a_program_that_ends_the_run() {
    // SW has the VALUE "N". Where it is "Y", is it this run that set it,
    // and Z with it? In a program that ends the run, yes. One that goes
    // back to its caller is entered again as it was left: the second time
    // SW is "Y" from the start, and Z may never have been set.
    let program = |end: &str| {
        format!(
            "       IDENTIFICATION DIVISION.
       PROGRAM-ID. AGAIN.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  SW                  PIC X VALUE \"N\".
       01  Z                   PIC 9(3).
       LINKAGE SECTION.
       01  C                   PIC 9.
       PROCEDURE DIVISION USING C.
       MAIN-PARA.
           IF C = 1
               MOVE \"Y\" TO SW
               MOVE 2 TO Z
           END-IF.
           IF SW = \"Y\"
               DISPLAY \"Z \" Z
           END-IF.
           MOVE \"Y\" TO SW.
           {}.
",
            end
        )
    };
    assert_eq!(lines(&program("STOP RUN"), "NEO5"), Vec::<u32>::new());
    let src = program("GOBACK");
    assert_eq!(lines(&src, "NEO5"), vec![line_of(&src, "DISPLAY \"Z \"")]);
    // Running off the end goes back to the caller as GOBACK does.
    let src = program("CONTINUE");
    assert_eq!(lines(&src, "NEO5"), vec![line_of(&src, "DISPLAY \"Z \"")]);
    // Set by a statement of this run, the switch is known whatever the
    // program does at its end.
    let src = program("GOBACK").replace(
        "       MAIN-PARA.\n",
        "       MAIN-PARA.\n           MOVE \"N\" TO SW.\n",
    );
    assert_eq!(lines(&src, "NEO5"), Vec::<u32>::new(), "{}", src);
}

#[test]
fn a_call_of_cee3abd_does_not_come_back() {
    // The error is answered by the abend service of IBM Language
    // Environment: no way on from there, and the switch is followed.
    let src = reader(
        BY_IF,
        &switch_by_if("PERFORM ABEND-PARA"),
        USE_UNDER_THE_SWITCH,
        ABEND,
        "GOBACK",
    );
    assert_eq!(lines(&src, "NEO5"), Vec::<u32>::new(), "{}", src);
    let notes: Vec<Diag> = check_source(&src, Level::Warn)
        .expect("checked")
        .analysis
        .diags
        .into_iter()
        .filter(|d| d.code == GNUCOBOL)
        .collect();
    assert_eq!(notes.len(), 1, "{:#?}", notes);
    assert_eq!(notes[0].line, line_of(&src, "CALL 'CEE3ABD'"));
    assert!(notes[0].msg.contains("does not come back"));
    // What it is given is read.
    let unset = src.replace("           MOVE 999 TO ABCODE.\n", "");
    assert_eq!(
        lines(&unset, "NEO5"),
        vec![line_of(&unset, "CALL 'CEE3ABD'")]
    );
    // CEE3AB2 is the same service with a reason code.
    let ab2 = src.replace(
        "CALL 'CEE3ABD' USING ABCODE, TIMING",
        "CALL 'CEE3AB2' USING ABCODE, TIMING, TIMING",
    );
    assert_eq!(lines(&ab2, "NEO5"), Vec::<u32>::new(), "{}", ab2);
    // Any other program comes back, as far as the checks know, with the
    // switch as it was and no record read. So does one named in small
    // letters, which is not the name IBM gives the service.
    for other in ["'ABORTIT'", "'cee3abd'"] {
        let src = src.replace("'CEE3ABD'", other);
        let at = line_of(&src, "DISPLAY \"REC \"");
        assert_eq!(lines(&src, "NEO5"), vec![at, at], "{}", src);
    }
    // With ON EXCEPTION there is a way on: where the service is not there.
    let caught = src.replace(
        "CALL 'CEE3ABD' USING ABCODE, TIMING.",
        "CALL 'CEE3ABD' USING ABCODE, TIMING\n               ON EXCEPTION DISPLAY \"NO ABEND\"\n           END-CALL.",
    );
    let at = line_of(&caught, "DISPLAY \"REC \"");
    assert_eq!(lines(&caught, "NEO5"), vec![at, at], "{}", caught);
}

#[test]
fn the_run_ends_at_cee3abd_in_the_interpreter_and_under_gnucobol() {
    let src = "       IDENTIFICATION DIVISION.
       PROGRAM-ID. ABENDS.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  ABCODE              PIC S9(9) BINARY.
       01  TIMING              PIC S9(9) BINARY.
       PROCEDURE DIVISION.
       MAIN-PARA.
           DISPLAY \"BEFORE\".
           MOVE 999 TO ABCODE.
           MOVE 0 TO TIMING.
           CALL 'CEE3ABD' USING ABCODE, TIMING.
           DISPLAY \"AFTER\".
           STOP RUN.
";
    let built = cobol_neo::build(src, "abends.cbl", Level::Warn).expect("translated");
    let dir = common::workdir("abends");
    let run = cobol_neo::interp::run(&built.lowered, &dir);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "BEFORE\n");
    let said = run.error.expect("the run is ended");
    assert!(said.contains("ended with an abend, code 999"), "{}", said);
    assert_ne!(run.code, 0);
    // GnuCOBOL has no such service: it stops at the CALL too, with its
    // own words for it.
    let gnu = common::run_cobol(&built.output.cobol, &dir, &[]);
    assert_eq!(String::from_utf8_lossy(&gnu.stdout), "BEFORE\n");
    assert_ne!(gnu.code, 0);

    // A program given under that name stands in for the service, as long
    // as it ends the run. One that comes back is not followed further.
    let stops = "       IDENTIFICATION DIVISION.
       PROGRAM-ID. CEE3ABD.
       DATA DIVISION.
       LINKAGE SECTION.
       01  A                   PIC S9(9) BINARY.
       01  T                   PIC S9(9) BINARY.
       PROCEDURE DIVISION USING A T.
           DISPLAY \"ABEND \" A.
           STOP RUN.
";
    let stand_in = cobol_neo::build(stops, "cee3abd.cbl", Level::Warn).expect("translated");
    let run = cobol_neo::interp::run_with(
        &built.lowered,
        &[&stand_in.lowered],
        &dir,
        cobol_neo::interp::MAX_STEPS,
    );
    assert_eq!(run.error, None);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "BEFORE\nABEND +000000999\n"
    );
    let comes_back = stops.replace("STOP RUN", "GOBACK");
    let stand_in = cobol_neo::build(&comes_back, "cee3abd.cbl", Level::Warn).expect("translated");
    let run = cobol_neo::interp::run_with(
        &built.lowered,
        &[&stand_in.lowered],
        &dir,
        cobol_neo::interp::MAX_STEPS,
    );
    let said = run.error.expect("the run is ended");
    assert!(said.contains("there is no return from it"), "{}", said);
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "BEFORE\nABEND +000000999\n"
    );
}
