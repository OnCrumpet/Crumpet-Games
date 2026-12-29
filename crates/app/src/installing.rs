//! Installing a game, and taking one off again. Crumpet Fetch does both, for every Crumpet
//! app alike (`crumpet_fetch_install::{carry, take_away, turns}`): what goes in before the
//! game, the store's key for as long as it is needed, the library. Here is what the person
//! presses and sees of it. Steam installs and removes its own games, and is asked to.

use crate::gate::Guarded;
use crate::{i18n, App, AppWindow, InstallWay, Store};
use crumpet_fetch::agreements::{self, Accepted, Agreement};
use crumpet_fetch::error::{Error, Result};
use crumpet_fetch::games::Game;
use crumpet_fetch::http::Http;
use crumpet_fetch::library::{now_unix, InstalledApp};
use crumpet_fetch::model::{date_from_unix, AppDetails, AppId, SourceKind};
use crumpet_fetch::platform::{LinuxFamily, Os};
use crumpet_fetch::runrecipe;
use crumpet_fetch::told::First;
use crumpet_fetch_accounts::gog_keys::Working;
use crumpet_fetch_accounts::{epic_account, store_account};
use crumpet_fetch_install::carry::{self, Carrier, LinedUp, News, Wanted};
use crumpet_fetch_install::install::{self, Action, Dirs};
use crumpet_fetch_install::os::{Host, RealHost};
use crumpet_fetch_install::take_away::{self, By, Gone};
use crumpet_fetch_install::turns::{Turn, Turns};
use crumpet_fetch_install::{first, said};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How new GOG's key is to be, of the hour it is good for.
const KEY_AGE: Duration = Duration::from_secs(5 * 60);
/// How long is waited for Steam to do what it was asked.
const LONGEST: Duration = Duration::from_secs(6 * 3600);
/// What plays the person's games for older consoles, where a device may have it from.
const RETROARCH: [&str; 6] = [
    "flathub:org.libretro.RetroArch",
    "pacman:retroarch",
    "apt:retroarch",
    "dnf:retroarch",
    "zypper:retroarch",
    "winget:Libretro.RetroArch",
];

/// A game that is to be installed, with all that goes in before it.
#[derive(Clone)]
pub(crate) struct Waiting {
    /// The copy the person chose, by its id at its store.
    id: String,
    name: String,
    all: Vec<Wanted>,
}

impl Waiting {
    #[cfg(test)]
    pub(crate) fn of(id: &str, name: &str) -> Waiting {
        Waiting { id: id.to_string(), name: name.to_string(), all: Vec::new() }
    }
}

/// How it stands with the one that is going, or that went wrong.
#[derive(Clone, Default)]
struct Now {
    id: String,
    name: String,
    status: String,
    share: f32,
    failed: bool,
    /// The system's package manager is at work, which is let finish: stopped half way, it
    /// can leave the system broken.
    locked: bool,
}

#[derive(Default)]
pub(crate) struct Installs {
    turns: Mutex<Turns<Waiting>>,
    now: Mutex<Option<Now>>,
    stop: AtomicBool,
    /// Being looked up, before it has its turn.
    asked: Mutex<HashSet<String>>,
    /// Waits for these licences to be accepted.
    agreeing: Mutex<Option<(Waiting, Vec<Agreement>)>>,
    /// Waits for the PIN, though it is no game (see [`App::bring`]).
    bringing: Mutex<Option<First>>,
    /// The PIN was given for that one.
    allowed: AtomicBool,
    /// Being taken off.
    leaving: Mutex<HashSet<String>>,
}

/// What an install borrows of this app.
struct Carrying(Arc<App>);

impl Carrier for Carrying {
    fn http(&self) -> Arc<dyn Http> {
        self.0.catalog.http()
    }
    fn host(&self) -> &dyn Host {
        &RealHost
    }
    fn dirs(&self) -> Dirs {
        self.0.dirs.clone()
    }
    fn open(&self, what: &Path) -> Result<()> {
        install::open_with_system(what)
    }
    fn installed(&self, id: &str) -> Option<InstalledApp> {
        self.0.library.lock().unwrap().0.installed(id).cloned()
    }
    fn details(&self, id: &AppId) -> Result<AppDetails> {
        self.0.catalog.details(id)
    }
    fn gog_key(&self) -> Result<Working> {
        if self.0.library.lock().unwrap().0.gog.is_none() {
            return Err(said::sign_in_to_gog());
        }
        self.0.gog_play.working(self.0.as_ref(), KEY_AGE)
    }
    fn epic_account(&self) -> Result<Arc<dyn epic_account::Kept>> {
        match self.0.library.lock().unwrap().0.epic.is_some() {
            true => Ok(Arc::new(EpicKept(self.0.clone()))),
            false => Err(said::sign_in_to_epic()),
        }
    }
    fn store_key(&self, address: &str) -> Result<store_account::Loan> {
        store_account::lend_for(self.http().as_ref(), &self.0.keeper, &[], address)
    }
    fn accepted(&self) -> Vec<String> {
        self.0.accepted_licences().into_iter().map(|done| done.agreement.key).collect()
    }
    fn going(&self) -> bool {
        !self.0.installs.stop.load(SeqCst) && !self.0.over.load(SeqCst)
    }
}

struct EpicKept(Arc<App>);
impl epic_account::Kept for EpicKept {
    fn session(&self) -> Result<Option<String>> {
        self.0.keeper.session()
    }
    fn sign_outs(&self) -> u32 {
        epic_account::Kept::sign_outs(&self.0.keeper)
    }
    fn keep(&self, session: &str, sign_outs: u32) -> Result<()> {
        self.0.keeper.keep(session, sign_outs)
    }
}

/// Is this a store a game can be installed from here?
fn installs_from(store: SourceKind) -> bool {
    matches!(store, SourceKind::Steam | SourceKind::Gog | SourceKind::Epic | SourceKind::Flathub)
}

fn way(id: &AppId) -> InstallWay {
    InstallWay { id: id.to_string().into(), store: id.source.label().into() }
}

/// The copies of a game that can be installed (`here` false) or taken off (`here` true).
fn copies(game: &Game, here: bool, os: Os) -> Vec<InstallWay> {
    let copies = game.copies.iter().filter(|copy| os != Os::Android && copy.installed == here);
    let copies = copies.filter(|copy| installs_from(copy.id.source));
    copies.map(|copy| way(&copy.id)).collect()
}

/// What to call going wrong, in a sentence or two.
fn why(e: &Error, name: &str) -> String {
    let told = e.told(name);
    match told.detail.is_empty() {
        true => said_here(&told.summary),
        false => format!("{} {}", said_here(&told.summary), said_here(&told.detail)), // (not shown)
    }
}

/// What Crumpet Fetch says of installing, in the person's language. Some of it says what
/// Crumpet Market does with an install: here it is this app that does it.
fn said_here(text: &str) -> String {
    i18n::tr(text).replace("Crumpet Market", "Crumpet Games") // (not shown)
}

fn percent(share: u8) -> String {
    i18n::tr(&format!("Downloading: {share}%"))
}

impl App {
    /// What can be done with the game whose page is open, and how far any install has got.
    pub(crate) fn show_installs(self: &Arc<Self>, ui: &AppWindow) {
        let store = ui.global::<Store>();
        let open = store.get_game().id.to_string();
        let game = self.game(&open);
        let of_page = self.of_page(ui);
        let of_page = |id: &str| of_page.iter().any(|one| one.eq_ignore_ascii_case(id));
        let turns = self.installs.turns.lock().unwrap();
        let asked = self.installs.asked.lock().unwrap();
        let going = turns.going().is_some_and(of_page) || asked.iter().any(|id| of_page(id));
        let queued = turns.waiting().any(|(id, _)| of_page(id));
        let leaving = self.installs.leaving.lock().unwrap().iter().any(|id| of_page(id));
        let ways = |here| match &game {
            Some(game) => copies(game, here, self.platform.os),
            // Flathub's are free to have: nobody owns them first.
            None => AppId::parse(&open)
                .filter(|id| !here && id.source == SourceKind::Flathub && self.platform.os == Os::Linux)
                .map(|id| vec![way(&id)])
                .unwrap_or_default(),
        };
        let (on, off) = match going || queued || leaving {
            true => Default::default(),
            false => (ways(false), ways(true)),
        };
        store.set_installs(ModelRc::new(VecModel::from(on)));
        store.set_removals(ModelRc::new(VecModel::from(off)));
        store.set_installing(going);
        store.set_queued(queued);
        store.set_leaving(leaving);
        let now = self.installs.now.lock().unwrap().clone().unwrap_or_default();
        let retroarch = |id: &str| id == RETROARCH[0];
        store.set_retroarch_coming(
            turns.going().is_some_and(retroarch)
                || asked.iter().any(|id| retroarch(id))
                || turns.waiting().any(|(id, _)| retroarch(id)),
        );
        store.set_install_here(!now.id.is_empty() && of_page(&now.id));
        store.set_install_id(now.id.into());
        store.set_install_name(now.name.into());
        store.set_install_status(now.status.into());
        store.set_install_share(now.share);
        store.set_install_failed(now.failed);
        store.set_install_locked(now.locked);
    }

    /// What an install may be called that the open page is about: any copy of its game, and
    /// what plays it, where it is a file for an older console.
    fn of_page(&self, ui: &AppWindow) -> Vec<String> {
        let store = ui.global::<Store>();
        let open = store.get_game().id.to_string();
        let retro = AppId::parse(&open).is_some_and(|id| id.source == SourceKind::Retro);
        let mut ids: Vec<String> = match self.game(&open) {
            Some(game) => crate::shelf::ids(&game).iter().map(AppId::to_string).collect(),
            None => vec![open],
        };
        ids.extend(retro.then(|| RETROARCH[0].to_string()));
        ids
    }

    /// Have this copy of a game installed, once the PIN is given where each install asks
    /// for it.
    pub(crate) fn install(self: &Arc<Self>, id: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.look_at_family("");
        match self.asks_before_installs() {
            true => self.ask_to_install(&ui, id, &self.name_of(id)),
            false => self.install_now(id),
        }
    }

    fn name_of(&self, id: &str) -> String {
        if let Some(game) = self.game(id) {
            return game.name().to_string();
        }
        // (One that is only in the stores: its page is open.)
        let open = self.ui.upgrade().map(|ui| ui.global::<Store>().get_game());
        open.filter(|game| game.id == id).map(|game| game.name.to_string()).unwrap_or_default()
    }

    pub(crate) fn install_now(self: &Arc<Self>, id: &str) {
        let (Some(ui), Some(copy)) = (self.ui.upgrade(), AppId::parse(id)) else { return };
        if copy.source == SourceKind::Steam {
            return self.ask_steam(&ui, id, &format!("steam://install/{}", copy.key));
            // (not shown)
        }
        let name = self.name_of(id);
        self.look_for(&ui, id, &name, move |app| match app.demo {
            true => Ok(LinedUp { all: Vec::new(), owed: Vec::new() }),
            false => app.line_up(&copy),
        });
    }

    /// Something the person's games need, which is no game itself: RetroArch, a maker's
    /// launcher. It is put in, not asked of the person.
    pub(crate) fn bring(self: &Arc<Self>, ui: &AppWindow, first: First) {
        let id = first.any.first().map(AppId::to_string).unwrap_or_default();
        let name = first.name.clone();
        if self.asks_before_installs() && !self.installs.allowed.swap(false, SeqCst) {
            *self.installs.bringing.lock().unwrap() = Some(first);
            return self.ask_pin(ui, &format!("Enter the PIN to install {name}"), Guarded::Bring);
        }
        self.look_for(ui, &id, &name, move |app| {
            let nothing = || LinedUp { all: Vec::new(), owed: Vec::new() };
            if app.demo {
                return Ok(nothing());
            }
            let found = app.look_up(&first).map_err(|told| said_here(&told.summary))?;
            let wanted = Wanted::of(&found.details, &found.option, &found.version, &found.name);
            app.with_what_it_needs(wanted, found.owed)
        });
    }

    /// The PIN was given for it.
    pub(crate) fn bring_now(self: &Arc<Self>, ui: &AppWindow) {
        let first = self.installs.bringing.lock().unwrap().take();
        if let Some(first) = first {
            self.installs.allowed.store(true, SeqCst);
            self.bring(ui, first);
        }
    }

    pub(crate) fn bring_retroarch(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.look_at_family("");
        let any = RETROARCH.iter().filter_map(|id| AppId::parse(id)).collect();
        self.bring(&ui, First { name: "RetroArch".to_string(), any, ..First::default() });
    }

    /// Work out what goes in, away from the window, and then have its turn or ask.
    fn look_for(
        self: &Arc<Self>,
        ui: &AppWindow,
        id: &str,
        name: &str,
        work: impl FnOnce(&Arc<App>) -> std::result::Result<LinedUp, String> + Send + 'static,
    ) {
        {
            let turns = self.installs.turns.lock().unwrap();
            if turns.is_going(id) || turns.is_waiting(id) {
                return;
            }
            if !self.installs.asked.lock().unwrap().insert(id.to_string()) {
                return;
            }
            // (Not over the one that is going.)
            if turns.going().is_none() {
                *self.installs.now.lock().unwrap() = Some(Now {
                    id: id.to_string(),
                    name: name.to_string(),
                    status: i18n::tr("Getting it ready…"),
                    ..Now::default()
                });
            }
        }
        self.show_installs(ui);
        let (asked, name) = (id.to_string(), name.to_string());
        self.job(work, move |app, ui, answer| {
            if !app.installs.asked.lock().unwrap().remove(&asked) {
                return; // (Cancelled meanwhile.)
            }
            match answer {
                Ok(LinedUp { all, owed }) => {
                    let waiting = Waiting { id: asked, name, all };
                    match owed.is_empty() {
                        true => app.has_its_turn(ui, waiting),
                        false => app.ask_to_accept(ui, waiting, &owed),
                    }
                }
                Err(why) => app.went_wrong(ui, &asked, &name, &why),
            }
        });
    }

    /// Look the game up, and what has to go in before it.
    fn line_up(self: &Arc<Self>, id: &AppId) -> std::result::Result<LinedUp, String> {
        self.catch_up();
        {
            let library = self.library.lock().unwrap();
            self.catalog.set_gog_owned(library.0.gog.as_ref().map(|gog| gog.owned.clone()).unwrap_or_default());
            self.catalog.set_epic_owned(library.0.epic.as_ref().map(|epic| epic.owned.clone()).unwrap_or_default());
        }
        let details = self.catalog.details(id).map_err(|e| why(&e, ""))?;
        let release = details.release.as_ref().and_then(|release| Some((release, release.options.first()?)));
        let Some((release, option)) = release else {
            let nothing = "There is nothing of it to install on this device.".to_string();
            return Err(said_here(&details.unavailable_reason.unwrap_or(nothing)));
        };
        let owed = first::licences(&details.summary, option, &self.accepted_licences(), &|id, name, url| {
            self.pieces_put_in(id, name, url)
        });
        let wanted = Wanted::of(&details, option, &release.version, &details.summary.name);
        self.with_what_it_needs(wanted, owed)
    }

    /// `owed` are the licences of what is wanted itself.
    fn with_what_it_needs(&self, wanted: Wanted, owed: Vec<Agreement>) -> std::result::Result<LinedUp, String> {
        let sources = self.catalog.available_sources();
        let missing = |wanted: &Wanted| {
            first::missing(&wanted.app.id, &wanted.option, &self.platform, &self.dirs, &sources, false)
        };
        carry::line_up(wanted, owed, &missing, &|first| self.look_up(first)).map_err(|told| said_here(&told.summary))
    }

    fn look_up(&self, first: &First) -> std::result::Result<first::Found, Box<crumpet_fetch::told::Told>> {
        first::look_up(first, &self.catalog, &self.accepted_licences(), &|id, name, url| {
            self.pieces_put_in(id, name, url)
        })
    }

    /// Every licence the person has accepted for an install, in whichever Crumpet app.
    fn accepted_licences(&self) -> Vec<Accepted> {
        self.library.lock().unwrap().0.accepted.clone()
    }

    fn pieces_put_in(&self, id: &AppId, name: &str, url: &str) -> Vec<String> {
        let family = self.platform.linux.as_ref().map_or(LinuxFamily::Other, |linux| linux.family);
        let here = self.library.lock().unwrap().0.installed(&id.to_string()).cloned();
        let http = self.catalog.http();
        first::pieces_put_in(http.as_ref(), &self.dirs, runrecipe::system_of(family), (id, here.as_ref()), name, url)
    }

    pub(crate) fn ask_to_accept(self: &Arc<Self>, ui: &AppWindow, waiting: Waiting, owed: &[Agreement]) {
        let named: Vec<String> = owed.iter().map(|one| format!("{}\n{}", one.name, one.url)).collect();
        *self.installs.agreeing.lock().unwrap() = Some((waiting, owed.to_vec()));
        self.ask_to_agree(ui, &named.join("\n\n"));
    }

    /// The licences were read and accepted.
    pub(crate) fn accepted(self: &Arc<Self>, ui: &AppWindow) {
        let waiting = self.installs.agreeing.lock().unwrap().take();
        if let Some((waiting, read)) = waiting {
            // (Where it cannot be written down this app knows it all the same, until it is
            // closed; they are asked again then.)
            let on = date_from_unix(now_unix() as i64);
            let _ = self.save(|library| agreements::accept(&mut library.accepted, &read, &on));
            self.has_its_turn(ui, waiting);
        }
    }

    /// Or they were not: nothing is installed.
    pub(crate) fn not_accepted(self: &Arc<Self>, ui: &AppWindow) {
        if self.installs.agreeing.lock().unwrap().take().is_some() {
            if self.installs.turns.lock().unwrap().going().is_none() {
                *self.installs.now.lock().unwrap() = None;
            }
            self.show_installs(ui);
        }
    }

    /// Begun, or behind the one that is going.
    fn has_its_turn(self: &Arc<Self>, ui: &AppWindow, waiting: Waiting) {
        let (id, name) = (waiting.id.clone(), waiting.name.clone());
        let turn = self.installs.turns.lock().unwrap().ask(&id, waiting);
        match turn {
            Turn::Now(waiting) => self.begin(ui, waiting),
            Turn::Later => {
                let before = self.installs.now.lock().unwrap().as_ref().map(|now| now.name.clone()).unwrap_or_default();
                self.say(ui, &format!("{name} is queued. It starts when {before} has finished."), false);
                self.show_installs(ui);
            }
            Turn::Asked => {}
        }
    }

    fn begin(self: &Arc<Self>, ui: &AppWindow, waiting: Waiting) {
        self.installs.stop.store(false, SeqCst);
        let Waiting { id, name, all } = waiting;
        *self.installs.now.lock().unwrap() =
            Some(Now { id: id.clone(), name: name.clone(), status: percent(0), ..Now::default() });
        if self.demo {
            // (Nothing is installed: it stands as one does that is under way.)
            self.now_is(ui, |now| (now.status, now.share) = (percent(42), 0.42));
            return;
        }
        self.show_installs(ui);
        self.job(
            move |app| app.carry_all(all),
            move |app, ui, answer| match answer {
                Ok(()) => {
                    app.say(ui, &format!("{name} is installed"), false);
                    app.next_one(ui, None);
                    // (RetroArch is no game: what waits for it is told.)
                    app.look_at_retroarch();
                    app.look();
                }
                Err(Error::Cancelled) => app.next_one(ui, None),
                Err(e) => {
                    let failed = Now { id, name: name.clone(), status: why(&e, &name), failed: true, ..Now::default() };
                    app.next_one(ui, Some(failed));
                }
            },
        );
    }

    /// Each in its turn, the game last, and into the library as it is in.
    fn carry_all(self: &Arc<Self>, all: Vec<Wanted>) -> Result<()> {
        let carrying = Carrying(self.clone());
        let mut all = VecDeque::from(all);
        let mut had = HashSet::new();
        while let Some(wanted) = all.pop_front() {
            // The system's own question about the password, and its package manager at work,
            // are not cut short.
            let action = &wanted.option.plan.action;
            let locked = matches!(action, Action::RunCommand | Action::SystemPackage | Action::Click);
            self.show(move |app, ui| app.now_is(ui, |now| now.locked = locked));
            let (app, called) = (self.clone(), wanted.name.clone());
            let tell = Rc::new(move |news: News| {
                let called = called.clone();
                app.show(move |app, ui| app.news(ui, news, &called));
            });
            let dirs = self.dirs.clone();
            match carry::carry_out(&wanted, &carrying, tell).result {
                Ok(outcome) => {
                    self.catch_up();
                    let library = self.library.lock().unwrap().0.clone();
                    carry::put_away(&wanted, &outcome, &dirs, &library, now_unix(), &|change| {
                        self.save(|library| change(library))
                    })?;
                }
                Err(e) => {
                    if matches!(e, Error::Cancelled) {
                        install::discard_unfinished(&wanted.option.plan, &wanted.option.asset, &dirs);
                        return Err(e);
                    }
                    // Something was missing after all that can be put in: that, and once more.
                    let sources = self.catalog.available_sources();
                    let found = first::missing_after_all(&e, &self.platform, &sources)
                        .filter(|first| had.insert(first.name.clone()))
                        .and_then(|first| self.look_up(&first).ok())
                        // (Its licences are to be read first: from its own page then.)
                        .filter(|found| found.owed.is_empty());
                    let Some(found) = found else { return Err(e) };
                    all.push_front(wanted);
                    all.push_front(Wanted::of(&found.details, &found.option, &found.version, &found.name));
                }
            }
        }
        Ok(())
    }

    fn news(self: &Arc<Self>, ui: &AppWindow, news: News, called: &str) {
        match news {
            News::Percent(share) => {
                self.now_is(ui, |now| (now.status, now.share) = (percent(share), f32::from(share) / 100.0))
            }
            News::Stage(stage) => {
                let mut line = said_here(&stage.line(called));
                if let Some(size) = stage.downloaded() {
                    line = format!("{line}  ·  {size}");
                }
                self.now_is(ui, |now| (now.status, now.share) = (line, stage.share()));
            }
            News::Line(_) => {}
        }
    }

    fn now_is(self: &Arc<Self>, ui: &AppWindow, change: impl FnOnce(&mut Now)) {
        if let Some(now) = self.installs.now.lock().unwrap().as_mut() {
            change(now);
        }
        self.show_installs(ui);
    }

    /// The one that was going has ended; `failed` is what is said of it.
    fn next_one(self: &Arc<Self>, ui: &AppWindow, failed: Option<Now>) {
        let next = self.installs.turns.lock().unwrap().over();
        if let (Some(failed), Some(_)) = (&failed, &next) {
            // (The next one takes its place in the corner.)
            self.say(ui, &failed.status, true);
        }
        *self.installs.now.lock().unwrap() = failed;
        match next {
            Some((_, waiting)) => self.begin(ui, waiting),
            None => self.show_installs(ui),
        }
    }

    pub(crate) fn went_wrong(self: &Arc<Self>, ui: &AppWindow, id: &str, name: &str, why: &str) {
        let failed =
            Now { id: id.to_string(), name: name.to_string(), status: why.to_string(), failed: true, ..Now::default() };
        match self.installs.turns.lock().unwrap().going().is_none() {
            true => *self.installs.now.lock().unwrap() = Some(failed),
            false => self.say(ui, why, true),
        }
        self.show_installs(ui);
    }

    /// Cancel: the one that is going, or one that waits. What it had fetched is thrown away.
    pub(crate) fn stop_install(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let ids = self.of_page(&ui);
        let looked_for = {
            let mut asked = self.installs.asked.lock().unwrap();
            ids.iter().any(|id| asked.remove(id))
        };
        let (gone, going) = {
            let mut turns = self.installs.turns.lock().unwrap();
            let gone = ids.iter().find_map(|id| turns.let_go(id));
            (gone, ids.iter().any(|id| turns.is_going(id)))
        };
        if let Some(gone) = gone {
            self.say(&ui, &format!("{} is no longer queued", gone.name), false);
        } else if looked_for {
            let mut now = self.installs.now.lock().unwrap();
            if now.as_ref().is_some_and(|now| ids.contains(&now.id)) {
                *now = None;
            }
        } else if going {
            self.installs.stop.store(true, SeqCst);
            if self.demo {
                return self.next_one(&ui, None);
            }
        }
        self.show_installs(&ui);
    }

    /// The corner was pressed: the page of the game it is about; what went wrong with
    /// something that is no game has been read then.
    pub(crate) fn corner(self: &Arc<Self>) {
        let (Some(ui), Some(now)) = (self.ui.upgrade(), self.installs.now.lock().unwrap().clone()) else { return };
        match self.game(&now.id).is_some() {
            true => self.open(&now.id),
            false => self.let_failed_go(&ui),
        }
    }

    /// What went wrong was read: it leaves the corner.
    pub(crate) fn let_failed_go(self: &Arc<Self>, ui: &AppWindow) {
        let mut now = self.installs.now.lock().unwrap();
        if now.as_ref().is_some_and(|now| now.failed) {
            *now = None;
        }
        drop(now);
        self.show_installs(ui);
    }

    /// Take this copy of a game off the device, once the PIN is given where that is asked.
    pub(crate) fn uninstall(self: &Arc<Self>, id: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.look_at_family("");
        match self.asks_before_installs() {
            true => self.ask_to_uninstall(&ui, id),
            false => self.uninstall_now(id),
        }
    }

    pub(crate) fn uninstall_now(self: &Arc<Self>, id: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.catch_up();
        let entry = self.library.lock().unwrap().0.installed(id).cloned();
        let Some(by) = take_away::by_whom(id, entry.as_ref()) else { return };
        if let By::Steam(address) = by {
            return self.ask_steam(&ui, id, &address);
        }
        let name = self.name_of(id);
        if self.demo {
            return self.say(&ui, &format!("{name} uninstalled"), false);
        }
        if !self.installs.leaving.lock().unwrap().insert(id.to_string()) {
            return;
        }
        self.show_installs(&ui);
        let (id, gone) = (id.to_string(), id.to_string());
        self.job(
            move |app| {
                let save: carry::Save = &|change| app.save(|library| change(library));
                match &by {
                    By::Flatpak { key, store, from_file } => {
                        take_away::flatpak(&id, (key, store.as_deref(), *from_file), &app.dirs, &[], save)
                    }
                    By::Files => take_away::files(&id, &app.dirs, save),
                    // (No game here came as a package of the system's.)
                    By::Steam(_) | By::Package { .. } => Ok(Gone::OutOfTheLibrary),
                }
            },
            move |app, ui, answer| {
                app.installs.leaving.lock().unwrap().remove(&gone);
                match answer {
                    Ok(Gone::Uninstalled) => app.say(ui, &format!("{name} uninstalled"), false),
                    Ok(Gone::StaysInTheGame | Gone::OutOfTheLibrary) => {
                        app.say(ui, &format!("{name} removed from your library"), false)
                    }
                    Err(e) => app.say(ui, &why(&e, &name), true),
                }
                app.show_installs(ui);
                app.look();
            },
        );
    }

    /// Steam does it, and asks the person first.
    fn ask_steam(self: &Arc<Self>, ui: &AppWindow, id: &str, address: &str) {
        let putting_in = address.starts_with("steam://install"); // (not shown)
        let asked = match self.demo {
            true => Ok(()),
            false => install::open_with_system(Path::new(address)),
        };
        match asked {
            Ok(()) => {
                let said = match putting_in {
                    true => "Steam asks where to put it, and installs it.".to_string(),
                    false => format!("Steam asks whether to uninstall {}", self.name_of(id)),
                };
                self.say(ui, &said, false);
                self.wait_for(id.to_string(), putting_in, Instant::now() + LONGEST);
            }
            Err(e) => self.say(ui, &format!("Couldn't open it: {e}"), true),
        }
    }

    /// The question stands before what waits for it.
    fn ask_to_uninstall(self: &Arc<Self>, ui: &AppWindow, id: &str) {
        let title = format!("Enter the PIN to uninstall {}", self.name_of(id));
        self.ask_pin(ui, &title, Guarded::Uninstall(id.to_string()));
    }
}
