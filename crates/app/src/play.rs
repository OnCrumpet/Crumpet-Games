//! Starting a game: through Steam, through Flatpak, or as itself for one of GOG's, with
//! its saves brought into step and its time told as Crumpet Market does.

use crate::gate::Guarded;
use crate::{i18n, App, AppWindow};
use crumpet_fetch::error::{Error, Result};
use crumpet_fetch::games::Game;
use crumpet_fetch::http::Http;
use crumpet_fetch::library::now_unix;
use crumpet_fetch::model::{AppId, SourceKind};
#[cfg(not(target_os = "android"))]
use crumpet_fetch::source::steam;
use crumpet_fetch_accounts::secrets::Keeper;
use crumpet_fetch_install::gog_play::saves::{game_through_proton, Saves};
use crumpet_fetch_install::gog_play::Player;
use crumpet_fetch_install::gog_saves::Keep;
use crumpet_fetch_install::install;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;
use std::time::{Duration, Instant};

impl Player for App {
    fn dirs(&self) -> &crumpet_fetch::dirs::Dirs {
        &self.dirs
    }
    fn http(&self) -> Arc<dyn Http> {
        self.catalog.http()
    }
    fn keeper(&self) -> &Keeper {
        &self.keeper
    }
    fn gog_user(&self) -> Option<String> {
        self.library.lock().unwrap().0.gog.as_ref().map(|account| account.user.clone())
    }
    fn owns_gog(&self, game: u64) -> bool {
        self.library.lock().unwrap().0.gog.as_ref().is_some_and(|account| account.owns_key(&game.to_string()))
    }
    fn tells_time(&self) -> bool {
        !self.said_no_in_market("leave_gog_playtime") // (not shown)
    }
    fn uses_comet(&self) -> bool {
        !self.said_no_in_market("leave_galaxy") // (not shown)
    }
}

/// Only the person knows which of the two is the one to go on with.
const SAVES_DIFFER: &str = "Your saves changed here and in GOG's cloud since they were last in step. Choose which to keep on the game's page in Crumpet Market.";

/// How often it is looked whether Steam has a game there, or has taken it off.
const EACH: Duration = Duration::from_secs(20);

impl App {
    /// Look now and then whether Steam has a game there, for its page to say so: this window
    /// may be in front all the while.
    pub(crate) fn wait_for(self: &Arc<Self>, id: String, coming: bool, until: Instant) {
        if self.demo {
            return;
        }
        let app = Arc::downgrade(self);
        slint::Timer::single_shot(EACH, move || {
            let Some(app) = app.upgrade().filter(|app| !app.over.load(SeqCst)) else { return };
            // (This copy of it: the person may have the game from another store too.)
            let copy = AppId::parse(&id);
            let stands = app.game(&id).is_some_and(|game| {
                game.copies.iter().any(|one| Some(&one.id) == copy.as_ref() && one.installed != coming)
            });
            if Instant::now() < until && stands {
                app.look_again();
                app.wait_for(id, coming, until);
            }
        });
    }

    /// What the person switched off in Crumpet Market's settings about GOG stays off
    /// here: they said no to GOG being told, not to one app telling it. (Read each time,
    /// since Market may be open and the choice changed there.)
    fn said_no_in_market(&self, choice: &str) -> bool {
        let file = self.dirs.config.join("market").join("settings.json");
        let settings = std::fs::read(file).ok().and_then(|text| serde_json::from_slice(&text).ok());
        settings.is_some_and(|all: serde_json::Value| all["settings"][choice] == true)
    }

    /// Where a game of GOG's, Epic's or Amazon's starts from, as the library has it.
    fn program_of(&self, id: &str) -> Option<PathBuf> {
        let library = self.library.lock().unwrap();
        library.0.installed(id).and_then(|entry| entry.path.clone()).map(PathBuf::from).filter(|path| path.exists())
    }

    pub(crate) fn play(self: &Arc<Self>, id: &str) {
        let (Some(ui), Some(game)) = (self.ui.upgrade(), self.game(id)) else { return };
        let name = game.name().to_string();
        if self.covers_own(&game) && !self.lets_through(&ui, true, Guarded::Play(id.to_string())) {
            return;
        }
        if self.demo {
            return self.say(&ui, &format!("Opening {name}…"), false);
        }
        self.catch_up();
        let copy = game.first().clone();
        if let Some(through) = copy.through.clone() {
            return self.play_through(&ui, &copy.id.to_string(), &name, through);
        }
        if copy.id.source == SourceKind::Retro {
            return self.play_retro(&ui, &copy.id, &name);
        }
        if copy.id.source == SourceKind::Gog {
            return self.play_gog(&ui, &game);
        }
        if matches!(copy.id.source, SourceKind::Epic | SourceKind::Amazon) {
            return self.play_here(&ui, &game);
        }
        #[cfg(not(target_os = "android"))]
        if crumpet_fetch_install::teacake::here(&self.dirs, &self.library.lock().unwrap().0)
            .iter()
            .any(|app| !app.package.is_empty() && crumpet_fetch::model::same_app(&app.id, &copy.id.to_string()))
        {
            return self.play_android(&ui, &game);
        }
        #[cfg(target_os = "android")]
        let started = crate::android::launch(&copy.id.key);
        #[cfg(not(target_os = "android"))]
        let started = match copy.id.source {
            SourceKind::Steam => match steam::run_link(&copy.id.key) {
                Some(link) => install::open_with_system(&link),
                None => return,
            },
            SourceKind::Flathub => {
                install::launch_with(&self.dirs.flatpak, &["run".to_string(), copy.id.key.clone()])
                // (not shown)
            }
            _ => return,
        };
        match started {
            Ok(()) => {
                self.say(&ui, &format!("Opening {name}…"), false);
                // How long it runs is not known here, but when it was started is.
                self.played(&ui, &copy.id.to_string(), 0);
            }
            Err(e) => self.say(&ui, &format!("Couldn't open it: {e}"), true),
        }
    }

    /// A game another program has: started as that program starts it.
    fn play_through(
        self: &Arc<Self>,
        ui: &AppWindow,
        id: &str,
        name: &str,
        through: crumpet_fetch::elsewhere::Through,
    ) {
        self.say(ui, &format!("Opening {name}…"), false);
        let (id, name) = (id.to_string(), name.to_string());
        self.job(
            move |app| {
                let library = app.library.lock().unwrap().0.clone();
                let start = crumpet_fetch::elsewhere::start(&app.other_programs(&library), &through)?;
                install::launch_through(&start)
            },
            move |app, ui, answer: Result<()>| match answer {
                Ok(()) => app.played(ui, &id, 0),
                Err(e) => {
                    let told = e.told(&name);
                    app.say(ui, &format!("{} {}", i18n::tr(&told.summary), i18n::tr(&told.detail)), true)
                    // (not shown)
                }
            },
        );
    }

    fn play_gog(self: &Arc<Self>, ui: &AppWindow, game: &Game) {
        let id = game.first().id.to_string();
        let Some(program) = self.program_of(&id) else {
            return self.say(ui, "This game is not where it was installed any more.", true);
        };
        self.say(ui, &format!("Opening {}…", game.name()), false);
        let started = id.clone();
        self.job(
            move |app| app.start_gog(&id, &program),
            move |app, ui, answer| match answer {
                Ok(()) => app.played(ui, &started, 0),
                Err(e) => app.say(ui, &format!("Couldn't open it. {e}"), true),
            },
        );
    }

    /// Its saves first, where they are newer in GOG's cloud; then Comet, for what the
    /// game records; then the game. Where GOG cannot be reached it starts all the same.
    fn start_gog(self: &Arc<Self>, id: &str, program: &Path) -> Result<()> {
        if let Some(game) = game_through_proton(self.as_ref(), id) {
            if let Ok(Some(Saves::Differ)) = self.gog_play.saves(self.as_ref(), game, Some(Keep::Ask)) {
                return Err(Error::Unsupported(i18n::tr(SAVES_DIFFER)));
            }
        }
        self.gog_play.comet_for(self.as_ref(), id, program);
        let mut playing = self.gog_play.starting(self.as_ref(), id, now_unix());
        let (app, timed) = (self.clone(), id.to_string());
        let played = move |seconds: u64, ended: bool| {
            if let Some(playing) = playing.as_mut() {
                if let Err(e) = app.gog_play.played(app.as_ref(), playing, seconds, ended) {
                    eprintln!("crumpet-games: how long a GOG game was played could not be written down: {e}");
                }
            }
            if seconds > 0 {
                let id = timed.clone();
                app.show(move |app, ui| app.played(ui, &id, seconds));
            }
            if ended {
                app.gog_play.comet_done(&timed);
                // Only sent: nothing here is replaced, in case the game is in truth
                // still writing.
                if let Some(game) = game_through_proton(app.as_ref(), &timed) {
                    if let Ok(Some(Saves::Differ)) = app.gog_play.saves(app.as_ref(), game, Some(Keep::SendOnly)) {
                        app.show(|app, ui| app.say(ui, SAVES_DIFFER, true));
                    }
                }
                if app.gog_play.time_waits(app.as_ref()) {
                    let _ = app.gog_play.tell_time(app.as_ref());
                }
            }
        };
        let started = install::launch_timed(program, Box::new(played));
        if !matches!(started, Ok(true)) {
            self.gog_play.comet_done(id);
        }
        started.map(|_| ())
    }

    /// A game of Epic's or Amazon's. Epic is asked for a one-time code first, with which the
    /// game knows who plays. Where Epic cannot be reached, or nobody is signed in, it starts
    /// all the same. (What a game of Amazon's looks for is set where it starts from.)
    /// [Not tried with a real game, only with a stand-in for Teacake.]
    fn play_here(self: &Arc<Self>, ui: &AppWindow, game: &Game) {
        let id = game.first().id.to_string();
        let Some(program) = self.program_of(&id) else {
            return self.say(ui, "This game is not where it was installed any more.", true);
        };
        // (That can take Epic a moment, and a second press would start the game twice.)
        if !self.opening.lock().unwrap().insert(id.clone()) {
            return;
        }
        self.say(ui, &format!("Opening {}…", game.name()), false);
        let started = id.clone();
        let of_epic = game.first().id.source == SourceKind::Epic;
        self.job(
            move |app| {
                let words = match of_epic {
                    true => install::epic::words_for(&app.dirs, app.keeper.as_ref(), &program),
                    false => Vec::new(),
                };
                let (app, timed) = (app.clone(), id);
                let played = move |seconds: u64, _ended: bool| {
                    if seconds > 0 {
                        let id = timed.clone();
                        app.show(move |app, ui| app.played(ui, &id, seconds));
                    }
                };
                install::launch_timed_with(&program, &words, Box::new(played)).map(|_| ())
            },
            move |app, ui, answer| {
                app.opening.lock().unwrap().remove(&started);
                match answer {
                    Ok(()) => app.played(ui, &started, 0),
                    Err(e) => app.say(ui, &format!("Couldn't open it. {e}"), true),
                }
            },
        );
    }

    /// An Android game on this Linux, which Teacake starts. Where that means starting Android
    /// first it takes up to a minute, and a second press would ask twice. (How long it is
    /// played is not known: what starts it is done once it has.)
    /// [Not tried with a real game.]
    #[cfg(not(target_os = "android"))]
    pub(crate) fn play_android(self: &Arc<Self>, ui: &AppWindow, game: &Game) {
        use crumpet_fetch_install::teacake;
        let (id, name) = (game.first().id.to_string(), game.name().to_string());
        let Some(program) = self.program_of(&id) else {
            return self.say(ui, "This game is not where it was installed any more.", true);
        };
        if !self.opening.lock().unwrap().insert(id.clone()) {
            return;
        }
        self.say(ui, &format!("Opening {name}…"), false);
        self.job(
            move |app| match teacake::start_in_droidloom(&app.dirs, &program) {
                Some(started) => started,
                None => install::launch(&program).map(|_| true),
            },
            move |app, ui, answer| {
                app.opening.lock().unwrap().remove(&id);
                match answer {
                    Ok(true) => app.played(ui, &id, 0),
                    // The person removed it inside Android: the library follows.
                    Ok(false) => {
                        if let Err(e) = app.save(|library| drop(library.remove(&id))) {
                            eprintln!("crumpet-games: a game that is gone could not be taken out of the library: {e}");
                        }
                        app.say(ui, &format!("{name} isn't in Android any more. Install it again to use it."), true);
                        app.look();
                    }
                    Err(e) => app.say(ui, &format!("Couldn't open it. {e}"), true),
                }
            },
        );
    }

    /// Written in the library Crumpet's apps share, and shown.
    pub(crate) fn played(self: &Arc<Self>, ui: &AppWindow, id: &str, seconds: u64) {
        let mut noted = false;
        let written = self.save(|library| noted = library.note_played(id, seconds, now_unix()));
        if !noted {
            // (Only what a Crumpet app installed is in the library they share.)
            self.change(ui, |settings| {
                settings.started.insert(id.to_string(), now_unix());
                if seconds > 0 {
                    *settings.timed.entry(id.to_string()).or_default() += seconds;
                }
            });
        }
        if let Err(e) = written {
            eprintln!("crumpet-games: when a game was played could not be written down: {e}");
        }
        for game in self.games.lock().unwrap().iter_mut() {
            for copy in game.copies.iter_mut().filter(|copy| copy.id.to_string().eq_ignore_ascii_case(id)) {
                copy.played += seconds;
                copy.last = now_unix();
            }
        }
        self.show_games(ui);
    }
}
