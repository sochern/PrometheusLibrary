//! A 22 kategória-előtag háromnyelvű katalógusa.
//!
//! A sorok a `migrations/20240101000000_init.sql` `categories` feltöltésével
//! egyeznek, és egyben a `PrometheusLibrary` importőr referencia-tábláját adják.

/// `(prefix, name_hu, name_uk, name_en)` – pontosan 22 előtag.
pub const CATEGORY_PREFIXES: [(&str, &str, &str, &str); 22] = [
    (
        "Лі",
        "Szépirodalom",
        "Художня література",
        "Fiction / Literature",
    ),
    ("Іс", "Történelem", "Історична література", "History"),
    ("По", "Költészet", "Поезія", "Poetry"),
    ("Каз", "Mesék", "Казки", "Fairy tales"),
    (
        "Інш",
        "Idegen nyelvű kiadványok",
        "Іншомовні видання",
        "Foreign-language editions",
    ),
    ("Під", "Tankönyvek", "Підручники та посібники", "Textbooks"),
    (
        "Тур",
        "Turizmus és honismeret",
        "Туризм і краєзнавство",
        "Tourism & local history",
    ),
    (
        "Імя",
        "Életrajzok",
        "Видатні імена та біографії",
        "Biographies",
    ),
    (
        "Укр",
        "Ukrajinisztika",
        "Українознавство",
        "Ukrainian studies",
    ),
    ("Рел", "Vallás", "Релігія", "Religion"),
    ("Діа", "Diaszpóra", "Діаспора", "Diaspora"),
    ("Пол", "Politika", "Політика", "Politics"),
    ("Нар", "Néprajz", "Народознавство", "Folklore & ethnography"),
    (
        "Чит",
        "Olvasókönyvek",
        "Позакласне читання",
        "Graded readers",
    ),
    ("Сло", "Szótárak", "Словники", "Dictionaries"),
    ("Мист", "Művészet", "Мистецтво", "Art"),
    ("Енц", "Enciklopédiák", "Енциклопедії", "Encyclopedias"),
    (
        "Пуб",
        "Publicisztika",
        "Публіцистика",
        "Journalism & essays",
    ),
    ("Вір", "Versek", "Вірші", "Poems"),
    (
        "Дов",
        "Kézikönyvek",
        "Довідкова література",
        "Reference works",
    ),
    (
        "Бук",
        "Ábécéskönyvek",
        "Букварі та абетки",
        "Primers & alphabets",
    ),
    (
        "Інд",
        "Egyedi kiadványok",
        "Індивідуальний фонд",
        "Individual holdings",
    ),
];

/// Kategória keresése előtag alapján: `(hu, uk, en)`.
pub fn lookup(prefix: &str) -> Option<(&'static str, &'static str, &'static str)> {
    let prefix = prefix.trim();
    CATEGORY_PREFIXES
        .iter()
        .find(|(p, ..)| *p == prefix)
        .map(|(_, hu, uk, en)| (*hu, *uk, *en))
}

/// Igaz, ha az előtag szerepel a beépített katalógusban.
pub fn is_known(prefix: &str) -> bool {
    lookup(prefix).is_some()
}

/// A kategória rendezési sorszáma (a katalógusbeli pozíció, 1-től).
pub fn sort_order(prefix: &str) -> Option<usize> {
    let prefix = prefix.trim();
    CATEGORY_PREFIXES
        .iter()
        .position(|(p, ..)| *p == prefix)
        .map(|i| i + 1)
}
