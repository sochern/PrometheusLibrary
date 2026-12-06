//! HTTP-szintű tesztek: a teljes útvonal-táblát hívják, valós (memóriabeli) adatbázissal.

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use prometheus_library::{app, db, AppState};
use tower::ServiceExt;

async fn test_app() -> (Router, sqlx::SqlitePool) {
    let pool = db::connect_in_memory().await.expect("memória-adatbázis");
    (app(AppState::new(pool.clone())), pool)
}

fn get(uri: &str) -> Request<Body> {
    Request::builder()
        .method(Method::GET)
        .uri(uri)
        .header(header::HOST, "127.0.0.1:3000")
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn health_is_reachable_from_localhost() {
    let (router, _) = test_app().await;
    let response = router.oneshot(get("/api/health")).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn foreign_host_is_rejected_against_dns_rebinding() {
    let (router, _) = test_app().await;
    let request = Request::builder()
        .uri("/api/books")
        .header(header::HOST, "evil.example:3000")
        .body(Body::empty())
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn cross_origin_write_is_rejected() {
    let (router, pool) = test_app().await;
    sqlx::query("INSERT INTO members (card_number, full_name) VALUES ('T-1', 'Teszt')")
        .execute(&pool)
        .await
        .unwrap();

    let request = Request::builder()
        .method(Method::DELETE)
        .uri("/api/members/1")
        .header(header::HOST, "127.0.0.1:3000")
        .header(header::ORIGIN, "https://evil.example")
        .body(Body::empty())
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM members")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 1, "az idegen eredetű törlés nem futhatott le");
}

#[tokio::test]
async fn same_origin_requests_are_accepted() {
    let (router, _) = test_app().await;
    let request = Request::builder()
        .uri("/api/health")
        .header(header::HOST, "127.0.0.1:3000")
        .header(header::ORIGIN, "http://127.0.0.1:3000")
        .body(Body::empty())
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn backup_is_a_complete_sqlite_database() {
    // A `VACUUM INTO` memóriabeli adatbázison nem hoz létre fájlt, ezért itt
    // valódi (ideiglenes) adatbázisfájllal próbáljuk, mint éles használatnál.
    let db_path =
        std::env::temp_dir().join(format!("prometheus-test-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&db_path);
    let pool = db::connect(&db_path).await.expect("fájl-adatbázis");
    let router = app(AppState::new(pool.clone()));
    sqlx::query("INSERT INTO members (card_number, full_name) VALUES ('T-9', 'Ковальчук Олена')")
        .execute(&pool)
        .await
        .unwrap();

    let response = router.oneshot(get("/api/backup")).await.unwrap();
    let status = response.status();
    if status != StatusCode::OK {
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        panic!("{status}: {}", String::from_utf8_lossy(&body));
    }
    assert_eq!(status, StatusCode::OK);
    let disposition = response.headers()[header::CONTENT_DISPOSITION]
        .to_str()
        .unwrap()
        .to_string();
    assert!(disposition.contains(".sqlite"), "{disposition}");

    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert!(
        bytes.starts_with(b"SQLite format 3\0"),
        "valódi SQLite-fájl"
    );
    // Az olvasók is benne vannak (korábban csak a könyvek CSV-je készült el).
    let needle = "Ковальчук Олена".as_bytes();
    assert!(bytes.windows(needle.len()).any(|w| w == needle));
}

/// Multipart törzs egyetlen `file` mezővel.
fn multipart_csv(csv: &str) -> (String, Vec<u8>) {
    let boundary = "----prometheus-test-boundary";
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"big.csv\"\r\nContent-Type: text/csv\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(csv.as_bytes());
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

#[tokio::test]
async fn uploads_larger_than_two_megabytes_are_accepted() {
    let (router, _) = test_app().await;

    // ~3 MB: az axum alapértelmezett 2 MiB-os multipart-korlátja ezt elutasította volna.
    let mut csv = String::from(
        "\"booksID\",\"title\",\"press\",\"publishdate\",\"pegecount\",\"illust\",\"isbn\",\"note\",\"writer\",\"out\",\"da\",\"loc\",\"stat\"\n",
    );
    let filler = "x".repeat(2000);
    for i in 1..=1500 {
        csv.push_str(&format!(
            "\"{i}\",\"Книга {i}\",\"Видавець\",\"2001\",\"100\",\"\",\"\",\"{filler}\",\"Автор\",\"\",\"\",\"Лі {i}\",\"\"\n"
        ));
    }
    assert!(csv.len() > 3_000_000);

    let (content_type, body) = multipart_csv(&csv);
    let request = Request::builder()
        .method(Method::POST)
        .uri("/api/import/preview")
        .header(header::HOST, "127.0.0.1:3000")
        .header(header::CONTENT_TYPE, content_type)
        .body(Body::from(body))
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );

    let report: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(report["rows_read"], 1500);
    assert_eq!(report["dry_run"], true);
}
