//! Foglalások / várólista tesztjei.

use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use prometheus_library::error::AppError;
use prometheus_library::models::{
    NewBook, NewLoan, NewMember, NewReservation, ReservationFilter, SettingKey,
};
use prometheus_library::{app, db, AppState};
use sqlx::SqlitePool;
use tower::ServiceExt;

async fn pool() -> SqlitePool {
    db::connect_in_memory().await.unwrap()
}

async fn book(pool: &SqlitePool, title: &str) -> i64 {
    db::books::insert(
        pool,
        &NewBook {
            title: title.to_string(),
            location_code: Some(format!("Лі {title}")),
            ..NewBook::default()
        },
    )
    .await
    .unwrap()
}

async fn member(pool: &SqlitePool, name: &str) -> i64 {
    db::members::insert(
        pool,
        &NewMember {
            card_number: None,
            full_name: name.to_string(),
            email: None,
            phone: Some("+36 30 111 2222".to_string()),
            address: None,
            notes: None,
            is_active: None,
        },
    )
    .await
    .unwrap()
}

async fn lend(pool: &SqlitePool, book_id: i64, member_id: i64) -> Result<i64, AppError> {
    db::loans::issue(
        pool,
        &NewLoan {
            book_id,
            member_id,
            loan_days: None,
            notes: None,
        },
    )
    .await
}

fn reserve(book_id: i64, member_id: i64) -> NewReservation {
    NewReservation {
        book_id,
        member_id,
        notes: None,
    }
}

async fn open_for(
    pool: &SqlitePool,
    book_id: i64,
) -> Vec<prometheus_library::models::ReservationDetail> {
    db::reservations::list(
        pool,
        &ReservationFilter {
            book_id: Some(book_id),
            ..Default::default()
        },
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn full_waitlist_lifecycle() {
    let pool = pool().await;
    let b = book(&pool, "1").await;
    let (a, m2, m3) = (
        member(&pool, "Anna").await,
        member(&pool, "Béla").await,
        member(&pool, "Cecília").await,
    );

    // Szabad könyvre nem lehet előjegyezni.
    let free = db::reservations::create(&pool, &reserve(b, m2)).await;
    assert!(matches!(
        free,
        Err(AppError::BadRequest {
            key: "err_book_not_reservable",
            ..
        })
    ));

    let loan = lend(&pool, b, a).await.unwrap();

    // Saját magának nem jegyezheti elő, ami nála van.
    let own = db::reservations::create(&pool, &reserve(b, a)).await;
    assert!(matches!(
        own,
        Err(AppError::BadRequest {
            key: "err_already_borrowed_by_member",
            ..
        })
    ));

    let r1 = db::reservations::create(&pool, &reserve(b, m2))
        .await
        .unwrap();
    let r2 = db::reservations::create(&pool, &reserve(b, m3))
        .await
        .unwrap();
    let dup = db::reservations::create(&pool, &reserve(b, m2)).await;
    assert!(matches!(
        dup,
        Err(AppError::Conflict {
            key: "err_reservation_duplicate",
            ..
        })
    ));

    // Várólista-sorrend (FIFO).
    let queue = open_for(&pool, b).await;
    assert_eq!(queue.len(), 2);
    assert_eq!((queue[0].id, queue[0].queue_position), (r1, 1));
    assert_eq!((queue[1].id, queue[1].queue_position), (r2, 2));

    // Visszavétel: az első várakozó félre kerül, a könyvtáros figyelmeztetést kap.
    let promoted = db::loans::return_loan(&pool, loan, None)
        .await
        .unwrap()
        .expect("figyelmeztetés");
    assert_eq!(promoted.id, r1);
    assert_eq!(promoted.status, "ready");
    assert_eq!(promoted.member_name, "Béla");
    assert_eq!(promoted.member_phone.as_deref(), Some("+36 30 111 2222"));
    assert_eq!(
        promoted.hold_until,
        Some(db::today_local() + chrono::Duration::days(3))
    );

    // A félretett könyvet másnak nem lehet kiadni, a sorban következőnek sem.
    let other = lend(&pool, b, m3).await;
    assert!(matches!(
        other,
        Err(AppError::Conflict {
            key: "err_book_reserved",
            ..
        })
    ));
    let outsider = lend(&pool, b, a).await;
    assert!(matches!(
        outsider,
        Err(AppError::Conflict {
            key: "err_book_reserved",
            ..
        })
    ));

    // Az előjegyzőnek kiadva a foglalás teljesül, a másik várakozó marad.
    let loan2 = lend(&pool, b, m2).await.unwrap();
    let all = db::reservations::list(
        &pool,
        &ReservationFilter {
            state: Some("all".into()),
            book_id: Some(b),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let status_of = |id| all.iter().find(|r| r.id == id).unwrap().status.clone();
    assert_eq!(status_of(r1), "fulfilled");
    assert_eq!(status_of(r2), "waiting");

    // Következő visszavételnél a második várakozó kerül sorra.
    let promoted = db::loans::return_loan(&pool, loan2, None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (promoted.id, promoted.member_name.as_str()),
        (r2, "Cecília")
    );

    // A félretett foglalás lemondása: nincs több várakozó, a könyv szabadon kiadható.
    assert!(db::reservations::cancel(&pool, r2).await.unwrap().is_none());
    assert!(lend(&pool, b, a).await.is_ok());

    let again = db::reservations::cancel(&pool, r2).await;
    assert!(matches!(
        again,
        Err(AppError::Conflict {
            key: "err_reservation_closed",
            ..
        })
    ));
}

#[tokio::test]
async fn return_without_queue_gives_no_warning() {
    let pool = pool().await;
    let b = book(&pool, "1").await;
    let a = member(&pool, "Anna").await;
    let loan = lend(&pool, b, a).await.unwrap();
    assert!(db::loans::return_loan(&pool, loan, None)
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn cancelling_the_held_reservation_promotes_the_next_one() {
    let pool = pool().await;
    let b = book(&pool, "1").await;
    let (a, m2, m3) = (
        member(&pool, "Anna").await,
        member(&pool, "Béla").await,
        member(&pool, "Cecília").await,
    );
    let loan = lend(&pool, b, a).await.unwrap();
    let r1 = db::reservations::create(&pool, &reserve(b, m2))
        .await
        .unwrap();
    let r2 = db::reservations::create(&pool, &reserve(b, m3))
        .await
        .unwrap();
    db::loans::return_loan(&pool, loan, None).await.unwrap();

    let next = db::reservations::cancel(&pool, r1)
        .await
        .unwrap()
        .expect("a következő lép elő");
    assert_eq!((next.id, next.status.as_str()), (r2, "ready"));
}

#[tokio::test]
async fn expired_hold_passes_to_the_next_in_line() {
    let pool = pool().await;
    let b = book(&pool, "1").await;
    let (a, m2, m3) = (
        member(&pool, "Anna").await,
        member(&pool, "Béla").await,
        member(&pool, "Cecília").await,
    );
    let loan = lend(&pool, b, a).await.unwrap();
    let r1 = db::reservations::create(&pool, &reserve(b, m2))
        .await
        .unwrap();
    let r2 = db::reservations::create(&pool, &reserve(b, m3))
        .await
        .unwrap();
    db::loans::return_loan(&pool, loan, None).await.unwrap();

    // A félretartás lejár (tegnapi határidő).
    sqlx::query("UPDATE reservations SET hold_until = date('now', '-30 day') WHERE id = ?1")
        .bind(r1)
        .execute(&pool)
        .await
        .unwrap();

    assert_eq!(db::reservations::expire_holds(&pool).await.unwrap(), 1);
    let all = db::reservations::list(
        &pool,
        &ReservationFilter {
            state: Some("all".into()),
            book_id: Some(b),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let status_of = |id| all.iter().find(|r| r.id == id).unwrap().status.clone();
    assert_eq!(status_of(r1), "expired");
    assert_eq!(status_of(r2), "ready");
    assert_eq!(db::reservations::expire_holds(&pool).await.unwrap(), 0);
}

#[tokio::test]
async fn expired_hold_does_not_block_lending() {
    let pool = pool().await;
    let b = book(&pool, "1").await;
    let (a, m2, m3) = (
        member(&pool, "Anna").await,
        member(&pool, "Béla").await,
        member(&pool, "Cecília").await,
    );
    let loan = lend(&pool, b, a).await.unwrap();
    db::reservations::create(&pool, &reserve(b, m2))
        .await
        .unwrap();
    db::loans::return_loan(&pool, loan, None).await.unwrap();
    sqlx::query("UPDATE reservations SET hold_until = date('now', '-1 day')")
        .execute(&pool)
        .await
        .unwrap();
    // A lejárt félretartás nem tartja vissza a könyvet.
    assert!(lend(&pool, b, m3).await.is_ok());
}

#[tokio::test]
async fn inactive_member_is_skipped_in_the_queue() {
    let pool = pool().await;
    let b = book(&pool, "1").await;
    let (a, m2, m3) = (
        member(&pool, "Anna").await,
        member(&pool, "Béla").await,
        member(&pool, "Cecília").await,
    );
    let loan = lend(&pool, b, a).await.unwrap();
    db::reservations::create(&pool, &reserve(b, m2))
        .await
        .unwrap();
    let r2 = db::reservations::create(&pool, &reserve(b, m3))
        .await
        .unwrap();
    db::members::set_active(&pool, m2, false).await.unwrap();

    let promoted = db::loans::return_loan(&pool, loan, None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(promoted.id, r2, "az inaktív olvasó kimarad");

    // Inaktív olvasó új előjegyzést sem vehet fel.
    let c = book(&pool, "2").await;
    lend(&pool, c, a).await.unwrap();
    let inactive = db::reservations::create(&pool, &reserve(c, m2)).await;
    assert!(matches!(
        inactive,
        Err(AppError::BadRequest {
            key: "err_member_inactive",
            ..
        })
    ));
}

#[tokio::test]
async fn reservation_limit_is_enforced() {
    let pool = pool().await;
    db::settings::set(&pool, SettingKey::MaxReservationsPerMember, "1")
        .await
        .unwrap();
    let (a, m2) = (member(&pool, "Anna").await, member(&pool, "Béla").await);
    let (b1, b2) = (book(&pool, "1").await, book(&pool, "2").await);
    lend(&pool, b1, a).await.unwrap();
    lend(&pool, b2, a).await.unwrap();

    db::reservations::create(&pool, &reserve(b1, m2))
        .await
        .unwrap();
    let over = db::reservations::create(&pool, &reserve(b2, m2)).await;
    assert!(matches!(
        over,
        Err(AppError::BadRequest {
            key: "err_reservation_limit",
            ..
        })
    ));
}

#[tokio::test]
async fn manual_status_change_to_available_promotes_the_queue() {
    use prometheus_library::models::BookStatus;
    let pool = pool().await;
    let b = book(&pool, "1").await;
    let m = member(&pool, "Béla").await;

    // Importból „kölcsönzött” státuszú könyv (kölcsönzési rekord nélkül) is előjegyezhető.
    db::books::set_status(&pool, b, BookStatus::Borrowed)
        .await
        .unwrap();
    let r = db::reservations::create(&pool, &reserve(b, m))
        .await
        .unwrap();

    db::books::set_status(&pool, b, BookStatus::Available)
        .await
        .unwrap();
    assert_eq!(
        db::reservations::get(&pool, r).await.unwrap().status,
        "ready"
    );
}

#[tokio::test]
async fn deleting_a_member_removes_their_reservations_only() {
    let pool = pool().await;
    let b = book(&pool, "1").await;
    let (a, m2, m3) = (
        member(&pool, "Anna").await,
        member(&pool, "Béla").await,
        member(&pool, "Cecília").await,
    );
    lend(&pool, b, a).await.unwrap();
    db::reservations::create(&pool, &reserve(b, m2))
        .await
        .unwrap();
    db::reservations::create(&pool, &reserve(b, m3))
        .await
        .unwrap();

    db::members::delete(&pool, m2).await.unwrap();
    let left = open_for(&pool, b).await;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].member_name, "Cecília");
    assert_eq!(left[0].queue_position, 1);
}

// ---------------------------------------------------------------------------
// HTTP
// ---------------------------------------------------------------------------

fn req(method: Method, uri: &str, body: Option<&str>) -> Request<Body> {
    let mut b = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "127.0.0.1:3000");
    if body.is_some() {
        b = b.header(header::CONTENT_TYPE, "application/json");
    }
    b.body(
        body.map(|s| Body::from(s.to_string()))
            .unwrap_or_else(Body::empty),
    )
    .unwrap()
}

async fn json(response: axum::response::Response) -> (StatusCode, serde_json::Value) {
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

#[tokio::test]
async fn http_flow_reserve_return_warning_and_cancel() {
    let pool = pool().await;
    let router = app(AppState::new(pool.clone()));
    let b = book(&pool, "1").await;
    let (a, m2) = (member(&pool, "Anna").await, member(&pool, "Béla").await);
    let loan = lend(&pool, b, a).await.unwrap();

    // Foglalás felvétele.
    let body = format!(r#"{{"book_id":{b},"member_id":{m2}}}"#);
    let (status, created) = json(
        router
            .clone()
            .oneshot(req(Method::POST, "/api/reservations", Some(&body)))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created["reservation"]["status"], "waiting");
    assert_eq!(created["reservation"]["queue_position"], 1);
    let rid = created["id"].as_i64().unwrap();

    // Ugyanaz újra: 409, érthető üzenettel.
    let (status, err) = json(
        router
            .clone()
            .oneshot(req(Method::POST, "/api/reservations", Some(&body)))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(err["error"]["key"], "err_reservation_duplicate");
    assert!(err["error"]["messages"]["hu"]
        .as_str()
        .unwrap()
        .contains("előjegyez"));

    // A könyv részletei tartalmazzák a várólistát.
    let (_, detail) = json(
        router
            .clone()
            .oneshot(req(Method::GET, &format!("/api/books/{b}"), None))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(detail["reservations"].as_array().unwrap().len(), 1);

    // Visszavétel: a válasz figyelmeztet a foglalásra.
    let (status, returned) = json(
        router
            .clone()
            .oneshot(req(
                Method::POST,
                &format!("/api/loans/{loan}/return"),
                Some("{}"),
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(returned["reservation"]["member_name"], "Béla");
    assert_eq!(returned["reservation"]["status"], "ready");

    // Lista: átvételre váró.
    let (_, ready) = json(
        router
            .clone()
            .oneshot(req(Method::GET, "/api/reservations?state=ready", None))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(ready["items"].as_array().unwrap().len(), 1);

    // Lemondás.
    let (status, cancelled) = json(
        router
            .clone()
            .oneshot(req(
                Method::POST,
                &format!("/api/reservations/{rid}/cancel"),
                None,
            ))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cancelled["reservation"]["status"], "cancelled");
    let (_, open) = json(
        router
            .clone()
            .oneshot(req(Method::GET, "/api/reservations", None))
            .await
            .unwrap(),
    )
    .await;
    assert!(open["items"].as_array().unwrap().is_empty());
}
