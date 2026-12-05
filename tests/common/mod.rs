// SPDX-License-Identifier: AGPL-3.0-only
//! What the tests share: GnuCOBOL, scratch directories, and the two ways of
//! running a program. A missing GnuCOBOL fails the tests; it never skips
//! them.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use cobol_neo::diag::{Level, Sev};

pub struct Cobc {
    pub bin: String,
    /// Where libcob is, when it is not on the loader's path.
    pub libdir: Option<String>,
    pub version: String,
}

pub fn cobc() -> &'static Cobc {
    static C: OnceLock<Cobc> = OnceLock::new();
    C.get_or_init(|| {
        let bin = std::env::var("COBNEO_COBC").unwrap_or_else(|_| "cobc".to_string());
        let out = Command::new(&bin).arg("--version").output().unwrap_or_else(|e| {
            panic!(
                "GnuCOBOL is required and was not found ({}: {}). These tests compile the generated COBOL; \
                 they do not skip. Put cobc on the PATH or set COBNEO_COBC.",
                bin, e
            )
        });
        assert!(out.status.success(), "{} --version failed", bin);
        let version = String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or("").to_string();
        let info = Command::new(&bin).arg("--info").output().expect("cobc --info");
        let info = String::from_utf8_lossy(&info.stdout).into_owned();
        let libdir = info
            .lines()
            .find(|l| l.trim_start().starts_with("COB_LIBS"))
            .and_then(|l| l.split_whitespace().find(|w| w.starts_with("-L")))
            .map(|w| w[2..].to_string());
        Cobc { bin, libdir, version }
    })
}

/// A fresh directory under the target directory.
pub fn workdir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create a scratch directory");
    dir
}

#[derive(Debug, PartialEq)]
pub struct Ran {
    pub stdout: Vec<u8>,
    pub code: i32,
    /// The files in the working directory afterwards, the program aside.
    pub files: BTreeMap<String, Vec<u8>>,
}

/// The files a run left in `dir`, the program and what is kept beside it
/// aside.
pub fn files_in(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    for e in std::fs::read_dir(dir).expect("read the scratch directory") {
        let e = e.expect("a directory entry");
        let name = e.file_name().to_string_lossy().into_owned();
        // The program itself, and what the tests keep beside it.
        if name.starts_with("prog") {
            continue;
        }
        out.insert(name, std::fs::read(e.path()).expect("read a file"));
    }
    out
}

fn seed(dir: &Path, inputs: &[(&str, &[u8])]) {
    for (name, data) in inputs {
        std::fs::write(dir.join(name), data).expect("write an input file");
    }
}

/// Compile COBOL with GnuCOBOL and run it in `dir`.
pub fn run_cobol(cobol: &str, dir: &Path, inputs: &[(&str, &[u8])]) -> Ran {
    run_cobol_with(cobol, dir, inputs, &[])
}

/// The same for COBOL that has COPY statements, which GnuCOBOL carries out
/// itself: the copybooks are put where it looks for them.
pub fn run_cobol_with(
    cobol: &str,
    dir: &Path,
    inputs: &[(&str, &[u8])],
    books: &[(&str, &str)],
) -> Ran {
    run_cobol_all(cobol, &[], dir, inputs, books)
}

/// The same for a program that calls others: `called` is the COBOL of
/// each, compiled into the one executable.
pub fn run_cobol_all(
    cobol: &str,
    called: &[String],
    dir: &Path,
    inputs: &[(&str, &[u8])],
    books: &[(&str, &str)],
) -> Ran {
    run_cobol_outside(cobol, called, dir, inputs, books, &Outside::default())
}

/// What a program finds outside itself: the date and the time, and what
/// ACCEPT reads. With no date given, the clock; with no input, the end of
/// the input at once.
#[derive(Default)]
pub struct Outside {
    pub now: Option<cobol_neo::interp::Now>,
    pub input: Vec<u8>,
}

impl Outside {
    pub fn world(&self) -> cobol_neo::interp::World {
        cobol_neo::interp::World {
            now: self.now,
            input: Some(self.input.clone()),
            stdin: false,
        }
    }
}

/// The same, in a world that is given. GnuCOBOL takes the date and the
/// time from COB_CURRENT_DATE, and the input from its standard input.
pub fn run_cobol_outside(
    cobol: &str,
    called: &[String],
    dir: &Path,
    inputs: &[(&str, &[u8])],
    books: &[(&str, &str)],
    outside: &Outside,
) -> Ran {
    let c = cobc();
    seed(dir, inputs);
    std::fs::write(dir.join("prog.cob"), cobol).expect("write the COBOL");
    let mut cmd = Command::new(&c.bin);
    cmd.current_dir(dir).args([
        "-x",
        "-std=default",
        // Binary items of one and two digits as IBM lays them out, in
        // two bytes; GnuCOBOL's own default gives them one.
        "-fbinary-size=2-4-8",
        "-o",
        "prog",
        "prog.cob",
    ]);
    for (n, text) in called.iter().enumerate() {
        let name = format!("prog-called-{}.cob", n + 1);
        std::fs::write(dir.join(&name), text).expect("write a called program");
        cmd.arg(name);
    }
    if !books.is_empty() {
        let lib = dir.join("prog-books");
        std::fs::create_dir_all(&lib).expect("create a directory for the copybooks");
        for (name, text) in books {
            std::fs::write(lib.join(format!("{}.cpy", name)), text).expect("write a copybook");
        }
        cmd.args(["-I", "prog-books"]);
    }
    if let Some(l) = &c.libdir {
        cmd.arg("-Q").arg(format!("-Wl,-rpath,{}", l));
    }
    let out = cmd.output().expect("run cobc");
    assert!(
        out.status.success(),
        "GnuCOBOL refused the COBOL:\n{}\n---- the COBOL ----\n{}",
        String::from_utf8_lossy(&out.stderr),
        cobol
    );
    // A compiled program that does not end is stopped, not waited for:
    // its output goes to a file, and it gets a minute.
    let out_path = dir.join("prog.out");
    let out_file = std::fs::File::create(&out_path).expect("create a file for the output");
    let in_path = dir.join("prog.in");
    std::fs::write(&in_path, &outside.input).expect("write the input");
    let in_file = std::fs::File::open(&in_path).expect("open the input");
    let mut run = Command::new(dir.join("prog"));
    // The time zone is UTC, as the interpreter has it: FUNCTION
    // CURRENT-DATE says how far the time is from Greenwich.
    run.current_dir(dir)
        .env("TZ", "UTC")
        .stdin(in_file)
        .stdout(out_file)
        .stderr(std::process::Stdio::null());
    if let Some(n) = &outside.now {
        // Hundredths are written as .00: GnuCOBOL 3.2 takes any other
        // for .00 too, and without them takes those of the clock.
        assert_eq!(n.hundredths, 0, "GnuCOBOL cannot be given hundredths");
        run.env(
            "COB_CURRENT_DATE",
            format!(
                "{:04}/{:02}/{:02} {:02}:{:02}:{:02}.00",
                n.year, n.month, n.day, n.hour, n.minute, n.second
            ),
        );
    }
    let mut child = run.spawn().expect("run the compiled program");
    let started = std::time::Instant::now();
    let status = loop {
        if let Some(st) = child.try_wait().expect("wait for the compiled program") {
            break st;
        }
        // Nor is it let fill the disk: 64 MB of output is enough to tell.
        let written = std::fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
        if written > 64 * 1024 * 1024 {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&out_path);
            panic!("the compiled program wrote more than 64 MB; it was stopped\n---- the COBOL ----\n{}", cobol);
        }
        if started.elapsed().as_secs() > 60 {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&out_path);
            panic!("the compiled program did not end within a minute; it was stopped\n---- the COBOL ----\n{}", cobol);
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    let stdout = std::fs::read(&out_path).expect("read the output");
    std::fs::remove_file(&out_path).expect("remove the output file");
    std::fs::remove_file(&in_path).expect("remove the input file");
    struct Done {
        stdout: Vec<u8>,
        status: std::process::ExitStatus,
    }
    let run = Done { stdout, status };
    Ran {
        stdout: run.stdout,
        code: run.status.code().unwrap_or(-1),
        files: files_in(dir),
    }
}

/// Run a lowered program in the reference interpreter, in `dir`.
pub fn run_reference(p: &cobol_neo::ast::Program, dir: &Path, inputs: &[(&str, &[u8])]) -> Ran {
    seed(dir, inputs);
    let r = cobol_neo::interp::run(p, dir);
    if let Some(e) = &r.error {
        panic!("the reference interpreter stopped: {}", e);
    }
    Ran {
        stdout: r.stdout,
        code: r.code,
        files: files_in(dir),
    }
}

fn show(b: &[u8]) -> String {
    b.iter()
        .map(|&c| {
            if (0x20..0x7f).contains(&c) || c == b'\n' {
                (c as char).to_string()
            } else {
                format!("\\x{:02x}", c)
            }
        })
        .collect()
}

/// The first line where two outputs part, each side shown.
fn first_difference(a: &[u8], b: &[u8]) -> String {
    first_difference_of(a, b, ("reference interpreter", "GnuCOBOL"))
}

fn first_difference_of(a: &[u8], b: &[u8], sides: (&str, &str)) -> String {
    let (la, lb): (Vec<&[u8]>, Vec<&[u8]>) = (
        a.split(|c| *c == b'\n').collect(),
        b.split(|c| *c == b'\n').collect(),
    );
    for i in 0..la.len().max(lb.len()) {
        let (x, y) = (
            la.get(i).copied().unwrap_or(b"<nothing>"),
            lb.get(i).copied().unwrap_or(b"<nothing>"),
        );
        if x != y {
            let w = sides.0.len().max(sides.1.len()) + 1;
            return format!(
                "line {} of the output:\n  {:<w$} {}\n  {:<w$} {}",
                i + 1,
                format!("{}:", sides.0),
                show(x),
                format!("{}:", sides.1),
                show(y),
                w = w
            );
        }
    }
    "no difference".to_string()
}

pub fn assert_same(what: &str, reference: &Ran, gnucobol: &Ran) {
    assert!(
        reference.stdout == gnucobol.stdout,
        "{}: DISPLAY output differs at {}",
        what,
        first_difference(&reference.stdout, &gnucobol.stdout)
    );
    assert_eq!(
        reference.code, gnucobol.code,
        "{}: the exit status differs",
        what
    );
    let names: Vec<&String> = reference.files.keys().collect();
    let gnames: Vec<&String> = gnucobol.files.keys().collect();
    assert_eq!(names, gnames, "{}: different files were left behind", what);
    for (n, data) in &reference.files {
        assert!(
            *data == gnucobol.files[n],
            "{}: file {} differs\n---- reference interpreter ----\n{}\n---- GnuCOBOL ----\n{}",
            what,
            n,
            show(data),
            show(&gnucobol.files[n])
        );
    }
}

/// The translation read again, as a source of its own, and run in the
/// reference interpreter in `dir`: what it displays, how it ends and what
/// it leaves. COBOL Neo wrote it, so COBOL Neo reads it; and what it reads
/// there must be the program it was written from. A statement written so
/// that it says something else (left open where the source had closed it,
/// a phrase now taken for another statement's) runs otherwise here, in
/// every program this is asked of, not only in those GnuCOBOL is given.
/// The second value is true when the interpreter refused to go on.
pub fn read_again(
    what: &str,
    cobol: &str,
    called: &[&cobol_neo::ast::Program],
    dir: &Path,
    inputs: &[(&str, &[u8])],
    max_steps: u64,
) -> (Ran, bool) {
    read_again_in(
        what,
        cobol,
        called,
        dir,
        inputs,
        max_steps,
        &cobol_neo::interp::World::default(),
    )
}

/// The same, in a world that is given.
pub fn read_again_in(
    what: &str,
    cobol: &str,
    called: &[&cobol_neo::ast::Program],
    dir: &Path,
    inputs: &[(&str, &[u8])],
    max_steps: u64,
    world: &cobol_neo::interp::World,
) -> (Ran, bool) {
    let again = match cobol_neo::build(cobol, what, Level::Warn) {
        Ok(b) => b,
        Err(d) => panic!(
            "{}: the translation is not read again:\n{}\n---- the translation ----\n{}",
            what,
            d.iter()
                .map(|d| d.render(what))
                .collect::<Vec<_>>()
                .join("\n"),
            cobol
        ),
    };
    std::fs::create_dir_all(dir).expect("create a scratch directory");
    seed(dir, inputs);
    let r = cobol_neo::interp::run_in(&again.lowered, called, dir, max_steps, world);
    (
        Ran {
            stdout: r.stdout,
            code: r.code,
            files: files_in(dir),
        },
        r.error.is_some(),
    )
}

/// The run of a translation read again, held against the run of the
/// program it was written from.
pub fn assert_read_alike(what: &str, first: &Ran, first_stopped: bool, again: &Ran, stopped: bool) {
    let sides = ("the program", "its translation, read again");
    assert!(
        first.stdout == again.stdout,
        "{}: read again, the translation displays something else, at {}",
        what,
        first_difference_of(&first.stdout, &again.stdout, sides)
    );
    assert_eq!(
        (first.code, first_stopped),
        (again.code, stopped),
        "{}: read again, the translation ends otherwise (exit status, and whether the interpreter stopped it)",
        what
    );
    assert!(
        first.files == again.files,
        "{}: read again, the translation leaves other files",
        what
    );
}

/// Translate a source at `warn`, then run the result both ways and compare.
/// Returns what the program displayed.
pub fn differential(name: &str, src: &str, inputs: &[(&str, &[u8])]) -> Ran {
    differential_at(name, src, inputs, Level::Warn)
}

/// The same at a given level. At `strict` the source must be free of
/// findings (notes of generated checks aside).
pub fn differential_at(name: &str, src: &str, inputs: &[(&str, &[u8])], level: Level) -> Ran {
    differential_how(name, src, inputs, level, true)
}

/// The same for the one kind of translation that is not read again
/// alike: of a VALIDATE of a binary item. The test it becomes (is the
/// value one the PICTURE has digits for?) reads the item as it is, which
/// in the interpreter only a generated statement may; read again it is a
/// statement like any other, and where the item holds more than its
/// PICTURE the interpreter stops, as it does for any such read.
pub fn differential_not_read_again(
    name: &str,
    src: &str,
    inputs: &[(&str, &[u8])],
    level: Level,
) -> Ran {
    differential_how(name, src, inputs, level, false)
}

fn differential_how(
    name: &str,
    src: &str,
    inputs: &[(&str, &[u8])],
    level: Level,
    again: bool,
) -> Ran {
    let built = match cobol_neo::build(src, name, level) {
        Ok(b) => b,
        Err(d) => panic!(
            "{}: not translated:\n{}",
            name,
            d.iter()
                .map(|d| d.render(name))
                .collect::<Vec<_>>()
                .join("\n")
        ),
    };
    assert!(built.diags.iter().all(|d| d.sev != Sev::Error));
    if level == Level::Strict {
        assert!(
            built.diags.iter().all(|d| d.sev == Sev::Note),
            "{}: findings at strict: {:#?}",
            name,
            built.diags
        );
    }
    let dir = workdir(name);
    let (rd, gd) = (dir.join("reference"), dir.join("gnucobol"));
    std::fs::create_dir_all(&rd).unwrap();
    std::fs::create_dir_all(&gd).unwrap();
    let reference = run_reference(&built.lowered, &rd, inputs);
    let gnu = run_cobol(&built.output.cobol, &gd, inputs);
    assert_same(name, &reference, &gnu);
    if again {
        let (again, stopped) = read_again(
            name,
            &built.output.cobol,
            &[],
            &dir.join("again"),
            inputs,
            cobol_neo::interp::MAX_STEPS,
        );
        assert_read_alike(name, &reference, false, &again, stopped);
    }
    reference
}

/// The copybooks of a test as a library.
pub fn library(books: &[(&str, &str)]) -> cobol_neo::copy::Books {
    cobol_neo::copy::Books(
        books
            .iter()
            .map(|(n, t)| (n.to_string(), t.to_string()))
            .collect(),
    )
}

/// A source with COPY statements, in plain COBOL: translated with its
/// copybooks, then run three ways, which must agree. The translation runs
/// in the reference interpreter and under GnuCOBOL; and the source as it
/// stands is compiled by GnuCOBOL, which carries out the COPY statements
/// itself.
pub fn differential_books(
    name: &str,
    src: &str,
    books: &[(&str, &str)],
    inputs: &[(&str, &[u8])],
) -> Ran {
    let options = cobol_neo::diag::Options::new(Level::Warn);
    let built = match cobol_neo::build_in(src, name, &library(books), &options) {
        Ok(b) => b,
        Err(d) => panic!(
            "{}: not translated:\n{}",
            name,
            d.iter()
                .map(|d| d.render(name))
                .collect::<Vec<_>>()
                .join("\n")
        ),
    };
    assert!(
        !built.output.cobol.to_ascii_uppercase().contains(" COPY "),
        "{}: a COPY is left in the translation",
        name
    );
    let dir = workdir(name);
    let (rd, gd, od) = (
        dir.join("reference"),
        dir.join("gnucobol"),
        dir.join("original"),
    );
    for d in [&rd, &gd, &od] {
        std::fs::create_dir_all(d).unwrap();
    }
    let reference = run_reference(&built.lowered, &rd, inputs);
    let gnu = run_cobol(&built.output.cobol, &gd, inputs);
    assert_same(name, &reference, &gnu);
    let (again, stopped) = read_again(
        name,
        &built.output.cobol,
        &[],
        &dir.join("again"),
        inputs,
        cobol_neo::interp::MAX_STEPS,
    );
    assert_read_alike(name, &reference, false, &again, stopped);
    let original = run_cobol_with(src, &od, inputs, books);
    assert_same(
        &format!("{} (the source, with GnuCOBOL's own COPY)", name),
        &reference,
        &original,
    );
    reference
}

/// A program and the programs it calls, all in plain COBOL: each is
/// translated, and the whole is run three ways that must agree. The
/// translations run in the reference interpreter and, compiled into one
/// executable, under GnuCOBOL; and the sources as they stand are compiled
/// by GnuCOBOL.
pub fn differential_calls(name: &str, src: &str, called: &[&str], inputs: &[(&str, &[u8])]) -> Ran {
    differential_calls_how(name, src, called, inputs, true)
}

/// The same; with `as_they_stand` false the sources are not compiled as
/// they stand, for programs with statements GnuCOBOL gets wrong unless
/// they are translated.
pub fn differential_calls_how(
    name: &str,
    src: &str,
    called: &[&str],
    inputs: &[(&str, &[u8])],
    as_they_stand: bool,
) -> Ran {
    let translate = |text: &str, what: &str| match cobol_neo::build(text, what, Level::Warn) {
        Ok(b) => b,
        Err(d) => panic!(
            "{}: not translated:\n{}",
            what,
            d.iter()
                .map(|d| d.render(what))
                .collect::<Vec<_>>()
                .join("\n")
        ),
    };
    let main = translate(src, name);
    let subs: Vec<cobol_neo::Built> = called
        .iter()
        .enumerate()
        .map(|(n, text)| translate(text, &format!("{}-called-{}", name, n + 1)))
        .collect();
    let dir = workdir(name);
    let (rd, gd, od) = (
        dir.join("reference"),
        dir.join("gnucobol"),
        dir.join("original"),
    );
    for d in [&rd, &gd, &od] {
        std::fs::create_dir_all(d).unwrap();
    }
    seed(&rd, inputs);
    let lowered: Vec<&cobol_neo::ast::Program> = subs.iter().map(|b| &b.lowered).collect();
    let r = cobol_neo::interp::run_with(&main.lowered, &lowered, &rd, cobol_neo::interp::MAX_STEPS);
    if let Some(e) = &r.error {
        panic!("{}: the reference interpreter stopped: {}", name, e);
    }
    let reference = Ran {
        stdout: r.stdout,
        code: r.code,
        files: files_in(&rd),
    };
    let texts: Vec<String> = subs.iter().map(|b| b.output.cobol.clone()).collect();
    let gnu = run_cobol_all(&main.output.cobol, &texts, &gd, inputs, &[]);
    assert_same(name, &reference, &gnu);
    // Read again: each called program from its translation, and then the
    // first program from its own.
    let reread: Vec<cobol_neo::Built> = texts
        .iter()
        .enumerate()
        .map(|(n, text)| translate(text, &format!("{}-called-{}-again", name, n + 1)))
        .collect();
    let reread: Vec<&cobol_neo::ast::Program> = reread.iter().map(|b| &b.lowered).collect();
    let (again, stopped) = read_again(
        name,
        &main.output.cobol,
        &reread,
        &dir.join("again"),
        inputs,
        cobol_neo::interp::MAX_STEPS,
    );
    assert_read_alike(name, &reference, false, &again, stopped);
    if !as_they_stand {
        return reference;
    }
    let originals: Vec<String> = called.iter().map(|t| t.to_string()).collect();
    let original = run_cobol_all(src, &originals, &od, inputs, &[]);
    assert_same(
        &format!("{} (the sources as they stand)", name),
        &reference,
        &original,
    );
    reference
}

/// A source in plain COBOL that reads the date, the time or the input:
/// translated, then run three ways in the same world, which must agree.
pub fn differential_outside(name: &str, src: &str, outside: &Outside) -> Ran {
    let built = match cobol_neo::build(src, name, Level::Warn) {
        Ok(b) => b,
        Err(d) => panic!(
            "{}: not translated:\n{}",
            name,
            d.iter()
                .map(|d| d.render(name))
                .collect::<Vec<_>>()
                .join("\n")
        ),
    };
    let dir = workdir(name);
    let (rd, gd, od) = (
        dir.join("reference"),
        dir.join("gnucobol"),
        dir.join("original"),
    );
    for d in [&rd, &gd, &od] {
        std::fs::create_dir_all(d).unwrap();
    }
    let r = cobol_neo::interp::run_in(
        &built.lowered,
        &[],
        &rd,
        cobol_neo::interp::MAX_STEPS,
        &outside.world(),
    );
    if let Some(e) = &r.error {
        panic!("{}: the reference interpreter stopped: {}", name, e);
    }
    let reference = Ran {
        stdout: r.stdout,
        code: r.code,
        files: files_in(&rd),
    };
    let gnu = run_cobol_outside(&built.output.cobol, &[], &gd, &[], &[], outside);
    assert_same(name, &reference, &gnu);
    let (again, stopped) = read_again_in(
        name,
        &built.output.cobol,
        &[],
        &dir.join("again"),
        &[],
        cobol_neo::interp::MAX_STEPS,
        &outside.world(),
    );
    assert_read_alike(name, &reference, false, &again, stopped);
    let original = run_cobol_outside(src, &[], &od, &[], &[], outside);
    assert_same(
        &format!("{} (the source as it stands)", name),
        &reference,
        &original,
    );
    reference
}
