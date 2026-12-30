//! Changing the language, alone in its process: it is one for the whole of it, and other
//! tests, beside this one, would change it back.

use crumpet_games::{open, AppWindow, Options, Reach, SigningIn, Store, Theme};
use i_slint_backend_testing::ElementHandle;
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model};

fn press(ui: &AppWindow, name: &str) {
    let found = ElementHandle::find_by_accessible_label(ui, name).next();
    found.unwrap_or_else(|| panic!("nothing here is called {name}")).invoke_accessible_default_action();
}

fn key(ui: &AppWindow, key: Key) {
    let text: slint::SharedString = key.into();
    ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    ui.window().dispatch_event(WindowEvent::KeyReleased { text });
    for _ in 0..3 {
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(20));
    }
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
    let look = |id: &str| store.invoke_open(id.into());
    ["steam:9000015", "gog:8000016", "flathub:org.example.Game19"].into_iter().for_each(look);
    // So are two stores beside each other.
    look("steam:9000027");
    press(&ui, "Shops vergleichen");
    assert!(store.get_compare_rows().iter().any(|row| row.name == "Preis"));
    look("steam:9000015");
    let facts: Vec<String> = store.get_game_facts().iter().map(|fact| fact.about.to_string()).collect();
    assert!(facts.iter().any(|about| about == "seit dem Erscheinen"), "{facts:?}");
    // (What this computer is made of has a name, not words, and a size is a number. What the
    // reviews say was put into German already.)
    let size = |text: &String| text.strip_suffix(" GB").is_some_and(|size| size.parse::<f64>().is_ok());
    let made_of = |text: &String| {
        ["Ryzen 7 5800X", "Radeon RX 6700 XT"].contains(&text.as_str()) || size(text) || text.ends_with(" Rezensionen")
    };
    let missed = crumpet_kit::i18n::missed().into_iter().filter(|text| !before.contains(text) && !made_of(text));
    let missed: Vec<String> = missed.collect();
    assert!(missed.is_empty(), "left in English: {missed:?}");
    // So is what Crumpet Fetch says went wrong, inside a message of this app's own.
    let wrong = "Could not sign in to Steam: The answer was not what Crumpet Market expected. Try again later.";
    let said = crumpet_kit::i18n::tr(wrong);
    assert!(!said.contains("answer") && !said.contains("Could not") && said.contains("Steam"), "{said}");
    press(&ui, "Zurück");
    // A sign-in is asked for, and stopped.
    press(&ui, "Einstellungen");
    press(&ui, "English");
    press(&ui, "Sign in to Steam with a QR code");
    let state = |shop: usize| store.get_accounts().iter().nth(shop).unwrap().state;
    assert!(state(0) == SigningIn::Elsewhere && store.get_signin_code().size().width > 20);
    press(&ui, "Stop waiting for Steam");
    assert!(state(0) == SigningIn::No);
    for (at, shop) in ["GOG", "Epic"].into_iter().enumerate() {
        press(&ui, &format!("Sign in to {shop}"));
        assert!(state(at + 1) == SigningIn::Window);
        press(&ui, &format!("Stop waiting for {shop}"));
        assert!(state(at + 1) == SigningIn::No);
    }
    // What the keyboard is on is brought into view: the last row of languages, at the end.
    let ui = open(&Options { size: Some((760, 480)), ..options }).unwrap();
    key(&ui, Key::DownArrow);
    key(&ui, Key::RightArrow);
    for _ in 0..20 {
        key(&ui, Key::DownArrow);
    }
    let last = ElementHandle::find_by_accessible_label(&ui, "العربية").next().expect("not scrolled to the end");
    let foot = last.absolute_position().y + last.size().height;
    assert!(foot <= 480.0, "{foot}");
    key(&ui, Key::Return);
    assert!(ui.global::<Store>().get_language() > 9);
    // The arrows still lead somewhere, though everything there was made again.
    let before = ui.global::<Reach>().get_tick();
    key(&ui, Key::UpArrow);
    assert!(ui.global::<Reach>().get_tick() > before, "dead after another language");
}
