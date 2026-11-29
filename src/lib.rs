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

use axum::extract::FromRef;
use sqlx::SqlitePool;

/// Az alkalmazás megosztott állapota.
#[derive(Clone, Debug)]
pub struct AppState {
    pub pool: SqlitePool,
}

impl FromRef<AppState> for SqlitePool {
    fn from_ref(state: &AppState) -> Self {
        state.pool.clone()
    }
}

impl AppState {
    pub fn new(pool: SqlitePool) -> Self {
        Self { pool }
    }
}

/// A teljes útvonal-tábla felépítése.
pub fn app(state: AppState) -> axum::Router {
    handlers::router(state)
}
