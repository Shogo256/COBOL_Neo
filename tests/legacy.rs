// SPDX-License-Identifier: AGPL-3.0-only
//! COBOL as it was written before COBOL Neo: GO TO loops, ALTER, PERFORM
//! THRU, moves that drop digits, a FILE STATUS nobody reads. The checks
//! have plenty to say about each, yet at `warn` each is translated, and
//! the translation, compiled by GnuCOBOL, does what the original does.
mod common;

use cobol_neo::diag::{Level, Sev};

struct Outcome {
    codes: Vec<&'static str>,
    cobol: String,
    displayed: String,
}

fn same_as_original(name: &str, inputs: &[(&str, &[u8])]) -> Outcome {
    let path = format!("tests/legacy/{}", name);
    let src = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {}", path, e));

    // At warn: translated, with warnings and no error.
    let built = cobol_neo::build(&src, name, Level::Warn)
        .unwrap_or_else(|d| panic!("{} was not translated at warn: {:#?}", name, d));
    assert!(built.diags.iter().all(|d| d.sev != Sev::Error));
    let warnings: Vec<_> = built
        .diags
        .iter()
        .filter(|d| d.sev == Sev::Warning)
        .collect();
    assert!(
        !warnings.is_empty(),
        "{} was meant to trip the checks",
        name
    );
    for w in &warnings {
        assert!(
            w.line > 0 && !w.msg.is_empty() && !w.fix.is_empty(),
            "{:?}",
            w
        );
    }
    let mut codes: Vec<&'static str> = warnings.iter().map(|d| d.code).collect();
    codes.sort();
    codes.dedup();

    // At strict the same findings are errors and nothing is built.
    let refused = cobol_neo::build(&src, name, Level::Strict)
        .err()
        .unwrap_or_else(|| panic!("{} should not build at strict", name));
    assert_eq!(
        refused.iter().filter(|d| d.sev == Sev::Error).count(),
        warnings.len()
    );
    // It is not marked NEO, so strict-new leaves it at warnings.
    assert!(cobol_neo::build(&src, name, Level::StrictNew).is_ok());

    // The original and the translation, both through GnuCOBOL.
    let dir = common::workdir(&format!("legacy-{}", name));
    let (od, td) = (dir.join("original"), dir.join("translated"));
    std::fs::create_dir_all(&od).unwrap();
    std::fs::create_dir_all(&td).unwrap();
    let original = common::run_cobol(&src, &od, inputs);
    let translated = common::run_cobol(&built.output.cobol, &td, inputs);
    assert!(!original.stdout.is_empty(), "{} displayed nothing", name);
    assert_eq!(
        String::from_utf8_lossy(&original.stdout),
        String::from_utf8_lossy(&translated.stdout),
        "{}: the translation displays something else",
        name
    );
    assert_eq!(
        original.code, translated.code,
        "{}: the exit status differs",
        name
    );
    assert_eq!(
        original.files, translated.files,
        "{}: the files left behind differ",
        name
    );
    Outcome {
        codes,
        cobol: built.output.cobol,
        displayed: String::from_utf8_lossy(&original.stdout).into_owned(),
    }
}

const CUSTOMERS: &[u8] = b"00001ACME TOOLS     0012345A\n00002BAKER AND SON  001234uB\n00003CLOSED ACCOUNT 0000000X\n00004DELTA FREIGHT  9999999A\n";

#[test]
fn customer_report_with_go_to_and_perform_thru() {
    let o = same_as_original("custrpt.cbl", &[("CUSTIN", CUSTOMERS)]);
    // Truncating moves, GO TO and PERFORM THRU, the filler never set, and
    // two files with no FILE STATUS.
    assert_eq!(o.codes, ["NEO1", "NEO2", "NEO5", "NEO6"]);
    assert!(o.displayed.contains("CUSTOMERS 004"), "{}", o.displayed);
    // Names, level numbers and comments are carried over.
    assert!(
        o.cobol.contains("       77  WS-COUNT PIC 9(3) VALUE ZERO."),
        "{}",
        o.cobol
    );
    assert!(
        o.cobol
            .contains("           PERFORM 0200-PROCESS THRU 0200-EXIT."),
        "{}",
        o.cobol
    );
    assert!(
        o.cobol
            .contains("      *    CLOSED ACCOUNTS ARE COUNTED BUT NOT LISTED."),
        "{}",
        o.cobol
    );
    assert!(
        !o.cobol.contains("CUSTRPT1"),
        "columns 73 to 80 are not part of the program"
    );
}

#[test]
fn part_lookup_with_alter_and_subscripts() {
    let o = same_as_original("invtable.cbl", &[]);
    assert_eq!(o.codes, ["NEO1", "NEO2", "NEO8"]);
    assert!(
        o.displayed.contains("Z999 NOT ON FILE") && o.displayed.contains("TOTAL 006"),
        "{}",
        o.displayed
    );
    // The subscripts could not all be decided, so checks were generated;
    // in range, they change nothing.
    assert!(
        o.cobol.contains("IF WS-REQ-NO < 1 OR WS-REQ-NO > 3"),
        "{}",
        o.cobol
    );
    assert!(
        o.cobol
            .contains("ALTER HEADING-SWITCH TO PROCEED TO FIND-PART"),
        "{}",
        o.cobol
    );
}

#[test]
fn pay_file_of_packed_decimal() {
    let o = same_as_original("payslip.cbl", &[]);
    // NEO5: the READ has AT END for the end of the file, but nothing looks
    // at the FILE STATUS, so after an error the record would be used
    // though it was never filled.
    assert_eq!(o.codes, ["NEO1", "NEO2", "NEO5", "NEO6", "NEO8"]);
    assert!(
        o.displayed.lines().count() == 7 && o.displayed.contains("DEPT "),
        "{}",
        o.displayed
    );
    assert!(
        o.cobol.contains("RECORD CONTAINS 20 CHARACTERS"),
        "{}",
        o.cobol
    );
}
