//! Duplum-ellenőrzés tesztjei új könyv felvételekor.

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use prometheus_library::models::NewBook;
use prometheus_library::services::duplicates::{find_similar, DuplicateQuery};
use prometheus_library::{app, db, AppState};
use sqlx::SqlitePool;
use tower::ServiceExt;

async fn add(pool: &SqlitePool, title: &str, author: Option<&str>, isbn: Option<&str>) -> i64 {
    db::books::insert(
        pool,
        &NewBook {
            title: title.to_string(),
            author: author.map(str::to_string),
            isbn: isbn.map(str::to_string),
            ..NewBook::default()
        },
    )
    .await
    .unwrap()
}

fn q(title: Option<&str>, author: Option<&str>, isbn: Option<&str>) -> DuplicateQuery {
    DuplicateQuery {
        title: title.map(str::to_string),
        author: author.map(str::to_string),
        isbn: isbn.map(str::to_string),
        exclude_id: None,
    }
}

#[tokio::test]
async fn same_isbn_matches_across_isbn10_isbn13_and_formatting() {
    let pool = db::connect_in_memory().await.unwrap();
    let id = add(&pool, "Egészen más cím", None, Some("5-308-00287-8")).await;

    for variant in [
        "978-5-308-00287-1",
        "9785308002871",
        "5 308 00287 8",
        "5308002878",
    ] {
        let found = find_similar(&pool, &q(None, None, Some(variant)))
            .await
            .unwrap();
        assert_eq!(found.len(), 1, "{variant}");
        assert_eq!((found[0].book.id, found[0].reason), (id, "isbn"));
    }
    // Más ISBN nem egyezik.
    assert!(
        find_similar(&pool, &q(None, None, Some("978-5-308-00288-8")))
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn exact_title_matches_regardless_of_case_punctuation_and_script_case() {
    let pool = db::connect_in_memory().await.unwrap();
    let id = add(&pool, "Тарас Шевченко. Кобзар", Some("Т. Шевченко"), None).await;

    for title in [
        "тарас шевченко кобзар",
        "ТАРАС ШЕВЧЕНКО: «КОБЗАР»",
        "Кобзар Тарас Шевченко",
    ] {
        let found = find_similar(&pool, &q(Some(title), Some("Шевченко Тарас"), None))
            .await
            .unwrap();
        assert_eq!(found.len(), 1, "{title}");
        assert_eq!(found[0].book.id, id);
        assert_eq!(found[0].same_author, Some(true));
    }
    let exact = find_similar(&pool, &q(Some("ТАРАС ШЕВЧЕНКО: «КОБЗАР»"), None, None))
        .await
        .unwrap();
    assert_eq!(exact[0].reason, "title_exact");
}

#[tokio::test]
async fn accented_hungarian_titles_match_without_accents() {
    let pool = db::connect_in_memory().await.unwrap();
    let id = add(&pool, "Az ember tragédiája", Some("Madách Imre"), None).await;
    let found = find_similar(&pool, &q(Some("AZ EMBER TRAGEDIAJA"), None, None))
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].book.id, id);
}

#[tokio::test]
async fn similar_titles_are_reported_but_unrelated_books_are_not() {
    let pool = db::connect_in_memory().await.unwrap();
    let similar = add(
        &pool,
        "Декоративне мистецтво України: альбом",
        Some("Зоя Чегусова"),
        None,
    )
    .await;
    add(
        &pool,
        "Декоративне мистецтво Франції",
        Some("Іван Петренко"),
        None,
    )
    .await;
    add(&pool, "Географія України", None, None).await;

    let found = find_similar(
        &pool,
        &q(
            Some("Декоративне мистецтво України"),
            Some("Чегусова Зоя"),
            None,
        ),
    )
    .await
    .unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0].book.id, found[0].reason),
        (similar, "title_similar")
    );
    assert_eq!(found[0].same_author, Some(true));
}

#[tokio::test]
async fn similar_title_with_a_different_author_is_not_a_duplicate() {
    let pool = db::connect_in_memory().await.unwrap();
    add(
        &pool,
        "Історія України: підручник",
        Some("Іван Петренко"),
        None,
    )
    .await;
    let found = find_similar(
        &pool,
        &q(
            Some("Історія України підручник для вишів"),
            Some("Олена Коваль"),
            None,
        ),
    )
    .await
    .unwrap();
    assert!(found.is_empty(), "{found:?}");
}

#[tokio::test]
async fn exact_title_with_a_different_author_is_still_shown_but_flagged() {
    let pool = db::connect_in_memory().await.unwrap();
    add(&pool, "Вибране", Some("Леся Українка"), None).await;
    let found = find_similar(&pool, &q(Some("Вибране"), Some("Тарас Шевченко"), None))
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].reason, "title_exact");
    assert_eq!(found[0].same_author, Some(false));
}

#[tokio::test]
async fn isbn_match_outranks_title_match_and_is_listed_once() {
    let pool = db::connect_in_memory().await.unwrap();
    let both = add(&pool, "Кобзар", Some("Шевченко"), Some("966-95919-2-9")).await;
    let title_only = add(&pool, "Кобзар", Some("Шевченко"), None).await;

    let found = find_similar(
        &pool,
        &q(Some("Кобзар"), Some("Шевченко"), Some("966-95919-2-9")),
    )
    .await
    .unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!((found[0].book.id, found[0].reason), (both, "isbn"));
    assert_eq!(
        (found[1].book.id, found[1].reason),
        (title_only, "title_exact")
    );
}

#[tokio::test]
async fn exclude_id_and_empty_input_are_handled() {
    let pool = db::connect_in_memory().await.unwrap();
    let id = add(&pool, "Кобзар", None, Some("966-95919-2-9")).await;

    let mut query = q(Some("Кобзар"), None, Some("966-95919-2-9"));
    query.exclude_id = Some(id);
    assert!(
        find_similar(&pool, &query).await.unwrap().is_empty(),
        "szerkesztésnél a saját példány kimarad"
    );

    assert!(find_similar(&pool, &DuplicateQuery::default())
        .await
        .unwrap()
        .is_empty());
    assert!(find_similar(&pool, &q(Some("   "), Some(""), Some("12")))
        .await
        .unwrap()
        .is_empty());
    // FTS-operátorok a címben nem törhetik el a keresést.
    assert!(
        find_similar(&pool, &q(Some("\"Kobzar\" OR * NEAR( -)"), None, None))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn at_most_five_matches_are_returned() {
    let pool = db::connect_in_memory().await.unwrap();
    for _ in 0..8 {
        add(&pool, "Кобзар", Some("Шевченко"), None).await;
    }
    let found = find_similar(&pool, &q(Some("Кобзар"), None, None))
        .await
        .unwrap();
    assert_eq!(found.len(), 5);
}

#[tokio::test]
async fn http_endpoint_reports_duplicates_without_blocking_creation() {
    let pool = db::connect_in_memory().await.unwrap();
    let router = app(AppState::new(pool.clone()));
    add(&pool, "Кобзар", Some("Шевченко"), Some("966-95919-2-9")).await;

    let post = |uri: &str, body: &str| {
        Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header(header::HOST, "127.0.0.1:3000")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };

    let response = router
        .clone()
        // Teljesen más cím: csak az ISBN-13 alak (978 + az ISBN-10 magja) egyezhet.
        .oneshot(post(
            "/api/books/check-duplicates",
            r#"{"title":"Egészen más","isbn":"978-966-95919-2-5"}"#,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let json: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    let items = json["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["book"]["title"], "Кобзар");
    assert_eq!(items[0]["reason"], "isbn");

    // A felvétel ettől még lehetséges (másodpéldány tudatos felvétele).
    let response = router
        .clone()
        .oneshot(post(
            "/api/books",
            r#"{"title":"Кобзар","author":"Шевченко"}"#,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
}
