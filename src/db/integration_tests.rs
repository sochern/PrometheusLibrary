//! Adatbázis-szintű integrációs tesztek (memóriabeli SQLite, valós migrációkkal).
//!
//! A kölcsönzési szabályokat, az Unicode-barát keresést és a korábban hibás
//! viselkedéseket (törölhetetlen számmezők, szöveges jelzet-tartomány, stb.) fedik.

use super::{books, connect_in_memory, loans, members, reports};
use crate::error::AppError;
use crate::models::{BookFilter, BookStatus, NewBook, NewLoan, NewMember};

fn new_book(title: &str, location: &str, prefix: &str) -> NewBook {
    NewBook {
        title: title.to_string(),
        location_code: Some(location.to_string()),
        category_prefix: Some(prefix.to_string()),
        ..NewBook::default()
    }
}

fn new_member(name: &str) -> NewMember {
    NewMember {
        card_number: None,
        full_name: name.to_string(),
        email: None,
        phone: None,
        address: None,
        notes: None,
        is_active: None,
    }
}

fn loan_request(book_id: i64, member_id: i64) -> NewLoan {
    NewLoan {
        book_id,
        member_id,
        loan_days: None,
        notes: None,
    }
}

#[tokio::test]
async fn member_search_is_case_insensitive_for_cyrillic_and_accents() {
    let pool = connect_in_memory().await.unwrap();
    members::insert(&pool, &new_member("Ковальчук Олена"))
        .await
        .unwrap();
    members::insert(&pool, &new_member("Őri Ágnes"))
        .await
        .unwrap();
    members::insert(&pool, &new_member("Kiss Péter"))
        .await
        .unwrap();

    // Kisbetűs keresés nagybetűvel tárolt cirill névre (korábban nem működött).
    let found = members::search(&pool, "ковальчук", 20).await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].full_name, "Ковальчук Олена");

    // Nagybetűs keresés is.
    assert_eq!(members::search(&pool, "ОЛЕН", 20).await.unwrap().len(), 1);

    // Ékezetes magyar név ékezet nélkül és kisbetűvel.
    assert_eq!(
        members::search(&pool, "ori agnes", 20).await.unwrap().len(),
        1
    );

    // A lapozott lista is ugyanazt a keresést használja.
    let page = members::list(&pool, Some("péter"), false, 1, 25)
        .await
        .unwrap();
    assert_eq!(page.total, 1);

    // Az olvasójegy-szám részlete is találatot ad.
    let all = members::list(&pool, None, false, 1, 25).await.unwrap();
    let card = &all.items[0].card_number;
    assert!(!members::search(&pool, &card[card.len() - 3..], 20)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn member_search_follows_renames() {
    let pool = connect_in_memory().await.unwrap();
    let id = members::insert(&pool, &new_member("Régi Név"))
        .await
        .unwrap();
    let patch = crate::models::MemberPatch {
        full_name: Some("Új Név".to_string()),
        ..Default::default()
    };
    members::update(&pool, id, &patch).await.unwrap();

    assert!(members::search(&pool, "régi", 20).await.unwrap().is_empty());
    assert_eq!(members::search(&pool, "új", 20).await.unwrap().len(), 1);
}

#[tokio::test]
async fn location_range_filter_and_order_are_numeric() {
    let pool = connect_in_memory().await.unwrap();
    for (title, loc) in [
        ("a", "Лі 9"),
        ("b", "Лі 50"),
        ("c", "Лі 120"),
        ("d", "Лі 300"),
        ("e", "Іс 60"),
    ] {
        let prefix = if loc.starts_with("Лі") {
            "Лі"
        } else {
            "Іс"
        };
        books::insert(&pool, &new_book(title, loc, prefix))
            .await
            .unwrap();
    }

    // „Лі 50” – „Лі 120”: szövegesen ez üres volna ("Лі 120" < "Лі 50").
    let filter = BookFilter {
        location_from: Some("Лі 50".to_string()),
        location_to: Some("Лі 120".to_string()),
        ..BookFilter::default()
    };
    let page = books::list(&pool, &filter).await.unwrap();
    let mut codes: Vec<String> = page
        .items
        .iter()
        .map(|i| i.book.location_code.clone().unwrap())
        .collect();
    codes.sort();
    assert_eq!(codes, vec!["Лі 120".to_string(), "Лі 50".to_string()]);

    // Leltár: ugyanez a tartomány, természetes sorrendben.
    let inventory = books::inventory(&pool, None, Some("Лі 9"), Some("Лі 120"))
        .await
        .unwrap();
    let order: Vec<_> = inventory
        .iter()
        .map(|b| b.location_code.clone().unwrap())
        .collect();
    assert_eq!(order, vec!["Лі 9", "Лі 50", "Лі 120"]);

    // A teljes lista is természetes sorrendű: Лі 9 < Лі 50 < Лі 120 < Лі 300.
    let all = books::list(&pool, &BookFilter::default()).await.unwrap();
    let ordered: Vec<_> = all
        .items
        .iter()
        .map(|i| i.book.location_code.clone().unwrap())
        .collect();
    assert_eq!(ordered, vec!["Іс 60", "Лі 9", "Лі 50", "Лі 120", "Лі 300"]);
}

#[test]
fn parse_location_splits_prefix_and_number() {
    assert_eq!(books::parse_location("Лі 147"), Some(("Лі".into(), 147)));
    assert_eq!(
        books::parse_location("  Мист12 "),
        Some(("Мист".into(), 12))
    );
    assert_eq!(books::parse_location("Лі"), None);
    assert_eq!(books::parse_location(""), None);
}

#[tokio::test]
async fn replace_can_clear_numbers_and_category() {
    let pool = connect_in_memory().await.unwrap();
    let mut book = new_book("Kobzar", "Лі 1", "Лі");
    book.publish_year = Some(1989);
    book.page_count = Some(540);
    book.legacy_id = Some(77);
    let id = books::insert(&pool, &book).await.unwrap();

    let cleared = NewBook {
        title: "Kobzar".to_string(),
        ..NewBook::default()
    };
    books::replace(&pool, id, &cleared).await.unwrap();

    let after = books::get(&pool, id).await.unwrap();
    assert_eq!(after.publish_year, None);
    assert_eq!(after.page_count, None);
    assert_eq!(after.legacy_id, None);
    assert_eq!(after.category_prefix, None);
    assert_eq!(after.location_code, None);
}

#[tokio::test]
async fn loan_cycle_enforces_rules_and_frees_the_book() {
    let pool = connect_in_memory().await.unwrap();
    let book = books::insert(&pool, &new_book("Kobzar", "Лі 1", "Лі"))
        .await
        .unwrap();
    let a = members::insert(&pool, &new_member("Anna")).await.unwrap();
    let b = members::insert(&pool, &new_member("Béla")).await.unwrap();

    let loan = loans::issue(&pool, &loan_request(book, a)).await.unwrap();
    assert_eq!(
        books::get(&pool, book).await.unwrap().status,
        BookStatus::Borrowed
    );

    // Kikölcsönzött példány nem adható ki másodszor.
    let second = loans::issue(&pool, &loan_request(book, b)).await;
    assert!(matches!(
        second,
        Err(AppError::BadRequest {
            key: "err_not_lendable",
            ..
        })
    ));

    // Az adatbázis is védi a „két aktív kölcsönzés / példány” szabályt.
    let direct = sqlx::query(
        "INSERT INTO loans (book_id, member_id, due_date) VALUES (?1, ?2, datetime('now'))",
    )
    .bind(book)
    .bind(b)
    .execute(&pool)
    .await;
    assert!(direct.is_err(), "a részleges egyedi index megakadályozza");

    // Visszavétel: a példány újra szabad, a megjegyzés hozzáfűződik.
    loans::return_loan(&pool, loan, Some("kopott borító"))
        .await
        .unwrap();
    assert_eq!(
        books::get(&pool, book).await.unwrap().status,
        BookStatus::Available
    );
    let again = loans::return_loan(&pool, loan, None).await;
    assert!(matches!(
        again,
        Err(AppError::Conflict {
            key: "err_already_returned",
            ..
        })
    ));
    assert!(loans::issue(&pool, &loan_request(book, b)).await.is_ok());
}

#[tokio::test]
async fn return_note_is_appended_to_loan_note() {
    let pool = connect_in_memory().await.unwrap();
    let book = books::insert(&pool, &new_book("x", "Лі 1", "Лі"))
        .await
        .unwrap();
    let member = members::insert(&pool, &new_member("Anna")).await.unwrap();
    let id = loans::issue(
        &pool,
        &NewLoan {
            book_id: book,
            member_id: member,
            loan_days: None,
            notes: Some("kiadáskor sérült lap".to_string()),
        },
    )
    .await
    .unwrap();
    loans::return_loan(&pool, id, Some("rendben"))
        .await
        .unwrap();
    let loan = loans::get(&pool, id).await.unwrap();
    assert_eq!(
        loan.notes.as_deref(),
        Some("kiadáskor sérült lap | rendben")
    );
}

#[tokio::test]
async fn loan_limit_and_inactive_member_are_enforced() {
    let pool = connect_in_memory().await.unwrap();
    super::settings::set(&pool, crate::models::SettingKey::MaxLoansPerMember, "1")
        .await
        .unwrap();
    let member = members::insert(&pool, &new_member("Anna")).await.unwrap();
    let b1 = books::insert(&pool, &new_book("1", "Лі 1", "Лі"))
        .await
        .unwrap();
    let b2 = books::insert(&pool, &new_book("2", "Лі 2", "Лі"))
        .await
        .unwrap();

    loans::issue(&pool, &loan_request(b1, member))
        .await
        .unwrap();
    let over = loans::issue(&pool, &loan_request(b2, member)).await;
    assert!(matches!(
        over,
        Err(AppError::BadRequest {
            key: "err_loan_limit",
            ..
        })
    ));

    members::set_active(&pool, member, false).await.unwrap();
    let inactive = loans::issue(&pool, &loan_request(b2, member)).await;
    assert!(matches!(
        inactive,
        Err(AppError::BadRequest {
            key: "err_member_inactive",
            ..
        })
    ));
}

#[tokio::test]
async fn book_with_loan_history_cannot_be_deleted() {
    let pool = connect_in_memory().await.unwrap();
    let book = books::insert(&pool, &new_book("x", "Лі 1", "Лі"))
        .await
        .unwrap();
    let member = members::insert(&pool, &new_member("Anna")).await.unwrap();
    let loan = loans::issue(&pool, &loan_request(book, member))
        .await
        .unwrap();

    let active = books::delete(&pool, book).await;
    assert!(matches!(
        active,
        Err(AppError::Conflict {
            key: "err_book_has_active_loans",
            ..
        })
    ));

    loans::return_loan(&pool, loan, None).await.unwrap();
    let history = books::delete(&pool, book).await;
    assert!(matches!(
        history,
        Err(AppError::Conflict {
            key: "err_book_has_history",
            ..
        })
    ));

    // Előzmény nélküli példány törölhető.
    let fresh = books::insert(&pool, &new_book("y", "Лі 2", "Лі"))
        .await
        .unwrap();
    assert!(books::delete(&pool, fresh).await.is_ok());
}

#[tokio::test]
async fn due_soon_statistic_uses_the_configured_window() {
    let pool = connect_in_memory().await.unwrap();
    let book = books::insert(&pool, &new_book("x", "Лі 1", "Лі"))
        .await
        .unwrap();
    let member = members::insert(&pool, &new_member("Anna")).await.unwrap();
    sqlx::query(
        "INSERT INTO loans (book_id, member_id, due_date)
         VALUES (?1, ?2, datetime('now', 'localtime', '+5 day'))",
    )
    .bind(book)
    .bind(member)
    .execute(&pool)
    .await
    .unwrap();

    // Korábban a „3 nap” fixen be volt égetve, a beállítást figyelmen kívül hagyva.
    assert_eq!(
        reports::dashboard_stats(&pool, 3)
            .await
            .unwrap()
            .due_soon_loans,
        0
    );
    assert_eq!(
        reports::dashboard_stats(&pool, 7)
            .await
            .unwrap()
            .due_soon_loans,
        1
    );
}

#[tokio::test]
async fn extend_moves_due_date_and_counts() {
    let pool = connect_in_memory().await.unwrap();
    let book = books::insert(&pool, &new_book("x", "Лі 1", "Лі"))
        .await
        .unwrap();
    let member = members::insert(&pool, &new_member("Anna")).await.unwrap();
    let id = loans::issue(&pool, &loan_request(book, member))
        .await
        .unwrap();

    let before = loans::get(&pool, id).await.unwrap();
    let new_due = loans::extend(&pool, id, Some(14)).await.unwrap();
    let after = loans::get(&pool, id).await.unwrap();
    assert_eq!(after.extensions_count, 1);
    assert_eq!(after.due_date, new_due);
    assert_eq!((after.due_date - before.due_date).num_days(), 14);
}
