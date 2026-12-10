//! Prometheus Könyvtár – belépési pont.
//!
//! Elindítja az adatbázist (migrációkkal), elindítja az `axum` szervert a
//! `http://127.0.0.1:3000` címen, és opcionálisan megnyitja a böngészőt.
//! Parancssori argumentumként egy CSV fájl is átadható azonnali importáláshoz.
//!
//! CLI: `--db` / `--import` / `--dry-run` / `--drop-db` / `--port` / `--no-open` / `--no-tray` / `--force` / `--version`.

// Kiadási (release) buildben Windows GUI alrendszer: dupla kattintásra ne
// nyíljon konzolablak. Fejlesztéskor (debug) marad a konzol a naplókhoz.
// Terminálból indítva a program a szülő konzoljához csatlakozik (lásd
// `setup_console`), így a kimenet ott is látható.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::net::SocketAddr;
use std::path::PathBuf;

use prometheus_library::{app, db, AppState};
use tracing_subscriber::EnvFilter;

fn main() {
    #[cfg(windows)]
    setup_console();

    if let Err(error) = run() {
        report_fatal_error(error.as_ref());
        std::process::exit(1);
    }
}

#[tokio::main]
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn")),
        )
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut db_path = db::default_db_path();
    let mut import_file: Option<PathBuf> = None;
    let mut port: u16 = 3000;
    let mut open_browser = true;
    let mut dry_run = false;
    let mut use_tray = true;
    let mut drop_db = false;
    let mut force = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--db" | "--database" => {
                i += 1;
                match args.get(i) {
                    Some(path) => db_path = PathBuf::from(path),
                    None => usage_error("a(z) --db kapcsolóhoz útvonal kell"),
                }
            }
            "--import" | "--csv" => {
                i += 1;
                match args.get(i) {
                    Some(path) => import_file = Some(PathBuf::from(path)),
                    None => usage_error("a(z) --import kapcsolóhoz CSV fájl kell"),
                }
            }
            "--port" | "-p" => {
                i += 1;
                match args.get(i).and_then(|v| v.parse::<u16>().ok()) {
                    Some(value) if value > 0 => port = value,
                    _ => usage_error("a(z) --port kapcsolóhoz 1–65535 közötti port kell"),
                }
            }
            "--no-open" | "--headless" => open_browser = false,
            "--no-tray" => use_tray = false,
            "--dry-run" => dry_run = true,
            "--drop-db" | "--drop" | "--reset" => drop_db = true,
            "--force" => force = true,
            "--help" | "-h" => {
                print_help();
                return Ok(());
            }
            "--version" | "-V" => {
                println!("prometheus-library {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "-" => {}
            other if !other.starts_with('-') && import_file.is_none() => {
                // Pozicionális argumentum: kezeljük CSV fájlként.
                import_file = Some(PathBuf::from(other));
            }
            other => {
                eprintln!("ismeretlen argumentum: {other}");
                print_help();
                std::process::exit(2);
            }
        }
        i += 1;
    }

    // A `--dry-run` ígérete, hogy semmi nem íródik az adatbázisba – az eldobás
    // ezzel ellentétes volna.
    if dry_run && drop_db {
        usage_error("a(z) --dry-run nem kombinálható a(z) --drop-db kapcsolóval");
    }

    // Egypéldányos védelem: ha már fut egy példány, ne indítsunk másodikat.
    // A zár a program teljes élettartamára megmarad (a folyamat kilépésekor
    // automatikusan felszabadul).
    let _instance_lock = if force {
        None
    } else {
        match prometheus_library::single_instance::InstanceLock::acquire(&db_path)? {
            Some(lock) => Some(lock),
            None => {
                let message = prometheus_library::i18n::t(
                    prometheus_library::i18n::Language::Hu,
                    "err_already_running",
                );
                tracing::warn!(path = %db_path.display(), "már fut egy példány");
                return Err(AlreadyRunning(message).into());
            }
        }
    };

    tracing::info!(path = %db_path.display(), "adatbázis megnyitása");
    let pool = db::connect(&db_path).await?;

    // Az adatbázis eldobása: minden objektum törlése, majd a séma újraépítése.
    // Ha nincs megadva import fájl, a program kilép.
    if drop_db {
        let report = db::drop_and_migrate(&pool).await?;
        println!(
            "\n  adatbázis eldobva: {path}\n  eldobott objektumok: {objects}\n  törölt sorok: {rows}\n",
            path = db_path.display(),
            objects = report.tables,
            rows = report.rows,
        );
        if import_file.is_none() {
            println!("  (a séma újraépült, az adatbázis üres)\n");
            return Ok(());
        }
    }

    db::settings::ensure_defaults(&pool).await?;
    db::categories::list(&pool).await?;

    // A tálca felirataihoz és az alapértelmezett nyelvhez.
    let language = db::settings::load(&pool).await?.default_language;

    // Opcionális CLI import.
    if let Some(file) = import_file {
        run_cli_import(&pool, &file, dry_run).await?;
        if dry_run {
            return Ok(());
        }
    }

    // A zip-elt mentések az adatbázis melletti `backups/` mappába kerülnek.
    let backup_dir = db_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."))
        .join("backups");
    let state = AppState::new(pool).with_backup_dir(backup_dir);
    prometheus_library::services::backup::spawn_scheduler(state.clone());
    prometheus_library::db::reservations::spawn_housekeeping(state.pool.clone());
    let router = app(state);

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let url = format!("http://127.0.0.1:{port}");

    tracing::info!(%url, "a szerver elindult");
    println!("\n  {url}  (háromnyelvű felület: hu / uk / en)");
    #[cfg(windows)]
    if use_tray {
        println!("  A tálcaikon jobb egérgombjával: Beállítások / Névjegy / Kilépés");
    } else {
        println!("  Kilépés: Ctrl+C");
    }
    #[cfg(not(windows))]
    println!("  Kilépés: Ctrl+C");
    println!();

    if open_browser {
        let target = url.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            if let Err(e) = open::that_detached(&target) {
                tracing::warn!(error = %e, "a böngésző nem nyitható meg automatikusan");
            }
        });
    }

    // Windowson a natív tálcaszál veszi át a fő szálat, és maga futtatja a
    // szervert háttérszálon, hogy a helyi menü működhessen.
    #[cfg(windows)]
    if use_tray {
        return run_with_tray(router, listener, url, language).await;
    }

    // Windowson kívül nincs tálcaikon, ezért a `--no-tray` kapcsoló és a
    // beállításokból olvasott nyelv itt nem használatos.
    #[cfg(not(windows))]
    {
        let _ = use_tray;
        let _ = language;
    }

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    tracing::info!("a szerver leállt");
    Ok(())
}

/// Windows: a kiadási build GUI alrendszerű, ezért dupla kattintásra nem
/// nyílik konzol. Terminálból indítva viszont a szabványos streameket a
/// szülőtől örököljük, így a kimenet ott automatikusan megjelenik.
///
/// Fontos: ilyenkor **nem** hívjuk az `AttachConsole`-t, mert az felülírná a
/// hívó által beállított átirányítást (fájlba, csőbe). Csak akkor csatlakozunk
/// a szülő konzoljához, ha egyáltalán nincs érvényes kimeneti streamünk.
#[cfg(windows)]
fn setup_console() {
    use windows_sys::Win32::System::Console::{
        AttachConsole, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
    };

    // Van már érvényes kimenet (terminálból indítva vagy átirányítva) – kész.
    if std_stream_valid(STD_OUTPUT_HANDLE) || std_stream_valid(STD_ERROR_HANDLE) {
        return;
    }
    // Nincs konzolunk (dupla kattintás) – marad a csendes, GUI-s indulás.
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } == 0 {
        return;
    }

    bind_console_stream(STD_OUTPUT_HANDLE, "CONOUT$", true);
    bind_console_stream(STD_ERROR_HANDLE, "CONOUT$", true);
    bind_console_stream(STD_INPUT_HANDLE, "CONIN$", false);
}

/// Igaz, ha a megadott szabványos streamhez érvényes fogantyú tartozik.
#[cfg(windows)]
fn std_stream_valid(which: u32) -> bool {
    use windows_sys::Win32::System::Console::GetStdHandle;
    let handle = unsafe { GetStdHandle(which) } as isize;
    // 0 = nincs, -1 = INVALID_HANDLE_VALUE.
    handle != 0 && handle != -1
}

/// Egy szabványos stream rákötése a konzolra, de csak ha még nincs érvényes
/// (átirányított) fogantyúja.
#[cfg(windows)]
fn bind_console_stream(which: u32, device: &str, write: bool) {
    use std::fs::OpenOptions;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Console::SetStdHandle;

    if std_stream_valid(which) {
        return;
    }

    let opened = if write {
        OpenOptions::new().write(true).open(device)
    } else {
        OpenOptions::new().read(true).open(device)
    };
    if let Ok(handle) = opened {
        let raw = handle.as_raw_handle();
        unsafe {
            let _ = SetStdHandle(which, raw as _);
        }
        // A fogantyút a folyamat élettartamára megtartjuk.
        std::mem::forget(handle);
    }
}

/// „Már fut egy példány” jelzés. Külön típus, hogy a hiba a felhasználó
/// nyelvén, háromnyelvű üzenetablakban jelenhessen meg.
#[derive(Debug)]
struct AlreadyRunning(&'static str);

impl std::fmt::Display for AlreadyRunning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for AlreadyRunning {}

/// Végzetes hiba jelzése. GUI alrendszerű (konzol nélküli) futásnál egy
/// üzenetablakban, egyébként a szabványos hibacsatornán.
fn report_fatal_error(error: &(dyn std::error::Error + 'static)) {
    if error.downcast_ref::<AlreadyRunning>().is_some() {
        report_already_running();
        return;
    }

    #[cfg(all(windows, not(debug_assertions)))]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

        let text: Vec<u16> = format!("{error}\0").encode_utf16().collect();
        let title: Vec<u16> = "Prometheus Library – hiba\0".encode_utf16().collect();
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    #[cfg(not(all(windows, not(debug_assertions))))]
    {
        eprintln!("hiba: {error}");
    }
}

/// „Már fut az alkalmazás” jelzése mindhárom nyelven: konzol nélküli (GUI)
/// futásnál üzenetablakban, egyébként a szabványos hibacsatornán.
fn report_already_running() {
    use prometheus_library::i18n::{t, Language};

    let hu = t(Language::Hu, "err_already_running");
    let uk = t(Language::Uk, "err_already_running");
    let en = t(Language::En, "err_already_running");

    #[cfg(all(windows, not(debug_assertions)))]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};

        let text: Vec<u16> = format!("{hu}\n\n{uk}\n\n{en}\0").encode_utf16().collect();
        let title: Vec<u16> = "Prometheus Library\0".encode_utf16().collect();
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONINFORMATION,
            );
        }
    }

    #[cfg(not(all(windows, not(debug_assertions))))]
    {
        eprintln!("{hu}");
        eprintln!("{uk}");
        eprintln!("{en}");
    }
}

/// Windows: a natív tálcaikon üzenethurkát a fő szál futtatja, a szerver
/// pedig egy háttérszálon megy – így a helyi menü és a szerver is élő marad.
#[cfg(windows)]
async fn run_with_tray(
    router: axum::Router,
    listener: tokio::net::TcpListener,
    url: String,
    language: prometheus_library::i18n::Language,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    let quit = Arc::new(AtomicBool::new(false));

    // A szerver külön szálon fut, hogy a fő szál a natív üzenethuroké lehessen.
    let server_quit = quit.clone();
    let server = std::thread::Builder::new()
        .name("axum-server".to_string())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(e) => {
                    tracing::error!(error = %e, "a tokio runtime nem hozható létre");
                    server_quit.store(true, Ordering::SeqCst);
                    return;
                }
            };
            let flag = server_quit.clone();
            runtime.block_on(async move {
                let shutdown = async move {
                    while !flag.load(Ordering::SeqCst) {
                        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                    }
                };
                if let Err(e) = axum::serve(listener, router)
                    .with_graceful_shutdown(shutdown)
                    .await
                {
                    tracing::error!(error = %e, "a szerver hibával állt le");
                }
            });
        })?;

    // Ctrl+C is leállítja a tálcát és a szervert.
    {
        let quit = quit.clone();
        std::thread::Builder::new()
            .name("ctrl-c".to_string())
            .spawn(move || {
                if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    runtime.block_on(async {
                        if tokio::signal::ctrl_c().await.is_ok() {
                            tracing::info!("leállítási jelzés érkezett");
                            quit.store(true, Ordering::SeqCst);
                        }
                    });
                }
            })?;
    }

    prometheus_library::tray::apply_window_icon();

    // A tálcaciklus a fő szálon fut, és csak kilépéskor tér vissza.
    let outcome = match prometheus_library::tray::run(url, language, quit.clone()) {
        Ok(outcome) => outcome,
        Err(e) => {
            tracing::error!(error = %e, "a tálcaikon nem indítható el");
            tracing::info!("a program tálca nélkül fut tovább – Ctrl+C a kilépéshez");
            // Tálca nélkül marad a szerver, amíg meg nem szakítják.
            while !quit.load(Ordering::SeqCst) {
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            prometheus_library::tray::Outcome::QuitFromSignal
        }
    };

    tracing::info!(?outcome, "a tálca leállt");
    quit.store(true, Ordering::SeqCst);
    let _ = server.join();
    tracing::info!("a szerver leállt");
    Ok(())
}

async fn shutdown_signal() {
    if let Err(e) = tokio::signal::ctrl_c().await {
        tracing::warn!(error = %e, "a leállítási jelzés nem fogadható");
    }
}

/// CLI-ból indított CSV import (opcionális dry-run-nal).
async fn run_cli_import(
    pool: &sqlx::SqlitePool,
    file: &PathBuf,
    dry_run: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    use prometheus_library::services::csv_import::{self, ImportOptions, ImportStrategy};

    let bytes = std::fs::read(file)?;
    tracing::info!(file = %file.display(), bytes = bytes.len(), "CSV beolvasása");

    let records = csv_import::parse_csv_reader(bytes.as_slice())?;
    let options = ImportOptions {
        strategy: ImportStrategy::Skip,
        dry_run,
        auto_create_categories: true,
    };

    let report = if dry_run {
        csv_import::analyze(pool, &records, options).await?
    } else {
        csv_import::execute(pool, &records, options).await?
    };

    for line in report.summary_lines() {
        println!("  {line}");
    }
    println!(
        "  {}: {}",
        if dry_run { "előnézet" } else { "importálva" },
        report.rows_imported
    );
    println!("  problémás sorok: {}", report.problems.len());
    Ok(())
}

/// Hibás parancssor: üzenet + súgó, kilépés 2-es kóddal.
fn usage_error(message: &str) -> ! {
    eprintln!("hiba: {message}");
    print_help();
    std::process::exit(2);
}

fn print_help() {
    println!(
        r#"Prometheus Könyvtár (hu / uk / en)

Használat:
  prometheus-library [OPCIÓK] [CSV_FÁJL]

Opciók:
  --db <ÚTVONAL>        SQLite adatbázisfájl (alapérték: data/library.sqlite)
  --import <CSV>        CSV importálása indításkor
  --dry-run             Import előnézet (nem ír az adatbázisba)
  --drop-db             Az adatbázis eldobása (minden tábla törlése, séma újraépítése)
  -p, --port <PORT>     Port (alapérték: 3000)
  --no-open             Ne nyissa meg a böngészőt
  --no-tray             Ne indítsa a tálcaikont (Windows)
  --force               Egypéldányos védelem kihagyása (több példány indítása)
  -V, --version         Verzió kiírása
  -h, --help            Ez a súgó

Példák:
  cargo run --release
  cargo run --release -- --import sample_data/dbo.booksukr.csv --dry-run
  cargo run --release -- --db data/teszt.sqlite --port 3100 --no-open
  cargo run --release -- --drop-db
  cargo run --release -- --drop-db --import sample_data/dbo.booksukr.csv
"#
    );
}
