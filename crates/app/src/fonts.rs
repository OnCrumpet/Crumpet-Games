//! Chinese, Japanese and Korean letters where the system has none.
//!
//! The stores have games with such names in every language, and Crumpet Games speaks these
//! three; a Linux system may come without a font for them, and they would be blank. So one
//! is carried, cut down to the characters in common use (`scripts/cjk-font.py`), and asked
//! last: a font the system has goes first, as it has more of them and is the person's own.
//! (Windows, macOS and Android come with theirs, so there nothing is carried.)
//!
//! On Android, Slint does not find most of the system's own: what it uses (fontique 0.12)
//! knows a script's font only where `fonts.xml` gives its PostScript name, which Android 10
//! never does, and never for Japan's syllabaries or Korean. So it is told their names.

#[cfg(any(target_os = "linux", target_os = "android"))]
use slint::fontique_012::fontique::{self, Collection};

/// Tell Slint of the font, for what no other has. (Once there is a window.)
#[cfg(target_os = "linux")]
pub(crate) fn carry() {
    offer(&mut slint::fontique_012::shared_collection());
}

#[cfg(target_os = "linux")]
pub(crate) fn offer(fonts: &mut Collection) {
    use std::sync::Arc;
    static REGULAR: &[u8] = include_bytes!("../ui/fonts/NotoSansCJK-Regular-common.otf");
    static BOLD: &[u8] = include_bytes!("../ui/fonts/NotoSansCJK-Bold-common.otf");
    let mut families: Vec<fontique::FamilyId> = Vec::new();
    for weight in [REGULAR, BOLD] {
        for (family, _) in fonts.register_fonts(fontique::Blob::new(Arc::new(weight)), None) {
            if !families.contains(&family) {
                families.push(family);
            }
        }
    }
    let mut sources = fontique::SourceCache::default();
    for (script, letters) in SCRIPTS {
        let key = fontique::FallbackKey::new(fontique::Script::from_bytes(*script), None);
        // (Naming any takes the place of the system's own, so that is named before it. Not
        // where it is no font for this script: a system without one names whichever has a few
        // of the characters.)
        let mut asked: Vec<fontique::FamilyId> = fonts.fallback_families(key).collect();
        asked.retain(|family| !families.contains(family) && has_all(fonts, &mut sources, *family, letters));
        // Such a one, for Nushu say, is among the system's plain fonts too, which are asked
        // before these, and words would be patched of both: there this one goes second.
        if script == b"Hani" && asked.is_empty() {
            let plain = fontique::GenericFamily::SystemUi;
            let first = fonts.generic_families(plain).next();
            fonts.append_generic_families(plain, first.into_iter().chain(families.iter().copied()));
        }
        asked.extend(&families);
        fonts.set_fallbacks(key, asked.into_iter());
    }
}

/// Has the font every one of these letters?
#[cfg(target_os = "linux")]
fn has_all(
    fonts: &mut Collection,
    sources: &mut fontique::SourceCache,
    family: fontique::FamilyId,
    letters: &str,
) -> bool {
    let mut all = false;
    let mut query = fonts.query(sources);
    query.set_families([family]);
    query.matches_with(|font| {
        all = font.charmap().is_some_and(|map| letters.chars().all(|letter| map.map(letter).is_some_and(|at| at != 0)));
        fontique::QueryStatus::Stop
    });
    all
}

/// Tell Slint which of Android's fonts is for which script. (Once there is a window.)
#[cfg(target_os = "android")]
pub(crate) fn carry() {
    name_androids(&mut slint::fontique_012::shared_collection());
}

/// The first that is there of those named goes before whatever Slint had found.
#[cfg(any(target_os = "android", all(test, target_os = "linux")))]
pub(crate) fn name_androids(fonts: &mut Collection) {
    for (script, names) in ANDROIDS {
        let Some(named) = names.iter().find_map(|name| fonts.family_id(name)) else { continue };
        let key = fontique::FallbackKey::new(fontique::Script::from_bytes(*script), None);
        let found: Vec<fontique::FamilyId> = fonts.fallback_families(key).filter(|family| *family != named).collect();
        fonts.set_fallbacks(key, std::iter::once(named).chain(found));
    }
}

/// The scripts of Crumpet Games' own languages, and those of the other fonts Android has
/// long come with, for the names of games. A maker's phone may have others: what is not
/// there is passed over. (One made for "UI" is less tall, and fits its line.)
#[cfg(any(target_os = "android", all(test, target_os = "linux")))]
const ANDROIDS: [(&[u8; 4], &[&str]); 19] = [
    (b"Hani", &["Noto Sans CJK SC", "Noto Sans CJK JP"]), // (not shown)
    (b"Hira", &["Noto Sans CJK JP"]),                     // (not shown)
    (b"Kana", &["Noto Sans CJK JP"]),                     // (not shown)
    (b"Hang", &["Noto Sans CJK KR", "Noto Sans CJK JP"]), // (not shown)
    (b"Arab", &["Noto Naskh Arabic UI", "Noto Naskh Arabic"]), // (not shown)
    (b"Deva", &["Noto Sans Devanagari UI", "Noto Sans Devanagari"]), // (not shown)
    (b"Thai", &["Noto Sans Thai UI", "Noto Sans Thai"]),  // (not shown)
    (b"Hebr", &["Noto Sans Hebrew"]),                     // (not shown)
    (b"Beng", &["Noto Sans Bengali UI", "Noto Sans Bengali"]), // (not shown)
    (b"Taml", &["Noto Sans Tamil UI", "Noto Sans Tamil"]), // (not shown)
    (b"Telu", &["Noto Sans Telugu UI", "Noto Sans Telugu"]), // (not shown)
    (b"Gujr", &["Noto Sans Gujarati UI", "Noto Sans Gujarati"]), // (not shown)
    (b"Guru", &["Noto Sans Gurmukhi UI", "Noto Sans Gurmukhi"]), // (not shown)
    (b"Knda", &["Noto Sans Kannada UI", "Noto Sans Kannada"]), // (not shown)
    (b"Mlym", &["Noto Sans Malayalam UI", "Noto Sans Malayalam"]), // (not shown)
    (b"Geor", &["Noto Sans Georgian"]),                   // (not shown)
    (b"Armn", &["Noto Sans Armenian"]),                   // (not shown)
    (b"Khmr", &["Noto Sans Khmer UI", "Noto Sans Khmer"]), // (not shown)
    (b"Sinh", &["Noto Sans Sinhala UI", "Noto Sans Sinhala"]), // (not shown)
];

#[cfg(not(any(target_os = "linux", target_os = "android")))]
pub(crate) fn carry() {}

/// Chinese characters, the two Japanese syllabaries, and Korean's letters: each with some
/// that every font for it has, whichever country it is made for.
#[cfg(target_os = "linux")]
const SCRIPTS: [(&[u8; 4], &str); 4] = [
    (b"Hani", "一人大中山日月水火雨花"), // (not shown)
    (b"Hira", "あいのをん"),
    (b"Kana", "アイノヲン"),
    (b"Hang", "가나다한글"),
];
