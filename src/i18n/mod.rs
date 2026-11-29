//! Többnyelvűség (hu / uk / en) – fordítási kulcstár és súgók.
//!
//! Minden felhasználónak megjelenő szöveg ebből a modulból származik, így a
//! három nyelv mindig együtt, egymás mellett, egy helyen karbantartható.

pub mod catalog;
pub mod messages;

use serde::{Deserialize, Serialize};

/// Támogatott nyelvek: magyar, ukrán, angol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Hu,
    Uk,
    En,
}

impl Language {
    pub const ALL: [Language; 3] = [Language::Hu, Language::Uk, Language::En];

    pub fn code(&self) -> &'static str {
        match self {
            Language::Hu => "hu",
            Language::Uk => "uk",
            Language::En => "en",
        }
    }

    /// A nyelv saját neve (nyelvváltóhoz).
    pub fn native_name(&self) -> &'static str {
        match self {
            Language::Hu => "Magyar",
            Language::Uk => "Українська",
            Language::En => "English",
        }
    }

    /// A HTML `lang` attribútum értéke.
    pub fn html_lang(&self) -> &'static str {
        match self {
            Language::Hu => "hu-HU",
            Language::Uk => "uk-UA",
            Language::En => "en",
        }
    }

    /// Rövid zászló-emoji a nyelvváltóhoz.
    pub fn flag(&self) -> &'static str {
        match self {
            Language::Hu => "🇭🇺",
            Language::Uk => "🇺🇦",
            Language::En => "🇬🇧",
        }
    }

    /// Elfogad `hu`/`uk`/`en`, `hu-HU`/`uk-UA`/`en-US` és név szerinti értékeket.
    pub fn parse(value: &str) -> Option<Self> {
        let v = value.trim().to_ascii_lowercase();
        let head = v.split(['-', '_']).next().unwrap_or("");
        match head {
            "hu" | "magyar" | "hungarian" => Some(Language::Hu),
            "uk" | "ua" | "ukranian" | "ukrainian" | "українська" => Some(Language::Uk),
            "en" | "english" => Some(Language::En),
            _ => None,
        }
    }

    /// Nyelv feloldása `Accept-Language` fejlécből, súlyozás figyelembevételével.
    pub fn from_accept_language(header: &str) -> Option<Self> {
        let mut best: Option<(f32, Language)> = None;
        for part in header.split(',') {
            let mut bits = part.split(';');
            let tag = bits.next().unwrap_or("").trim();
            let q = bits
                .find_map(|p| {
                    p.trim()
                        .strip_prefix("q=")
                        .and_then(|v| v.parse::<f32>().ok())
                })
                .unwrap_or(1.0);
            if let Some(lang) = Language::parse(tag) {
                if best.map(|(bq, _)| q > bq).unwrap_or(true) {
                    best = Some((q, lang));
                }
            }
        }
        best.map(|(_, l)| l)
    }
}

impl std::fmt::Display for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

/// Háromnyelvű szöveg egy csomagban (kategória- és válaszüzenetekhez).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Text {
    pub hu: String,
    pub uk: String,
    pub en: String,
}

impl Text {
    pub fn new(hu: impl Into<String>, uk: impl Into<String>, en: impl Into<String>) -> Self {
        Self {
            hu: hu.into(),
            uk: uk.into(),
            en: en.into(),
        }
    }

    pub fn get(&self, lang: Language) -> &str {
        match lang {
            Language::Hu => &self.hu,
            Language::Uk => &self.uk,
            Language::En => &self.en,
        }
    }
}

/// Fordítás lekérdezése az aktuális nyelven.
pub fn t(lang: Language, key: &str) -> &'static str {
    messages::translate(lang, key)
}

/// Fordítás lekérdezése `&str` nyelvkód alapján (ismeretlen kód → magyar).
pub fn t_code(code: &str, key: &str) -> &'static str {
    messages::translate(Language::parse(code).unwrap_or_default(), key)
}

/// A nyelvváltóhoz szükséges lista (kód, saját név, zászló).
pub fn language_options() -> Vec<(&'static str, &'static str, &'static str)> {
    Language::ALL
        .iter()
        .map(|l| (l.code(), l.native_name(), l.flag()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_language_codes() {
        assert_eq!(Language::parse("hu"), Some(Language::Hu));
        assert_eq!(Language::parse("UK"), Some(Language::Uk));
        assert_eq!(Language::parse("en-US"), Some(Language::En));
        assert_eq!(Language::parse("de"), None);
    }

    #[test]
    fn respects_quality_weights() {
        let header = "en;q=0.3, uk;q=0.9, hu;q=0.5";
        assert_eq!(Language::from_accept_language(header), Some(Language::Uk));
    }

    #[test]
    fn every_key_translates_to_all_three_languages() {
        // A `match` ágak fallback értékei: ha egy kulcs hiányzik a táblából,
        // ezt kapjuk vissza, és a teszt elbukik.
        let fallbacks = [
            (Language::Hu, "Ismeretlen hiba."),
            (Language::Uk, "Невідома помилка."),
            (Language::En, "Unknown error."),
        ];

        for key in messages::ALL_KEYS {
            for (lang, fallback) in fallbacks {
                let value = t(lang, key);
                assert!(
                    !value.trim().is_empty(),
                    "üres fordítás: {key} / {}",
                    lang.code()
                );
                assert!(
                    value != fallback,
                    "hiányzó fordítás (fallback találat): {key} / {}",
                    lang.code()
                );
            }
        }
    }

    #[test]
    fn category_catalog_covers_spec_prefixes() {
        assert_eq!(catalog::CATEGORY_PREFIXES.len(), 22);
        for (prefix, hu, uk, en) in catalog::CATEGORY_PREFIXES {
            assert!(!prefix.is_empty());
            assert!(!hu.is_empty() && !uk.is_empty() && !en.is_empty());
            assert!(
                catalog::lookup(prefix).is_some(),
                "hiányzó kategória: {prefix}"
            );
        }
    }
}
