// SPDX-License-Identifier: AGPL-3.0-only
//! CALL and the LINKAGE SECTION: a called program works on the storage it
//! is passed BY REFERENCE and on a copy of what it is passed BY CONTENT;
//! it keeps its own storage from one CALL to the next until CANCEL; and
//! the checks take what was passed BY REFERENCE for changed.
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
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. CALLER.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n{}       PROCEDURE DIVISION.\n       MAIN-PARA.\n{}           STOP RUN.\n",
        data, body
    )
}

const MAIN: &str = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. MAINP.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  A                   PIC 9(4) VALUE 5.
       01  B                   PIC S9(4) BINARY VALUE 7.
       01  OUT-REC.
           05  TOTAL           PIC 9(6).
           05  MSG             PIC X(8).
       01  PROG-NAME           PIC X(8) VALUE \"ADDER\".
       PROCEDURE DIVISION.
       MAIN-PARA.
           CALL \"ADDER\" USING A B OUT-REC.
           DISPLAY TOTAL \" \" MSG \" \" A.
           CALL PROG-NAME USING BY CONTENT A BY REFERENCE B OUT-REC
               ON EXCEPTION MOVE \"NO ADDER\" TO MSG
               NOT ON EXCEPTION DISPLAY \"CALLED\"
           END-CALL.
           DISPLAY TOTAL \" \" MSG \" \" A.
           CANCEL \"ADDER\".
           CALL \"ADDER\" USING A B OUT-REC.
           DISPLAY TOTAL \" \" MSG \" \" A.
           CALL \"MISSING\" USING A
               ON EXCEPTION DISPLAY \"NO SUCH PROGRAM\"
           END-CALL.
           STOP RUN.
";

const ADDER: &str = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. ADDER.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  CALLS               PIC 9(2) VALUE 0.
       LINKAGE SECTION.
       01  X                   PIC 9(4).
       01  Y                   PIC S9(4) BINARY.
       01  RESULT.
           05  R-TOTAL         PIC 9(6).
           05  R-MSG.
               10  R-WORD      PIC X(6).
               10  R-CALLS     PIC 9(2).
       PROCEDURE DIVISION USING X Y RESULT.
       MAIN-PARA.
           ADD 1 TO CALLS.
           COMPUTE R-TOTAL = X + Y.
           MOVE \"CALL\" TO R-WORD.
           MOVE CALLS TO R-CALLS.
           ADD 1 TO X.
           GOBACK.
";

#[test]
fn a_called_program_works_on_what_it_is_passed() {
    let r = common::differential_calls("call_basic", MAIN, &[ADDER], &[]);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        // BY REFERENCE: A comes back one more. BY CONTENT: it does not.
        // The second CALL finds CALLS as the first left it; after CANCEL
        // it starts again.
        "000012 CALL  01 0006\n\
         CALLED\n\
         000013 CALL  02 0006\n\
         000013 CALL  01 0007\n\
         NO SUCH PROGRAM\n"
    );
}

#[test]
fn a_hexadecimal_literal_is_passed_as_its_bytes() {
    let main = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. HEXCALL.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  A                   PIC X(4) VALUE \"WXYZ\".
       PROCEDURE DIVISION.
       MAIN-PARA.
           CALL \"SHOW\" USING BY CONTENT X\"41FF0043\" A.
           CALL \"SHOW\" USING BY CONTENT \"41FF\" BY CONTENT X'7a7A7b7B'.
           STOP RUN.
";
    let show = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. SHOW.
       DATA DIVISION.
       LINKAGE SECTION.
       01  P                   PIC X(4).
       01  Q                   PIC X(4).
       PROCEDURE DIVISION USING P Q.
       MAIN-PARA.
           DISPLAY \"[\" P \"][\" Q \"]\".
           IF P = X\"41FF0043\" DISPLAY \"THE BYTES\" END-IF.
           GOBACK.
";
    let r = common::differential_calls("call_hex", main, &[show], &[]);
    assert_eq!(r.stdout, b"[A\xFF\x00C][WXYZ]\nTHE BYTES\n[41FF][zz{{]\n");
}

#[test]
fn calls_go_on_through_called_programs_and_stop_run_ends_them_all() {
    let main = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. TOP.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  N                   PIC 9(3) VALUE 1.
       PROCEDURE DIVISION.
       MAIN-PARA.
           CALL \"MIDDLE\" USING N.
           DISPLAY \"TOP \" N.
           CALL \"MIDDLE\" USING N.
           DISPLAY \"NOT REACHED\".
           STOP RUN.
";
    let middle = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. MIDDLE.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  SEEN                PIC 9 VALUE 0.
       LINKAGE SECTION.
       01  N                   PIC 9(3).
       PROCEDURE DIVISION USING N.
       MIDDLE-PARA.
           ADD 1 TO SEEN.
           CALL \"BOTTOM\" USING N SEEN.
           DISPLAY \"MIDDLE \" N \" \" SEEN.
";
    let bottom = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. BOTTOM.
       DATA DIVISION.
       LINKAGE SECTION.
       01  N                   PIC 9(3).
       01  TIMES-IN            PIC 9.
       PROCEDURE DIVISION USING N TIMES-IN.
       BOTTOM-PARA.
           MULTIPLY 10 BY N.
           IF TIMES-IN = 2
               DISPLAY \"BOTTOM STOPS \" N
               MOVE 7 TO RETURN-CODE
               STOP RUN
           END-IF.
           EXIT PROGRAM.
";
    let r = common::differential_calls("call_nested", main, &[middle, bottom], &[]);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        // MIDDLE has no GOBACK: the end of a called program goes back.
        "MIDDLE 010 1\nTOP 010\nBOTTOM STOPS 100\n"
    );
    assert_eq!(r.code, 7, "the RETURN-CODE of the program that stopped");
}

#[test]
fn a_called_program_keeps_its_files() {
    let main = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. LOGS.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  LINE-OUT            PIC X(10).
       01  WHAT                PIC X VALUE \"W\".
       PROCEDURE DIVISION.
       MAIN-PARA.
           MOVE \"FIRST\" TO LINE-OUT.
           CALL \"LOGGER\" USING WHAT LINE-OUT.
           MOVE \"SECOND\" TO LINE-OUT.
           CALL \"LOGGER\" USING WHAT LINE-OUT.
           MOVE \"C\" TO WHAT.
           CALL \"LOGGER\" USING WHAT LINE-OUT.
           DISPLAY \"RC \" WHAT.
           STOP RUN.
";
    let logger = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. LOGGER.
       ENVIRONMENT DIVISION.
       INPUT-OUTPUT SECTION.
       FILE-CONTROL.
           SELECT LOG-FILE ASSIGN TO \"log.txt\"
               ORGANIZATION IS LINE SEQUENTIAL
               FILE STATUS IS ST.
       DATA DIVISION.
       FILE SECTION.
       FD  LOG-FILE.
       01  LOG-REC             PIC X(10).
       WORKING-STORAGE SECTION.
       01  ST                  PIC X(2).
       01  IS-OPEN             PIC X VALUE \"N\".
       LINKAGE SECTION.
       01  WHAT                PIC X.
       01  TEXT-IN             PIC X(10).
       PROCEDURE DIVISION USING WHAT TEXT-IN.
       LOGGER-PARA.
           IF IS-OPEN = \"N\"
               OPEN OUTPUT LOG-FILE
               IF ST NOT = \"00\"
                   MOVE \"E\" TO WHAT
                   GOBACK
               END-IF
               MOVE \"Y\" TO IS-OPEN
           END-IF.
           IF WHAT = \"C\"
               CLOSE LOG-FILE
               IF ST NOT = \"00\"
                   MOVE \"E\" TO WHAT
               END-IF
               MOVE \"N\" TO IS-OPEN
               GOBACK
           END-IF.
           WRITE LOG-REC FROM TEXT-IN.
           IF ST NOT = \"00\"
               MOVE \"E\" TO WHAT
           END-IF.
           GOBACK.
";
    let r = common::differential_calls("call_files", main, &[logger], &[]);
    assert_eq!(r.files["log.txt"], b"FIRST\nSECOND\n");
    assert_eq!(String::from_utf8_lossy(&r.stdout), "RC C\n");
}

#[test]
fn the_translation_is_the_call_again() {
    let b = build(MAIN, "t.cbl", Level::Warn).unwrap_or_else(|d| panic!("{:#?}", d));
    let want = "\
\x20          CALL \"ADDER\" USING A B OUT-REC.
           DISPLAY TOTAL \" \" MSG \" \" A.
           CALL PROG-NAME USING BY CONTENT A BY REFERENCE B OUT-REC
               ON EXCEPTION
                   MOVE \"NO ADDER\" TO MSG
               NOT ON EXCEPTION
                   DISPLAY \"CALLED\"
           END-CALL.
           DISPLAY TOTAL \" \" MSG \" \" A.
           CANCEL \"ADDER\".
";
    assert!(b.output.cobol.contains(want), "{}", b.output.cobol);
    let sub = build(ADDER, "t.cbl", Level::Warn).unwrap_or_else(|d| panic!("{:#?}", d));
    let want = "\
\x20      LINKAGE SECTION.
       01  X PIC 9(4).
       01  Y PIC S9(4) BINARY.
       01  RESULT.
           05  R-TOTAL PIC 9(6).
           05  R-MSG.
               10  R-WORD PIC X(6).
               10  R-CALLS PIC 9(2).
       PROCEDURE DIVISION USING X Y RESULT.
       MAIN-PARA.
";
    assert!(sub.output.cobol.contains(want), "{}", sub.output.cobol);
}

#[test]
fn what_is_passed_by_reference_is_taken_for_changed() {
    // An item passed BY REFERENCE need not be set, and is set afterwards;
    // one passed BY CONTENT is read.
    let data = "\
\x20      01  ANSWER              PIC 9(4).
       01  QUESTION            PIC 9(4).
       01  OTHER-ONE           PIC 9(4).
       01  PROG                PIC X(8).
";
    let body = "\
\x20          CALL \"ASK\" USING BY CONTENT QUESTION BY REFERENCE ANSWER.
           DISPLAY ANSWER.
           DISPLAY OTHER-ONE.
           CALL PROG USING ANSWER.
";
    let src = program(data, body);
    let neo5: Vec<u32> = findings(&src, "NEO5").iter().map(|d| d.line).collect();
    assert_eq!(
        neo5,
        [
            line_of(&src, "CALL \"ASK\""),
            line_of(&src, "DISPLAY OTHER-ONE"),
            line_of(&src, "CALL PROG"),
        ],
        "QUESTION is read unset, ANSWER is not; PROG holds no name"
    );

    // What was known of an item is known no longer: its value, so a
    // subscript gets its check again.
    let data = "\
\x20      01  K                   PIC 9 VALUE 1.
       01  T.
           05  E               PIC 9 OCCURS 5 VALUE 0.
";
    let by = |how: &str| {
        program(
            data,
            &format!(
                "           MOVE 3 TO K.\n           CALL \"SUB\" USING {} K.\n           MOVE 1 TO E(K).\n",
                how
            ),
        )
    };
    let notes = |src: &str| -> usize {
        check_source(src, Level::Warn)
            .unwrap()
            .analysis
            .diags
            .iter()
            .filter(|d| d.code == "NEO7")
            .count()
    };
    assert_eq!(notes(&by("BY CONTENT")), 0, "K is still 3");
    assert_eq!(notes(&by("BY REFERENCE")), 1, "K is whatever SUB left");
    let b = build(&by("BY REFERENCE"), "t.cbl", Level::Warn).unwrap();
    assert!(
        b.output.cobol.contains("IF K < 1 OR K > 5"),
        "{}",
        b.output.cobol
    );
}

#[test]
fn a_validated_record_passed_by_reference_is_validated_no_longer() {
    let src = |how: &str| {
        format!(
            "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. V IS NEO PROGRAM.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n       01  IN-REC UNTRUSTED.\n           05  QTY             PIC 9(3).\n       01  TOTAL               PIC 9(4) VALUE 0.\n       PROCEDURE DIVISION.\n       MAIN-PARA.\n           MOVE \"012\" TO IN-REC.\n           VALIDATE IN-REC\n               INVALID\n                   DISPLAY \"BAD\"\n               NOT INVALID\n                   CALL \"AUDIT\" USING {} IN-REC\n                   ADD QTY TO TOTAL\n           END-VALIDATE.\n           STOP RUN.\n",
            how
        )
    };
    assert!(findings(&src("BY CONTENT"), "NEO3").is_empty());
    let s = src("BY REFERENCE");
    let d = findings(&s, "NEO3");
    assert_eq!(d.len(), 1, "{:#?}", d);
    assert_eq!(d[0].line, line_of(&s, "ADD QTY TO TOTAL"));
    // Passing the record is not a use of it: a called program may be the
    // one that validates.
    let unvalidated = "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. V IS NEO PROGRAM.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n       01  IN-REC UNTRUSTED.\n           05  QTY             PIC 9(3).\n       PROCEDURE DIVISION.\n       MAIN-PARA.\n           MOVE \"012\" TO IN-REC.\n           CALL \"AUDIT\" USING IN-REC.\n           CALL \"AUDIT\" USING BY CONTENT IN-REC.\n           STOP RUN.\n";
    assert!(findings(unvalidated, "NEO3").is_empty());
}

#[test]
fn the_linkage_section_is_the_callers_to_have_set() {
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. SUBP IS NEO PROGRAM.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  LOCAL-N             PIC 9(4).
       LINKAGE SECTION.
       01  PLAIN               PIC 9(4).
       01  FROM-OUTSIDE UNTRUSTED.
           05  AMOUNT          PIC 9(4).
       01  ANSWER              PIC 9(5).
       PROCEDURE DIVISION USING PLAIN FROM-OUTSIDE ANSWER.
       MAIN-PARA.
           COMPUTE ANSWER = PLAIN + 1.
           COMPUTE ANSWER = AMOUNT + 1.
           COMPUTE ANSWER = LOCAL-N + 1.
           VALIDATE FROM-OUTSIDE
               INVALID
                   MOVE 0 TO ANSWER
               NOT INVALID
                   COMPUTE ANSWER = AMOUNT + 1
           END-VALIDATE.
           GOBACK.
";
    // A parameter is set; a parameter marked UNTRUSTED must be validated
    // like any other record; the program's own storage is as before.
    let neo3 = findings(src, "NEO3");
    assert_eq!(neo3.len(), 1, "{:#?}", neo3);
    assert_eq!(neo3[0].line, 14);
    let neo5 = findings(src, "NEO5");
    assert_eq!(neo5.len(), 1, "{:#?}", neo5);
    assert_eq!(neo5[0].line, 15);
}

#[test]
fn what_cannot_be_passed_is_refused() {
    let data = "       01  A PIC 9(4) VALUE 1.\n       01  N PIC X(8) VALUE \"SUB\".\n";
    let cases: [(&str, &str, &str); 11] = [
        (
            "           CALL \"SUB\" USING BY VALUE A.\n",
            UNSUPPORTED,
            "BY VALUE",
        ),
        (
            "           CALL \"SUB\" USING A RETURNING A.\n",
            UNSUPPORTED,
            "CALL ... RETURNING",
        ),
        (
            "           CALL \"SUB\" USING BY CONTENT 5.\n",
            UNSUPPORTED,
            "a numeric literal",
        ),
        (
            "           CALL \"SUB\" USING \"TEXT\".\n",
            SYNTAX,
            "a literal is passed BY CONTENT",
        ),
        (
            "           CALL \"SUB\" USING OMITTED.\n",
            UNSUPPORTED,
            "OMITTED",
        ),
        (
            "           CALL \"SUB\" USING BY CONTENT LENGTH OF A.\n",
            UNSUPPORTED,
            "LENGTH",
        ),
        (
            "           CALL \"SUB\" USING.\n",
            SYNTAX,
            "needs an argument",
        ),
        (
            "           CALL A USING N.\n",
            SYNTAX,
            "must be alphanumeric",
        ),
        ("           CALL.\n", SYNTAX, "needs the name of a program"),
        (
            "           CALL \"\" USING A.\n",
            SYNTAX,
            "needs the name of a program",
        ),
        ("           CANCEL A.\n", SYNTAX, "must be alphanumeric"),
    ];
    for (body, code, what) in cases {
        let src = program(data, body);
        let d = check_source(&src, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("let through:\n{}", src));
        assert_eq!(d.code, code, "{}: {:?}", body, d);
        assert!(d.msg.contains(what), "{} expected in: {}", what, d.msg);
        assert_eq!(d.line, 9, "{:?}", d);
    }
    let sub = |linkage: &str, using: &str| {
        format!(
            "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. S.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n       01  W PIC 9.\n       LINKAGE SECTION.\n{}       PROCEDURE DIVISION{}.\n           GOBACK.\n",
            linkage, using
        )
    };
    let cases: [(String, &str, &str); 7] = [
        (
            sub("       01  P PIC 9 VALUE 1.\n", " USING P"),
            SYNTAX,
            "cannot have a VALUE",
        ),
        (
            sub("       01  P PIC 9.\n", " USING W"),
            SYNTAX,
            "W is not one",
        ),
        (
            sub("       01  P.\n           05  Q PIC 9.\n", " USING Q"),
            SYNTAX,
            "Q is not one",
        ),
        (
            sub("       01  P PIC 9.\n", " USING P P"),
            SYNTAX,
            "named twice",
        ),
        (
            sub("       01  P PIC 9.\n", " USING BY VALUE P"),
            UNSUPPORTED,
            "BY VALUE",
        ),
        (
            sub("       01  P PIC 9.\n", " USING P RETURNING P"),
            UNSUPPORTED,
            "RETURNING",
        ),
        (
            sub("       01  P PIC 9.\n", " USING"),
            SYNTAX,
            "needs the name of a parameter",
        ),
    ];
    for (src, code, what) in cases {
        let d = check_source(&src, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("let through:\n{}", src));
        assert_eq!(d.code, code, "{:?}", d);
        assert!(d.msg.contains(what), "{} expected in: {}", what, d.msg);
    }
    let local = "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. S.\n       DATA DIVISION.\n       LOCAL-STORAGE SECTION.\n       01  W PIC 9.\n       PROCEDURE DIVISION.\n           GOBACK.\n";
    assert_eq!(
        check_source(local, Level::Warn).err().unwrap().code,
        UNSUPPORTED
    );
}

/// Run a program with the programs it calls, in the interpreter alone.
fn interpreted(name: &str, main: &str, called: &[&str]) -> cobol_neo::interp::RunResult {
    let translate = |t: &str| build(t, "t.cbl", Level::Warn).unwrap_or_else(|d| panic!("{:#?}", d));
    let main = translate(main);
    let subs: Vec<cobol_neo::Built> = called.iter().map(|t| translate(t)).collect();
    let lowered: Vec<&cobol_neo::ast::Program> = subs.iter().map(|b| &b.lowered).collect();
    cobol_neo::interp::run_with(
        &main.lowered,
        &lowered,
        &common::workdir(name),
        cobol_neo::interp::MAX_STEPS,
    )
}

#[test]
fn what_cobol_does_not_define_of_a_call_stops_the_interpreter() {
    let sub = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. SUB.
       DATA DIVISION.
       LINKAGE SECTION.
       01  P                   PIC X(4).
       01  Q                   PIC X(4).
       PROCEDURE DIVISION USING P Q.
           MOVE \"PPPP\" TO P.
           MOVE Q TO P.
           IF Q = \"LOOP\"
               CALL \"CALLER\"
           END-IF.
           IF Q = \"OOPS\"
               MOVE Q TO NOWHERE(5)
           END-IF.
           GOBACK.
";
    let sub = sub.replace(
        "       LINKAGE SECTION.\n",
        "       WORKING-STORAGE SECTION.\n       01  T.\n           05  NOWHERE PIC X(4) OCCURS 2.\n       LINKAGE SECTION.\n",
    );
    let data = "       01  A PIC X(4) VALUE \"AAAA\".\n       01  B PIC X(4) VALUE \"BBBB\".\n       01  SHORT-ONE PIC X(2) VALUE \"SS\".\n       01  G.\n           05  G1 PIC X(4) VALUE \"1111\".\n           05  G2 PIC X(4) VALUE \"2222\".\n";
    let cases: [(&str, &str); 7] = [
        (
            "           CALL \"NOBODY\" USING A.\n",
            "line 13: CALL of NOBODY: no program of that name was given, and there is no ON EXCEPTION",
        ),
        (
            "           CALL \"SUB\" USING A.\n",
            "CALL of SUB with 1 argument, and its PROCEDURE DIVISION USING names 2",
        ),
        (
            "           CALL \"SUB\" USING A SHORT-ONE.\n",
            "Q there is 4 bytes, and the argument 2",
        ),
        (
            "           CALL \"SUB\" USING A A.\n",
            "A is passed BY REFERENCE in storage that another argument has too",
        ),
        (
            "           CALL \"SUB\" USING G G1.\n",
            "G1 is passed BY REFERENCE in storage that another argument has too",
        ),
        (
            "           MOVE \"LOOP\" TO B.\n           CALL \"SUB\" USING A B.\n",
            "in SUB, line 14: CALL of CALLER, which is still running",
        ),
        (
            "           MOVE \"OOPS\" TO B.\n           CALL \"SUB\" USING A B.\n",
            "in SUB, ",
        ),
    ];
    for (body, what) in cases {
        let run = interpreted("call_undefined", &program(data, body), &[&sub]);
        let e = run
            .error
            .unwrap_or_else(|| panic!("{} ran to its end", body));
        assert!(e.contains(what), "{} expected in: {}", what, e);
        assert_eq!(run.code, 1);
    }
    // The same storage twice is fine when one of the two is a copy.
    let run = interpreted(
        "call_undefined",
        &program(
            data,
            "           CALL \"SUB\" USING A BY CONTENT A.\n           DISPLAY A.\n",
        ),
        &[&sub],
    );
    assert_eq!(run.error, None);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "AAAA\n");
}

#[test]
fn a_program_is_called_by_its_name_letter_for_letter() {
    let sub = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. Helper.
       PROCEDURE DIVISION.
           DISPLAY \"IN HELPER\".
           GOBACK.
";
    let data = "       01  N PIC X(8) VALUE \"Helper\".\n";
    let body = "\
\x20          CALL \"Helper\".
           CALL \"HELPER\" ON EXCEPTION DISPLAY \"NO HELPER\" END-CALL.
           CALL \"helper\" ON EXCEPTION DISPLAY \"NO helper\" END-CALL.
           CALL N.
";
    let src = program(data, body);
    let r = common::differential_calls("call_names", &src, &[sub], &[]);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        "IN HELPER\nNO HELPER\nNO helper\nIN HELPER\n"
    );
    // A literal with small letters is noted: IBM folds it.
    let notes: Vec<Diag> = check_source(&src, Level::Warn)
        .unwrap()
        .analysis
        .diags
        .into_iter()
        .filter(|d| d.code == cobol_neo::diag::GNUCOBOL)
        .collect();
    let lines: Vec<u32> = notes.iter().map(|d| d.line).collect();
    assert_eq!(
        lines,
        [
            line_of(&src, "CALL \"Helper\""),
            line_of(&src, "CALL \"helper\"")
        ]
    );
    assert!(notes[0].msg.contains("calls HELPER"), "{}", notes[0].msg);
}

#[test]
fn return_code_carries_what_a_called_program_says() {
    let main = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. RCMAIN.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  N                   PIC 9(4) VALUE 0.
       01  A                   PIC 9 VALUE 3.
       PROCEDURE DIVISION.
       MAIN-PARA.
           IF RETURN-CODE = 0 DISPLAY \"STARTS AT ZERO\".
           CALL \"RCSUB\" USING A.
           IF RETURN-CODE NOT = 0
               MOVE RETURN-CODE TO N
               DISPLAY \"SUB SAID \" N
           END-IF.
           MOVE 4 TO A.
           CALL \"RCSUB\" USING A.
           EVALUATE RETURN-CODE
               WHEN 0 DISPLAY \"OK\"
               WHEN 8 DISPLAY \"EIGHT\"
               WHEN OTHER DISPLAY \"OTHER\"
           END-EVALUATE.
           ADD 5 TO RETURN-CODE.
           COMPUTE N = RETURN-CODE * 2.
           DISPLAY N.
           STOP RUN.
";
    let sub = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. RCSUB.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  SEEN                PIC 9(4).
       LINKAGE SECTION.
       01  X                   PIC 9.
       PROCEDURE DIVISION USING X.
           MOVE RETURN-CODE TO SEEN.
           DISPLAY \"SUB FINDS \" SEEN.
           IF X = 3
               MOVE 12 TO RETURN-CODE
           ELSE
               MOVE 0 TO RETURN-CODE
           END-IF.
           GOBACK.
";
    let r = common::differential_calls("call_return_code", main, &[sub], &[]);
    assert_eq!(
        String::from_utf8_lossy(&r.stdout),
        // There is one RETURN-CODE for the run: the called program finds
        // what its caller had, and the caller what the called program left.
        "STARTS AT ZERO\nSUB FINDS 0000\nSUB SAID 0012\nSUB FINDS 0012\nOK\n0010\n"
    );
    assert_eq!(r.code, 5, "the exit status is RETURN-CODE at STOP RUN");
}

#[test]
fn after_a_call_return_code_is_whatever_was_left_in_it() {
    // Known to be 3 before the CALL, it is not known afterwards: the
    // subscript made from it gets its check.
    let data = "\
\x20      01  K                   PIC 9 VALUE 1.
       01  T.
           05  E               PIC 9 OCCURS 5 VALUE 0.
";
    let body = |call: &str| {
        program(
            data,
            &format!(
                "           MOVE 3 TO RETURN-CODE.\n{}           MOVE RETURN-CODE TO K.\n           MOVE 1 TO E(K).\n",
                call
            ),
        )
    };
    let notes = |src: &str| -> usize {
        check_source(src, Level::Warn)
            .unwrap()
            .analysis
            .diags
            .iter()
            .filter(|d| d.code == "NEO7")
            .count()
    };
    assert_eq!(notes(&body("")), 0, "RETURN-CODE is 3, and so is K");
    assert_eq!(
        notes(&body("           CALL \"SUB\".\n")),
        1,
        "RETURN-CODE is what SUB left"
    );
}
