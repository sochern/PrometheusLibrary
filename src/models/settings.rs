//! Beállítások (kulcs-érték) modell.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// Beállítás-kulcsok típusos felsorolása.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingKey {
    LoanPeriodDays,
    MaxLoansPerMember,
    ExtensionDays,
    DefaultLanguage,
    LibraryName,
    Currency,
    DueSoonDays,
    AutoBackupEnabled,
    AutoBackupIntervalHours,
    AutoBackupKeep,
    ReservationHoldDays,
    MaxReservationsPerMember,
}

impl SettingKey {
    pub const ALL: [SettingKey; 12] = [
        SettingKey::LoanPeriodDays,
        SettingKey::MaxLoansPerMember,
        SettingKey::ExtensionDays,
        SettingKey::DefaultLanguage,
        SettingKey::LibraryName,
        SettingKey::Currency,
        SettingKey::DueSoonDays,
        SettingKey::AutoBackupEnabled,
        SettingKey::AutoBackupIntervalHours,
        SettingKey::AutoBackupKeep,
        SettingKey::ReservationHoldDays,
        SettingKey::MaxReservationsPerMember,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            SettingKey::LoanPeriodDays => "loan_period_days",
            SettingKey::MaxLoansPerMember => "max_loans_per_member",
            SettingKey::ExtensionDays => "extension_days",
            SettingKey::DefaultLanguage => "default_language",
            SettingKey::LibraryName => "library_name",
            SettingKey::Currency => "currency",
            SettingKey::DueSoonDays => "due_soon_days",
            SettingKey::AutoBackupEnabled => "auto_backup_enabled",
            SettingKey::AutoBackupIntervalHours => "auto_backup_interval_hours",
            SettingKey::AutoBackupKeep => "auto_backup_keep",
            SettingKey::ReservationHoldDays => "reservation_hold_days",
            SettingKey::MaxReservationsPerMember => "max_reservations_per_member",
        }
    }

    pub fn default_value(&self) -> &'static str {
        match self {
            SettingKey::LoanPeriodDays => "30",
            SettingKey::MaxLoansPerMember => "5",
            SettingKey::ExtensionDays => "14",
            SettingKey::DefaultLanguage => "hu",
            SettingKey::LibraryName => "Бібліотека «Прометей» / Prometheus Könyvtár",
            SettingKey::Currency => "HUF",
            SettingKey::DueSoonDays => "3",
            SettingKey::AutoBackupEnabled => "0",
            SettingKey::AutoBackupIntervalHours => "24",
            SettingKey::AutoBackupKeep => "14",
            SettingKey::ReservationHoldDays => "3",
            SettingKey::MaxReservationsPerMember => "5",
        }
    }
}

/// A teljes beállításkészlet, típusosan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub loan_period_days: i64,
    pub max_loans_per_member: i64,
    pub extension_days: i64,
    pub due_soon_days: i64,
    pub default_language: crate::i18n::Language,
    pub library_name: String,
    pub currency: String,
    /// Automatikus adatbázismentés (zip) be van-e kapcsolva.
    pub auto_backup_enabled: bool,
    /// Az automatikus mentések közötti idő órában (1–720).
    pub auto_backup_interval_hours: i64,
    /// Hány automatikus mentést őrizzen meg (1–365); a régebbiek törlődnek.
    pub auto_backup_keep: i64,
    /// Hány napig tartja félre a visszahozott, előjegyzett könyvet (1–60).
    pub reservation_hold_days: i64,
    /// Egy olvasó legfeljebb ennyi nyitott előjegyzést tarthat (1–50).
    pub max_reservations_per_member: i64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            loan_period_days: 30,
            max_loans_per_member: 5,
            extension_days: 14,
            due_soon_days: 3,
            default_language: crate::i18n::Language::Hu,
            library_name: "Бібліотека «Прометей» / Prometheus Könyvtár".to_string(),
            currency: "HUF".to_string(),
            auto_backup_enabled: false,
            auto_backup_interval_hours: 24,
            auto_backup_keep: 14,
            reservation_hold_days: 3,
            max_reservations_per_member: 5,
        }
    }
}

impl Settings {
    /// Nyers kulcs-érték párokból épít, minden hiányzó kulcsra alapértéket használ.
    pub fn from_map(map: &HashMap<String, String>) -> Self {
        let mut s = Settings::default();
        let get = |k: SettingKey| map.get(k.as_str()).cloned();

        if let Some(v) = get(SettingKey::LoanPeriodDays).and_then(|v| v.parse().ok()) {
            s.loan_period_days = v;
        }
        if let Some(v) = get(SettingKey::MaxLoansPerMember).and_then(|v| v.parse().ok()) {
            s.max_loans_per_member = v;
        }
        if let Some(v) = get(SettingKey::ExtensionDays).and_then(|v| v.parse().ok()) {
            s.extension_days = v;
        }
        if let Some(v) = get(SettingKey::DueSoonDays).and_then(|v| v.parse().ok()) {
            s.due_soon_days = v;
        }
        if let Some(v) = get(SettingKey::AutoBackupEnabled) {
            s.auto_backup_enabled = matches!(v.trim(), "1" | "true");
        }
        if let Some(v) =
            get(SettingKey::AutoBackupIntervalHours).and_then(|v| v.parse::<i64>().ok())
        {
            s.auto_backup_interval_hours = v.clamp(1, 720);
        }
        if let Some(v) = get(SettingKey::AutoBackupKeep).and_then(|v| v.parse::<i64>().ok()) {
            s.auto_backup_keep = v.clamp(1, 365);
        }
        if let Some(v) = get(SettingKey::ReservationHoldDays).and_then(|v| v.parse::<i64>().ok()) {
            s.reservation_hold_days = v.clamp(1, 60);
        }
        if let Some(v) =
            get(SettingKey::MaxReservationsPerMember).and_then(|v| v.parse::<i64>().ok())
        {
            s.max_reservations_per_member = v.clamp(1, 50);
        }
        if let Some(v) = get(SettingKey::DefaultLanguage) {
            if let Some(lang) = crate::i18n::Language::parse(&v) {
                s.default_language = lang;
            }
        }
        if let Some(v) = get(SettingKey::LibraryName) {
            if !v.trim().is_empty() {
                s.library_name = v;
            }
        }
        if let Some(v) = get(SettingKey::Currency) {
            if !v.trim().is_empty() {
                s.currency = v;
            }
        }
        s
    }

    /// A kölcsönzési szabályok a beállításokból.
    pub fn loan_policy(&self) -> crate::models::LoanPolicy {
        crate::models::LoanPolicy {
            max_loans_per_member: self.max_loans_per_member,
            loan_period_days: self.loan_period_days,
            extension_days: self.extension_days,
        }
    }
}
