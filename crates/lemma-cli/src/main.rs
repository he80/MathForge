//! The `lemma` command-line tool (BLUEPRINT §1.6). Working today: `calc`, `eval` and `check`
//! (on `.lemma` files); the other commands report that they are not implemented yet.

mod notebook;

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

/// `lemma calc "12 psi to kPa"`: evaluates one expression with the same conveniences as the
/// playground sheet (`12 psi`, `… to kPa`, `x = …`).
fn calc(expression: &str) -> ExitCode {
    let settings = lemma_core::Settings::default();
    let lines = lemma_core::evaluate_sheet(expression.trim(), &settings);
    let Some(line) = lines.first() else {
        eprintln!("nothing to calculate");
        return ExitCode::from(1);
    };
    let r = &line.result;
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

fn open(path: &std::path::Path) -> Result<lemma_format::Notebook, ExitCode> {
    let bytes = std::fs::read(path).map_err(|e| {
        eprintln!("cannot read {}: {e}", path.display());
        ExitCode::from(2)
    })?;
    lemma_format::read(&bytes).map_err(|e| {
        eprintln!("{}: {e}", path.display());
        ExitCode::from(2)
    })
}

/// `lemma eval file.lemma [--json]`: prints every result.
fn eval_file(path: &std::path::Path, as_json: bool) -> ExitCode {
    let nb = match open(path) {
        Ok(nb) => nb,
        Err(code) => return code,
    };
    let boxes = notebook::evaluate(&nb);
    if as_json {
        println!("{:#}", notebook::report_json(&boxes));
    } else {
        print!("{}", notebook::report(&boxes, false));
    }
    ExitCode::SUCCESS
}

/// `lemma check file.lemma`: lists lines with errors; exit code 1 if there are any.
fn check_file(path: &std::path::Path) -> ExitCode {
    let nb = match open(path) {
        Ok(nb) => nb,
        Err(code) => return code,
    };
    let boxes = notebook::evaluate(&nb);
    let errors = notebook::error_count(&boxes);
    if errors == 0 {
        println!("{}: no errors", path.display());
        ExitCode::SUCCESS
    } else {
        print!("{}", notebook::report(&boxes, true));
        println!("{}: {errors} line(s) with errors", path.display());
        ExitCode::from(1)
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match &cli.command {
        Command::Calc { expression } => calc(expression),
        Command::Eval { file, json } => eval_file(file, *json),
        Command::Check { file } => check_file(file),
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
