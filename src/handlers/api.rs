//! JSON API handlerek – a felület minden művelete ezekre épül.

use std::collections::BTreeMap;

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};

use super::ensure_category;
use crate::db;
use crate::error::{AppError, AppResult};
use crate::i18n::{self, Language};
use crate::models::{
    BookFilter, BookLabel, BookPatch, BookStatus, LoanDecision, NewBook, NewLoan, NewMember, Page,
    SettingKey, Settings, SortDir,
};
use crate::AppState;

// ---------------------------------------------------------------------------
// Meta
// ---------------------------------------------------------------------------

#[derive(Serialize)]
pub struct Health {
    status: &'static str,
    version: &'static str,
    database: &'static str,
}

pub async fn health(State(state): State<AppState>) -> AppResult<Json<Health>> {
    sqlx::query_scalar::<_, i64>("SELECT 1")
        .fetch_one(&state.pool)
        .await?;
    Ok(Json(Health {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
        database: "connected",
    }))
}

/// Az összes fordítási kulcs mindhárom nyelven (a felület nyelvváltójához).
pub async fn translations(Path(lang): Path<String>) -> Json<BTreeMap<String, String>> {
    let requested = Language::parse(&lang).unwrap_or_default();
    let mut map = BTreeMap::new();

    for key in i18n::messages::ALL_KEYS {
        map.insert((*key).to_string(), i18n::t(requested, key).to_string());
        for other in Language::ALL {
            if other != requested {
                map.insert(
                    format!("{key}.{}", other.code()),
                    i18n::t(other, key).to_string(),
                );
            }
        }
    }

    map.insert("_language".to_string(), requested.code().to_string());
    map.insert(
        "app_name".to_string(),
        i18n::t(requested, "app_name").to_string(),
    );
    Json(map)
}

// ---------------------------------------------------------------------------
// Kategóriák
// ---------------------------------------------------------------------------

pub async fn list_categories(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let categories = db::categories::list(&state.pool).await?;
    Ok(Json(serde_json::json!({ "items": categories })))
}

pub async fn next_location(
    State(state): State<AppState>,
    Path(prefix): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let suggested = db::books::next_free_location(&state.pool, &prefix).await?;
    Ok(Json(serde_json::json!({
        "prefix": prefix,
        "suggested_location": suggested,
    })))
}

// ---------------------------------------------------------------------------
// Könyvek
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct BookListQuery {
    pub q: Option<String>,
    pub category: Option<String>,
    pub status: Option<String>,
    pub year_from: Option<i64>,
    pub year_to: Option<i64>,
    pub location_from: Option<String>,
    pub location_to: Option<String>,
    pub sort_by: Option<String>,
    pub sort_dir: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

impl BookListQuery {
    fn into_filter(self) -> AppResult<BookFilter> {
        let status = match self
            .status
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) => Some(BookStatus::parse(raw).ok_or_else(|| {
                AppError::bad_request("err_invalid_status")
                    .with_detail(format!("ismeretlen státusz: {raw}"))
            })?),
            None => None,
        };

        Ok(BookFilter {
            q: self.q,
            category: self.category,
            status,
            year_from: self.year_from,
            year_to: self.year_to,
            location_from: self.location_from,
            location_to: self.location_to,
            sort_by: self.sort_by,
            sort_dir: self
                .sort_dir
                .as_deref()
                .map(SortDir::parse)
                .unwrap_or(SortDir::Asc),
            page: self.page,
            per_page: self.per_page,
        })
    }
}

pub async fn list_books(
    State(state): State<AppState>,
    Query(query): Query<BookListQuery>,
) -> AppResult<Json<Page<crate::models::BookListItem>>> {
    let filter = query.into_filter()?;
    let page = db::books::list(&state.pool, &filter).await?;
    Ok(Json(page))
}

pub async fn get_book(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    let book = db::books::get(&state.pool, id).await?;
    let active_loan = db::loans::active_for_book(&state.pool, id).await?;
    let reservations = db::reservations::list(
        &state.pool,
        &crate::models::ReservationFilter {
            book_id: Some(id),
            ..Default::default()
        },
    )
    .await?;
    Ok(Json(serde_json::json!({
        "book": book,
        "active_loan": active_loan,
        "reservations": reservations,
    })))
}

pub async fn create_book(
    State(state): State<AppState>,
    Json(payload): Json<NewBook>,
) -> AppResult<Response> {
    // A cím nem kötelező – hiányos adatokkal is létrehozható könyv.
    let mut new_book = payload;
    new_book.title = new_book.title.trim().to_string();
    if new_book
        .location_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_none()
    {
        if let Some(prefix) = new_book.category_prefix.clone() {
            new_book.location_code =
                Some(db::books::next_free_location(&state.pool, &prefix).await?);
        }
    }
    if let Some(prefix) = new_book.category_prefix.clone() {
        ensure_category(&state.pool, &prefix).await?;
    }

    let id = db::books::insert(&state.pool, &new_book).await?;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({ "id": id, "book": db::books::get(&state.pool, id).await? })),
    )
        .into_response())
}

pub async fn update_book(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<NewBook>,
) -> AppResult<Json<serde_json::Value>> {
    if let Some(prefix) = payload.category_prefix.clone() {
        ensure_category(&state.pool, &prefix).await?;
    }
    // PUT = teljes csere: a megadott (akár üres) értékek kerülnek mentésre,
    // így a szám- és kategóriamezők is törölhetők.
    db::books::replace(&state.pool, id, &payload).await?;
    Ok(Json(
        serde_json::json!({ "book": db::books::get(&state.pool, id).await? }),
    ))
}

pub async fn patch_book(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<BookPatch>,
) -> AppResult<Json<serde_json::Value>> {
    if let Some(prefix) = payload.category_prefix.clone() {
        ensure_category(&state.pool, &prefix).await?;
    }
    db::books::update(&state.pool, id, &payload).await?;
    Ok(Json(
        serde_json::json!({ "book": db::books::get(&state.pool, id).await? }),
    ))
}

pub async fn delete_book(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<StatusCode> {
    db::books::delete(&state.pool, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub struct StatusPayload {
    pub status: String,
}

pub async fn set_book_status(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<StatusPayload>,
) -> AppResult<Json<serde_json::Value>> {
    let status = BookStatus::parse(&payload.status).ok_or_else(|| {
        AppError::bad_request("err_invalid_status")
            .with_detail(format!("ismeretlen státusz: {}", payload.status))
    })?;
    db::books::set_status(&state.pool, id, status).await?;
    Ok(Json(
        serde_json::json!({ "id": id, "status": status.as_str() }),
    ))
}

#[derive(Debug, Deserialize, Default)]
pub struct DuplicatePayload {
    #[serde(default)]
    pub location_code: Option<String>,
}

/// Új könyv felvétele előtti ellenőrzés: van-e már hasonló cím/ISBN a katalógusban.
/// Csak tájékoztat; a felvételt nem tiltja (egy címből több példány is lehet).
pub async fn check_duplicates(
    State(state): State<AppState>,
    Json(query): Json<crate::services::duplicates::DuplicateQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let items = crate::services::duplicates::find_similar(&state.pool, &query).await?;
    Ok(Json(serde_json::json!({ "items": items })))
}

pub async fn duplicate_book(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    payload: Option<Json<DuplicatePayload>>,
) -> AppResult<Response> {
    let location = payload.and_then(|Json(p)| p.location_code);
    let new_id = db::books::duplicate(&state.pool, id, location).await?;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "id": new_id,
            "book": db::books::get(&state.pool, new_id).await?,
        })),
    )
        .into_response())
}

pub async fn book_label(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<BookLabel>> {
    Ok(Json(db::books::label(&state.pool, id).await?))
}

#[derive(Debug, Deserialize)]
pub struct LabelsQuery {
    pub ids: Option<String>,
}

pub async fn book_labels(
    State(state): State<AppState>,
    Query(query): Query<LabelsQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let ids: Vec<i64> = query
        .ids
        .as_deref()
        .unwrap_or("")
        .split(',')
        .filter_map(|s| s.trim().parse::<i64>().ok())
        .collect();

    let mut labels: Vec<BookLabel> = Vec::new();
    for id in ids {
        labels.push(db::books::label(&state.pool, id).await?);
    }
    Ok(Json(serde_json::json!({ "items": labels })))
}

// ---------------------------------------------------------------------------
// Olvasók
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct MemberListQuery {
    pub q: Option<String>,
    #[serde(default)]
    pub active_only: bool,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
}

pub async fn list_members(
    State(state): State<AppState>,
    Query(query): Query<MemberListQuery>,
) -> AppResult<Json<Page<crate::models::Member>>> {
    let page = db::members::list(
        &state.pool,
        query.q.as_deref(),
        query.active_only,
        query.page.unwrap_or(1),
        query.per_page.unwrap_or(25),
    )
    .await?;
    Ok(Json(page))
}

pub async fn get_member(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<crate::models::MemberDetail>> {
    Ok(Json(db::members::detail(&state.pool, id).await?))
}

pub async fn create_member(
    State(state): State<AppState>,
    Json(payload): Json<NewMember>,
) -> AppResult<Response> {
    // A név nem kötelező – hiányos adatokkal is létrehozható olvasó.
    let id = db::members::insert(&state.pool, &payload).await?;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({ "id": id, "member": db::members::get(&state.pool, id).await? })),
    )
        .into_response())
}

pub async fn update_member(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<NewMember>,
) -> AppResult<Json<serde_json::Value>> {
    let patch = crate::models::MemberPatch {
        card_number: payload.card_number,
        full_name: Some(payload.full_name),
        email: Some(payload.email.unwrap_or_default()),
        phone: Some(payload.phone.unwrap_or_default()),
        address: Some(payload.address.unwrap_or_default()),
        notes: Some(payload.notes.unwrap_or_default()),
        is_active: payload.is_active,
    };
    db::members::update(&state.pool, id, &patch).await?;
    Ok(Json(
        serde_json::json!({ "member": db::members::get(&state.pool, id).await? }),
    ))
}

pub async fn patch_member(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<crate::models::MemberPatch>,
) -> AppResult<Json<serde_json::Value>> {
    db::members::update(&state.pool, id, &payload).await?;
    Ok(Json(
        serde_json::json!({ "member": db::members::get(&state.pool, id).await? }),
    ))
}

#[derive(Debug, Deserialize)]
pub struct ActivePayload {
    pub is_active: bool,
}

pub async fn set_member_active(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(payload): Json<ActivePayload>,
) -> AppResult<Json<serde_json::Value>> {
    db::members::set_active(&state.pool, id, payload.is_active).await?;
    Ok(Json(
        serde_json::json!({ "id": id, "is_active": payload.is_active }),
    ))
}

pub async fn delete_member(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<StatusCode> {
    db::members::delete(&state.pool, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub struct MemberSearchQuery {
    pub q: Option<String>,
    pub limit: Option<i64>,
}
pub async fn search_members(
    State(state): State<AppState>,
    Query(query): Query<MemberSearchQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let term = query.q.unwrap_or_default();
    let limit = query.limit.unwrap_or(20);
    let items = if term.trim().is_empty() {
        db::members::list(&state.pool, None, false, 1, limit)
            .await?
            .items
    } else {
        db::members::search(&state.pool, &term, limit).await?
    };
    Ok(Json(serde_json::json!({ "items": items })))
}

// ---------------------------------------------------------------------------
// Kölcsönzés
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct LoanListQuery {
    pub member_id: Option<i64>,
    pub book_id: Option<i64>,
    pub state: Option<String>,
}

pub async fn list_loans(
    State(state): State<AppState>,
    Query(query): Query<LoanListQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let today = db::today_local();
    if let Some(book_id) = query.book_id {
        let loans = db::loans::list_for_book(&state.pool, book_id).await?;
        return Ok(Json(serde_json::json!({
            "active": loans.iter().filter(|l| l.returned_at.is_none()).collect::<Vec<_>>(),
            "overdue": Vec::<crate::models::LoanDetail>::new(),
            "returned": loans.iter().filter(|l| l.returned_at.is_some()).collect::<Vec<_>>(),
            "today": today.to_string(),
        })));
    }
    let (active, overdue, returned) = match query.state.as_deref() {
        Some("active") => (
            db::loans::list_active(&state.pool, query.member_id).await?,
            Vec::new(),
            Vec::new(),
        ),
        Some("overdue") => (
            Vec::new(),
            db::loans::list_overdue(&state.pool).await?,
            Vec::new(),
        ),
        Some("returned") => (
            Vec::new(),
            Vec::new(),
            db::loans::list_returned(&state.pool, query.member_id).await?,
        ),
        _ => (
            db::loans::list_active(&state.pool, query.member_id).await?,
            db::loans::list_overdue(&state.pool).await?,
            Vec::new(),
        ),
    };

    Ok(Json(serde_json::json!({
        "active": active,
        "overdue": overdue,
        "returned": returned,
        "today": today.to_string(),
    })))
}

pub async fn list_overdue_loans(
    State(state): State<AppState>,
) -> AppResult<Json<serde_json::Value>> {
    let today = db::today_local();
    let overdue = db::loans::list_overdue(&state.pool).await?;
    Ok(Json(serde_json::json!({
        "overdue": overdue,
        "today": today.to_string(),
    })))
}

pub async fn get_loan(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<crate::models::LoanDetail>> {
    Ok(Json(db::loans::get(&state.pool, id).await?))
}

pub async fn create_loan(
    State(state): State<AppState>,
    Json(payload): Json<NewLoan>,
) -> AppResult<Response> {
    let id = db::loans::issue(&state.pool, &payload).await?;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({ "id": id, "loan": db::loans::get(&state.pool, id).await? })),
    )
        .into_response())
}

#[derive(Debug, Deserialize, Default)]
pub struct ReturnPayload {
    #[serde(default)]
    pub notes: Option<String>,
}

pub async fn return_loan(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    payload: Option<Json<ReturnPayload>>,
) -> AppResult<Json<serde_json::Value>> {
    let notes = payload.and_then(|Json(p)| p.notes);
    let reservation = db::loans::return_loan(&state.pool, id, notes.as_deref()).await?;
    Ok(Json(serde_json::json!({
        "id": id,
        "loan": db::loans::get(&state.pool, id).await?,
        // Ha a könyvre van várakozó, itt az átvételre váró foglalás adatai.
        "reservation": reservation,
    })))
}

#[derive(Debug, Deserialize, Default)]
pub struct ExtendPayload {
    #[serde(default)]
    pub days: Option<i64>,
}

pub async fn extend_loan(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    payload: Option<Json<ExtendPayload>>,
) -> AppResult<Json<serde_json::Value>> {
    let days = payload.and_then(|Json(p)| p.days);
    let new_due = db::loans::extend(&state.pool, id, days).await?;
    Ok(Json(serde_json::json!({
        "id": id,
        "due_date": new_due.to_string(),
        "loan": db::loans::get(&state.pool, id).await?,
    })))
}

#[derive(Debug, Deserialize)]
pub struct LendableQuery {
    pub book_id: i64,
    pub member_id: i64,
}

pub async fn check_lendable(
    State(state): State<AppState>,
    Query(query): Query<LendableQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let decision: LoanDecision =
        db::loans::check_lendable(&state.pool, query.book_id, query.member_id).await?;
    Ok(Json(serde_json::json!({
        "allowed": decision.is_allowed(),
        "reason_key": decision.error_key(),
    })))
}

// ---------------------------------------------------------------------------
// Irányítópult és riportok
// ---------------------------------------------------------------------------

pub async fn dashboard(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let settings = db::settings::load(&state.pool).await?;
    let stats = db::reports::dashboard_stats(&state.pool, settings.due_soon_days).await?;
    let breakdown = db::reports::category_breakdown(&state.pool).await?;
    let overdue = db::reports::overdue_warnings(&state.pool, 50).await?;
    let due_soon = db::reports::due_soon_warnings(&state.pool, settings.due_soon_days, 50).await?;

    Ok(Json(serde_json::json!({
        "stats": stats,
        "by_category": breakdown,
        "overdue": overdue,
        "due_soon": due_soon,
        "settings": settings,
    })))
}

#[derive(Debug, Deserialize)]
pub struct LimitQuery {
    pub limit: Option<i64>,
}

pub async fn top_books(
    State(state): State<AppState>,
    Query(query): Query<LimitQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let items = db::reports::top_books(&state.pool, query.limit.unwrap_or(20)).await?;
    Ok(Json(serde_json::json!({ "items": items })))
}

pub async fn top_members(
    State(state): State<AppState>,
    Query(query): Query<LimitQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let items = db::reports::top_members(&state.pool, query.limit.unwrap_or(20)).await?;
    Ok(Json(serde_json::json!({ "items": items })))
}

#[derive(Debug, Deserialize)]
pub struct InventoryQuery {
    pub category: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
}

pub async fn inventory(
    State(state): State<AppState>,
    Query(query): Query<InventoryQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let items = db::books::inventory(
        &state.pool,
        query.category.as_deref(),
        query.from.as_deref(),
        query.to.as_deref(),
    )
    .await?;
    Ok(Json(serde_json::json!({
        "items": items,
        "generated_at": db::now_local().format("%Y-%m-%dT%H:%M:%S").to_string(),
    })))
}

// ---------------------------------------------------------------------------
// Beállítások és mentés
// ---------------------------------------------------------------------------

pub async fn get_settings(State(state): State<AppState>) -> AppResult<Json<Settings>> {
    Ok(Json(db::settings::load(&state.pool).await?))
}

#[derive(Debug, Deserialize)]
pub struct SettingsPayload {
    pub loan_period_days: Option<i64>,
    pub max_loans_per_member: Option<i64>,
    pub extension_days: Option<i64>,
    pub due_soon_days: Option<i64>,
    pub auto_backup_enabled: Option<bool>,
    pub auto_backup_interval_hours: Option<i64>,
    pub auto_backup_keep: Option<i64>,
    pub reservation_hold_days: Option<i64>,
    pub max_reservations_per_member: Option<i64>,
    pub default_language: Option<String>,
    pub library_name: Option<String>,
    pub currency: Option<String>,
}

pub async fn put_settings(
    State(state): State<AppState>,
    Json(payload): Json<SettingsPayload>,
) -> AppResult<Json<Settings>> {
    let mut pairs: Vec<(SettingKey, String)> = Vec::new();

    if let Some(v) = payload.loan_period_days {
        validate_positive(v, 1, 365, "loan_period_days")?;
        pairs.push((SettingKey::LoanPeriodDays, v.to_string()));
    }
    if let Some(v) = payload.max_loans_per_member {
        validate_positive(v, 1, 100, "max_loans_per_member")?;
        pairs.push((SettingKey::MaxLoansPerMember, v.to_string()));
    }
    if let Some(v) = payload.extension_days {
        validate_positive(v, 1, 365, "extension_days")?;
        pairs.push((SettingKey::ExtensionDays, v.to_string()));
    }
    if let Some(v) = payload.due_soon_days {
        validate_positive(v, 1, 60, "due_soon_days")?;
        pairs.push((SettingKey::DueSoonDays, v.to_string()));
    }
    if let Some(v) = payload.auto_backup_enabled {
        pairs.push((
            SettingKey::AutoBackupEnabled,
            if v { "1" } else { "0" }.to_string(),
        ));
    }
    if let Some(v) = payload.auto_backup_interval_hours {
        validate_positive(v, 1, 720, "auto_backup_interval_hours")?;
        pairs.push((SettingKey::AutoBackupIntervalHours, v.to_string()));
    }
    if let Some(v) = payload.auto_backup_keep {
        validate_positive(v, 1, 365, "auto_backup_keep")?;
        pairs.push((SettingKey::AutoBackupKeep, v.to_string()));
    }
    if let Some(v) = payload.reservation_hold_days {
        validate_positive(v, 1, 60, "reservation_hold_days")?;
        pairs.push((SettingKey::ReservationHoldDays, v.to_string()));
    }
    if let Some(v) = payload.max_reservations_per_member {
        validate_positive(v, 1, 50, "max_reservations_per_member")?;
        pairs.push((SettingKey::MaxReservationsPerMember, v.to_string()));
    }
    if let Some(v) = payload.default_language.clone() {
        let lang = Language::parse(&v).ok_or_else(|| {
            AppError::bad_request("err_validation")
                .with_detail(format!("nem támogatott nyelv: {v}"))
        })?;
        pairs.push((SettingKey::DefaultLanguage, lang.code().to_string()));
    }
    if let Some(v) = payload.library_name.clone() {
        pairs.push((SettingKey::LibraryName, v));
    }
    if let Some(v) = payload.currency.clone() {
        pairs.push((SettingKey::Currency, v));
    }

    db::settings::set_many(&state.pool, &pairs).await?;
    Ok(Json(db::settings::load(&state.pool).await?))
}

fn validate_positive(value: i64, min: i64, max: i64, field: &'static str) -> AppResult<()> {
    if (min..=max).contains(&value) {
        Ok(())
    } else {
        Err(AppError::bad_request("err_validation").with_detail(format!(
            "{field}: {value} a [{min}, {max}] tartományon kívül esik"
        )))
    }
}

// ---------------------------------------------------------------------------
// Foglalások / várólista
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
pub struct ReservationListQuery {
    pub state: Option<String>,
    pub book_id: Option<i64>,
    pub member_id: Option<i64>,
}

pub async fn list_reservations(
    State(state): State<AppState>,
    Query(query): Query<ReservationListQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let items = db::reservations::list(
        &state.pool,
        &crate::models::ReservationFilter {
            state: query.state,
            book_id: query.book_id,
            member_id: query.member_id,
        },
    )
    .await?;
    Ok(Json(serde_json::json!({
        "items": items,
        "today": db::today_local().to_string(),
    })))
}

pub async fn create_reservation(
    State(state): State<AppState>,
    Json(payload): Json<crate::models::NewReservation>,
) -> AppResult<Response> {
    let id = db::reservations::create(&state.pool, &payload).await?;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "id": id,
            "reservation": db::reservations::get(&state.pool, id).await?,
        })),
    )
        .into_response())
}

/// Foglalás lemondása; ha félretett foglalás volt, a `promoted` a következő várakozó.
pub async fn cancel_reservation(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    let promoted = db::reservations::cancel(&state.pool, id).await?;
    Ok(Json(serde_json::json!({
        "reservation": db::reservations::get(&state.pool, id).await?,
        "promoted": promoted,
    })))
}

// ---------------------------------------------------------------------------
// Tárolt (zip-elt) mentések
// ---------------------------------------------------------------------------

use crate::services::backup;

pub async fn list_backups(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let (items, directory) = match state.backup_dir.as_deref() {
        Some(dir) => (backup::list(dir).await?, Some(dir.display().to_string())),
        None => (Vec::new(), None),
    };
    Ok(Json(
        serde_json::json!({ "items": items, "directory": directory }),
    ))
}

/// Azonnali (kézi) mentés a mentési mappába.
pub async fn create_backup(State(state): State<AppState>) -> AppResult<Response> {
    let info = backup::run(&state, backup::BackupKind::Manual).await?;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({ "backup": info })),
    )
        .into_response())
}

pub async fn download_stored_backup(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> AppResult<Response> {
    let dir = state
        .backup_dir
        .as_deref()
        .ok_or_else(|| AppError::not_found("err_not_found"))?;
    let path = backup::resolve(dir, &name)?;
    let bytes = tokio::fs::read(&path).await?;
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        bytes,
    )
        .into_response())
}

pub async fn delete_stored_backup(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> AppResult<StatusCode> {
    let dir = state
        .backup_dir
        .as_deref()
        .ok_or_else(|| AppError::not_found("err_not_found"))?;
    let path = backup::resolve(dir, &name)?;
    tokio::fs::remove_file(path).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Teljes adatbázis-mentés: konzisztens SQLite-fájl (`VACUUM INTO`), amely a
/// könyveken kívül az olvasókat, kölcsönzéseket és beállításokat is tartalmazza.
/// (Korábban csak a könyvek CSV-jét adta vissza, ami nem teljes mentés.)
pub async fn download_backup(State(state): State<AppState>) -> AppResult<Response> {
    let stamp = db::now_local().format("%Y%m%d-%H%M%S").to_string();
    let tmp_path = std::env::temp_dir().join(format!(
        "prometheus-backup-{}-{}.sqlite",
        std::process::id(),
        stamp
    ));
    let _ = std::fs::remove_file(&tmp_path);

    // A `VACUUM INTO` célfájlját SQL-literálként adjuk át, ezért az idézőjeleket
    // duplázzuk (a temp-útvonal nem felhasználói bemenet, de így is biztonságos).
    let target = tmp_path.to_string_lossy().replace('\'', "''");
    sqlx::query(&format!("VACUUM INTO '{target}'"))
        .execute(&state.pool)
        .await?;

    let bytes = tokio::fs::read(&tmp_path).await;
    let _ = tokio::fs::remove_file(&tmp_path).await;
    let bytes = bytes?;

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/vnd.sqlite3".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"prometheus-backup-{stamp}.sqlite\""),
            ),
        ],
        bytes,
    )
        .into_response())
}
