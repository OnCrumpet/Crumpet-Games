//! The window, pressed as a person presses it (with the made-up games).

use crumpet_games::{open, AppWindow, Options, Page, Store, Theme};
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model};

fn window(page: &str) -> AppWindow {
    // (Once on each thread: a test may open several.)
    thread_local!(static READY: () = i_slint_backend_testing::init_no_event_loop());
    READY.with(|_| ());
    let options = Options {
        demo: true,
        inline: true,
        page: page.into(),
        size: Some((1280, 2400)),
        language: Some("en".into()),
        ..Options::default()
    };
    open(&options).unwrap()
}

/// Press what a screen reader calls this.
fn press(ui: &AppWindow, name: &str) {
    let found = ElementHandle::find_by_accessible_label(ui, name).next();
    found.unwrap_or_else(|| panic!("nothing here is called {name}")).invoke_accessible_default_action();
}

fn names(ui: &AppWindow) -> Vec<String> {
    ui.global::<Store>().get_games().iter().map(|game| game.name.to_string()).collect()
}

#[test]
fn the_library_is_narrowed_and_ordered_by_its_chips() {
    let ui = window("library");
    assert_eq!(names(&ui).len(), 15);
    assert_eq!(names(&ui)[0], "Brass Lion");
    press(&ui, "Same screen");
    assert_eq!(names(&ui), ["Kite Harbour", "Night Allotment", "Pocket Rally"]);
    press(&ui, "Installed");
    assert_eq!(names(&ui), ["Kite Harbour", "Pocket Rally"]);
    // Pressed again, each is off.
    press(&ui, "Same screen");
    press(&ui, "Installed");
    press(&ui, "Played longest");
    assert_eq!(names(&ui)[..2], ["Dune Courier", "Saltwick Station"]);
    ui.global::<Store>().invoke_narrow("glass".into());
    assert_eq!(names(&ui), ["Glass Orchard"]);
}

#[test]
fn the_arrows_go_from_game_to_game_and_return_opens_one() {
    let ui = window("library");
    ui.window().set_size(slint::LogicalSize::new(1000.0, 560.0));
    let store = ui.global::<Store>();
    let key = |key: Key| {
        let text: slint::SharedString = key.into();
        ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        ui.window().dispatch_event(WindowEvent::KeyReleased { text });
    };
    // The games are one stop on the way round the page, however many there are.
    let mut stops = 0;
    while store.get_library_at() == 0 {
        assert!(stops < 30, "Tab never came to the games");
        key(Key::Tab);
        key(Key::RightArrow);
        stops += 1;
    }
    assert_eq!(store.get_library_at(), 1);
    key(Key::End);
    assert_eq!(store.get_library_at(), 14);
    assert!(store.get_library_y() < 0.0, "scrolled to where the last game is");
    let there = store.get_library_y();
    key(Key::Return);
    assert_eq!(store.get_game().name, names(&ui)[14]);
    press(&ui, "Back");
    assert_eq!((store.get_library_at(), store.get_library_y()), (14, there), "as it was left");
    // Narrowed to other games: from the top.
    store.invoke_narrow("a".into());
    assert_eq!((store.get_library_at(), store.get_library_y()), (0, 0.0));
}

#[test]
fn a_game_bought_at_two_stores_is_one_with_both_named() {
    let ui = window("library");
    let kite = ui.global::<Store>().get_games().iter().find(|game| game.name == "Kite Harbour").unwrap();
    let stores: Vec<String> = kite.stores.iter().map(|store| store.name.to_string()).collect();
    assert_eq!(stores, ["Steam", "GOG"]);
}

#[test]
fn a_games_page_offers_what_can_be_done_with_it() {
    let ui = window("library");
    let store = ui.global::<Store>();
    press(&ui, "Saltwick Station");
    assert!(store.get_game_open());
    press(&ui, "Back");
    assert!(!store.get_game_open());
    // Owned at Steam and not here: Steam installs it.
    press(&ui, "Brass Lion");
    press(&ui, "Install with Steam");
    assert!(!store.get_notice().is_empty());
    // Going elsewhere leaves the page.
    press(&ui, "Store");
    assert!(!store.get_game_open());
    assert_eq!(store.get_page(), Page::Store);
}

#[test]
fn play_offers_the_last_game_and_pick_for_me_never_offers_the_same_game_twice_running() {
    let ui = window("play");
    let store = ui.global::<Store>();
    assert_eq!(store.get_last().name, "Saltwick Station");
    press(&ui, "Play Saltwick Station");
    assert_eq!(store.get_notice(), "Opening Saltwick Station…");
    press(&ui, "Pick for me");
    for _ in 0..20 {
        let before = store.get_picked().name;
        assert!(store.get_picked().installed);
        assert_ne!(before, "Saltwick Station", "that one is offered above already");
        press(&ui, "Another one");
        assert_ne!(store.get_picked().name, before);
    }
}

#[test]
fn the_store_opens_on_what_is_popular_and_says_what_is_owned() {
    let ui = window("play");
    let store = ui.global::<Store>();
    press(&ui, "Store");
    assert!(store.get_popular());
    let rows: Vec<_> = store.get_results().iter().collect();
    assert!(rows.iter().all(|row| !row.why.is_empty()), "each says why it is there");
    let row = |name: &str| rows.iter().find(|row| row.name == name).unwrap().clone();
    assert!(!row("Tidal Clock").owned);
    assert_eq!((row("Lighthouse Relay").price.as_str(), row("Lighthouse Relay").was.as_str()), ("$12.49", "$24.99"));
    assert!(row("Saltwick Station").owned && row("Saltwick Station").installed);
    assert!(row("Glass Orchard").owned && !row("Glass Orchard").installed);
    store.invoke_search("clock".into());
    assert!(!store.get_popular());
    assert_eq!(store.get_results().row_count(), 1);
    store.invoke_search("nothing like it".into());
    assert_eq!(store.get_results().row_count(), 0);
}

#[test]
fn everything_that_can_be_pressed_has_a_name() {
    for page in ["play", "library", "store", "settings", "game:steam:9000000"] {
        let ui = window(page);
        for role in [AccessibleRole::Button, AccessibleRole::Checkbox, AccessibleRole::TextInput] {
            for element in ElementQuery::from_root(&ui).match_accessible_role(role).find_all() {
                assert!(element.accessible_label().is_some_and(|name| !name.is_empty()), "{page}: a {role:?}");
            }
        }
    }
}

#[test]
fn settings_change_the_look_and_the_language_at_once() {
    let ui = window("settings");
    let store = ui.global::<Store>();
    press(&ui, "Dark");
    assert_eq!((store.get_look(), ui.global::<Theme>().get_mode()), (2, 2));
    press(&ui, "Deutsch");
    press(&ui, "Hell");
    press(&ui, "Bibliothek");
    assert_eq!(store.get_games().iter().find(|game| game.name == "Brass Lion").unwrap().note, "Nicht installiert");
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
