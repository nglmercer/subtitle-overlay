//! The interface language is independent of the detected speech language.
//! A single setting serves GTK, the D-Bus tray and the worker threads.
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "system")]
    System,
    #[serde(rename = "en")]
    English,
    #[serde(rename = "es")]
    Spanish,
}

static SPANISH: AtomicBool = AtomicBool::new(false);

impl Language {
    fn from_preferences(preferences: &str) -> Self {
        for locale in preferences.split(':') {
            let code = locale
                .trim()
                .split(['_', '-', '.', '@'])
                .next()
                .unwrap_or("");
            if code.eq_ignore_ascii_case("es") {
                return Self::Spanish;
            }
            if code.eq_ignore_ascii_case("en") {
                return Self::English;
            }
        }
        Self::English
    }

    pub fn activate(self) {
        let language = match self {
            Self::System => ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
                .into_iter()
                .filter_map(|key| std::env::var(key).ok())
                .find(|s| !s.trim().is_empty())
                .map_or(Self::English, |s| Self::from_preferences(&s)),
            explicit => explicit,
        };
        SPANISH.store(language == Self::Spanish, Ordering::Relaxed);
    }
}

pub fn tr(en: &'static str, es: &'static str) -> &'static str {
    if SPANISH.load(Ordering::Relaxed) {
        es
    } else {
        en
    }
}

#[cfg(test)]
mod tests {
    use super::Language::*;
    #[test]
    fn language_preferences() {
        for input in ["es_PE.UTF-8", "es-ES", "ES", "fr:es:en"] {
            assert_eq!(super::Language::from_preferences(input), Spanish);
        }
        for input in ["en_US", "en:es", "fr_FR", "C.UTF-8", "estonian"] {
            assert_eq!(super::Language::from_preferences(input), English);
        }
    }
}
