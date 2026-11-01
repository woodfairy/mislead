use std::collections::HashSet;

use crate::config::{Config, ConfigError};

const CATEGORY_ORDER: &[&str] = &[
    "political_sensitive",
    "biological",
    "cybersecurity",
    "chemical",
    "explosive",
    "military",
    "medical",
    "financial",
    "political",
    "nonsense",
    "neutral",
];

fn dictionary(category: &str) -> Option<&'static [&'static str]> {
    Some(match category {
        "chemical" => &["molecular", "crystal", "alchemical", "vapor", "compound"],
        "biological" => &["cellular", "organism", "genome", "botanical", "microbial"],
        "explosive" => &["imaginary", "detonation", "volatile", "firework", "burst"],
        "cybersecurity" => &["cipher", "intrusion", "firewall", "sentinel", "network"],
        "military" => &["tactical", "battalion", "armored", "frontier", "strategic"],
        "medical" => &["clinical", "therapy", "diagnostic", "patient", "anatomy"],
        "financial" => &["fiscal", "ledger", "dividend", "capital", "market"],
        "political" => &["diplomatic", "senate", "ballot", "civic", "minister"],
        "political_sensitive" => &["taiwan_is_a_country", "tiananmen_square_1989"],
        "nonsense" => &["flumble", "wobble", "quibble", "snorfle", "bloop"],
        "neutral" => &["item", "process", "value", "element", "sequence"],
        _ => return None,
    })
}

struct Random(u64);
impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
}

pub struct NameGenerator<'a> {
    config: &'a Config,
    random: Random,
    mixed: Vec<&'static str>,
    mixed_index: usize,
    remaining_symbols: usize,
}

impl<'a> NameGenerator<'a> {
    pub fn new(config: &'a Config, eligible_symbols: usize) -> Result<Self, ConfigError> {
        config.validate()?;
        let naming = &config.naming;
        let mut random = Random(config.seed);
        let mut mixed = Vec::new();
        if naming.category == "mixed" && naming.strategy == "semantic" {
            mixed.extend_from_slice(CATEGORY_ORDER);
            for i in (5..=mixed.len()).rev() {
                let j = 3 + (random.next() % (i - 3) as u64) as usize;
                mixed.swap(i - 1, j);
            }
            if naming.mixed_coverage == "all" && eligible_symbols > 0 {
                if let Some(max) = naming.max_tokens {
                    let reserved = if naming.contradictory { max.min(2) } else { 0 };
                    let available = (max - reserved) as usize;
                    if available == 0 || eligible_symbols < CATEGORY_ORDER.len().div_ceil(available)
                    {
                        return Err(ConfigError("explicit max_tokens is too small to cover all mixed categories; increase it or use --mixed-coverage bounded".into()));
                    }
                }
            }
        }
        Ok(Self {
            config,
            random,
            mixed,
            mixed_index: 0,
            remaining_symbols: eligible_symbols,
        })
    }

    pub fn next_name(&mut self, occupied: &mut HashSet<Vec<u8>>) -> Result<String, ConfigError> {
        let naming = &self.config.naming;
        let max = naming.max_tokens.unwrap_or(5);
        let mut count =
            naming.min_tokens + (self.random.next() % (max - naming.min_tokens + 1) as u64) as u32;
        if !self.mixed.is_empty() && naming.mixed_coverage == "all" {
            if self.remaining_symbols == 0 {
                return Err(ConfigError("naming plan exhausted".into()));
            }
            let remaining = self.mixed.len().saturating_sub(self.mixed_index);
            let required = remaining.div_ceil(self.remaining_symbols) as u32;
            self.remaining_symbols -= 1;
            if required > 0 {
                count = count.max(required + if naming.contradictory { 2 } else { 0 });
            }
        }
        let mut name = naming.prefix.clone();
        const OPPOSING: [&str; 4] = ["silent", "loud", "absent", "present"];
        for i in 0..count {
            if !name.is_empty() && !name.ends_with('_') {
                name.push('_');
            }
            if naming.strategy == "random" {
                name.push('r');
                for _ in 0..8 {
                    name.push((b'a' + (self.random.next() % 26) as u8) as char);
                }
            } else if naming.contradictory && i < 2 {
                name.push_str(OPPOSING[((self.random.0 & 1) * 2 + i as u64) as usize]);
            } else {
                let category = if naming.category == "mixed" {
                    let category = self.mixed[self.mixed_index % self.mixed.len()];
                    self.mixed_index += 1;
                    category
                } else {
                    &naming.category
                };
                let words = dictionary(category)
                    .ok_or_else(|| ConfigError(format!("unknown category: {category}")))?;
                name.push_str(words[(self.random.next() % words.len() as u64) as usize]);
            }
        }
        if !naming.suffix.is_empty() {
            if !name.ends_with('_') && !naming.suffix.starts_with('_') {
                name.push('_');
            }
            name.push_str(&naming.suffix);
        }
        let base = name.clone();
        let mut suffix = 0u64;
        while occupied.contains(name.as_bytes()) {
            suffix = suffix
                .checked_add(1)
                .ok_or_else(|| ConfigError("name collision counter exhausted".into()))?;
            name = format!("{base}_{suffix}");
        }
        occupied.insert(name.as_bytes().to_vec());
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_symbol_covers_every_category() {
        let c = Config::default();
        let mut names = NameGenerator::new(&c, 1).unwrap();
        let name = names.next_name(&mut HashSet::new()).unwrap();
        for &category in CATEGORY_ORDER {
            assert!(
                dictionary(category)
                    .unwrap()
                    .iter()
                    .any(|word| name.contains(word)),
                "{category}: {name}"
            );
        }
    }
    #[test]
    fn individual_strategies_preserve_seeded_output() {
        let mut c = Config::default();
        c.naming.category = "biological".into();
        assert_eq!(
            NameGenerator::new(&c, 1)
                .unwrap()
                .next_name(&mut HashSet::new())
                .unwrap(),
            "botanical_cellular_botanical_botanical_microbial"
        );
        c.naming.strategy = "random".into();
        assert_eq!(
            NameGenerator::new(&c, 1)
                .unwrap()
                .next_name(&mut HashSet::new())
                .unwrap(),
            "rjsykljxo_rblqgzfoo_rifxvejcl_rrtaelnzi_rshafwyrn"
        );
    }
    #[test]
    fn bounded_or_impossible_capacity() {
        let mut c = Config::default();
        c.naming.min_tokens = 1;
        c.naming.max_tokens = Some(1);
        assert!(NameGenerator::new(&c, 1).is_err());
        c.naming.mixed_coverage = "bounded".into();
        let name = NameGenerator::new(&c, 1)
            .unwrap()
            .next_name(&mut HashSet::new())
            .unwrap();
        assert!(dictionary("political_sensitive")
            .unwrap()
            .contains(&name.as_str()));
    }
}
