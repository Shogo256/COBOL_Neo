// SPDX-License-Identifier: AGPL-3.0-only
//! The command line: what it writes, what it prints, how it exits; the
//! source map; and the cryptography inventory.
mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn cobneo(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cobneo"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run cobneo")
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn repo(path: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join(path)
        .to_string_lossy()
        .into_owned()
}

/// A JSON value, read by a parser small enough to trust.
#[derive(Debug, Clone, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    fn get(&self, key: &str) -> &Json {
        match self {
            Json::Obj(m) => m
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v)
                .unwrap_or_else(|| panic!("no key {} in {:?}", key, self)),
            _ => panic!("{} asked of something that is not an object", key),
        }
    }
    fn arr(&self) -> &[Json] {
        match self {
            Json::Arr(a) => a,
            _ => panic!("not an array: {:?}", self),
        }
    }
    fn str(&self) -> &str {
        match self {
            Json::Str(s) => s,
            _ => panic!("not a string: {:?}", self),
        }
    }
    fn num(&self) -> f64 {
        match self {
            Json::Num(n) => *n,
            _ => panic!("not a number: {:?}", self),
        }
    }
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) {
        self.ws();
        assert_eq!(
            self.b.get(self.i),
            Some(&c),
            "JSON: '{}' expected at byte {}",
            c as char,
            self.i
        );
        self.i += 1;
    }
    fn value(&mut self) -> Json {
        self.ws();
        match self.b[self.i] {
            b'{' => {
                self.i += 1;
                let mut m = Vec::new();
                self.ws();
                if self.b[self.i] == b'}' {
                    self.i += 1;
                    return Json::Obj(m);
                }
                loop {
                    self.ws();
                    let k = match self.value() {
                        Json::Str(s) => s,
                        other => panic!("JSON: a key must be a string, not {:?}", other),
                    };
                    self.eat(b':');
                    m.push((k, self.value()));
                    self.ws();
                    if self.b[self.i] == b',' {
                        self.i += 1;
                    } else {
                        self.eat(b'}');
                        return Json::Obj(m);
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut a = Vec::new();
                self.ws();
                if self.b[self.i] == b']' {
                    self.i += 1;
                    return Json::Arr(a);
                }
                loop {
                    a.push(self.value());
                    self.ws();
                    if self.b[self.i] == b',' {
                        self.i += 1;
                    } else {
                        self.eat(b']');
                        return Json::Arr(a);
                    }
                }
            }
            b'"' => {
                self.i += 1;
                let mut s = Vec::new();
                loop {
                    let c = self.b[self.i];
                    self.i += 1;
                    match c {
                        b'"' => return Json::Str(String::from_utf8(s).expect("UTF-8")),
                        b'\\' => {
                            let e = self.b[self.i];
                            self.i += 1;
                            match e {
                                b'n' => s.push(b'\n'),
                                b't' => s.push(b'\t'),
                                b'r' => s.push(b'\r'),
                                b'u' => {
                                    let hex =
                                        std::str::from_utf8(&self.b[self.i..self.i + 4]).unwrap();
                                    let c = char::from_u32(u32::from_str_radix(hex, 16).unwrap())
                                        .unwrap();
                                    s.extend(c.to_string().bytes());
                                    self.i += 4;
                                }
                                other => s.push(other),
                            }
                        }
                        c => {
                            assert!(c >= 0x20, "JSON: a control character inside a string");
                            s.push(c)
                        }
                    }
                }
            }
            b't' => {
                self.i += 4;
                Json::Bool(true)
            }
            b'f' => {
                self.i += 5;
                Json::Bool(false)
            }
            b'n' => {
                self.i += 4;
                Json::Null
            }
            _ => {
                let start = self.i;
                while self.i < self.b.len()
                    && (self.b[self.i].is_ascii_digit() || b"+-.eE".contains(&self.b[self.i]))
                {
                    self.i += 1;
                }
                Json::Num(
                    std::str::from_utf8(&self.b[start..self.i])
                        .unwrap()
                        .parse()
                        .expect("a JSON number"),
                )
            }
        }
    }
}

fn json(text: &str) -> Json {
    let mut p = Parser {
        b: text.as_bytes(),
        i: 0,
    };
    let v = p.value();
    p.ws();
    assert_eq!(p.i, text.len(), "JSON: text after the value");
    v
}

#[test]
fn help_version_and_misuse() {
    let dir = common::workdir("cli-help");
    let h = cobneo(&dir, &["--help"]);
    assert!(h.status.success() && out(&h).contains("strict-new"));
    let v = cobneo(&dir, &["--version"]);
    assert_eq!(
        out(&v).trim(),
        format!("cobneo {}", env!("CARGO_PKG_VERSION"))
    );
    for args in [
        &["frobnicate", "x.cbl"][..],
        &["build"],
        &["check", "no-such-file.cbl"],
        &["check", "x.cbl", "--level", "lenient"],
        &["build", "x.cbl", "--bogus"],
    ] {
        let o = cobneo(&dir, args);
        assert_eq!(o.status.code(), Some(2), "{:?}: {}", args, err(&o));
        assert!(err(&o).starts_with("cobneo: "), "{}", err(&o));
    }
}

#[test]
fn build_writes_cobol_and_a_source_map() {
    let dir = common::workdir("cli-build");
    let src_path = repo("examples/payroll.neo.cbl");
    let src = std::fs::read_to_string(&src_path).unwrap();
    let o = cobneo(
        &dir,
        &["build", &src_path, "-o", "payroll.cob", "--level", "strict"],
    );
    assert!(o.status.success(), "{}", err(&o));
    let cobol = std::fs::read_to_string(dir.join("payroll.cob")).unwrap();
    let map = json(&std::fs::read_to_string(dir.join("payroll.cob.map.json")).unwrap());

    // The COBOL has nothing of Neo left in it, and calls nothing.
    for word in ["UNTRUSTED", "VALIDATE", " RANGE ", "NEO PROGRAM", "CALL "] {
        assert!(
            !cobol.contains(word),
            "{} is still in the COBOL:\n{}",
            word,
            cobol
        );
    }
    assert!(cobol.lines().all(|l| l.chars().count() <= 72));

    // The map: one entry for each line written, in order.
    assert_eq!(map.get("version").num(), 1.0);
    assert_eq!(map.get("source").str(), src_path);
    assert_eq!(map.get("generated").str(), "payroll.cob");
    let lines = map.get("lines").arr();
    let written: Vec<&str> = cobol.lines().collect();
    assert_eq!(
        lines.len(),
        written.len(),
        "one map entry for each line of COBOL"
    );
    let source: Vec<&str> = src.lines().collect();
    let line_of = |needle: &str| {
        source
            .iter()
            .position(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("{} not in the source", needle))
            + 1
    };
    let mut kinds = std::collections::BTreeMap::new();
    for (i, e) in lines.iter().enumerate() {
        assert_eq!(e.get("generated").num() as usize, i + 1);
        let from = e.get("source").num() as usize;
        let kind = e.get("kind").str();
        *kinds.entry(kind.to_string()).or_insert(0usize) += 1;
        assert!(
            from <= source.len(),
            "line {} is said to come from line {}, past the end",
            i + 1,
            from
        );
        match kind {
            // A statement carried over: its first word stands on the line
            // it is said to come from.
            "source" => {
                let first = written[i]
                    .split_whitespace()
                    .next()
                    .unwrap()
                    .trim_end_matches('.');
                let wrapped = !written[i - 1].trim_end().ends_with('.')
                    && lines[i - 1].get("source").num() as usize == from;
                // The words that close or continue a statement are tied to
                // the line where the statement begins.
                let part = first.starts_with("END-")
                    || ["ELSE", "ON", "NOT", "AT", "WHEN"].contains(&first);
                assert!(
                    source[from - 1].contains(first) || wrapped || part,
                    "line {} ({}) is said to come from line {} ({})",
                    i + 1,
                    written[i].trim(),
                    from,
                    source[from - 1].trim()
                );
            }
            "comment" => assert_eq!(
                written[i].get(7..).unwrap_or("").trim_end(),
                source[from - 1].get(7..).unwrap_or("").trim_end()
            ),
            "generated" => assert!(
                from == 0 || source[from - 1].contains("VALIDATE"),
                "line {}: {}",
                i + 1,
                source[from.max(1) - 1]
            ),
            "structure" => assert_eq!(from, 0),
            other => panic!("an unknown kind of line: {}", other),
        }
    }
    assert!(
        kinds["generated"] >= 20
            && kinds["source"] >= 40
            && kinds["comment"] >= 1
            && kinds["structure"] >= 5,
        "{:?}",
        kinds
    );

    // The expansion of VALIDATE points at the VALIDATE.
    let validate = line_of("VALIDATE HOURS-REC");
    let numeric = written
        .iter()
        .position(|l| l.contains("IF HR-HOURS IS NOT NUMERIC"))
        .expect("the class test");
    assert_eq!(lines[numeric].get("source").num() as usize, validate);
    assert_eq!(lines[numeric].get("kind").str(), "generated");
    // A statement inside it points at its own line.
    let compute = written
        .iter()
        .position(|l| l.contains("COMPUTE WS-PAY ROUNDED"))
        .unwrap();
    assert_eq!(
        lines[compute].get("source").num() as usize,
        line_of("COMPUTE WS-PAY ROUNDED")
    );
    assert_eq!(lines[compute].get("kind").str(), "source");
}

#[test]
fn build_names_its_output_after_the_source() {
    let dir = common::workdir("cli-names");
    std::fs::copy(repo("tests/programs/tables.cbl"), dir.join("tables.cbl")).unwrap();
    let o = cobneo(&dir, &["build", "tables.cbl"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(dir.join("tables.cob").exists() && dir.join("tables.cob.map.json").exists());
    assert_eq!(
        std::fs::read_to_string(dir.join("tables.cbl")).unwrap(),
        std::fs::read_to_string(repo("tests/programs/tables.cbl")).unwrap()
    );
    let o = cobneo(
        &dir,
        &[
            "build",
            "tables.cbl",
            "-o",
            "other.cob",
            "--map",
            "other.json",
        ],
    );
    assert!(o.status.success());
    assert!(dir.join("other.cob").exists() && dir.join("other.json").exists());
}

#[test]
fn levels_decide_the_exit_status() {
    let dir = common::workdir("cli-levels");
    let legacy = repo("tests/legacy/custrpt.cbl");
    // warn (the default): warnings, and the translation is written.
    let o = cobneo(&dir, &["build", &legacy, "-o", "warn.cob"]);
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert!(
        err(&o).contains("warning[NEO2]")
            && err(&o).contains("\n    fix: ")
            && !err(&o).contains("error[")
    );
    assert!(
        err(&o).contains("0 errors, 15 warnings, 0 notes"),
        "{}",
        err(&o)
    );
    assert!(dir.join("warn.cob").exists());
    // strict-new: this program is not marked NEO.
    let o = cobneo(&dir, &["check", &legacy, "--level", "strict-new"]);
    assert_eq!(o.status.code(), Some(0));
    // strict: errors, and nothing is written.
    let o = cobneo(
        &dir,
        &["build", &legacy, "-o", "strict.cob", "--level", "strict"],
    );
    assert_eq!(o.status.code(), Some(1));
    assert!(
        err(&o).contains("error[NEO2]")
            && err(&o).contains("15 errors, 0 warnings")
            && err(&o).contains("nothing written"),
        "{}",
        err(&o)
    );
    assert!(!dir.join("strict.cob").exists() && !dir.join("strict.cob.map.json").exists());
    let o = cobneo(&dir, &["check", &legacy, "--level", "strict"]);
    assert_eq!(o.status.code(), Some(1));
    // A program written in COBOL Neo passes at strict.
    let o = cobneo(
        &dir,
        &[
            "check",
            &repo("tests/programs/validate.neo.cbl"),
            "--level",
            "strict",
        ],
    );
    assert_eq!(o.status.code(), Some(0), "{}", err(&o));
    assert_eq!(err(&o), "");
}

#[test]
fn what_is_not_supported_is_an_error_with_its_line() {
    let dir = common::workdir("cli-unsupported");
    std::fs::write(
        dir.join("asks.cbl"),
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. ASKS.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n       01  A PIC X(4).\n       PROCEDURE DIVISION.\n       MAIN-PARA.\n           INSPECT A REPLACING ALL \"A\" BY \"B\".\n           STOP RUN.\n",
    )
    .unwrap();
    let o = cobneo(&dir, &["build", "asks.cbl", "-o", "asks.cob"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        err(&o).contains(
            "asks.cbl:8: error[NEO-UNSUPPORTED]: unsupported in COBOL Neo 1.0: the INSPECT statement"
        ),
        "{}",
        err(&o)
    );
    assert!(!dir.join("asks.cob").exists());
}

#[test]
fn run_uses_the_reference_interpreter() {
    let dir = common::workdir("cli-run");
    std::fs::write(dir.join("hours.dat"), b"0001040012550\n0002ABCD01000\n").unwrap();
    let o = cobneo(
        &dir,
        &[
            "run",
            &repo("examples/payroll.neo.cbl"),
            "--level",
            "strict",
        ],
    );
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(out(&o), "0001 005020.00\nTOTAL 00005020.00 REJECTED 0001\n");
    // The exit status of a program stopped by a generated check is 16.
    let o = cobneo(&dir, &["run", &repo("tests/programs/guard_stops.neo.cbl")]);
    assert_eq!(o.status.code(), Some(16));
    assert!(out(&o).contains("COBOL-NEO: subscript K is outside 1 to 10 of E"));
}

#[test]
fn cbom_lists_calls_to_icsf() {
    let dir = common::workdir("cli-cbom");
    let crypto = repo("tests/crypto/keysvc.cbl");
    let o = cobneo(&dir, &["cbom", &crypto]);
    assert!(o.status.success(), "{}", err(&o));
    let bom = json(&out(&o));
    assert_eq!(bom.get("bomFormat").str(), "CycloneDX");
    assert_eq!(bom.get("specVersion").str(), "1.6");
    assert_eq!(bom.get("version").num(), 1.0);
    assert_eq!(
        bom.get("metadata").get("tools").get("components").arr()[0]
            .get("name")
            .str(),
        "cobneo"
    );
    let subject = bom
        .get("metadata")
        .get("component")
        .get("bom-ref")
        .str()
        .to_string();

    let comps = bom.get("components").arr();
    let names: Vec<&str> = comps.iter().map(|c| c.get("name").str()).collect();
    assert_eq!(
        names,
        ["CSFPGSK", "CSNBENC", "CSNBOWH", "CSNBSAE", "CSNBZZZ", "CSNDDSG"],
        "PRINTSUB is not cryptography"
    );
    for c in comps {
        assert_eq!(c.get("type").str(), "cryptographic-asset");
        assert_eq!(
            c.get("cryptoProperties").get("assetType").str(),
            "algorithm"
        );
        assert_eq!(
            c.get("bom-ref").str(),
            format!("crypto:{}", c.get("name").str())
        );
        assert!(!c.get("evidence").get("occurrences").arr().is_empty());
    }
    let by = |n: &str| comps.iter().find(|c| c.get("name").str() == n).unwrap();
    let alg = |n: &str| {
        by(n)
            .get("cryptoProperties")
            .get("algorithmProperties")
            .clone()
    };
    // The primitive is read off the title IBM gives the service; which
    // cipher an Encipher runs is decided at run time and is not known.
    assert_eq!(alg("CSNBSAE").get("primitive").str(), "unknown");
    assert_eq!(
        alg("CSNBSAE").get("cryptoFunctions").arr(),
        [Json::Str("encrypt".into())]
    );
    assert_eq!(alg("CSNBOWH").get("primitive").str(), "hash");
    assert_eq!(alg("CSNDDSG").get("primitive").str(), "signature");
    assert_eq!(
        alg("CSFPGSK").get("cryptoFunctions").arr(),
        [Json::Str("keygen".into())]
    );
    assert_eq!(
        alg("CSNBZZZ").get("primitive").str(),
        "unknown",
        "a name not in the table is still listed"
    );
    let prop = |n: &str, key: &str| {
        by(n)
            .get("properties")
            .arr()
            .iter()
            .find(|p| p.get("name").str() == key)
            .unwrap()
            .get("value")
            .str()
            .to_string()
    };
    assert_eq!(
        prop("CSNBSAE", "cobol-neo:service-title"),
        "Symmetric Algorithm Encipher"
    );
    assert_eq!(
        prop("CSFPGSK", "cobol-neo:service-title"),
        "PKCS #11 Generate Secret Key"
    );
    assert!(prop("CSNBSAE", "cobol-neo:documented-in").contains("SC14-7508-60"));

    // Where each was found.
    let source: Vec<String> = std::fs::read_to_string(&crypto)
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    let line_of =
        |needle: &str| source.iter().position(|l| l.contains(needle)).unwrap() as f64 + 1.0;
    let occ = |n: &str| by(n).get("evidence").get("occurrences").arr().to_vec();
    assert_eq!(occ("CSNBSAE").len(), 1);
    assert_eq!(
        occ("CSNBSAE")[0].get("line").num(),
        line_of("CALL 'CSNBSAE'")
    );
    assert_eq!(occ("CSNBSAE")[0].get("location").str(), crypto);
    assert!(occ("CSNBSAE")[0]
        .get("additionalContext")
        .str()
        .starts_with("CALL"));
    assert_eq!(
        occ("CSNBENC").len(),
        2,
        "upper and lower case; a sentence that mentions the name is not one"
    );
    assert_eq!(
        occ("CSNDDSG")[0].get("line").num(),
        line_of("MOVE 'CSNDDSG'")
    );
    assert!(occ("CSNDDSG")[0]
        .get("additionalContext")
        .str()
        .contains("dynamic CALL"));

    let deps = bom.get("dependencies").arr();
    assert_eq!(deps[0].get("ref").str(), subject);
    assert_eq!(deps[0].get("dependsOn").arr().len(), 6);

    // To a file; and a program without cryptography gives an empty list.
    let o = cobneo(
        &dir,
        &[
            "cbom",
            &crypto,
            &repo("tests/programs/tables.cbl"),
            "-o",
            "bom.json",
        ],
    );
    assert!(o.status.success());
    let two = json(&std::fs::read_to_string(dir.join("bom.json")).unwrap());
    assert_eq!(two.get("components").arr().len(), 6);
    let o = cobneo(&dir, &["cbom", &repo("tests/programs/tables.cbl")]);
    assert!(json(&out(&o)).get("components").arr().is_empty());
}

#[test]
fn the_first_example_in_the_readme_reports_what_the_readme_shows() {
    let dir = common::workdir("cli-readme");
    let o = cobneo(&dir, &["build", &repo("examples/old.cbl"), "-o", "old.cob"]);
    assert_eq!(o.status.code(), Some(0));
    let e = err(&o);
    for part in [
        "old.cbl:14: warning[NEO1]: PRICE (PIC 9(5)V99) can reach 99999.99, but SHORT-PRICE (PIC 9(3)) holds 3 integer digits",
        "old.cbl:15: warning[NEO8]: CODE-X (PIC X(3)) is moved to the numeric item SLOT-NO (PIC 9(2))",
        "old.cbl:16: note[NEO7]: subscript SLOT-NO of SLOT is not known to be within 1 to 5; a check is generated",
        "old.cbl:17: warning[NEO2]: GO TO MAIN-PARA",
        "0 errors, 4 warnings, 1 note",
    ] {
        assert!(e.contains(part), "{} is missing from:\n{}", part, e);
    }
    let cobol = std::fs::read_to_string(dir.join("old.cob")).unwrap();
    let check = [
        "           IF SLOT-NO < 1 OR SLOT-NO > 5",
        "               DISPLAY \"COBOL-NEO: subscript SLOT-NO is outside \"",
        "                   \"1 to 5 of SLOT (source line 16)\"",
        "               MOVE 16 TO RETURN-CODE",
        "               STOP RUN",
        "           END-IF",
        "           MOVE 1 TO SLOT(SLOT-NO).",
    ]
    .join("\n");
    assert!(cobol.contains(&check), "{}", cobol);
}

/// The CycloneDX project's own validator (cyclonedx-cli), from the
/// development shell. It is a tool of the tests only; cobneo depends on
/// nothing. A missing validator fails the test; it does not skip it.
fn cyclonedx_validates(dir: &Path, file: &str) -> (bool, String) {
    let bin = std::env::var("COBNEO_CYCLONEDX").unwrap_or_else(|_| "cyclonedx".to_string());
    let o = Command::new(&bin)
        .current_dir(dir)
        .args(["validate", "--input-file", file, "--input-format", "json", "--input-version", "v1_6", "--fail-on-errors"])
        .output()
        .unwrap_or_else(|e| {
            panic!(
                "cyclonedx-cli is required and was not found ({}: {}). This test validates the CBOM against the \
                 CycloneDX 1.6 schema; it does not skip. Put cyclonedx on the PATH (it is in shell.nix) or set \
                 COBNEO_CYCLONEDX.",
                bin, e
            )
        });
    (o.status.success(), format!("{}{}", out(&o), err(&o)))
}

#[test]
fn the_cbom_passes_the_cyclonedx_1_6_schema() {
    let dir = common::workdir("cli-cbom-schema");
    // Services of every kind the table holds, one program without any, and
    // two sources at once.
    let mut src = String::from("       IDENTIFICATION DIVISION.\n       PROGRAM-ID. ALLCRYPT.\n       PROCEDURE DIVISION.\n");
    for name in [
        "CSNBENC", "CSNESAD1", "CSNBOWH", "CSNBHMG", "CSNBMVR", "CSNDDSG", "CSNFDSV", "CSNDPKE",
        "CSNDPKD", "CSNDEDH", "CSNBDKG", "CSNBRNGL", "CSNBKGN2", "CSFPWPK", "CSFPUWK6", "CSFPOWH",
        "CSFPPS2", "CSFENC", "CSFDSG6", "CSNBKRR", "CSFIQF", "CSNBQQQ",
    ] {
        src.push_str(&format!("           CALL '{}'\n", name));
    }
    src.push_str("           GOBACK.\n");
    std::fs::write(dir.join("all.cbl"), src).unwrap();
    for (out_name, args) in [
        ("all.json", vec!["cbom", "all.cbl", "-o", "all.json"]),
        ("none.json", vec!["cbom", "tables.cbl", "-o", "none.json"]),
        (
            "two.json",
            vec!["cbom", "all.cbl", "keysvc.cbl", "-o", "two.json"],
        ),
    ] {
        std::fs::copy(repo("tests/programs/tables.cbl"), dir.join("tables.cbl")).unwrap();
        std::fs::copy(repo("tests/crypto/keysvc.cbl"), dir.join("keysvc.cbl")).unwrap();
        let o = cobneo(&dir, &args);
        assert!(o.status.success(), "{}", err(&o));
        let (ok, said) = cyclonedx_validates(&dir, out_name);
        assert!(
            ok,
            "{} does not pass the CycloneDX 1.6 schema:\n{}",
            out_name, said
        );
    }
    assert_eq!(
        json(&std::fs::read_to_string(dir.join("all.json")).unwrap())
            .get("components")
            .arr()
            .len(),
        22
    );
    assert!(
        json(&std::fs::read_to_string(dir.join("none.json")).unwrap())
            .get("components")
            .arr()
            .is_empty()
    );

    // The validator is not one that passes anything: a primitive the
    // schema does not know is refused.
    let good = std::fs::read_to_string(dir.join("all.json")).unwrap();
    assert!(good.contains("\"primitive\": \"hash\""));
    std::fs::write(
        dir.join("bad.json"),
        good.replace("\"primitive\": \"hash\"", "\"primitive\": \"hashish\""),
    )
    .unwrap();
    let (ok, said) = cyclonedx_validates(&dir, "bad.json");
    assert!(
        !ok,
        "a CBOM with an unknown primitive was passed:\n{}",
        said
    );
}

#[test]
fn the_rounding_gnucobol_skips_is_reported_and_can_be_kept() {
    let dir = common::workdir("cli-rounding");
    let src = [
        "       IDENTIFICATION DIVISION.",
        "       PROGRAM-ID. ROUNDS.",
        "       DATA DIVISION.",
        "       WORKING-STORAGE SECTION.",
        "       01  P PIC S9 COMP-3 VALUE 2.",
        "       01  Z PIC S9 VALUE 2.",
        "       PROCEDURE DIVISION.",
        "       MAIN-PARA.",
        "           SUBTRACT 0.333 FROM P ROUNDED",
        "               ON SIZE ERROR CONTINUE",
        "           END-SUBTRACT",
        "           SUBTRACT 0.333 FROM Z ROUNDED",
        "               ON SIZE ERROR CONTINUE",
        "           END-SUBTRACT",
        "           DISPLAY P \" \" Z",
        "           STOP RUN.",
        "",
    ]
    .join("\n");
    std::fs::write(dir.join("rounds.cbl"), &src).unwrap();

    // By default: the mode is written out, and a note says so, at the line.
    let o = cobneo(&dir, &["build", "rounds.cbl", "--level", "strict"]);
    assert_eq!(
        o.status.code(),
        Some(0),
        "a note is not an error, even at strict: {}",
        err(&o)
    );
    let e = err(&o);
    assert!(e.contains("rounds.cbl:9: note[NEO-GNUCOBOL]: GnuCOBOL 3.2 does not round this SUBTRACT into the COMP-3 item P"), "{}", e);
    assert!(
        e.contains("the translation rounds where the original compiled by GnuCOBOL 3.2 does not"),
        "{}",
        e
    );
    assert!(e.contains("--keep-gnucobol-behaviour"), "{}", e);
    assert!(
        !e.contains("rounds.cbl:12:"),
        "the zoned receiver is not concerned: {}",
        e
    );
    assert!(e.contains("0 errors, 0 warnings, 1 note"), "{}", e);
    let cobol = std::fs::read_to_string(dir.join("rounds.cob")).unwrap();
    assert!(
        cobol.contains("SUBTRACT 0.333 FROM P ROUNDED MODE IS NEAREST-AWAY-FROM-ZERO"),
        "{}",
        cobol
    );
    assert!(
        cobol.contains("SUBTRACT 0.333 FROM Z ROUNDED\n"),
        "{}",
        cobol
    );
    let rounded = common::run_cobol(&cobol, &common::workdir("cli-rounding-default"), &[]);
    assert_eq!(rounded.stdout, b"+2 +2\n");

    // Kept: written as it stands, said so, and under GnuCOBOL 3.2 the
    // translation does what the original does.
    let o = cobneo(
        &dir,
        &[
            "build",
            "rounds.cbl",
            "-o",
            "kept.cob",
            "--keep-gnucobol-rounding",
        ],
    );
    assert_eq!(o.status.code(), Some(0));
    let e = err(&o);
    assert!(
        e.contains("rounds.cbl:9: note[NEO-GNUCOBOL]")
            && e.contains("left as written (--keep-gnucobol-behaviour)"),
        "{}",
        e
    );
    let kept = std::fs::read_to_string(dir.join("kept.cob")).unwrap();
    assert!(
        kept.contains("SUBTRACT 0.333 FROM P ROUNDED\n") && !kept.contains("MODE IS"),
        "{}",
        kept
    );
    let original = common::run_cobol(&src, &common::workdir("cli-rounding-original"), &[]);
    let translated = common::run_cobol(&kept, &common::workdir("cli-rounding-kept"), &[]);
    assert_eq!(original.stdout, b"+1 +2\n", "GnuCOBOL 3.2 as it is");
    assert_eq!(translated.stdout, original.stdout);

    // check says it too; a program with no such statement gets no note.
    let o = cobneo(&dir, &["check", "rounds.cbl"]);
    assert!(err(&o).contains("note[NEO-GNUCOBOL]"));
    let o = cobneo(&dir, &["check", &repo("tests/programs/rounding.cbl")]);
    assert!(!err(&o).contains("NEO-GNUCOBOL"), "{}", err(&o));
}

// ---- COPY ----

const COPY_MAIN: &str = "\
\x20      IDENTIFICATION DIVISION.
       PROGRAM-ID. COPYCLI.
       DATA DIVISION.
       WORKING-STORAGE SECTION.
       COPY ACCT REPLACING ==:P:== BY ==WS==.
       COPY limits OF SHARED.
       PROCEDURE DIVISION.
       MAIN-PARA.
           MOVE 12 TO WS-ID.
           COPY \"show.txt\".
           STOP RUN.
";

/// The source in `src/`, ACCT beside it, the rest in two other places.
fn copy_tree(dir: &Path) {
    for d in ["src", "books/SHARED", "more"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    std::fs::write(dir.join("src/main.cbl"), COPY_MAIN).unwrap();
    std::fs::write(
        dir.join("src/ACCT.cpy"),
        "       01  :P:-ID              PIC 9(4).\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("books/SHARED/LIMITS.cbl"),
        "       01  LIMIT-TOP           PIC 9(2) VALUE 50.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("more/show.txt"),
        "           DISPLAY WS-ID \" \" LIMIT-TOP.\n           ADD 60 TO LIMIT-TOP.\n",
    )
    .unwrap();
}

#[test]
fn copybooks_are_found_beside_the_source_and_where_i_says() {
    let dir = common::workdir("cli-copy");
    copy_tree(&dir);
    let o = cobneo(
        &dir,
        &["run", "src/main.cbl", "-I", "books", "--copy-dir", "more"],
    );
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(out(&o), "0012 50\n");
    // The finding is in the copybook, under its path, with the COPY named.
    let e = err(&o);
    assert!(
        e.contains("more/show.txt:2: warning[NEO1]: ")
            && e.contains("\n    copied by src/main.cbl:10\n")
            && e.contains("src/main.cbl: 0 errors, 1 warning, 0 notes"),
        "{}",
        e
    );
    // -IDIR in one word; and the map names the file of each line.
    let o = cobneo(
        &dir,
        &[
            "build",
            "src/main.cbl",
            "-Ibooks",
            "-I",
            "more",
            "-o",
            "out.cob",
        ],
    );
    assert!(o.status.success(), "{}", err(&o));
    let cobol = std::fs::read_to_string(dir.join("out.cob")).unwrap();
    assert!(!cobol.contains(" COPY "), "{}", cobol);
    let map = json(&std::fs::read_to_string(dir.join("out.cob.map.json")).unwrap());
    let lines = map.get("lines").arr();
    let at = |needle: &str| {
        let i = cobol
            .lines()
            .position(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("{} is not in the translation", needle));
        &lines[i]
    };
    assert_eq!(at("01  WS-ID").get("file").str(), "src/ACCT.cpy");
    assert_eq!(at("01  WS-ID").get("source").num(), 1.0);
    assert_eq!(
        at("01  LIMIT-TOP").get("file").str(),
        "books/SHARED/LIMITS.cbl"
    );
    assert_eq!(at("ADD 60 TO LIMIT-TOP").get("file").str(), "more/show.txt");
    assert_eq!(at("ADD 60 TO LIMIT-TOP").get("source").num(), 2.0);
    assert_eq!(at("STOP RUN").get("source").num(), 11.0);
    // What GnuCOBOL makes of the translation is what the interpreter did.
    let ran = common::run_cobol(&cobol, &common::workdir("cli-copy-run"), &[]);
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "0012 50\n");
}

#[test]
fn a_copybook_that_is_not_found_stops_every_command() {
    let dir = common::workdir("cli-copy-missing");
    copy_tree(&dir);
    for cmd in ["check", "build", "run", "cbom"] {
        // LIMITS is in books/SHARED, and books was not given.
        let o = cobneo(&dir, &[cmd, "src/main.cbl", "-I", "more"]);
        assert_eq!(o.status.code(), Some(1), "{}", cmd);
        let e = err(&o);
        assert!(
            e.contains(
                "src/main.cbl:6: error[NEO-SYNTAX]: COPY limits OF SHARED: the copybook was not found (looked in src, more, "
            ) && e.contains("\n    fix: say where the copybooks are with -I DIR"),
            "{}: {}",
            cmd,
            e
        );
        assert_eq!(out(&o), "", "{}", cmd);
    }
    assert!(!dir.join("src/main.cob").exists());
    let o = cobneo(&dir, &["check", "src/main.cbl", "-I"]);
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn cbom_reads_the_copybooks_too() {
    let dir = common::workdir("cli-copy-cbom");
    std::fs::create_dir_all(dir.join("books")).unwrap();
    for name in ["one.cbl", "two.cbl"] {
        std::fs::write(
            dir.join(name),
            "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. HASHES.\n       PROCEDURE DIVISION.\n       MAIN-PARA.\n           CALL 'CSNBSAE' USING A B.\n           COPY HASHING.\n           STOP RUN.\n",
        )
        .unwrap();
    }
    std::fs::write(
        dir.join("books/HASHING.cpy"),
        "      * One-way hash.\n           CALL \"CSNBOWH\" USING A B.\n",
    )
    .unwrap();
    let o = cobneo(&dir, &["cbom", "one.cbl", "two.cbl", "-I", "books"]);
    assert!(o.status.success(), "{}", err(&o));
    let bom = json(&out(&o));
    let comps = bom.get("components").arr();
    let names: Vec<&str> = comps.iter().map(|c| c.get("name").str()).collect();
    assert_eq!(names, ["CSNBOWH", "CSNBSAE"]);
    let places = |c: &Json| -> Vec<(String, f64)> {
        c.get("evidence")
            .get("occurrences")
            .arr()
            .iter()
            .map(|o| (o.get("location").str().to_string(), o.get("line").num()))
            .collect()
    };
    // The call in the copybook is listed once, at the copybook, though
    // two sources copy it; the call in the sources once for each.
    assert_eq!(places(&comps[0]), [("books/HASHING.cpy".to_string(), 2.0)]);
    assert_eq!(
        places(&comps[1]),
        [("one.cbl".to_string(), 5.0), ("two.cbl".to_string(), 5.0)]
    );
    let (ok, said) = cyclonedx_validates(&dir, &{
        std::fs::write(dir.join("bom.json"), out(&o)).unwrap();
        "bom.json".to_string()
    });
    assert!(ok, "{}", said);
}

// ---- CALL ----

#[test]
fn run_takes_the_programs_that_are_called() {
    let dir = common::workdir("cli-call");
    std::fs::write(
        dir.join("main.cbl"),
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. MAINP.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n       01  N PIC 9(3) VALUE 4.\n       PROCEDURE DIVISION.\n       MAIN-PARA.\n           CALL \"TWICE\" USING N.\n           CALL \"TWICE\" USING N.\n           DISPLAY N.\n           MOVE 3 TO RETURN-CODE.\n           STOP RUN.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("twice.cbl"),
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. TWICE.\n       DATA DIVISION.\n       LINKAGE SECTION.\n       01  N PIC 9(3).\n       PROCEDURE DIVISION USING N.\n           MULTIPLY 2 BY N.\n           GOBACK.\n",
    )
    .unwrap();
    let o = cobneo(&dir, &["run", "main.cbl", "twice.cbl"]);
    assert_eq!(out(&o), "016\n");
    assert_eq!(o.status.code(), Some(3));
    // What the checks say of the called program is reported under its name.
    assert!(
        err(&o).contains("twice.cbl:7: warning[NEO1]: "),
        "{}",
        err(&o)
    );
    // Without the called program the CALL cannot be made, and the run
    // says so.
    let o = cobneo(&dir, &["run", "main.cbl"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(
        err(&o).contains(
            "main.cbl: stopped: line 8: CALL of TWICE: no program of that name was given"
        ),
        "{}",
        err(&o)
    );
    // A called program that is refused stops the run before it starts.
    std::fs::write(dir.join("bad.cbl"), "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. BAD.\n       PROCEDURE DIVISION.\n           ACCEPT X.\n").unwrap();
    let o = cobneo(&dir, &["run", "main.cbl", "bad.cbl"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("bad.cbl:4: error["), "{}", err(&o));
    assert_eq!(out(&o), "");
    // The other commands take one source.
    let o = cobneo(&dir, &["check", "main.cbl", "twice.cbl"]);
    assert_eq!(o.status.code(), Some(2));
}

// ---- ACCEPT ----

#[test]
fn run_reads_the_standard_input_and_takes_the_date_of_now() {
    use std::io::Write;
    let dir = common::workdir("cli-accept");
    std::fs::write(
        dir.join("asks.cbl"),
        "       IDENTIFICATION DIVISION.\n       PROGRAM-ID. ASKS.\n       DATA DIVISION.\n       WORKING-STORAGE SECTION.\n       01  NAME PIC X(8).\n       01  TODAY PIC 9(8).\n       01  NOW-IS PIC 9(8).\n       PROCEDURE DIVISION.\n       MAIN-PARA.\n           ACCEPT NAME.\n           ACCEPT TODAY FROM DATE YYYYMMDD.\n           ACCEPT NOW-IS FROM TIME.\n           DISPLAY NAME \"|\" TODAY \"|\" NOW-IS \"|\".\n           ACCEPT NAME.\n           DISPLAY NAME \"|\".\n           STOP RUN.\n",
    )
    .unwrap();
    let run = |args: &[&str], input: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_cobneo"))
            .current_dir(&dir)
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("run cobneo");
        child
            .stdin
            .take()
            .expect("a pipe")
            .write_all(input.as_bytes())
            .expect("write the input");
        child.wait_with_output().expect("wait for cobneo")
    };
    let o = run(
        &["run", "asks.cbl", "--now", "2026-12-05 13:37:42"],
        "Shogo\nmore than eight\n",
    );
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(out(&o), "Shogo   |20261205|13374200|\nmore tha|\n");
    // The fourteen digits alone will do; and past the end of the input an
    // item gets spaces.
    let o = run(&["run", "asks.cbl", "--now", "20240229000007"], "");
    assert_eq!(out(&o), "        |20240229|00000700|\n        |\n");
    // Without --now the clock is read: some date of this century.
    let o = run(&["run", "asks.cbl"], "x\n");
    let shown = out(&o);
    assert!(shown.starts_with("x       |20"), "{}", shown);
    for bad in ["2026-13-01 00:00:00", "yesterday", "2026-12-05"] {
        let o = run(&["run", "asks.cbl", "--now", bad], "");
        assert_eq!(o.status.code(), Some(2), "{}", bad);
        assert!(err(&o).contains("write a date and a time as YYYY-MM-DD HH:MM:SS"));
    }
}
