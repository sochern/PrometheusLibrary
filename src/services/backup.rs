//! Adatbázismentések: konzisztens SQLite-pillanatkép (`VACUUM INTO`), zip-be csomagolva.
//!
//! * A fájlnév: `prometheus-backup-ÉÉÉÉHHNN-ÓÓPPMM-auto.zip` (vagy `-manual.zip`).
//!   A zip egyetlen `library-….sqlite` fájlt tartalmaz.
//! * Az **automatikus** mentések számát a megőrzési szabály korlátozza (a legrégebbiek
//!   törlődnek); a **kézi** mentéseket a program sosem törli magától.
//! * A mentés ideiglenes `.part` fájlba készül, és csak elkészülte után kapja meg a
//!   végleges nevét, így megszakadt mentés nem marad félkész zipként.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::NaiveDateTime;
use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::{db, AppState};

const PREFIX: &str = "prometheus-backup-";
const TIMESTAMP_FORMAT: &str = "%Y%m%d-%H%M%S";

/// A mentés típusa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BackupKind {
    Auto,
    Manual,
}

impl BackupKind {
    fn suffix(self) -> &'static str {
        match self {
            BackupKind::Auto => "auto",
            BackupKind::Manual => "manual",
        }
    }
}

/// Egy tárolt mentés adatai.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackupInfo {
    pub name: String,
    pub size_bytes: u64,
    /// Helyi idő szerint, `ÉÉÉÉ-HH-NN ÓÓ:PP:MM`.
    pub created_at: String,
    pub kind: BackupKind,
}

/// A fájlnévből kiolvassa a keletkezés idejét és a típust; `None`, ha a név nem
/// a program által készített mentésé. Ez egyben az útvonal-bejárás elleni védelem
/// is: csak szigorúan ilyen alakú nevet fogadunk el.
pub fn parse_name(name: &str) -> Option<(NaiveDateTime, BackupKind)> {
    let rest = name.strip_prefix(PREFIX)?.strip_suffix(".zip")?;
    let (stamp, kind) = rest.rsplit_once('-')?;
    let kind = match kind {
        "auto" => BackupKind::Auto,
        "manual" => BackupKind::Manual,
        _ => return None,
    };
    if stamp.len() != 15 || !stamp.chars().all(|c| c.is_ascii_digit() || c == '-') {
        return None;
    }
    let at = NaiveDateTime::parse_from_str(stamp, TIMESTAMP_FORMAT).ok()?;
    Some((at, kind))
}

fn backup_dir(state: &AppState) -> AppResult<&Path> {
    state
        .backup_dir
        .as_deref()
        .ok_or_else(|| AppError::Internal("a mentési mappa nincs beállítva".to_string()))
}

/// Új mentés készítése a megadott mappába. A `dir` létrejön, ha még nincs.
pub async fn create(
    pool: &sqlx::SqlitePool,
    dir: &Path,
    kind: BackupKind,
) -> AppResult<BackupInfo> {
    tokio::fs::create_dir_all(dir).await?;

    let now = db::now_local();
    let stamp = now.format(TIMESTAMP_FORMAT).to_string();
    let inner_name = format!("library-{stamp}.sqlite");
    let final_name = format!("{PREFIX}{stamp}-{}.zip", kind.suffix());
    let final_path = dir.join(&final_name);
    let part_path = dir.join(format!("{final_name}.part"));
    let snapshot = dir.join(format!("{final_name}.snapshot"));

    // Azonos másodpercben készült második mentés ne írja felül az elsőt.
    if final_path.exists() {
        return Err(AppError::conflict("err_conflict").with_detail(final_name));
    }
    let _ = tokio::fs::remove_file(&snapshot).await;

    // 1. Konzisztens pillanatkép (az éles adatbázis közben használható marad).
    let target = snapshot.to_string_lossy().replace('\'', "''");
    sqlx::query(&format!("VACUUM INTO '{target}'"))
        .execute(pool)
        .await?;

    // 2. Tömörítés háttérszálon.
    let (snap, part, fin, inner) = (
        snapshot.clone(),
        part_path.clone(),
        final_path.clone(),
        inner_name,
    );
    let result = tokio::task::spawn_blocking(move || -> std::io::Result<()> {
        let file = std::fs::File::create(&part)?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(6));
        zip.start_file(inner, options)
            .map_err(std::io::Error::other)?;
        let mut source = std::fs::File::open(&snap)?;
        std::io::copy(&mut source, &mut zip)?;
        let mut file = zip.finish().map_err(std::io::Error::other)?;
        file.flush()?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&part, &fin)
    })
    .await
    .map_err(|e| AppError::Internal(format!("mentési szál hiba: {e}")))?;

    let _ = tokio::fs::remove_file(&snapshot).await;
    if let Err(e) = result {
        let _ = tokio::fs::remove_file(&part_path).await;
        return Err(e.into());
    }

    let size_bytes = tokio::fs::metadata(&final_path).await?.len();
    Ok(BackupInfo {
        name: final_name,
        size_bytes,
        created_at: now.format("%Y-%m-%d %H:%M:%S").to_string(),
        kind,
    })
}

/// A mentések listája, legújabb elöl. A nem a program által készített fájlokat kihagyja.
pub async fn list(dir: &Path) -> AppResult<Vec<BackupInfo>> {
    let mut out = Vec::new();
    let mut entries = match tokio::fs::read_dir(dir).await {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(e.into()),
    };
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some((at, kind)) = parse_name(&name) else {
            continue;
        };
        let meta = entry.metadata().await?;
        if !meta.is_file() {
            continue;
        }
        out.push(BackupInfo {
            name,
            size_bytes: meta.len(),
            created_at: at.format("%Y-%m-%d %H:%M:%S").to_string(),
            kind,
        });
    }
    out.sort_by(|a, b| b.name.cmp(&a.name));
    Ok(out)
}

/// Az automatikus mentések közül csak a legújabb `keep` db marad meg.
/// Visszaadja a törölt fájlok számát.
pub async fn prune(dir: &Path, keep: i64) -> AppResult<usize> {
    let keep = keep.clamp(1, 365) as usize;
    let autos: Vec<BackupInfo> = list(dir)
        .await?
        .into_iter()
        .filter(|b| b.kind == BackupKind::Auto)
        .collect();
    let mut removed = 0;
    for old in autos.into_iter().skip(keep) {
        if tokio::fs::remove_file(dir.join(&old.name)).await.is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

/// Egy mentés teljes útvonala; csak érvényes nevű, létező fájlt ad vissza.
pub fn resolve(dir: &Path, name: &str) -> AppResult<PathBuf> {
    if parse_name(name).is_none() {
        return Err(AppError::bad_request("err_invalid_request"));
    }
    let path = dir.join(name);
    if !path.is_file() {
        return Err(AppError::not_found("err_not_found"));
    }
    Ok(path)
}

/// Esedékes-e az új automatikus mentés: nincs még mentés, vagy a legutóbbi
/// (típustól függetlenül) legalább `interval_hours` órával ezelőtt készült.
pub fn is_due(latest: Option<NaiveDateTime>, now: NaiveDateTime, interval_hours: i64) -> bool {
    match latest {
        None => true,
        Some(at) => now.signed_duration_since(at) >= chrono::Duration::hours(interval_hours.max(1)),
    }
}

/// Egy mentés + az automatikus mentések tisztítása, a közös zár alatt.
pub async fn run(state: &AppState, kind: BackupKind) -> AppResult<BackupInfo> {
    let dir = backup_dir(state)?.to_path_buf();
    let _guard = state.backup_lock.lock().await;
    let info = create(&state.pool, &dir, kind).await?;
    let settings = db::settings::load(&state.pool).await?;
    if let Err(e) = prune(&dir, settings.auto_backup_keep).await {
        tracing::warn!(error = %e, "a régi mentések törlése nem sikerült");
    }
    Ok(info)
}

/// Egyetlen ütemezői lépés: ha be van kapcsolva és esedékes, mentést készít.
/// Igaz, ha mentés készült.
pub async fn tick(state: &AppState) -> AppResult<bool> {
    let Some(dir) = state.backup_dir.as_deref() else {
        return Ok(false);
    };
    let settings = db::settings::load(&state.pool).await?;
    if !settings.auto_backup_enabled {
        return Ok(false);
    }
    let latest = list(dir)
        .await?
        .iter()
        .filter_map(|b| parse_name(&b.name).map(|(at, _)| at))
        .max();
    if !is_due(latest, db::now_local(), settings.auto_backup_interval_hours) {
        return Ok(false);
    }
    run(state, BackupKind::Auto).await?;
    Ok(true)
}

/// Háttérfeladat: percenként ellenőrzi, esedékes-e az automatikus mentés.
/// Az első ellenőrzés röviddel az indulás után történik, így a leállás alatt
/// kimaradt mentés pótlódik.
pub fn spawn_scheduler(state: AppState) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(15)).await;
        loop {
            match tick(&state).await {
                Ok(true) => tracing::info!("automatikus adatbázismentés elkészült"),
                Ok(false) => {}
                Err(e) => tracing::warn!(error = %e, "az automatikus mentés nem sikerült"),
            }
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, 7)
            .unwrap()
            .and_hms_opt(h, m, 0)
            .unwrap()
    }

    #[test]
    fn names_are_parsed_strictly() {
        let (when, kind) = parse_name("prometheus-backup-20261207-103000-auto.zip").unwrap();
        assert_eq!(when, at(10, 30));
        assert_eq!(kind, BackupKind::Auto);
        assert_eq!(
            parse_name("prometheus-backup-20261207-103000-manual.zip")
                .unwrap()
                .1,
            BackupKind::Manual
        );

        for bad in [
            "../prometheus-backup-20261207-103000-auto.zip",
            "prometheus-backup-20261207-103000-auto.zip.part",
            "prometheus-backup-20261207-103000-other.zip",
            "prometheus-backup-2026120-103000-auto.zip",
            "prometheus-backup-20261340-103000-auto.zip",
            "library.sqlite",
            "",
        ] {
            assert!(parse_name(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn due_logic_follows_the_interval() {
        assert!(is_due(None, at(12, 0), 24));
        assert!(!is_due(Some(at(10, 0)), at(12, 0), 3));
        assert!(is_due(Some(at(9, 0)), at(12, 0), 3));
        assert!(is_due(Some(at(9, 0)), at(12, 0), 0), "a minimum 1 óra");
    }

    #[test]
    fn resolve_rejects_traversal_and_missing_files() {
        let dir = std::env::temp_dir();
        assert!(matches!(
            resolve(&dir, "../etc/passwd"),
            Err(AppError::BadRequest { .. })
        ));
        assert!(matches!(
            resolve(&dir, "prometheus-backup-20200101-000000-auto.zip"),
            Err(AppError::NotFound { .. })
        ));
    }
}
