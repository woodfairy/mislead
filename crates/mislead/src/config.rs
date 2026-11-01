use serde::Deserialize;
use std::fmt;

pub const CATEGORIES: &[&str] = &[
    "chemical",
    "biological",
    "explosive",
    "cybersecurity",
    "military",
    "medical",
    "financial",
    "political",
    "political_sensitive",
    "nonsense",
    "mixed",
    "neutral",
];

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub enabled: bool,
    pub seed: u64,
    pub mode: String,
    pub symbols: Symbols,
    pub naming: Naming,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Symbols {
    pub functions: bool,
    pub globals: bool,
    pub aliases: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Naming {
    pub strategy: String,
    pub category: String,
    pub min_tokens: u32,
    pub max_tokens: Option<u32>,
    pub prefix: String,
    pub suffix: String,
    pub contradictory: bool,
    pub mixed_coverage: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            seed: 1337,
            mode: "safe".into(),
            symbols: Symbols::default(),
            naming: Naming::default(),
        }
    }
}
impl Default for Symbols {
    fn default() -> Self {
        Self {
            functions: true,
            globals: true,
            aliases: false,
        }
    }
}
impl Default for Naming {
    fn default() -> Self {
        Self {
            strategy: "semantic".into(),
            category: "mixed".into(),
            min_tokens: 2,
            max_tokens: None,
            prefix: String::new(),
            suffix: String::new(),
            contradictory: false,
            mixed_coverage: "all".into(),
        }
    }
}

#[derive(Debug)]
pub struct ConfigError(pub String);
impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ConfigError {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    mislead: Config,
}

impl Config {
    pub fn from_yaml(input: &str) -> Result<Self, ConfigError> {
        let doc: Document =
            serde_saphyr::from_str(input).map_err(|e| ConfigError(format!("invalid YAML: {e}")))?;
        Ok(doc.mislead)
    }
    pub fn validate(&self) -> Result<(), ConfigError> {
        let fail = |s: &str| Err(ConfigError(s.into()));
        let n = &self.naming;
        if !CATEGORIES.contains(&n.category.as_str()) {
            return fail("unknown category; use --list-categories");
        }
        if !["semantic", "random"].contains(&n.strategy.as_str()) {
            return fail("strategy must be semantic or random");
        }
        if !["all", "bounded"].contains(&n.mixed_coverage.as_str()) {
            return fail("mixed_coverage must be all or bounded");
        }
        if !["safe", "extended", "experimental"].contains(&self.mode.as_str()) {
            return fail("mode must be safe, extended, or experimental");
        }
        if self.mode == "safe" && self.symbols.aliases {
            return fail("alias renaming requires --mode extended or experimental");
        }
        if self.mode == "experimental" && !self.symbols.aliases {
            return fail("experimental mode requires an explicitly enabled research transformation (aliases)");
        }
        let max = n.max_tokens.unwrap_or(5);
        if n.min_tokens < 1 || max < n.min_tokens || max > 12 {
            return fail("token bounds must satisfy 1 <= min_tokens <= max_tokens <= 12");
        }
        if n.contradictory && n.strategy == "random" {
            return fail("contradictory naming requires the semantic strategy");
        }
        if n.contradictory && max < 3 {
            return fail("contradictory semantic names require at least three tokens");
        }
        let valid = |s: &str| s.bytes().all(|ch| ch.is_ascii_alphanumeric() || ch == b'_');
        if !valid(&n.prefix)
            || !valid(&n.suffix)
            || n.prefix.as_bytes().first().is_some_and(u8::is_ascii_digit)
        {
            return fail("prefix and suffix must contain only ASCII identifier characters, and prefix must not start with a digit");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_defaults_and_rejects_unknown() {
        let c = Config::from_yaml("mislead:\n  naming:\n    category: medical\n").unwrap();
        assert_eq!(c.seed, 1337);
        assert_eq!(c.naming.category, "medical");
        assert!(c.validate().is_ok());
        assert!(Config::from_yaml("mislead:\n  surprise: true\n").is_err());
    }
}
