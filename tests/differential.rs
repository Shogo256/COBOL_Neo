// SPDX-License-Identifier: AGPL-3.0-only
//! Differential tests on written programs: each is translated, then run in
//! the reference interpreter and, compiled by GnuCOBOL, as COBOL. What they
//! display, the files they leave and their exit status must be the same.
mod common;

use common::Ran;

fn load(name: &str) -> String {
    let path = format!("tests/programs/{}", name);
    let src = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {}", path, e));
    for (n, l) in src.lines().enumerate() {
        assert!(
            l.chars().count() <= 72,
            "{}:{}: the line runs past column 72",
            path,
            n + 1
        );
    }
    src
}

fn run(name: &str, inputs: &[(&str, &[u8])]) -> Ran {
    common::differential(name, &load(name), inputs)
}

/// A program written in COBOL Neo: translated at `strict`, where it must
/// have no finding.
fn run_neo(name: &str, inputs: &[(&str, &[u8])]) -> Ran {
    common::differential_at(name, &load(name), inputs, cobol_neo::diag::Level::Strict)
}

fn text(r: &Ran) -> String {
    String::from_utf8_lossy(&r.stdout).into_owned()
}

#[test]
fn zoned_and_packed_encodings() {
    let r = run("zoned_packed.cbl", &[]);
    let data = &r.files["encodings.dat"];
    assert_eq!(data.len(), 9 * 56, "nine records of 56 bytes");
    // The third record holds -1 in every item that can hold a sign.
    let rec = &data[2 * 56..3 * 56];
    assert_eq!(
        &rec[..5],
        b"0000q",
        "zoned: the sign is in the zone of the last digit"
    );
    assert_eq!(&rec[5..10], b"00001", "unsigned zoned: the sign is gone");
    assert_eq!(
        &rec[15..18],
        [0x00, 0x00, 0x1D],
        "packed: the sign is the last half-byte"
    );
    assert_eq!(&rec[18..21], [0x00, 0x00, 0x1F], "unsigned packed: F");
}

#[test]
fn overflow_with_and_without_size_error() {
    let t = text(&run("overflow.cbl", &[]));
    assert!(t.contains("ADD      005 -005 +010 010"), "{}", t);
    assert!(t.contains("ADD KEPT 990 -990 +990 999"), "{}", t);
    assert!(
        t.contains("SIZE P3") && t.contains("FITS U3") && t.contains("SIZE SEVERAL"),
        "{}",
        t
    );
}

#[test]
fn rounding_modes() {
    let t = text(&run("rounding.cbl", &[]));
    assert!(
        t.contains(
            "VALUE +02.500\n  NONE                   +002 +002\n  ROUNDED                +003 +003"
        ),
        "{}",
        t
    );
    assert!(
        t.contains(
            "VALUE -02.500\n  NONE                   -002 -002\n  ROUNDED                -003 -003"
        ),
        "{}",
        t
    );
    assert_eq!(t.lines().count(), 16 * 11);
}

#[test]
fn division_and_remainder() {
    let t = text(&run("division.cbl", &[]));
    assert!(t.contains("1/3            +.333333333333333333"), "{}", t);
    assert!(t.contains("2/3 ROUNDED    +.666666666666666667"), "{}", t);
    assert!(t.contains("100/7          +00014 +00002.00"), "{}", t);
    assert!(
        t.contains("SIZE ERROR ON ZERO") && t.contains("SIZE ERROR IN COMPUTE"),
        "{}",
        t
    );
}

#[test]
fn signs_at_their_edges() {
    let t = text(&run("signs.cbl", &[]));
    assert!(t.contains("NEGATIVE TO UNSIGNED   005 005"), "{}", t);
    assert!(
        t.contains("PAST THE NEGATIVE END  +000 +000") || t.contains("PAST THE NEGATIVE END  -000"),
        "{}",
        t
    );
    for line in [
        "FRACTION CUT TO ZERO",
        "PAST THE POSITIVE END",
        "SZ < UZ",
        "SZ = SP",
        "SDEC > -0.41",
        "R ZERO",
        "SQUARE IS 25",
    ] {
        assert!(t.contains(line), "{} is missing from:\n{}", line, t);
    }
}

#[test]
fn moves_between_kinds() {
    let t = text(&run("moves.cbl", &[]));
    assert!(
        t.contains("FROM 12345.67  345 345.670 +12345 +12345.67"),
        "{}",
        t
    );
    assert!(t.contains("X10            [ABCD] [ABCDEFGHIJ  ]"), "{}", t);
    assert!(t.contains("THROUGH PARTS  +09008"), "{}", t);
    assert!(
        t.contains("RED IS WARM") && t.contains("GREEN NOW") && t.contains("GRADE          90"),
        "{}",
        t
    );
}

#[test]
fn control_flow() {
    let t = text(&run("control.cbl", &[]));
    for line in [
        "COUNTED 008",
        "KIND B OR C",
        "OVER 10 AND B",
        "SECOND, BY ALTER",
        "FALLING INTO THE LAST PARAGRAPH",
        "DONE",
    ] {
        assert!(t.contains(line), "{} is missing from:\n{}", line, t);
    }
    assert!(!t.contains("NOT REACHED"), "{}", t);
}

#[test]
fn tables_and_subscripts() {
    let t = text(&run("tables.cbl", &[]));
    assert!(t.contains("DAYS +0000365"), "{}", t);
    assert!(t.contains("BOB IS OLDEST"), "{}", t);
}

const ORDERS: &[u8] = b"0001 010 WIDGET\n0002 250 GADGET\n0003 999 SPROCKET\n";

#[test]
fn line_sequential_files_and_their_status() {
    let r = run("files_line.cbl", &[("orders.txt", ORDERS)]);
    let t = text(&r);
    for line in [
        "OPEN OUTPUT        00",
        "OPEN WHEN OPEN     41",
        "READ FROM OUTPUT   47",
        "CLOSE WHEN CLOSED  42",
        "WRITE WHEN CLOSED  48",
        "READ WHEN CLOSED   47",
        "OPEN MISSING       35",
        "WRITE TO INPUT     48",
        "AT THE END         10 AFTER 004",
        "READ PAST THE END  46",
        "ORDERS CLOSED 00 TOTAL 001259",
    ] {
        assert!(t.contains(line), "{} is missing from:\n{}", line, t);
    }
    assert_eq!(
        r.files["notes.txt"],
        b"FIRST LINE\nFROM WORKING STORAGE\n\n   INDENTED\nADDED LATER\n"
    );
}

#[test]
fn record_files_rewrite_and_extend() {
    let r = run("files_record.cbl", &[]);
    let t = text(&r);
    for line in [
        "REWRITE WHEN CLOSED 49",
        "REWRITE TO INPUT    49",
        "REWRITE BEFORE READ 43",
        "LAST STATUS 10",
    ] {
        assert!(t.contains(line), "{} is missing from:\n{}", line, t);
    }
    assert_eq!(r.files["accounts.dat"].len(), 6 * 16);
    assert_eq!(&r.files["accounts.dat"][..4], b"1001");
}

const UNTRUSTED_ORDERS: &[u8] = b"D00010100125005NOTE\nR000200200999130042\nD00030A00125005NOTE\nD00046000125005NOTE\n\
R000500100100990001\nD0006001001001pNOTE\nD0007001001007uNOTE\nX000800100100  NOTE\nR000900100100470 AB\n\
R001000500100471234\nD00000010010005NOTE\nD00110010000005NOTE\n";

#[test]
fn validate_accepts_and_rejects() {
    let t = text(&run_neo(
        "validate.neo.cbl",
        &[("orders.txt", UNTRUSTED_ORDERS)],
    ));
    for line in [
        "ACCEPTED 0000118.75",
        "ACCEPTED 0000019.98",
        "REJECTED [D00030A00125005NOTE]",
        "REJECTED [D00046000125005NOTE]",
        "BAD REGION [990001]",
        "ACCEPTED 0000001.10",
        "BAD DISCOUNT [7uNOTE]",
        "UNKNOWN KIND X",
        "BAD REGION [470 AB]",
        "REJECTED [D00000010010005NOTE]",
        "REJECTED [D00110010000005NOTE]",
        "GOOD 004 BAD 007",
        "REGION 13 001 REGION 47 001",
    ] {
        assert!(t.contains(line), "{} is missing from:\n{}", line, t);
    }
}

#[test]
fn generated_subscript_checks_pass_in_range() {
    let name = "guards.neo.cbl";
    let built = cobol_neo::build(&load(name), name, cobol_neo::diag::Level::Strict)
        .expect("strict builds: the checks are notes");
    let checks = built.output.cobol.matches("MOVE 16 TO RETURN-CODE").count();
    assert_eq!(
        checks, 6,
        "one check for each subscript that could not be decided:\n{}",
        built.output.cobol
    );
    let r = run_neo(name, &[]);
    assert_eq!(r.code, 0);
    assert!(text(&r).contains("E(K) IS SET"));
}

#[test]
fn a_generated_subscript_check_stops_the_program() {
    let r = run_neo("guard_stops.neo.cbl", &[]);
    let t = text(&r);
    assert_eq!(r.code, 16, "RETURN-CODE 16 from the check");
    assert!(t.contains("STORED AT 0010 INTACT"), "{}", t);
    let line = load("guard_stops.neo.cbl")
        .lines()
        .position(|l| l.contains("MOVE 999 TO E(K)"))
        .unwrap()
        + 1;
    assert!(
        t.contains(&format!(
            "COBOL-NEO: subscript K is outside 1 to 10 of E (source line {})",
            line
        )),
        "{}",
        t
    );
    assert!(
        !t.contains("STORED AT 0011") && !t.contains("NOT REACHED"),
        "{}",
        t
    );
}

#[test]
fn long_literals_are_continued() {
    let name = "long_literals.cbl";
    let built = cobol_neo::build(&load(name), name, cobol_neo::diag::Level::Warn).expect("builds");
    assert!(
        built.output.cobol.lines().all(|l| l.chars().count() <= 72),
        "a generated line passes column 72"
    );
    assert!(
        built.output.cobol.lines().any(|l| l.starts_with("      -")),
        "a literal is continued in the output"
    );
    let t = text(&run(name, &[]));
    assert!(t.contains("SAY \"HI\" TO 'THEM'"), "{}", t);
    assert!(t.contains("IT'S \"QUOTED\" HERE"), "{}", t);
    assert!(
        t.contains("0123456789\"\" AND THEN MORE TEXT AFTER IT, AND \"MORE\", AND MORE"),
        "{}",
        t
    );
}

#[test]
fn neo_words_as_names_in_older_cobol() {
    let t = text(&run("names.cbl", &[]));
    assert!(t.contains("01 011 ABC 011"), "{}", t);
    assert!(t.contains("4600 07 03"), "{}", t);
}

#[test]
fn the_example_in_the_readme() {
    let name = "payroll.neo.cbl";
    let src = std::fs::read_to_string(format!("examples/{}", name)).unwrap();
    let hours: &[u8] =
        b"0001040012550\n0002ABCD01000\n0003999901000\n0004000500001\n0005037502000\n";
    let r = common::differential_at(
        name,
        &src,
        &[("hours.dat", hours)],
        cobol_neo::diag::Level::Strict,
    );
    assert_eq!(
        text(&r),
        "0001 005020.00\n0005 000750.00\nTOTAL 00005770.00 REJECTED 0003\n"
    );
}

#[test]
fn sections() {
    let t = text(&run("sections.cbl", &[]));
    assert!(t.starts_with("MAIN\nWORK A 0011\n"), "{}", t);
    assert!(t.ends_with("WORK B 0243\nN 0243\n"), "{}", t);
}

#[test]
fn a_statement_closed_before_a_not_phrase_stays_closed() {
    // Written without its END- word in the translation, each of these
    // would take the NOT phrase after it for its own, and carry it out.
    let t = text(&run("nested.cbl", &[]));
    assert_eq!(
        t,
        "A 8 B 3\nCALL: ON EXCEPTION\nREAD 00 ONE \nWRITE 00\nREWRITE 00\nDELETE 00\n"
    );
}

#[test]
fn validate_names_items_of_one_name_by_their_groups() {
    let t = text(&run_neo("samename.neo.cbl", &[]));
    assert_eq!(t, "INVALID\nINVALID\nVALID 123 456 7\n007\n");
}

#[test]
fn next_sentence_goes_on_after_the_period_and_function_mod() {
    // Out of the loop at 4, past what else stands in the sentence; in a
    // performed paragraph, on to its next sentence. FUNCTION MOD has the
    // sign of its second argument: 1, 4, -4, -1 in the table of the
    // Language Reference.
    let t = text(&run("nextsentence.cbl", &[]));
    assert_eq!(
        t,
        "IN THE LOOP 01\nIN THE LOOP 02\nIN THE LOOP 03\nAFTER THE PERIOD 04\nNEXT\n\
         P1 NEXT SENTENCE\n11 5 +001\n-11 5 +004\n11 -5 -004\n-11 -5 -001\nN M +097\nODD\nEVEN\n"
    );
}

#[test]
fn hexadecimal_literals_are_the_bytes_written() {
    let name = "hexliterals.cbl";
    let src = load(name);
    let built = cobol_neo::build(&src, name, cobol_neo::diag::Level::Warn).expect("builds");
    let cobol = &built.output.cobol;
    // Written as they were written: the digits as they stand, with X
    // and the quotation mark of COBOL Neo's own literals.
    for lit in [
        "X\"000102030405060708090A0B0C0D0E0F\"",
        "X\"101112131415161718191A1B1C1D1E1F\"",
        "X\"202122232425262728292a2b2c2d2e2f\"",
        "X\"303132333435363738393a3b3c3d3e3f\"",
        "X\"0d0a\"",
        "ALL X\"4142\"",
        "X\"30\" THRU X\"39\"",
        "DELIMITED BY X\"2C\"",
        "WHEN X\"00\" THRU X\"1F\"",
        "FROM X\"FFFEFD\"",
    ] {
        assert!(cobol.contains(lit), "{} is not in:\n{}", lit, cobol);
    }
    let written = ["X\"", "X'", "x\"", "x'"]
        .iter()
        .map(|x| src.matches(x).count())
        .sum::<usize>();
    assert_eq!(
        cobol.matches("X\"").count(),
        written,
        "every hexadecimal literal of the source, and the one in its comment"
    );
    // The literal of 320 digits is continued, as any long literal.
    assert!(cobol.lines().all(|l| l.chars().count() <= 72));
    let at = cobol
        .lines()
        .position(|l| l.contains("LONG-ONE PIC X(160) VALUE"))
        .expect("LONG-ONE");
    let long: Vec<&str> = cobol.lines().skip(at + 1).take(6).collect();
    assert!(
        long[0].trim_start().starts_with("X\"21222324"),
        "{:?}",
        long
    );
    assert!(
        long[1..].iter().all(|l| l.starts_with("      -    \"")),
        "{:?}",
        long
    );

    let r = run(name, &[]);
    assert_eq!(r.code, 0);
    let out = &r.stdout;
    let has = |needle: &[u8]| out.windows(needle.len()).any(|w| w == needle);
    assert!(has(
        b"[ABCD][ab  ][\r\n][\x00\xFF\x80][ABABAB]\nHI!JK\n[******]\n"
    ));
    // Every byte, sixteen to a line, as it is: nothing is left out or
    // put in its place for one that is no character.
    let mut rows = Vec::new();
    for r in 0..16u8 {
        rows.push(b'<');
        rows.extend((0..16u8).map(|c| r * 16 + c));
        rows.extend_from_slice(b">\n");
    }
    assert!(has(&rows), "the 256 bytes, in order");
    // Compared by their value: each byte is above the one before it.
    let t = text(&r);
    for line in [
        "RISING 255",
        "E-ABC\nE = ABC\nE = X\nE NOT = X\nE-DIGIT\n",
        "A = 4 BYTES\nA = 1 BYTE\nA = 5 BYTES\nA >= 4100\n",
        "D > 00FF7F\nD < A\nFF > z\nFF = HIGH-VALUE\n00 = LOW-VALUE\n80 BETWEEN\n",
        "GRP = X\nN 123\nN = X\n[AB        ]\n[ABCDEFGHIJ]\n[*+*+*+*+*+]\n[XY  ]\n",
        "[AB        ]\n[A",
        "LF\nCONTROL\nK-LF K-CONTROL\nSET TO 80\nFF HIGH\n7F NOT HIGH\n",
        "READ BACK 016\nAND THE LAST\nLINE 00\n",
    ] {
        assert!(t.contains(line), "{:?} is missing from:\n{}", line, t);
    }
    assert!(has(b"[ABCD\x00EF   ] 08\n"), "{}", t);
    assert!(has(b"[A\xFFB       ]\n"), "{}", t);
    assert!(!t.contains("WRITE ") && !t.contains("OPEN ") && !t.contains("CLOSE "));
    let mut file: Vec<u8> = (0..=255u8).collect();
    file.extend_from_slice(b"\xFF\xFE\xFD             ");
    assert_eq!(r.files["bytes.dat"], file);
    assert_eq!(r.files["lines.txt"], b"A\xE9B\xFF~\x7F\x80 \x9F\n");
}

#[test]
fn tables_of_occurs_depending_on_and_the_groups_they_lie_in() {
    let name = "odo.cbl";
    let src = load(name);
    let built = cobol_neo::build(&src, name, cobol_neo::diag::Level::Warn).expect("builds");
    let cobol = &built.output.cobol;
    // The clause is written as it was read, the object with its
    // qualifier; LENGTH OF as it stands.
    for text in [
        "10  V-CHAR PIC X OCCURS 0 TO 8 TIMES DEPENDING ON V-LEN\n",
        "                   OF VSTRING.\n",
        "10  O-LINE OCCURS 1 TO 4 TIMES DEPENDING ON LINES-USED.",
        "MOVE LENGTH OF SRC TO L.",
        "MOVE LENGTH OF WHOLE TO L L9.",
        "MOVE LENGTH OF T-INFO OF FEEDBACK TO L.",
        "MOVE LENGTH OF T-FACILITY TO V-LEN OF VSTRING.",
        "88  TOKEN-NONE VALUE X\"0000000000000000\".",
    ] {
        assert!(cobol.contains(text), "{} is not in:\n{}", text, cobol);
    }
    // Where the object was just given a number that fits, no check is
    // written; after a MOVE to the record that holds it, one is.
    let checks = cobol.matches("COBOL-NEO: V-LEN is outside 0 to 8").count();
    assert_eq!(checks, 1, "{}", cobol);
    let t = text(&run(name, &[]));
    assert_eq!(
        t,
        "A [ABCD]\nB [ABCD        ]\nC IS ABCD\nD AND WITH SPACES\nE BELOW ABCE\n\
         F [ABCD..]\nG [xyz   ]\nH []\nI [            ]\nJ [xyz   ..]\n\
         K [xyz       ]\nL +0003 [STU]\nM [STUVWXYZ]\n\
         N 00 [] <>----------\nN 01 [S] <S>---------\nN 02 [ST] <ST>--------\n\
         N 03 [STU] <STU>-------\nN 04 [STUV] <STUV>------\nN 05 [STUVW] <STUVW>-----\n\
         N 06 [STUVWX] <STUVWX>----\nN 07 [STUVWXY] <STUVWXY>---\n\
         N 08 [STUVWXYZ] <STUVWXYZ>--\nO [X]\nP [STUVWZYZ]\n\
         Q [<<aa11bb22]\nR [<<aa11bb22cc33dd44] [aa11bb22cc33dd44]\nS 0110\nT ONE LINE\n\
         U [<<aa11!     ]\nV +0010\nW +0010 010\nX +0001\nY +0004\nZ +0004\n\
         LEN +0003 [STU]\nTOKEN-NONE\nTOKEN-AB [    ]\nTOKEN-LOW\nANOTHER TOKEN\n"
    );
}

#[test]
fn an_object_past_its_table_stops_the_program() {
    let name = "odo_stops.cbl";
    let src = load(name);
    let r = run(name, &[]);
    let t = text(&r);
    assert_eq!(r.code, 16, "RETURN-CODE 16 from the check");
    let line = src
        .lines()
        .position(|l| l.contains("MOVE \"06\" TO COUNTS"))
        .unwrap()
        + 2;
    assert_eq!(
        t,
        format!(
            "WITH 03 [AAABBBCCC      ]\nWITH 05 [AAABBBCCCDDDEEE]\n\
             COBOL-NEO: USED is outside 1 to 5, the occurrences of L-ENTRY (source line {})\n",
            line
        )
    );
}

#[test]
fn records_of_varying_length_are_written_as_long_as_their_item_says() {
    let name = "varying.cbl";
    let built = cobol_neo::build(&load(name), name, cobol_neo::diag::Level::Warn).expect("builds");
    // The clauses are written as they were read.
    for text in [
        "       FD  LOG-F\n",
        "           RECORDING MODE IS V\n",
        "           RECORD IS VARYING IN SIZE FROM 3 TO 12 CHARACTERS DEPENDING\n",
        "               ON REC-LEN.\n",
    ] {
        assert!(
            built.output.cobol.contains(text),
            "{:?} is not in:\n{}",
            text,
            built.output.cobol
        );
    }
    let r = run(name, &[]);
    let mut shown = String::from("OPEN 00\nSHORT 00\nLONG 00\n");
    for k in 0..=12 {
        // Below the least the file has, the record is not written.
        shown.push_str(&format!(
            "LENGTH {:02} {}\n",
            k,
            if k < 3 { "44" } else { "00" }
        ));
    }
    shown.push_str("FROM 00 [xyz         ]\nCLOSE 00\nEXTEND 00\nLAST 00 0003\nCLOSE 00\n");
    // Read back, each record as long as it is, INTO filled out with
    // spaces: the same under GnuCOBOL, which gives "00" where the
    // interpreter, as IBM's default VLR(STANDARD), gives "04".
    shown.push_str("INPUT 00\n");
    let mut k = 0;
    let mut back = |data: &str| {
        k += 1;
        shown.push_str(&format!(
            "READ {:02} {:04} [{}] [{:<14}]\n",
            k,
            data.len(),
            data,
            data
        ));
    };
    back("S007");
    back("L008\u{12}4]NAMED");
    for n in 3..=12 {
        back(&"ABCDEFGHIJKL"[..n]);
    }
    back("xyz  ");
    back("END");
    shown.push_str("AT END 0003\nTHE END\nCLOSE 00\n");
    // Rewritten: the two records of twelve.
    shown.push_str("I-O 00\nREWRITE 00\nREWRITE 00\nAT END\nCLOSE 00\n");
    assert_eq!(text(&r), shown);
    // The file, as GnuCOBOL lays it out: before each record its length
    // in two bytes, the high-order first, and two bytes of zero.
    let mut file: Vec<u8> = Vec::new();
    let mut record = |data: &[u8]| {
        file.extend_from_slice(&(data.len() as u16).to_be_bytes());
        file.extend_from_slice(&[0, 0]);
        file.extend_from_slice(data);
    };
    record(b"S007");
    record(b"abcdefghijkl");
    for k in 3..=11 {
        record(&b"ABCDEFGHIJKL"[..k]);
    }
    record(b"abcdefghijkl");
    record(b"xyz  ");
    record(b"END");
    assert_eq!(r.files["log.dat"], file);
}
