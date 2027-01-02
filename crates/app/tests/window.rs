//! The window, pressed as a person presses it (with the made-up games).

use crumpet_games::{open, AppWindow, Options, Page, Reach, SigningIn, Store, WelcomeStep};
use i_slint_backend_testing::{AccessibleRole, ElementHandle, ElementQuery};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model};

fn window(page: &str) -> AppWindow {
    laid_out(page, "desk", (1280, 2400))
}

fn laid_out(page: &str, layout: &str, size: (u32, u32)) -> AppWindow {
    opened(laid(page, layout, size))
}

fn laid(page: &str, layout: &str, size: (u32, u32)) -> Options {
    Options {
        demo: true,
        inline: true,
        page: page.into(),
        layout: Some(layout.into()),
        size: Some(size),
        language: Some("en".into()),
        ..Options::default()
    }
}

fn opened(options: Options) -> AppWindow {
    // (Once on each thread: a test may open several.)
    thread_local!(static READY: () = i_slint_backend_testing::init_no_event_loop());
    READY.with(|_| ());
    let ui = open(&options).unwrap();
    settle();
    ui
}

/// Press a key, and let what it led to happen.
fn key(ui: &AppWindow, key: Key) {
    let text: slint::SharedString = key.into();
    ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    ui.window().dispatch_event(WindowEvent::KeyReleased { text });
    settle();
}

fn settle() {
    for _ in 0..3 {
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(20));
    }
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
    assert_eq!(names(&ui).len(), 17);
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
    let key = |pressed: Key| key(&ui, pressed);
    // The games are one stop on the way round the page, however many there are.
    let mut stops = 0;
    while store.get_library_at() == 0 {
        assert!(stops < 30, "Tab never came to the games");
        key(Key::Tab);
        // (The games are the highest thing on the page: an arrow there goes to the next.)
        if ui.global::<crumpet_games::Reach>().get_height() > 200.0 {
            key(Key::RightArrow);
        }
        stops += 1;
    }
    assert_eq!(store.get_library_at(), 1);
    key(Key::End);
    assert_eq!(store.get_library_at(), 16);
    assert!(store.get_library_y() < 0.0, "scrolled to where the last game is");
    let there = store.get_library_y();
    key(Key::Return);
    assert_eq!(store.get_game().name, names(&ui)[16]);
    press(&ui, "Back");
    assert_eq!((store.get_library_at(), store.get_library_y()), (16, there), "as it was left");
    // Narrowed to other games: from the top.
    store.invoke_narrow("a".into());
    assert_eq!((store.get_library_at(), store.get_library_y()), (0, 0.0));
}

#[test]
fn arrows_ok_and_back_are_enough() {
    let ui = window("library");
    ui.window().set_size(slint::LogicalSize::new(760.0, 480.0));
    let store = ui.global::<Store>();
    // From the pages' names into the page, and down: past the search and the chips.
    key(&ui, Key::DownArrow);
    key(&ui, Key::RightArrow);
    let mut presses = 0;
    while store.get_library_at() == 0 {
        assert!(presses < 40, "the arrows never came to the games");
        key(&ui, Key::DownArrow);
        presses += 1;
    }
    while store.get_games().row_data(store.get_library_at() as usize).unwrap().name != "Kite Harbour" {
        key(&ui, Key::RightArrow);
    }
    let at = store.get_library_at();
    key(&ui, Key::Return);
    assert!(store.get_game_open());
    // On its page OK does what the page is for, and Back leads to the same game.
    key(&ui, Key::Return);
    assert_eq!(store.get_notice(), "Opening Kite Harbour…");
    key(&ui, Key::Escape);
    assert!(!store.get_game_open());
    key(&ui, Key::UpArrow);
    assert!(store.get_library_at() < at);
}

#[test]
fn a_remote_is_enough_on_a_tv() {
    let ui = laid_out("play", "tv", (960, 540));
    let store = ui.global::<Store>();
    // It opens on the game played last, ready to be played.
    assert_eq!(store.get_game().name, "Saltwick Station");
    key(&ui, Key::Return);
    assert_eq!(store.get_notice(), "Opening Saltwick Station…");
    // Down among the others, past what can be updated, each is shown large as the remote comes
    // to it, and Play above them is for that one.
    assert_ne!(store.get_newer_cores(), "");
    key(&ui, Key::DownArrow);
    key(&ui, Key::DownArrow);
    key(&ui, Key::RightArrow);
    let second = store.get_game().name;
    assert_ne!(second, "Saltwick Station");
    key(&ui, Key::UpArrow);
    key(&ui, Key::UpArrow);
    key(&ui, Key::LeftArrow);
    key(&ui, Key::Return);
    assert_eq!(store.get_notice(), format!("Opening {second}…"));
    // Up again to the pages, along to the library, and OK.
    key(&ui, Key::UpArrow);
    while store.get_page() != Page::Library {
        key(&ui, Key::RightArrow);
        key(&ui, Key::Return);
        assert_ne!(store.get_page(), Page::Store, "gone past");
    }
    // The first choice there is the search, which a remote types into on screen: "kit".
    key(&ui, Key::Return);
    assert!(store.get_typing());
    // (Back puts the keyboard away, and nothing else.)
    key(&ui, Key::Escape);
    assert!(!store.get_typing() && store.get_page() == Page::Library);
    key(&ui, Key::Return);
    assert!(store.get_typing());
    let letter = |wanted: &str| {
        let rows = store.get_keys();
        let (line, at) = (0..rows.row_count())
            .find_map(|line| {
                let caps = rows.row_data(line)?.caps;
                (0..caps.row_count()).find(|at| caps.row_data(*at).unwrap().label == wanted).map(|at| (line, at))
            })
            .unwrap();
        for _ in 0..40 {
            let (l, a) = (store.get_key_line() as usize, store.get_key_at() as usize);
            match () {
                _ if l < line => key(&ui, Key::DownArrow),
                _ if l > line => key(&ui, Key::UpArrow),
                _ if a < at => key(&ui, Key::RightArrow),
                _ if a > at => key(&ui, Key::LeftArrow),
                _ => return key(&ui, Key::Return),
            }
        }
        panic!("never came to {wanted}");
    };
    ["k", "i", "t", "search"].into_iter().for_each(letter);
    assert!(!store.get_typing());
    assert_eq!(names(&ui), ["Kite Harbour"]);
    key(&ui, Key::Return);
    assert!(store.get_game_open());
    key(&ui, Key::Escape);
    assert!(!store.get_game_open());
    // Back leads home, from anywhere.
    key(&ui, Key::Escape);
    assert_eq!(store.get_page(), Page::Play);
}

#[test]
fn a_window_as_narrow_as_a_phone_has_the_pages_at_its_foot_and_nothing_cut_off() {
    for (page, wanted) in [("play", "Play Saltwick Station"), ("library", "By name"), ("settings", "Sign in to GOG")] {
        let ui = laid_out(page, "desk", (390, 2400));
        let within = |name: &str| {
            let found =
                ElementHandle::find_by_accessible_label(&ui, name).next().unwrap_or_else(|| panic!("no {name}"));
            let (at, size) = (found.absolute_position(), found.size());
            assert!(at.x >= 0.0 && at.x + size.width <= 390.0, "{page}: {name} is cut off");
            at.y
        };
        within(wanted);
        assert!(["Library", "Store", "Settings"].into_iter().all(|name| {
            // (A page has its own name at its top too.)
            ElementQuery::from_root(&ui).match_accessible_role(AccessibleRole::Button).find_all().iter().any(|button| {
                button.accessible_label().is_some_and(|label| label == name) && button.absolute_position().y > 2300.0
            })
        }));
    }
    let ui = laid_out("play", "desk", (390, 844));
    press(&ui, "Library");
    assert_eq!(ui.global::<Store>().get_page(), Page::Library);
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
fn the_store_opens_on_rows_that_say_what_is_owned_and_on_sale() {
    let ui = window("play");
    let store = ui.global::<Store>();
    press(&ui, "Store");
    assert!(store.get_front());
    assert_eq!(store.get_day_picks().row_count(), 5);
    assert!(store.get_day_picks().iter().all(|pick| !pick.game.owned && pick.tags.row_count() > 0));
    let titles: Vec<_> = store.get_shelves().iter().map(|shelf| shelf.title.to_string()).collect();
    assert_eq!(titles, ["Popular now", "On sale", "New on Steam", "Free of charge", "To play together"]);
    let popular = store.get_shelves().row_data(0).unwrap();
    let row = |name: &str| popular.games.iter().find(|row| row.name == name).unwrap();
    assert!(!row("Tidal Clock").owned);
    let sold = row("Lighthouse Relay");
    assert_eq!((sold.price.as_str(), sold.was.as_str(), sold.off.as_str()), ("$12.49", "$24.99", "−50%"));
    assert!(row("Saltwick Station").owned && row("Saltwick Station").installed);
    assert!(row("Glass Orchard").owned && !row("Glass Orchard").installed);
    store.invoke_search("tidal".into());
    assert!(!store.get_front());
    assert_eq!(store.get_results().row_count(), 1);
    store.invoke_search("nothing like it".into());
    assert_eq!(store.get_results().row_count(), 0);
    store.invoke_search("".into());
    assert!(store.get_front());
}

#[test]
fn a_kind_of_game_chosen_on_the_store_page_leaves_only_that_kind() {
    let ui = window("store");
    let store = ui.global::<Store>();
    let all = store.get_shelves().row_data(0).unwrap().games.row_count();
    press(&ui, "Racing");
    let left = store.get_shelves();
    assert!(left.iter().all(|shelf| shelf.games.row_count() < all));
    press(&ui, "All");
    assert_eq!(store.get_shelves().row_data(0).unwrap().games.row_count(), all);
}

#[test]
fn a_game_on_the_store_page_opens_on_what_helps_to_decide() {
    let ui = window("store");
    let store = ui.global::<Store>();
    press(&ui, "See the page of Lighthouse Relay");
    assert!(store.get_game_open() && !store.get_game_mine() && !store.get_game_asking());
    assert_eq!(
        (store.get_game().name.as_str(), store.get_game_who().as_str()),
        ("Lighthouse Relay", "One player · Together")
    );
    let offer = store.get_game_offers().row_data(0).unwrap();
    assert_eq!((offer.price.as_str(), offer.was.as_str(), offer.ends.as_str()), ("$12.49", "$24.99", "ends in 9 days"));
    assert!(store.get_game_facts().row_count() > 4 && store.get_game_tags().row_count() > 0);
    let sides: Vec<bool> = store.get_game_sides().iter().map(|words| words.likes).collect();
    assert_eq!(sides, [true, false]);
    press(&ui, "Someone who does not");
    // The rest are a press away, without the two above.
    assert_eq!(store.get_game_more().row_count(), 3);
    assert!(ElementHandle::find_by_accessible_label(&ui, "Recommended").next().is_none());
    press(&ui, "More reviews");
    settle();
    assert_eq!(ElementHandle::find_by_accessible_label(&ui, "Recommended").count(), 2);
    press(&ui, "Back");
    // One the person has: the same to read, and nothing to buy.
    press(&ui, "See the page of Glass Orchard");
    assert!(store.get_game_mine());
    assert_eq!((store.get_game_offers().row_count(), store.get_game_sides().row_count()), (0, 2));
    // One nobody has said anything of shows nothing of the game before it.
    press(&ui, "Library");
    press(&ui, "Hollow Ferry");
    assert_eq!((store.get_game_facts().row_count(), store.get_game_sides().row_count()), (0, 0));
}

#[test]
fn the_pictures_from_inside_a_game_are_whole_and_turned_by_the_arrows() {
    for (layout, size) in [("desk", (1280, 820)), ("phone", (400, 800)), ("tv", (1280, 720))] {
        let ui = laid_out("store", layout, size);
        let store = ui.global::<Store>();
        let games = store.get_shelves().row_data(0).unwrap().games;
        let id = games.iter().find(|game| game.name == "Lighthouse Relay").unwrap().id;
        store.set_by_keys(true);
        store.invoke_open(id);
        settle();
        let shots = store.get_game_shots();
        assert_eq!(shots.row_count(), 5, "{layout}");
        let first = shots.row_data(0).unwrap();
        assert!(first.here && first.picture.size().width == 960, "{layout}: in its own shape");
        let name = "Pictures of Lighthouse Relay";
        // (By its size: the page scrolls to it as the arrow comes.)
        let on = || {
            let reach = ui.global::<Reach>();
            let its = ElementHandle::find_by_accessible_label(&ui, name).next().map(|it| it.size());
            its.is_some_and(|its| {
                (reach.get_width() - its.width).abs() < 1.0 && (reach.get_height() - its.height).abs() < 1.0
            })
        };
        for _ in 0..40 {
            if on() {
                break;
            }
            // (A phone has no arrows; a keyboard beside it has Tab.)
            key(&ui, if layout == "phone" { Key::Tab } else { Key::DownArrow });
        }
        assert!(on(), "{layout}: the keys come to it");
        // One at a time on a phone, two elsewhere: the last ones stay in sight.
        let last = if layout == "phone" { 4 } else { 3 };
        for n in 1..=last {
            key(&ui, Key::RightArrow);
            assert_eq!(store.get_game_shot(), n, "{layout}");
        }
        key(&ui, Key::Return);
        assert_eq!(store.get_game_shot(), 0, "{layout}: round again");
    }
}

#[test]
fn a_remote_opens_a_game_of_the_store_reads_a_review_and_comes_back_to_it() {
    let ui = laid_out("store", "tv", (960, 540));
    let store = ui.global::<Store>();
    let mut presses = 0;
    while !store.get_game_open() {
        assert!(presses < 12, "never came to a game");
        key(&ui, Key::DownArrow);
        key(&ui, Key::Return);
        if store.get_typing() {
            key(&ui, Key::Escape);
        }
        presses += 1;
    }
    let (opened, at) = (store.get_game().name, store.get_store_at());
    // (Found only while it is in the window. How far down it is differs with the system's
    // typeface, so it is not gone by how many presses it takes.)
    let heading = || {
        let found = ElementHandle::find_by_accessible_label(&ui, "Someone who likes it").next();
        found.map(|heading| heading.absolute_position().y)
    };
    let before = heading();
    let mut presses = 0;
    while !heading().is_some_and(|now| before.is_none_or(|before| now < before)) {
        assert!(presses < 6, "the page scrolls to the reviews");
        key(&ui, Key::DownArrow);
        presses += 1;
    }
    key(&ui, Key::Escape);
    assert!(!store.get_game_open());
    // Back on the same game: OK opens it again.
    key(&ui, Key::Return);
    assert_eq!((store.get_game().name, store.get_store_at()), (opened, at));
    assert!(store.get_game_open());
}

#[test]
fn keys_pressed_faster_than_an_arrow_is_followed_wait_for_it() {
    let ui = laid_out("store", "tv", (960, 540));
    // Down past what is given away to the picks, right to the third, and OK, before any of it
    // was seen to.
    let keys = [Key::DownArrow, Key::DownArrow, Key::RightArrow, Key::RightArrow, Key::Return];
    for text in keys.map(slint::SharedString::from) {
        ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        ui.window().dispatch_event(WindowEvent::KeyReleased { text });
    }
    for _ in 0..10 {
        settle();
    }
    let store = ui.global::<Store>();
    assert!(store.get_game_open() && !store.get_typing(), "OK was for the pick, not for the search");
    assert_eq!(store.get_game().name, store.get_day_picks().row_data(2).unwrap().game.name);
}

#[test]
fn a_game_is_marked_hidden_and_found_again() {
    let ui = window("library");
    let store = ui.global::<Store>();
    let chips = || store.get_marks().iter().map(|chip| chip.name.to_string()).collect::<Vec<_>>();
    let shown = ["Want to play", "Playing", "Finished", "Dropped", "Short ones", "With the kids"];
    assert_eq!(chips(), shown, "nothing is hidden, so no chip for it");
    press(&ui, "Brass Lion");
    assert_eq!(store.get_game_mark(), 0);
    store.invoke_set_mark(2);
    assert_eq!((store.get_game_mark(), store.get_game().note.as_str()), (2, "Playing · Not installed"));
    press(&ui, "Back");
    store.invoke_show_mark(2);
    assert_eq!(names(&ui), ["Brass Lion", "Saltwick Station"]);
    press(&ui, "Brass Lion");
    press(&ui, "Hide");
    press(&ui, "Back");
    assert_eq!((names(&ui), store.get_total()), (vec!["Saltwick Station".to_string()], 16));
    store.invoke_show_mark(5);
    assert_eq!(names(&ui), ["Brass Lion"]);
    // Shown again, there is nothing left under that chip: all are there.
    press(&ui, "Brass Lion");
    press(&ui, "Hidden");
    press(&ui, "Back");
    assert_eq!((names(&ui).len(), chips().len()), (17, 6));
}

#[test]
fn a_game_to_play_is_picked_by_what_the_person_chose() {
    let ui = window("play");
    let store = ui.global::<Store>();
    assert_eq!(store.get_pick_from(), 7, "the installed ones");
    press(&ui, "Want to play");
    assert!(!store.get_has_picked(), "not before it is asked for");
    press(&ui, "Pick for me");
    assert_eq!(store.get_picked().name, "Pocket Rally");
    // Any of theirs: another may be offered, which is not there to be started.
    press(&ui, "Installed");
    press(&ui, "Another one");
    assert!(!store.get_picked().installed);
    let picked = store.get_picked().name;
    press(&ui, &format!("See the page of {picked}"));
    assert_eq!(store.get_game().name, picked);
    // Finished, it is offered no more.
    store.invoke_set_mark(3);
    assert_ne!(store.get_picked().name, picked);
}

#[test]
fn a_found_game_says_what_the_words_are_in_unless_its_name_shows_it() {
    let ui = window("store");
    let store = ui.global::<Store>();
    let found = |words: &str| {
        store.invoke_search(words.into());
        store.get_results().iter().map(|game| (game.name.to_string(), game.why.to_string())).collect::<Vec<_>>()
    };
    assert_eq!(found("lamps"), [("Knots and Lanterns".to_string(), "Description: lamps".to_string())]);
    assert_eq!(found("lanterns"), [("Knots and Lanterns".to_string(), String::new())]);
}

#[test]
fn a_game_is_put_on_a_list_of_the_persons_own() {
    let ui = window("library");
    let store = ui.global::<Store>();
    let lists = || store.get_game_lists().iter().map(|list| (list.name.to_string(), list.on)).collect::<Vec<_>>();
    let on = |name: &str, on: bool| (name.to_string(), on);
    press(&ui, "Brass Lion");
    assert_eq!(lists(), [on("Short ones", false), on("With the kids", false)]);
    press(&ui, "Short ones");
    store.invoke_add_to_list(" Rainy  days ".into());
    assert_eq!(lists(), [on("Rainy days", true), on("Short ones", true), on("With the kids", false)]);
    press(&ui, "Back");
    press(&ui, "Rainy days");
    assert_eq!(names(&ui), ["Brass Lion"]);
    // The last game off it: the list is there until the page is left.
    press(&ui, "Brass Lion");
    press(&ui, "Rainy days");
    assert_eq!(lists()[0], on("Rainy days", false));
    press(&ui, "Library");
    assert_eq!(names(&ui).len(), 17);
    press(&ui, "Brass Lion");
    assert_eq!(lists(), [on("Short ones", true), on("With the kids", false)]);
}

#[test]
fn escape_leaves_the_name_of_a_new_list_before_it_leaves_the_page() {
    let ui = window("library");
    let store = ui.global::<Store>();
    press(&ui, "Brass Lion");
    settle();
    press(&ui, "New list");
    settle();
    let field = || ElementHandle::find_by_accessible_label(&ui, "The new list’s name").count();
    assert_eq!(field(), 1);
    key(&ui, Key::Escape);
    assert!(store.get_game_open());
    assert_eq!(field(), 0);
    key(&ui, Key::Escape);
    assert!(!store.get_game_open());
}

#[test]
fn back_leads_through_the_pages_of_similar_games() {
    let ui = window("store");
    let store = ui.global::<Store>();
    let id = |name: &str| {
        let shelves = store.get_shelves();
        shelves
            .iter()
            .flat_map(|shelf| shelf.games.iter().collect::<Vec<_>>())
            .find(|game| game.name == name)
            .unwrap()
            .id
    };
    store.invoke_open(id("Lighthouse Relay"));
    let alike = store.get_alike();
    assert_eq!((alike.title.as_str(), store.get_alike_guessed()), ("Similar games", false));
    let next = alike.games.row_data(0).unwrap();
    assert_ne!(next.name, "Lighthouse Relay");
    press(&ui, &format!("See the page of {}", next.name));
    assert_eq!(store.get_game().name, next.name);
    let own = alike.games.iter().find(|game| game.owned).unwrap();
    store.invoke_open(own.id);
    assert!(store.get_game_mine());
    press(&ui, "Back");
    assert_eq!((store.get_game().name, store.get_game_mine()), (next.name, false));
    press(&ui, "Back");
    assert_eq!(store.get_game().name, "Lighthouse Relay");
    press(&ui, "Back");
    assert!(!store.get_game_open());
    // Left for another part of the app, the way back is forgotten.
    store.invoke_open(id("Lighthouse Relay"));
    store.invoke_open(id("Marrow Lane"));
    press(&ui, "Library");
    press(&ui, "Brass Lion");
    press(&ui, "Back");
    assert!(!store.get_game_open());
}

#[test]
fn a_chip_that_was_pressed_keeps_the_keyboard() {
    let ui = window("library");
    let store = ui.global::<Store>();
    let marks = store.get_marks();
    store.invoke_show_mark(2);
    assert_eq!(store.get_marks(), marks, "the same chips, not new ones in their place");
    store.invoke_show_mark(0);
    press(&ui, "Brass Lion");
    let lists = store.get_game_lists();
    press(&ui, "Short ones");
    assert_eq!(store.get_game_lists(), lists);
    store.invoke_turn_pick_by(1);
    let choices = store.get_pick_by();
    store.invoke_turn_pick_by(2);
    assert_eq!(store.get_pick_by(), choices);
}

/// Looking for the nearest control walks through all of them, and Slint scrolls to each:
/// none of that may be left going once the arrow has done its work.
#[test]
fn an_arrow_leaves_the_long_store_page_where_its_control_is() {
    let ui = laid_out("store", "tv", (960, 540));
    let picks =
        || ElementHandle::find_by_accessible_label(&ui, "Today’s picks").next().map(|it| it.absolute_position().y);
    let before = picks().expect("the picks are at the top");
    key(&ui, Key::DownArrow);
    for _ in 0..100 {
        settle();
    }
    assert_eq!(picks(), Some(before), "the picks are in sight already, so nothing moves");
}

#[test]
fn a_long_name_and_two_stores_to_buy_it_at_do_not_lie_over_the_words_below() {
    let ui = laid_out("store", "tv", (960, 540));
    let store = ui.global::<Store>();
    let popular = store.get_shelves().row_data(0).unwrap().games;
    store.invoke_open(popular.iter().find(|game| game.name == "Lighthouse Relay").unwrap().id);
    settle();
    let mut game = store.get_game();
    game.name = "The Lighthouse Relay: Keepers of the Northern Coast, Enhanced Edition".into();
    store.set_game(game);
    let offer = store.get_game_offers().row_data(0).unwrap();
    let other = crumpet_games::Offer { store: "GOG".into(), ..offer.clone() };
    store.set_game_offers(std::rc::Rc::new(slint::VecModel::from(vec![offer, other])).into());
    settle();
    let find = |name: &str| ElementHandle::find_by_accessible_label(&ui, name).next().unwrap();
    let (button, about) = (find("See it at GOG"), find(&store.get_game_about()));
    let end = button.absolute_position().y + button.size().height;
    assert!(end <= about.absolute_position().y, "the last button ends at {end}");
}

#[test]
fn every_choice_of_the_library_is_in_sight_however_narrow_or_wordy_it_is() {
    for (layout, size) in [("desk", (390, 1200)), ("desk", (760, 1200)), ("tv", (960, 540))] {
        let ui = laid_out("library", layout, size);
        for name in ["Installed", "Steam", "Retro games", "One player", "Same screen"] {
            let chip = ElementHandle::find_by_accessible_label(&ui, name).next().unwrap_or_else(|| panic!("no {name}"));
            let (at, width) = (chip.absolute_position().x, chip.size().width);
            assert!(at >= 0.0 && at + width <= size.0 as f32, "{layout} {size:?}: {name} is cut off");
        }
    }
}

#[test]
fn a_consoles_game_is_named_with_its_console_and_found_by_its_own_chip() {
    let ui = window("library");
    let store = ui.global::<Store>();
    press(&ui, "Retro games");
    assert_eq!(names(&ui), ["Pixel Lantern", "Rocket Allotment"]);
    press(&ui, "Pixel Lantern");
    assert_eq!(store.get_game().stores.row_data(0).unwrap().name, "Super Nintendo");
    assert_eq!(store.get_game_about(), "Your file: /home/you/Games/snes/Pixel Lantern.zip");
    assert!(!store.get_game_asking() && store.get_game_offers().row_count() == 0);
    store.invoke_play(store.get_game().id);
    assert_eq!(store.get_notice(), "Opening Pixel Lantern…");
    // Nothing here plays the other one: what does is a press away, and Play is not there.
    press(&ui, "Library");
    press(&ui, "Rocket Allotment");
    settle();
    assert!(!store.get_game_ready() && !store.get_game_trouble().is_empty());
    press(&ui, "Install Glassbox");
    assert_eq!((store.get_install_name().as_str(), store.get_game_get_coming()), ("Glassbox", true));
    // Another game's page says nothing of a file.
    press(&ui, "Library");
    press(&ui, "Retro games");
    press(&ui, "Saltwick Station");
    assert!(!store.get_game_retro() && !store.get_game_about().starts_with("Your file"));
}

/// Another button in its place would take the remote off the games as it goes along them.
#[test]
fn on_a_tvs_shelf_play_stays_whatever_is_in_the_way_of_a_game() {
    let ui = laid_out("game:retro:/home/you/Games/gc/Rocket Allotment.zip", "tv", (1280, 720));
    let store = ui.global::<Store>();
    assert!(in_sight(&ui, "Install Glassbox") && !in_sight(&ui, "Play Rocket Allotment"), "on its page");
    let id = store.get_game().id;
    store.invoke_close();
    store.invoke_go(Page::Play);
    settle();
    store.invoke_peek(id.clone());
    settle();
    assert_eq!((store.get_game_open(), store.get_game().id), (false, id));
    assert!(in_sight(&ui, "Play Rocket Allotment") && !in_sight(&ui, "Install Glassbox"));
}

#[test]
fn a_folder_of_retro_games_is_chosen_with_the_arrows_and_let_go_again() {
    let ui = window("settings");
    let store = ui.global::<Store>();
    store.set_by_keys(true);
    press(&ui, "Add a folder of retro games");
    settle();
    assert!(store.get_choosing());
    assert_eq!(store.get_choosing_at(), "");
    // The remote is on Cancel, and the places are below it.
    key(&ui, Key::DownArrow);
    key(&ui, Key::Return);
    assert_eq!(store.get_choosing_at(), "/home/you");
    press(&ui, "Open the folder Games");
    press(&ui, "Up to the folder this one is in");
    assert_eq!(store.get_choosing_at(), "/home/you");
    press(&ui, "Up to the folder this one is in");
    assert_eq!(store.get_choosing_at(), "", "above the person's own folder is the start");
    press(&ui, "Open the folder /home/you");
    press(&ui, "Open the folder Games");
    press(&ui, "Choose this folder");
    assert!(!store.get_choosing());
    let folders = || store.get_retro_folders().iter().map(|folder| folder.path.to_string()).collect::<Vec<_>>();
    assert_eq!(folders(), ["/home/you/Games"]);
    press(&ui, "Stop showing games from /home/you/Games");
    assert!(folders().is_empty());
}

/// Go round with Tab until the keyboard is on what a screen reader calls this.
fn come_to(ui: &AppWindow, name: &str) {
    let reach = ui.global::<Reach>();
    for _ in 0..200 {
        key(ui, Key::Tab);
        // (Far down a page it is not there before the page has come to it.)
        let Some(now) = ElementHandle::find_by_accessible_label(ui, name).next() else { continue };
        // (Where the page has scrolled to it, it is not at the height any more at which it was
        // reached: it is as large still.)
        let (now, size) = (now.absolute_position(), now.size());
        let same_size = (reach.get_height() - size.height).abs() < 1.0 && (reach.get_width() - size.width).abs() < 1.0;
        if (reach.get_x() - now.x).abs() < 1.0 && ((reach.get_y() - now.y).abs() < 1.0 || same_size) {
            return;
        }
    }
    panic!("Tab never came to {name}");
}

fn in_sight(ui: &AppWindow, name: &str) -> bool {
    ElementHandle::find_by_accessible_label(ui, name).next().is_some()
}

/// Press it once it is in the window.
fn choose(ui: &AppWindow, name: &str) {
    assert!(comes_into_sight(ui, name), "nothing here is called {name}");
    press(ui, name);
    settle();
}

/// Is it on the page? What is not in the window is found on the arrows' way down the page, or
/// back up.
fn comes_into_sight(ui: &AppWindow, name: &str) -> bool {
    let there = || ElementHandle::find_by_accessible_label(ui, name).next().is_some();
    for way in [Key::DownArrow, Key::UpArrow] {
        for _ in 0..60 {
            if there() {
                return true;
            }
            key(ui, way);
        }
    }
    there()
}

#[test]
fn a_remote_that_chose_a_kind_of_game_goes_on_from_it() {
    let ui = laid_out("store", "tv", (960, 540));
    let store = ui.global::<Store>();
    assert!(store.get_day_picks().row_count() > 0);
    come_to(&ui, "Puzzle and word");
    key(&ui, Key::Return);
    assert!(store.get_kind() > 0 && store.get_day_picks().row_count() == 0);
    // Down is a game of that kind.
    for _ in 0..3 {
        key(&ui, Key::DownArrow);
        if store.get_game_open() {
            break;
        }
        key(&ui, Key::Return);
        assert!(store.get_kind() > 0, "went to the start of the page");
    }
    assert!(store.get_game_open());
}

#[test]
fn the_library_on_a_tv_is_as_it_was_after_a_games_page() {
    let ui = laid_out("library", "tv", (960, 540));
    let store = ui.global::<Store>();
    let game = store.get_games().row_data(0).unwrap().name;
    let place = || ElementHandle::find_by_accessible_label(&ui, &game).next().map(|it| it.absolute_position().y);
    let was = place();
    while !store.get_game_open() {
        key(&ui, Key::DownArrow);
        if (ui.global::<Reach>().get_y() - place().unwrap()).abs() < 1.0 {
            key(&ui, Key::Return);
        }
    }
    key(&ui, Key::Escape);
    assert_eq!((store.get_library_at(), store.get_library_y(), place()), (0, 0.0, was));
}

#[test]
fn play_on_a_tv_shows_a_game_to_play_not_the_one_looked_at_in_the_store() {
    let ui = laid_out("store", "tv", (960, 540));
    let store = ui.global::<Store>();
    key(&ui, Key::DownArrow);
    key(&ui, Key::Return);
    assert!(store.get_game_open());
    let looked_at = store.get_game().name;
    key(&ui, Key::Escape);
    key(&ui, Key::Escape);
    assert_eq!(store.get_page(), Page::Play);
    assert_ne!(looked_at, "Saltwick Station");
    assert_eq!(store.get_game().name, "Saltwick Station");
    key(&ui, Key::Return);
    assert_eq!(store.get_notice(), "Opening Saltwick Station…");
    assert_eq!(store.get_game_last(), "Less than a day ago");
}

/// Slint gives keys to nothing at all once what had the keyboard is gone.
#[test]
fn a_remote_is_not_left_dead_by_a_control_that_goes_when_it_is_pressed() {
    let ui = window("settings");
    let store = ui.global::<Store>();
    store.set_by_keys(true);
    press(&ui, "Add a folder of retro games");
    settle();
    press(&ui, "Open the folder /home/you");
    settle();
    let lives = |what: &str| {
        let before = ui.global::<Reach>().get_tick();
        key(&ui, Key::DownArrow);
        assert!(ui.global::<Reach>().get_tick() > before, "dead after {what}");
        assert_eq!(store.get_page(), Page::Settings, "{what}");
    };
    come_to(&ui, "Up to the folder this one is in");
    key(&ui, Key::Return);
    lives("Up");
    press(&ui, "Open the folder /home/you");
    settle();
    come_to(&ui, "Choose this folder");
    key(&ui, Key::Return);
    assert!(!store.get_choosing());
    lives("choosing a folder");
    come_to(&ui, "Stop showing games from /home/you");
    key(&ui, Key::Return);
    assert_eq!(store.get_retro_folders().row_count(), 0);
    lives("letting a folder go");
    // (Another language is in `language.rs`: it is one for the whole process, and would be
    // the other tests' too.)
}

#[test]
fn everything_that_can_be_pressed_has_a_name() {
    let pages = [
        "play",
        "library",
        "store",
        "settings",
        "game:steam:9000000",
        "game:steam:9000015",
        "game:retro:/home/you/Games/snes/Pixel Lantern.zip",
        "game:retro:/home/you/Games/gc/Rocket Allotment.zip",
    ];
    for (page, layout) in pages.into_iter().flat_map(|page| [(page, "desk"), (page, "tv"), (page, "phone")]) {
        // (A phone is a desk's window, as narrow as one.)
        let ui = match layout {
            "phone" => laid_out(page, "desk", (390, 2400)),
            _ => laid_out(page, layout, (1280, 1100)),
        };
        for role in [AccessibleRole::Button, AccessibleRole::Checkbox, AccessibleRole::TextInput] {
            for element in ElementQuery::from_root(&ui).match_accessible_role(role).find_all() {
                assert!(element.accessible_label().is_some_and(|name| !name.is_empty()), "{page}: a {role:?}");
            }
        }
    }
}

/// Read once on every layout, by a press or with the remote; then the app is there, and an
/// arrow finds its way in it.
#[test]
fn the_first_start_says_what_this_is_and_what_it_contacts() {
    let shown = |ui: &AppWindow, name: &str| ElementHandle::find_by_accessible_label(ui, name).next().is_some();
    for (layout, size) in [("desk", (1280, 800)), ("desk", (360, 640)), ("tv", (1920, 1080))] {
        let ui = laid_out("welcome", layout, size);
        let store = ui.global::<Store>();
        assert_eq!(store.get_welcome(), WelcomeStep::Notice);
        assert!(shown(&ui, "Welcome to Crumpet Games") && !shown(&ui, "Library"), "{layout} {size:?}");
        if layout == "tv" {
            // (The button has the remote already.)
            key(&ui, Key::Return);
        } else {
            press(&ui, "Got it");
            settle();
        }
        assert_eq!(store.get_welcome(), WelcomeStep::None, "{layout} {size:?}");
        assert!(shown(&ui, "Library") && !shown(&ui, "Welcome to Crumpet Games"));
    }
    // Back is a yes too: there is nothing to choose.
    let ui = laid_out("welcome", "tv", (1920, 1080));
    key(&ui, Key::Escape);
    assert_eq!(ui.global::<Store>().get_welcome(), WelcomeStep::None);
    assert_eq!(laid_out("", "desk", (1280, 800)).global::<Store>().get_welcome(), WelcomeStep::None);
}

#[test]
fn sounds_are_on_for_a_tv_until_the_person_says_otherwise() {
    // (No layout asked for: that would go before the one chosen.)
    let ui = laid_out("settings", "", (1280, 2400));
    let store = ui.global::<Store>();
    assert!(!store.get_sounds());
    store.invoke_lay_out(2);
    settle();
    assert!(store.get_sounds(), "a TV has them of its own accord");
    store.invoke_lay_out(1);
    settle();
    press(&ui, "Sounds");
    assert!(store.get_sounds());
    press(&ui, "Sounds");
    store.invoke_lay_out(2);
    settle();
    assert!(!store.get_sounds(), "what was chosen counts on every layout");
}

/// A pick says how it is liked lately where that is another story than its rating, and how
/// long it is cheaper.
#[test]
fn todays_picks_say_how_they_are_liked_lately_and_until_when_they_are_cheaper() {
    let ui = window("store");
    let picks: Vec<_> = ui.global::<Store>().get_day_picks().iter().collect();
    assert!(!picks.is_empty());
    for pick in &picks {
        let steam = pick.game.id.starts_with("steam:");
        assert_eq!(pick.lately.contains("in the last 30 days"), steam, "{}: {}", pick.game.name, pick.lately);
        assert_eq!(!pick.ends.is_empty(), !pick.game.off.is_empty(), "{}", pick.game.name);
    }
}

/// Where the control is that the keyboard came to last.
fn reached(ui: &AppWindow) -> (f32, f32) {
    let reach = ui.global::<Reach>();
    (reach.get_x(), reach.get_y())
}

fn is_on(ui: &AppWindow, name: &str) -> bool {
    let (x, y) = reached(ui);
    let places = ElementHandle::find_by_accessible_label(ui, name).map(|it| it.absolute_position());
    places.into_iter().any(|at| (at.x - x).abs() < 1.0 && (at.y - y).abs() < 1.0)
}

#[test]
fn back_leads_out_of_the_folders_before_it_leaves_the_settings() {
    let ui = laid_out("settings", "tv", (960, 540));
    let store = ui.global::<Store>();
    // (What is out of sight is not found by its name.)
    for _ in 0..40 {
        if ElementHandle::find_by_accessible_label(&ui, "Add a folder of retro games").next().is_some() {
            break;
        }
        key(&ui, Key::DownArrow);
    }
    press(&ui, "Add a folder of retro games");
    settle();
    press(&ui, "Open the folder /home/you");
    settle();
    assert_ne!(store.get_choosing_at(), "");
    key(&ui, Key::Escape);
    assert!(store.get_choosing() && store.get_choosing_at() == "");
    key(&ui, Key::Escape);
    assert!(!store.get_choosing() && store.get_page() == Page::Settings);
    key(&ui, Key::Escape);
    assert_eq!(store.get_page(), Page::Play);
}

#[test]
fn on_a_tv_every_sign_in_has_all_three_ways_and_its_buttons_on_the_left() {
    let ui = laid_out("settings", "tv", (960, 540));
    let store = ui.global::<Store>();
    let state = |shop: usize| store.get_accounts().row_data(shop).unwrap().state;
    let there = |name: &str| ElementHandle::find_by_accessible_label(&ui, name).next();
    for (shop, name) in ["Steam", "GOG", "Epic"].into_iter().enumerate() {
        for _ in 0..40 {
            if there(&format!("Sign in to {name}")).is_some() {
                break;
            }
            key(&ui, Key::DownArrow);
        }
        press(&ui, &format!("Sign in to {name}"));
        settle();
        assert!(state(shop) == SigningIn::Elsewhere, "{name}");
        // On this TV, by scanning a code, and by a page and letters to type.
        let here = there("Sign in on this TV").expect("a way to do it on the TV itself").absolute_position();
        let scan =
            if shop == 0 { "QR code to scan with the Steam app" } else { "QR code to scan with your phone's camera" };
        let scan = there(scan).expect("a code to scan");
        // All of it is in sight, whichever store it is.
        assert!(scan.absolute_position().y + scan.size().height <= 540.0, "{name}");
        let scan = scan.absolute_position();
        let typed = there("Sign-in code ABCD-EFGH-JKLM-NPQR").expect("letters to type").absolute_position();
        assert!(here.x < scan.x && scan.x < typed.x, "{name}: {} {} {}", here.x, scan.x, typed.x);
        press(&ui, "Sign in on this TV");
        settle();
        assert!(state(shop) == SigningIn::Browser && there("Sign in on this TV").is_none(), "{name}");
        // Back stops it, and only then leaves the page.
        key(&ui, Key::Escape);
        settle();
        assert!(state(shop) == SigningIn::No && store.get_page() == Page::Settings, "{name}");
        // The keyboard is on the store's button again.
        key(&ui, Key::Return);
        assert!(state(shop) == SigningIn::Elsewhere, "{name}");
        key(&ui, Key::Escape);
        settle();
    }
    key(&ui, Key::Escape);
    assert_eq!(store.get_page(), Page::Play);
}

#[test]
fn an_arrow_up_a_scrolled_page_goes_to_what_is_above_and_not_to_the_pages_names() {
    let ui = laid_out("settings", "tv", (960, 540));
    let store = ui.global::<Store>();
    for _ in 0..30 {
        key(&ui, Key::DownArrow);
    }
    settle();
    assert!(store.get_scrolled() > 200.0, "{}", store.get_scrolled());
    let mut before = store.get_scrolled();
    // Up all the way: never past what lies between.
    for _ in 0..60 {
        key(&ui, Key::UpArrow);
        settle();
        let now = store.get_scrolled();
        assert!(before - now < 400.0, "from {before} to {now}");
        before = now;
    }
    assert_eq!(before, 0.0);
    let names = ["Play", "Library", "Store", "Settings"];
    assert!(names.iter().any(|name| is_on(&ui, name)));
    // And past the last of them there is nothing.
    for _ in 0..6 {
        key(&ui, Key::RightArrow);
    }
    assert!(is_on(&ui, "Settings"));
}

#[test]
fn a_game_only_its_makers_launcher_has_is_found_and_leads_to_that_launcher() {
    for (layout, size) in [("desk", (1280, 2400)), ("desk", (390, 1600)), ("tv", (1920, 1080))] {
        let ui = laid_out("store", layout, size);
        let store = ui.global::<Store>();
        store.invoke_search("copper tides".into());
        settle();
        let found = store.get_results().row_data(0).expect("the launchers' list is searched");
        store.invoke_open(found.id);
        settle();
        assert_eq!(store.get_game().name, "Copper Tides");
        let button = ElementHandle::find_by_accessible_label(&ui, "See it at Marlin Launcher").next();
        assert!(button.is_some(), "{layout} {size:?}: the launcher goes by its own name");
    }
}

#[test]
fn a_game_from_the_list_of_free_ones_says_so_and_leads_to_its_page() {
    for (layout, size) in [("desk", (1280, 2400)), ("desk", (390, 1600)), ("tv", (1920, 1080))] {
        let ui = laid_out("store", layout, size);
        let store = ui.global::<Store>();
        store.invoke_search("paper comets".into());
        settle();
        let found = store.get_results().row_data(0).expect("the free games are searched");
        assert_eq!(found.price, "Free");
        store.invoke_open(found.id);
        settle();
        assert_eq!(store.get_game().name, "Paper Comets");
        let button = ElementHandle::find_by_accessible_label(&ui, "See it at FreeToGame").next();
        assert!(button.is_some(), "{layout} {size:?}: it can be opened");
    }
}

/// Every layout: a desk, a phone, a TV, and a handheld, which is laid out as a desk.
const LAYOUTS: [(&str, (u32, u32)); 4] =
    [("desk", (1280, 2400)), ("desk", (390, 2400)), ("tv", (1920, 1080)), ("desk", (1280, 800))];

#[test]
fn what_is_given_away_is_a_banner_on_the_store_page_that_leads_to_each() {
    for (layout, size) in LAYOUTS {
        let ui = laid_out("play", layout, size);
        let store = ui.global::<Store>();
        press(&ui, "Store");
        settle();
        let given: Vec<_> = store.get_gifts().iter().map(|one| (one.name.to_string(), one.left_in, one.left)).collect();
        let named = |name: &str, unit, left| (name.to_string(), unit, left);
        assert_eq!(given, [named("Quiet Ballast", 1, 5), named("Wren & Cog", 2, 20), named("Barnacle Parade", 0, 0)]);
        let all: Vec<_> = store.get_gift_row().games.iter().map(|game| (game.price, game.was)).collect();
        assert_eq!(all[0], ("Free".into(), "$16.99".into()), "and what it usually costs");
        press(&ui, "Quiet Ballast");
        settle();
        assert!(store.get_game_open(), "{layout} {size:?}");
        assert_eq!(store.get_game().name, "Quiet Ballast");
        store.invoke_close();
        settle();
        if layout == "tv" {
            // The remote goes to each, and comes back to the one that was opened.
            key(&ui, Key::Return);
            assert!(store.get_game_open());
            assert_eq!(store.get_game().name, "Quiet Ballast");
            key(&ui, Key::Escape);
            key(&ui, Key::RightArrow);
            key(&ui, Key::Return);
            assert_eq!(store.get_game().name, "Wren & Cog");
            key(&ui, Key::Escape);
            key(&ui, Key::Return);
            assert!(store.get_game_open());
            assert_eq!(store.get_game().name, "Wren & Cog");
            key(&ui, Key::Escape);
        }
        if layout == "desk" {
            // With the keyboard too: what was opened with it can be gone through with it.
            store.set_by_keys(false);
            come_to(&ui, "Wren & Cog");
            key(&ui, Key::Return);
            assert!(store.get_game_open() && store.get_by_keys(), "{layout} {size:?}");
            assert_eq!(store.get_game().name, "Wren & Cog");
            store.invoke_close();
            settle();
        }
        // One kind of game shows only that kind.
        store.invoke_set_kind(2);
        settle();
        assert!(ElementHandle::find_by_accessible_label(&ui, "Quiet Ballast").next().is_none(), "{layout} {size:?}");
    }
}

#[test]
fn a_games_page_says_whether_this_computer_can_run_it_and_compares_each_part_once_asked() {
    for (layout, size) in LAYOUTS {
        let ui = laid_out("game:steam:9000015", layout, size);
        let store = ui.global::<Store>();
        assert_eq!(store.get_run_title(), "Strong enough to run it well");
        let line = "Memory: asks for 8 GB. Here: 16 GB, enough";
        let shown = |ui: &AppWindow, words: &str| ElementHandle::find_by_accessible_label(ui, words).next().is_some();
        assert!(!shown(&ui, line), "{layout} {size:?}: not until it is asked for");
        choose(&ui, "Strong enough to run it well");
        let lines: Vec<_> = store.get_run_lines().iter().collect();
        assert!(comes_into_sight(&ui, line), "{layout} {size:?}: {lines:?}");
        let marks = "Accessibility: Subtitles can be adjusted · Does not rely on color alone";
        assert!(comes_into_sight(&ui, marks), "{layout}");
        // Of a game its store says nothing of, nothing is said, and nothing of the last one.
        store.invoke_open("gog:8000016".into());
        settle();
        assert_eq!((store.get_run_title(), store.get_game_notes().row_count()), ("".into(), 0));
    }
}

/// What was opened from the sofa is on the screen at once, not below it.
#[test]
fn what_a_remote_opens_on_a_games_page_comes_into_sight_by_itself() {
    for size in [(960, 540), (1920, 1080)] {
        for (id, press, line) in [
            ("steam:9000015", "Strong enough to run it well", "Memory: asks for 8 GB. Here: 16 GB, enough"),
            ("steam:9000027", "Compare the stores", "Price"),
        ] {
            let ui = laid_out(&format!("game:{id}"), "tv", size);
            come_to(&ui, press);
            key(&ui, Key::Return);
            settle();
            assert!(in_sight(&ui, line), "{line} at {size:?}");
        }
    }
}

#[test]
fn a_game_at_several_stores_can_be_compared_there() {
    for (layout, size) in LAYOUTS {
        let ui = laid_out("game:steam:9000027", layout, size);
        let store = ui.global::<Store>();
        let stores: Vec<String> = store.get_compare_stores().iter().map(Into::into).collect();
        assert_eq!(stores, ["Steam", "GOG", "Epic Games"], "{layout} {size:?}");
        assert_eq!(store.get_compare_rows().row_count(), 0, "nobody is asked before that is wanted");
        choose(&ui, "Compare the stores");
        let rows: Vec<_> = store.get_compare_rows().iter().collect();
        assert_eq!((rows[0].name.as_str(), rows[0].price, rows[0].cells.row_count()), ("Price", true, 3));
        let gog = rows[0].cells.row_data(1).unwrap();
        assert_eq!((gog.text.as_str(), gog.was.as_str(), gog.off.as_str()), ("$13.49", "$17.99", "−25%"));
        let saves = rows.iter().find(|row| row.name == "Cloud saves").expect("Epic's copy has none");
        let said: Vec<String> = saves.cells.iter().map(|cell| cell.text.into()).collect();
        assert_eq!(said, ["Yes", "Yes", ""]);
        assert!(comes_into_sight(&ui, "Cloud saves"), "{layout} {size:?}");
        choose(&ui, "Close the comparison");
        assert!(ElementHandle::find_by_accessible_label(&ui, "Cloud saves").next().is_none());
        // One that a single store has is compared with nothing.
        store.invoke_open("steam:9000015".into());
        settle();
        assert!(ElementHandle::find_by_accessible_label(&ui, "Compare the stores").next().is_none(), "{layout}");
    }
}

#[test]
fn back_from_the_keyboard_on_screen_is_to_the_search_it_was_opened_from() {
    let ui = laid_out("library", "tv", (960, 540));
    let store = ui.global::<Store>();
    while !store.get_game_open() {
        key(&ui, Key::DownArrow);
        key(&ui, Key::Return);
        if store.get_typing() {
            key(&ui, Key::Escape);
        }
    }
    key(&ui, Key::Escape);
    press(&ui, "Search");
    settle();
    assert!(store.get_typing());
    key(&ui, Key::Escape);
    settle();
    assert!(!store.get_typing() && is_on(&ui, "Search"));
}

#[test]
fn after_naming_a_list_the_remote_is_on_it() {
    let ui = laid_out("library", "tv", (960, 540));
    let store = ui.global::<Store>();
    store.invoke_open(store.get_games().row_data(0).unwrap().id);
    settle();
    press(&ui, "New list");
    settle();
    assert!(store.get_typing_list());
    for letter in "Rain".chars() {
        store.invoke_key_type(letter.to_string().into());
    }
    press(&ui, "Add");
    settle();
    settle();
    assert!(!store.get_typing() && is_on(&ui, "Rain"));
}

#[test]
fn a_screen_reader_is_told_what_is_drawn_beside_a_game() {
    let ui = laid_out("store", "desk", (1280, 2400));
    let said: Vec<String> = i_slint_backend_testing::ElementQuery::from_root(&ui)
        .match_predicate(|it| it.accessible_label().is_some_and(|label| label.starts_with("See the page of ")))
        .find_all()
        .iter()
        .map(|it| it.accessible_description().unwrap_or_default().to_string())
        .collect();
    let some = |parts: &[&str]| said.iter().any(|said| parts.iter().all(|part| said.contains(part)));
    assert!(some(&["Installed"]) && some(&["You have it"]), "{said:?}");
    assert!(some(&["Usually ", "%", "Steam"]), "{said:?}");
    assert!(!said.iter().any(|said| said.contains("You have it") && said.contains('$')), "{said:?}");
}

/// As it is on Android, where a game of the person's at Steam is played on their PC.
#[test]
fn a_steam_game_on_a_phone_is_played_on_the_pc() {
    for (layout, size) in [("desk", (420, 2400)), ("tv", (960, 540))] {
        let ui = laid_out("library", layout, size);
        let store = ui.global::<Store>();
        let game = store.get_games().iter().find(|game| game.name == "Snow Signal").expect("a game not installed");
        store.invoke_open(game.id);
        settle();
        store.set_android(true);
        store.set_installs(Default::default());
        store.set_on_pc(true);
        settle();
        let here = |name: &str| ElementHandle::find_by_accessible_label(&ui, name).next().is_some();
        assert!(here("Play on your PC") && !here("Install with Steam"), "{layout}");
        assert!(!here("Not installed"), "{layout}");
        // With neither app here, Settings says what they are.
        store.set_steam_link(false);
        store.set_moonlight(false);
        press(&ui, "Play on your PC");
        settle();
        assert_eq!(store.get_page(), Page::Settings);
        assert!(!store.get_game_open());
    }
}

#[test]
fn steam_is_signed_in_to_by_its_code_alone_on_android_and_the_app_on_the_same_phone_is_offered() {
    let ui = laid_out("settings", "desk", (420, 3200));
    let store = ui.global::<Store>();
    store.set_android(true);
    settle();
    let here = |name: &str| ElementHandle::find_by_accessible_label(&ui, name).next().is_some();
    assert!(!here("Sign in to Steam in a browser"));
    press(&ui, "Sign in to Steam with a QR code");
    settle();
    assert!(here("Open the Steam app") && here("Stop waiting for Steam"));
    store.set_layout(crumpet_games::Layout::Tv);
    settle();
    assert!(!here("Open the Steam app"), "a TV has none");
}

#[test]
fn what_can_be_added_to_a_game_is_on_its_page_and_goes_in_from_its_own() {
    for (layout, size) in LAYOUTS {
        let ui = laid_out("game:steam:9000015", layout, size);
        let store = ui.global::<Store>();
        let rows = || {
            [store.get_makers_add_ons(), store.get_made_add_ons()]
                .map(|shelf| shelf.games.iter().map(|one| (one.name, one.price, one.installed)).collect::<Vec<_>>())
        };
        let [makers, made] = rows();
        assert_eq!(makers[0], ("The Long Winter".into(), "$6.99".into(), false));
        assert_eq!(made[0], ("Warmer Light".into(), "Free".into(), true), "it is in the game already");
        assert_eq!((made.len(), store.get_add_ons_note().as_str()), (5, "There are more than these."));
        choose(&ui, "See the page of Bigger Map");
        assert_eq!(store.get_game().name, "Bigger Map", "{layout} {size:?}");
        let told = "An add-on for Tidal Clock. It needs that game to be of any use.";
        assert!(comes_into_sight(&ui, told), "{layout} {size:?}");
        assert_eq!(rows(), [Vec::new(), Vec::new()], "nothing is added to an add-on");
        assert_eq!(store.get_alike().games.row_count(), 0);
        choose(&ui, "Install");
        assert!(store.get_installing() && store.get_install_name() == "Bigger Map", "{layout} {size:?}");
        store.invoke_close();
        settle();
        // One that is there can be taken out, and not installed again.
        choose(&ui, "See the page of Warmer Light");
        assert_eq!((store.get_installs().row_count(), store.get_removals().row_count()), (0, 1));
        choose(&ui, "Uninstall Warmer Light");
        // (Not the second press of a double click.)
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(450));
        choose(&ui, "Press again to uninstall");
        assert_eq!(store.get_notice(), "Warmer Light uninstalled", "{layout} {size:?}");
        // Back leads to the game.
        store.invoke_close();
        settle();
        assert_eq!(store.get_game().id, "steam:9000015");
        assert_eq!(rows()[1].len(), 5);
    }
}

/// A game that another of the person's computers has is played from there, also one that is
/// not installed here; a game it hasn't says nothing of it.
#[test]
fn a_game_on_another_computer_is_played_from_there() {
    use crumpet_fetch_install::servers::others::Pretend;
    for (layout, size) in [("desk", (1280, 2400)), ("desk", (412, 2400)), ("tv", (1920, 1080))] {
        let there = std::sync::Arc::new(Pretend::with_study_of(&["Brass Lion", "Writer"]));
        let others = Some(crumpet_games::others::MadeUp(there.clone()));
        let ui = opened(Options { others, ..laid("game:steam:9000009", layout, size) });
        let store = ui.global::<Store>();
        assert_eq!(store.get_from_others().iter().collect::<Vec<_>>(), ["Study PC"], "{}", store.get_game().name);
        assert!(there.played().is_empty());
        press(&ui, "Play from Study PC");
        assert_eq!(store.get_notice(), "Opening Brass Lion from Study PC…");
        assert_eq!(there.played(), ["Brass Lion from Study PC"], "{layout}");
        store.invoke_open("steam:9000015".into());
        assert_eq!(store.get_from_others().row_count(), 0);
    }
}
