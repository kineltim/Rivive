//! DDNet's index is sorted by native language name. Persist paths, never indices.
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Locale(pub(super) usize);

pub(super) struct Entry {
    pub name: &'static str,
    pub path: &'static str,
    pub country: i32,
    tags: &'static str,
    source: &'static str,
    translations: OnceLock<Dictionary>,
}

include!(concat!(env!("OUT_DIR"), "/languages.rs"));

impl Locale {
    pub fn all() -> &'static [Entry] {
        &CATALOG
    }
    pub fn entry(self) -> &'static Entry {
        &CATALOG[self.0]
    }
    pub fn legacy(ru: bool) -> Self {
        if ru { Self::RUSSIAN } else { Self::ENGLISH }
    }
    pub fn is_russian(self) -> bool {
        self == Self::RUSSIAN
    }
    pub fn is_english(self) -> bool {
        self == Self::ENGLISH
    }
    fn dictionary(self) -> &'static Dictionary {
        let entry = self.entry();
        entry.translations.get_or_init(|| Dictionary::load(entry))
    }
    pub fn translation_credits(self) -> &'static str {
        // Credit the authors named in each DDNet catalog, including Russian.
        self.dictionary().translate(
            "Translation credits: Add your own name here when you update translations",
            "English translation by the DDNet Team",
        )
    }
    pub fn in_context(
        self,
        context: &'static str,
    ) -> impl Fn(&'static str, &'static str) -> &'static str {
        move |en, ru| {
            if self.is_english() {
                return en;
            }
            if self.is_russian() {
                return ru;
            }
            self.dictionary().translate(context, en)
        }
    }
    pub fn parse(input: &str) -> Option<Self> {
        let value = input.trim().to_lowercase();
        let stem = value.strip_prefix("languages/").unwrap_or(&value);
        let stem = stem.strip_suffix(".txt").unwrap_or(stem);
        if value.is_empty() || stem == "english" {
            return Some(Self::ENGLISH);
        }
        if let Some(i) = CATALOG.iter().position(|e| {
            e.name.to_lowercase() == value
                || (!stem.is_empty()
                    && e.path
                        .strip_prefix("languages/")
                        .and_then(|s| s.strip_suffix(".txt"))
                        == Some(stem))
        }) {
            return Some(Self(i));
        }
        let tag = value.split(['.', '@']).next()?.replace('_', "-");
        let find = |s: &str| {
            CATALOG
                .iter()
                .position(|e| e.tags.split(';').any(|t| t.eq_ignore_ascii_case(s)))
                .map(Self)
        };
        find(&tag).or_else(|| {
            let base = tag.split('-').next()?;
            if tag.contains('/') || value.ends_with(".txt") {
                return None;
            }
            match base {
                "zh" => find("zh-Hans"),
                "sr" => find("sr-Cyrl"),
                _ => find(base),
            }
        })
    }
}

type Labels = HashMap<&'static str, &'static str>;
#[derive(Default)]
struct Dictionary {
    exact: Labels,
    contextual: HashMap<&'static str, Labels>,
    normalized: HashMap<String, &'static str>,
    cached: Mutex<Labels>,
}
fn normalize(key: &str) -> String {
    key.trim_end_matches([':', '.', '…', ' '])
        .to_ascii_lowercase()
}
impl Dictionary {
    fn load(entry: &Entry) -> Self {
        let mut result = Self::default();
        let mut lines = entry
            .source
            .lines()
            .filter(|s| !s.is_empty() && !s.starts_with('#'));
        while let Some(mut key) = lines.next() {
            let context = key.strip_prefix('[').and_then(|s| s.strip_suffix(']'));
            if context.is_some() {
                let Some(next) = lines.next() else { break };
                key = next;
            }
            let Some(value) = lines.next().and_then(|s| s.strip_prefix("== ")) else {
                continue;
            };
            let value = if value.is_empty() { key } else { value };
            if let Some(context) = context {
                result
                    .contextual
                    .entry(context)
                    .or_default()
                    .insert(key, value);
                continue;
            }
            result.exact.insert(key, value);
            result.normalized.entry(normalize(key)).or_insert(value);
        }
        if entry.tags == "uk" {
            for line in include_str!("../../assets/ukrainian.tsv").lines() {
                let (key, value) = line.split_once('\t').unwrap();
                result.exact.insert(key, value);
            }
        }
        for line in include_str!("../../assets/language-aliases.tsv").lines() {
            let (alias, key) = line.split_once('\t').unwrap();
            if let Some(&translation) = result.exact.get(key) {
                result.exact.entry(alias).or_insert(translation);
            }
        }
        result
    }
    fn translate(&self, context: &str, en: &'static str) -> &'static str {
        if !context.is_empty()
            && let Some(value) = self
                .contextual
                .get(context)
                .and_then(|labels| labels.get(en))
        {
            return value;
        }
        if let Some(value) = self.exact.get(en) {
            return value;
        }
        // Only static UI labels enter this cache. Preserve Rivive's key hints.
        let mut cache = self.cached.lock().unwrap();
        cache.entry(en).or_insert_with(|| {
            let label = en.split_once("  ").map_or(en, |(s, _)| s);
            let Some(&value) = self
                .exact
                .get(label)
                .or_else(|| self.normalized.get(&normalize(label)))
            else {
                return en;
            };
            let suffix = &en[label.len()..];
            if suffix.is_empty() {
                value
            } else {
                format!("{value}{suffix}").leak()
            }
        })
    }
}

pub(super) fn language(locale: Locale) -> impl Fn(&'static str, &'static str) -> &'static str {
    locale.in_context("")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_roundtrips() {
        assert_eq!(CATALOG.len(), 39);
        for (i, e) in CATALOG.iter().enumerate() {
            assert_eq!(Locale::parse(e.path), Some(Locale(i)));
            assert_eq!(Locale::parse(e.name), Some(Locale(i)));
            for tag in e.tags.split(';') {
                assert_eq!(Locale::parse(tag), Some(Locale(i)));
            }
            if !e.path.is_empty() {
                assert!(Dictionary::load(e).exact.len() > 100, "{}", e.name);
            }
        }
        assert_eq!(
            Locale::parse("zh_TW.UTF-8"),
            Locale::parse("traditional_chinese")
        );
        assert_eq!(
            Locale::parse("pt_BR"),
            Locale::parse("brazilian_portuguese")
        );
        assert_eq!(Locale::parse("../russian.txt"), None);
    }
    #[test]
    fn credits_match_the_selected_catalog() {
        let english = Locale::ENGLISH.translation_credits();
        assert_eq!(english, "English translation by the DDNet Team");
        for (i, entry) in CATALOG.iter().enumerate() {
            if !entry.path.is_empty() {
                let credits = Locale(i).translation_credits();
                assert_ne!(credits, english, "{}", entry.name);
                assert!(
                    entry
                        .source
                        .lines()
                        .any(|line| line.strip_prefix("== ") == Some(credits))
                );
            }
        }
    }
    #[test]
    fn ukrainian_labels_and_fallback() {
        let tr = language(Locale::parse("uk_UA.UTF-8").unwrap());
        assert_eq!(tr("Settings", "Настройки"), "Налаштування");
        assert_eq!(tr("Settings  F1", ""), "Налаштування  F1");
        assert_eq!(tr("Rivive-only", ""), "Rivive-only");
    }
    #[test]
    fn contextual_labels_do_not_leak_into_other_controls() {
        let uk = Locale::parse("uk").unwrap();
        assert_eq!(uk.in_context("Start menu")("Play", ""), "Грати");
        assert_eq!(uk.in_context("Show name plates")("Own", ""), "Свій");
        assert_eq!(
            uk.in_context("Show players' key presses")("Own", ""),
            "Свої"
        );
        assert_eq!(language(uk)("Own", ""), "Own");
        let pl = Locale::parse("pl").unwrap();
        assert_eq!(language(pl)("All", ""), "Wszyscy");
        assert_eq!(pl.in_context("Show name plates")("All", ""), "Wszystkich");
        assert_eq!(pl.in_context("Other")("All", ""), "Wszyscy");
        assert_eq!(pl.in_context("Other")("Rivive-only", ""), "Rivive-only");
    }
}
