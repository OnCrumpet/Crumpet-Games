use super::*;
use crate::tests::{choose_family, pin, some_time, type_pin, with_family};
use crate::{GateStep, Layout, Page};
use crumpet_fetch::model::{Asset, InstallOption};
use crumpet_fetch::parental::Family;
use crumpet_fetch_install::carry::WithoutFuse;
use i_slint_backend_testing::ElementHandle;
use slint::Model;

pub(super) type StandIn = Arc<dyn Fn(&str) -> Result<install::Outcome> + Send + Sync>;

const FERRY: (&str, &str) = ("gog:8000006", "Hollow Ferry");
const TIN: (&str, &str) = ("epic:game14", "Tin Meridian");

/// A game as it is lined up; what installs it is the stand-in.
fn lined_up((id, name): (&str, &str)) -> Waiting {
    let app = AppId::parse(id).unwrap();
    let asset = Asset {
        name: "game.AppImage".into(),
        size: 4,
        url: "https://example.invalid/game".into(),
        digest: None,
        info: None,
        adds_source: None,
        classic: false,
    };
    let verdict = crumpet_fetch::compat::Verdict { level: crumpet_fetch::compat::Level::Native, note: None, score: 1 };
    let info = crumpet_fetch::asset::classify(&asset.name).unwrap();
    let plan = crumpet_fetch::plan::InstallPlan { action: Action::PlaceAppImage, ..install::save_only() };
    let wanted = Wanted {
        app: crumpet_fetch::model::AppSummary::new(app, name),
        option: InstallOption { asset, info, verdict, plan },
        version: "1".into(),
        name: name.into(),
        offered: None,
        accepted: Vec::new(),
        replacing: Vec::new(),
        without_fuse: WithoutFuse::Fine,
        seen: None,
    };
    Waiting { all: vec![wanted], ..Waiting::of(id, name) }
}

/// Installs by `how`, and keeps what the person was told as each began.
fn instead(
    app: &Arc<App>,
    how: impl Fn(&Arc<App>, &str) -> Result<()> + Send + Sync + 'static,
) -> Arc<Mutex<Vec<String>>> {
    let told: Arc<Mutex<Vec<String>>> = Arc::default();
    let (seen, weak) = (told.clone(), Arc::downgrade(app));
    let stand_in = move |id: &str| {
        let app = weak.upgrade().unwrap();
        let notice = app.ui.upgrade().unwrap().global::<Store>().get_notice();
        seen.lock().unwrap().push(format!("{id}: {notice}"));
        how(&app, id)?;
        let file = app.dirs.cache.join("placed");
        std::fs::create_dir_all(&app.dirs.cache).unwrap();
        std::fs::write(&file, "the game").unwrap();
        Ok(install::Outcome {
            message: String::new(),
            file: Some(file),
            store_managed: true,
            ..install::Outcome::default()
        })
    };
    *app.installs.stand_in.lock().unwrap() = Some(Arc::new(stand_in));
    told
}

/// While `first` is going, `then` is asked for.
fn asks_for(app: &Arc<App>, now: &str, first: (&str, &str), then: (&str, &str)) {
    if now == first.0 {
        app.has_its_turn(&app.ui.upgrade().unwrap(), lined_up(then));
    }
}

fn is_in_the_library(app: &App, id: &str) -> bool {
    crumpet_fetch::library::Library::open(&app.files.library).0.installed(id).is_some()
}

#[test]
fn what_went_wrong_is_said_where_the_next_one_takes_its_place() {
    let (ui, app) = with_family("library", &Family::default());
    let told = instead(&app, |app, id| {
        asks_for(app, id, FERRY, TIN);
        match id == FERRY.0 {
            true => Err(Error::Unsupported("No room.".into())),
            false => Ok(()),
        }
    });
    app.has_its_turn(&ui, lined_up(FERRY));
    let store = ui.global::<Store>();
    assert_eq!(*told.lock().unwrap(), ["gog:8000006: ", "epic:game14: No room."]);
    assert!(!is_in_the_library(&app, FERRY.0) && is_in_the_library(&app, TIN.0));
    assert_eq!((store.get_notice().as_str(), store.get_install_id().as_str()), ("Tin Meridian is installed", ""));
    // With none behind it, it stands in its place until it was read.
    app.has_its_turn(&ui, lined_up(TIN));
    instead(&app, |_, _| Err(Error::Unsupported("No room.".into())));
    app.has_its_turn(&ui, lined_up(FERRY));
    assert!(store.get_install_failed() && store.get_install_status() == "No room.");
}

#[test]
fn a_cancelled_one_is_not_put_in_the_library_and_the_next_begins() {
    let (ui, app) = with_family("library", &Family::default());
    let store = ui.global::<Store>();
    store.invoke_open(FERRY.0.into());
    let told = instead(&app, |app, id| {
        asks_for(app, id, FERRY, TIN);
        if id == FERRY.0 {
            app.stop_install();
        }
        Ok(())
    });
    app.has_its_turn(&ui, lined_up(FERRY));
    assert_eq!(told.lock().unwrap().len(), 2);
    assert!(!is_in_the_library(&app, FERRY.0) && is_in_the_library(&app, TIN.0));
    assert!(!store.get_installing() && !store.get_install_failed());
}

#[test]
fn one_that_cannot_be_written_down_is_not_said_to_be_installed() {
    let (ui, app) = with_family("library", &Family::default());
    let store = ui.global::<Store>();
    instead(&app, |app, _| {
        let file = &app.files.library;
        std::fs::remove_file(file).unwrap();
        std::fs::create_dir_all(file.join("in the way")).unwrap();
        Ok(())
    });
    app.has_its_turn(&ui, lined_up(FERRY));
    assert!(store.get_install_failed() && !store.get_install_status().is_empty());
    assert_eq!(store.get_notice(), "");
    std::fs::remove_dir_all(&app.files.library).unwrap();
}

#[test]
fn an_install_goes_on_when_family_mode_is_changed_elsewhere() {
    let (ui, app) = with_family("library", &Family::default());
    let store = ui.global::<Store>();
    let owed = [Agreement { key: "a".into(), name: "A licence".into(), url: "https://example.org/terms".into() }];
    let told = instead(&app, move |app, id| {
        asks_for(app, id, FERRY, TIN);
        if id == FERRY.0 {
            let ui = app.ui.upgrade().unwrap();
            app.ask_to_accept(&ui, Waiting::of("gog:8000001", "Another"), &owed);
            choose_family(&app.files.library, &pin(true));
            assert!(app.look_at_family(""));
            some_time();
            // All is new but this: it is told of as before, and the question is gone.
            let store = ui.global::<Store>();
            assert!(app.next.lock().unwrap().is_some() && store.get_gate() == GateStep::None);
            assert_eq!(store.get_install_name(), "Hollow Ferry");
            assert!(app.latest().stays_open(&ui), "the window is not closed over it");
            assert!(store.get_notice().starts_with("Something is still being installed."));
        }
        Ok(())
    });
    app.has_its_turn(&ui, lined_up(FERRY));
    assert_eq!(told.lock().unwrap().len(), 2, "the one behind it has its turn all the same");
    assert!(is_in_the_library(&app, FERRY.0) && is_in_the_library(&app, TIN.0));
    assert_eq!((store.get_notice().as_str(), store.get_install_id().as_str()), ("Tin Meridian is installed", ""));
    assert!(!app.latest().stays_open(&ui) && app.installs.agreeing.lock().unwrap().is_empty());
}

#[test]
fn what_is_brought_for_a_game_is_seen_on_its_page_which_then_goes_on() {
    let (ui, app) = with_family("library", &Family { pin_for_installs: true, ..pin(false) });
    let store = ui.global::<Store>();
    let steam = || First {
        name: "Steam".into(),
        any: vec![AppId::parse("flathub:com.valvesoftware.Steam").unwrap()],
        ..First::default()
    };
    store.invoke_open("steam:9000011".into());
    // Not without the PIN; and stepping back from that leaves nothing behind.
    app.bring_for(&ui, steam(), "steam:9000011");
    assert_eq!(store.get_gate(), GateStep::Pin);
    store.invoke_gate_cancel();
    assert!(app.installs.bringing.lock().unwrap().is_empty() && !store.get_installing());
    app.bring_for(&ui, steam(), "steam:9000011");
    type_pin(&store, "0420");
    assert!(store.get_installing() && store.get_install_here() && store.get_install_name() == "Steam");
    // From another page the corner leads back to it.
    store.invoke_close();
    store.invoke_corner();
    assert!(store.get_game_open() && store.get_game().id == "steam:9000011");
    // It is in: what was pressed goes on by itself.
    app.go_on_after(&ui, "flathub:com.valvesoftware.Steam");
    assert!(store.get_notice().starts_with("Steam asks where"), "{}", store.get_notice());
    assert!(app.installs.brought_for.lock().unwrap().is_empty());
    // Cancelled, it does not.
    app.installs.brought_for.lock().unwrap().push(("flathub:com.valvesoftware.Steam".into(), "steam:9000011".into()));
    store.invoke_stop_install();
    assert!(app.installs.brought_for.lock().unwrap().is_empty());
}

#[test]
fn a_question_waits_until_the_one_on_screen_is_answered() {
    let (ui, app) = with_family("library", &Family::default());
    let store = ui.global::<Store>();
    let owed =
        |name: &str| [Agreement { key: name.into(), name: name.into(), url: "https://example.org/terms".into() }];
    app.ask_to_accept(&ui, Waiting::of(FERRY.0, FERRY.1), &owed("One"));
    app.ask_to_accept(&ui, Waiting::of(TIN.0, TIN.1), &owed("Other"));
    assert!(store.get_gate_text().starts_with("One"), "{}", store.get_gate_text());
    store.invoke_gate_cancel();
    assert!(store.get_gate() == GateStep::Agree && store.get_gate_text().starts_with("Other"));
    store.invoke_gate_answer(true);
    assert!(store.get_gate() == GateStep::None && store.get_install_name() == "Tin Meridian");
    let accepted: Vec<String> = app.accepted_licences().into_iter().map(|one| one.agreement.key).collect();
    assert_eq!(accepted, ["Other"]);
}

#[test]
fn a_page_says_nothing_of_an_install_that_is_not_its_own() {
    let (ui, app) = with_family("library", &Family::default());
    let store = ui.global::<Store>();
    store.invoke_install(FERRY.0.into());
    // (Being looked up, which takes a while.)
    app.installs.asked.lock().unwrap().insert(TIN.0.into());
    store.invoke_open(TIN.0.into());
    assert!(store.get_installing() && !store.get_install_here());
    assert_eq!((store.get_page_status().as_str(), store.get_page_share()), ("Getting it ready…", 0.0));
    assert!(store.get_in_corner() && store.get_install_status() == "Downloading: 42%");
    assert_eq!(super::percent(0), "Getting it ready…", "Flatpak may be going in first, for a minute");
}

fn is_installed_from_the_store(layout: Layout, wide: f32) {
    let (ui, app) = with_family("store", &Family::default());
    let store = ui.global::<Store>();
    ui.window().set_size(slint::LogicalSize::new(wide, 800.0));
    store.set_layout(layout);
    let free = crate::demo::store("").into_iter().filter(|game| game.id.source == SourceKind::Flathub);
    let free = free.map(|game| game.id.to_string()).find(|id| app.game(id).is_none()).expect("one that is free");
    store.invoke_open(free.as_str().into());
    some_time();
    assert!(store.get_game_open() && !store.get_game_mine() && store.get_page() == Page::Store, "{layout:?}");
    let button = ElementHandle::find_by_accessible_label(&ui, "Install from Flathub").next();
    button.unwrap_or_else(|| panic!("no button: {layout:?}")).invoke_accessible_default_action();
    some_time();
    assert!(store.get_installing() && store.get_install_here() && store.get_installs().row_count() == 0);
    let cancel = ElementHandle::find_by_accessible_label(&ui, "Cancel the download").next();
    cancel.unwrap_or_else(|| panic!("no way to stop it: {layout:?}")).invoke_accessible_default_action();
    some_time();
    assert!(!store.get_installing() && store.get_installs().row_count() == 1);
}

#[test]
fn a_game_nobody_owns_first_is_installed_from_its_page_in_the_store() {
    is_installed_from_the_store(Layout::Desk, 1200.0);
}

#[test]
fn and_so_it_is_on_a_phone() {
    is_installed_from_the_store(Layout::Desk, 380.0);
}

#[test]
fn and_so_it_is_on_a_tv() {
    is_installed_from_the_store(Layout::Tv, 1200.0);
}

const MAP: (&str, &str) = ("addon:github/world-of-warcraft/lamplighters/Bigger-Map", "Bigger Map");

/// Something no Crumpet app put there is where an add-on goes.
fn in_the_way(app: &Arc<App>) -> Arc<Mutex<Vec<String>>> {
    let times = Arc::new(Mutex::new(0));
    instead(app, move |_, id| {
        let mut times = times.lock().unwrap();
        *times += 1;
        match id == MAP.0 && *times == 1 {
            true => Err(crumpet_fetch::told::Told::new("Map is already in the game, and something else put it there.")
                .detail("It can be replaced.")
                .action(crumpet_fetch::told::Action::TakeOver("Map".into()))
                .into()),
            false => Ok(()),
        }
    })
}

fn something_is_in_its_place(yes: bool) {
    let (ui, app) = with_family("library", &Family::default());
    let store = ui.global::<Store>();
    let tried = in_the_way(&app);
    app.has_its_turn(&ui, lined_up(MAP));
    assert_eq!((store.get_gate(), store.get_gate_title().as_str()), (GateStep::Replace, "Replace Map?"));
    assert!(store.get_gate_text().contains("something else put it there"));
    assert!(!store.get_install_failed() && !is_in_the_library(&app, MAP.0));
    assert_eq!(app.installs.replacing.lock().unwrap()[0].1, "Map");
    match yes {
        true => store.invoke_gate_answer(true),
        false => store.invoke_gate_cancel(),
    }
    assert_eq!((store.get_gate(), tried.lock().unwrap().len()), (GateStep::None, 1 + usize::from(yes)));
    assert_eq!(is_in_the_library(&app, MAP.0), yes);
    assert!(app.installs.replacing.lock().unwrap().is_empty());
    // (It is no word on their age.)
    assert!(!app.family().adult_confirmed);
}

#[test]
fn what_is_in_an_add_ons_place_is_replaced_with_a_yes() {
    something_is_in_its_place(true);
    // The yes goes along with it, for that one alone.
    assert_eq!(lined_up(MAP).accepting("Map".into()).accepted(), ["Map"]);
}

#[test]
fn what_is_in_an_add_ons_place_stays_without_one() {
    something_is_in_its_place(false);
}

#[test]
fn an_add_on_waits_for_the_folder_of_its_game() {
    let (ui, app) = with_family("library", &Family::default());
    let store = ui.global::<Store>();
    instead(&app, |_, _| {
        Err(crumpet_fetch::told::Told::new("World of Warcraft wasn't found on this device.")
            .action(crumpet_fetch::told::Action::FindGame)
            .into())
    });
    // Its page is not open: it failed, and nothing covers what the person is looking at.
    app.has_its_turn(&ui, lined_up(MAP));
    assert!(store.get_install_failed() && !store.get_choosing() && app.installs.finding.lock().unwrap().is_none());
    store.invoke_open(MAP.0.into());
    app.has_its_turn(&ui, lined_up(MAP));
    assert!(store.get_choosing() && store.get_finding_game() && !store.get_install_failed());
    // A folder that is not the game's is not taken for it: another can be chosen.
    store.invoke_choose_into(0);
    store.invoke_choose_this();
    assert!(store.get_choosing() && !store.get_notice().is_empty());
    assert!(app.retro.lock().unwrap().kept().folders.is_empty(), "nor for one of old games");
    store.invoke_stop_choosing();
    assert!(!store.get_choosing() && app.installs.finding.lock().unwrap().is_none());
    // Nor is it asked any more once another page is there.
    app.has_its_turn(&ui, lined_up(MAP));
    assert!(store.get_choosing());
    store.invoke_open("steam:9000015".into());
    assert!(!store.get_choosing() && app.installs.finding.lock().unwrap().is_none());
    // And folders of old games are chosen as before.
    store.invoke_choose_folder();
    assert!(store.get_choosing() && !store.get_finding_game());
}

/// Flatpak goes in with something, on a device with a PIN: it is asked for, and once it is in
/// this app reads anew what the device has, with the page still open.
#[test]
fn a_new_source_of_apps_waits_for_the_pin_and_is_there_afterwards() {
    let (ui, app) = with_family("store", &pin(false));
    let store = ui.global::<Store>();
    let told = instead(&app, |_, _| Ok(()));
    let with_flatpak = |name: &str| {
        let mut one = lined_up(("gog:8000016", name));
        one.all.insert(0, lined_up(("apt:flatpak", "Flatpak")).all.remove(0));
        one
    };
    store.invoke_open("steam:9000015".into());
    app.allowed_to(&ui, with_flatpak("One"), Vec::new());
    assert_eq!(
        (store.get_gate(), store.get_gate_title().as_str()),
        (GateStep::Pin, "Enter the PIN to install Flatpak")
    );
    app.gate_cancel();
    assert!(told.lock().unwrap().is_empty() && app.installs.sourcing.lock().unwrap().is_empty());
    app.allowed_to(&ui, with_flatpak("One"), Vec::new());
    "0420".chars().for_each(|digit| app.gate_digit(&digit.to_string()));
    // Something else is asked just then: that stays, and so does what waits for the answer.
    let licence = [Agreement { key: "Other".into(), name: "Other".into(), url: "https://example.org/terms".into() }];
    app.ask_to_accept(&ui, Waiting::of(TIN.0, TIN.1), &licence);
    some_time();
    assert!(store.get_gate() == GateStep::Agree && !app.over.load(SeqCst));
    app.gate_answer(false);
    let ids: Vec<String> = told.lock().unwrap().iter().map(|one| one.split(": ").next().unwrap().to_string()).collect();
    assert_eq!(ids, ["apt:flatpak", "gog:8000016"]);
    i_slint_backend_testing::mock_elapsed_time(Duration::from_secs(1));
    some_time();
    assert!(app.over.load(SeqCst), "what this device has is read anew");
    assert!(store.get_game_open() && store.get_game().id == "steam:9000015", "and the page stays");
    // Without one there is nothing to ask.
    let app = app.latest();
    app.allowed_to(&ui, lined_up(("gog:8000016", "One")), Vec::new());
    assert_eq!(store.get_gate(), GateStep::None);
}
