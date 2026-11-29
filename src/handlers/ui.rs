//! Beágyazott webes felület kiszolgálása (`rust-embed`).
//!
//! A `static/` mappa tartalma a binárisba kerül, így a program egyetlen
//! futtatható fájlként is kiszolgálja a teljes felületet.

use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use rust_embed::RustEmbed;

use crate::AppState;

/// A beágyazott statikus állományok.
#[derive(RustEmbed)]
#[folder = "static/"]
struct Assets;

/// Statikus útvonalak (`/`, `/static/*`, favicon).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(index))
        .route("/favicon.ico", get(favicon))
        .route("/static/{*path}", get(static_file))
}

/// A kezdőlap: a beágyazott `index.html`.
async fn index() -> Response {
    match Assets::get("index.html") {
        Some(content) => (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            content.data.into_owned(),
        )
            .into_response(),
        None => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "a beágyazott index.html hiányzik",
        )
            .into_response(),
    }
}

async fn favicon() -> Response {
    match Assets::get("favicon.ico") {
        Some(content) => (
            [(header::CONTENT_TYPE, "image/x-icon")],
            content.data.into_owned(),
        )
            .into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    }
}

/// Bármely `static/` alatti állomány kiszolgálása helyes MIME-típussal.
async fn static_file(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches("/static/");
    match Assets::get(path) {
        Some(content) => {
            let mime = mime_guess::from_path(path).first_or_octet_stream();
            (
                [(header::CONTENT_TYPE, mime.as_ref())],
                content.data.into_owned(),
            )
                .into_response()
        }
        None => (StatusCode::NOT_FOUND, "nem található").into_response(),
    }
}

/// Bármely ismeretlen útvonalra az `index.html`-t adjuk vissza (SPA routing),
/// kivéve az `/api` alatti kéréseket, amelyekre 404 a helyes válasz.
pub async fn spa_fallback(uri: Uri) -> Response {
    if uri.path().starts_with("/api") {
        return (StatusCode::NOT_FOUND, "ismeretlen API végpont").into_response();
    }
    index().await
}
