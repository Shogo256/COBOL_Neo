// SPDX-License-Identifier: AGPL-3.0-only
//! Diagnostics, and the three levels of strictness.

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sev {
    /// Something COBOL Neo did for you (an inserted check). Never an error.
    Note,
    Warning,
    Error,
}

/// How strictly the eight checks are applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Every finding is a warning; translation goes on.
    Warn,
    /// Findings are errors in a program marked NEO, warnings elsewhere.
    StrictNew,
    /// Every finding is an error.
    Strict,
}

impl Level {
    pub fn parse(s: &str) -> Option<Level> {
        match s {
            "warn" => Some(Level::Warn),
            "strict-new" => Some(Level::StrictNew),
            "strict" => Some(Level::Strict),
            _ => None,
        }
    }

    /// The severity of a finding of one of the eight checks.
    pub fn finding(self, program_is_neo: bool) -> Sev {
        match self {
            Level::Warn => Sev::Warning,
            Level::StrictNew => {
                if program_is_neo {
                    Sev::Error
                } else {
                    Sev::Warning
                }
            }
            Level::Strict => Sev::Error,
        }
    }
}

/// What a translation is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub level: Level,
    /// Leave ROUNDED on ADD and SUBTRACT into COMP-3 as it is written, so
    /// that the COBOL does under GnuCOBOL 3.2 what the original does there
    /// (which is not to round). Off, the rounding mode is written out.
    pub keep_gnucobol: bool,
}

impl Options {
    pub fn new(level: Level) -> Options {
        Options {
            level,
            keep_gnucobol: false,
        }
    }
}

/// A note on where GnuCOBOL does not do what COBOL says. Never an error.
pub const GNUCOBOL: &str = "NEO-GNUCOBOL";

/// The eight checks, and the two kinds of refusal that are always errors.
pub const SYNTAX: &str = "NEO-SYNTAX";
pub const UNSUPPORTED: &str = "NEO-UNSUPPORTED";
pub const CHECKS: [(&str, &str); 8] = [
    ("NEO1", "silent truncation"),
    ("NEO2", "control flow"),
    ("NEO3", "unvalidated input"),
    ("NEO4", "discriminated REDEFINES"),
    ("NEO5", "uninitialised read"),
    ("NEO6", "unchecked FILE STATUS"),
    ("NEO7", "subscript range"),
    ("NEO8", "mismatched MOVE"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diag {
    pub line: u32,
    pub sev: Sev,
    /// NEO1..NEO8, NEO-SYNTAX or NEO-UNSUPPORTED.
    pub code: &'static str,
    /// Why this is reported.
    pub msg: String,
    /// How to put it right. Empty when there is nothing to suggest.
    pub fix: String,
    /// The copybook the line is in. None: the line is in the source itself.
    pub file: Option<String>,
    /// For a line in a copybook, the line of the source whose COPY brought
    /// the copybook in.
    pub copied_at: Option<u32>,
}

impl Diag {
    pub fn syntax(line: u32, msg: impl Into<String>) -> Diag {
        Diag {
            line,
            sev: Sev::Error,
            code: SYNTAX,
            msg: msg.into(),
            fix: String::new(),
            file: None,
            copied_at: None,
        }
    }

    pub fn unsupported(line: u32, what: impl Into<String>) -> Diag {
        Diag {
            line,
            sev: Sev::Error,
            code: UNSUPPORTED,
            msg: format!(
                "unsupported in COBOL Neo {}.{}: {}",
                env!("CARGO_PKG_VERSION_MAJOR"),
                env!("CARGO_PKG_VERSION_MINOR"),
                what.into()
            ),
            fix: String::new(),
            file: None,
            copied_at: None,
        }
    }

    /// The number of the check (1 to 8), or 0.
    pub fn check(&self) -> u8 {
        CHECKS
            .iter()
            .position(|(c, _)| *c == self.code)
            .map(|p| p as u8 + 1)
            .unwrap_or(0)
    }

    pub fn render(&self, file: &str) -> String {
        let sev = match self.sev {
            Sev::Note => "note",
            Sev::Warning => "warning",
            Sev::Error => "error",
        };
        let mut s = format!(
            "{}:{}: {}[{}]: {}",
            self.file.as_deref().unwrap_or(file),
            self.line,
            sev,
            self.code,
            self.msg
        );
        if let (Some(_), Some(at)) = (&self.file, self.copied_at) {
            s.push_str(&format!("\n    copied by {}:{}", file, at));
        }
        if !self.fix.is_empty() {
            s.push_str(&format!("\n    fix: {}", self.fix));
        }
        s
    }
}

impl fmt::Display for Diag {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self.render("<source>"))
    }
}
