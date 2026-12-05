// SPDX-License-Identifier: AGPL-3.0-only
//! COBOL Neo: a superset of COBOL. It reads existing COBOL as it is, checks
//! what COBOL lets through, and writes plain COBOL.

pub mod ast;
pub mod cbom;
pub mod check;
pub mod copy;
pub mod diag;
pub mod edit;
pub mod emit;
pub mod interp;
pub mod lexer;
pub mod lower;
pub mod num;
pub mod parser;
pub mod reserved;

use diag::{Diag, Level, Options, Sev};

/// A source that was read and checked.
pub struct Checked {
    pub program: ast::Program,
    pub analysis: check::Analysis,
}

/// What a translation produced.
pub struct Built {
    /// The program with every Neo construct turned into COBOL.
    pub lowered: ast::Program,
    pub output: emit::Output,
    /// Warnings and notes. No errors: with an error nothing is built.
    pub diags: Vec<Diag>,
}

/// Read a source and run the eight checks at a level of strictness. A source
/// that cannot be read (a syntax error, a construct outside the supported
/// range) gives that one error.
pub fn check_source(src: &str, level: Level) -> Result<Checked, Diag> {
    check_source_with(src, &Options::new(level))
}

pub fn check_source_with(src: &str, options: &Options) -> Result<Checked, Diag> {
    check_source_in(src, &copy::NoLibrary, options)
}

/// The stack a source is read, checked and translated on: room for
/// statements nested as deep as the reader takes them
/// (`parser::NEST_LIMIT`), whatever stack the caller has left.
const STACK: usize = 512 * 1024 * 1024;

/// Run on a stack of that size; on the caller's if there is no room for
/// one.
fn on_a_deep_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    let mut work = Some(work);
    let done = std::thread::scope(|s| {
        match std::thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(s, || {
                let work = work.take().expect("not yet run");
                work()
            }) {
            Ok(h) => match h.join() {
                Ok(v) => Some(v),
                Err(panic) => std::panic::resume_unwind(panic),
            },
            Err(_) => None,
        }
    });
    match done {
        Some(v) => v,
        None => (work.take().expect("not yet run"))(),
    }
}

/// The same, with the copybooks that COPY names found in a library.
pub fn check_source_in(
    src: &str,
    library: &dyn copy::Library,
    options: &Options,
) -> Result<Checked, Diag> {
    on_a_deep_stack(|| check_here(src, library, options))
}

fn check_here(src: &str, library: &dyn copy::Library, options: &Options) -> Result<Checked, Diag> {
    let program = parser::parse_in(src, library)?;
    let analysis = check::check_with(&program, options);
    Ok(Checked { program, analysis })
}

/// Translate a source to plain COBOL. With any error, the errors and
/// everything else reported come back and nothing is built.
pub fn build(src: &str, source_name: &str, level: Level) -> Result<Built, Vec<Diag>> {
    build_with(src, source_name, &Options::new(level))
}

pub fn build_with(src: &str, source_name: &str, options: &Options) -> Result<Built, Vec<Diag>> {
    build_in(src, source_name, &copy::NoLibrary, options)
}

/// The same, with the copybooks that COPY names found in a library.
pub fn build_in(
    src: &str,
    source_name: &str,
    library: &dyn copy::Library,
    options: &Options,
) -> Result<Built, Vec<Diag>> {
    // One stack for the reading, the checks and the translation.
    on_a_deep_stack(|| {
        let checked = check_here(src, library, options).map_err(|d| vec![d])?;
        if checked.analysis.diags.iter().any(|d| d.sev == Sev::Error) {
            return Err(checked.analysis.diags);
        }
        let lowered = lower::lower_with(&checked.program, &checked.analysis, options.keep_gnucobol);
        let output = emit::emit(&lowered, source_name);
        Ok(Built {
            lowered,
            output,
            diags: checked.analysis.diags,
        })
    })
}
