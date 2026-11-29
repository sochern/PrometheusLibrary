//! CSV import és export HTTP-handlerek (fájlfeltöltés + letöltés).

use axum::extract::{Multipart, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;

use super::Lang;
use crate::db;
use crate::error::{AppError, AppResult};
use crate::i18n::Language;
use crate::models::BookFilter;
use crate::services::csv_import::{
    self, ImportOptions, ImportReport, ImportStrategy,
};
use crate::services::export::{self, ExportFormat};
use crate::AppState;

/// Feltöltött CSV bemenet.
struct Upload {
    filename: String,
    bytes: Vec<u8>,
    options: ImportOptions,
}

/// Multipart feldolgozás: `file` mező + `strategy`, `dry_run`, `auto_create`.
async fn read_multipart(mut multipart: Multipart, dry_run_override: bool) -> AppResult<Upload> {
    let mut bytes: Option<Vec<u8>> = None;
    let mut filename = String::from("feltoltes.csv");
    let mut strategy = ImportStrategy::Skip;
    let mut auto_create = true;
    let mut dry_run = dry_run_override;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::bad_request("err_csv_parse").with_detail(e.to_string()))?
    {
        let name = field.name().unwrap_or_default().to_string();
        match name.as_str() {
            "file" => {
                if let Some(fname) = field.file_name() {
                    filename = fname.to_string();
                }
                let data = field
                    .bytes()
                    .await
                    .map_err(|e| AppError::bad_request("err_csv_parse").with_detail(e.to_string()))?;
                bytes = Some(data.to_vec());
            }
            "strategy" => {
                let value = field.text().await.unwrap_or_default();
                strategy = match value.trim().to_ascii_lowercase().as_str() {
                    "overwrite" | "felulir" | "felülír" => ImportStrategy::Overwrite,
                    _ => ImportStrategy::Skip,
                };
            }
            "dry_run" | "dryrun" => {
                let value = field.text().await.unwrap_or_default();
                let v = value.trim().to_ascii_lowercase();
                dry_run = matches!(v.as_str(), "1" | "true" | "yes" | "on" | "");
            }
            "auto_create_categories" | "auto_create" => {
                let value = field.text().await.unwrap_or_default();
                let v = value.trim().to_ascii_lowercase();
                auto_create = !matches!(v.as_str(), "0" | "false" | "no" | "off");
            }
            _ => {
                // Ismeretlen mező: olvassuk ki, hogy a stream ne akadjon meg.
                let _ = field.bytes().await;
            }
        }
    }

    let bytes = match bytes {
        Some(b) if !b.is_empty() => b,
        Some(_) => return Err(AppError::bad_request("err_unsupported_format").with_detail("üres fájl")),
        None => {
            return Err(AppError::bad_request("err_missing_field")
                .with_detail("hiányzó `file` mező"))
        }
    };

    let lower = filename.to_ascii_lowercase();
    if !lower.ends_with(".csv") && !lower.ends_with(".txt") && !lower.ends_with(".tsv") {
        return Err(AppError::bad_request("err_unsupported_format")
            .with_detail(format!("csak CSV tölthető fel, kapott: {filename}")));
    }

    Ok(Upload {
        filename,
        bytes,
        options: ImportOptions {
            strategy,
            dry_run,
            auto_create_categories: auto_create,
        },
    })
}

/// Import előnézet (dry-run) – feltöltött fájlból.
pub async fn import_preview(
    State(state): State<AppState>,
    multipart: Multipart,
) -> AppResult<Json<serde_json::Value>> {
    let upload = read_multipart(multipart, true).await?;
    let records = csv_import::parse_csv_reader(upload.bytes.as_slice())?;
    let report = csv_import::analyze(&state.pool, &records, upload.options).await?;
    Ok(Json(report_json(&upload, &report)))
}

/// Éles import – feltöltött fájlból.
pub async fn import_run(
    State(state): State<AppState>,
    multipart: Multipart,
) -> AppResult<Json<serde_json::Value>> {
    let upload = read_multipart(multipart, false).await?;
    let records = csv_import::parse_csv_reader(upload.bytes.as_slice())?;
    let report = csv_import::execute(&state.pool, &records, upload.options).await?;
    tracing::info!(
        file = %upload.filename,
        rows_read = report.rows_read,
        imported = report.rows_imported,
        updated = report.rows_updated,
        skipped = report.rows_skipped_empty,
        "CSV import befejezve"
    );
    Ok(Json(report_json(&upload, &report)))
}

/// Az import-riport JSON-reprezentációja (a felület három nyelven jeleníti meg).
fn report_json(upload: &Upload, report: &ImportReport) -> serde_json::Value {
    let problems: Vec<serde_json::Value> = report
        .truncated_problems()
        .iter()
        .map(|p| {
            serde_json::json!({
                "row_number": p.row_number,
                "kind": format!("{:?}", p.kind),
                "message_key": p.kind.message_key(),
                "title": p.title,
                "location_code": p.location_code,
                "detail": p.detail,
            })
        })
        .collect();

    let by_category: Vec<serde_json::Value> = {
        let mut pairs: Vec<_> = report.by_category.iter().collect();
        pairs.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
        pairs
            .into_iter()
            .map(|(prefix, count)| {
                serde_json::json!({ "prefix": prefix, "count": count })
            })
            .collect()
    };

    serde_json::json!({
        "dry_run": report.dry_run,
        "filename": upload.filename,
        "strategy": {
            "key": match report.strategy {
                ImportStrategy::Skip => "skip",
                ImportStrategy::Overwrite => "overwrite",
            },
            "label_key": report.strategy.label_key(),
        },
        "rows_read": report.rows_read,
        "rows_imported": report.rows_imported,
        "rows_updated": report.rows_updated,
        "rows_skipped_empty": report.rows_skipped_empty,
        "rows_duplicate": report.rows_duplicate,
        "rows_failed": report.rows_failed,
        "categories_created": report.categories_created,
        "by_category": by_category,
        "problems": problems,
        "problems_truncated": report.problems.len() > problems.len(),
        "summary": report.summary_lines(),
        "auto_create_categories": upload.options.auto_create_categories,
    })
}

// ---------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct ExportQuery {
    pub format: Option<String>,
    pub lang: Option<String>,
    pub q: Option<String>,
    pub category: Option<String>,
    pub status: Option<String>,
    pub year_from: Option<i64>,
    pub year_to: Option<i64>,
    pub sort_by: Option<String>,
    pub sort_dir: Option<String>,
}

fn export_filter(query: &ExportQuery) -> AppResult<BookFilter> {
    let status = match query.status.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Some(crate::models::BookStatus::parse(raw).ok_or_else(|| {
            AppError::bad_request("err_invalid_status").with_detail(format!("státusz: {raw}"))
        })?),
        None => None,
    };
    Ok(BookFilter {
        q: query.q.clone(),
        category: query.category.clone(),
        status,
        year_from: query.year_from,
        year_to: query.year_to,
        sort_by: query.sort_by.clone(),
        sort_dir: query
            .sort_dir
            .as_deref()
            .map(crate::models::SortDir::parse)
            .unwrap_or_default(),
        ..BookFilter::default()
    })
}

/// Könyvkatalógus exportja (teljes vagy szűrt), UTF-8 BOM-mal.
pub async fn export_books(
    State(state): State<AppState>,
    Lang(lang): Lang,
    Query(query): Query<ExportQuery>,
) -> AppResult<Response> {
    let filter = export_filter(&query)?;
    let rows = db::books::all_filtered(&state.pool, &filter).await?;
    let bytes = export::export_books(&rows, lang);
    Ok(csv_response(
        bytes,
        &format!("katalogus-{}", chrono::Utc::now().format("%Y%m%d")),
    ))
}

/// Kölcsönzések exportja.
pub async fn export_loans(
    State(state): State<AppState>,
    Lang(lang): Lang,
) -> AppResult<Response> {
    let rows = db::loans::all(&state.pool).await?;
    let bytes = export::export_loans(&rows, lang);
    Ok(csv_response(
        bytes,
        &format!("kolcsonzesek-{}", chrono::Utc::now().format("%Y%m%d")),
    ))
}

/// Olvasók exportja.
pub async fn export_members(
    State(state): State<AppState>,
    Lang(lang): Lang,
) -> AppResult<Response> {
    let rows = db::members::all(&state.pool).await?;
    let bytes = export::export_members(&rows, lang);
    Ok(csv_response(
        bytes,
        &format!("olvasok-{}", chrono::Utc::now().format("%Y%m%d")),
    ))
}

/// Leltárív exportja.
pub async fn export_inventory(
    State(state): State<AppState>,
    Lang(lang): Lang,
    Query(query): Query<ExportQuery>,
) -> AppResult<Response> {
    let rows = db::books::inventory(
        &state.pool,
        query.category.as_deref(),
        None,
        None,
    )
    .await?;
    let bytes = export::export_inventory_books(&rows, lang)?;
    Ok(csv_response(
        bytes,
        &format!("leltar-{}", chrono::Utc::now().format("%Y%m%d")),
    ))
}

fn csv_response(bytes: Vec<u8>, stem: &str) -> Response {
    let filename = format!("{stem}.csv");
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{filename}\""),
            ),
        ],
        bytes,
    )
        .into_response()
}

/// Az `ExportFormat` másutt is használt segédfüggvénye.
pub fn parse_format(value: Option<&str>) -> Option<ExportFormat> {
    value.and_then(ExportFormat::parse)
}

/// Nyelv feloldása query paraméterből (export végpontokhoz).
pub fn lang_from(value: Option<&str>) -> Language {
    value.and_then(Language::parse).unwrap_or_default()
}
