#![forbid(unsafe_code)]

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use clap::Parser;
use inkwell::{context::Context, memory_buffer::MemoryBuffer};
use mislead::config::{Config, CATEGORIES};
use mislead::files::{ensure_distinct, is_stderr, is_stdout, Location};
use mislead::transform::{mapping, transform};

/// Rename eligible LLVM IR symbols with seeded, misleading identifiers.
#[derive(Parser)]
#[command(version)]
struct Args {
    /// LLVM IR or bitcode input, or - for standard input.
    #[arg(long)]
    input: Option<PathBuf>,
    /// Textual LLVM IR output, or - for standard output.
    #[arg(long)]
    output: Option<PathBuf>,
    /// YAML configuration file.
    #[arg(long)]
    config: Option<PathBuf>,
    #[arg(long)]
    mode: Option<String>,
    #[arg(long)]
    category: Option<String>,
    #[arg(long)]
    mixed_coverage: Option<String>,
    #[arg(long)]
    strategy: Option<String>,
    #[arg(long)]
    prefix: Option<String>,
    #[arg(long)]
    suffix: Option<String>,
    #[arg(long)]
    seed: Option<u64>,
    #[arg(long)]
    min_tokens: Option<u32>,
    #[arg(long)]
    max_tokens: Option<u32>,
    #[arg(long, num_args = 0..=1, default_missing_value = "true", require_equals = true)]
    aliases: Option<bool>,
    #[arg(long, num_args = 0..=1, default_missing_value = "true", require_equals = true)]
    contradictory: Option<bool>,
    /// Report planned names without writing LLVM IR.
    #[arg(long)]
    dry_run: bool,
    /// Report eligibility and reasons without renaming.
    #[arg(long)]
    analyze: bool,
    #[arg(long)]
    list_categories: bool,
    /// Write a JSON symbol mapping (contains sensitive original names).
    #[arg(long)]
    mapping: Option<PathBuf>,
}

fn read_input(path: &Path) -> Result<MemoryBuffer<'static>, String> {
    if path.as_os_str() == "-" {
        MemoryBuffer::create_from_stdin().map_err(|e| e.to_string())
    } else if path.to_str().is_some() {
        MemoryBuffer::create_from_file(path).map_err(|e| e.to_string())
    } else {
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        Ok(MemoryBuffer::create_from_memory_range_copy(&bytes, "input"))
    }
}
fn write_output(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if path.as_os_str() == "-" {
        io::stdout().lock().write_all(bytes)
    } else {
        fs::write(path, bytes)
    }
}
fn destination(path: &Path) -> Location<'_> {
    if path == Path::new("-") {
        Location::Stdout
    } else {
        Location::File(path)
    }
}

// Even an error diagnostic must not alter an input or corrupt an active output.
fn diagnostics_safe(args: &Args) -> bool {
    let mut protected = Vec::new();
    if let Some(input) = args.input.as_deref() {
        protected.push(if input == Path::new("-") {
            Location::Stdin
        } else {
            Location::File(input)
        });
    }
    if let Some(path) = args.config.as_deref() {
        protected.push(Location::File(path));
    }
    if let Some(path) = args.mapping.as_deref() {
        protected.push(destination(path));
    }
    if !(args.dry_run || args.analyze) {
        if let Some(path) = args.output.as_deref() {
            protected.push(destination(path));
        }
    }
    protected
        .into_iter()
        .all(|location| matches!(is_stderr(location), Ok(false)))
}

fn run(args: Args) -> Result<(), Box<dyn std::error::Error>> {
    if args.list_categories {
        for category in CATEGORIES {
            println!("{category}");
        }
        return Ok(());
    }
    let input = args.input.as_deref().ok_or("--input is required")?;
    if !(args.dry_run || args.analyze) && args.output.is_none() {
        return Err("--output is required unless using --dry-run or --analyze".into());
    }
    let mut inputs = vec![if input == Path::new("-") {
        Location::Stdin
    } else {
        Location::File(input)
    }];
    if let Some(path) = &args.config {
        inputs.push(Location::File(path));
    }
    let mut outputs = Vec::new();
    if !(args.dry_run || args.analyze) {
        outputs.push(destination(args.output.as_deref().ok_or("missing output")?));
    }
    if let Some(path) = &args.mapping {
        outputs.push(destination(path));
    }
    let report_destination = if args.dry_run || args.analyze {
        let mapping_uses_stdout = args
            .mapping
            .as_deref()
            .map(destination)
            .map(is_stdout)
            .transpose()?
            .unwrap_or(false);
        Some(if mapping_uses_stdout {
            Location::Stderr
        } else {
            Location::Stdout
        })
    } else {
        None
    };
    if let Some(report) = report_destination {
        outputs.push(report);
    }
    ensure_distinct(&inputs, &outputs)?;
    let mut c = if let Some(path) = &args.config {
        Config::from_yaml(&fs::read_to_string(path)?)?
    } else {
        Config::default()
    };
    if let Some(v) = args.mode {
        c.mode = v;
    }
    if let Some(v) = args.category {
        c.naming.category = v;
    }
    if let Some(v) = args.mixed_coverage {
        c.naming.mixed_coverage = v;
    }
    if let Some(v) = args.strategy {
        c.naming.strategy = v;
    }
    if let Some(v) = args.prefix {
        c.naming.prefix = v;
    }
    if let Some(v) = args.suffix {
        c.naming.suffix = v;
    }
    if let Some(v) = args.seed {
        c.seed = v;
    }
    if let Some(v) = args.min_tokens {
        c.naming.min_tokens = v;
    }
    if let Some(v) = args.max_tokens {
        c.naming.max_tokens = Some(v);
    }
    if let Some(v) = args.aliases {
        c.symbols.aliases = v;
    }
    if let Some(v) = args.contradictory {
        c.naming.contradictory = v;
    }
    c.validate()?;
    let ctx = Context::create();
    let buffer = read_input(input).map_err(|e| format!("input: {e}"))?;
    let module = ctx
        .create_module_from_ir(buffer)
        .map_err(|e| format!("invalid LLVM IR: {e}"))?;
    module
        .verify()
        .map_err(|e| format!("invalid input module: {e}"))?;
    let analysis_only = args.analyze && !args.dry_run;
    let result = transform(&module, &c, args.dry_run || args.analyze, analysis_only)?;
    if args.dry_run || args.analyze {
        let mut stdout = io::stdout().lock();
        let mut stderr = io::stderr().lock();
        let report: &mut dyn Write = if matches!(report_destination, Some(Location::Stderr)) {
            &mut stderr
        } else {
            &mut stdout
        };
        for e in &result.entries {
            let original = String::from_utf8_lossy(&e.original);
            if e.kind == mislead::transform::Kind::Decoy {
                writeln!(
                    report,
                    "decoy: planned -> {}",
                    e.renamed.as_deref().unwrap_or("")
                )?;
            } else if let Some(reason) = e.reason {
                writeln!(report, "{} {original}: skipped ({reason})", e.kind.as_str())?;
            } else if args.dry_run {
                writeln!(
                    report,
                    "{} {original}: eligible -> {}",
                    e.kind.as_str(),
                    e.renamed.as_deref().unwrap_or("")
                )?;
            } else {
                writeln!(report, "{} {original}: eligible", e.kind.as_str())?;
            }
        }
    }
    module
        .verify()
        .map_err(|e| format!("invalid output module: {e}"))?;
    if let Some(path) = &args.mapping {
        let planned = if analysis_only {
            Some(transform(&module, &c, true, false)?)
        } else {
            None
        };
        let data = mapping(&c, planned.as_ref().unwrap_or(&result))?;
        let mut bytes = serde_json::to_vec_pretty(&data)?;
        bytes.push(b'\n');
        write_output(path, &bytes)?;
    }
    if !(args.dry_run || args.analyze) {
        let ir = module.print_to_string();
        write_output(
            args.output.as_deref().ok_or("missing output")?,
            ir.to_bytes(),
        )?;
    }
    Ok(())
}
fn main() {
    let args = Args::parse();
    let diagnostics_safe = diagnostics_safe(&args);
    if let Err(error) = run(args) {
        if diagnostics_safe {
            eprintln!("mislead: {error}");
        }
        std::process::exit(1);
    }
}
