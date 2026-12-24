//! The CJK font Crumpet Games carries (`scripts/cjk-font.py`) has every character its own
//! text uses: one it lacks is drawn as nothing on a system without such a font.

use skrifa::{FontRef, MetadataProvider};

#[test]
fn the_cjk_font_has_what_the_translations_use_and_the_characters_in_common_use() {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let own = ["zh", "ja", "ko"].map(|code| {
        let words = std::fs::read_to_string(here.join(format!("i18n/{code}.json"))).unwrap();
        words + crumpet_kit::i18n::shared_words(code)
    });
    // Simplified and traditional Chinese, Japanese, Korean: words a game's name may have.
    let common = "游戏冒险传说 遊戲冒險傳說 ゲームの冒険と伝説 게임 모험 전설";
    for weight in ["Regular", "Bold"] {
        let bytes = std::fs::read(here.join(format!("ui/fonts/NotoSansCJK-{weight}-common.otf"))).unwrap();
        let font = FontRef::new(&bytes).unwrap();
        let characters = own.iter().flat_map(|words| words.chars()).chain(common.chars());
        let missing: String =
            characters.filter(|c| (*c as u32) >= 0x2E80 && font.charmap().map(*c).is_none()).collect();
        assert!(missing.is_empty(), "{weight} lacks {missing} (run scripts/cjk-font.py)");
    }
}
