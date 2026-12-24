//! What is asked as it is first started on Android, and changed in Settings there. Alone in
//! its process: the answer is written where every window of one demonstration reads it.

use crumpet_fetch::parental::Family;
use crumpet_games::{open, AppWindow, Options, Page, Reach, Store, WelcomeStep};
use i_slint_backend_testing::{AccessibleRole, ElementHandle};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model};

fn settle() {
    for _ in 0..3 {
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(20));
    }
}

fn key(ui: &AppWindow, key: Key) {
    let text: slint::SharedString = key.into();
    ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    ui.window().dispatch_event(WindowEvent::KeyReleased { text });
    settle();
}

fn press(ui: &AppWindow, name: &str) {
    let found = ElementHandle::find_by_accessible_label(ui, name).next();
    found.unwrap_or_else(|| panic!("nothing here is called {name}")).invoke_accessible_default_action();
    settle();
}

fn is_on(ui: &AppWindow, name: &str) -> bool {
    let reach = ui.global::<Reach>();
    let found = ElementHandle::find_by_accessible_label(ui, name).next().map(|found| found.absolute_position());
    found.is_some_and(|at| (at.x - reach.get_x()).abs() < 1.0 && (at.y - reach.get_y()).abs() < 1.0)
}

#[test]
fn whether_children_play_is_asked_once_and_changed_in_settings() {
    i_slint_backend_testing::init_no_event_loop();
    let own = format!("crumpet-games-demo-{}-{:?}", std::process::id(), std::thread::current().id());
    let config = std::env::temp_dir().join(own).join("config");
    let kept = || {
        let files = std::fs::read_dir(&config).into_iter().flatten().flatten().map(|file| file.path());
        let file = files.into_iter().find(|file| file.to_string_lossy().ends_with("family.json"));
        file.and_then(|file| Family::read(&file)).map(|family| (family.family_mode, family.family_age))
    };
    let options = |layout: &str, size| Options {
        demo: true,
        inline: true,
        page: "family".into(),
        layout: Some(layout.into()),
        size: Some(size),
        language: Some("en".into()),
        ..Options::default()
    };
    // The keyboard is on the answer, which goes: the arrows still lead somewhere.
    let ui = open(&options("desk", (390, 900))).unwrap();
    settle();
    // (The ages above it take one row or two, by how wide the system's typeface is.)
    let mut presses = 0;
    while !is_on(&ui, "Yes, switch on family mode") {
        assert!(presses < 6, "the arrows never came to the answer");
        key(&ui, Key::DownArrow);
        presses += 1;
    }
    key(&ui, Key::Return);
    assert_eq!(kept(), Some((true, None)));
    let before = ui.global::<Reach>().get_tick();
    key(&ui, Key::DownArrow);
    assert!(ui.global::<Reach>().get_tick() > before, "the arrows are lost");
    std::fs::remove_dir_all(&config).unwrap();

    // On a TV: nothing else is there to come to, and the arrows and OK are enough.
    let ui = open(&options("tv", (960, 540))).unwrap();
    settle();
    let store = ui.global::<Store>();
    assert!(store.get_welcome() == WelcomeStep::Family && store.get_ready().row_count() == 0);
    assert!(ElementHandle::find_by_accessible_label(&ui, "Library").next().is_none());
    key(&ui, Key::UpArrow);
    let mut presses = 0;
    let twelve = ElementHandle::find_by_accessible_label(&ui, "Up to 12").next().unwrap().absolute_position();
    while (ui.global::<Reach>().get_x() - twelve.x).abs() > 1.0 {
        assert!(presses < 6, "the arrows never came to the ages");
        key(&ui, if ui.global::<Reach>().get_x() > twelve.x { Key::LeftArrow } else { Key::RightArrow });
        presses += 1;
    }
    key(&ui, Key::Return);
    assert_eq!(kept(), None, "nothing is chosen before the answer");
    key(&ui, Key::DownArrow);
    let yes = ElementHandle::find_by_accessible_label(&ui, "Yes, switch on family mode").next().unwrap();
    if ui.global::<Reach>().get_x() > yes.absolute_position().x + 1.0 {
        key(&ui, Key::LeftArrow);
    }
    key(&ui, Key::Return);
    assert_eq!(kept(), Some((true, Some(12))));
    assert!(store.get_welcome() == WelcomeStep::None && store.get_family_mode() && store.get_ready().row_count() > 0);
    // The remote is on something then: OK plays the game played last.
    key(&ui, Key::Return);
    assert_eq!(store.get_notice(), "Opening Saltwick Station…");

    // Started again it is not asked again; Settings, on a phone, has it.
    let ui = open(&options("desk", (390, 3000))).unwrap();
    settle();
    let store = ui.global::<Store>();
    assert!(store.get_welcome() == WelcomeStep::None);
    store.set_android(true);
    press(&ui, "Settings");
    press(&ui, "Up to 7");
    assert_eq!((kept(), store.get_family_age()), (Some((true, Some(7))), 7));
    let mut switches = ElementHandle::find_by_accessible_label(&ui, "Family mode");
    let switch = switches.find(|found| found.accessible_role() == Some(AccessibleRole::Switch)).unwrap();
    switch.invoke_accessible_default_action();
    settle();
    assert_eq!((kept(), store.get_family_mode()), (Some((false, None)), false));
    assert!(store.get_page() == Page::Settings, "the page stays");
    // The games are still there, and so is what else can be pressed.
    store.set_android(true);
    settle();
    press(&ui, "Open Steam Link");
    assert_eq!(store.get_notice(), "Opening Steam Link…");
    press(&ui, "Get Moonlight");
    press(&ui, "Play");
    assert!(store.get_ready().row_count() > 0);
    press(&ui, "Open Steam Link");
    let _ = std::fs::remove_dir_all(config.parent().unwrap());
}
