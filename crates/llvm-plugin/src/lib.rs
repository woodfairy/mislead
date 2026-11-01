use std::ffi::{c_char, c_void};
use std::mem::ManuallyDrop;

use inkwell::module::Module;
use llvm_sys::prelude::LLVMModuleRef;

// LLVM 23's PassPluginLibraryInfo is C-compatible but contains C++ callbacks.
// This layout matches llvm/Plugins/PassPlugin.h and is version-checked by LLVM.
#[repr(C)]
pub struct PluginInfo {
    api_version: u32,
    name: *const c_char,
    version: *const c_char,
    register: Option<unsafe extern "C" fn(*mut c_void)>,
    pre_codegen: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut c_void) -> bool>,
}
extern "C" {
    fn mislead_plugin_info() -> PluginInfo;
}

/// # Safety
/// Called by LLVM's plugin loader, which consumes the returned descriptor.
#[no_mangle]
pub unsafe extern "C" fn llvmGetPassPluginInfo() -> PluginInfo {
    // SAFETY: The bridge is built against the same LLVM headers as the plugin.
    unsafe { mislead_plugin_info() }
}

/// # Safety
/// LLVM passes a live, exclusively borrowed module for the duration of this call.
#[no_mangle]
pub unsafe extern "C" fn mislead_rust_run(raw: LLVMModuleRef) -> i32 {
    if raw.is_null() {
        return -1;
    }
    std::panic::catch_unwind(|| {
        // SAFETY: LLVM owns the live module; ManuallyDrop prevents Rust from
        // disposing it, and no reference escapes this callback.
        let module = ManuallyDrop::new(unsafe { Module::new(raw) });
        match mislead::transform::transform(
            &module,
            &mislead::config::Config::default(),
            false,
            false,
        ) {
            Ok(result) => i32::from(result.changed),
            Err(error) => {
                eprintln!("MISLEAD: {error}");
                -1
            }
        }
    })
    .unwrap_or(-1)
}
