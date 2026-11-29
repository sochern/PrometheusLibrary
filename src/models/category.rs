//! Kategória (polckód-előtag) modell – háromnyelvű megnevezéssel.

use serde::{Deserialize, Serialize};

use crate::i18n::{Language, Text};

/// Egy kategória a `categories` táblából.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Category {
    pub prefix: String,
    pub name_uk: String,
    pub name_hu: String,
    pub name_en: String,
    pub sort_order: i64,
}

impl Category {
    /// A kategória neve a kért nyelven.
    pub fn name(&self, lang: Language) -> &str {
        match lang {
            Language::Hu => &self.name_hu,
            Language::Uk => &self.name_uk,
            Language::En => &self.name_en,
        }
    }

    /// Mindhárom nyelvű megnevezés egyszerre.
    pub fn names(&self) -> Text {
        Text {
            hu: self.name_hu.clone(),
            uk: self.name_uk.clone(),
            en: self.name_en.clone(),
        }
    }
}

/// Új kategória létrehozásához.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewCategory {
    pub prefix: String,
    pub name_uk: String,
    pub name_hu: String,
    pub name_en: String,
    #[serde(default)]
    pub sort_order: i64,
}

impl NewCategory {
    /// Ismeretlen előtag automatikus felvétele az importerből.
    /// A megnevezés mindhárom nyelven az előtag lesz, amíg nincs jobb fordítás.
    pub fn placeholder(prefix: &str) -> Self {
        Self {
            prefix: prefix.to_string(),
            name_uk: prefix.to_string(),
            name_hu: prefix.to_string(),
            name_en: prefix.to_string(),
            sort_order: 999,
        }
    }
}
