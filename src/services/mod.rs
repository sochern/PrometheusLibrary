//! Szolgáltatásréteg: CSV import, export és kapcsolódó üzleti logika.

pub mod backup;
pub mod csv_import;
pub mod duplicates;
pub mod export;

pub use csv_import::{
    analyze, clean_isbn, clean_record, clean_text, determine_status, execute, extract_prefix,
    parse_csv_reader, parse_page_count, parse_year, CleanBook, ImportOptions, ImportReport,
    ImportRowProblem, ImportStrategy, ProblemKind, RawRecord, YearParse,
};
pub use export::{CsvExporter, ExportFormat};
