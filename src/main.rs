// SPDX-License-Identifier: AGPL-3.0-only
//! cobneo: the COBOL Neo command line.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cobol_neo::diag::{Diag, Level, Sev};
use cobol_neo::{build, cbom, check_source, emit, interp};

const HELP: &str = "\
cobneo: COBOL Neo, a superset of COBOL that compiles to plain COBOL

usage:
  cobneo check FILE [--level LEVEL]
      Run the checks and report. Nothing is written.
  cobneo build FILE [-o OUT.cob] [--map OUT.map.json] [--level LEVEL]
      Translate to plain COBOL, with a source map. By default the output is
      FILE with the extension .cob, and the map is the output plus .map.json.
  cobneo run FILE [--level LEVEL]
      Run the program in the reference interpreter.
  cobneo cbom FILE... [-o BOM.json]
      List calls to ICSF cryptographic services as a bill of materials in the
      layout of CycloneDX 1.6 (not yet validated against its schema).
  cobneo --version | --help

LEVEL is one of:
  warn        every finding is a warning (the default)
  strict-new  findings are errors in a program marked NEO, warnings elsewhere
  strict      every finding is an error

exit status: 0 done, 1 errors were reported, 2 the command could not be run
";

struct Args {
    files: Vec<String>,
    out: Option<String>,
    map: Option<String>,
    level: Level,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        files: Vec::new(),
        out: None,
        map: None,
        level: Level::Warn,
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
            "--level" => {
                let v = value("--level")?;
                a.level = Level::parse(&v)
                    .ok_or_else(|| format!("--level {}: use warn, strict-new or strict", v))?;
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
            match check_source(&read(file)?, a.level) {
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
            match build(&read(file)?, file, a.level) {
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
            let file = one_file(a)?;
            match build(&read(file)?, file, a.level) {
                Ok(b) => {
                    report(file, &b.diags);
                    let dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
                    let r = interp::run(&b.lowered, &dir);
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
                match cbom::scan(&read(f)?) {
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
