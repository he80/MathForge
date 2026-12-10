//! The `lemma` command-line tool (BLUEPRINT §1.6): `check`, `eval`, `set`, `sweep`, `export`,
//! `calc`, `sym`, `convert`, `diff` and `mcp`. Notebooks can be `.lemma` files or the `.lemma.md`
//! text form.

mod notebook;
mod tools;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(
    name = "lemma",
    version,
    about = "MathForge math notebook — command-line tools (pre-alpha)",
    long_about = "Headless access to MathForge notebooks: check and evaluate calc sheets, run what-if \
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

/// A symbolic operation (`lemma sym`).
#[derive(Clone, Copy, ValueEnum)]
enum SymOp {
    Simplify,
    Expand,
    Factor,
    Diff,
    Integrate,
    Solve,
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
    /// Export to PDF, Word, LaTeX, Markdown or HTML
    Export {
        file: PathBuf,
        #[arg(long = "to", value_enum)]
        format: ExportFormat,
        /// as-shown | calc-report (substitution lines) | clean (results only)
        #[arg(long)]
        profile: Option<String>,
        /// Output file (default: next to the input; `-` prints to the terminal)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Quick unit-aware calculation, e.g. `lemma calc "12 psi to kPa"`
    Calc { expression: String },
    /// Symbolic algebra through SymPy, e.g. `lemma sym diff "x²·sin(x)"`; each result is
    /// checked numerically before it is printed. Needs Python with SymPy (`LEMMA_PYTHON`)
    Sym {
        #[arg(value_enum)]
        op: SymOp,
        /// A formula without units; for solve, an equation `a = b` (or `a`, meaning `a = 0`)
        expression: String,
        /// The variable (diff, integrate, solve); by default the only name in the expression
        #[arg(long)]
        var: Option<String>,
    },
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
        /// Work on the page open in the app: prints an address to paste into File ▾ Connect AI
        /// client…; the page is the notebook `live.lemma`
        #[arg(long)]
        attach: bool,
        /// The port for --attach (default: any free port)
        #[arg(long, default_value_t = 0, requires = "attach")]
        port: u16,
    },
}

/// `lemma sym diff "x²·sin(x)"`: a symbolic operation, checked numerically (lemma-symbolic).
fn sym(op: SymOp, expression: &str, var: Option<&str>) -> ExitCode {
    use lemma_symbolic::Op;
    let op = match op {
        SymOp::Simplify => Op::Simplify,
        SymOp::Expand => Op::Expand,
        SymOp::Factor => Op::Factor,
        SymOp::Diff => Op::Diff,
        SymOp::Integrate => Op::Integrate,
        SymOp::Solve => Op::Solve,
    };
    let e = match lemma_symbolic::parse(expression) {
        Ok(e) => e,
        Err(d) => {
            eprintln!("{d}");
            return ExitCode::from(1);
        }
    };
    let var = var
        .map(str::to_string)
        .or_else(|| lemma_symbolic::default_var(&e));
    if op.needs_var() && var.is_none() {
        eprintln!("`{}` needs a variable: add --var NAME", op.name());
        return ExitCode::from(2);
    }
    let answer = lemma_symbolic::Sympy::start()
        .and_then(|mut s| lemma_symbolic::run(&mut s, op, &e, var.as_deref()));
    match answer {
        Ok(a) => {
            match (op, var.as_deref()) {
                (Op::Solve, _) if a.results.is_empty() => println!("no real solution"),
                (Op::Solve, Some(v)) => {
                    for r in &a.results {
                        println!("{v} = {}", lemma_symbolic::text(r));
                    }
                }
                _ => println!("{}", lemma_symbolic::text(&a.results[0])),
            }
            if a.checked > 0 && !a.results.is_empty() {
                eprintln!("checked numerically at {} sample points", a.checked);
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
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
        Some(text) if !r.has_error() => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        _ => ExitCode::from(1),
    }
}

fn open(path: &std::path::Path) -> Result<lemma_format::Notebook, ExitCode> {
    tools::read(path).map_err(|e| {
        eprintln!("{e}");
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

/// `lemma export file.lemma --to pdf|docx|tex|md|html [-o out]`: writes the page as a document.
fn export_file(
    path: &std::path::Path,
    format: ExportFormat,
    profile: Option<&str>,
    output: Option<&std::path::Path>,
) -> ExitCode {
    let ext = match format {
        ExportFormat::Tex => "tex",
        ExportFormat::Md => "md",
        ExportFormat::Html => "html",
        ExportFormat::Docx => "docx",
        ExportFormat::Pdf => "pdf",
    };
    let extra: Vec<(String, String)> = match profile.unwrap_or("as-shown") {
        "as-shown" => vec![],
        "calc-report" | "student" => vec![("showWorking".into(), "true".into())],
        "clean" => vec![("showWorking".into(), "false".into())],
        p => {
            eprintln!("lemma export: unknown profile `{p}` (as-shown, calc-report, clean)");
            return ExitCode::from(2);
        }
    };
    let nb = match open(path) {
        Ok(nb) => nb,
        Err(code) => return code,
    };
    let doc = lemma_export::document_with(&nb, &extra);
    let engine = lemma_core::ENGINE_VERSION;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let bytes = match format {
        ExportFormat::Tex => lemma_export::latex::write(&doc, &name, engine).into_bytes(),
        ExportFormat::Md => lemma_export::markdown::write(&doc, engine).into_bytes(),
        ExportFormat::Docx => lemma_export::docx::write(&doc, &name, engine),
        ExportFormat::Pdf => lemma_export::pdf::write(&doc, engine),
        ExportFormat::Html => lemma_export::html::write(&doc, engine).into_bytes(),
    };
    // `beam.lemma` and `beam.lemma.md` both export to `beam.md`, never over the notebook.
    let out = output.map_or_else(
        || {
            let file = path
                .file_name()
                .and_then(|f| f.to_str())
                .unwrap_or("notebook");
            let base = file
                .strip_suffix(".lemma.md")
                .or_else(|| file.strip_suffix(".lemma"))
                .unwrap_or(file);
            path.with_file_name(format!("{base}.{ext}"))
        },
        std::path::Path::to_path_buf,
    );
    let same = |a: &std::path::Path, b: &std::path::Path| match (a.canonicalize(), b.canonicalize())
    {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    };
    if same(&out, path) {
        eprintln!(
            "lemma export: {} is the notebook itself; give another file name with -o",
            out.display()
        );
        return ExitCode::from(2);
    }
    if out.as_os_str() == "-" {
        if matches!(format, ExportFormat::Docx | ExportFormat::Pdf) {
            eprintln!("lemma export: a .{ext} file is binary; give a file name with -o");
            return ExitCode::from(2);
        }
        use std::io::Write as _;
        let _ = std::io::stdout().write_all(&bytes);
        return ExitCode::SUCCESS;
    }
    if let Err(e) = std::fs::write(&out, bytes) {
        eprintln!("cannot write {}: {e}", out.display());
        return ExitCode::from(1);
    }
    let errors = notebook::error_count(&notebook::evaluate(&nb));
    println!("wrote {}", out.display());
    if errors > 0 {
        eprintln!("note: {errors} line(s) have errors; they are marked in the export");
    }
    ExitCode::SUCCESS
}

/// `lemma mcp [--read-only] [--root DIR]… [--attach [--port N]]`: the MCP server on
/// stdin/stdout; attached, it works on the page open in the app.
fn mcp(read_only: bool, roots: &[PathBuf], attach: bool, port: u16) -> ExitCode {
    let config = lemma_mcp::Config {
        roots: roots.to_vec(),
        read_only,
    };
    let stdin = std::io::stdin();
    let served = if attach {
        let link = match lemma_mcp::attach::Link::listen(port) {
            Ok(link) => link,
            Err(e) => {
                eprintln!("lemma mcp --attach: cannot listen on 127.0.0.1:{port}: {e}");
                return ExitCode::from(1);
            }
        };
        eprintln!(
            "MathForge: in the app, choose File ▾ Connect AI client… and paste\n  {}",
            link.url()
        );
        lemma_mcp::serve_attached(config, link, stdin.lock(), std::io::stdout())
    } else {
        lemma_mcp::serve(config, stdin.lock(), std::io::stdout())
    };
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lemma mcp: {e}");
            ExitCode::from(1)
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    // Symbolic lines (`expand((x + 1)²) ->`) are answered by SymPy, started when one appears.
    lemma_export::set_symbolic(lemma_symbolic::answer_shared);
    match &cli.command {
        Command::Calc { expression } => calc(expression),
        Command::Eval { file, json } => eval_file(file, *json),
        Command::Check { file } => check_file(file),
        Command::Export {
            file,
            format,
            profile,
            output,
        } => export_file(file, *format, profile.as_deref(), output.as_deref()),
        Command::Mcp {
            read_only,
            roots,
            attach,
            port,
        } => mcp(*read_only, roots, *attach, *port),
        Command::Set {
            file,
            assignments,
            eval,
            output,
        } => tools::set(file, assignments, *eval, output.as_deref()),
        Command::Sweep {
            file,
            param,
            out,
            csv,
        } => tools::sweep(file, param, out, *csv),
        Command::Sym {
            op,
            expression,
            var,
        } => sym(*op, expression, var.as_deref()),
        Command::Convert { input, output } => tools::convert(input, output),
        Command::Diff { a, b } => tools::diff(a, b),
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
