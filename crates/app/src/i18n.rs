//! Crumpet Games in other languages: its own words, beside those Crumpet Kit has for
//! what it shares. `scripts/i18n.py` gathers the English and writes the `.po` files.

pub use crumpet_kit::i18n::{for_locale, language, languages, tr, trn};

static WORDS: crumpet_kit::i18n::Words = crumpet_kit::i18n::Words {
    languages: &[
        ("es", include_str!("../i18n/es.json")),
        ("fr", include_str!("../i18n/fr.json")),
        ("de", include_str!("../i18n/de.json")),
        ("pt", include_str!("../i18n/pt.json")),
        ("it", include_str!("../i18n/it.json")),
        ("ru", include_str!("../i18n/ru.json")),
        ("zh", include_str!("../i18n/zh.json")),
        ("ja", include_str!("../i18n/ja.json")),
        ("ko", include_str!("../i18n/ko.json")),
        ("hi", include_str!("../i18n/hi.json")),
        ("ar", include_str!("../i18n/ar.json")),
    ],
    english: include_str!("../i18n/en.json"),
};

/// Change language. Unknown codes mean English.
pub fn set_language(code: &str) {
    crumpet_kit::i18n::speak(&WORDS);
    crumpet_kit::i18n::set_language(code);
}

/// The language of this code; for none, the system's.
pub fn chosen(code: &str) -> String {
    match code {
        "" => for_locale(&sys_locale::get_locale().unwrap_or_default()).to_string(),
        code => code.to_string(),
    }
}
