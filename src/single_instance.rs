//! Egypéldányos védelem.
//!
//! A program indulásakor egy zárfájlt (`<adatbázis>.lock`) nyit meg, és
//! kizárólagos zárat kér rá. A zárat az operációs rendszer tartja nyilván, így
//! az automatikusan felszabadul, ha a folyamat kilép vagy összeomlik – nem
//! maradhat „árva” zár egy összeomlott példány után.
//!
//! Ha a zár nem szerezhető meg, akkor már fut egy példány, és a hívó ezt
//! felhasználóbarát, háromnyelvű üzenettel jelzi a felhasználónak.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};

/// A futó példány zára. Amíg ez az érték él, addig a zár a miénk.
#[derive(Debug)]
pub struct InstanceLock {
    file: File,
    path: PathBuf,
}

impl InstanceLock {
    /// Megszerzi a zárat az adatbázis melletti zárfájlra.
    ///
    /// * `Ok(Some(lock))` – nincs másik példány, a zár a miénk;
    /// * `Ok(None)` – már fut egy példány;
    /// * `Err(_)` – a zárfájl nem hozható létre vagy nem zárható le.
    pub fn acquire(db_path: impl AsRef<Path>) -> AppResult<Option<Self>> {
        let path = lock_path(db_path.as_ref());
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() && !parent.exists() {
                std::fs::create_dir_all(parent)?;
            }
        }

        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&path)?;

        match file.try_lock() {
            Ok(()) => Ok(Some(Self { file, path })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(AppError::Io(e)),
        }
    }

    /// A zárfájl útvonala (naplózáshoz és a súgóhoz).
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        // A zárat a fájl lezárása is felszabadítja, de explicit is jelzünk.
        let _ = self.file.unlock();
    }
}

/// A zárfájl útvonala: az adatbázisfájl neve `.lock` utótaggal.
pub fn lock_path(db_path: &Path) -> PathBuf {
    let mut name = db_path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| std::ffi::OsString::from("library.sqlite"));
    name.push(".lock");
    db_path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_path_appends_suffix() {
        let path = lock_path(Path::new("data/library.sqlite"));
        assert_eq!(path, PathBuf::from("data/library.sqlite.lock"));
    }

    #[test]
    fn second_acquire_is_refused_until_released() {
        let dir = std::env::temp_dir().join(format!("pl-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("teszt.sqlite");

        let first = InstanceLock::acquire(&db).unwrap();
        assert!(first.is_some(), "az első zár megszerezhető");

        let second = InstanceLock::acquire(&db).unwrap();
        assert!(second.is_none(), "a második zár nem szerezhető meg");

        drop(first);

        let third = InstanceLock::acquire(&db).unwrap();
        assert!(third.is_some(), "felszabadítás után újra megszerezhető");

        drop(third);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
