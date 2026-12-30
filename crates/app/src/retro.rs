//! Games for older consoles that the person has as files: the folders chosen for them in
//! Settings, and starting one in RetroArch. What is in the folders, and which core plays
//! what, is Crumpet Fetch's (`crumpet_fetch::retro`).

use crate::gate::Guarded;
use crate::marks::renewed;
use crate::{i18n, App, AppWindow, Layout, RetroFolder, Store};
use crumpet_fetch::games::Copy;
use crumpet_fetch::model::{AppId, SourceKind};
use crumpet_fetch::retro::{self, retroarch, Found, Shelf};
use crumpet_fetch_install::{cores, install};
use slint::{ComponentHandle, SharedString};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

/// What the chosen folders held and which RetroArch was here when they were last read;
/// and where the person is while choosing another.
#[derive(Default)]
pub(crate) struct Retro {
    shelf: Shelf,
    program: Option<retroarch::RetroArch>,
    /// A core could not be fetched, so the person is told how RetroArch does it.
    by_hand: bool,
    /// A test's.
    #[cfg(test)]
    stand_in: Option<retroarch::RetroArch>,
    /// Empty at the start, where there is a choice of places.
    at: PathBuf,
}

/// The most folders shown of one folder: more could not be gone through with a remote.
const SHOWN: usize = 200;

pub(crate) fn is_retro(id: &AppId) -> bool {
    id.source == SourceKind::Retro
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

/// Why a game does not start as things are, and what to do about it; "" where nothing is
/// known to be in the way, or Play puts it right.
fn trouble(program: Option<&retroarch::RetroArch>, game: &Found, by_hand: bool) -> String {
    let Some(program) = program else {
        return i18n::tr("RetroArch plays this game, and it is not installed.");
    };
    match program.start(game, false) {
        Err(why) if why.fetch.is_some() && !by_hand => String::new(),
        Err(why) if why.in_retroarch => i18n::tr(&format!(
            "RetroArch has no core for {} games yet. A core is what plays the games of one console. In RetroArch, choose Load Core, then Download a Core, then “{}”.",
            why.system.name, why.get
        )),
        Err(why) => i18n::tr(&format!(
            "RetroArch has no core for {} games yet. A core is what plays the games of one console. Your system has cores as packages of its own: look for “{}”.",
            why.system.name, why.get
        )),
        Ok(start) if !start.needs.is_empty() => i18n::tr(&format!(
            "If it does not start: its core asks for files from the console itself, which only you can add. It looks for {} in {}.",
            start.needs.join(", "),
            start.folder.display()
        )),
        Ok(_) => String::new(),
    }
}

/// What came of pressing Play.
enum Answer {
    Started,
    /// A core has to go in first, and what goes in here needs the PIN. What it is called.
    Ask(String),
}

impl App {
    fn find_retroarch(&self) -> Option<retroarch::RetroArch> {
        #[cfg(test)]
        if let Some(stand_in) = self.retro.lock().unwrap().stand_in.clone() {
            return Some(stand_in);
        }
        let home = home();
        // (`config` is Crumpet's own folder in the person's.)
        let config = self.dirs.config.parent().unwrap_or(&self.dirs.config);
        retroarch::RetroArch::find(&retroarch::Places {
            home: &home,
            config,
            flatpak_roots: &self.dirs.flatpak_roots,
            flatpak: &self.dirs.flatpak,
            programs: &self.dirs.programs,
            root: Path::new("/"),
        })
    }

    /// Read the chosen folders. `true` where there is one.
    pub(crate) fn read_retro(&self) -> bool {
        let folders = self.settings.lock().unwrap().retro_folders.clone();
        let (shelf, program) = match folders.is_empty() || self.demo {
            true => Default::default(),
            false => (retro::look(&folders), self.find_retroarch()),
        };
        let mut now = self.retro.lock().unwrap();
        // (Chosen anew meanwhile: whoever reads those has the later word.)
        if self.settings.lock().unwrap().retro_folders == folders {
            (now.shelf, now.program) = (shelf, program);
        }
        !folders.is_empty()
    }

    /// The games in them, as they were last read.
    pub(crate) fn retro_copies(&self) -> Vec<Copy> {
        let now = self.retro.lock().unwrap();
        retro::copies(&now.shelf, now.program.as_ref())
    }

    fn retro_game(&self, id: &AppId) -> Option<Found> {
        let now = self.retro.lock().unwrap();
        now.shelf.games.iter().find(|game| is_retro(id) && game.path == Path::new(&id.key)).cloned()
    }

    /// What a game's page says of one of these: where its file is, and what is in the way
    /// of starting it.
    pub(crate) fn show_retro_game(&self, ui: &AppWindow) {
        let store = ui.global::<Store>();
        let id = AppId::parse(&store.get_game().id).filter(is_retro);
        store.set_game_retro(id.is_some());
        store.set_game_trouble(SharedString::new());
        let Some(id) = id else { return };
        store.set_game_about(i18n::tr(&format!("Your file: {}", id.key)).into());
        if let Some(game) = self.retro_game(&id) {
            let now = self.retro.lock().unwrap();
            store.set_game_trouble(trouble(now.program.as_ref(), &game, now.by_hand).into());
        }
    }

    /// A core may have been added since the folders were read.
    pub(crate) fn look_at_retroarch(self: &Arc<Self>) {
        if !self.demo {
            self.job(
                |app| app.find_retroarch(),
                |app, ui, program| {
                    app.retro.lock().unwrap().program = program;
                    app.show_retro_game(ui);
                    app.show_retro(ui);
                },
            );
        }
    }

    /// Start one. Where RetroArch has no core for it yet, that is fetched first.
    pub(crate) fn play_retro(self: &Arc<Self>, ui: &AppWindow, id: &AppId, name: &str) {
        if self.look_at_family("") {
            return; // (All begins anew, by what was chosen in another app.)
        }
        self.play_retro_with(ui, id, name, !self.asks_before_installs());
    }

    /// The PIN was given for the core this game needs.
    pub(crate) fn play_with_core(self: &Arc<Self>, ui: &AppWindow, id: &str) {
        let (Some(id), Some(game)) = (AppId::parse(id), self.game(id)) else { return };
        self.play_retro_with(ui, &id, game.name(), true);
    }

    fn play_retro_with(self: &Arc<Self>, ui: &AppWindow, id: &AppId, name: &str, may_fetch: bool) {
        let Some(game) = self.retro_game(id) else { return };
        let whole = ui.global::<Store>().get_layout() == Layout::Tv;
        self.say(ui, &format!("Opening {name}…"), false);
        let of = id.to_string();
        self.lasting_job(
            move |app| {
                if !game.path.is_file() {
                    return Err(i18n::tr("The file of this game is not there any more."));
                }
                let mut program = app.find_retroarch();
                let missing = program.as_ref().and_then(|program| program.start(&game, whole).err());
                if let Some(core) = missing.as_ref().and_then(|why| why.fetch.as_deref()) {
                    if !may_fetch {
                        return Ok(Answer::Ask(missing.as_ref().map(|why| why.get.clone()).unwrap_or_default()));
                    }
                    app.fetch_core(core, game.system.name)?;
                    program = app.find_retroarch();
                }
                app.retro.lock().unwrap().program = program.clone();
                let start = program.as_ref().and_then(|program| program.start(&game, whole).ok());
                let Some(start) = start else { return Err(trouble(program.as_ref(), &game, true)) };
                let app = app.clone();
                // (RetroArch writes down how long a game was played as it ends.)
                let ended = move |_: u64, ended: bool| {
                    if ended {
                        app.look();
                    }
                };
                let started = install::launch_timed_with(&start.program, &start.args, Box::new(ended));
                started.map(|_| Answer::Started).map_err(|e| i18n::tr(&format!("Couldn't open it. {e}")))
            },
            move |app, ui, answer| match answer {
                Ok(Answer::Started) => {
                    app.played(ui, &of, 0);
                    // (What was in the way before is not any more.)
                    app.show_retro_game(ui);
                }
                Ok(Answer::Ask(core)) => {
                    app.ask_pin(ui, &format!("Enter the PIN to install {core}"), Guarded::Core(of));
                }
                Err(why) => {
                    app.show_retro_game(ui);
                    app.say(ui, &why, true);
                }
            },
        );
    }

    /// Put in what plays the games of a console, away from the window.
    fn fetch_core(self: &Arc<Self>, core: &retroarch::CoreToFetch, system: &'static str) -> Result<(), String> {
        if self.installs.fetching_core.swap(true, SeqCst) {
            return Err(i18n::tr(&format!("Getting what plays {system} games…")));
        }
        self.show_latest(move |app, ui| app.say(ui, &format!("Getting what plays {system} games…"), false));
        let done = cores::fetch(self.catalog.http(), core, &mut |_, _| true);
        self.installs.fetching_core.store(false, SeqCst);
        self.latest().retro.lock().unwrap().by_hand = done.is_err();
        done.map_err(|e| crate::installing::why(&e, "RetroArch"))
    }

    /// RetroArch itself, to get a core in.
    pub(crate) fn open_retroarch(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let Some((program, args)) = self.retro.lock().unwrap().program.as_ref().map(retroarch::RetroArch::open) else {
            return;
        };
        self.say(&ui, "Opening RetroArch…", false);
        self.job(
            move |app| {
                let app = app.clone();
                let ended = move |_: u64, ended: bool| {
                    if ended {
                        app.look_at_retroarch();
                    }
                };
                install::launch_timed_with(&program, &args, Box::new(ended))
            },
            |app, ui, answer| {
                if let Err(e) = answer {
                    app.say(ui, &format!("Couldn't open it: {e}"), true);
                }
            },
        );
    }

    // ---- choosing folders ----

    pub(crate) fn show_retro(&self, ui: &AppWindow) {
        let store = ui.global::<Store>();
        let folders = self.settings.lock().unwrap().retro_folders.clone();
        let now = self.retro.lock().unwrap();
        let row = |folder: &PathBuf| RetroFolder {
            path: folder.display().to_string().into(),
            missing: now.shelf.missing.contains(folder),
        };
        store.set_retro_folders(renewed(store.get_retro_folders(), folders.iter().map(row).collect()));
        let found = if self.demo {
            crate::demo::copies(crumpet_fetch::library::now_unix()).iter().filter(|copy| is_retro(&copy.id)).count()
        } else {
            now.shelf.games.len()
        };
        store.set_retro_games(found as i32);
        store.set_retro_unknown(now.shelf.unknown.len() as i32);
        store.set_retro_too_many(now.shelf.too_many);
        store.set_retroarch(now.program.is_some() || self.demo);
    }

    /// Changed folders are read, and the library with them.
    fn change_retro(self: &Arc<Self>, change: impl FnOnce(&mut Vec<PathBuf>)) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.change(&ui, |settings| change(&mut settings.retro_folders));
        self.look();
    }

    pub(crate) fn drop_folder(self: &Arc<Self>, at: i32) {
        self.change_retro(|folders| {
            if (at as usize) < folders.len() {
                folders.remove(at as usize);
            }
        });
    }

    fn folders_at(&self, at: &Path) -> Vec<PathBuf> {
        let mut found = match (self.demo, at.as_os_str().is_empty()) {
            (true, _) => crate::demo::folders(at),
            (_, true) => retro::places(&home()),
            _ => retro::folders_in(at),
        };
        found.truncate(SHOWN);
        found
    }

    fn show_choosing(&self, ui: &AppWindow) {
        let store = ui.global::<Store>();
        let at = self.retro.lock().unwrap().at.clone();
        let start = at.as_os_str().is_empty();
        let name = |folder: &PathBuf| -> SharedString {
            // (A place at the start is said in full: a drive's name alone says little.)
            let name = folder.file_name().filter(|_| !start).map(|name| name.to_string_lossy().to_string());
            name.unwrap_or_else(|| folder.display().to_string()).into()
        };
        store.set_choosing_at(at.display().to_string().into());
        store.set_choosing_from(renewed(store.get_choosing_from(), self.folders_at(&at).iter().map(name).collect()));
    }

    fn choose_at(&self, at: PathBuf) {
        self.retro.lock().unwrap().at = at;
        if let Some(ui) = self.ui.upgrade() {
            self.show_choosing(&ui);
            ui.global::<Store>().set_finding_game(self.installs.finding.lock().unwrap().is_some());
            ui.global::<Store>().set_choosing(true);
        }
    }

    pub(crate) fn choose_folder(&self) {
        self.choose_at(PathBuf::new());
    }

    pub(crate) fn choose_into(&self, row: i32) {
        let at = self.retro.lock().unwrap().at.clone();
        if let Some(folder) = self.folders_at(&at).get(row as usize) {
            self.choose_at(folder.clone());
        }
    }

    /// Up from one of the places at the start is that start, not the rest of the system.
    pub(crate) fn choose_up(&self) {
        let at = self.retro.lock().unwrap().at.clone();
        let up = match self.folders_at(Path::new("")).contains(&at) {
            true => PathBuf::new(),
            false => at.parent().map(Path::to_path_buf).unwrap_or_default(),
        };
        self.choose_at(up);
    }

    pub(crate) fn choose_this(self: &Arc<Self>) {
        let at = self.retro.lock().unwrap().at.clone();
        if at.as_os_str().is_empty() {
            return;
        }
        if self.installs.finding.lock().unwrap().is_some() {
            return self.found_the_game(at);
        }
        self.stop_choosing();
        self.change_retro(|folders| {
            if !folders.contains(&at) {
                folders.push(at);
            }
        });
    }

    pub(crate) fn stop_choosing(&self) {
        *self.installs.finding.lock().unwrap() = None;
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Store>().set_choosing(false);
            ui.global::<Store>().set_finding_game(false);
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::tests::{pin, type_pin, with_family};
    use crate::GateStep;
    use crumpet_fetch::parental::Family;

    /// One of the person's own games, and a RetroArch from Flathub without a core.
    fn with_a_game(name: &str, family: &Family) -> (AppWindow, Arc<App>, AppId, PathBuf) {
        let (ui, app) = with_family("library", family);
        let place = std::env::temp_dir().join(format!("crumpet-games-retro-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&place);
        let games = place.join("games");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::write(games.join("Moss.nes"), b"").unwrap();
        std::fs::create_dir_all(place.join("flatpak/app/org.libretro.RetroArch")).unwrap();
        let program = retroarch::RetroArch::find(&retroarch::Places {
            home: &place,
            config: &place.join("config"),
            flatpak_roots: &[place.join("flatpak")],
            flatpak: Path::new("/nothing/flatpak"),
            programs: &[],
            root: &place,
        });
        let shelf = retro::look(&[games]);
        let id = AppId::new(SourceKind::Retro, shelf.games[0].path.display().to_string());
        *app.retro.lock().unwrap() = Retro { shelf, program: program.clone(), stand_in: program, ..Retro::default() };
        (ui, app, id, place)
    }

    #[test]
    fn what_play_fetches_asks_for_the_pin_once() {
        let (ui, app, id, place) = with_a_game("pin", &Family { pin_for_installs: true, ..pin(false) });
        let store = ui.global::<Store>();
        app.play_retro(&ui, &id, "Moss");
        app.play_retro(&ui, &id, "Moss");
        assert_eq!(store.get_gate(), GateStep::Pin, "{}", store.get_notice());
        assert!(!place.join(".var").exists(), "nothing goes in before it");
        type_pin(&store, "0420");
        assert_eq!(store.get_gate(), GateStep::None, "pressed twice, and one question");
        std::fs::remove_dir_all(place).unwrap();
    }

    #[test]
    fn where_it_cannot_be_fetched_the_person_is_told_how_retroarch_does_it() {
        let (ui, app, id, place) = with_a_game("failed", &Family::default());
        let store = ui.global::<Store>();
        let told = |by_hand: bool| {
            let game = app.retro_game(&id).unwrap();
            trouble(app.retro.lock().unwrap().program.as_ref(), &game, by_hand)
        };
        assert_eq!(told(false), "", "Play puts it right");
        // (The demonstration has no such server.)
        app.play_retro(&ui, &id, "Moss");
        assert!(store.get_notice_bad() && !store.get_notice().is_empty());
        assert!(app.retro.lock().unwrap().by_hand && told(true).contains("Load Core"));
        assert!(!app.installs.fetching_core.load(SeqCst), "and it can be tried again");
        app.installs.fetching_core.store(true, SeqCst);
        assert!(app.stays_open(&ui), "the window is not closed over it");
        app.installs.fetching_core.store(false, SeqCst);
        std::fs::remove_dir_all(place).unwrap();
    }
}
