#![forbid(unsafe_code)]

use std::collections::HashSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Instant;

use clap::Parser;
use inkwell::{context::Context, memory_buffer::MemoryBuffer};
use mislead_llvm_adapter::inspect;
use serde_json::{json, Value};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Compare local LLVM artifacts. Measurements do not establish LLM effectiveness.
#[derive(Parser)]
struct Args {
    #[arg(long)]
    cli: PathBuf,
    #[arg(long)]
    llvm_bin: PathBuf,
    #[arg(long, default_value = "examples/demo.c")]
    source: PathBuf,
    #[arg(long)]
    output: PathBuf,
    #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u32).range(1..))]
    runs: u32,
}

fn run(command: &mut Command) -> Result<Output> {
    let output = command.output()?;
    if !output.status.success() {
        return Err(format!(
            "command {command:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(output)
}
fn timed(command: &mut Command) -> Result<f64> {
    let start = Instant::now();
    run(command)?;
    Ok(start.elapsed().as_secs_f64())
}
fn nm(bin: &Path, path: &Path, external: bool) -> Result<String> {
    let mut command = Command::new(bin.join("llvm-nm"));
    command.args(["--defined-only", "--format=posix"]);
    if external {
        command.arg("--extern-only");
    }
    Ok(String::from_utf8_lossy(&run(command.arg(path))?.stdout).into_owned())
}
fn posix_name(line: &str) -> Option<&str> {
    let mut text = line.trim_end();
    for _ in 0..3 {
        let (prefix, _) = text.rsplit_once(char::is_whitespace)?;
        text = prefix.trim_end();
    }
    (!text.is_empty()).then_some(text)
}
fn has_symbol(nm: &str, name: &str, macho: bool) -> bool {
    let external = format!("_{name}");
    let private = format!("l_{name}");
    nm.lines().filter_map(posix_name).any(|symbol| {
        if macho {
            symbol == external || symbol == private
        } else {
            symbol == name
        }
    })
}
fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|part| part == needle)
}
fn ir_names(path: &Path) -> Result<HashSet<Vec<u8>>> {
    let ctx = Context::create();
    let buf = MemoryBuffer::create_from_file(path).map_err(|e| e.to_string())?;
    let module = ctx.create_module_from_ir(buf).map_err(|e| e.to_string())?;
    let facts = inspect(&module);
    Ok(facts.occupied)
}
fn names(mapping: &Value, field: &str) -> Result<Vec<String>> {
    let symbols = mapping
        .get("symbols")
        .and_then(Value::as_array)
        .ok_or("mapping has no symbols array")?;
    symbols
        .iter()
        .filter(|s| field != "original" || s.get("kind").and_then(Value::as_str) != Some("decoy"))
        .map(|s| {
            s.get(field)
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| format!("mapping lacks {field}").into())
        })
        .collect()
}
fn actual_renames(
    mapping: &Value,
    ir_names: &HashSet<Vec<u8>>,
    eligible: &HashSet<String>,
) -> Result<usize> {
    let symbols = mapping
        .get("symbols")
        .and_then(Value::as_array)
        .ok_or("mapping has no symbols array")?;
    let mut count = 0;
    let mut seen = HashSet::new();
    let mut seen_targets = HashSet::new();
    for symbol in symbols {
        if symbol.get("kind").and_then(Value::as_str) == Some("decoy") {
            continue;
        }
        let original = symbol
            .get("original")
            .and_then(Value::as_str)
            .ok_or("mapping lacks original name")?;
        let renamed = symbol
            .get("obfuscated")
            .and_then(Value::as_str)
            .ok_or("mapping lacks obfuscated name")?;
        if eligible.contains(original)
            && original != renamed
            && !ir_names.contains(original.as_bytes())
            && ir_names.contains(renamed.as_bytes())
            && seen.insert(original)
            && seen_targets.insert(renamed)
        {
            count += 1;
        }
    }
    Ok(count)
}
fn execute(args: Args) -> Result<()> {
    let cli = fs::canonicalize(&args.cli)?;
    let bin = fs::canonicalize(&args.llvm_bin)?;
    let source = fs::canonicalize(&args.source)?;
    use mislead::files::Location;
    mislead::files::ensure_distinct(
        &[Location::File(&source), Location::File(&cli)],
        &[Location::File(&args.output)],
    )?;
    let dir = tempfile::tempdir()?;
    let d = dir.path();
    let mut records = Vec::new();
    let mut all_ok = true;
    for debug in [false, true] {
        let ir = d.join("input.ll");
        let mut frontend_cmd = Command::new(bin.join("clang"));
        frontend_cmd.args(["-O0", "-S", "-emit-llvm"]);
        if debug {
            frontend_cmd.arg("-g");
        }
        let frontend = timed(frontend_cmd.arg(&source).arg("-o").arg(&ir))?;
        let text = fs::read_to_string(&ir)?;
        let triple = text
            .lines()
            .find(|line| line.starts_with("target triple = "))
            .ok_or("IR is missing a target triple")?;
        let macho = triple.to_ascii_lowercase().contains("apple");
        let report = run(Command::new(&cli).arg("--input").arg(&ir).arg("--analyze"))?;
        let total = String::from_utf8_lossy(&report.stdout).lines().count();
        let candidates = d.join("candidates.json");
        run(Command::new(&cli)
            .arg("--input")
            .arg(&ir)
            .arg("--dry-run")
            .arg("--mapping")
            .arg(&candidates))?;
        let original: Value = serde_json::from_slice(&fs::read(&candidates)?)?;
        let original_names = names(&original, "original")?;
        let eligible: HashSet<_> = original_names.iter().cloned().collect();
        let mut baseline: Option<(std::process::ExitStatus, Vec<u8>, Vec<u8>)> = None;
        let mut abi = String::new();
        for variant in ["original", "random", "neutral", "adversarial", "stripped"] {
            let transformed = d.join(format!("{variant}.ll"));
            let mapping = d.join(format!("{variant}.json"));
            let mut rename_time = 0.0;
            let mut selected_names = original_names.clone();
            let mut applied_mapping = None;
            let current = if matches!(variant, "random" | "neutral" | "adversarial") {
                let mut command = Command::new(&cli);
                command
                    .arg("--input")
                    .arg(&ir)
                    .arg("--output")
                    .arg(&transformed)
                    .arg("--mapping")
                    .arg(&mapping)
                    .args(["--seed", "1337"]);
                match variant {
                    "random" => {
                        command.args(["--strategy", "random"]);
                    }
                    "neutral" => {
                        command.args(["--category", "neutral"]);
                    }
                    _ => {
                        command.args(["--category", "mixed"]);
                    }
                }
                rename_time = timed(&mut command)?;
                let data: Value = serde_json::from_slice(&fs::read(&mapping)?)?;
                selected_names = names(&data, "obfuscated")?;
                applied_mapping = Some(data);
                &transformed
            } else {
                &ir
            };
            let object = d.join(format!("{variant}.o"));
            let exe = d.join(format!("{variant}.bin"));
            let object_time = timed(
                Command::new(bin.join("clang"))
                    .arg("-c")
                    .arg(current)
                    .arg("-o")
                    .arg(&object),
            )?;
            let link_time = timed(
                Command::new(bin.join("clang"))
                    .arg(&object)
                    .arg("-o")
                    .arg(&exe),
            )?;
            if variant == "stripped" {
                run(Command::new(bin.join("llvm-strip")).arg("-s").arg(&exe))?;
            }
            let mut samples = Vec::new();
            let mut observations = Vec::new();
            for _ in 0..args.runs {
                let start = Instant::now();
                let output = Command::new(&exe).output()?;
                samples.push(start.elapsed().as_secs_f64());
                observations.push((output.status, output.stdout, output.stderr));
            }
            if baseline.is_none() {
                baseline = observations.first().cloned();
                abi = nm(&bin, &object, true)?;
            }
            let equivalent = observations
                .iter()
                .all(|value| Some(value) == baseline.as_ref());
            let abi_equal = nm(&bin, &object, true)? == abi;
            all_ok &= equivalent && abi_equal;
            let object_symbols = nm(&bin, &object, false)?;
            let exe_symbols = nm(&bin, &exe, false)?;
            let ir_names = ir_names(current)?;
            let object_bytes = fs::read(&object)?;
            let exe_bytes = fs::read(&exe)?;
            let visible_ir: Vec<_> = selected_names
                .iter()
                .filter(|n| ir_names.contains(n.as_bytes()))
                .cloned()
                .collect();
            let visible_object: Vec<_> = selected_names
                .iter()
                .filter(|n| has_symbol(&object_symbols, n, macho))
                .cloned()
                .collect();
            let visible_exe: Vec<_> = selected_names
                .iter()
                .filter(|n| has_symbol(&exe_symbols, n, macho))
                .cloned()
                .collect();
            let raw_object: Vec<_> = selected_names
                .iter()
                .filter(|n| contains_bytes(&object_bytes, n.as_bytes()))
                .cloned()
                .collect();
            let raw_exe: Vec<_> = selected_names
                .iter()
                .filter(|n| contains_bytes(&exe_bytes, n.as_bytes()))
                .cloned()
                .collect();
            let mut sorted = samples.clone();
            sorted.sort_by(f64::total_cmp);
            let median = if sorted.len() % 2 == 0 {
                (sorted[sorted.len() / 2 - 1] + sorted[sorted.len() / 2]) / 2.0
            } else {
                sorted[sorted.len() / 2]
            };
            let renamed = applied_mapping
                .as_ref()
                .map(|mapping| actual_renames(mapping, &ir_names, &eligible))
                .transpose()?
                .unwrap_or(0);
            let rate = if applied_mapping.is_some() && !eligible.is_empty() {
                Some(renamed as f64 / eligible.len() as f64)
            } else {
                None
            };
            records.push(json!({"variant":variant,"debug":debug,"binary_bytes":exe_bytes.len(),
                "frontend_seconds_single":frontend,"rename_seconds_single":rename_time,"object_seconds_single":object_time,"link_seconds_single":link_time,
                "runtime_seconds":{"samples":samples,"median":median},"equivalent_stdout_stderr_exit":equivalent,
                "object_external_symbols_equal_baseline":abi_equal,"eligible_renamed":renamed,"eligible_candidates":eligible.len(),"all_reported_symbols":total,
                "rename_success_rate":rate,"inspected_identifiers":selected_names,
                "object_symbol_table":object_symbols.lines().collect::<Vec<_>>(),"executable_symbol_table":exe_symbols.lines().collect::<Vec<_>>(),
                "identifier_visibility":{"ir":visible_ir,"object_symbols":visible_object,"executable_symbols":visible_exe,"object_raw_bytes":raw_object,"executable_raw_bytes":raw_exe}}));
        }
    }
    let result = json!({"schema_version":1,"source":source,"runs":args.runs,"records":records,"limitations":"Single program; compile timings are single observations; process startup may dominate runtime; symbol tables and raw bytes have different meanings. This is not evidence of LLM effectiveness."});
    let mut bytes = serde_json::to_vec_pretty(&result)?;
    bytes.push(b'\n');
    fs::write(&args.output, bytes)?;
    if !all_ok {
        return Err("equivalence or external symbol check failed; see output".into());
    }
    Ok(())
}
fn main() {
    if let Err(error) = execute(Args::parse()) {
        eprintln!("mislead-benchmark: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_complete_names_and_macho_prefix() {
        assert!(!has_symbol("_foobar t 0 0\n", "foo", true));
        assert!(has_symbol("_foo t 0 0\n", "foo", true));
        assert!(has_symbol("l_.str s 0 0\n", ".str", true));
        assert!(!has_symbol("l_.string s 0 0\n", ".str", true));
        assert!(has_symbol("foo t 0 0\n", "foo", false));
        assert!(has_symbol(
            "symbol with space t 0 0\n",
            "symbol with space",
            false
        ));
    }

    #[test]
    fn counts_only_observed_changed_eligible_symbols() {
        let mapping = json!({"symbols": [
            {"kind":"function","original":"a","obfuscated":"new_a"},
            {"kind":"function","original":"c","obfuscated":"new_a"},
            {"kind":"function","original":"b","obfuscated":"b"},
            {"kind":"function","original":"c","obfuscated":"missing"},
            {"kind":"decoy","original":null,"obfuscated":"decoy"},
            {"kind":"function","original":"a","obfuscated":"new_a"},
            {"kind":"function","original":"unplanned","obfuscated":"other"}
        ]});
        let names = [
            b"new_a".to_vec(),
            b"b".to_vec(),
            b"decoy".to_vec(),
            b"other".to_vec(),
        ]
        .into_iter()
        .collect();
        let eligible = ["a".to_owned(), "b".to_owned(), "c".to_owned()]
            .into_iter()
            .collect();
        assert_eq!(actual_renames(&mapping, &names, &eligible).unwrap(), 1);
    }
}
