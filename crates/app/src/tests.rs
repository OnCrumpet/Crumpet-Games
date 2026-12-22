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
fn the_made_up_library_has_a_game_of_every_kind_once() {
    let library = games::joined(demo::copies(1_800_000_000));
    assert_eq!(library.len(), 15);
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
    use crumpet_fetch::account::{GogAccount, SteamAccount};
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

    // Closed, or refused: as it was.
    app.steam_answered(&ui, Ok(None));
    app.gog_answered(&ui, Err(crumpet_fetch::Error::NotFound("x".into())));
    assert!(store.get_steam_in() && store.get_gog_in() && store.get_notice_bad());

    app.steam_sign_out();
    app.gog_sign_out();
    assert!(!store.get_steam_in() && !store.get_gog_in() && !app.played_file().exists());
    assert_eq!(app.keeper.take(secrets::GOG), None);
    let library = kept();
    assert!(library.steam.is_none() && library.gog.is_none());
    assert_eq!(library.sign_ins.github_token, "theirs");
    let _ = std::fs::remove_dir_all(app.dirs.config.parent().unwrap());
}
