//! The `lemma` command-line tool (BLUEPRINT §1.6). Commands are wired up as the engine lands;
//! for now every command except `--version`/`--help` reports that it is not implemented.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(
    name = "lemma",
    version,
    about = "Lemma math notebook — command-line tools (pre-alpha)",
    long_about = "Headless access to Lemma notebooks: check and evaluate calc sheets, run what-if \
                  studies, export to PDF/DOCX/LaTeX, and serve notebooks to AI clients over MCP."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
enum ExportFormat {
    Pdf,
    Docx,
    Tex,
    Md,
    Html,
}

#[derive(Subcommand)]
enum Command {
    /// Parse, dimension-check and evaluate a notebook; exits non-zero on errors
    Check { file: PathBuf },
    /// Print every result (value, unit, diagnostics)
    Eval {
        file: PathBuf,
        /// Machine-readable output
        #[arg(long)]
        json: bool,
    },
    /// Override inputs, e.g. `L="3.0 m"`, and optionally re-evaluate
    Set {
        file: PathBuf,
        /// Assignments of the form NAME=VALUE
        #[arg(required = true)]
        assignments: Vec<String>,
        #[arg(long)]
        eval: bool,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Parameter study, e.g. `--param L=2m..4m:0.5m --out δ_max`
    Sweep {
        file: PathBuf,
        #[arg(long)]
        param: String,
        #[arg(long)]
        out: Vec<String>,
        #[arg(long)]
        csv: bool,
    },
    /// Export to PDF, DOCX, LaTeX, Markdown or HTML
    Export {
        file: PathBuf,
        #[arg(long = "to", value_enum)]
        format: ExportFormat,
        /// as-shown | calc-report | student | clean
        #[arg(long)]
        profile: Option<String>,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Quick unit-aware calculation, e.g. `lemma calc "12 psi to kPa"`
    Calc { expression: String },
    /// Convert between `.lemma` and the `.lemma.md` text form
    Convert {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Semantic diff: changed definitions and changed results
    Diff { a: PathBuf, b: PathBuf },
    /// Start the MCP server (stdio)
    Mcp {
        /// Expose no write tools
        #[arg(long)]
        read_only: bool,
        /// Folders the server may read and write (repeatable)
        #[arg(long = "root")]
        roots: Vec<PathBuf>,
        /// Attach to the running desktop app instead of working on files
        #[arg(long)]
        attach: bool,
    },
}

impl Command {
    fn name(&self) -> &'static str {
        match self {
            Command::Check { .. } => "check",
            Command::Eval { .. } => "eval",
            Command::Set { .. } => "set",
            Command::Sweep { .. } => "sweep",
            Command::Export { .. } => "export",
            Command::Calc { .. } => "calc",
            Command::Convert { .. } => "convert",
            Command::Diff { .. } => "diff",
            Command::Mcp { .. } => "mcp",
        }
    }
}

fn is_number_like(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_digit())
        && s.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-' | '−'))
}

fn is_unit_char(c: char) -> bool {
    c.is_alphabetic() || c.is_ascii_digit() || "°Δ·*/^()⁻⁰¹²³⁴⁵⁶⁷⁸⁹_ ".contains(c)
}

/// Turns the convenience form `12 psi` (or `12psi`) into `12[psi]`. Anything else is passed
/// through unchanged, so full expressions like `12[psi]·2` still work.
fn bracket_units(s: &str) -> String {
    let s = s.trim();
    if s.contains('[') {
        return s.to_string();
    }
    let split = s
        .find(char::is_whitespace)
        .or_else(|| s.find(|c: char| c.is_alphabetic() || c == '°'));
    if let Some(i) = split {
        let (num, rest) = s.split_at(i);
        let rest = rest.trim();
        if !rest.is_empty() && is_number_like(num) && rest.chars().all(is_unit_char) {
            return format!("{num}[{rest}]");
        }
    }
    s.to_string()
}

/// `lemma calc "12 psi to kPa"`: evaluates one expression, optionally converting the result.
fn calc(expression: &str) -> ExitCode {
    let (lhs, unit) = match expression.rsplit_once(" to ") {
        Some((l, u)) => (l, Some(u.trim())),
        None => (expression, None),
    };
    let region = format!("{}=", bracket_units(lhs));
    let settings = lemma_core::Settings::default();
    let results = lemma_core::evaluate_regions(&[region], unit, &settings);
    let r = &results[0];
    for m in &r.messages {
        eprintln!("{m}");
    }
    match &r.display {
        Some(text) if !r.diagnostics.iter().any(|c| c.starts_with("E-")) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        _ => ExitCode::from(1),
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match &cli.command {
        Command::Calc { expression } => calc(expression),
        other => {
            eprintln!(
                "lemma {}: not implemented yet (engine {}, pre-alpha). See docs/BLUEPRINT.md §1.6.",
                other.name(),
                lemma_core::ENGINE_VERSION
            );
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn convenience_units() {
        assert_eq!(bracket_units("12 psi"), "12[psi]");
        assert_eq!(bracket_units("12psi"), "12[psi]");
        assert_eq!(bracket_units("9.81 m/s²"), "9.81[m/s²]");
        assert_eq!(bracket_units("12[psi]·2"), "12[psi]·2");
        assert_eq!(bracket_units("2+3"), "2+3");
        assert_eq!(bracket_units("sin(30°)"), "sin(30°)");
    }

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_representative_commands() {
        let cases: &[&[&str]] = &[
            &["lemma", "check", "beam.lemma"],
            &["lemma", "set", "beam.lemma", "L=3.0 m", "--eval"],
            &[
                "lemma",
                "export",
                "beam.lemma",
                "--to",
                "pdf",
                "--profile",
                "calc-report",
            ],
            &["lemma", "mcp", "--read-only", "--root", "calcs"],
        ];
        for args in cases {
            assert!(
                Cli::try_parse_from(*args).is_ok(),
                "failed to parse {args:?}"
            );
        }
    }
}
