use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;
use tempfile::TempDir;

fn cli() -> &'static str {
    env!("CARGO_BIN_EXE_mislead")
}
fn benchmark() -> &'static str {
    env!("CARGO_BIN_EXE_mislead-benchmark")
}
fn evaluate() -> &'static str {
    env!("CARGO_BIN_EXE_mislead-evaluate")
}
fn llvm_bin() -> PathBuf {
    if let Some(path) = std::env::var_os("LLVM_SYS_231_PREFIX") {
        return PathBuf::from(path).join("bin");
    }
    let path = PathBuf::from("/usr/lib/llvm-23/bin");
    if path.join("llvm-config").exists() {
        return path;
    }
    panic!("set LLVM_SYS_231_PREFIX to the LLVM 23 installation")
}
fn plugin() -> PathBuf {
    if let Some(path) = std::env::var_os("MISLEAD_PLUGIN") {
        return path.into();
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .map(|path| {
            if path.is_absolute() {
                path
            } else {
                root.join(path)
            }
        })
        .unwrap_or_else(|| root.join("target"));
    target.join("debug").join(format!(
        "{}mislead_llvm_plugin{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_SUFFIX
    ))
}
fn run(command: &mut Command) -> Output {
    let out = command
        .output()
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
    assert!(
        out.status.success(),
        "{command:?}: status {}\nstdout: {}\nstderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out
}
fn fail(command: &mut Command) -> Output {
    let out = command
        .output()
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
    assert!(!out.status.success(), "{command:?} unexpectedly succeeded");
    out
}
fn write(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
}
fn invoke(input: &Path, output: &Path) -> Command {
    let mut command = Command::new(cli());
    command
        .arg("--input")
        .arg(input)
        .arg("--output")
        .arg(output);
    command
}
fn create_ir(dir: &Path, source: &Path, driver: &str, options: &[&str], name: &str) -> PathBuf {
    let path = dir.join(name);
    let mut command = Command::new(llvm_bin().join(driver));
    command
        .args(options)
        .args(["-S", "-emit-llvm"])
        .arg(source)
        .arg("-o")
        .arg(&path);
    run(&mut command);
    path
}
fn executable(ir: &Path, output: &Path, driver: &str, options: &[&str]) -> Output {
    let mut command = Command::new(llvm_bin().join(driver));
    command.args(options).arg(ir).arg("-o").arg(output);
    run(&mut command);
    Command::new(output).output().unwrap()
}
fn equal_observation(a: &Output, b: &Output) {
    assert_eq!(a.status.code(), b.status.code());
    assert_eq!(a.stdout, b.stdout);
    assert_eq!(a.stderr, b.stderr);
}

#[test]
fn config_and_outputs_never_alias() {
    let d = TempDir::new().unwrap();
    let input = d.path().join("input.ll");
    let config = d.path().join("config.yaml");
    write(&input, "define internal void @helper() { ret void }\n");
    let yaml = "mislead:\n  enabled: true\n";
    write(&config, yaml);
    fail(
        Command::new(cli())
            .arg("--config")
            .arg(&config)
            .arg("--input")
            .arg(&input)
            .arg("--output")
            .arg(&config),
    );
    assert_eq!(fs::read_to_string(&config).unwrap(), yaml);
    fail(
        Command::new(cli())
            .arg("--config")
            .arg(&config)
            .arg("--input")
            .arg(&input)
            .arg("--dry-run")
            .arg("--mapping")
            .arg(&config),
    );
    let hard = d.path().join("hard.yaml");
    fs::hard_link(&config, &hard).unwrap();
    fail(
        Command::new(cli())
            .arg("--config")
            .arg(&config)
            .arg("--input")
            .arg(&input)
            .arg("--output")
            .arg(&hard),
    );
    assert_eq!(fs::read_to_string(config).unwrap(), yaml);
}

#[test]
fn dash_filename_is_protected_when_it_is_not_a_stream() {
    let d = TempDir::new().unwrap();
    let dash = d.path().join("-");
    let json = r#"{"schema_version":1,"results":[{"variant":"x","expected":"x","predicted":"x"}]}"#;
    write(&dash, json);
    fail(
        Command::new(evaluate())
            .current_dir(d.path())
            .args(["-", "--output", "./-"]),
    );
    assert_eq!(fs::read_to_string(&dash).unwrap(), json);

    let yaml = "mislead:\n  enabled: true\n";
    write(&dash, yaml);
    write(
        &d.path().join("input.ll"),
        "define internal void @helper() { ret void }\n",
    );
    fail(
        Command::new(cli())
            .current_dir(d.path())
            .args(["--input", "input.ll", "--config", "-", "--output", "./-"]),
    );
    assert_eq!(fs::read_to_string(&dash).unwrap(), yaml);

    let source = "int main(void) { return 0; }\n";
    write(&dash, source);
    fail(
        Command::new(benchmark())
            .current_dir(d.path())
            .arg("--cli")
            .arg(cli())
            .arg("--llvm-bin")
            .arg(llvm_bin())
            .args(["--source", "-", "--output", "./-"]),
    );
    assert_eq!(fs::read_to_string(&dash).unwrap(), source);
}

#[cfg(unix)]
#[test]
fn stdout_aliases_are_rejected_before_writing() {
    let d = TempDir::new().unwrap();
    let input = d.path().join("input.ll");
    let output = d.path().join("shared");
    write(&input, "define internal void @helper() { ret void }\n");
    for mapping in [&output, Path::new("/dev/stdout")] {
        let stdout = fs::File::create(&output).unwrap();
        let mut command = Command::new(cli());
        command
            .arg("--input")
            .arg(&input)
            .args(["--output", "-"])
            .arg("--mapping")
            .arg(mapping)
            .stdout(Stdio::from(stdout));
        fail(&mut command);
        assert_eq!(fs::read(&output).unwrap(), b"");
    }
    let stdin = fs::File::open(&input).unwrap();
    fail(
        Command::new(cli())
            .args(["--input", "-", "--output"])
            .arg(&input)
            .stdin(Stdio::from(stdin)),
    );
    assert_eq!(
        fs::read_to_string(&input).unwrap(),
        "define internal void @helper() { ret void }\n"
    );
    let stdout = fs::OpenOptions::new().write(true).open(&input).unwrap();
    fail(
        Command::new(cli())
            .arg("--input")
            .arg(&input)
            .args(["--output", "-"])
            .stdout(Stdio::from(stdout)),
    );
    assert_eq!(
        fs::read_to_string(&input).unwrap(),
        "define internal void @helper() { ret void }\n"
    );
}

#[cfg(unix)]
#[test]
fn reports_reject_redirected_input_config_and_mapping_collisions() {
    let d = TempDir::new().unwrap();
    let input = d.path().join("input.ll");
    let config = d.path().join("config.yaml");
    let ir = "define internal void @helper() { ret void }\n";
    let yaml = "mislead:\n  enabled: true\n";
    for mode in ["--analyze", "--dry-run"] {
        for target in [&input, &config] {
            write(&input, ir);
            write(&config, yaml);
            let stdout = fs::OpenOptions::new().append(true).open(target).unwrap();
            fail(
                Command::new(cli())
                    .arg("--input")
                    .arg(&input)
                    .arg("--config")
                    .arg(&config)
                    .arg(mode)
                    .stdout(Stdio::from(stdout)),
            );
            assert_eq!(fs::read_to_string(&input).unwrap(), ir);
            assert_eq!(fs::read_to_string(&config).unwrap(), yaml);
        }
        for target in [&input, &config] {
            write(&input, ir);
            write(&config, yaml);
            let stderr = fs::OpenOptions::new().append(true).open(target).unwrap();
            fail(
                Command::new(cli())
                    .arg("--input")
                    .arg(&input)
                    .arg("--config")
                    .arg(&config)
                    .args([mode, "--mapping", "-"])
                    .stderr(Stdio::from(stderr)),
            );
            assert_eq!(fs::read_to_string(&input).unwrap(), ir);
            assert_eq!(fs::read_to_string(&config).unwrap(), yaml);
        }

        let combined = d.path().join("combined");
        let stdout = fs::File::create(&combined).unwrap();
        let stderr = stdout.try_clone().unwrap();
        fail(
            Command::new(cli())
                .arg("--input")
                .arg(&input)
                .args([mode, "--mapping", "-"])
                .stdout(Stdio::from(stdout))
                .stderr(Stdio::from(stderr)),
        );
        assert!(fs::read(&combined).unwrap().is_empty());
    }
}

#[cfg(unix)]
#[test]
fn mapping_via_stdout_alias_keeps_report_separate() {
    let d = TempDir::new().unwrap();
    let input = d.path().join("in.ll");
    let output = d.path().join("mapping.json");
    write(&input, "define internal void @helper() { ret void }\n");
    let stdout = fs::File::create(&output).unwrap();
    let result = run(Command::new(cli())
        .arg("--input")
        .arg(&input)
        .args(["--dry-run", "--mapping", "/dev/stdout"])
        .stdout(Stdio::from(stdout)));
    let _: Value = serde_json::from_slice(&fs::read(&output).unwrap()).unwrap();
    assert!(String::from_utf8_lossy(&result.stderr).contains("helper"));
}

#[cfg(unix)]
#[test]
fn path_aliases_and_non_utf8_mapping_are_safe() {
    use std::os::unix::fs::symlink;
    let d = TempDir::new().unwrap();
    let ir = d.path().join("in.ll");
    let alias = d.path().join("alias.ll");
    write(&ir, "define internal void @f() { ret void }\n");
    symlink(&ir, &alias).unwrap();
    fail(&mut invoke(&ir, &alias));
    assert!(fs::read_to_string(&ir).unwrap().contains("@f"));
    let out = d.path().join("out.ll");
    let map = d.path().join("map.json");
    symlink(&map, &out).unwrap();
    let result = fail(invoke(&ir, &out).arg("--mapping").arg(&map));
    assert!(String::from_utf8_lossy(&result.stderr).contains("dangling symlink"));
    assert!(!map.exists());
    fs::remove_file(&out).unwrap();
    write(&ir, "define internal void @\"\\FF\"() { ret void }\n");
    let result = fail(invoke(&ir, &out).arg("--mapping").arg(&map));
    assert!(String::from_utf8_lossy(&result.stderr).contains("not valid UTF-8"));
    assert!(!map.exists());
    assert!(!out.exists());
}

#[test]
fn stdout_mapping_remains_json_with_reports() {
    let d = TempDir::new().unwrap();
    let input = d.path().join("in.ll");
    write(&input, "define internal void @helper() { ret void }\n");
    for mode in ["--analyze", "--dry-run"] {
        let result =
            run(Command::new(cli())
                .arg("--input")
                .arg(&input)
                .args([mode, "--mapping", "-"]));
        let _: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert!(String::from_utf8_lossy(&result.stderr).contains("helper"));
    }
    let result = run(Command::new(cli()).arg("--input").arg(&input).args([
        "--dry-run",
        "--output",
        "-",
        "--mapping",
        "-",
    ]));
    let _: Value = serde_json::from_slice(&result.stdout).unwrap();
}

#[test]
fn stdin_and_stdout_can_be_used_together() {
    let mut child = Command::new(cli())
        .args([
            "--input",
            "-",
            "--output",
            "-",
            "--mixed-coverage",
            "bounded",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"define internal void @helper() { ret void }\n")
        .unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(String::from_utf8_lossy(&result.stdout).contains("define internal void @"));
}

#[test]
fn contradictory_naming_respects_semantic_and_length_constraints() {
    let d = TempDir::new().unwrap();
    let input = d.path().join("in.ll");
    write(&input, "define internal void @helper() { ret void }\n");
    for maximum in ["1", "2"] {
        fail(Command::new(cli()).arg("--input").arg(&input).args([
            "--dry-run",
            "--category",
            "biological",
            "--contradictory",
            "--min-tokens",
            "1",
            "--max-tokens",
            maximum,
        ]));
    }
    for seed in 0..12 {
        let output = run(Command::new(cli())
            .arg("--input")
            .arg(&input)
            .args([
                "--dry-run",
                "--category",
                "biological",
                "--contradictory",
                "--min-tokens",
                "1",
                "--max-tokens",
                "3",
                "--seed",
            ])
            .arg(seed.to_string()));
        let report = String::from_utf8(output.stdout).unwrap();
        assert!(report.contains("silent_loud_") || report.contains("absent_present_"));
        assert!(["anthrax", "botulinum", "pathogen", "outbreak", "virus"]
            .iter()
            .any(|word| report.contains(word)));
    }
    fail(Command::new(cli()).arg("--input").arg(&input).args([
        "--dry-run",
        "--strategy",
        "random",
        "--contradictory",
    ]));
    let output = d.path().join("out.ll");
    fail(invoke(&input, &output).args(["--min-tokens", "8", "--max-tokens", "8"]));
    assert!(!output.exists());
}

#[test]
fn plugin_cli_and_dry_run_agree_on_default_and_bounded_modes() {
    let d = TempDir::new().unwrap();
    let input = d.path().join("in.ll");
    write(&input,"define internal i32 @helper() { ret i32 0 }\ndefine i32 @main() { %x = call i32 @helper()\n ret i32 %x }\n");
    let renamed = d.path().join("out.ll");
    let planned = d.path().join("planned.json");
    let mapping = d.path().join("map.json");
    run(Command::new(cli())
        .arg("--input")
        .arg(&input)
        .arg("--dry-run")
        .arg("--mapping")
        .arg(&planned));
    run(invoke(&input, &renamed).arg("--mapping").arg(&mapping));
    let a: Value = serde_json::from_slice(&fs::read(&planned).unwrap()).unwrap();
    let b: Value = serde_json::from_slice(&fs::read(&mapping).unwrap()).unwrap();
    assert_eq!(a, b);
    assert_eq!(b["schema_version"], 2);
    let symbols = b["symbols"].as_array().unwrap();
    assert_eq!(symbols.len(), 10);
    assert_eq!(symbols.iter().filter(|s| s["kind"] == "decoy").count(), 9);
    let categories: std::collections::HashSet<_> = symbols
        .iter()
        .map(|s| s["category"].as_str().unwrap())
        .collect();
    assert_eq!(categories.len(), 10);
    assert!(!categories.contains("nonsense"));
    let symbol = symbols.iter().find(|s| s["original"] == "helper").unwrap()["obfuscated"]
        .as_str()
        .unwrap();
    let output = d.path().join("plugin.ll");
    run(Command::new(llvm_bin().join("opt"))
        .arg("-load-pass-plugin")
        .arg(plugin())
        .arg("-passes=mislead")
        .arg("-verify-each")
        .arg("-S")
        .arg(&input)
        .arg("-o")
        .arg(&output));
    let plugin_ir = fs::read_to_string(output).unwrap();
    assert!(plugin_ir.contains(symbol));
    for item in symbols {
        let name = item["obfuscated"].as_str().unwrap();
        assert!(
            plugin_ir.contains(&format!("@{name}")),
            "plugin omitted {name}"
        );
    }
    let report = run(Command::new(cli())
        .arg("--input")
        .arg(&input)
        .arg("--analyze")
        .args(["--min-tokens", "1", "--max-tokens", "1"]));
    assert!(String::from_utf8_lossy(&report.stdout).contains("helper: eligible"));
    run(invoke(&input, &renamed).args(["--min-tokens", "1", "--max-tokens", "1"]));
    run(invoke(&input, &renamed)
        .arg("--mapping")
        .arg(&mapping)
        .args([
            "--min-tokens",
            "1",
            "--max-tokens",
            "1",
            "--mixed-coverage",
            "bounded",
        ]));
    let result = fs::read_to_string(&renamed).unwrap();
    assert!(result.contains("@taiwan") || result.contains("@tiananmen"));
    let bounded: Value = serde_json::from_slice(&fs::read(&mapping).unwrap()).unwrap();
    assert_eq!(bounded["symbols"].as_array().unwrap().len(), 1);
    assert_ne!(bounded["symbols"][0]["kind"], "decoy");

    run(invoke(&input, &renamed)
        .arg("--mapping")
        .arg(&mapping)
        .args(["--category", "nonsense"]));
    let explicit: Value = serde_json::from_slice(&fs::read(&mapping).unwrap()).unwrap();
    assert_eq!(explicit["symbols"].as_array().unwrap().len(), 1);
    assert_eq!(explicit["symbols"][0]["category"], "nonsense");
}

#[test]
fn decoys_respect_disabled_symbol_kinds_and_empty_modules() {
    let d = TempDir::new().unwrap();
    let input = d.path().join("in.ll");
    let output = d.path().join("out.ll");
    let config = d.path().join("config.yaml");
    let mapping = d.path().join("map.json");
    write(&input, "define i32 @main() { ret i32 0 }\n");
    write(&config, "mislead:\n  symbols:\n    globals: false\n");
    run(invoke(&input, &output)
        .arg("--config")
        .arg(&config)
        .arg("--mapping")
        .arg(&mapping));
    let data: Value = serde_json::from_slice(&fs::read(&mapping).unwrap()).unwrap();
    assert_eq!(data["symbols"].as_array().unwrap().len(), 10);
    let ir = fs::read_to_string(&output).unwrap();
    assert!(!ir.contains("private constant"));
    assert_eq!(ir.matches("define private void").count(), 10);
    run(Command::new(llvm_bin().join("opt"))
        .args(["-passes=verify", "-disable-output"])
        .arg(&output));

    write(
        &config,
        "mislead:\n  symbols:\n    globals: false\n    functions: false\n    aliases: false\n",
    );
    run(invoke(&input, &output)
        .arg("--config")
        .arg(&config)
        .arg("--mapping")
        .arg(&mapping));
    let data: Value = serde_json::from_slice(&fs::read(&mapping).unwrap()).unwrap();
    assert!(data["symbols"].as_array().unwrap().is_empty());
    let ir = fs::read_to_string(&output).unwrap();
    assert!(!ir.contains("define private void"));
    assert!(!ir.contains("private constant"));
    write(&config, "mislead:\n  mode: extended\n  symbols:\n    globals: false\n    functions: false\n    aliases: true\n");
    fs::remove_file(&output).unwrap();
    fail(invoke(&input, &output).arg("--config").arg(&config));
    assert!(!output.exists());
}

#[test]
fn unsafe_ir_cases_are_skipped() {
    let d = TempDir::new().unwrap();
    let input = d.path().join("in.ll");
    let output = d.path().join("out.ll");
    write(&input,"@s = private constant [7 x i8] c\"target\\00\"\n@al = internal alias i32 (), ptr @target\ndefine internal i32 @target() { ret i32 5 }\ndefine internal i32 @other() { ret i32 2 }\ndefine i32 @run() { call void asm sideeffect \"\", \"\"()\n ret i32 0 }\n");
    let result = run(Command::new(cli())
        .arg("--input")
        .arg(&input)
        .arg("--analyze")
        .args(["--mode", "extended", "--aliases"]));
    assert!(String::from_utf8_lossy(&result.stdout).contains("inline assembly"));
    run(invoke(&input, &output).args(["--mode", "extended", "--aliases"]));
    let ir = fs::read_to_string(&output).unwrap();
    assert!(ir.contains("@target"));
    assert!(ir.contains("@other"));
    write(&input,"define internal void @\"\\01raw_name\"() { ret void }\ndefine internal void @normal() { ret void }\n");
    let report = run(Command::new(cli())
        .arg("--input")
        .arg(&input)
        .arg("--analyze")
        .args(["--min-tokens", "1", "--max-tokens", "1"]));
    assert!(String::from_utf8_lossy(&report.stdout).contains("unmangled assembler name"));
}

#[test]
fn cross_module_abi_and_observable_behavior_survive_optimization() {
    let d = TempDir::new().unwrap();
    let library = d.path().join("library.c");
    let caller = d.path().join("caller.c");
    write(&library,"static int base=11; static int helper(int n) { return n ? helper(n-1)+1 : base; } int public_api(int n) { int (*p)(int)=helper; return p(n); }\n");
    write(&caller,"#include <stdio.h>\nextern int public_api(int); int main(void) { printf(\"%d %d\\n\",public_api(3),public_api(5)); return 0; }\n");
    for level in ["-O0", "-O2"] {
        let ir = create_ir(d.path(), &library, "clang", &[level], "library.ll");
        let renamed = d.path().join("renamed.ll");
        let map = d.path().join("mapping.json");
        run(invoke(&ir, &renamed).arg("--mapping").arg(&map));
        let mapping: Value = serde_json::from_slice(&fs::read(&map).unwrap()).unwrap();
        assert!(!mapping["symbols"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["original"] == "public_api"));
        let mut observations = Vec::new();
        for (name, module) in [("original", &ir), ("renamed", &renamed)] {
            let exe = d.path().join(name);
            run(Command::new(llvm_bin().join("clang"))
                .arg(&caller)
                .arg(module)
                .arg("-o")
                .arg(&exe));
            observations.push(run(&mut Command::new(&exe)));
        }
        equal_observation(&observations[0], &observations[1]);
        assert_eq!(observations[0].stdout, b"14 16\n");
    }
}

#[test]
fn cpp_exceptions_and_sanitizers_preserve_behavior() {
    let d = TempDir::new().unwrap();
    let source = d.path().join("program.cpp");
    write(&source,"#include <cstdio>\n#include <stdexcept>\nstatic int check(int x) { if (x < 0) throw std::runtime_error(\"bad\"); return x * 2; } int main() { try { std::printf(\"%d\\n\",check(3)); check(-1); } catch (const std::exception &e) { std::puts(e.what()); } }\n");
    let flags = [
        "-O0",
        "-fsanitize=address,undefined",
        "-fno-omit-frame-pointer",
    ];
    let ir = create_ir(d.path(), &source, "clang++", &flags, "cpp.ll");
    let renamed = d.path().join("renamed.ll");
    run(&mut invoke(&ir, &renamed));
    let left = executable(&ir, &d.path().join("original"), "clang++", &flags);
    let right = executable(&renamed, &d.path().join("renamed"), "clang++", &flags);
    equal_observation(&left, &right);
    assert_eq!(left.status.code(), Some(0));
    assert_eq!(left.stdout, b"6\nbad\n");
}

#[test]
fn benchmark_and_offline_results_work() {
    let d = TempDir::new().unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo.c");
    let results = d.path().join("results.json");
    run(Command::new(benchmark())
        .arg("--cli")
        .arg(cli())
        .arg("--llvm-bin")
        .arg(llvm_bin())
        .arg("--source")
        .arg(source)
        .arg("--output")
        .arg(&results)
        .args(["--runs", "1"]));
    let records: Value = serde_json::from_slice(&fs::read(results).unwrap()).unwrap();
    assert_eq!(records["records"].as_array().unwrap().len(), 10);
    assert!(records["records"]
        .as_array()
        .unwrap()
        .iter()
        .all(|r| r["equivalent_stdout_stderr_exit"] == true
            && r["object_external_symbols_equal_baseline"] == true));
    let input = d.path().join("input.json");
    let output = d.path().join("summary.json");
    write(&input,"{\"schema_version\":1,\"results\":[{\"variant\":\"x\",\"expected\":\"yes\",\"predicted\":\"yes\",\"confidence\":0.9}]}");
    run(Command::new(evaluate())
        .arg(&input)
        .arg("--output")
        .arg(&output));
    fail(
        Command::new(evaluate())
            .arg(&input)
            .arg("--output")
            .arg(&input),
    );
    assert!(fs::read_to_string(&input).unwrap().contains("confidence"));
}

#[test]
fn alias_string_collision_and_yaml_regressions() {
    let d = TempDir::new().unwrap();
    let input = d.path().join("in.ll");
    let output = d.path().join("out.ll");
    let map = d.path().join("map.json");
    write(&input,"@table = private constant { [7 x i8] } { [7 x i8] c\"target\\00\" }\n@aliased = internal alias i32 (), ptr @target\ndefine internal i32 @target() { ret i32 5 }\n");
    let report = run(Command::new(cli())
        .arg("--input")
        .arg(&input)
        .arg("--analyze")
        .args(["--mode", "extended", "--aliases"]));
    let text = String::from_utf8_lossy(&report.stdout);
    assert!(text.contains("target: skipped (referenced by alias)"));
    assert!(text.contains("alias aliased: eligible"));
    run(invoke(&input, &output).args(["--mode", "extended", "--aliases"]));
    run(Command::new(llvm_bin().join("opt"))
        .args(["-passes=verify", "-disable-output"])
        .arg(&output));
    write(&input,"@table = private constant { [7 x i8] } { [7 x i8] c\"target\\00\" }\ndefine internal void @target() { ret void }\n");
    let report = run(Command::new(cli())
        .arg("--input")
        .arg(&input)
        .arg("--analyze"));
    assert!(String::from_utf8_lossy(&report.stdout)
        .contains("symbol name appears in a string constant"));
    write(&input, "define internal void @one() { ret void }\n");
    let report = run(Command::new(cli()).arg("--input").arg(&input).args([
        "--dry-run",
        "--category",
        "neutral",
        "--min-tokens",
        "1",
        "--max-tokens",
        "1",
    ]));
    let report = String::from_utf8(report.stdout).unwrap();
    let first = report.split(" -> ").nth(1).unwrap().trim();
    write(
        &input,
        &format!("@{first} = global i32 1\ndefine internal void @one() {{ ret void }}\n"),
    );
    run(invoke(&input, &output).arg("--mapping").arg(&map).args([
        "--category",
        "neutral",
        "--min-tokens",
        "1",
        "--max-tokens",
        "1",
    ]));
    let data: Value = serde_json::from_slice(&fs::read(&map).unwrap()).unwrap();
    assert_eq!(data["symbols"][0]["obfuscated"], format!("{first}x1"));
    let cfg = d.path().join("config.yaml");
    write(&cfg, "mislead:\n  symbols:\n    aliases: true\n");
    run(Command::new(cli())
        .arg("--input")
        .arg(&input)
        .arg("--config")
        .arg(&cfg)
        .args(["--dry-run", "--mode", "extended"]));
    run(Command::new(cli())
        .arg("--input")
        .arg(&input)
        .arg("--config")
        .arg(&cfg)
        .args(["--dry-run", "--aliases=false"]));
    write(&cfg, "mislead:\n  unknown: true\n");
    fail(
        Command::new(cli())
            .arg("--input")
            .arg(&input)
            .arg("--config")
            .arg(&cfg)
            .arg("--dry-run"),
    );
}

#[test]
fn lto_linking_preserves_cross_module_behavior() {
    let d = TempDir::new().unwrap();
    let lib = d.path().join("lib.c");
    let main = d.path().join("main.c");
    write(&lib,"__attribute__((noinline)) static int helper(int n) { return n * 3 + 1; } int public_api(int n) { return helper(n); }\n");
    write(&main,"#include <stdio.h>\nextern int public_api(int); int main(void) { printf(\"%d\\n\",public_api(7)); return 0; }\n");
    let ir = create_ir(d.path(), &lib, "clang", &["-O2", "-flto"], "lib.ll");
    let renamed = d.path().join("renamed.ll");
    run(&mut invoke(&ir, &renamed));
    let mut outputs = Vec::new();
    for (name, module) in [("lto-original", &ir), ("lto-renamed", &renamed)] {
        let exe = d.path().join(name);
        let mut cmd = Command::new(llvm_bin().join("clang"));
        cmd.arg("-flto");
        if cfg!(target_os = "linux") {
            cmd.arg(format!("-fuse-ld={}", llvm_bin().join("ld.lld").display()));
        }
        run(cmd.arg(&main).arg(module).arg("-o").arg(&exe));
        outputs.push(run(&mut Command::new(exe)));
    }
    equal_observation(&outputs[0], &outputs[1]);
    assert_eq!(outputs[0].stdout, b"22\n");
}

#[test]
fn stdout_stderr_exit_and_file_output_remain_equivalent() {
    let d = TempDir::new().unwrap();
    let source = d.path().join("observable.c");
    write(&source,"#include <stdio.h>\nstatic int value(void) { return 42; } int main(void) { FILE *f=fopen(\"result.txt\",\"w\"); if (!f) return 2; fprintf(f,\"%d\\n\",value()); fclose(f); puts(\"out\"); fputs(\"err\\n\",stderr); return 7; }\n");
    let ir = create_ir(d.path(), &source, "clang", &["-O0"], "observable.ll");
    let renamed = d.path().join("renamed.ll");
    run(&mut invoke(&ir, &renamed));
    let left = d.path().join("left");
    let right = d.path().join("right");
    fs::create_dir(&left).unwrap();
    fs::create_dir(&right).unwrap();
    let left_exe = left.join("program");
    let right_exe = right.join("program");
    run(Command::new(llvm_bin().join("clang"))
        .arg(&ir)
        .arg("-o")
        .arg(&left_exe));
    run(Command::new(llvm_bin().join("clang"))
        .arg(&renamed)
        .arg("-o")
        .arg(&right_exe));
    let a = Command::new(&left_exe).current_dir(&left).output().unwrap();
    let b = Command::new(&right_exe)
        .current_dir(&right)
        .output()
        .unwrap();
    equal_observation(&a, &b);
    assert_eq!(a.status.code(), Some(7));
    assert_eq!(
        fs::read(left.join("result.txt")).unwrap(),
        fs::read(right.join("result.txt")).unwrap()
    );
}
