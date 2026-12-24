//! Chinese, Japanese and Korean letters where the system has none.
//!
//! The stores have games with such names in every language, and Crumpet Games speaks these
//! three; a Linux system may come without a font for them, and they would be blank. So one
//! is carried, cut down to the characters in common use (`scripts/cjk-font.py`), and asked
//! last: a font the system has goes first, as it has more of them and is the person's own.
//! (Windows, macOS and Android come with theirs, so there nothing is carried.)

#[cfg(target_os = "linux")]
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

#[cfg(not(target_os = "linux"))]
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
