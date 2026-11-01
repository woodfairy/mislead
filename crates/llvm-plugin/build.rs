use std::env;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=src/bridge.cpp");
    println!("cargo:rerun-if-env-changed=LLVM_CONFIG");
    let config = env::var("LLVM_CONFIG").unwrap_or_else(|_| {
        env::var("LLVM_SYS_231_PREFIX")
            .map(|p| format!("{p}/bin/llvm-config"))
            .unwrap_or_else(|_| "llvm-config".to_owned())
    });
    let output = Command::new(&config)
        .arg("--includedir")
        .output()
        .expect("run llvm-config --includedir");
    assert!(output.status.success(), "llvm-config --includedir failed");
    let include = String::from_utf8(output.stdout).expect("LLVM include path is not UTF-8");
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .flag("-isystem")
        .flag(include.trim())
        .flag_if_supported("-Wno-return-type-c-linkage")
        .file("src/bridge.cpp")
        .compile("mislead_plugin_bridge");
}
