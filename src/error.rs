//! Egységes hibatípus a HTTP-réteghez.
//!
//! Minden felhasználónak megjelenő hibaüzenet három nyelven (`hu`, `uk`, `en`)
//! kerül a válaszba, így a felület a saját nyelvét választhatja ki.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Serialize;

use crate::i18n::{self, Language};

/// Alkalmazás-szintű hiba.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("adatbázis hiba: {0}")]
    Database(#[from] sqlx::Error),

    #[error("migrációs hiba: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),

    #[error("I/O hiba: {0}")]
    Io(#[from] std::io::Error),

    #[error("érvénytelen kérés: {key}")]
    BadRequest {
        key: &'static str,
        detail: Option<String>,
    },

    #[error("nem található: {key}")]
    NotFound {
        key: &'static str,
        detail: Option<String>,
    },

    #[error("ütközés: {key}")]
    Conflict {
        key: &'static str,
        detail: Option<String>,
    },

    #[error("belső hiba: {0}")]
    Internal(String),
}

impl AppError {
    pub fn bad_request(key: &'static str) -> Self {
        Self::BadRequest { key, detail: None }
    }

    pub fn not_found(key: &'static str) -> Self {
        Self::NotFound { key, detail: None }
    }

    pub fn conflict(key: &'static str) -> Self {
        Self::Conflict { key, detail: None }
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        let detail = Some(detail.into());
        match &mut self {
            Self::BadRequest { detail: d, .. }
            | Self::NotFound { detail: d, .. }
            | Self::Conflict { detail: d, .. } => *d = detail,
            _ => {}
        }
        self
    }

    /// A hiba i18n kulcsa (a `hu`/`uk`/`en` szövegekhez).
    pub fn key(&self) -> &'static str {
        match self {
            Self::Database(_) => "err_database",
            Self::Migration(_) => "err_migration",
            Self::Io(_) => "err_io",
            Self::BadRequest { key, .. } => key,
            Self::NotFound { key, .. } => key,
            Self::Conflict { key, .. } => key,
            Self::Internal(_) => "err_internal",
        }
    }

    /// A hiba szöveges részlete (ha van), minden nyelven ugyanaz.
    pub fn detail(&self) -> Option<String> {
        match self {
            Self::BadRequest { detail, .. }
            | Self::NotFound { detail, .. }
            | Self::Conflict { detail, .. } => detail.clone(),
            Self::Database(e) => Some(e.to_string()),
            Self::Migration(e) => Some(e.to_string()),
            Self::Io(e) => Some(e.to_string()),
            Self::Internal(msg) => Some(msg.clone()),
        }
    }

    pub fn status(&self) -> StatusCode {
        match self {
            Self::BadRequest { .. } => StatusCode::BAD_REQUEST,
            Self::NotFound { .. } => StatusCode::NOT_FOUND,
            Self::Conflict { .. } => StatusCode::CONFLICT,
            Self::Database(_) | Self::Migration(_) | Self::Io(_) | Self::Internal(_) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        }
    }

    /// A hiba üzenete egy adott nyelven.
    pub fn message(&self, lang: Language) -> &'static str {
        i18n::t(lang, self.key())
    }
}

/// Géppel olvasható hiba-válasz mindhárom nyelven.
#[derive(Debug, Serialize)]
pub struct ErrorBody {
    pub error: ErrorInfo,
}

#[derive(Debug, Serialize)]
pub struct ErrorInfo {
    pub key: &'static str,
    pub messages: Messages,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Messages {
    pub hu: &'static str,
    pub uk: &'static str,
    pub en: &'static str,
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        if let AppError::Database(ref e) = self {
            tracing::error!(error = %e, "adatbázis hiba");
        }
        let key = self.key();
        let body = ErrorBody {
            error: ErrorInfo {
                key,
                messages: Messages {
                    hu: i18n::t(Language::Hu, key),
                    uk: i18n::t(Language::Uk, key),
                    en: i18n::t(Language::En, key),
                },
                detail: self.detail(),
            },
        };
        (self.status(), Json(body)).into_response()
    }
}

/// Kényelmes `Result` alias a handlerekhez.
pub type AppResult<T> = Result<T, AppError>;
