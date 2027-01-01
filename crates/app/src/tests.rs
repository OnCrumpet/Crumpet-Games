use super::*;
use crumpet_fetch::games;
use slint::Model;

#[test]
fn it_is_started_as_it_was_asked_to_be() {
    let args = |line: &str| Options::from_args(line.split(' ').map(str::to_string));
    let options = args("--demo --page store:rally --size 1280x800 --light --screenshot a.png").unwrap();
    assert_eq!((options.demo, options.page.as_str(), options.size), (true, "store:rally", Some((1280, 800))));
    assert_eq!((options.light, options.screenshot), (Some(true), Some("a.png".into())));
    assert!(args("--size big").is_err());
    assert!(args("--page").is_err());
    assert!(args("--what").is_err());
}

#[test]
fn times_are_said_as_a_person_would() {
    assert_eq!(shelf::long(30), "");
    assert_eq!(shelf::long(60), "1 minute");
    assert_eq!(shelf::long(25 * 60), "25 minutes");
    assert_eq!(shelf::long(41 * 3600 + 900), "41 hours");
    let now = 1_800_000_000;
    let day = 86_400;
    assert_eq!(shelf::ago(0, now), "");
    assert_eq!(shelf::ago(now - 3600, now), "Less than a day ago");
    assert_eq!(shelf::ago(now - 3 * day, now), "3 days ago");
    assert_eq!(shelf::ago(now - 90 * day, now), "3 months ago");
    assert_eq!(shelf::ago(now - 800 * day, now), "2 years ago");
}

#[test]
fn a_games_facts_say_what_is_known_and_colour_what_speaks_for_or_against_it() {
    let now = 1_800_000_000;
    let lighthouse = |change: &dyn Fn(&mut choose::Told)| {
        let id = crumpet_fetch::model::AppId::parse("steam:9000015").unwrap();
        let mut told = demo::told(&id, now);
        change(&mut told);
        told
    };
    let said = |told: &choose::Told, installed: bool| -> Vec<(String, String, Tone)> {
        let facts = choose::facts(told, installed, now);
        facts.into_iter().map(|fact| (fact.value.into(), fact.about.into(), fact.tone)).collect()
    };
    let fact = |value: &str, about: &str, tone| (value.to_string(), about.to_string(), tone);
    let all = said(&lighthouse(&|_| ()), false);
    assert_eq!(all[0], fact("96%", "41k reviews", Tone::Good));
    assert_eq!(all[1], fact("95%", "reviews, last 30 days", Tone::Plain));
    assert_eq!(all[2], fact("1.3k", "playing now", Tone::Plain));
    assert!(all.contains(&fact("Gold", "through Proton, says ProtonDB", Tone::Good)));
    assert!(all.contains(&fact("14 months", "since it came out", Tone::Plain)));
    assert!(all.iter().any(|(_, about, _)| about == "of space needed"));
    assert!(!said(&lighthouse(&|_| ()), true).iter().any(|(_, about, _)| about == "of space needed"));
    // Well liked once, and not lately.
    let worse = lighthouse(&|told| told.standing.lately.as_mut().unwrap().stars = 2.0);
    assert_eq!(said(&worse, false)[1], fact("40%", "reviews, last 30 days", Tone::Poor));
    let line = |told: &choose::Told| choose::lately(told.game.as_ref().unwrap(), &told.standing);
    assert_eq!(line(&worse), ("Liked less lately: 40% in the last 30 days".to_string(), Tone::Poor));
    assert_eq!(line(&lighthouse(&|_| ())), ("95% in the last 30 days".to_string(), Tone::Plain));
    assert_eq!(line(&lighthouse(&|told| told.standing.lately = None)).0, "", "not known, not said");
    let strange = lighthouse(&|told| told.standing.language = Some(crumpet_fetch::standing::Translated::No));
    assert!(said(&strange, false).contains(&fact("Not translated", "into your language", Tone::Poor)));
    // What is not known is not said.
    let nothing = choose::Told { game: lighthouse(&|_| ()).game, ..Default::default() };
    assert!(!said(&nothing, false).iter().any(|(_, about, _)| about.contains("playing") || about.contains("out")));
    assert_eq!([870, 1_000, 1_250, 41_999, 1_240_000].map(choose::many), ["870", "1k", "1.2k", "41k", "1.2M"]);
    // Google Play's: how many installed it, what it asks for inside, and who it is for.
    let mut game = nothing.game.unwrap();
    game.id = crumpet_fetch::model::AppId::new(SourceKind::GooglePlay, "org.example.moss");
    (game.downloads, game.min_age) = (Some(500_000_000), Some(12));
    let mut phone = choose::Told { game: Some(game), ..Default::default() };
    phone.standing.inside = crumpet_fetch::standing::Inside { purchases: true };
    let facts = said(&phone, false);
    assert!(
        facts.contains(&fact("500M+", "installs", Tone::Plain))
            && facts.contains(&fact("12+", "age rating", Tone::Plain))
    );
    assert!(facts.contains(&fact("Purchases", "offered in the game", Tone::Plain)));
    phone.game.as_mut().unwrap().min_age = Some(6);
    assert!(!said(&phone, false).iter().any(|(_, about, _)| about == "age rating"), "for everyone");
}

#[test]
fn the_made_up_library_has_a_game_of_every_kind_once() {
    let library = games::joined(demo::copies(1_800_000_000));
    assert_eq!(library.len(), 17);
    let kite = library.iter().find(|game| game.name() == "Kite Harbour").unwrap();
    assert_eq!(kite.copies.len(), 2, "bought at two stores, and one game");
    assert_eq!(kite.first().id.source, SourceKind::Steam, "Play starts the copy that is here");
    for game in &library {
        let (address, tall) = game.picture();
        if let Some(picture) = demo::picture(address) {
            assert_eq!(picture.height() > picture.width(), tall, "{}", game.name());
        }
    }
}

/// What each of the four cards shows: whether somebody is signed in, and what is known there.
fn cards(store: &Store) -> Vec<(bool, String)> {
    store.get_accounts().iter().map(|account| (account.inside, account.has.to_string())).collect()
}

#[test]
fn what_is_shown_of_the_accounts_is_what_the_shared_library_holds() {
    use crumpet_fetch::account::{EpicAccount, EpicGame, GogAccount, SteamAccount};
    use crumpet_fetch::library::Library;
    use crumpet_fetch_accounts::secrets;
    i_slint_backend_testing::init_no_event_loop();
    let options = Options { demo: true, inline: true, language: Some("en".into()), ..Options::default() };
    let (ui, app) = start(&options).unwrap();
    let store = ui.global::<Store>();
    let kept = || Library::open(&app.files.library).0;
    let everybody = |library: &mut Library| {
        library.steam =
            Some(SteamAccount { steamid: "1".into(), owned: vec![9_000_000, 9_000_009], ..Default::default() });
        library.gog = Some(GogAccount { user: "1".into(), owned: vec![8_000_001] });
        library.epic = Some(EpicAccount { name: "Ada".into(), owned: vec![EpicGame::default(); 3] });
        library.sign_ins.github_token = "theirs".into();
    };
    app.save(everybody).unwrap();
    app.show_accounts(&ui);
    let shown = [(true, "2 games and tools"), (true, "1 game"), (true, "3 games")];
    assert_eq!(cards(&store), shown.map(|(inside, has)| (inside, has.to_string())));

    // One that cannot be written down did not happen: a second try still has the key.
    app.keeper.put(secrets::GOG, "a key").unwrap();
    let (file, aside) = (&app.files.library, app.files.library.with_extension("aside"));
    std::fs::rename(file, &aside).unwrap();
    std::fs::create_dir_all(file.join("in the way")).unwrap();
    store.invoke_sign_out(1);
    assert!(store.get_notice().starts_with("Could not sign out") && store.get_notice_bad());
    assert!(cards(&store)[1].0 && app.keeper.take(secrets::GOG).is_some());
    std::fs::remove_dir_all(file).unwrap();
    std::fs::rename(&aside, file).unwrap();

    // Each by its own button, and nothing else of the library goes with it.
    let said = ["Signed out of Steam", "Signed out of GOG", "Signed out of Epic"];
    for (shop, said) in said.into_iter().enumerate() {
        store.invoke_sign_out(shop as i32);
        assert!(store.get_notice().starts_with(said), "{}", store.get_notice());
        let inside: Vec<bool> = cards(&store).into_iter().map(|(inside, _)| inside).collect();
        assert_eq!(inside, (0..3).map(|other| other > shop).collect::<Vec<_>>());
    }
    assert_eq!(app.keeper.take(secrets::GOG), None);
    let library = kept();
    assert!(library.steam.is_none() && library.gog.is_none() && library.epic.is_none());
    assert_eq!(library.sign_ins.github_token, "theirs");
    app.say(&ui, "", false);
    store.invoke_sign_out(2);
    assert_eq!(store.get_notice(), "", "nobody was signed in");
    let _ = std::fs::remove_dir_all(app.dirs.config.parent().unwrap());
}

#[test]
fn one_sign_in_is_under_way_at_a_time_and_each_store_s_card_says_how() {
    i_slint_backend_testing::init_no_event_loop();
    let options = Options { demo: true, inline: true, language: Some("en".into()), ..Options::default() };
    let (ui, app) = start(&options).unwrap();
    let store = ui.global::<Store>();
    let states = || store.get_accounts().iter().map(|account| account.state).collect::<Vec<_>>();
    use SigningIn::{Browser, Elsewhere, No, Window};
    app.sign_out(Shop::Gog);
    store.invoke_sign_in(1, Elsewhere);
    assert_eq!(states(), [No, Elsewhere, No]);
    assert!(store.get_signin_code().size().width > 20 && store.get_signin_letters().contains('-'));
    assert_eq!(store.get_signin_page(), "oncrumpet.github.io/Crumpet-Market/signin");
    // The person goes on in another way, and then at another store.
    store.invoke_sign_in(1, Browser);
    assert_eq!(states(), [No, Browser, No]);
    assert!(store.get_signin_letters().is_empty(), "the code from before is no use now");
    let before = app.asked_in.load(std::sync::atomic::Ordering::SeqCst);
    store.invoke_sign_in(2, Window);
    assert_eq!(states(), [No, No, Window]);
    assert!(app.asked_in.load(std::sync::atomic::Ordering::SeqCst) > before, "the one before is let go");
    // Closed, or gone wrong: as it was, and what went wrong is said.
    assert!(!app.signed_in(&ui, Shop::Epic, Ok(None)));
    assert_eq!((states(), store.get_notice_bad()), (vec![No; 3], false));
    store.invoke_sign_in(2, Window);
    assert!(!app.signed_in(&ui, Shop::Epic, Err(crumpet_fetch::Error::NotFound("x".into()))));
    assert!(store.get_notice().starts_with("Could not sign in to Epic") && store.get_notice_bad());
    // What the last one left goes, but not while another one is under way.
    let session = Shop::Epic.session(&app.dirs);
    let left = || {
        std::fs::create_dir_all(&session).unwrap();
        std::fs::write(session.join("cookies"), "stand-in").unwrap();
        app.came_to_nothing(Shop::Epic);
        session.join("cookies").exists()
    };
    store.invoke_sign_in(2, Window);
    assert!(left());
    store.invoke_sign_in_stop();
    assert_eq!(states(), [No; 3]);
    // (On a Mac it takes the real window to clear it.)
    assert!(!left() || cfg!(target_os = "macos"));
    let _ = std::fs::remove_dir_all(app.dirs.config.parent().unwrap());
}

#[test]
fn a_look_begun_before_a_later_one_does_not_have_the_last_word() {
    i_slint_backend_testing::init_no_event_loop();
    let options = Options { demo: true, inline: true, language: Some("en".into()), ..Options::default() };
    let (ui, app) = start(&options).unwrap();
    let older = app.looks.load(std::sync::atomic::Ordering::SeqCst);
    app.look();
    let many = app.games.lock().unwrap().len();
    assert!(!app.looked(&ui, older, Vec::new()));
    assert_eq!(app.games.lock().unwrap().len(), many);
    assert!(app.looked(&ui, older + 1, Vec::new()));
    assert!(app.games.lock().unwrap().is_empty());
}

#[test]
fn settings_that_are_there_and_cannot_be_read_are_not_written_over() {
    let file = std::env::temp_dir().join(format!("crumpet-games-unread-{}", std::process::id()));
    assert_eq!(settings::Settings::open(&file).1, Opened::Fresh, "none yet: a first start");
    // (A folder in its place is one way for that to be so on every system.)
    std::fs::create_dir_all(&file).unwrap();
    assert!(matches!(settings::Settings::open(&file).1, Opened::Unreadable(_)));
    let _ = std::fs::remove_dir_all(file);
}

#[test]
fn a_game_no_crumpet_app_installed_was_still_played_after_a_restart() {
    i_slint_backend_testing::init_no_event_loop();
    let options = Options { demo: true, inline: true, language: Some("en".into()), ..Options::default() };
    let (ui, app) = start(&options).unwrap();
    let mut copy = demo::copies(1_800_000_000).remove(0);
    copy.last = 0;
    let id = copy.id.to_string();
    app.played(&ui, &id, 0);
    // As it is read when the app is next started.
    let kept = settings::Settings::open(&app.files.settings).0.started;
    let mut copies = [copy];
    shelf::recall(&mut copies, &kept, &Default::default());
    assert!(copies[0].last > 0);
    let last = copies[0].last;
    shelf::recall(&mut copies, &[(id, 5)].into(), &Default::default());
    assert_eq!(copies[0].last, last, "what its store knows later stands");
}

#[test]
fn a_damaged_file_is_said_and_kept_and_one_mark_too_new_loses_no_others() {
    let folder = std::env::temp_dir().join(format!("crumpet-games-damaged-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("settings.json");
    let read = |text: &str| {
        std::fs::write(&file, text).unwrap();
        settings::Settings::open(&file)
    };
    let (kept, opened) =
        read(r#"{"look":"dark","said":{"marks":{"steam:1":"finished","steam:2":"someday"},"hidden":["steam:3"]}}"#);
    assert_eq!((opened, kept.look.as_str()), (Opened::Read, "dark"));
    assert_eq!(kept.said.marks, [("steam:1".to_string(), marks::Mark::Finished)].into());
    assert!(kept.said.hidden.contains("steam:3"));

    let (_, opened) = read("{\"look\":");
    let Opened::SetAside(aside) = &opened else { panic!("{opened:?}") };
    assert_eq!(std::fs::read_to_string(aside).unwrap(), "{\"look\":");
    i18n::set_language("en");
    let well = (Family::default(), Opened::Fresh);
    let told = accounts::told_of(&opened, &Opened::Read, &Opened::Fresh, &well);
    assert!(told.len() == 1 && told[0].contains(aside.file_name().unwrap().to_str().unwrap()), "{told:?}");
    assert!(accounts::told_of(&Opened::Fresh, &Opened::Read, &Opened::Read, &well).is_empty());
    // Family mode stands in where its file was damaged, and the person hears of it.
    let on = Family { family_mode: true, ..Family::default() };
    let damaged = || Opened::Unreadable("x".into());
    assert_eq!(accounts::told_of(&damaged(), &damaged(), &damaged(), &(on.clone(), damaged())).len(), 4);
    assert!(accounts::told_of(&Opened::Read, &Opened::Read, &Opened::Read, &(on, Opened::Read)).is_empty());
    let _ = std::fs::remove_dir_all(folder);
}

pub(crate) fn some_time() {
    for _ in 0..3 {
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(20));
    }
}

pub(crate) fn type_pin(store: &Store, pin: &str) {
    pin.chars().for_each(|digit| store.invoke_gate_digit(digit.to_string().into()));
    some_time();
}

/// The made-up games, with one of the person's own marked as being for adults, and family
/// mode and the PIN as another Crumpet app wrote them down.
pub(crate) fn with_family(page: &str, family: &Family) -> (AppWindow, Arc<App>) {
    use crumpet_fetch::library::{InstalledApp, Library};
    i_slint_backend_testing::init_no_event_loop();
    let options =
        Options { demo: true, inline: true, page: page.into(), language: Some("en".into()), ..Options::default() };
    let dirs = App::folders(&options);
    let _ = std::fs::remove_dir_all(&dirs.config);
    let file = Files::of(&dirs.config, "games", true).library;
    let mut library = Library::default();
    let lion: InstalledApp =
        serde_json::from_str(r#"{"id":"steam:9000009","name":"Brass Lion","version":"1","adult":true}"#).unwrap();
    library.library.push(lion);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    library.save(&file).unwrap();
    choose_family(&file, family);
    let (ui, app) = start(&options).unwrap();
    some_time();
    (ui, app)
}

pub(crate) fn choose_family(library: &std::path::Path, family: &Family) {
    let mut was = Family::open(library);
    family.clone().save_beside(&Family::file(library), &mut was).unwrap();
}

pub(crate) fn pin(family_mode: bool) -> Family {
    let mut family = Family { family_mode, ..Family::default() };
    family.set_pin("0420");
    family
}

fn row_of(ui: &AppWindow, name: &str) -> Option<GameCard> {
    ui.global::<Store>().get_games().iter().find(|game| game.name == name)
}

#[test]
fn family_mode_leaves_out_the_persons_own_games_for_adults_until_the_pin() {
    let (ui, app) = with_family("library", &pin(true));
    let store = ui.global::<Store>();
    assert!(row_of(&ui, "Brass Lion").is_none() && row_of(&ui, "Kite Harbour").is_some());
    // Nor is it to be come to in another way.
    store.invoke_play("steam:9000009".into());
    assert_eq!(store.get_notice(), "");
    assert!(store.get_family_mode() && store.get_family_pin() && !store.get_adults_shown());

    store.invoke_show_adults(true);
    assert_eq!(store.get_gate(), GateStep::Pin);
    type_pin(&store, "1111");
    assert_eq!(store.get_gate(), GateStep::Pin);
    assert!(!store.get_gate_error().is_empty() && row_of(&ui, "Brass Lion").is_none());
    type_pin(&store, "0420");
    assert_eq!(store.get_gate(), GateStep::None);
    assert!(store.get_adults_shown() && row_of(&ui, "Brass Lion").is_some_and(|game| game.has_picture));
    store.invoke_show_adults(false);
    assert!(row_of(&ui, "Brass Lion").is_none());

    // Switched off in another Crumpet app, with the PIN kept: it is there again, covered,
    // and opens with the PIN. No restart is needed for that, only another page.
    choose_family(&app.files.library, &pin(false));
    store.invoke_go(Page::Library);
    some_time();
    assert!(!store.get_family_mode());
    assert!(row_of(&ui, "Brass Lion").is_some_and(|game| !game.has_picture));
    store.invoke_open("steam:9000009".into());
    assert!(store.get_gate() == GateStep::Pin && !store.get_game_open());
    store.invoke_gate_cancel();
    assert!(store.get_gate() == GateStep::None && !store.get_game_open());
    store.invoke_open("steam:9000009".into());
    type_pin(&store, "0420");
    assert!(store.get_game_open() && store.get_game().name == "Brass Lion");
    // And switched on there while it is open here.
    choose_family(&app.files.library, &pin(true));
    store.invoke_go(Page::Library);
    some_time();
    assert!(store.get_family_mode() && !store.get_game_open() && row_of(&ui, "Brass Lion").is_none());
}

#[test]
fn a_pin_set_in_another_app_guards_the_persons_own_games_at_once() {
    let (ui, app) = with_family("library", &Family::default());
    let store = ui.global::<Store>();
    assert!(row_of(&ui, "Brass Lion").is_some_and(|game| game.has_picture));
    choose_family(&app.files.library, &pin(false));
    assert!(!app.look_at_family(""), "nothing else is to be shown than before");
    some_time();
    assert!(row_of(&ui, "Brass Lion").is_some_and(|game| !game.has_picture));
    store.invoke_play("steam:9000009".into());
    assert_eq!((store.get_gate(), store.get_notice().as_str()), (GateStep::Pin, ""));
}

#[test]
fn what_a_store_said_of_the_persons_games_goes_with_the_sign_out() {
    let (_ui, app) = with_family("library", &pin(false));
    let file = app.dirs.cache.join("games-for-adults.json");
    let kept = || std::fs::read_to_string(&file).unwrap_or_default();
    let said = |id: &str| adults::Known::from([(id.to_string(), true)]);
    let look = app.looks.load(std::sync::atomic::Ordering::SeqCst);
    let going = || app.goes_on(look);
    assert!(app.learnt(said("steam:5"), &going) && app.learnt(said("gog:6"), &going));
    assert!(kept().contains("steam:5") && kept().contains("gog:6"), "what one learnt is not lost to the other");
    app.sign_out(Shop::Steam);
    assert!(!kept().contains("steam:5") && kept().contains("gog:6"));
    // An answer that was on its way comes too late.
    assert!(!app.learnt(said("steam:5"), &going));
    assert!(!kept().contains("steam:5"));
    app.sign_out(Shop::Gog);
    assert!(!kept().contains("gog:6"));
}

#[test]
fn a_late_answer_does_not_take_the_place_of_the_question_on_screen() {
    use crumpet_fetch::model::{AppId, AppSummary};
    let (ui, app) = with_family("store", &Family { pin_for_installs: true, ..pin(false) });
    let store = ui.global::<Store>();
    let late = || {
        let mut game = AppSummary::new(AppId::parse("steam:9000015").unwrap(), "Lighthouse Relay");
        game.adult = true;
        choose::Told { game: Some(game), ..Default::default() }
    };
    store.invoke_open("steam:9000015".into());
    assert!(store.get_game_open());
    store.invoke_install("steam:9000011".into());
    let asked = store.get_gate_title();
    assert_eq!(store.get_gate(), GateStep::Pin);
    app.answered(&ui, late());
    assert!(!store.get_game_open() && store.get_gate() == GateStep::Pin);
    assert_eq!(store.get_gate_title(), asked);
    type_pin(&store, "0420");
    assert!(store.get_notice().starts_with("Steam asks") && !store.get_game_open());
    // With none on screen, it is asked about that game.
    store.invoke_open("steam:9000015".into());
    app.answered(&ui, late());
    assert!(!store.get_game_open() && store.get_gate() == GateStep::Pin && store.get_gate_title() != asked);
}

#[cfg(not(target_os = "android"))]
#[test]
fn started_again_for_a_page_it_shows_that_page_and_not_the_game_in_front() {
    let (ui, app) = with_family("library", &Family::default());
    let store = ui.global::<Store>();
    for (asked, page) in [
        ("settings", Page::Settings),
        ("library", Page::Library),
        ("store", Page::Store),
        ("play", Page::Play),
        ("store:relay", Page::Store),
    ] {
        store.invoke_open("steam:9000009".into());
        assert!(store.get_game_open());
        app.called_to(asked);
        some_time();
        assert!(!store.get_game_open() && store.get_page() == page, "{asked}");
    }
    assert_eq!(store.get_query(), "relay");
    app.called_to("game:steam:9000009");
    some_time();
    assert!(store.get_game_open() && store.get_game().name == "Brass Lion");
}

#[test]
fn a_new_sign_in_has_nothing_of_the_account_whose_key_is_being_taken_away() {
    use std::sync::atomic::Ordering::SeqCst;
    let (_ui, app) = with_family("settings", &Family::default());
    let session = app.dirs.config.join("steam-session");
    for by_code in [false, true] {
        let sign_in = || app.sign_in(Shop::Steam, if by_code { SigningIn::Elsewhere } else { SigningIn::Window });
        std::fs::create_dir_all(&session).unwrap();
        // Nothing is being taken away: the window's own storage stays.
        sign_in();
        assert!(session.exists());
        app.key_going.store(true, SeqCst);
        sign_in();
        assert!(!session.exists() && !app.key_going.load(SeqCst));
    }
}

#[test]
fn guessing_the_pin_is_slow() {
    let (ui, _app) = with_family("library", &pin(true));
    let store = ui.global::<Store>();
    store.invoke_show_adults(true);
    for _ in 0..3 {
        type_pin(&store, "1111");
    }
    type_pin(&store, "0420");
    assert_eq!(store.get_gate(), GateStep::Pin);
    assert!(store.get_gate_error().starts_with("Too many wrong tries."), "{}", store.get_gate_error());
}

#[test]
fn installing_asks_for_the_pin_where_that_was_chosen() {
    let (ui, _app) = with_family("library", &Family { pin_for_installs: true, ..pin(false) });
    let store = ui.global::<Store>();
    store.invoke_install("steam:9000011".into());
    assert_eq!((store.get_gate(), store.get_notice().as_str()), (GateStep::Pin, ""));
    store.invoke_gate_cancel();
    assert_eq!(store.get_notice(), "");
    store.invoke_install("steam:9000011".into());
    type_pin(&store, "0420");
    assert!(store.get_gate() == GateStep::None && store.get_notice().starts_with("Steam asks"));
    // Each time.
    store.invoke_install("steam:9000011".into());
    assert_eq!(store.get_gate(), GateStep::Pin);
}

#[test]
fn games_are_installed_one_after_the_other_and_either_can_be_called_off() {
    let (ui, app) = with_family("library", &Family::default());
    let store = ui.global::<Store>();
    let ways = |ways: slint::ModelRc<InstallWay>| ways.iter().map(|way| way.store.to_string()).collect::<Vec<_>>();
    // Each store the person has it at, and nothing to take off.
    store.invoke_open("steam:9000008".into());
    assert_eq!((ways(store.get_installs()), ways(store.get_removals())), (vec!["Steam".into(), "GOG".into()], vec![]));
    store.invoke_open("gog:8000006".into());
    assert_eq!(ways(store.get_installs()), ["GOG"]);
    store.invoke_install("gog:8000006".into());
    assert!(store.get_installing() && store.get_install_here() && !store.get_queued());
    assert_eq!((store.get_install_status().as_str(), store.get_installs().row_count()), ("Downloading: 42%", 0));
    // The next one waits, and its page says so; what is going is told on every page.
    store.invoke_open("epic:game14".into());
    assert!(!store.get_installing() && !store.get_install_here());
    store.invoke_install("epic:game14".into());
    assert!(store.get_queued() && !store.get_installing());
    assert_eq!(store.get_notice(), "Tin Meridian is queued. It starts when Hollow Ferry has finished.");
    assert_eq!(store.get_install_name(), "Hollow Ferry");
    // Called off, it can be asked for again.
    store.invoke_stop_install();
    assert!(!store.get_queued() && store.get_install_name() == "Hollow Ferry");
    assert_eq!(ways(store.get_installs()), ["Epic Games"]);
    store.invoke_install("epic:game14".into());
    // With the first called off, the next begins.
    store.invoke_corner();
    assert_eq!(store.get_game().name, "Hollow Ferry");
    store.invoke_stop_install();
    assert!(!store.get_installing() && store.get_install_name() == "Tin Meridian");
    assert_eq!(ways(store.get_installs()), ["GOG"]);
    drop(app);
}

#[test]
fn what_went_wrong_stands_on_its_page_until_it_was_read() {
    let (ui, app) = with_family("library", &Family::default());
    let store = ui.global::<Store>();
    store.invoke_open("gog:8000006".into());
    app.went_wrong(&ui, "gog:8000006", "Hollow Ferry", "No room.");
    assert!(store.get_install_failed() && store.get_install_here() && store.get_install_status() == "No room.");
    assert_eq!(store.get_installs().row_count(), 1, "it can be tried again");
    store.invoke_close();
    assert_eq!((store.get_install_id().as_str(), store.get_install_failed()), ("", false));
}

#[test]
fn licences_are_read_before_anything_is_installed() {
    use crate::installing::Waiting;
    let (ui, app) = with_family("library", &Family::default());
    let store = ui.global::<Store>();
    store.invoke_open("gog:8000006".into());
    let owed = [crumpet_fetch::agreements::Agreement {
        key: "a".into(),
        name: "A licence".into(),
        url: "https://example.org/terms".into(),
    }];
    let ask = || app.ask_to_accept(&ui, Waiting::of("gog:8000006", "Hollow Ferry"), &owed);
    ask();
    assert_eq!(store.get_gate(), GateStep::Agree);
    assert!(store.get_gate_text().contains("https://example.org/terms"), "{}", store.get_gate_text());
    store.invoke_gate_cancel();
    assert!(store.get_gate() == GateStep::None && !store.get_installing());
    let accepted = || -> Vec<String> {
        app.library.lock().unwrap().0.accepted.iter().map(|one| one.agreement.key.clone()).collect()
    };
    assert_eq!(accepted(), Vec::<String>::new());
    ask();
    store.invoke_gate_answer(true);
    assert!(store.get_gate() == GateStep::None && store.get_installing());
    assert_eq!(accepted(), ["a"], "for every Crumpet app, and not asked again");
}

#[test]
fn taking_a_game_off_asks_for_the_pin_as_installing_does() {
    let (ui, _app) = with_family("library", &Family { pin_for_installs: true, ..pin(false) });
    let store = ui.global::<Store>();
    store.invoke_open("flathub:org.example.Game3".into());
    assert_eq!(store.get_removals().iter().map(|way| way.store.to_string()).collect::<Vec<_>>(), ["Flathub"]);
    store.invoke_uninstall("flathub:org.example.Game3".into());
    assert_eq!((store.get_gate(), store.get_notice().as_str()), (GateStep::Pin, ""));
    type_pin(&store, "0420");
    assert_eq!((store.get_gate(), store.get_notice().as_str()), (GateStep::None, "Moss & Lantern uninstalled"));
    // And so does what a game needs, which is no game.
    store.invoke_bring_player("glassbox".into());
    assert_eq!((store.get_gate(), store.get_install_id().as_str()), (GateStep::Pin, ""));
    type_pin(&store, "0420");
    assert!(store.get_retro_needs().row_data(0).unwrap().coming && store.get_install_name() == "Glassbox");
}

#[test]
fn a_game_for_adults_in_the_store_is_covered_until_the_person_says_they_are_one() {
    use crumpet_fetch::model::{AppId, AppSummary};
    let (ui, app) = with_family("store", &Family::default());
    let store = ui.global::<Store>();
    let mut game = AppSummary::new(AppId::parse("steam:9000015").unwrap(), "Lighthouse Relay");
    game.adult = true;
    game.summary = "What it says of itself".into();
    app.found.lock().unwrap().push(game);
    app.show_found_again(&ui);
    let row = || store.get_results().iter().last().unwrap();
    assert!(!row().summary.contains("itself") && !row().has_picture);
    store.invoke_open("steam:9000015".into());
    assert!(store.get_gate() == GateStep::Adult && !store.get_game_open());
    store.invoke_gate_answer(false);
    assert!(store.get_gate() == GateStep::None && !store.get_game_open());
    store.invoke_open("steam:9000015".into());
    store.invoke_gate_answer(true);
    assert!(store.get_game_open() && row().summary.contains("itself"));
    assert!(Family::open(&app.files.library).adult_confirmed, "asked once, by every Crumpet app");
}

#[test]
fn what_changed_while_another_window_was_in_front_is_found() {
    let (ui, app) = with_family("library", &Family::default());
    let store = ui.global::<Store>();
    assert!(row_of(&ui, "Kite Harbour").unwrap().installed);
    // As it was before it was installed.
    let mut before = app.games.lock().unwrap().clone();
    before.iter_mut().flat_map(|game| &mut game.copies).for_each(|copy| copy.installed = false);
    app.have(&ui, before);
    assert!(!row_of(&ui, "Kite Harbour").unwrap().installed);
    let looks = || app.looks.load(std::sync::atomic::Ordering::SeqCst);
    let looked = looks();
    app.look_again();
    assert!(row_of(&ui, "Kite Harbour").unwrap().installed && !store.get_looking());
    assert_eq!(looks(), looked + 1);
    app.look_again();
    assert_eq!(looks(), looked + 1, "nothing changed: nothing is made anew");
}

/// Seen for real with a game from Flathub: its page said "Uninstall", and had no "Play" until
/// it was opened again.
#[test]
fn a_free_game_installed_from_its_page_can_be_played_there() {
    const GAME: &str = "flathub:org.example.Game19";
    let (ui, app) = with_family(&format!("game:{GAME}"), &Family::default());
    let store = ui.global::<Store>();
    let before = app.games.lock().unwrap().clone();
    let offers = store.get_game_offers().row_count();
    assert!(!store.get_game_mine() && offers > 0);
    let mut here = before.iter().find(|game| game.installed()).unwrap().clone();
    here.copies.truncate(1);
    here.copies[0].id = crumpet_fetch::model::AppId::parse(GAME).unwrap();
    here.copies[0].installed = true;
    app.have(&ui, before.iter().cloned().chain([here]).collect());
    assert!(store.get_game_mine() && store.get_game().installed, "which is when it has its Play");
    assert_eq!(store.get_game_offers().row_count(), 0, "nor is it for sale any more");
    // Taken off, it is the store's again.
    app.have(&ui, before);
    assert!(!store.get_game_mine() && !store.get_game().installed);
    assert_eq!(store.get_game_offers().row_count(), offers);
}

/// What Crumpet Market put on a Linux through Teacake, here with a stand-in for that.
#[cfg(target_os = "linux")]
#[test]
fn android_games_on_a_linux_are_in_the_library_and_gone_ones_go() {
    use std::os::unix::fs::PermissionsExt;
    const GAME: &str = "play:com.example.mines";
    let (ui, app) = with_family("library", &Family::default());
    let root = app.dirs.applications.join("Android");
    let _ = std::fs::remove_dir_all(&root);
    let put = |path: std::path::PathBuf, what: &str| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, what).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path.display().to_string()
    };
    // It is here, and then it isn't: the person removed it inside Android.
    let teacake = r#"#!/bin/sh
case "$*" in
*launch*) [ -f "$0.gone" ] && { echo '{"ok":false,"error":{"code":"not_installed","message":"It is not there."}}'; exit 1; }
    echo '{"ok":true,"data":{}}';;
*list*) echo '{"ok":true,"data":[{"package":"com.example.mines","engine":"droidloom","game":true,"icon":null},
    {"package":"com.example.notes","engine":"droidloom","game":false,"icon":null}]}';;
esac
"#;
    let runner = put(root.join(".runner/teacake"), teacake);
    let mut here = Vec::new();
    for (name, package) in [("Mines", "com.example.mines"), ("Notes", "com.example.notes")] {
        let run = put(root.join(package).join("run"), "");
        put(root.join(package).join("engine"), "droidloom");
        let entry =
            format!(r#"{{"id":"play:{package}","name":"{name}","version":"","path":"{run}","store_managed":true}}"#);
        here.push(serde_json::from_str(&entry).unwrap());
    }
    app.save(|library| library.library.extend(here)).unwrap();

    let copies = app.on_android();
    assert_eq!(copies.iter().map(|copy| copy.id.to_string()).collect::<Vec<_>>(), [GAME], "and no app that is no game");
    let store = ui.global::<Store>();
    let chips = || store.get_stores().iter().filter(|store| store.name == "Google Play").count();
    assert_eq!(chips(), 0, "nothing to choose where there is no such game");
    let mut all = app.games.lock().unwrap().clone();
    let mines = games::joined(copies).remove(0);
    all.push(mines.clone());
    app.have(&ui, all);
    assert_eq!(chips(), 1);

    app.play_android(&ui, &mines);
    assert_eq!(store.get_notice(), "Opening Mines…");
    assert!(app.library.lock().unwrap().0.installed(GAME).is_some_and(|entry| entry.last_played > 0));
    std::fs::write(format!("{runner}.gone"), "").unwrap();
    app.play_android(&ui, &mines);
    assert_eq!(store.get_notice(), "Mines isn't in Android any more. Install it again to use it.");
    assert!(app.library.lock().unwrap().0.installed(GAME).is_none());
    assert!(app.on_android().is_empty());
}

#[test]
fn only_steams_own_word_says_that_a_key_is_gone() {
    assert!(accounts::is_gone(Some("{\"state\":\"revoked\"}\n")));
    for line in [None, Some(""), Some("revoked"), Some("{\"state\":\"unknown\"}"), Some("{\"state\":\"signed-out\"}")] {
        assert!(!accounts::is_gone(line), "{line:?}");
    }
}

/// As on a system without any: Slint asks for them what it is told to.
#[cfg(target_os = "linux")]
#[test]
fn the_font_carried_is_asked_for_chinese_japanese_and_korean_letters() {
    use slint::fontique_012::fontique::{Collection, CollectionOptions, FallbackKey, Script};
    let mut system = Collection::new(CollectionOptions { shared: false, system_fonts: false });
    fonts::offer(&mut system);
    for script in [b"Hani", b"Hira", b"Kana", b"Hang"] {
        let key = FallbackKey::new(Script::from_bytes(*script), None);
        let asked: Vec<_> = system.fallback_families(key).collect();
        assert_eq!(asked.len(), 1);
        assert_eq!(system.family_name(asked[0]), Some("Noto Sans CJK SC"));
    }
}

/// The font carried stands for Android's own here: it has the same name.
#[cfg(target_os = "linux")]
#[test]
fn androids_fonts_are_asked_for_the_scripts_they_are_for() {
    use slint::fontique_012::fontique::{Collection, CollectionOptions, FallbackKey, Script};
    let mut system = Collection::new(CollectionOptions { shared: false, system_fonts: false });
    fonts::offer(&mut system);
    for script in [b"Hani", b"Arab"] {
        system.set_fallbacks(FallbackKey::new(Script::from_bytes(*script), None), std::iter::empty());
    }
    fonts::name_androids(&mut system);
    let mut asked = |script: &[u8; 4]| -> Vec<_> {
        system.fallback_families(FallbackKey::new(Script::from_bytes(*script), None)).collect()
    };
    let (chinese, arabic) = (asked(b"Hani"), asked(b"Arab"));
    assert_eq!(chinese.len(), 1);
    assert_eq!(system.family_name(chinese[0]), Some("Noto Sans CJK SC"));
    assert!(arabic.is_empty(), "a font that is not there is not named");
}

/// Another Crumpet app switches a store off: this one asks it nothing more, and what came
/// from it is gone.
#[test]
fn a_store_switched_off_in_another_app_is_off_here_too() {
    let (ui, app) = with_family("store", &Family::default());
    let store = ui.global::<Store>();
    assert!(store.get_gifts().iter().count() > 0);
    assert!(!app.other_switches() && !app.look_at_family(""));
    store.invoke_open("steam:9000015".into());
    let mut switches = crumpet_fetch::switches::Switches::look(&app.files.library);
    let mut was = switches.clone();
    let file = crumpet_fetch::switches::Switches::file(&app.files.library);
    // (What this app has nothing from is nothing to it.)
    switches.set_source(crumpet_fetch::model::SourceKind::Winget, false);
    switches.save_beside(&file, &mut was).unwrap();
    assert!(!app.other_switches());
    switches.set_source(crumpet_fetch::model::SourceKind::Gog, false);
    switches.save_beside(&file, &mut was).unwrap();
    assert!(app.other_switches() && app.look_at_family(""));
    some_time();
    assert!(app.over.load(std::sync::atomic::Ordering::SeqCst), "another begins, without that store");
    assert!(store.get_game_open() && store.get_game().id == "steam:9000015", "on the same page");
}

/// Offline for a while: what is still given away stays in the banner.
#[test]
fn a_banner_is_kept_where_nobody_answered_the_next_time() {
    let (ui, app) = with_family("store", &Family::default());
    let gifts = || ui.global::<Store>().get_gifts().iter().count();
    let were = gifts();
    app.given_are(&ui, Vec::new());
    assert!(were > 0 && gifts() == were);
    assert!(app.gifts_missed.load(std::sync::atomic::Ordering::SeqCst), "and it is asked again soon");
    // One that has ended is not.
    let mut left = app.gifts.lock().unwrap().clone();
    left[0].until = Some(1);
    app.given_are(&ui, left);
    assert_eq!(gifts(), were - 1);
}
