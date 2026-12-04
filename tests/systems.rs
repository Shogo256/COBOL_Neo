// SPDX-License-Identifier: AGPL-3.0-only
//! The three systems under systems/: whole programs in COBOL Neo, each
//! with input data and the output it must produce.
//!
//! Each is translated at `strict` (so it has no finding), run in the
//! reference interpreter and, compiled, under GnuCOBOL, and the two must
//! agree. Then both are held against the expected output, which was not
//! made by running the COBOL: systems/tools/model.py states the rules of
//! each system again in Python and writes it from there.
mod common;

use std::collections::BTreeMap;

use cobol_neo::diag::Level;

fn dir_files(dir: &str) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    for e in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {}", dir, e)) {
        let e = e.unwrap();
        out.insert(
            e.file_name().to_string_lossy().into_owned(),
            std::fs::read(e.path()).unwrap(),
        );
    }
    out
}

fn show(b: &[u8]) -> String {
    let text: String = b
        .iter()
        .take(2000)
        .map(|&c| {
            if (0x20..0x7f).contains(&c) || c == b'\n' {
                (c as char).to_string()
            } else {
                format!("\\x{:02x}", c)
            }
        })
        .collect();
    text
}

/// The first line where two texts part.
fn first_difference(got: &[u8], want: &[u8]) -> String {
    let (g, w): (Vec<&[u8]>, Vec<&[u8]>) = (
        got.split(|c| *c == b'\n').collect(),
        want.split(|c| *c == b'\n').collect(),
    );
    for i in 0..g.len().max(w.len()) {
        let (x, y) = (
            g.get(i).copied().unwrap_or(b"<nothing>"),
            w.get(i).copied().unwrap_or(b"<nothing>"),
        );
        if x != y {
            return format!(
                "line {}:\n  the program: {}\n  expected:    {}",
                i + 1,
                show(x),
                show(y)
            );
        }
    }
    "no difference".to_string()
}

fn system(name: &str, program: &str) -> common::Ran {
    let src = std::fs::read_to_string(format!("systems/{}/{}", name, program)).unwrap();
    for (n, l) in src.lines().enumerate() {
        assert!(
            l.chars().count() <= 72,
            "systems/{}/{}:{}: the line runs past column 72",
            name,
            program,
            n + 1
        );
    }
    let data = dir_files(&format!("systems/{}/data", name));
    let inputs: Vec<(&str, &[u8])> = data
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_slice()))
        .collect();
    // Agreement of the reference interpreter and GnuCOBOL, at strict.
    let ran = common::differential_at(&format!("system-{}", name), &src, &inputs, Level::Strict);

    let expected = dir_files(&format!("systems/{}/expected", name));
    for (file, want) in &expected {
        match file.as_str() {
            "stdout.txt" => assert!(
                ran.stdout == *want,
                "{}: what is displayed differs from the model at {}",
                name,
                first_difference(&ran.stdout, want)
            ),
            "exit.txt" => assert_eq!(
                ran.code.to_string(),
                String::from_utf8_lossy(want).trim(),
                "{}: the exit status",
                name
            ),
            f => {
                let got = ran
                    .files
                    .get(f)
                    .unwrap_or_else(|| panic!("{}: the program did not write {}", name, f));
                assert!(
                    got == want,
                    "{}: {} differs from the model at {}",
                    name,
                    f,
                    first_difference(got, want)
                );
            }
        }
    }
    // A program with no finding does none of the things the checks are
    // there for: the monitored run saw no digit dropped, no storage read
    // before it was set, no FILE STATUS left unread.
    let built = cobol_neo::build(&src, program, Level::Strict).expect("strict builds");
    let dir = common::workdir(&format!("system-{}-monitored", name));
    for (file, bytes) in &data {
        std::fs::write(dir.join(file), bytes).unwrap();
    }
    let run = cobol_neo::interp::run(&built.lowered, &dir);
    assert!(run.error.is_none(), "{:?}", run.error);
    assert_eq!(
        run.trace,
        cobol_neo::interp::Trace::default(),
        "{}: the run did what no check reported",
        name
    );

    // Nothing is written that the model does not expect.
    for f in ran.files.keys() {
        assert!(
            expected.contains_key(f) || data.contains_key(f),
            "{}: an unexpected file, {}",
            name,
            f
        );
    }
    ran
}

#[test]
fn small_interest() {
    let ran = system("interest", "interest.neo.cbl");
    let rejected = ran.files["rejects.txt"]
        .iter()
        .filter(|c| **c == b'\n')
        .count();
    let paid = ran.files["payments.txt"]
        .iter()
        .filter(|c| **c == b'\n')
        .count();
    assert_eq!(
        (paid, rejected),
        (33, 7),
        "40 records: 33 paid, 7 turned away"
    );
}

#[test]
fn medium_ledger() {
    let ran = system("ledger", "ledger.neo.cbl");
    let text = String::from_utf8_lossy(&ran.stdout).into_owned();
    assert!(text.contains("THE BOOKS BALANCE"), "{}", text);
    assert_eq!(ran.files["master.new"].len(), 60 * 31);
    assert_eq!(
        ran.files["journal.txt"]
            .iter()
            .filter(|c| **c == b'\n')
            .count(),
        400,
        "a journal line for each transaction"
    );
}

#[test]
fn large_clearing() {
    let ran = system("clearing", "clearing.neo.cbl");
    let text = String::from_utf8_lossy(&ran.stdout).into_owned();
    assert!(text.contains("THE POSITIONS PROVE"), "{}", text);
    assert_eq!(
        ran.code, 4,
        "instructions that could not be read were turned away"
    );
    assert_eq!(ran.files["settlement.dat"].len(), 14 * 32);
    let advices = String::from_utf8_lossy(&ran.files["advices.txt"]).into_owned();
    for result in [
        " OK ", " HELD ", " LATE ", " CAP ", " SUSP ", " SELF ", " NOBANK ", " RETURN ", " TWICE ",
        " NOORIG ", " BAD ",
    ] {
        assert!(
            advices.contains(result),
            "no instruction ended as{}: the data should reach every outcome",
            result
        );
    }
}
