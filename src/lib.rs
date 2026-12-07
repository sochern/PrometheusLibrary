//! Prometheus Library – könyvtárkezelő rendszer (hu / uk / en)
//!
//! A crate két belépési pontot kínál:
//! * [`app`] – a teljes `axum` útvonal-tábla felépítése (tesztelhető, `Router`-t ad vissza);
//! * [`AppState`] – a megosztott alkalmazás-állapot (SQLite kapcsolatkészlet).

pub mod db;
pub mod error;
pub mod handlers;
pub mod i18n;
pub mod models;
pub mod services;
pub mod single_instance;

/// Rendszerterületi tálcaikon (csak Windows).
#[cfg(windows)]
pub mod tray;

use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::FromRef;
use sqlx::SqlitePool;

/// Az alkalmazás megosztott állapota.
#[derive(Clone, Debug)]
pub struct AppState {
    pub pool: SqlitePool,
    /// A (zip-elt) adatbázismentések mappája; `None`, ha nincs mentési hely.
    pub backup_dir: Option<PathBuf>,
    /// Egyszerre csak egy mentés készülhet (kézi és automatikus között is).
    pub backup_lock: Arc<tokio::sync::Mutex<()>>,
}

impl FromRef<AppState> for SqlitePool {
    fn from_ref(state: &AppState) -> Self {
        state.pool.clone()
    }
}

impl AppState {
    pub fn new(pool: SqlitePool) -> Self {
        Self {
            pool,
            backup_dir: None,
            backup_lock: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    /// Beállítja a mentések mappáját.
    pub fn with_backup_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.backup_dir = Some(dir.into());
        self
    }
}

/// A teljes útvonal-tábla felépítése.
pub fn app(state: AppState) -> axum::Router {
    handlers::router(state)
}
