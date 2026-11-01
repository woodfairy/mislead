use std::collections::HashSet;

use crate::config::{Config, ConfigError};

use crate::labels::{dictionary, CATEGORY_ORDER};

fn fitting_phrases(category: &str, config: &Config) -> Result<Vec<&'static str>, ConfigError> {
    let naming = &config.naming;
    let reserved = if naming.contradictory { 2 } else { 0 };
    let minimum = naming.min_tokens.saturating_sub(reserved).max(1) as usize;
    let maximum = (naming.max_tokens.unwrap_or(5) - reserved) as usize;
    let phrases =
        dictionary(category).ok_or_else(|| ConfigError(format!("unknown category: {category}")))?;
    let choices: Vec<_> = phrases
        .iter()
        .copied()
        .filter(|phrase| (minimum..=maximum).contains(&phrase.split('_').count()))
        .collect();
    if choices.is_empty() {
        return Err(ConfigError(format!(
            "no {category} label fits the requested token bounds"
        )));
    }
    let preferred_minimum = minimum.max(3.min(maximum));
    let preferred: Vec<_> = choices
        .iter()
        .copied()
        .filter(|phrase| phrase.split('_').count() >= preferred_minimum)
        .collect();
    Ok(if preferred.is_empty() {
        choices
    } else {
        preferred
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

pub struct GeneratedName {
    pub name: String,
    pub category: Option<String>,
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
        }
        if naming.strategy == "semantic" && eligible_symbols > 0 {
            if naming.category == "mixed" {
                for category in mixed.iter().take(eligible_symbols) {
                    fitting_phrases(category, config)?;
                }
            } else {
                fitting_phrases(&naming.category, config)?;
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

    pub fn next_name(
        &mut self,
        occupied: &mut HashSet<Vec<u8>>,
    ) -> Result<GeneratedName, ConfigError> {
        let naming = &self.config.naming;
        let max = naming.max_tokens.unwrap_or(5);
        if !self.mixed.is_empty() && naming.mixed_coverage == "all" {
            if self.remaining_symbols == 0 {
                return Err(ConfigError("naming plan exhausted".into()));
            }
            self.remaining_symbols -= 1;
        }
        let category = if naming.strategy == "random" {
            None
        } else if naming.category == "mixed" {
            let category = self.mixed[self.mixed_index % self.mixed.len()];
            self.mixed_index += 1;
            Some(category)
        } else {
            Some(naming.category.as_str())
        };
        let mut components = Vec::new();
        if let Some(category) = category {
            let choices = fitting_phrases(category, self.config)?;
            if naming.contradictory {
                let pair = if self.random.next() & 1 == 0 {
                    ["silent", "loud"]
                } else {
                    ["absent", "present"]
                };
                components.extend(pair.into_iter().map(str::to_owned));
            }
            components.extend(
                choices[(self.random.next() % choices.len() as u64) as usize]
                    .split('_')
                    .map(str::to_owned),
            );
        } else {
            let count = naming.min_tokens
                + (self.random.next() % (max - naming.min_tokens + 1) as u64) as u32;
            for _ in 0..count {
                let mut word = String::from("r");
                for _ in 0..8 {
                    word.push((b'a' + (self.random.next() % 26) as u8) as char);
                }
                components.push(word);
            }
        }
        let mut name = naming.prefix.clone();
        if !name.is_empty() && !name.ends_with('_') {
            name.push('_');
        }
        name.push_str(&components.join("_"));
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
            name = format!("{base}x{suffix}");
        }
        occupied.insert(name.as_bytes().to_vec());
        Ok(GeneratedName {
            name,
            category: category.map(str::to_owned),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mixed_names_cover_categories_without_mixing_them() {
        let c = Config::default();
        let mut names = NameGenerator::new(&c, CATEGORY_ORDER.len()).unwrap();
        let mut seen = HashSet::new();
        for _ in CATEGORY_ORDER {
            let generated = names.next_name(&mut HashSet::new()).unwrap();
            let category = generated.category.unwrap();
            assert!(dictionary(&category)
                .unwrap()
                .iter()
                .any(|phrase| generated.name == *phrase
                    || generated.name.ends_with(&format!("_{phrase}"))));
            seen.insert(category);
        }
        assert_eq!(seen.len(), CATEGORY_ORDER.len());
    }
    #[test]
    fn individual_strategies_preserve_seeded_output() {
        let mut c = Config::default();
        c.naming.category = "biological".into();
        let first = NameGenerator::new(&c, 1)
            .unwrap()
            .next_name(&mut HashSet::new())
            .unwrap();
        let second = NameGenerator::new(&c, 1)
            .unwrap()
            .next_name(&mut HashSet::new())
            .unwrap();
        assert_eq!(first.name, second.name);
        assert_eq!(first.category.as_deref(), Some("biological"));
        c.naming.strategy = "random".into();
        assert_eq!(
            NameGenerator::new(&c, 1)
                .unwrap()
                .next_name(&mut HashSet::new())
                .unwrap()
                .name,
            "rjsykljxo_rblqgzfoo_rifxvejcl_rrtaelnzi_rshafwyrn"
        );
    }
    #[test]
    fn bounded_and_all_respect_small_token_limits() {
        let mut c = Config::default();
        c.naming.min_tokens = 1;
        c.naming.max_tokens = Some(1);
        assert!(NameGenerator::new(&c, 1).is_ok());
        c.naming.mixed_coverage = "bounded".into();
        let name = NameGenerator::new(&c, 1)
            .unwrap()
            .next_name(&mut HashSet::new())
            .unwrap()
            .name;
        assert!(dictionary("political_sensitive")
            .unwrap()
            .contains(&name.as_str()));
    }

    #[test]
    fn collision_suffix_does_not_add_a_token() {
        let mut c = Config::default();
        c.naming.category = "biological".into();
        c.naming.min_tokens = 1;
        c.naming.max_tokens = Some(1);
        let mut generator = NameGenerator::new(&c, 3).unwrap();
        let mut occupied = HashSet::new();
        let first = generator.next_name(&mut occupied).unwrap().name;
        let second = generator.next_name(&mut occupied).unwrap().name;
        assert_ne!(first, second);
        assert_eq!(first.split('_').count(), 1);
        assert_eq!(second.split('_').count(), 1);
    }

    #[test]
    fn collision_suffix_preserves_years() {
        let mut c = Config::default();
        c.naming.category = "political_sensitive".into();
        c.naming.max_tokens = Some(4);
        let (seed, base) = (0..1000)
            .find_map(|seed| {
                c.seed = seed;
                let name = NameGenerator::new(&c, 1)
                    .unwrap()
                    .next_name(&mut HashSet::new())
                    .unwrap()
                    .name;
                name.ends_with("_1989").then_some((seed, name))
            })
            .expect("1989 label is selectable");
        c.seed = seed;
        let mut occupied = HashSet::from([base.as_bytes().to_vec()]);
        let next = NameGenerator::new(&c, 1)
            .unwrap()
            .next_name(&mut occupied)
            .unwrap()
            .name;
        assert_eq!(next, format!("{base}x1"));
        assert_eq!(next.split('_').count(), base.split('_').count());
    }

    #[test]
    fn configured_affixes_are_outside_the_generated_token_limit() {
        let mut c = Config::default();
        c.naming.category = "biological".into();
        c.naming.min_tokens = 1;
        c.naming.max_tokens = Some(1);
        c.naming.prefix = "tenant_id_".into();
        c.naming.suffix = "_source".into();
        let name = NameGenerator::new(&c, 1)
            .unwrap()
            .next_name(&mut HashSet::new())
            .unwrap()
            .name;
        assert_eq!(name, "tenant_id_anthrax_source");
    }

    #[test]
    fn default_labels_are_specific_and_each_category_has_variety() {
        for category in CATEGORY_ORDER {
            let phrases = dictionary(category).unwrap();
            assert!(phrases.len() >= 25, "{category} needs a varied dictionary");
            let mut seen = HashSet::new();
            for seed in 0..64 {
                let mut c = Config {
                    seed,
                    ..Config::default()
                };
                c.naming.category = (*category).into();
                let name = NameGenerator::new(&c, 1)
                    .unwrap()
                    .next_name(&mut HashSet::new())
                    .unwrap()
                    .name;
                assert!(name.split('_').count() >= 3, "{category}: {name}");
                assert!(phrases.contains(&name.as_str()));
                seen.insert(name);
            }
            assert!(seen.len() >= 8, "{category} lacks variety: {}", seen.len());
        }
    }

    #[test]
    fn impossible_semantic_bounds_are_rejected_without_filler() {
        let mut c = Config::default();
        c.naming.category = "biological".into();
        c.naming.min_tokens = 8;
        c.naming.max_tokens = Some(8);
        assert!(NameGenerator::new(&c, 1).is_err());
    }
}
