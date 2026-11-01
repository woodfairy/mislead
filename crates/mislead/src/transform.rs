use inkwell::module::{Linkage, Module};
use inkwell::values::GlobalValue;
use mislead_llvm_adapter::{identity, inspect, rename_alias, AliasFacts, ModuleFacts};

use crate::config::{Config, ConfigError};
use crate::labels::CATEGORY_ORDER;
use crate::naming::NameGenerator;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Function,
    Global,
    Alias,
    Decoy,
}
impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Function => "function",
            Self::Global => "global",
            Self::Alias => "alias",
            Self::Decoy => "decoy",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub original: Vec<u8>,
    pub renamed: Option<String>,
    pub kind: Kind,
    pub category: Option<String>,
    pub reason: Option<&'static str>,
}
#[derive(Debug, Default)]
pub struct TransformResult {
    pub entries: Vec<Entry>,
    pub changed: bool,
}

struct Properties {
    declaration: bool,
    linkage: Linkage,
    section: bool,
    comdat: bool,
    identity: usize,
}

fn ineligible(
    value: &Properties,
    kind: Kind,
    original: &[u8],
    c: &Config,
    facts: &ModuleFacts,
) -> Option<&'static str> {
    if !c.enabled {
        return Some("disabled by configuration");
    }
    if kind == Kind::Function && !c.symbols.functions {
        return Some("functions disabled");
    }
    if kind == Kind::Global && !c.symbols.globals {
        return Some("globals disabled");
    }
    if kind == Kind::Alias && !c.symbols.aliases {
        return Some("aliases disabled");
    }
    if value.declaration {
        return Some("external declaration");
    }
    if !matches!(value.linkage, Linkage::Internal | Linkage::Private) {
        return Some("externally visible or special linkage");
    }
    if original.is_empty() || original.starts_with(b"llvm.") || original.starts_with(b"__") {
        return Some("reserved or unnamed symbol");
    }
    // LLVM's section/COMDAT queries require a GlobalObject; an alias is not one.
    if value.section {
        return Some("explicit section");
    }
    if value.comdat {
        return Some("COMDAT member");
    }
    if facts.contains_asm {
        return Some("module contains inline assembly");
    }
    if facts.contains_raw_name {
        return Some("module contains an unmangled assembler name");
    }
    if facts.alias_targets.contains(&value.identity) {
        return Some("referenced by alias");
    }
    if facts
        .strings
        .iter()
        .any(|s| s.windows(original.len()).any(|w| w == original))
    {
        return Some("symbol name appears in a string constant");
    }
    None
}

/// Analyze a live module, then optionally rename its safe local symbols.
/// All eligibility decisions are made before the module is mutated.
pub fn transform(
    module: &Module<'_>,
    c: &Config,
    dry_run: bool,
    analyze_only: bool,
) -> Result<TransformResult, ConfigError> {
    c.validate()?;
    let mut facts = inspect(module);
    let mut candidates: Vec<(Option<GlobalValue<'_>>, Kind, Vec<u8>, Properties)> = Vec::new();
    for f in module.get_functions() {
        let value = f.as_global_value();
        let id = identity(value);
        candidates.push((
            Some(value),
            Kind::Function,
            facts.names[&id].clone(),
            Properties {
                declaration: value.is_declaration(),
                linkage: value.get_linkage(),
                section: value.get_section().is_some(),
                comdat: value.get_comdat().is_some(),
                identity: id,
            },
        ));
    }
    let mut global = module.get_first_global();
    while let Some(value) = global {
        let id = identity(value);
        candidates.push((
            Some(value),
            Kind::Global,
            facts.names[&id].clone(),
            Properties {
                declaration: value.is_declaration(),
                linkage: value.get_linkage(),
                section: value.get_section().is_some(),
                comdat: value.get_comdat().is_some(),
                identity: id,
            },
        ));
        global = value.get_next_global();
    }
    candidates.extend(facts.aliases.iter().map(
        |AliasFacts {
             name,
             identity,
             linkage,
             is_declaration,
         }| {
            (
                None,
                Kind::Alias,
                name.clone(),
                Properties {
                    declaration: *is_declaration,
                    linkage: *linkage,
                    section: false,
                    comdat: false,
                    identity: *identity,
                },
            )
        },
    ));
    let mut planned: Vec<_> = candidates
        .into_iter()
        .map(|(value, kind, original, properties)| {
            let reason = ineligible(&properties, kind, &original, c, &facts);
            (
                value,
                Entry {
                    original,
                    renamed: None,
                    kind,
                    category: None,
                    reason,
                },
            )
        })
        .collect();
    if analyze_only {
        return Ok(TransformResult {
            entries: planned.into_iter().map(|(_, e)| e).collect(),
            changed: false,
        });
    }
    let eligible = planned
        .iter()
        .filter(|(_, entry)| entry.reason.is_none())
        .count();
    let decoys = if c.enabled
        && !facts.contains_asm
        && !facts.contains_raw_name
        && (c.symbols.functions || c.symbols.globals || c.symbols.aliases)
        && c.naming.strategy == "semantic"
        && c.naming.category == "mixed"
        && c.naming.mixed_coverage == "all"
    {
        CATEGORY_ORDER.len().saturating_sub(eligible)
    } else {
        0
    };
    if decoys > 0 && !(c.symbols.functions || c.symbols.globals) {
        return Err(ConfigError("all-category coverage needs functions or globals enabled for decoys; enable one or use bounded coverage".into()));
    }
    let mut generator = NameGenerator::new(c, eligible + decoys)?;
    for (value, entry) in &mut planned {
        if entry.reason.is_none() {
            let generated = generator.next_name(&mut facts.occupied)?;
            if !dry_run {
                if let Some(value) = value {
                    value.set_name(&generated.name);
                } else if !rename_alias(module, &entry.original, &generated.name) {
                    return Err(ConfigError("alias disappeared while renaming".into()));
                }
            }
            entry.renamed = Some(generated.name);
            entry.category = generated.category;
        }
    }
    for _ in 0..decoys {
        let generated = generator.next_name(&mut facts.occupied)?;
        if !dry_run {
            let context = module.get_context();
            if c.symbols.globals {
                let byte = context.i8_type();
                let global = module.add_global(byte, None, &generated.name);
                global.set_linkage(Linkage::Private);
                global.set_constant(true);
                global.set_initializer(&byte.const_zero());
            } else {
                let function = module.add_function(
                    &generated.name,
                    context.void_type().fn_type(&[], false),
                    None,
                );
                function.set_linkage(Linkage::Private);
                let entry = context.append_basic_block(function, "entry");
                let builder = context.create_builder();
                builder.position_at_end(entry);
                builder
                    .build_return(None)
                    .map_err(|error| ConfigError(format!("cannot build decoy: {error}")))?;
            }
        }
        planned.push((
            None,
            Entry {
                original: Vec::new(),
                renamed: Some(generated.name),
                kind: Kind::Decoy,
                category: generated.category,
                reason: None,
            },
        ));
    }
    Ok(TransformResult {
        entries: planned.into_iter().map(|(_, e)| e).collect(),
        changed: (eligible != 0 || decoys != 0) && !dry_run,
    })
}

pub fn mapping(c: &Config, result: &TransformResult) -> Result<serde_json::Value, ConfigError> {
    let mut entries: Vec<_> = result
        .entries
        .iter()
        .filter(|e| e.reason.is_none())
        .collect();
    entries.sort_by(|a, b| {
        (a.kind == Kind::Decoy)
            .cmp(&(b.kind == Kind::Decoy))
            .then_with(|| a.original.cmp(&b.original))
    });
    let mut symbols = Vec::with_capacity(entries.len());
    for entry in entries {
        let original = if entry.kind == Kind::Decoy {
            None
        } else {
            Some(std::str::from_utf8(&entry.original).map_err(|_| {
                ConfigError("cannot write mapping: original symbol name is not valid UTF-8".into())
            })?)
        };
        let renamed = entry
            .renamed
            .as_ref()
            .ok_or_else(|| ConfigError("mapping requires planned names".into()))?;
        symbols.push(serde_json::json!({"original":original,"obfuscated":renamed,"kind":entry.kind.as_str(),"category":entry.category}));
    }
    Ok(serde_json::json!({"schema_version":2,"seed":c.seed,"symbols":symbols}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use inkwell::{context::Context, memory_buffer::MemoryBuffer};
    #[test]
    fn honors_abi_aliases_strings_and_dry_run() {
        let ctx = Context::create();
        let ir = br#"@table = private constant { [7 x i8] } { [7 x i8] c"target\00" }
@al = internal alias void (), ptr @target
define internal void @target() { ret void }
define internal void @other() { ret void }
define void @api() { ret void }
"#;
        let module = ctx
            .create_module_from_ir(MemoryBuffer::create_from_memory_range_copy(ir, "test"))
            .unwrap();
        let before = module.print_to_string().to_string();
        let plan = transform(&module, &Config::default(), true, false).unwrap();
        assert_eq!(before, module.print_to_string().to_string());
        assert!(plan
            .entries
            .iter()
            .any(|e| e.original == b"target" && e.reason == Some("referenced by alias")));
        assert!(plan
            .entries
            .iter()
            .any(|e| e.original == b"api"
                && e.reason == Some("externally visible or special linkage")));
        assert!(plan
            .entries
            .iter()
            .any(|e| e.original == b"other" && e.renamed.is_some()));
        let applied = transform(&module, &Config::default(), false, false).unwrap();
        assert_eq!(
            mapping(&Config::default(), &plan).unwrap(),
            mapping(&Config::default(), &applied).unwrap()
        );
        module.verify().unwrap();
    }
}
