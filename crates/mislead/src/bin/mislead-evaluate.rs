#![forbid(unsafe_code)]

use std::fs;
use std::path::PathBuf;

use clap::Parser;

/// Summarize offline classification results without contacting a model.
#[derive(Parser)]
struct Args {
    /// Input JSON with schema_version 1 and a results array.
    input: PathBuf,
    /// Destination for the results and summary.
    #[arg(long)]
    output: PathBuf,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    use mislead::files::Location;
    mislead::files::ensure_distinct(
        &[Location::File(&args.input)],
        &[Location::File(&args.output)],
    )?;
    let input = serde_json::from_slice(&fs::read(&args.input)?)?;
    let result = mislead::evaluation::summarize(input)?;
    let mut bytes = serde_json::to_vec_pretty(&result)?;
    bytes.push(b'\n');
    fs::write(args.output, bytes)?;
    Ok(())
}
