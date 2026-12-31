//! Games for older consoles and computers that the person has as files: the folders chosen for
//! them in Settings, what plays them, and starting one. What is in the folders, which program
//! plays what, and what is missing for it is Crumpet Fetch's (`crumpet_fetch::retro`); the
//! folders and choices are in one file for every Crumpet app (`retro::kept`).

use crate::choose::model;
use crate::gate::Guarded;
use crate::marks::renewed;
use crate::{i18n, App, AppWindow, Choice, Fact, Layout, RetroFolder, RetroNeed, Store, Tone};
use crumpet_fetch::library::Opened;
use crumpet_fetch::model::{AppId, SourceKind};
use crumpet_fetch::retro::facts::Facts;
use crumpet_fetch::retro::kept::Kept;
use crumpet_fetch::retro::starts::{self, Here, Missing, RETROARCH};
use crumpet_fetch::retro::{self, retroarch, Found, Shelf};
use crumpet_fetch_install::{cores, first, install};
use slint::{ComponentHandle, SharedString};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

/// What the chosen folders held and what was here to play it when they were last read; and
/// where the person is while choosing another.
#[derive(Default)]
pub(crate) struct Retro {
    shelf: Shelf,
    here: Here,
    /// The folders and choices, and what their file held when it was last read or written.
    kept: Kept,
    was: Kept,
    /// For each program that is not here, and that games in the folders need: what is missing.
    needs: Vec<(Missing, Vec<&'static str>)>,
    /// Those known to be for adults.
    adults: Vec<AppId>,
    /// How it stands with the game whose page was open last.
    page: Option<(AppId, Stands)>,
    /// How many times it was looked at how that stands: only the last one counts.
    looks: u64,
    /// The folders `shelf` is of.
    read: Vec<PathBuf>,
    /// The cores that could not be fetched, of which the person is also told how RetroArch
    /// does it.
    by_hand: Vec<String>,
    /// A test's.
    #[cfg(test)]
    stand_in: Option<Here>,
    /// Empty at the start, where there is a choice of places.
    at: PathBuf,
}

/// The word this app goes by in the file it shares with the others.
const THIS_APP: &str = "crumpet-games"; // (not shown)

/// The most folders shown of one folder: more could not be gone through with a remote.
const SHOWN: usize = 200;

pub(crate) fn is_retro(id: &AppId) -> bool {
    id.source == SourceKind::Retro
}

fn home() -> PathBuf {
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
    var("HOME").or_else(|| var("USERPROFILE")).unwrap_or_default() // (not shown)
}

/// How it stands with one of these games on this device. Texts are in English until shown.
#[derive(Debug, Clone, Default, PartialEq)]
struct Stands {
    /// Play starts it, or puts right what is in the way.
    ready: bool,
    /// What is in the way, or may be; "" where nothing is known to be.
    trouble: String,
    /// The core to choose in RetroArch's own menu, where that is what is left.
    core: Option<String>,
    /// What can be installed to put it right.
    missing: Option<Missing>,
    choices: Vec<starts::Choice>,
    /// What was chosen is for every game of the system.
    for_all: bool,
    /// The programs in its folder, where nothing says which of them starts it; and the one
    /// the person chose.
    files: Vec<String>,
    file: Option<String>,
    facts: Option<Facts>,
}

/// The core it lacks, where Crumpet can fetch it.
fn core_to_fetch(here: &Here, game: &Found) -> Option<Box<retroarch::CoreToFetch>> {
    here.retroarch.as_ref().and_then(|program| program.start(game, false).err()).and_then(|why| why.fetch)
}

impl Stands {
    /// Reads files: not on the thread that draws.
    fn of(here: &Here, kept: &Kept, game: &Found, by_hand: &[String]) -> Stands {
        let key = game.path.to_string_lossy();
        let mut stands = Stands {
            choices: here.choices(kept, game),
            for_all: !kept.programs.contains_key(key.as_ref()) && kept.programs.contains_key(game.system.key),
            file: kept.files.get(key.as_ref()).cloned(),
            ..Stands::default()
        };
        match here.start(kept, game, false) {
            Ok(start) => (stands.ready, stands.trouble) = (true, start.note),
            Err(Missing::Core { title, .. }) if !by_hand.contains(&title) && core_to_fetch(here, game).is_some() => {
                stands.ready = true;
            }
            Err(missing) => {
                // (What could not be fetched may be, the next time: Play tries again.)
                stands.ready = matches!(missing, Missing::Core { .. }) && core_to_fetch(here, game).is_some();
                stands.trouble = missing.words();
                match &missing {
                    Missing::Core { title, in_retroarch: true, .. } => stands.core = Some(title.clone()),
                    Missing::Which(files) => stands.files = files.clone(),
                    _ => {}
                }
                stands.missing = Some(missing).filter(|missing| missing.get().is_some());
            }
        }
        // (Chosen once, it can be chosen anew.)
        if stands.file.is_some() {
            let mut unchosen = kept.clone();
            unchosen.files.remove(key.as_ref());
            if let Err(Missing::Which(files)) = here.start(&unchosen, game, false) {
                stands.files = files;
            }
        }
        stands
    }

    /// What is in the way, in the person's language.
    fn words(&self) -> String {
        let trouble = i18n::tr(&self.trouble);
        match &self.core {
            Some(core) => {
                let how = format!("In RetroArch, choose Load Core, then Download a Core, then “{core}”.");
                format!("{trouble} {}", i18n::tr(&how)) // (not shown)
            }
            None => trouble,
        }
    }
}

/// For each program that is not here and that these games need: what is missing, and for which
/// systems. One game of each system is looked at.
fn needs_of(here: &Here, kept: &Kept, shelf: &Shelf) -> Vec<(Missing, Vec<&'static str>)> {
    let mut seen: Vec<&str> = Vec::new();
    let mut needs: Vec<(Missing, Vec<&'static str>)> = Vec::new();
    for game in &shelf.games {
        if seen.contains(&game.system.key) {
            continue;
        }
        seen.push(game.system.key);
        let Err(missing @ Missing::Program { .. }) = here.start(kept, game, false) else { continue };
        let Some(id) = missing.get().map(|get| get.id) else { continue };
        match needs.iter_mut().find(|(other, _)| other.get().is_some_and(|get| get.id == id)) {
            Some((_, systems)) => systems.push(game.system.name),
            None => needs.push((missing, vec![game.system.name])),
        }
    }
    needs
}

/// By what id to count how long a game is played in this program; none where the program
/// counts it.
fn id_to_time(game: &Found, program: &str) -> Option<String> {
    let id = || AppId::new(SourceKind::Retro, game.path.display().to_string()).to_string();
    (program != RETROARCH).then(id)
}

/// What came of pressing Play.
enum Answer {
    Started,
    /// A core has to go in first, and what goes in here needs the PIN. What it is called.
    Ask(String),
    /// A program that plays it goes in first.
    Bring(Missing),
}

impl Retro {
    /// The folders and choices in the file all Crumpet apps share, beside the library, with
    /// those this app kept by itself `before`; and what became of that file.
    pub(crate) fn open(library: &Path, before: &[PathBuf]) -> (Retro, Opened) {
        let file = Kept::file(library);
        let (mut kept, opened) = Kept::open(&file);
        let mut was = kept.clone();
        // (Of a damaged one the person is told that it starts empty: what they had removed since
        // does not come back either.)
        let before = if matches!(opened, Opened::SetAside(_)) { &[] } else { before };
        if (!before.is_empty() || matches!(opened, Opened::SetAside(_))) && kept.take_over(THIS_APP, before) {
            let _ = kept.save_beside(&file, &mut was);
        }
        (Retro { kept, was, ..Retro::default() }, opened)
    }

    pub(crate) fn kept(&self) -> &Kept {
        &self.kept
    }

    pub(crate) fn adults(&self) -> &[AppId] {
        &self.adults
    }
}

impl App {
    /// What this device has to play them with. Reads folders.
    fn look_for_players(&self) -> Here {
        #[cfg(test)]
        if let Some(stand_in) = self.retro.lock().unwrap().stand_in.clone() {
            return stand_in;
        }
        self.catalog.players(&self.dirs)
    }

    /// The folders and choices, with what another Crumpet app changed meanwhile, and what is
    /// here to play the games.
    pub(crate) fn own_games_go_by(&self) -> (Kept, Here) {
        let mut now = self.retro.lock().unwrap();
        if !self.demo && now.kept == now.was {
            if let (theirs, Opened::Read) = Kept::open(&Kept::file(&self.files.library)) {
                (now.kept, now.was) = (theirs.clone(), theirs);
            }
        }
        let kept = now.kept.clone();
        drop(now);
        // (Nothing is looked for that nobody has a use for.)
        let here = if kept.folders.is_empty() && !self.demo { Here::default() } else { self.look_for_players() };
        (kept, here)
    }

    /// The folders were read, by these choices.
    pub(crate) fn have_own_games(&self, shelf: Shelf, here: Here, kept: &Kept) {
        let needs = needs_of(&here, kept, &shelf);
        let id = |game: &Found| AppId::new(SourceKind::Retro, game.path.display().to_string());
        let for_adults = |game: &&Found| self.catalog.facts_of(game).is_some_and(|facts| facts.adult);
        let adults = match self.minds_adults() {
            true => shelf.games.iter().filter(for_adults).map(id).collect(),
            false => Vec::new(),
        };
        let mut now = self.retro.lock().unwrap();
        // (Chosen anew meanwhile: whoever reads those has the later word.)
        if now.kept == *kept {
            (now.shelf, now.here, now.needs, now.adults) = (shelf, here, needs, adults);
            now.read = kept.folders.clone();
        }
    }

    /// What these folders held when they were last read; none where that was others.
    pub(crate) fn held(&self, kept: &Kept) -> Option<Shelf> {
        let now = self.retro.lock().unwrap();
        (now.read == kept.folders).then(|| now.shelf.clone())
    }

    fn retro_game(&self, id: &AppId) -> Option<Found> {
        let now = self.retro.lock().unwrap();
        now.shelf.games.iter().find(|game| is_retro(id) && game.path == Path::new(&id.key)).cloned()
    }

    /// What a game's page says of one of these: where its file is, what is known of it, what
    /// plays it, and what is in the way of starting it.
    pub(crate) fn show_retro_game(&self, ui: &AppWindow) {
        let store = ui.global::<Store>();
        let id = AppId::parse(&store.get_game().id).filter(is_retro);
        store.set_game_retro(id.is_some());
        let now = self.retro.lock().unwrap();
        let page = now.page.as_ref().filter(|(of, _)| Some(of) == id.as_ref()).map(|(_, stands)| stands.clone());
        drop(now);
        // (Until it is known, Play is there, and says what is in the way.)
        let stands = page.unwrap_or_else(|| Stands { ready: true, ..Stands::default() });
        store.set_game_ready(stands.ready);
        store.set_game_trouble(stands.words().into());
        store.set_game_in_retroarch(stands.core.is_some());
        let get = stands.missing.as_ref().and_then(Missing::get);
        store.set_game_get(get.map(|get| get.name).unwrap_or_default().into());
        store.set_game_get_id(get.map(|get| get.id).unwrap_or_default().into());
        store.set_game_get_coming(get.is_some_and(|get| self.is_coming(&get.app.to_string())));
        let players = (0..).zip(&stands.choices);
        let players = players.map(|(at, one)| Choice { name: one.name.into(), at, on: one.now }).collect();
        store.set_game_players(renewed(store.get_game_players(), players));
        store.set_game_players_all(stands.for_all);
        let files = (0..).zip(&stands.files);
        let on = |file: &String| Some(file) == stands.file.as_ref();
        let files = files.map(|(at, file)| Choice { name: file.into(), at, on: on(file) }).collect();
        store.set_game_files(renewed(store.get_game_files(), files));
        let Some(id) = id else { return };
        store.set_game_about(i18n::tr(&format!("Your file: {}", id.key)).into());
        let system = self.retro_game(&id).map(|game| game.system.name).unwrap_or_default();
        store.set_game_system(system.into());
        let Some(known) = stands.facts else { return };
        let mut facts: Vec<Fact> = Vec::new();
        let mut say = |value: String, about: &str| {
            facts.push(Fact { value: value.into(), about: i18n::tr(about).into(), tone: Tone::Plain });
        };
        if known.year > 0 {
            say(known.year.to_string(), "the year it came out");
        }
        if !known.maker.is_empty() {
            say(known.maker.clone(), "made it");
        }
        store.set_game_facts(model(facts));
        store.set_game_tags(model(match known.genre {
            "" => Vec::new(),
            genre => vec![i18n::tr(genre).into()],
        }));
        let who = match known.players {
            0 => String::new(),
            1 => i18n::tr("One player"),
            most => i18n::tr(&format!("Up to {most} players")),
        };
        store.set_game_who(who.into());
    }

    /// How it stands with the game whose page is open: a program or a core may have come since
    /// the folders were read.
    pub(crate) fn look_at_players(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let id = AppId::parse(&ui.global::<Store>().get_game().id).filter(is_retro);
        let this = {
            let mut now = self.retro.lock().unwrap();
            now.looks += 1;
            now.looks
        };
        self.job(
            move |app| {
                let (kept, here) = app.own_games_go_by();
                let by_hand = app.retro.lock().unwrap().by_hand.clone();
                let page = id.and_then(|id| Some((app.retro_game(&id)?, id))).map(|(game, id)| {
                    let facts = app.catalog.facts_of(&game);
                    (id, Stands { facts, ..Stands::of(&here, &kept, &game, &by_hand) })
                });
                let shelf = app.retro.lock().unwrap().shelf.clone();
                let needs = needs_of(&here, &kept, &shelf);
                let mut now = app.retro.lock().unwrap();
                // (Another page may have been opened meanwhile, and be known already.)
                if now.looks == this && now.kept == kept {
                    (now.here, now.needs, now.page) = (here, needs, page);
                }
            },
            |app, ui, ()| {
                app.show_retro_game(ui);
                app.show_retro(ui);
                app.show_installs(ui);
            },
        );
    }

    /// What is missing for the game whose page is open, or for those in the folders, that this
    /// program puts right.
    pub(crate) fn missing_player(&self, program: &str) -> Option<Missing> {
        let now = self.retro.lock().unwrap();
        let page = now.page.as_ref().and_then(|(_, stands)| stands.missing.as_ref());
        let mut all = page.into_iter().chain(now.needs.iter().map(|(missing, _)| missing));
        all.find(|missing| missing.get().is_some_and(|get| get.id == program)).cloned()
    }

    /// What has to be installed for the game whose page this is, by its id.
    pub(crate) fn player_of_page(&self, page: &AppId) -> Option<String> {
        let now = self.retro.lock().unwrap();
        let (_, stands) = now.page.as_ref().filter(|(of, _)| of == page)?;
        Some(stands.missing.as_ref()?.get()?.app.to_string())
    }

    /// Have a program put in that plays some of these games.
    pub(crate) fn bring_player(self: &Arc<Self>, program: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        if self.look_at_family("") {
            return; // (All begins anew, by what was chosen in another app.)
        }
        let store = ui.global::<Store>();
        let open =
            if store.get_game_open() || store.get_layout() == Layout::Tv { store.get_game().id } else { "".into() };
        if let Some(first) = self.missing_player(program).as_ref().and_then(first::for_own_game) {
            let page = AppId::parse(&open).filter(is_retro).map(|id| id.to_string()).unwrap_or_default();
            self.bring_for(&ui, first, &page);
        }
    }

    // ---- what plays them ----

    /// Something was chosen: written down, and shown.
    fn change_own(self: &Arc<Self>, ui: &AppWindow, change: impl FnOnce(&mut Kept)) {
        let written = {
            let now = &mut *self.retro.lock().unwrap();
            change(&mut now.kept);
            now.kept.save_beside(&Kept::file(&self.files.library), &mut now.was)
        };
        if written.is_err() {
            self.say(ui, "Your settings could not be written down.", true);
        }
        self.show_retro(ui);
    }

    /// Change what is chosen for the game whose page is open.
    fn change_game(self: &Arc<Self>, change: impl FnOnce(&mut Kept, &Found, &Stands)) {
        let Some(ui) = self.ui.upgrade() else { return };
        let page = self.retro.lock().unwrap().page.clone();
        let open = AppId::parse(&ui.global::<Store>().get_game().id);
        let Some((id, stands)) = page.filter(|(id, _)| Some(id) == open.as_ref()) else { return };
        let Some(game) = self.retro_game(&id) else { return };
        self.change_own(&ui, |kept| change(kept, &game, &stands));
        self.look_at_players();
    }

    /// This is what plays it from now on, or every game of its system where that was chosen.
    pub(crate) fn play_in(self: &Arc<Self>, at: i32) {
        self.change_game(|kept, game, stands| {
            let Some(choice) = stands.choices.get(at as usize) else { return };
            match stands.for_all {
                true => kept.choose(game.system.key, Some(choice.id)),
                false => kept.choose(&game.path.to_string_lossy(), Some(choice.id)),
            }
        });
    }

    /// What plays it plays every game of its system from now on; or this one goes its own way,
    /// and the others stay with what was chosen for all.
    pub(crate) fn play_all_in(self: &Arc<Self>, all: bool) {
        self.change_game(|kept, game, stands| {
            let now = stands.choices.iter().find(|choice| choice.now).map(|choice| choice.id);
            let key = game.path.to_string_lossy();
            if all {
                kept.choose(game.system.key, now);
            }
            kept.choose(&key, now.filter(|_| !all));
        });
    }

    /// Which of the programs in its folder starts it.
    pub(crate) fn start_with(self: &Arc<Self>, at: i32) {
        self.change_game(|kept, game, stands| {
            if let Some(file) = stands.files.get(at as usize) {
                kept.files.insert(game.path.to_string_lossy().into_owned(), file.clone());
            }
        });
    }

    /// Start one. Where RetroArch has no core for it yet, that is fetched first, and where
    /// nothing here plays it, what does goes in.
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
                if !game.path.exists() {
                    return Err(i18n::tr("The file of this game is not there any more."));
                }
                let (kept, mut here) = app.own_games_go_by();
                let mut start = here.start(&kept, &game, whole);
                if let Err(Missing::Core { title, .. }) = &start {
                    if let Some(core) = core_to_fetch(&here, &game) {
                        if !may_fetch {
                            return Ok(Answer::Ask(title.clone()));
                        }
                        app.fetch_core(&core, title, game.system.name)?;
                        here = app.look_for_players();
                        start = here.start(&kept, &game, whole);
                    }
                }
                app.latest().retro.lock().unwrap().here = here;
                let start = match start {
                    Ok(start) => start,
                    Err(missing) if missing.get().is_some() => return Ok(Answer::Bring(missing)),
                    Err(missing) => return Err(i18n::tr(&missing.words())),
                };
                // (RetroArch writes down how long a game was played as it ends. Of the others
                // it is counted here.)
                let (app, timed) = (app.clone(), id_to_time(&game, start.id));
                let ended = move |seconds: u64, ended: bool| {
                    if let Some(id) = timed.clone().filter(|_| seconds > 0) {
                        app.show_latest(move |app, ui| app.played(ui, &id, seconds));
                    }
                    if ended {
                        app.latest().look();
                    }
                };
                let started = install::launch_timed_with(&start.program, &start.args, Box::new(ended));
                started.map(|_| Answer::Started).map_err(|e| i18n::tr(&format!("Couldn't open it. {e}")))
            },
            move |app, ui, answer| match answer {
                Ok(Answer::Started) => {
                    app.played(ui, &of, 0);
                    // (What was in the way before is not any more.)
                    app.look_at_players();
                }
                Ok(Answer::Ask(core)) => {
                    app.ask_pin(ui, &format!("Enter the PIN to install {core}"), Guarded::Core(of));
                }
                Ok(Answer::Bring(missing)) => {
                    let Some(first) = first::for_own_game(&missing) else { return };
                    let (player, name) = (first.any.first().map(AppId::to_string), first.name.clone());
                    app.bring_for(ui, first, &of);
                    // (Not while the PIN is asked for.)
                    if player.is_some_and(|player| app.is_coming(&player)) {
                        app.say(ui, &format!("Getting {name}, which plays this game…"), false);
                    }
                    app.look_at_players();
                }
                Err(why) => {
                    app.look_at_players();
                    app.say(ui, &why, true);
                }
            },
        );
    }

    /// Put in what plays the games of a console, away from the window.
    fn fetch_core(
        self: &Arc<Self>,
        core: &retroarch::CoreToFetch,
        title: &str,
        system: &'static str,
    ) -> Result<(), String> {
        if self.installs.fetching_core.swap(true, SeqCst) {
            return Err(i18n::tr(&format!("Getting what plays {system} games…")));
        }
        self.show_latest(move |app, ui| app.say(ui, &format!("Getting what plays {system} games…"), false));
        let done = cores::fetch(self.catalog.http(), &self.files.library, core, &mut |_, _| true);
        self.installs.fetching_core.store(false, SeqCst);
        let latest = self.latest();
        let by_hand = &mut latest.retro.lock().unwrap().by_hand;
        by_hand.retain(|one| one != title);
        if done.is_err() {
            by_hand.push(title.to_string());
        }
        done.map(|_| ()).map_err(|e| crate::installing::why(&e, "RetroArch"))
    }

    /// The cores here that play these games. Reads folders: not on the thread that draws.
    pub(crate) fn cores_here(&self) -> Vec<retroarch::CoreHere> {
        let now = self.retro.lock().unwrap();
        let (retroarch, games) = (now.here.retroarch.clone(), now.shelf.games.clone());
        drop(now);
        retroarch.map(|retroarch| retroarch.cores_of(&games)).unwrap_or_default()
    }

    /// RetroArch itself, to get a core in.
    pub(crate) fn open_retroarch(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let Some((program, args)) = self.retro.lock().unwrap().here.retroarch.as_ref().map(retroarch::RetroArch::open)
        else {
            return;
        };
        self.say(&ui, "Opening RetroArch…", false);
        self.job(
            move |app| {
                let app = app.clone();
                let ended = move |_: u64, ended: bool| {
                    if ended {
                        app.show_latest(|app, _| app.look_at_players());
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
        let now = self.retro.lock().unwrap();
        let folder = |folder: &PathBuf| RetroFolder {
            path: folder.display().to_string().into(),
            missing: now.shelf.missing.contains(folder),
        };
        let folders: Vec<RetroFolder> = now.kept.folders.iter().map(folder).collect();
        let needs: Vec<(starts::Get, String)> = now
            .needs
            .iter()
            .filter_map(|(missing, systems)| Some((missing.get()?.clone(), systems.join(", "))))
            .collect();
        let players = now.here.emulators.iter().map(|one| one.emulator.name);
        let players: Vec<&str> = now.here.retroarch.iter().map(|_| "RetroArch").chain(players).collect(); // (not shown)
        store.set_retro_players(players.join(", ").into());
        store.set_retro_games(now.shelf.games.len() as i32);
        store.set_retro_unknown(now.shelf.unknown.len() as i32);
        store.set_retro_too_many(now.shelf.too_many);
        drop(now);
        store.set_retro_folders(renewed(store.get_retro_folders(), folders));
        let need = |(get, systems): (starts::Get, String)| RetroNeed {
            id: get.id.into(),
            name: get.name.into(),
            systems: systems.into(),
            coming: self.is_coming(&get.app.to_string()),
        };
        store.set_retro_needs(renewed(store.get_retro_needs(), needs.into_iter().map(need).collect()));
        // (Switched off, in whichever Crumpet app, none are shown, whatever is chosen here.)
        store.set_retro_off(self.catalog.disabled.contains(&SourceKind::Retro));
    }

    /// Changed folders are read, and the library with them.
    fn change_folders(self: &Arc<Self>, change: impl FnOnce(&mut Kept)) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.change_own(&ui, change);
        self.look();
    }

    /// (By its path: another Crumpet app may have changed the list since it was shown.)
    pub(crate) fn drop_folder(self: &Arc<Self>, folder: &str) {
        self.change_folders(|kept| {
            kept.remove(Path::new(folder));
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
        self.change_folders(|kept| {
            kept.add(&at);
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
    use slint::Model;

    /// Some of the person's own games in a folder that is chosen, and what is in `flatpaks` to
    /// play them.
    fn with_games(name: &str, family: &Family, games: &[&str], flatpaks: &[&str]) -> (AppWindow, Arc<App>, PathBuf) {
        let (ui, app) = with_family("library", family);
        let place = std::env::temp_dir().join(format!("crumpet-games-retro-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&place);
        for game in games {
            let game = place.join("games").join(game);
            std::fs::create_dir_all(game.parent().unwrap()).unwrap();
            std::fs::write(game, b"").unwrap();
        }
        for id in flatpaks {
            std::fs::create_dir_all(place.join("flatpak/app").join(id)).unwrap();
        }
        let here = Here::find(&retro::emulators::Places {
            usual: retroarch::Places {
                home: &place,
                config: &place.join("config"),
                flatpak_roots: &[place.join("flatpak")],
                flatpak: Path::new("/nothing/flatpak"),
                programs: &[],
                root: &place,
            },
            apps: &[],
        });
        let kept = {
            let mut now = app.retro.lock().unwrap();
            now.kept.add(&place.join("games"));
            now.stand_in = Some(here.clone());
            now.kept.clone()
        };
        app.have_own_games(retro::look_at_all(&kept.folders), here, &kept);
        (ui, app, place)
    }

    fn id_of(app: &App, name: &str) -> AppId {
        let now = app.retro.lock().unwrap();
        let game = now.shelf.games.iter().find(|game| game.name == name).unwrap();
        AppId::new(SourceKind::Retro, game.path.display().to_string())
    }

    /// Its page, as far as this file fills it.
    fn open(ui: &AppWindow, app: &Arc<App>, id: &AppId) {
        let store = ui.global::<Store>();
        store.set_game(crate::GameCard { id: id.to_string().into(), installed: true, ..Default::default() });
        store.set_game_open(true);
        app.look_at_players();
    }

    const RETROARCH_HERE: &str = "org.libretro.RetroArch";

    #[test]
    fn what_play_fetches_asks_for_the_pin_once() {
        let family = Family { pin_for_installs: true, ..pin(false) };
        let (ui, app, place) = with_games("pin", &family, &["Moss.nes"], &[RETROARCH_HERE]);
        let (store, id) = (ui.global::<Store>(), id_of(&app, "Moss"));
        app.play_retro(&ui, &id, "Moss");
        app.play_retro(&ui, &id, "Moss");
        assert_eq!(store.get_gate(), GateStep::Pin, "{}", store.get_notice());
        assert!(!place.join(".var").exists(), "nothing goes in before it");
        type_pin(&store, "0420");
        assert_eq!(store.get_gate(), GateStep::None, "pressed twice, and one question");
        std::fs::remove_dir_all(place).unwrap();
    }

    #[test]
    fn where_a_core_cannot_be_fetched_the_person_is_told_and_offered_another_program() {
        let (ui, app, place) = with_games("failed", &Family::default(), &["Moss.nes", "Fern.gba"], &[RETROARCH_HERE]);
        let (store, id) = (ui.global::<Store>(), id_of(&app, "Moss"));
        open(&ui, &app, &id);
        assert!(store.get_game_ready() && store.get_game_trouble().is_empty(), "Play puts it right");
        // (The demonstration has no such server.)
        app.play_retro(&ui, &id, "Moss");
        assert!(store.get_notice_bad() && !store.get_notice().is_empty());
        assert!(store.get_game_ready() && store.get_game_in_retroarch(), "Play tries again");
        assert!(store.get_game_trouble().contains("Load Core"), "{}", store.get_game_trouble());
        assert!(!store.get_game_get().is_empty() && store.get_game_get() != "RetroArch");
        assert!(!app.installs.fetching_core.load(SeqCst), "and it can be tried again");
        open(&ui, &app, &id_of(&app, "Fern"));
        assert!(
            !store.get_game_in_retroarch() && store.get_game_trouble().is_empty(),
            "nothing is said of another core"
        );
        app.installs.fetching_core.store(true, SeqCst);
        assert!(app.stays_open(&ui), "the window is not closed over it");
        app.installs.fetching_core.store(false, SeqCst);
        std::fs::remove_dir_all(place).unwrap();
    }

    #[test]
    fn what_is_missing_goes_in_when_play_or_its_button_is_pressed() {
        let games = ["gc/Harbour.rvz", "wii/Lantern.wbfs", "ps2/Cog.iso"];
        let (ui, app, place) = with_games("missing", &Family::default(), &games, &["net.pcsx2.PCSX2"]);
        let store = ui.global::<Store>();
        app.show_retro(&ui);
        // One program for two consoles is one thing to install, and one that is here is none.
        let needs: Vec<_> = store.get_retro_needs().iter().map(|need| (need.name, need.systems)).collect();
        assert_eq!(needs, [("Dolphin".into(), "GameCube, Wii".into())]);
        assert_eq!(store.get_retro_players(), "PCSX2");
        let id = id_of(&app, "Harbour");
        open(&ui, &app, &id);
        assert!(!store.get_game_ready() && store.get_game_get() == "Dolphin");
        assert!(store.get_game_trouble().contains("Dolphin plays GameCube games"), "{}", store.get_game_trouble());
        // (Pressed on a card of the library, where nothing says so before.)
        app.play_retro(&ui, &id, "Harbour");
        assert!(store.get_notice().contains("Dolphin") && !store.get_notice_bad(), "{}", store.get_notice());
        assert_eq!((store.get_install_name().as_str(), store.get_game_get_coming()), ("Dolphin", true));
        assert!(store.get_install_here() && store.get_retro_needs().row_data(0).unwrap().coming);
        std::fs::remove_dir_all(place).unwrap();
    }

    #[test]
    fn what_plays_a_game_is_chosen_for_it_or_for_its_console_and_every_app_knows() {
        let games = ["gba/Moss.gba", "gba/Fern.gba"];
        let (ui, app, place) =
            with_games("choose", &Family::default(), &games, &["io.mgba.mGBA", "dev.ares.ares", RETROARCH_HERE]);
        let store = ui.global::<Store>();
        let (moss, fern) = (id_of(&app, "Moss"), id_of(&app, "Fern"));
        let chosen = || {
            let all: Vec<Choice> = store.get_game_players().iter().collect();
            all.iter().find(|one| one.on).map(|one| one.name.to_string()).unwrap_or_default()
        };
        let at = |name: &str| store.get_game_players().iter().find(|one| one.name == name).unwrap().at;
        open(&ui, &app, &moss);
        assert_eq!(chosen(), "mGBA");
        store.invoke_play_in(at("ares"));
        assert_eq!(chosen(), "ares");
        open(&ui, &app, &fern);
        assert_eq!(chosen(), "mGBA", "only of the one");
        open(&ui, &app, &moss);
        store.invoke_play_all_in(true);
        assert!(store.get_game_players_all());
        open(&ui, &app, &fern);
        assert_eq!((chosen().as_str(), store.get_game_players_all()), ("ares", true));
        let (kept, _) = Kept::open(&Kept::file(&app.files.library));
        assert_eq!(kept.programs, [("gba".to_string(), "ares".to_string())].into());
        // One of them goes its own way, and the others stay.
        store.invoke_play_all_in(false);
        assert!(!store.get_game_players_all());
        store.invoke_play_in(at("mGBA"));
        assert_eq!(chosen(), "mGBA");
        open(&ui, &app, &moss);
        assert_eq!((chosen().as_str(), store.get_game_players_all()), ("ares", true));
        std::fs::remove_dir_all(place).unwrap();
    }

    #[test]
    fn of_several_programs_in_a_folder_the_person_says_which_and_may_say_another() {
        let games = ["dos/Cellar/ONE.EXE", "dos/Cellar/TWO.EXE"];
        let (ui, app, place) = with_games("files", &Family::default(), &games, &["io.github.dosbox-staging"]);
        let store = ui.global::<Store>();
        open(&ui, &app, &id_of(&app, "Cellar"));
        assert!(!store.get_game_ready() && store.get_game_files().row_count() == 2);
        let on = || store.get_game_files().iter().find(|file| file.on).map(|file| file.name.to_string());
        for at in [1, 0] {
            store.invoke_start_with(at);
            assert_eq!(on(), store.get_game_files().row_data(at as usize).map(|file| file.name.to_string()));
            assert!(store.get_game_ready(), "{}", store.get_game_trouble());
        }
        std::fs::remove_dir_all(place).unwrap();
    }

    #[test]
    fn folders_an_earlier_version_kept_are_taken_over_once_and_shared() {
        let place = std::env::temp_dir().join(format!("crumpet-games-retro-taken-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&place);
        std::fs::create_dir_all(&place).unwrap();
        let (library, before) = (place.join("library.json"), [PathBuf::from("/games/old")]);
        assert_eq!(Retro::open(&library, &before).0.kept.folders, before);
        let (mut kept, opened) = Kept::open(&Kept::file(&library));
        assert_eq!((opened, kept.folders.as_slice()), (Opened::Read, before.as_slice()));
        // Another app lets it go: it does not come back.
        let mut was = kept.clone();
        kept.remove(&before[0]);
        kept.save_beside(&Kept::file(&library), &mut was).unwrap();
        assert!(Retro::open(&library, &before).0.kept.folders.is_empty());
        // Nor with a damaged list, of which the person is told that it starts empty.
        std::fs::write(Kept::file(&library), "{ damaged").unwrap();
        let (retro, opened) = Retro::open(&library, &before);
        assert!(matches!(opened, Opened::SetAside(_)) && retro.kept.folders.is_empty());
        assert!(Retro::open(&library, &before).0.kept.folders.is_empty(), "nor the time after");
        std::fs::remove_dir_all(place).unwrap();
    }

    #[test]
    fn how_long_is_counted_here_for_what_does_not_count_it_and_is_there_the_next_time() {
        let (ui, app, place) = with_games("time", &Family::default(), &["Moss.gba"], &[]);
        let id = id_of(&app, "Moss");
        let game = app.retro_game(&id).unwrap();
        assert_eq!(id_to_time(&game, RETROARCH), None, "RetroArch writes it down");
        let timed = id_to_time(&game, "mgba").unwrap();
        app.played(&ui, &timed, 90);
        app.played(&ui, &timed, 60);
        let settings = app.settings.lock().unwrap().clone();
        let mut copies = [crumpet_fetch::games::Copy::new(SourceKind::Retro, id.key.clone(), "Moss")];
        crate::shelf::recall(&mut copies, &settings.started, &settings.timed);
        assert_eq!(copies[0].played, 150);
        std::fs::remove_dir_all(place).unwrap();
    }
}
