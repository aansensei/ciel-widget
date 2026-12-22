use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Vi,
    En,
}

/// Process-wide UI language, read by every user facing string built in Rust.
static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set(language: Language) {
    ENGLISH.store(language == Language::En, Ordering::Relaxed);
}

pub fn is_english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub fn tr(vi: &'static str, en: &'static str) -> &'static str {
    if is_english() {
        en
    } else {
        vi
    }
}
