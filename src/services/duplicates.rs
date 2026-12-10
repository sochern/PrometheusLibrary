//! Duplum-ellenőrzés új könyv felvételekor.
//!
//! A cél nem a felvétel megakadályozása (egy címből több példány is létezhet),
//! hanem figyelmeztetés, mielőtt véletlenül másodpéldány születik. A találatok:
//!
//! * `isbn` – azonos ISBN (a 10 és 13 jegyű alak, kötőjelek és szóközök
//!   különbsége nem számít: `5-308-00287-8` ≙ `978-5-308-00287-1`);
//! * `title_exact` – azonos cím (kis/nagybetű, írásjelek, ékezetek nélkül);
//! * `title_similar` – hasonló cím (a szavak legalább 70%-a közös), de csak ha a
//!   szerzők nem zárják ki egymást.
//!
//! Az adatbázis sémáját nem érinti: a meglévő oszlopokon és a `books_fts` indexen dolgozik.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::error::AppResult;
use crate::models::Book;

/// Legfeljebb ennyi találatot adunk vissza.
const MAX_MATCHES: usize = 5;
/// Ennyi közös szóaránytól (Jaccard) számít a cím hasonlónak.
const SIMILARITY_THRESHOLD: f64 = 0.7;

const BOOK_COLUMNS: &str =
    "id, legacy_id, title, author, publisher, publish_year, publish_date_raw,
        page_count, illustrator, isbn, note, location_code, category_prefix,
        status, created_at, updated_at";

/// Mit ellenőrzünk.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct DuplicateQuery {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub isbn: Option<String>,
    /// Szerkesztésnél a saját példány kizárására.
    #[serde(default)]
    pub exclude_id: Option<i64>,
}

/// Egy hasonló könyv a találat okával.
#[derive(Debug, Clone, Serialize)]
pub struct DuplicateMatch {
    pub book: Book,
    /// `isbn`, `title_exact` vagy `title_similar`.
    pub reason: &'static str,
    pub score: f64,
    /// `Some(true)` azonos, `Some(false)` más szerző; `None`, ha valamelyik oldalon nincs szerző.
    pub same_author: Option<bool>,
}

// ---------------------------------------------------------------------------
// Tiszta (adatbázis nélküli) segédfüggvények
// ---------------------------------------------------------------------------

/// Gyakori latin ékezetek és a `ё` lehántása az összehasonlításhoz.
fn fold_char(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'ő' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'ű' => 'u',
        'ё' => 'е',
        other => other,
    }
}

/// Kisbetűs, írásjelek és ékezetek nélküli, szóközökkel tagolt alak.
pub fn normalize_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_space = true;
    for c in input.chars().flat_map(|c| c.to_lowercase()) {
        let c = fold_char(c);
        if c.is_alphanumeric() {
            out.push(c);
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim_end().to_string()
}

fn token_set(normalized: &str) -> HashSet<&str> {
    normalized.split_whitespace().collect()
}

fn jaccard(a: &HashSet<&str>, b: &HashSet<&str>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let common = a.intersection(b).count() as f64;
    let total = a.union(b).count() as f64;
    common / total
}

/// Az ISBN összehasonlítható kulcsa: a 978-as ISBN-13 és az ISBN-10 közös,
/// 9 jegyű magja; egyéb (de legalább 8 karakteres) azonosító teljes alakja.
pub fn isbn_key(isbn: &str) -> Option<String> {
    let norm: String = isbn
        .chars()
        .filter(|c| c.is_ascii_digit() || matches!(c, 'x' | 'X'))
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if norm.len() == 13 && norm.starts_with("978") {
        Some(norm[3..12].to_string())
    } else if norm.len() == 10 {
        Some(norm[..9].to_string())
    } else if norm.len() >= 8 {
        Some(norm)
    } else {
        None
    }
}

fn same_author(a: &str, b: &str) -> bool {
    let (a, b) = (normalize_text(a), normalize_text(b));
    let ta: HashSet<&str> = token_set(&a)
        .into_iter()
        .filter(|t| t.chars().count() >= 2)
        .collect();
    let tb: HashSet<&str> = token_set(&b)
        .into_iter()
        .filter(|t| t.chars().count() >= 2)
        .collect();
    ta.intersection(&tb).next().is_some()
}

/// A cím egyezésének fajtája és pontszáma; `None`, ha nem hasonló.
fn title_relation(query: &str, candidate: &str) -> Option<(&'static str, f64)> {
    let (q, c) = (normalize_text(query), normalize_text(candidate));
    if q.is_empty() || c.is_empty() {
        return None;
    }
    if q == c {
        return Some(("title_exact", 1.0));
    }
    let (qt, ct) = (token_set(&q), token_set(&c));
    // Egyetlen szavas címnél csak a pontos egyezés számít.
    if qt.len() < 2 || ct.len() < 2 {
        return None;
    }
    let score = jaccard(&qt, &ct);
    (score >= SIMILARITY_THRESHOLD).then_some(("title_similar", score))
}

/// Az FTS-keresés szavai: a leghosszabb, legfeljebb 6 különböző szó.
fn candidate_tokens(normalized_title: &str) -> Vec<String> {
    let mut tokens: Vec<String> = token_set(normalized_title)
        .into_iter()
        .filter(|t| t.chars().count() >= 2)
        .map(str::to_string)
        .collect();
    tokens.sort_by(|a, b| b.chars().count().cmp(&a.chars().count()).then(a.cmp(b)));
    tokens.truncate(6);
    tokens
}

fn rank(reason: &str) -> u8 {
    match reason {
        "isbn" => 0,
        "title_exact" => 1,
        _ => 2,
    }
}

// ---------------------------------------------------------------------------
// Keresés az adatbázisban
// ---------------------------------------------------------------------------

/// Hasonló könyvek keresése; üres bemenetre üres listát ad.
pub async fn find_similar(
    pool: &SqlitePool,
    query: &DuplicateQuery,
) -> AppResult<Vec<DuplicateMatch>> {
    let exclude = query.exclude_id.unwrap_or(-1);
    let author_q = query
        .author
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mut found: Vec<DuplicateMatch> = Vec::new();

    let mut push = |book: Book, reason: &'static str, score: f64| {
        let same = match (author_q, book.author.as_deref().map(str::trim)) {
            (Some(a), Some(b)) if !b.is_empty() => Some(same_author(a, b)),
            _ => None,
        };
        match found.iter_mut().find(|m| m.book.id == book.id) {
            Some(existing) if rank(reason) < rank(existing.reason) => {
                existing.reason = reason;
                existing.score = score;
            }
            Some(_) => {}
            None => found.push(DuplicateMatch {
                book,
                reason,
                score,
                same_author: same,
            }),
        }
    };

    // 1. ISBN
    if let Some(key) = query.isbn.as_deref().and_then(isbn_key) {
        let books = sqlx::query_as::<_, Book>(&format!(
            "SELECT {BOOK_COLUMNS} FROM books
             WHERE id != ?2 AND isbn IS NOT NULL
               AND instr(REPLACE(REPLACE(REPLACE(UPPER(isbn), '-', ''), ' ', ''), '.', ''), ?1) > 0
             LIMIT 50"
        ))
        .bind(&key)
        .bind(exclude)
        .fetch_all(pool)
        .await?;
        for book in books {
            if book.isbn.as_deref().and_then(isbn_key).as_deref() == Some(key.as_str()) {
                push(book, "isbn", 1.0);
            }
        }
    }

    // 2. Cím (és szerző)
    if let Some(title) = query.title.as_deref() {
        let normalized = normalize_text(title);
        let tokens = candidate_tokens(&normalized);
        if !tokens.is_empty() {
            let fts = format!(
                "title : ({})",
                tokens
                    .iter()
                    .map(|t| format!("\"{t}\""))
                    .collect::<Vec<_>>()
                    .join(" OR ")
            );
            let books = sqlx::query_as::<_, Book>(&format!(
                "SELECT {BOOK_COLUMNS} FROM books
                 WHERE id != ?2
                   AND id IN (SELECT rowid FROM books_fts WHERE books_fts MATCH ?1
                              ORDER BY rank LIMIT 300)"
            ))
            .bind(&fts)
            .bind(exclude)
            .fetch_all(pool)
            .await?;

            for book in books {
                let Some((reason, score)) = title_relation(title, &book.title) else {
                    continue;
                };
                // Hasonló (nem azonos) cím + egymást kizáró szerzők → más könyv.
                let authors_conflict = match (author_q, book.author.as_deref()) {
                    (Some(a), Some(b)) if !b.trim().is_empty() => !same_author(a, b),
                    _ => false,
                };
                if reason == "title_similar" && authors_conflict {
                    continue;
                }
                push(book, reason, score);
            }
        }
    }

    found.sort_by(|a, b| {
        rank(a.reason)
            .cmp(&rank(b.reason))
            .then(b.same_author.cmp(&a.same_author))
            .then(
                b.score
                    .partial_cmp(&a.score)
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
            .then(a.book.id.cmp(&b.book.id))
    });
    found.truncate(MAX_MATCHES);
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization_ignores_case_punctuation_and_accents() {
        assert_eq!(
            normalize_text("  Тарас  ШЕВЧЕНКО: «Кобзар»! "),
            "тарас шевченко кобзар"
        );
        assert_eq!(normalize_text("Őri Ágnes – A MÁSIK"), "ori agnes a masik");
        assert_eq!(normalize_text("Ёлка"), "елка");
        assert_eq!(normalize_text("---"), "");
    }

    #[test]
    fn isbn_10_and_13_share_a_key() {
        let k10 = isbn_key("5-308-00287-8").unwrap();
        let k13 = isbn_key("978-5-308-00287-1").unwrap();
        assert_eq!(k10, k13);
        assert_eq!(isbn_key("966 95919 2 9").unwrap(), "966959192");
        assert_eq!(
            isbn_key("0-306-40615-X").unwrap(),
            isbn_key("9780306406157").unwrap()
        );
        assert!(isbn_key("123").is_none());
        assert!(isbn_key("").is_none());
        // 979-es ISBN-13-nak nincs ISBN-10 párja: teljes alak.
        assert_eq!(isbn_key("979-10-90636-07-1").unwrap(), "9791090636071");
    }

    #[test]
    fn title_relations() {
        assert_eq!(
            title_relation("Кобзар", "кобзар!").unwrap().0,
            "title_exact"
        );
        assert_eq!(
            title_relation(
                "Декоративне мистецтво України",
                "Декоративне мистецтво України: альбом"
            )
            .unwrap()
            .0,
            "title_similar"
        );
        // Szórend nem számít.
        assert!(title_relation("Історія України", "України історія").is_some());
        // Egyetlen szavas cím csak pontosan egyezhet.
        assert!(title_relation("Кобзар", "Кобзар вибране").is_none());
        // Különböző könyvek.
        assert!(title_relation("Історія України", "Географія України").is_none());
        assert!(title_relation("", "Кобзар").is_none());
    }

    #[test]
    fn authors_match_by_shared_name_part() {
        assert!(same_author("Тарас Шевченко", "Шевченко Т."));
        assert!(same_author("Kiss Péter", "kiss peter"));
        assert!(!same_author("Тарас Шевченко", "Леся Українка"));
        assert!(!same_author("", "Леся Українка"));
    }

    #[test]
    fn candidate_tokens_prefer_long_words() {
        let t = candidate_tokens("а в декоративне мистецтво україни");
        assert_eq!(t[0], "декоративне");
        assert!(!t.contains(&"а".to_string()));
    }
}
