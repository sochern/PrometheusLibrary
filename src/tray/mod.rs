//! Rendszerterületi tálcaikon (Windows).
//!
//! A tálcaikon natív Win32 üzenethurokhoz kötődik, ezért a folyamat fő szála
//! futtatja: létrehozza az ikont, kiszolgálja a helyi menüt, és közben egy
//! háttérszálon megy az `axum` szerver.
//!
//! Egérrel való interakció:
//! * **bal gomb dupla kattintás** – az alkalmazás megnyitása a böngészőben;
//! * **jobb gomb** – helyi menü: *Megnyitás*, *Beállítások…*, *Névjegy*, *Kilépés*.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::TrayIconEvent;

use crate::i18n::{self, Language};

pub mod icon;

/// A helyi menü elemeinek azonosítói.
const ID_OPEN: &str = "tray.open";
const ID_SETTINGS: &str = "tray.settings";
const ID_ABOUT: &str = "tray.about";
const ID_QUIT: &str = "tray.quit";

/// A tálcaikon mérete pixelben.
const ICON_SIZE: u32 = 32;

/// A `run` visszatérési értéke: hogyan fejeződött be a ciklus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// A felhasználó a *Kilépés* menüpontot választotta.
    QuitRequested,
    /// Kívülről (Ctrl+C) kérték a leállást.
    QuitFromSignal,
}

/// A tálcaikon létrehozása és a menü kiszolgálása a hívó (fő) szálon.
///
/// Mindaddig blokkol, amíg a felhasználó ki nem lép, vagy a `quit` jelző be
/// nem áll (pl. Ctrl+C).
pub fn run(
    url: String,
    language: Language,
    quit: Arc<AtomicBool>,
) -> Result<Outcome, Box<dyn std::error::Error>> {
    let menu = build_menu(language);

    let image = icon::render(ICON_SIZE);
    let tray_icon_image = tray_icon::Icon::from_rgba(image.pixels, image.width, image.height)?;

    // Az ikont életben kell tartani a ciklus végéig.
    let _tray = tray_icon::TrayIconBuilder::new()
        .with_tooltip(tooltip(language))
        .with_icon(tray_icon_image)
        .with_menu(Box::new(menu))
        .build()?;

    tracing::info!("a tálcaikon elindult");

    let outcome = event_loop(&url, &quit);

    tracing::info!("a tálcaikon leállt");
    Ok(outcome)
}

/// A natív üzenethurok és a menü eseményeinek kiszolgálása.
fn event_loop(url: &str, quit: &Arc<AtomicBool>) -> Outcome {
    loop {
        // Az ablaküzenetek (ezt igényli a tálcaikon és a helyi menü).
        pump_messages();

        // Helyi menü kiválasztásai.
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            match event.id().as_ref() {
                ID_OPEN => open_url(url),
                ID_SETTINGS => open_url(&format!("{url}/#settings")),
                ID_ABOUT => show_about(url),
                ID_QUIT => return Outcome::QuitRequested,
                _ => {}
            }
        }

        // A tálcaikonra kattintás: dupla bal gomb megnyitja az alkalmazást.
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::DoubleClick {
                button: tray_icon::MouseButton::Left,
                ..
            } = event
            {
                open_url(url);
            }
        }

        if quit.load(Ordering::SeqCst) {
            return Outcome::QuitFromSignal;
        }

        // Rövid szünet, hogy a ciklus ne pörögjön folyamatosan.
        std::thread::sleep(Duration::from_millis(40));
    }
}

/// A szál üzenetsorának kiszolgálása.
#[cfg(windows)]
fn pump_messages() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
    };

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    // `PeekMessageW` 0-t ad vissza, ha nincs több üzenet.
    while unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(not(windows))]
fn pump_messages() {}

/// A helyi menü felépítése a kiválasztott nyelven.
fn build_menu(language: Language) -> Menu {
    let menu = Menu::new();
    let _ = menu.append(&MenuItem::with_id(
        ID_OPEN,
        i18n::t(language, "tray_open"),
        true,
        None,
    ));
    let _ = menu.append(&MenuItem::with_id(
        ID_SETTINGS,
        i18n::t(language, "tray_settings"),
        true,
        None,
    ));
    let _ = menu.append(&MenuItem::with_id(
        ID_ABOUT,
        i18n::t(language, "tray_about"),
        true,
        None,
    ));
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&MenuItem::with_id(
        ID_QUIT,
        i18n::t(language, "tray_quit"),
        true,
        None,
    ));
    menu
}

/// A tálcaikon súgószövege.
fn tooltip(language: Language) -> String {
    format!(
        "{} — {}",
        i18n::t(Language::Hu, "app_name"),
        i18n::t(language, "app_tagline")
    )
}

/// Megnyitás a böngészőben.
fn open_url(url: &str) {
    if let Err(e) = open::that_detached(url) {
        tracing::warn!(error = %e, url, "a böngésző nem nyitható meg");
    }
}

/// Névjegy párbeszédablak.
pub fn show_about(url: &str) {
    let text = about_text(url);
    let title = i18n::t(Language::Hu, "tray_about");

    if let Err(e) = native_message_box(title, &text) {
        tracing::warn!(error = %e, "a Névjegy ablak nem jeleníthető meg");
    }
}

/// A Névjegy ablak szövege.
fn about_text(url: &str) -> String {
    let language = Language::Hu;
    let name = i18n::t(language, "app_name");
    let tagline = i18n::t(language, "app_tagline");
    let version_label = i18n::t(language, "version");
    let version = env!("CARGO_PKG_VERSION");
    format!("{name}\n{tagline}\n\n{version_label}: {version}\n{url}\n\nhu / uk / en")
}

/// Natív `MessageBoxW` üzenetablak (a hívó szálon blokkol).
#[cfg(windows)]
fn native_message_box(title: &str, text: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MB_TOPMOST,
    };

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let title = wide(title);
    let text = wide(text);
    let flags = MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST;
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), flags);
    }
    Ok(())
}

#[cfg(not(windows))]
fn native_message_box(_title: &str, _text: &str) -> Result<(), String> {
    Err("a natív Névjegy ablak csak Windows alatt érhető el".to_string())
}

/// Az ablakikon beállítása futásidőben, beágyazott `ICO` adatokból.
///
/// Csak konzolablak esetén van hatása; ha nincs, csendben visszatér.
#[cfg(windows)]
pub fn apply_window_icon() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateIconFromResourceEx, SendMessageTimeoutW, ICON_BIG, ICON_SMALL, LR_DEFAULTCOLOR,
        WM_SETICON,
    };

    extern "system" {
        /// A konzolablak (a `windows-sys` nem exportálja minden feature-nél).
        fn GetConsoleWindow() -> isize;
    }

    const SMTO_ABORTIFHUNG: u32 = 0x0002;
    const ICON_VERSION: u32 = 0x0003_0000;

    let hwnd = unsafe { GetConsoleWindow() };
    if hwnd == 0 {
        return;
    }

    let ico = icon::to_ico(ICON_SIZE);
    let handle = unsafe {
        CreateIconFromResourceEx(
            ico.as_ptr(),
            ico.len() as u32,
            1, // fIcon
            ICON_VERSION,
            ICON_SIZE as i32,
            ICON_SIZE as i32,
            LR_DEFAULTCOLOR,
        )
    };
    if handle.is_null() {
        tracing::debug!("az ablakikon nem hozható létre, az alapértelmezett marad");
        return;
    }

    let mut result = 0usize;
    for kind in [ICON_BIG, ICON_SMALL] {
        unsafe {
            SendMessageTimeoutW(
                hwnd as *mut std::ffi::c_void,
                WM_SETICON,
                kind as usize,
                handle as isize,
                SMTO_ABORTIFHUNG,
                1000,
                &mut result,
            );
        }
    }
}

#[cfg(not(windows))]
pub fn apply_window_icon() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_has_expected_labels_and_order() {
        for language in Language::ALL {
            let menu = build_menu(language);
            let items: Vec<String> = menu
                .items()
                .iter()
                .filter_map(|item| item.as_menuitem())
                .map(|item| item.text().replace('&', ""))
                .collect();
            assert_eq!(items.len(), 4, "négy kattintható elem");
            assert_eq!(items[0], i18n::t(language, "tray_open"));
            assert_eq!(items[1], i18n::t(language, "tray_settings"));
            assert_eq!(items[2], i18n::t(language, "tray_about"));
            assert_eq!(items[3], i18n::t(language, "tray_quit"));
        }
    }

    #[test]
    fn menu_item_ids_are_stable() {
        let menu = build_menu(Language::En);
        let ids: Vec<String> = menu
            .items()
            .iter()
            .map(|item| item.id().0.clone())
            .collect();
        assert_eq!(ids[0], ID_OPEN);
        assert_eq!(ids[1], ID_SETTINGS);
        assert_eq!(ids[2], ID_ABOUT);
        assert_eq!(ids[4], ID_QUIT, "a 3. elem az elválasztó");
    }

    #[test]
    fn tooltip_contains_the_library_name() {
        let text = tooltip(Language::Hu);
        assert!(text.contains("Prometheus"), "a név szerepel: {text}");
    }

    #[test]
    fn about_text_mentions_version_and_languages() {
        let text = about_text("http://127.0.0.1:3000");
        assert!(text.contains(env!("CARGO_PKG_VERSION")));
        assert!(text.contains("hu / uk / en"));
        assert!(text.contains("http://127.0.0.1:3000"));
    }

    #[test]
    fn tray_keys_exist_in_all_languages() {
        for language in Language::ALL {
            for key in ["tray_open", "tray_settings", "tray_about", "tray_quit"] {
                let value = i18n::t(language, key);
                assert_ne!(value, key, "hiányzó fordítás: {key} / {:?}", language);
                assert!(!value.trim().is_empty());
            }
        }
    }
}
