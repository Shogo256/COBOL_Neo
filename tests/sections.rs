// SPDX-License-Identifier: AGPL-3.0-only
//! Sections in the PROCEDURE DIVISION: a section is performed from its
//! header to its last paragraph; a paragraph name may be used in more
//! than one section; and what is written is the program again.
mod common;

use cobol_neo::diag::{Diag, Level, Sev, SYNTAX, UNSUPPORTED};
use cobol_neo::{build, check_source};

/// A program with one counter and the PROCEDURE DIVISION given.
fn program(body: &str) -> String {
    format!(
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. SECT.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n       01  N                   PIC 9(4) VALUE 0.\n       PROCEDURE DIVISION.\n{}",
        body
    )
}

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

/// Run three ways that must agree: the translation in the reference
/// interpreter and under GnuCOBOL, and the source under GnuCOBOL.
fn run(name: &str, src: &str) -> String {
    let r = common::differential_books(name, src, &[], &[]);
    String::from_utf8_lossy(&r.stdout).into_owned()
}

const WHOLE: &str = "\
\x20      MAIN SECTION.
           DISPLAY \"MAIN\".
       MAIN-GO.
           PERFORM WORK.
           PERFORM STEP-A OF WORK.
           PERFORM STEP-A OF SECOND THRU STEP-B OF SECOND.
           PERFORM STEP-B OF WORK THRU SECOND.
           PERFORM WORK 2 TIMES.
           PERFORM EMPTY.
           DISPLAY \"N \" N.
           STOP RUN.
       MAIN-B.
           DISPLAY \"NOT REACHED\".
       WORK SECTION.
           ADD 1 TO N.
       STEP-A.
           ADD 10 TO N.
           DISPLAY \"WORK A \" N.
       STEP-B.
           DISPLAY \"WORK B \" N.
           GO TO WORK-EXIT.
       STEP-C.
           DISPLAY \"SKIPPED\".
       WORK-EXIT.
           EXIT.
       SECOND SECTION.
       STEP-A.
           ADD 100 TO N.
           DISPLAY \"SECOND A \" N.
           PERFORM STEP-B.
       STEP-B.
           DISPLAY \"SECOND B \" N.
       EMPTY SECTION.
       LAST-ONE SECTION.
           DISPLAY \"LAST\".
";

#[test]
fn a_section_is_performed_from_its_header_to_its_last_paragraph() {
    let out = run("sections_whole", &program(WHOLE));
    assert_eq!(
        out,
        "MAIN\n\
         WORK A 0011\nWORK B 0011\n\
         WORK A 0021\n\
         SECOND A 0121\nSECOND B 0121\nSECOND B 0121\n\
         WORK B 0121\nSECOND A 0221\nSECOND B 0221\nSECOND B 0221\n\
         WORK A 0232\nWORK B 0232\nWORK A 0243\nWORK B 0243\n\
         N 0243\n"
    );
}

#[test]
fn control_falls_from_one_section_into_the_next() {
    let body = "\
\x20      FIRST-ONE SECTION.
       A.
           ADD 1 TO N.
       SECOND-ONE SECTION.
           ADD 10 TO N.
       B.
           ADD 100 TO N.
           IF N < 300
               GO TO SECOND-ONE
           END-IF.
       THIRD-ONE SECTION.
           DISPLAY N.
           STOP RUN.
";
    assert_eq!(run("sections_fall", &program(body)), "0331\n");
}

#[test]
fn paragraphs_may_stand_before_the_first_section() {
    let body = "\
\x20          PERFORM TAIL.
       HEAD.
           PERFORM TAIL.
           DISPLAY N.
           STOP RUN.
       TAIL SECTION.
           ADD 1 TO N.
       T1.
           ADD 10 TO N.
";
    assert_eq!(run("sections_after", &program(body)), "0022\n");
}

#[test]
fn the_translation_is_the_program_again() {
    let b = build(&program(WHOLE), "t.cbl", Level::Warn).unwrap_or_else(|d| panic!("{:#?}", d));
    let cobol = b.output.cobol;
    for l in [
        "       MAIN SECTION.",
        "       MAIN-GO.",
        "           PERFORM WORK.",
        // A name that two sections have is written with its section.
        "           PERFORM STEP-A OF WORK.",
        "           PERFORM STEP-A OF SECOND THRU STEP-B OF SECOND.",
        // THRU a section is THRU its last paragraph.
        "           PERFORM STEP-B OF WORK THRU STEP-B OF SECOND.",
        "           PERFORM WORK 2 TIMES.",
        "           PERFORM EMPTY.",
        "           GO TO WORK-EXIT.",
        "           PERFORM STEP-B OF SECOND.",
        "       EMPTY SECTION.",
        "       LAST-ONE SECTION.",
    ] {
        assert!(
            cobol.lines().any(|c| c == l),
            "{:?} is not in the translation:\n{}",
            l,
            cobol
        );
    }
    // And each header is tied to its line.
    let src = program(WHOLE);
    let lines: Vec<&str> = cobol.lines().collect();
    for header in ["WORK SECTION.", "SECOND SECTION.", "EMPTY SECTION."] {
        let i = lines.iter().position(|l| l.trim() == header).unwrap();
        assert_eq!(b.output.map[i].source, line_of(&src, header), "{}", header);
        assert_eq!(b.output.map[i].kind, "source");
    }
}

#[test]
fn a_paragraph_name_means_the_one_of_its_own_section() {
    // STEP is in both sections: unqualified it is the one where the
    // statement stands; UNIQUE is in one, and needs nothing.
    let body = "\
\x20      ONE SECTION.
           PERFORM STEP.
           PERFORM STEP IN TWO.
           PERFORM UNIQUE.
           DISPLAY N.
           STOP RUN.
       STEP.
           ADD 1 TO N.
       TWO SECTION.
       STEP.
           ADD 10 TO N.
       UNIQUE.
           PERFORM STEP.
           ADD 100 TO N.
";
    // PERFORM STEP falls on into nothing else: ONE ends at its STEP.
    assert_eq!(run("sections_names", &program(body)), "0121\n");
}

#[test]
fn names_that_cannot_be_told_apart_are_refused() {
    let cases: [(&str, &str, &str); 9] = [
        (
            "       A SECTION.\n       P.\n           STOP RUN.\n       B SECTION.\n       P.\n           CONTINUE.\n       C SECTION.\n           PERFORM P.\n",
            SYNTAX,
            "P is a paragraph of more than one section, and none of them is this one",
        ),
        (
            "       A SECTION.\n       P.\n           STOP RUN.\n       P.\n           CONTINUE.\n",
            SYNTAX,
            "paragraph P is defined twice",
        ),
        (
            "       A SECTION.\n           STOP RUN.\n       B SECTION.\n       A SECTION.\n",
            SYNTAX,
            "section A is defined twice",
        ),
        (
            "       A SECTION.\n           STOP RUN.\n       A.\n           CONTINUE.\n",
            SYNTAX,
            "A names a section and a paragraph",
        ),
        (
            "       P.\n           STOP RUN.\n       A SECTION.\n       P.\n           CONTINUE.\n",
            SYNTAX,
            "once outside every section",
        ),
        (
            "       A SECTION.\n           PERFORM P OF B.\n           STOP RUN.\n       P.\n           CONTINUE.\n       B SECTION.\n",
            SYNTAX,
            "section B has no paragraph P",
        ),
        (
            "       A SECTION.\n           PERFORM P OF Q.\n           STOP RUN.\n       P.\n           CONTINUE.\n       Q.\n           CONTINUE.\n",
            SYNTAX,
            "Q is not a section",
        ),
        (
            "       N SECTION.\n           STOP RUN.\n",
            SYNTAX,
            "N names a section here and data or a file above",
        ),
        (
            "       A SECTION 50.\n           STOP RUN.\n",
            UNSUPPORTED,
            "segment number",
        ),
    ];
    for (body, code, what) in cases {
        let src = program(body);
        let d = check_source(&src, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("let through:\n{}", src));
        assert_eq!(d.code, code, "{:?}", d);
        assert!(d.msg.contains(what), "{} expected in: {}", what, d.msg);
        assert!(d.line > 6, "{:?}", d);
    }
    // DECLARATIVES stay outside what is read.
    let src = program("       DECLARATIVES.\n       A SECTION.\n           STOP RUN.\n");
    let d = check_source(&src, Level::Warn).err().unwrap();
    assert_eq!(d.code, UNSUPPORTED);
}

#[test]
fn neo2_knows_a_section_from_a_thru() {
    let body = "\
\x20      MAIN SECTION.
           PERFORM WORK.
           PERFORM W1 THRU W2.
           PERFORM W1 THRU WORK-END.
           STOP RUN.
       WORK SECTION.
       W1.
           ADD 1 TO N.
       W2.
           ADD 1 TO N.
       WORK-END.
           PERFORM WORK.
";
    let src = program(body);
    let d = findings(&src, "NEO2");
    let said: Vec<(u32, &str)> = d.iter().map(|d| (d.line, d.msg.as_str())).collect();
    // A section performed whole is no THRU; a THRU is, also one that
    // happens to end where the section ends.
    assert_eq!(said.len(), 3, "{:#?}", d);
    assert_eq!(said[0].0, line_of(&src, "PERFORM W1 THRU W2"));
    assert!(said[0]
        .1
        .starts_with("PERFORM W1 THRU W2: what runs depends"));
    assert_eq!(said[1].0, line_of(&src, "PERFORM W1 THRU WORK-END"));
    // A section that performs itself.
    assert_eq!(said[2].0, 18);
    assert!(
        said[2]
            .1
            .starts_with("PERFORM WORK leads back into WORK-END, which is still being performed"),
        "{}",
        said[2].1
    );
}

#[test]
fn the_checks_follow_a_performed_section() {
    // What the section sets is set after it; what it drops is reported
    // where it is dropped.
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. FLOW.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  A                   PIC 9(4).
       01  B                   PIC 9(2).
       01  C                   PIC 9(4).
       PROCEDURE DIVISION.
       MAIN SECTION.
           PERFORM SETUP.
           DISPLAY A.
           DISPLAY C.
           STOP RUN.
       SETUP SECTION.
           MOVE 1234 TO A.
       S1.
           MOVE A TO B.
       S2.
           CONTINUE.
";
    let neo1 = findings(src, "NEO1");
    assert_eq!(neo1.len(), 1, "{:#?}", neo1);
    assert_eq!(neo1[0].line, line_of(src, "MOVE A TO B"));
    let neo5 = findings(src, "NEO5");
    assert_eq!(neo5.len(), 1, "{:#?}", neo5);
    assert_eq!(neo5[0].line, line_of(src, "DISPLAY C"));
}

// ---- EXIT PARAGRAPH and EXIT SECTION ----

const EXITS: &str = "\
\x20      MAIN SECTION.
           PERFORM STEP-A.
           DISPLAY \"AFTER STEP-A \" N.
           PERFORM STEP-A THRU STEP-B.
           DISPLAY \"AFTER A THRU B \" N.
           PERFORM WORK.
           DISPLAY \"AFTER WORK \" N.
           PERFORM COUNT-SOME 5 TIMES.
           DISPLAY \"COUNTED \" N.
           PERFORM FALLS.
           DISPLAY \"END \" N.
           STOP RUN.
       STEP-A.
           ADD 1 TO N.
           IF N < 100
               EXIT PARAGRAPH
           END-IF.
           DISPLAY \"NOT REACHED A\".
       STEP-B.
           ADD 10 TO N.
       COUNT-SOME.
           ADD 1 TO N.
           IF N = 14 OR N = 16
               EXIT PARAGRAPH
           END-IF.
           ADD 100 TO N.
       WORK SECTION.
           ADD 1 TO N.
           IF N > 0
               EXIT PARAGRAPH
           END-IF.
           DISPLAY \"NOT REACHED HEADER\".
       W1.
           PERFORM 3 TIMES
               IF N > 12
                   EXIT SECTION
               END-IF
               ADD 1 TO N
           END-PERFORM.
           DISPLAY \"NOT REACHED W1\".
       W2.
           DISPLAY \"NOT REACHED W2\".
       FALLS SECTION.
       F1.
           EXIT PARAGRAPH.
       F2.
           ADD 1 TO N.
           EXIT SECTION.
       F3.
           DISPLAY \"NOT REACHED F3\".
";

#[test]
fn exit_paragraph_and_exit_section_go_to_the_end_of_theirs() {
    let out = run("exits", &program(EXITS));
    assert_eq!(
        out,
        "AFTER STEP-A 0001\nAFTER A THRU B 0012\nAFTER WORK 0013\nCOUNTED 0418\nEND 0419\n"
    );
    let b = build(&program(EXITS), "t.cbl", Level::Warn).unwrap_or_else(|d| panic!("{:#?}", d));
    let cobol = b.output.cobol;
    // Written as they stand: no paragraph is added, and a PERFORM of a
    // paragraph that has an EXIT PARAGRAPH is still a PERFORM of it.
    for l in [
        "           PERFORM STEP-A.",
        "           PERFORM STEP-A THRU STEP-B.",
        "           PERFORM WORK.",
        "           PERFORM COUNT-SOME 5 TIMES.",
        "               EXIT PARAGRAPH",
        "                   EXIT SECTION",
        "           EXIT PARAGRAPH.",
        "           EXIT SECTION.",
    ] {
        assert!(
            cobol.lines().any(|c| c == l),
            "{:?} is not in the translation:\n{}",
            l,
            cobol
        );
    }
    let headers = |text: &str| {
        text.lines()
            .filter(|l| {
                l.starts_with("       ")
                    && !l.starts_with("        ")
                    && l.trim_end().ends_with('.')
            })
            .count()
    };
    assert_eq!(headers(&cobol), headers(&program(EXITS)));
    // The only THRU is the one that was written.
    let neo2 = findings(&program(EXITS), "NEO2");
    assert_eq!(neo2.len(), 1, "{:#?}", neo2);
    assert!(neo2[0].msg.starts_with("PERFORM STEP-A THRU STEP-B"));
}

#[test]
fn exit_section_leaves_a_perform_that_ends_before_the_section() {
    // PERFORM of a paragraph ends at the end of the paragraph; EXIT
    // SECTION goes past it, to the end of the section, and the PERFORM is
    // not come back from: control runs on into the next section.
    let body = "\
\x20      MAIN SECTION.
           PERFORM LAST-ONE.
           DISPLAY \"BACK IN MAIN\".
           STOP RUN.
       PRE-ONE.
           DISPLAY \"PRE\".
       WORK SECTION.
       FIRST-ONE.
           DISPLAY \"FIRST\".
       LAST-ONE.
           DISPLAY \"LAST\".
           EXIT SECTION.
       AFTER-IT SECTION.
           DISPLAY \"RAN ON INTO THE NEXT SECTION\".
           STOP RUN.
";
    let src = program(body);
    assert_eq!(
        run("exit_section_leaves", &src),
        "LAST\nRAN ON INTO THE NEXT SECTION\n"
    );
    let neo2 = findings(&src, "NEO2");
    assert_eq!(neo2.len(), 1, "{:#?}", neo2);
    assert_eq!(neo2[0].line, line_of(&src, "EXIT SECTION"));
    assert!(
        neo2[0]
            .msg
            .contains("the PERFORM LAST-ONE at line 8, which ends before the section does"),
        "{}",
        neo2[0].msg
    );
    // Performed as a section, or through to the section, it comes back.
    for (perform, shown) in [
        ("PERFORM WORK.", "FIRST\nLAST\nBACK IN MAIN\n"),
        (
            "PERFORM PRE-ONE THRU WORK.",
            "PRE\nFIRST\nLAST\nBACK IN MAIN\n",
        ),
    ] {
        let src = src.replace("PERFORM LAST-ONE.", perform);
        let out = run("exit_section_returns", &src);
        assert_eq!(out, shown, "{}", perform);
        let said: Vec<String> = findings(&src, "NEO2").into_iter().map(|d| d.msg).collect();
        assert!(
            said.iter().all(|m| !m.contains("EXIT SECTION")),
            "{}: {:#?}",
            perform,
            said
        );
        // Through to a section that has an EXIT SECTION is written with
        // the section's name: its last paragraph is not its end.
        let b = build(&src, "t.cbl", Level::Warn).unwrap();
        assert!(
            b.output
                .cobol
                .contains(&format!("           {}\n", perform)),
            "{}",
            b.output.cobol
        );
    }
}

#[test]
fn the_checks_follow_an_exit_to_where_it_goes() {
    let src = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. FLOW.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       01  A                   PIC 9 VALUE 1.
       01  B                   PIC 9.
       01  C                   PIC 9.
       PROCEDURE DIVISION.
       MAIN-PARA.
           PERFORM SETUP.
           DISPLAY B.
           DISPLAY C.
           STOP RUN.
       SETUP.
           MOVE 1 TO C.
           IF A = 1
               EXIT PARAGRAPH
           END-IF.
           MOVE 2 TO B.
";
    // B is set on one way out of SETUP and not on the other; C on both.
    let neo5 = findings(src, "NEO5");
    assert_eq!(neo5.len(), 1, "{:#?}", neo5);
    assert_eq!(neo5[0].line, line_of(src, "DISPLAY B"));
    assert!(findings(src, "NEO2").is_empty());
}

#[test]
fn an_exit_with_nowhere_to_go_is_refused() {
    let cases: [(&str, &str, &str); 3] = [
        (
            "       MAIN-PARA.\n           EXIT SECTION.\n           STOP RUN.\n",
            SYNTAX,
            "EXIT SECTION outside every section",
        ),
        (
            "       MAIN-PARA.\n           PERFORM 2 TIMES\n               EXIT PERFORM\n           END-PERFORM.\n           STOP RUN.\n",
            UNSUPPORTED,
            "EXIT PERFORM",
        ),
        (
            "       MAIN-PARA.\n           EXIT METHOD.\n",
            UNSUPPORTED,
            "EXIT METHOD",
        ),
    ];
    for (body, code, what) in cases {
        let src = program(body);
        let d = check_source(&src, Level::Warn)
            .err()
            .unwrap_or_else(|| panic!("let through:\n{}", src));
        assert_eq!(d.code, code, "{:?}", d);
        assert!(d.msg.contains(what), "{} expected in: {}", what, d.msg);
    }
    // EXIT PARAGRAPH before any paragraph name leaves the first statements.
    let src = program("           ADD 1 TO N.\n           EXIT PARAGRAPH.\n       NEXT-ONE.\n           DISPLAY N.\n           STOP RUN.\n");
    assert_eq!(run("exit_first", &src), "0001\n");
}
