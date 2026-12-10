//! HTTP-réteg: útvonalak, kinyerők (extractor) és handlerek.

pub mod api;
pub mod importer;
pub mod ui;

use axum::extract::{DefaultBodyLimit, FromRequestParts, Query, Request};
use axum::http::request::Parts;
use axum::http::{header, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::Router;
use serde::Deserialize;
use tower_http::compression::CompressionLayer;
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
        .route("/books/check-duplicates", post(api::check_duplicates))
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
        .route(
            "/reservations",
            get(api::list_reservations).post(api::create_reservation),
        )
        .route("/reservations/{id}/cancel", post(api::cancel_reservation))
        .route("/backup", get(api::download_backup))
        .route("/backups", get(api::list_backups).post(api::create_backup))
        .route(
            "/backups/{name}",
            get(api::download_stored_backup).delete(api::delete_stored_backup),
        )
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
        // Az axum alapból 2 MiB-ban korlátozza a multipart feltöltést; a
        // `RequestBodyLimitLayer` ezt nem emeli meg, ezért kell a `DefaultBodyLimit` is.
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES))
        .layer(RequestBodyLimitLayer::new(MAX_UPLOAD_BYTES))
        .layer(TraceLayer::new_for_http())
        // A legkülső réteg: idegen weboldalak (CSRF) és DNS-rebinding ellen.
        .layer(middleware::from_fn(local_only_guard))
        .with_state(state)
}

/// Csak helyi, azonos eredetű kéréseket enged át.
///
/// A program a 127.0.0.1-en hallgat, de a böngészőben megnyitott bármely
/// idegen weboldal küldhet kérést a `http://127.0.0.1:3000/api/...` címre
/// (például könyv- vagy olvasótörlést). A korábbi, mindent engedő CORS-szabály
/// ezt még meg is könnyítette. Itt:
/// * a `Host` fejléc csak loopback név lehet (DNS-rebinding ellen), és
/// * ha van `Origin` fejléc, annak meg kell egyeznie a `Host`-tal.
async fn local_only_guard(request: Request, next: Next) -> Response {
    let headers = request.headers();
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    if !host.is_empty() && !is_loopback_host(host) {
        return (StatusCode::FORBIDDEN, "csak helyi hozzáférés engedélyezett").into_response();
    }

    if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        let origin_host = origin.split("://").nth(1).unwrap_or(origin);
        if !host.is_empty() && !origin_host.eq_ignore_ascii_case(host) {
            return (StatusCode::FORBIDDEN, "idegen eredetű kérés").into_response();
        }
    }

    next.run(request).await
}

/// `localhost`, `127.0.0.1` vagy `[::1]` (tetszőleges porttal).
fn is_loopback_host(host: &str) -> bool {
    let name = if let Some(rest) = host.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        host.split(':').next().unwrap_or("")
    };
    matches!(
        name.to_ascii_lowercase().as_str(),
        "localhost" | "127.0.0.1" | "::1"
    )
}

/// Segéd: olvasó létezésének ellenőrzése.
pub async fn ensure_category(pool: &sqlx::SqlitePool, prefix: &str) -> AppResult<()> {
    db::categories::ensure(pool, prefix).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_hosts_are_recognised() {
        assert!(is_loopback_host("127.0.0.1:3000"));
        assert!(is_loopback_host("localhost:3000"));
        assert!(is_loopback_host("LOCALHOST"));
        assert!(is_loopback_host("[::1]:8080"));
        assert!(!is_loopback_host("evil.example:3000"));
        assert!(!is_loopback_host("127.0.0.1.evil.example"));
        assert!(!is_loopback_host("192.168.1.10:3000"));
    }
}
