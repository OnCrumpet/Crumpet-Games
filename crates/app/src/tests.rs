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
