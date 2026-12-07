//! Automatikus és kézi (zip-elt) adatbázismentés tesztjei.

use std::io::Read;
use std::path::PathBuf;

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use prometheus_library::models::SettingKey;
use prometheus_library::services::backup::{self, BackupKind};
use prometheus_library::{app, db, AppState};
use tower::ServiceExt;

struct Env {
    state: AppState,
    router: Router,
    dir: PathBuf,
}

/// Valódi fájl-adatbázis + ideiglenes mentési mappa (a `VACUUM INTO` memóriában nem ír fájlt).
async fn env(tag: &str) -> Env {
    let root = std::env::temp_dir().join(format!("prometheus-bk-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let pool = db::connect(root.join("library.sqlite")).await.unwrap();
    sqlx::query("INSERT INTO members (card_number, full_name) VALUES ('T-1', 'Ковальчук Олена')")
        .execute(&pool)
        .await
        .unwrap();
    let dir = root.join("backups");
    let state = AppState::new(pool).with_backup_dir(&dir);
    Env {
        router: app(state.clone()),
        state,
        dir,
    }
}

fn request(method: Method, uri: &str, body: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1:3000");
    if body.is_some() {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    builder
        .body(
            body.map(|b| Body::from(b.to_string()))
                .unwrap_or_else(Body::empty),
        )
        .unwrap()
}

fn touch(dir: &std::path::Path, name: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(name), b"x").unwrap();
}

#[tokio::test]
async fn manual_backup_is_a_zip_with_a_restorable_database() {
    let e = env("manual").await;

    let response = e
        .router
        .clone()
        .oneshot(request(Method::POST, "/api/backups", None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let created: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    let name = created["backup"]["name"].as_str().unwrap().to_string();
    assert!(name.ends_with("-manual.zip"), "{name}");

    // Listázás.
    let response = e
        .router
        .clone()
        .oneshot(request(Method::GET, "/api/backups", None))
        .await
        .unwrap();
    let list: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    assert!(list["directory"].as_str().unwrap().ends_with("backups"));

    // Letöltés: valódi zip, benne egy visszaállítható SQLite-fájl.
    let response = e
        .router
        .clone()
        .oneshot(request(Method::GET, &format!("/api/backups/{name}"), None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/zip");
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert!(bytes.starts_with(b"PK"));

    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).unwrap();
    assert_eq!(archive.len(), 1);
    let mut inner = archive.by_index(0).unwrap();
    assert!(inner.name().starts_with("library-") && inner.name().ends_with(".sqlite"));
    let mut db_bytes = Vec::new();
    inner.read_to_end(&mut db_bytes).unwrap();
    assert!(db_bytes.starts_with(b"SQLite format 3\0"));

    let restored = e.dir.join("restored.sqlite");
    std::fs::write(&restored, &db_bytes).unwrap();
    let pool = db::connect(&restored).await.unwrap();
    let members: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM members WHERE full_name = 'Ковальчук Олена'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(
        members, 1,
        "a mentésből visszaállított adatbázis tartalmazza az adatokat"
    );

    // Nem marad ideiglenes fájl a mappában.
    let leftovers: Vec<_> = std::fs::read_dir(&e.dir)
        .unwrap()
        .filter_map(|f| f.ok())
        .map(|f| f.file_name().to_string_lossy().to_string())
        .filter(|n| n.ends_with(".part") || n.ends_with(".snapshot"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");

    // Törlés.
    let response = e
        .router
        .clone()
        .oneshot(request(
            Method::DELETE,
            &format!("/api/backups/{name}"),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(backup::list(&e.dir).await.unwrap().is_empty());
}

#[tokio::test]
async fn path_traversal_and_foreign_names_are_rejected() {
    let e = env("traversal").await;
    for uri in [
        "/api/backups/..%2Flibrary.sqlite",
        "/api/backups/library.sqlite",
        "/api/backups/prometheus-backup-20200101-000000-auto.zip", // érvényes alak, de nem létezik
    ] {
        let response = e
            .router
            .clone()
            .oneshot(request(Method::GET, uri, None))
            .await
            .unwrap();
        assert!(
            response.status() == StatusCode::BAD_REQUEST
                || response.status() == StatusCode::NOT_FOUND,
            "{uri}: {}",
            response.status()
        );
    }
    // A mentési mappán kívüli adatbázisfájl érintetlen marad.
    assert!(e.dir.parent().unwrap().join("library.sqlite").exists());
}

#[tokio::test]
async fn retention_removes_only_old_automatic_backups() {
    let dir = std::env::temp_dir().join(format!("prometheus-bk-prune-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for day in 1..=5 {
        touch(
            &dir,
            &format!("prometheus-backup-202612{day:02}-030000-auto.zip"),
        );
    }
    touch(&dir, "prometheus-backup-20261101-030000-manual.zip");
    touch(&dir, "jegyzetek.txt"); // idegen fájlhoz nem nyúl

    let removed = backup::prune(&dir, 2).await.unwrap();
    assert_eq!(removed, 3);

    let names: Vec<String> = backup::list(&dir)
        .await
        .unwrap()
        .into_iter()
        .map(|b| b.name)
        .collect();
    assert_eq!(
        names,
        vec![
            "prometheus-backup-20261205-030000-auto.zip",
            "prometheus-backup-20261204-030000-auto.zip",
            "prometheus-backup-20261101-030000-manual.zip",
        ]
    );
    assert!(dir.join("jegyzetek.txt").exists());
}

#[tokio::test]
async fn scheduler_tick_respects_enabled_flag_and_interval() {
    let e = env("tick").await;

    // Kikapcsolva (alapértelmezés): nem készül mentés.
    assert!(!backup::tick(&e.state).await.unwrap());
    assert!(backup::list(&e.dir).await.unwrap().is_empty());

    // Bekapcsolva, még nincs mentés: elkészül.
    db_set(&e, SettingKey::AutoBackupEnabled, "1").await;
    db_set(&e, SettingKey::AutoBackupIntervalHours, "6").await;
    assert!(backup::tick(&e.state).await.unwrap());
    let list = backup::list(&e.dir).await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].kind, BackupKind::Auto);

    // Az intervallumon belül nem készül újabb.
    assert!(!backup::tick(&e.state).await.unwrap());
    assert_eq!(backup::list(&e.dir).await.unwrap().len(), 1);

    // A legutóbbi mentés „megöregítése” (átnevezés 7 órával korábbi időbélyegre) → esedékes.
    let old = (db::now_local() - chrono::Duration::hours(7))
        .format("%Y%m%d-%H%M%S")
        .to_string();
    std::fs::rename(
        e.dir.join(&list[0].name),
        e.dir.join(format!("prometheus-backup-{old}-auto.zip")),
    )
    .unwrap();
    assert!(backup::tick(&e.state).await.unwrap());
    assert_eq!(backup::list(&e.dir).await.unwrap().len(), 2);
}

async fn db_set(e: &Env, key: SettingKey, value: &str) {
    db::settings::set(&e.state.pool, key, value).await.unwrap();
}

#[tokio::test]
async fn backup_settings_roundtrip_and_validation() {
    let e = env("settings").await;

    let defaults = e
        .router
        .clone()
        .oneshot(request(Method::GET, "/api/settings", None))
        .await
        .unwrap();
    let json: serde_json::Value =
        serde_json::from_slice(&to_bytes(defaults.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(json["auto_backup_enabled"], false);
    assert_eq!(json["auto_backup_interval_hours"], 24);
    assert_eq!(json["auto_backup_keep"], 14);

    let body =
        r#"{"auto_backup_enabled":true,"auto_backup_interval_hours":12,"auto_backup_keep":7}"#;
    let response = e
        .router
        .clone()
        .oneshot(request(Method::PUT, "/api/settings", Some(body)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let json: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(json["auto_backup_enabled"], true);
    assert_eq!(json["auto_backup_interval_hours"], 12);
    assert_eq!(json["auto_backup_keep"], 7);

    for bad in [
        r#"{"auto_backup_interval_hours":0}"#,
        r#"{"auto_backup_interval_hours":9999}"#,
        r#"{"auto_backup_keep":0}"#,
    ] {
        let response = e
            .router
            .clone()
            .oneshot(request(Method::PUT, "/api/settings", Some(bad)))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{bad}");
    }
}
