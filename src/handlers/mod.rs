//! HTTP-réteg: útvonalak, kinyerők (extractor) és handlerek.

pub mod api;
pub mod importer;
pub mod ui;

use axum::extract::{FromRequestParts, Query};
use axum::http::request::Parts;
use axum::routing::{get, post, put};
use axum::Router;
use serde::Deserialize;
use tower_http::compression::CompressionLayer;
use tower_http::cors::CorsLayer;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::trace::TraceLayer;

use crate::db;
use crate::error::AppResult;
use crate::i18n::Language;
use crate::AppState;

/// A feltöltött CSV maximális mérete (a valós állomány ~730 kB).
pub const MAX_UPLOAD_BYTES: usize = 32 * 1024 * 1024;

/// Nyelv kinyerése a kérésből: `?lang=uk` query paraméter, majd
/// `Accept-Language` fejléc, végül magyar alapérték.
#[derive(Debug, Clone, Copy)]
pub struct Lang(pub Language);

#[derive(Debug, Deserialize)]
struct LangQuery {
    lang: Option<String>,
}

impl FromRequestParts<AppState> for Lang {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if let Ok(Query(q)) = Query::<LangQuery>::from_request_parts(parts, &()).await {
            if let Some(lang) = q.lang.as_deref().and_then(Language::parse) {
                return Ok(Lang(lang));
            }
        }
        if let Some(value) = parts
            .headers
            .get(axum::http::header::ACCEPT_LANGUAGE)
            .and_then(|v| v.to_str().ok())
        {
            if let Some(lang) = Language::from_accept_language(value) {
                return Ok(Lang(lang));
            }
        }
        Ok(Lang(Language::Hu))
    }
}

/// A teljes útvonal-tábla.
pub fn router(state: AppState) -> Router {
    let api = Router::new()
        // Meta
        .route("/health", get(api::health))
        .route("/i18n/{lang}", get(api::translations))
        // Kategóriák
        .route("/categories", get(api::list_categories))
        .route(
            "/categories/{prefix}/next-location",
            get(api::next_location),
        )
        // Könyvek
        .route("/books", get(api::list_books).post(api::create_book))
        .route(
            "/books/{id}",
            get(api::get_book)
                .put(api::update_book)
                .patch(api::patch_book)
                .delete(api::delete_book),
        )
        .route("/books/{id}/status", put(api::set_book_status))
        .route("/books/{id}/duplicate", post(api::duplicate_book))
        .route("/books/{id}/label", get(api::book_label))
        .route("/books/labels", get(api::book_labels))
        // Olvasók
        .route("/members", get(api::list_members).post(api::create_member))
        .route(
            "/members/{id}",
            get(api::get_member)
                .put(api::update_member)
                .patch(api::patch_member)
                .delete(api::delete_member),
        )
        .route("/members/{id}/active", put(api::set_member_active))
        .route("/members/search", get(api::search_members))
        // Kölcsönzés
        .route("/loans", get(api::list_loans).post(api::create_loan))
        .route("/loans/overdue", get(api::list_overdue_loans))
        .route("/loans/{id}/return", post(api::return_loan))
        .route("/loans/{id}/extend", post(api::extend_loan))
        .route("/loans/{id}", get(api::get_loan))
        .route("/lendable", get(api::check_lendable))
        // Irányítópult és riportok
        .route("/dashboard", get(api::dashboard))
        .route("/reports/top-books", get(api::top_books))
        .route("/reports/top-members", get(api::top_members))
        .route("/inventory", get(api::inventory))
        // Beállítások
        .route("/settings", get(api::get_settings).put(api::put_settings))
        .route("/backup", get(api::download_backup))
        // Import / export
        .route("/import/preview", post(importer::import_preview))
        .route("/import/run", post(importer::import_run))
        .route("/export/books", get(importer::export_books))
        .route("/export/loans", get(importer::export_loans))
        .route("/export/members", get(importer::export_members))
        .route("/export/inventory", get(importer::export_inventory));

    Router::new()
        .nest("/api", api)
        .merge(ui::routes())
        .fallback(ui::spa_fallback)
        .layer(CompressionLayer::new())
        .layer(RequestBodyLimitLayer::new(MAX_UPLOAD_BYTES))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Segéd: olvasó létezésének ellenőrzése.
pub async fn ensure_category(pool: &sqlx::SqlitePool, prefix: &str) -> AppResult<()> {
    db::categories::ensure(pool, prefix).await?;
    Ok(())
}
