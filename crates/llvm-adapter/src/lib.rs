//! Narrow wrappers for LLVM C APIs not exposed by Inkwell.
//!
//! All returned facts are owned. LLVM remains the owner of every value; handles
//! never escape from the alias traversal.

use std::collections::{HashMap, HashSet};
use std::slice;

use inkwell::module::{Linkage, Module};
use inkwell::values::{AsValueRef, GlobalValue};
use llvm_sys::core::*;
use llvm_sys::prelude::LLVMValueRef;

pub struct AliasFacts {
    pub name: Vec<u8>,
    pub identity: usize,
    pub linkage: Linkage,
    pub is_declaration: bool,
}

pub struct ModuleFacts {
    pub aliases: Vec<AliasFacts>,
    pub alias_targets: HashSet<usize>,
    pub names: HashMap<usize, Vec<u8>>,
    pub occupied: HashSet<Vec<u8>>,
    pub strings: Vec<Vec<u8>>,
    pub contains_asm: bool,
    pub contains_raw_name: bool,
}

/// Copy facts from a live module; returned facts contain no LLVM handles.
pub fn inspect(module: &Module<'_>) -> ModuleFacts {
    let mut result = ModuleFacts {
        aliases: Vec::new(),
        alias_targets: HashSet::new(),
        names: HashMap::new(),
        occupied: HashSet::new(),
        strings: Vec::new(),
        contains_asm: false,
        contains_raw_name: false,
    };
    // SAFETY: all pointers are obtained from a live module borrowed for this
    // call. LLVM owns them; we neither free nor mutate them. Queries are guarded
    // by the corresponding LLVMIsA checks before any typed operation.
    unsafe {
        let m = module.as_mut_ptr();
        let mut length = 0;
        LLVMGetModuleInlineAsm(m, &mut length);
        result.contains_asm = length != 0;
        let mut function = LLVMGetFirstFunction(m);
        while !function.is_null() {
            record_name(function, &mut result);
            let mut block = LLVMGetFirstBasicBlock(function);
            while !block.is_null() {
                let mut instruction = LLVMGetFirstInstruction(block);
                while !instruction.is_null() {
                    let call_like = !LLVMIsACallInst(instruction).is_null()
                        || !LLVMIsAInvokeInst(instruction).is_null()
                        || !LLVMIsACallBrInst(instruction).is_null();
                    if call_like && !LLVMIsAInlineAsm(LLVMGetCalledValue(instruction)).is_null() {
                        result.contains_asm = true;
                    }
                    instruction = LLVMGetNextInstruction(instruction);
                }
                block = LLVMGetNextBasicBlock(block);
            }
            function = LLVMGetNextFunction(function);
        }
        let mut global = LLVMGetFirstGlobal(m);
        while !global.is_null() {
            record_name(global, &mut result);
            let initial = LLVMGetInitializer(global);
            if !initial.is_null() {
                collect_strings(initial, &mut result.strings);
            }
            global = LLVMGetNextGlobal(global);
        }
        let mut alias = LLVMGetFirstGlobalAlias(m);
        while !alias.is_null() {
            record_name(alias, &mut result);
            if let Some(target) = alias_target(alias) {
                result.alias_targets.insert(target as usize);
            }
            let value = GlobalValue::new(alias);
            result.aliases.push(AliasFacts {
                name: copy_name(alias),
                identity: alias as usize,
                linkage: value.get_linkage(),
                is_declaration: value.is_declaration(),
            });
            alias = LLVMGetNextGlobalAlias(alias);
        }
        let mut ifunc = LLVMGetFirstGlobalIFunc(m);
        while !ifunc.is_null() {
            record_name(ifunc, &mut result);
            ifunc = LLVMGetNextGlobalIFunc(ifunc);
        }
    }
    result
}

pub fn identity(value: GlobalValue<'_>) -> usize {
    value.as_value_ref() as usize
}

/// Rename a currently present alias, returning false if it no longer exists.
pub fn rename_alias(module: &Module<'_>, original: &[u8], renamed: &str) -> bool {
    // SAFETY: the borrowed module is live; LLVM looks up the name using the
    // supplied byte length, and the returned alias is used only in this call.
    unsafe {
        let alias = LLVMGetNamedGlobalAlias(
            module.as_mut_ptr(),
            original.as_ptr().cast(),
            original.len(),
        );
        if alias.is_null() {
            return false;
        }
        LLVMSetValueName2(alias, renamed.as_ptr().cast(), renamed.len());
        true
    }
}

unsafe fn copy_name(value: LLVMValueRef) -> Vec<u8> {
    let mut len = 0;
    let ptr = LLVMGetValueName2(value, &mut len);
    if len == 0 {
        Vec::new()
    } else {
        slice::from_raw_parts(ptr.cast::<u8>(), len).to_vec()
    }
}

unsafe fn record_name(value: LLVMValueRef, facts: &mut ModuleFacts) {
    let name = copy_name(value);
    if !name.is_empty() {
        facts.contains_raw_name |= name[0] == 1;
        facts.occupied.insert(name.clone());
    }
    facts.names.insert(value as usize, name);
}

unsafe fn collect_strings(initial: LLVMValueRef, strings: &mut Vec<Vec<u8>>) {
    let mut stack = vec![initial];
    let mut visited = HashSet::new();
    while let Some(value) = stack.pop() {
        if !visited.insert(value as usize) || !LLVMIsAGlobalValue(value).is_null() {
            continue;
        }
        if !LLVMIsAConstantDataSequential(value).is_null() && LLVMIsConstantString(value) != 0 {
            let mut len = 0;
            let bytes = LLVMGetAsString(value, &mut len);
            if len != 0 {
                strings.push(slice::from_raw_parts(bytes.cast::<u8>(), len).to_vec());
            }
        } else if !LLVMIsAConstant(value).is_null() && !LLVMIsAUser(value).is_null() {
            for index in 0..LLVMGetNumOperands(value).max(0) as u32 {
                let operand = LLVMGetOperand(value, index);
                if !operand.is_null() {
                    stack.push(operand);
                }
            }
        }
    }
}

unsafe fn alias_target(alias: LLVMValueRef) -> Option<LLVMValueRef> {
    let mut value = LLVMAliasGetAliasee(alias);
    let mut seen = HashSet::new();
    while !value.is_null() && seen.insert(value as usize) {
        if !LLVMIsAGlobalObject(value).is_null() {
            return Some(value);
        }
        if !LLVMIsAGlobalAlias(value).is_null() {
            value = LLVMAliasGetAliasee(value);
        } else if !LLVMIsAConstantExpr(value).is_null() && LLVMGetNumOperands(value) > 0 {
            value = LLVMGetOperand(value, 0);
        } else {
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkwell::{context::Context, memory_buffer::MemoryBuffer};
    #[test]
    fn sees_aliases_nested_strings_and_inline_asm() {
        let ctx = Context::create();
        let source = br#"@table = private constant { [7 x i8] } { [7 x i8] c"target\00" }
@alias = internal alias void (), ptr @target
define internal void @target() { ret void }
define void @main() { call void asm sideeffect "", ""() ret void }
"#;
        let module = ctx
            .create_module_from_ir(MemoryBuffer::create_from_memory_range_copy(source, "test"))
            .unwrap();
        let facts = inspect(&module);
        assert!(facts.contains_asm);
        assert_eq!(facts.aliases.len(), 1);
        assert!(facts.alias_targets.contains(&identity(
            module.get_function("target").unwrap().as_global_value()
        )));
        assert!(facts.strings.iter().any(|s| s.starts_with(b"target")));
    }

    #[test]
    fn alias_facts_are_owned_and_renaming_looks_up_the_current_module() {
        let ctx = Context::create();
        let facts = {
            let module = ctx.create_module_from_ir(MemoryBuffer::create_from_memory_range_copy(
                b"@a = internal alias void (), ptr @target\ndefine internal void @target() { ret void }\n",
                "test",
            )).unwrap();
            let facts = inspect(&module);
            assert!(rename_alias(&module, b"a", "renamed"));
            assert!(!rename_alias(&module, b"a", "again"));
            assert_eq!(inspect(&module).aliases[0].name, b"renamed");
            facts
        };
        assert_eq!(facts.aliases[0].name, b"a");
    }
}
