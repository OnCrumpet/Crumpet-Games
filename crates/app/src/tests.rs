use super::*;
use crumpet_fetch::games;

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
    phone.standing.inside = crumpet_fetch::standing::Inside { ads: true, purchases: false };
    let facts = said(&phone, false);
    assert!(
        facts.contains(&fact("500M+", "installs", Tone::Plain))
            && facts.contains(&fact("12+", "age rating", Tone::Plain))
    );
    assert!(facts.contains(&fact("Ads", "shown in the game", Tone::Plain)));
    assert!(!facts.iter().any(|(value, ..)| value == "Purchases"));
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

#[test]
fn signing_in_and_out_changes_the_shared_library_and_leaves_the_rest_of_it_alone() {
    use crumpet_fetch::account::{AmazonAccount, AmazonGame, EpicAccount, EpicGame, GogAccount, SteamAccount};
    use crumpet_fetch::library::Library;
    use crumpet_fetch_accounts::secrets;
    i_slint_backend_testing::init_no_event_loop();
    let options = Options { demo: true, inline: true, language: Some("en".into()), ..Options::default() };
    let (ui, app) = start(&options).unwrap();
    let store = ui.global::<Store>();
    let kept = || Library::open(&app.files.library).0;
    // Another Crumpet app writes something of its own meanwhile.
    let theirs = |change: &dyn Fn(&mut Library)| {
        let mut library = kept();
        change(&mut library);
        library.save(&app.files.library).unwrap();
    };
    theirs(&|library| library.sign_ins.github_token = "theirs".into());

    let steam = SteamAccount {
        steamid: "76561197960287930".into(),
        owned: vec![9_000_000, 9_000_009],
        played: vec![(9_000_000, 60, 1_000)],
        ..Default::default()
    };
    app.steam_answered(&ui, Ok(Some(steam)));
    assert!(store.get_steam_in() && !store.get_gog_in());
    assert_eq!(store.get_steam_has(), "2 games and tools");
    assert!(app.played_file().exists());
    app.gog_answered(&ui, Ok(Some((GogAccount { user: "1".into(), owned: vec![8_000_001] }, "a key".into()))));
    assert_eq!(store.get_gog_has(), "1 game");
    assert_eq!(app.keeper.take(secrets::GOG).as_deref(), Some("a key"));
    let library = kept();
    assert_eq!((library.steam.unwrap().owned.len(), library.gog.unwrap().owned.len()), (2, 1));
    assert_eq!(library.sign_ins.github_token, "theirs");
    let text = std::fs::read_to_string(&app.files.library).unwrap();
    assert!(!text.contains("a key"), "GOG's key is not for the library's file");

    let tide =
        EpicGame { app: "Tide".into(), namespace: "0a1b".into(), title: "Tidewater".into(), ..Default::default() };
    let ada = EpicAccount { name: "Ada".into(), owned: vec![tide] };
    assert!(app.epic_answered(&ui, Ok(Some(("a session".into(), ada.clone())))));
    assert_eq!(app.keeper.take(secrets::EPIC).as_deref(), Some("a session"));
    assert_eq!((store.get_epic_in(), store.get_epic_has().as_str()), (true, "1 game"));
    assert_eq!(kept().epic.unwrap().owned.len(), 1);
    assert!(!std::fs::read_to_string(&app.files.library).unwrap().contains("a session"));

    let moss = AmazonGame { key: "0c1d".into(), title: "Mossgate".into(), ..Default::default() };
    let account = AmazonAccount { name: "Ada".into(), owned: vec![moss] };
    assert!(app.amazon_answered(&ui, Ok(Some(("amazon's own key".into(), account.clone())))));
    assert_eq!((store.get_amazon_in(), store.get_amazon_has().as_str()), (true, "1 game"));
    assert_eq!(app.keeper.take(secrets::AMAZON).as_deref(), Some("amazon's own key"));
    assert_eq!(kept().amazon.unwrap().owned.len(), 1);
    assert!(!std::fs::read_to_string(&app.files.library).unwrap().contains("amazon's own key"));

    // Closed, or refused: as it was.
    app.steam_answered(&ui, Ok(None));
    app.gog_answered(&ui, Err(crumpet_fetch::Error::NotFound("x".into())));
    assert!(store.get_steam_in() && store.get_gog_in() && store.get_notice_bad());

    app.steam_sign_out();
    app.gog_sign_out();
    app.epic_answered(&ui, Err(crumpet_fetch::Error::NotFound("x".into())));
    assert!(store.get_epic_in() && app.keeper.take(secrets::EPIC).is_some(), "a refusal signs nobody out");
    app.epic_sign_out();
    assert!(!store.get_epic_in() && kept().epic.is_none());
    assert_eq!(app.keeper.take(secrets::EPIC), None);
    app.amazon_answered(&ui, Err(crumpet_fetch::Error::NotFound("x".into())));
    assert!(store.get_amazon_in(), "a refusal signs nobody out");
    // One that cannot be written down did not happen: a second try still has the key.
    let (file, aside) = (&app.files.library, app.files.library.with_extension("aside"));
    std::fs::rename(file, &aside).unwrap();
    std::fs::create_dir_all(file.join("in the way")).unwrap();
    app.amazon_sign_out();
    assert!(store.get_notice().starts_with("Could not sign out"), "{}", store.get_notice());
    assert!(app.library.lock().unwrap().0.amazon.is_some());
    assert_eq!(app.keeper.take(secrets::AMAZON).as_deref(), Some("amazon's own key"));
    std::fs::remove_dir_all(file).unwrap();
    std::fs::rename(&aside, file).unwrap();
    app.amazon_sign_out();
    assert!(!store.get_amazon_in() && kept().amazon.is_none());
    assert_eq!(app.keeper.take(secrets::AMAZON), None);
    // (There is no Nile here to tell Amazon with.) The same where the key is not to be had.
    let not_told =
        |why: &str| assert!(store.get_notice().contains("Amazon could not be told"), "{why}: {}", store.get_notice());
    not_told("without Nile");
    app.say(&ui, "", false);
    app.amazon_sign_out();
    assert_eq!(store.get_notice(), "", "nobody was signed in");
    app.library.lock().unwrap().0.amazon = Some(account.clone());
    app.amazon_sign_out();
    not_told("without a key");
    // One that came to nothing leaves nothing behind; but while another is under way, here
    // or in another Crumpet app, what is there is that one's.
    assert!(!app.epic_answered(&ui, Ok(None)));
    let session = app.session("epic");
    let half = || {
        std::fs::create_dir_all(&session).unwrap();
        std::fs::write(session.join("cookies"), "stand-in").unwrap();
        app.settle_epic_sign_in(&ui);
        session.join("cookies").exists()
    };
    store.set_epic_state(1);
    assert!(half());
    store.set_epic_state(0);
    let another = crumpet_fetch_accounts::window::signing_in(&session);
    assert!(another.is_some() && half());
    drop(another);
    // (On a Mac it takes the real window to clear it.)
    assert!(!half() || cfg!(target_os = "macos"));
    theirs(&|library| library.epic = Some(ada.clone()));
    assert!(half(), "another Crumpet app is signed in");
    theirs(&|library| library.epic = None);
    let amazons = app.session("amazon");
    std::fs::create_dir_all(&amazons).unwrap();
    std::fs::write(amazons.join("cookies"), "stand-in").unwrap();
    store.set_amazon_state(1);
    app.settle_amazon_sign_in(&ui);
    assert!(amazons.join("cookies").exists());
    store.set_amazon_state(0);
    app.settle_amazon_sign_in(&ui);
    assert!(!amazons.join("cookies").exists() || cfg!(target_os = "macos"));
    // One that cannot be written down is none: neither the key nor the list stays.
    let (file, aside) = (&app.files.library, app.files.library.with_extension("aside"));
    std::fs::rename(file, &aside).unwrap();
    std::fs::create_dir_all(file.join("in the way")).unwrap();
    assert!(!app.epic_answered(&ui, Ok(Some(("a session".into(), ada)))));
    assert!(!store.get_epic_in() && store.get_notice_bad());
    assert!(app.library.lock().unwrap().0.epic.is_none());
    assert_eq!(app.keeper.take(secrets::EPIC), None);
    assert!(!app.amazon_answered(&ui, Ok(Some(("amazon's own key".into(), account)))));
    assert!(!store.get_amazon_in() && app.library.lock().unwrap().0.amazon.is_none());
    assert_eq!(app.keeper.take(secrets::AMAZON), None);
    std::fs::remove_dir_all(file).unwrap();
    std::fs::rename(&aside, file).unwrap();
    assert!(!store.get_steam_in() && !store.get_gog_in() && !app.played_file().exists());
    assert_eq!(app.keeper.take(secrets::GOG), None);
    let library = kept();
    assert!(library.steam.is_none() && library.gog.is_none());
    assert_eq!(library.sign_ins.github_token, "theirs");
    let _ = std::fs::remove_dir_all(app.dirs.config.parent().unwrap());
}

#[cfg(target_os = "linux")]
#[test]
fn on_a_tv_a_stores_code_comes_back_from_crumpet_browser_and_is_not_left_lying_there() {
    use crumpet_fetch_accounts::{epic_account::browser_args as args, gog_account::HandedBack};
    use std::os::unix::fs::PermissionsExt;
    i_slint_backend_testing::init_no_event_loop();
    let options = Options { demo: true, inline: true, language: Some("en".into()), ..Options::default() };
    let (_ui, app) = start(&options).unwrap();
    assert!(app.ask_browser("epic.json", args, &|| true).unwrap_err().unwrap().contains("is not on this device"));
    // A stand-in for it: says it was asked, and answers as Crumpet Browser does.
    std::fs::create_dir_all(&app.dirs.applications).unwrap();
    let program = app.dirs.applications.join("Crumpet-Browser-9.9.9.AppImage");
    let script = "#!/bin/sh\nfor a; do case $a in --hand-back-to=*) f=${a#*=};; esac; done\n: > \"$f.asked\"\nprintf '{\"code\":\"0123456789abcdef0123456789abcdef\"}' > \"$f.new\" && mv \"$f.new\" \"$f\"\nsleep 5\n";
    std::fs::write(&program, script).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let answer = app.ask_browser("epic.json", args, &|| true).unwrap();
    assert_eq!(answer, HandedBack::Code("0123456789abcdef0123456789abcdef".into()));
    let left: Vec<_> = std::fs::read_dir(app.dirs.cache.join("hand-back")).unwrap().collect();
    assert!(left.is_empty(), "{left:?}");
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
    shelf::recall(&mut copies, &kept);
    assert!(copies[0].last > 0);
    let last = copies[0].last;
    shelf::recall(&mut copies, &[(id, 5)].into());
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
    let told = accounts::told_of(&opened, &Opened::Read, &well);
    assert!(told.len() == 1 && told[0].contains(aside.file_name().unwrap().to_str().unwrap()), "{told:?}");
    assert!(accounts::told_of(&Opened::Fresh, &Opened::Read, &well).is_empty());
    // Family mode stands in where its file was damaged, and the person hears of it.
    let on = Family { family_mode: true, ..Family::default() };
    let damaged = || Opened::Unreadable("x".into());
    assert_eq!(accounts::told_of(&damaged(), &damaged(), &(on.clone(), damaged())).len(), 3);
    assert!(accounts::told_of(&Opened::Read, &Opened::Read, &(on, Opened::Read)).is_empty());
    let _ = std::fs::remove_dir_all(folder);
}

fn some_time() {
    for _ in 0..3 {
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(20));
    }
}

fn type_pin(store: &Store, pin: &str) {
    pin.chars().for_each(|digit| store.invoke_gate_digit(digit.to_string().into()));
    some_time();
}

/// The made-up games, with one of the person's own marked as being for adults, and family
/// mode and the PIN as another Crumpet app wrote them down.
fn with_family(page: &str, family: &Family) -> (AppWindow, Arc<App>) {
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

fn choose_family(library: &std::path::Path, family: &Family) {
    let mut was = Family::open(library);
    family.clone().save_beside(&Family::file(library), &mut was).unwrap();
}

fn pin(family_mode: bool) -> Family {
    let mut family = Family { family_mode, ..Family::default() };
    family.set_pin("0420");
    family
}

fn row_of(ui: &AppWindow, name: &str) -> Option<GameCard> {
    use slint::Model;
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
    app.steam_sign_out();
    assert!(!kept().contains("steam:5") && kept().contains("gog:6"));
    // An answer that was on its way comes too late.
    assert!(!app.learnt(said("steam:5"), &going));
    assert!(!kept().contains("steam:5"));
    app.gog_sign_out();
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
        let sign_in = || if by_code { app.steam_code() } else { app.steam_window() };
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
fn a_game_for_adults_in_the_store_is_covered_until_the_person_says_they_are_one() {
    use crumpet_fetch::model::{AppId, AppSummary};
    use slint::Model;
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
