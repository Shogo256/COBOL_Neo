// SPDX-License-Identifier: AGPL-3.0-only
//! cobneo: the COBOL Neo command line.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cobol_neo::copy::Dirs;
use cobol_neo::diag::{Diag, Level, Options, Sev};
use cobol_neo::{build_in, cbom, check_source_in, emit, interp};

const HELP: &str = "\
cobneo: COBOL Neo, a superset of COBOL that compiles to plain COBOL

usage:
  cobneo check FILE [--level LEVEL]
      Run the checks and report. Nothing is written.
  cobneo build FILE [-o OUT.cob] [--map OUT.map.json] [--level LEVEL]
      Translate to plain COBOL, with a source map. By default the output is
      FILE with the extension .cob, and the map is the output plus .map.json.
  cobneo run FILE [CALLED...] [--level LEVEL] [--now \"YYYY-MM-DD HH:MM:SS\"]
      Run the program in the reference interpreter. CALLED are the sources
      of the programs it can CALL, found by their PROGRAM-ID. ACCEPT reads
      the standard input; the date and the time it finds are those of --now,
      or else of the clock, in UTC.
  cobneo cbom FILE... [-o BOM.json]
      List calls to ICSF cryptographic services as a CycloneDX 1.6 CBOM.
  cobneo --version | --help

LEVEL is one of:
  warn        every finding is a warning (the default)
  strict-new  findings are errors in a program marked NEO, warnings elsewhere
  strict      every finding is an error

-I DIR (every command; may be given more than once)
  Where the copybooks that COPY names are. The directory of the source is
  looked in first, then each DIR in the order given, for the name as
  written, in upper case and in lower case, alone and with .cpy, .cbl or
  .cob. With COPY name OF library, library is a directory inside those. A
  copybook that is not found is an error.

--keep-gnucobol-behaviour (check, build, run)
  GnuCOBOL 3.2 gets three things wrong that COBOL Neo knows of: it does not
  round ADD or SUBTRACT into a COMP-3 item with ROUNDED and no MODE; in the
  same statements it rounds a half away from zero where ROUNDED MODE IS
  NEAREST-EVEN is written; and it decides the wrong way when a zoned item is
  compared with a negative literal of more integer digits than the item has.
  COBOL Neo writes all three so that GnuCOBOL does what COBOL says, and notes
  each place. With this option they are written as they stand, for a translation that does under GnuCOBOL 3.2
  exactly what the original does.

exit status: 0 done, 1 errors were reported, 2 the command could not be run
";

struct Args {
    files: Vec<String>,
    out: Option<String>,
    map: Option<String>,
    copy_dirs: Vec<PathBuf>,
    now: Option<interp::Now>,
    options: Options,
}

/// A date and a time as --now takes them: YYYY-MM-DD HH:MM:SS, or the
/// same fourteen digits with nothing between them.
fn parse_now(text: &str) -> Option<interp::Now> {
    let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
    let shaped = text
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '-' | '/' | ':' | ' ' | 'T'));
    if digits.len() != 14 || !shaped {
        return None;
    }
    let n = |a: usize, b: usize| digits[a..b].parse::<u32>().ok();
    let now = interp::Now {
        year: n(0, 4)?,
        month: n(4, 6)?,
        day: n(6, 8)?,
        hour: n(8, 10)?,
        minute: n(10, 12)?,
        second: n(12, 14)?,
        hundredths: 0,
    };
    let days = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let ok = (1..=12).contains(&now.month)
        && now.day >= 1
        && now.day <= days[now.month as usize - 1]
        && now.hour < 24
        && now.minute < 60
        && now.second < 60;
    ok.then_some(now)
}

/// Where the copybooks of a source are looked for.
fn library(a: &Args, file: &str) -> Dirs {
    let mut dirs = vec![Path::new(file)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()];
    dirs.extend(a.copy_dirs.iter().cloned());
    Dirs(dirs)
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        files: Vec::new(),
        out: None,
        map: None,
        copy_dirs: Vec::new(),
        now: None,
        options: Options::new(Level::Warn),
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| -> Result<String, String> {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{} needs a value", name))
        };
        match arg.as_str() {
            "-o" | "--output" => a.out = Some(value("-o")?),
            "--map" => a.map = Some(value("--map")?),
            "--now" => {
                let v = value("--now")?;
                a.now = Some(parse_now(&v).ok_or_else(|| {
                    format!(
                        "--now {}: write a date and a time as YYYY-MM-DD HH:MM:SS",
                        v
                    )
                })?);
            }
            "-I" | "--copy-dir" => a.copy_dirs.push(PathBuf::from(value("-I")?)),
            s if s.starts_with("-I") && s.len() > 2 => a.copy_dirs.push(PathBuf::from(&s[2..])),
            "--level" => {
                let v = value("--level")?;
                a.options.level = Level::parse(&v)
                    .ok_or_else(|| format!("--level {}: use warn, strict-new or strict", v))?;
            }
            "--keep-gnucobol-behaviour" | "--keep-gnucobol-rounding" => {
                a.options.keep_gnucobol = true
            }
            s if s.starts_with('-') => return Err(format!("unknown option {}", s)),
            s => a.files.push(s.to_string()),
        }
    }
    Ok(a)
}

fn read(path: &str) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {}", path, e))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn report(file: &str, diags: &[Diag]) -> bool {
    for d in diags {
        eprintln!("{}", d.render(file));
    }
    let count = |s: Sev| diags.iter().filter(|d| d.sev == s).count();
    let (e, w, n) = (count(Sev::Error), count(Sev::Warning), count(Sev::Note));
    if e + w + n > 0 {
        eprintln!(
            "{}: {} error{}, {} warning{}, {} note{}",
            file,
            e,
            plural(e),
            w,
            plural(w),
            n,
            plural(n)
        );
    }
    e > 0
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

fn one_file(a: &Args) -> Result<&str, String> {
    match a.files.as_slice() {
        [f] => Ok(f),
        [] => Err("no source file given".into()),
        _ => Err("one source file at a time".into()),
    }
}

fn run(cmd: &str, a: &Args) -> Result<bool, String> {
    match cmd {
        "check" => {
            let file = one_file(a)?;
            match check_source_in(&read(file)?, &library(a, file), &a.options) {
                Ok(c) => Ok(report(file, &c.analysis.diags)),
                Err(d) => Ok(report(file, &[d])),
            }
        }
        "build" => {
            let file = one_file(a)?;
            let out = a.out.clone().unwrap_or_else(|| {
                let p = Path::new(file).with_extension("cob");
                if p == Path::new(file) {
                    format!("{}.out.cob", file)
                } else {
                    p.to_string_lossy().into_owned()
                }
            });
            let map = a.map.clone().unwrap_or_else(|| format!("{}.map.json", out));
            match build_in(&read(file)?, file, &library(a, file), &a.options) {
                Ok(b) => {
                    report(file, &b.diags);
                    std::fs::write(&out, &b.output.cobol).map_err(|e| format!("{}: {}", out, e))?;
                    std::fs::write(&map, emit::map_json(&b.output, file, &out))
                        .map_err(|e| format!("{}: {}", map, e))?;
                    eprintln!("{}: wrote {} and {}", file, out, map);
                    Ok(false)
                }
                Err(diags) => {
                    report(file, &diags);
                    eprintln!("{}: nothing written", file);
                    Ok(true)
                }
            }
        }
        "run" => {
            // The first file is the program that is run; the others are
            // programs it can CALL.
            let Some((file, called)) = a.files.split_first() else {
                return Err("no source file given".into());
            };
            let mut subs = Vec::new();
            for f in called {
                match build_in(&read(f)?, f, &library(a, f), &a.options) {
                    Ok(b) => {
                        report(f, &b.diags);
                        subs.push(b.lowered);
                    }
                    Err(diags) => return Ok(report(f, &diags)),
                }
            }
            match build_in(&read(file)?, file, &library(a, file), &a.options) {
                Ok(b) => {
                    report(file, &b.diags);
                    let dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
                    let subs: Vec<&cobol_neo::ast::Program> = subs.iter().collect();
                    // ACCEPT reads the standard input, and finds the date
                    // and the time of --now, or else the clock in UTC.
                    let world = interp::World {
                        now: a.now,
                        input: None,
                        stdin: true,
                    };
                    let r = interp::run_in(&b.lowered, &subs, &dir, interp::MAX_STEPS, &world);
                    use std::io::Write;
                    std::io::stdout()
                        .write_all(&r.stdout)
                        .map_err(|e| e.to_string())?;
                    if let Some(e) = r.error {
                        eprintln!("{}: stopped: {}", file, e);
                        return Ok(true);
                    }
                    if r.code != 0 {
                        std::process::exit(r.code);
                    }
                    Ok(false)
                }
                Err(diags) => Ok(report(file, &diags)),
            }
        }
        "cbom" => {
            if a.files.is_empty() {
                return Err("no source file given".into());
            }
            let mut sources = Vec::new();
            let mut failed = false;
            for f in &a.files {
                match cbom::scan_in(&read(f)?, &library(a, f)) {
                    Ok(found) => sources.push((f.clone(), found)),
                    Err(d) => failed |= report(f, &[d]),
                }
            }
            if failed {
                return Ok(true);
            }
            let json = cbom::cbom_json(&sources);
            match &a.out {
                Some(o) => std::fs::write(o, json).map_err(|e| format!("{}: {}", o, e))?,
                None => print!("{}", json),
            }
            Ok(false)
        }
        other => Err(format!("unknown command {}", other)),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("--help") | Some("-h") | Some("help") => {
            print!("{}", HELP);
            return ExitCode::SUCCESS;
        }
        Some("--version") | Some("-V") => {
            println!("cobneo {}", emit::VERSION);
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    let parsed = match parse_args(&args[1..]) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("cobneo: {}", e);
            return ExitCode::from(2);
        }
    };
    match run(&args[0], &parsed) {
        Ok(false) => ExitCode::SUCCESS,
        Ok(true) => ExitCode::from(1),
        Err(e) => {
            eprintln!("cobneo: {}", e);
            ExitCode::from(2)
        }
    }
}
