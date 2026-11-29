//! Build szkript: Windows erőforrások (fájlikon + verzióinformáció) beágyazása.
//!
//! A `prometheus-library.exe` így fájlikont és verziómetaadatot kap. Ez egyrészt
//! hasznos a felhasználónak (Fájl tulajdonságai → Részletek), másrészt javítja a
//! Windows Defender / SmartScreen heurisztikáját: az aláíratlan, erőforrás nélküli
//! binárisok jóval gyanúsabbak a szemében.
//!
//! Az ikont nem tároljuk bináris fájlként a repóban: a futásidejű rajzolót
//! hívjuk meg, és a kapott `ICO`-t a `OUT_DIR`-be írjuk.
//!
//! Nem Windows célon (illetve nem Windows hoszton) a szkript nem csinál semmit.

/// A futásidejű ikonrajzoló forrása. A build szkript nem tudja linkelni a saját
/// crate-jét, ezért a modult közvetlenül, `#[path]`-tal húzzuk be. A fájl csak
/// `std`-t használ, így önmagában is fordul.
#[cfg(windows)]
#[path = "src/tray/icon.rs"]
mod icon;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/tray/icon.rs");

    #[cfg(windows)]
    windows_resources();
}

/// A `CARGO_PKG_VERSION`-ből négy számjegyű erőforrás-verziót készít
/// (`major.minor.patch.build`), mert a Windows ezt várja.
#[cfg(windows)]
fn resource_version() -> String {
    let raw = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let mut parts: Vec<u32> = raw.split('.').filter_map(|p| p.parse().ok()).collect();
    parts.truncate(4);
    while parts.len() < 4 {
        parts.push(0);
    }
    format!("{}.{}.{}.{}", parts[0], parts[1], parts[2], parts[3])
}

#[cfg(windows)]
fn windows_resources() {
    use std::path::PathBuf;

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR nincs beállítva"));
    let ico_path = out_dir.join("prometheus-library.ico");

    // A tálcaikonhoz használt rajzolót használjuk újra, így nem kell külön
    // bináris képfájlt a verziókövetésben tartani.
    let ico = icon::to_ico(256);
    std::fs::write(&ico_path, ico).expect("az ICO kiírása nem sikerült");

    let version = resource_version();
    let mut res = winresource::WindowsResource::new();
    res.set_icon(ico_path.to_str().expect("az ICO útvonala nem UTF-8"));
    res.set("ProductName", "Prometheus Library");
    res.set(
        "FileDescription",
        "Prometheus Library – könyvtárkezelő rendszer",
    );
    res.set("CompanyName", "Prometheus Library Projekt");
    res.set("LegalCopyright", "Copyright (c) 2026 Erno Szocska");
    res.set("OriginalFilename", "prometheus-library.exe");
    res.set("InternalName", "prometheus-library");
    res.set("License", "MIT");
    res.set("FileVersion", &version);
    res.set("ProductVersion", &version);
    res.compile()
        .expect("a Windows erőforrások fordítása nem sikerült");
}
