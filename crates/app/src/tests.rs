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

    app.keeper.put(secrets::EPIC, "a session").unwrap();
    let tide =
        EpicGame { app: "Tide".into(), namespace: "0a1b".into(), title: "Tidewater".into(), ..Default::default() };
    app.epic_answered(&ui, Ok(Some(EpicAccount { name: "Ada".into(), owned: vec![tide] })));
    assert_eq!((store.get_epic_in(), store.get_epic_has().as_str()), (true, "1 game"));
    assert_eq!(kept().epic.unwrap().owned.len(), 1);
    assert!(!std::fs::read_to_string(&app.files.library).unwrap().contains("a session"));

    let moss = AmazonGame { key: "0c1d".into(), title: "Mossgate".into(), ..Default::default() };
    let account = AmazonAccount { name: "Ada".into(), owned: vec![moss] };
    app.amazon_answered(&ui, Ok(Some(("amazon's own key".into(), account))));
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
    app.amazon_sign_out();
    assert!(!store.get_amazon_in() && kept().amazon.is_none());
    assert_eq!(app.keeper.take(secrets::AMAZON), None);
    // A sign-in that fails leaves no key behind.
    app.keeper.put(secrets::EPIC, "half a sign-in").unwrap();
    app.epic_answered(&ui, Ok(None));
    assert_eq!(app.keeper.take(secrets::EPIC), None);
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
    assert!(!settings::Settings::open(&file).1, "none yet: a first start");
    // (A folder in its place is one way for that to be so on every system.)
    std::fs::create_dir_all(&file).unwrap();
    assert!(settings::Settings::open(&file).1);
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
