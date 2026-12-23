//! Changing the language, alone in its process: it is one for the whole of it, and other
//! tests, beside this one, would change it back.

use crumpet_games::{open, AppWindow, Options, Store, Theme};
use i_slint_backend_testing::ElementHandle;
use slint::{ComponentHandle, Model};

fn press(ui: &AppWindow, name: &str) {
    let found = ElementHandle::find_by_accessible_label(ui, name).next();
    found.unwrap_or_else(|| panic!("nothing here is called {name}")).invoke_accessible_default_action();
}

#[test]
fn settings_change_the_look_and_the_language_at_once() {
    i_slint_backend_testing::init_no_event_loop();
    let options = Options {
        demo: true,
        inline: true,
        page: "settings".into(),
        size: Some((1280, 2400)),
        layout: Some("desk".into()),
        language: Some("en".into()),
        ..Options::default()
    };
    let ui = open(&options).unwrap();
    let store = ui.global::<Store>();
    press(&ui, "Dark");
    assert_eq!((store.get_look(), ui.global::<Theme>().get_mode()), (2, 2));
    press(&ui, "Deutsch");
    press(&ui, "Hell");
    press(&ui, "Bibliothek");
    assert_eq!(store.get_games().iter().find(|game| game.name == "Brass Lion").unwrap().note, "Nicht installiert");
    // Everything said of a game to help decide is said in German too, but what its
    // players and its makers wrote.
    press(&ui, "Shop");
    let before: Vec<String> = crumpet_kit::i18n::missed();
    let open = |id: &str| store.invoke_open(id.into());
    ["steam:9000015", "gog:8000016", "flathub:org.example.Game19"].into_iter().for_each(open);
    let facts: Vec<String> = store.get_game_facts().iter().map(|fact| fact.about.to_string()).collect();
    assert!(facts.iter().any(|about| about == "seit dem Erscheinen"), "{facts:?}");
    let missed: Vec<String> = crumpet_kit::i18n::missed().into_iter().filter(|text| !before.contains(text)).collect();
    assert!(missed.is_empty(), "left in English: {missed:?}");
    press(&ui, "Zurück");
    // A sign-in is asked for, and stopped.
    press(&ui, "Einstellungen");
    press(&ui, "English");
    press(&ui, "Sign in to Steam with a QR code");
    assert!(store.get_steam_state() == 2 && store.get_steam_code().size().width > 20);
    press(&ui, "Stop waiting for Steam");
    assert_eq!(store.get_steam_state(), 0);
    press(&ui, "Sign in to GOG");
    press(&ui, "Stop waiting for GOG");
    assert_eq!(store.get_gog_state(), 0);
}
