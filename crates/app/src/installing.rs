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
use crumpet_fetch::platform::{LinuxFamily, Os, Platform};
use crumpet_fetch::runrecipe;
use crumpet_fetch::told::First;
use crumpet_fetch_accounts::gog_keys::Working;
use crumpet_fetch_accounts::{epic_account, store_account};
use crumpet_fetch_install::carry::{self, Carried, Carrier, LinedUp, News, Wanted};
use crumpet_fetch_install::install::{self, Action, Dirs};
use crumpet_fetch_install::os::{Host, RealHost};
use crumpet_fetch_install::take_away::{self, By, Gone};
use crumpet_fetch_install::turns::{Turn, Turns};
use crumpet_fetch_install::{community, first, needs, said};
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
/// A game that is to be installed, with all that goes in before it.
#[derive(Clone)]
pub(crate) struct Waiting {
    /// The copy the person chose, by its id at its store.
    pub(crate) id: String,
    name: String,
    all: Vec<Wanted>,
}

/// The new source of apps among these, by its name: Flatpak, snapd.
fn source_of(all: &[Wanted]) -> Option<&'static str> {
    all.iter().find_map(|one| needs::brings_a_source(&one.app.id)).map(first::name_of)
}

impl Waiting {
    fn source(&self) -> Option<&'static str> {
        source_of(&self.all)
    }

    #[cfg(test)]
    pub(crate) fn of(id: &str, name: &str) -> Waiting {
        Waiting { id: id.to_string(), name: name.to_string(), all: Vec::new() }
    }

    #[cfg(test)]
    pub(crate) fn accepted(&self) -> Vec<String> {
        self.all.last().map(|wanted| wanted.accepted.clone()).unwrap_or_default()
    }

    /// The same, with a yes to replace what is in its place.
    pub(crate) fn accepting(mut self, there: String) -> Waiting {
        if let Some(wanted) = self.all.last_mut() {
            wanted.accepted = vec![there];
        }
        self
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
    /// What plays the games of a console is on its way (`retro.rs`).
    pub(crate) fetching_core: AtomicBool,
    /// Newer versions of that are (`cores.rs`).
    pub(crate) renewing_cores: AtomicBool,
    /// Being looked up, before it has its turn.
    asked: Mutex<HashSet<String>>,
    /// Each waits for these licences to be accepted, in the order they are asked about.
    agreeing: Mutex<VecDeque<(Waiting, Vec<Agreement>)>>,
    /// Each waits for the PIN, as a new source of apps comes with it.
    sourcing: Mutex<VecDeque<(Waiting, Vec<Agreement>)>>,
    /// An add-on that waits for a yes to replace what is in its place, with what that is.
    pub(crate) replacing: Mutex<VecDeque<(Waiting, String)>>,
    /// One that waits for the folder of its game to be chosen.
    pub(crate) finding: Mutex<Option<Waiting>>,
    /// Waits for the PIN, though it is no game (see [`App::bring_for`]), and for which page.
    bringing: Mutex<VecDeque<(First, String)>>,
    /// What is brought for a page that is not its own, by the ids of both. That page shows how
    /// far it is, and what was pressed there goes on once it is in.
    brought_for: Mutex<Vec<(String, String)>>,
    /// The PIN was given for that one.
    allowed: AtomicBool,
    /// Being taken off.
    leaving: Mutex<HashSet<String>>,
    /// In place of installing anything, for the tests.
    #[cfg(test)]
    stand_in: Mutex<Option<tests::StandIn>>,
}

impl Installs {
    /// The questions on screen are gone, unanswered: what waited for them is let go of. (What
    /// is going, or has its turn, was allowed before.)
    pub(crate) fn nobody_answers(&self) {
        let mut gone: Vec<String> = Vec::new();
        gone.extend(self.agreeing.lock().unwrap().drain(..).map(|(waiting, _)| waiting.id));
        gone.extend(self.sourcing.lock().unwrap().drain(..).map(|(waiting, _)| waiting.id));
        self.bringing.lock().unwrap().clear();
        self.replacing.lock().unwrap().clear();
        *self.finding.lock().unwrap() = None;
        let mut now = self.now.lock().unwrap();
        if now.as_ref().is_some_and(|now| gone.contains(&now.id)) {
            *now = None;
        }
    }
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
        !self.0.installs.stop.load(SeqCst)
    }
    fn instead(&self, wanted: &Wanted, progress: &mut carry::Progress) -> Option<Result<install::Outcome>> {
        // (Not held while it is at work, which may look here again.)
        #[cfg(test)]
        let stand_in = self.0.installs.stand_in.lock().unwrap().clone();
        #[cfg(test)]
        if let Some(stand_in) = stand_in {
            let done = stand_in(&wanted.id());
            return Some(if progress(1, Some(2)) { done } else { Err(Error::Cancelled) });
        }
        // (An add-on goes among the files of its game.)
        community::instead(&self.0.catalog, &self.0.dirs, &self.0.platform, wanted, &mut |done, total| {
            progress(done, total)
        })
    }
}

struct EpicKept(Arc<App>);
impl epic_account::Kept for EpicKept {
    fn session(&self) -> Result<Option<String>> {
        self.0.keeper.session()
    }
    fn sign_outs(&self) -> u32 {
        epic_account::Kept::sign_outs(self.0.keeper.as_ref())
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
    // (What another program put there is that program's to take off.)
    let copies = copies.filter(|copy| installs_from(copy.id.source) && copy.through.is_none());
    copies.map(|copy| way(&copy.id)).collect()
}

/// What to call going wrong, in a sentence or two.
pub(crate) fn why(e: &Error, name: &str) -> String {
    let told = e.told(name);
    if told.action == crumpet_fetch::told::Action::UpdateSystem {
        return i18n::tr(UPDATES_FIRST);
    }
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

/// (Crumpet Fetch's own words say that the app updates the system. This one does not.)
const UPDATES_FIRST: &str = "Updates are waiting for your system, and they have to go in before anything new does. Update everything in Crumpet Market or the way you usually do, then try again.";

/// (Nothing is down yet while what it needs goes in first, such as Flatpak on a new system.)
fn percent(share: u8) -> String {
    match share {
        0 => i18n::tr("Getting it ready…"),
        _ => i18n::tr(&format!("Downloading: {share}%")),
    }
}

impl App {
    /// What can be done with the game whose page is open, and how far any install has got.
    pub(crate) fn show_installs(self: &Arc<Self>, ui: &AppWindow) {
        let store = ui.global::<Store>();
        let open = store.get_game().id.to_string();
        let game = self.game(&open);
        // (An add-on is put into its game from its own page, and nobody owns one first.)
        let add_on = AppId::parse(&open).filter(|id| community::is_one(id) && self.platform.os != Os::Android);
        let add_on =
            add_on.map(|id| (self.has_add_on(&id), InstallWay { id: open.as_str().into(), ..Default::default() }));
        let of_page = self.of_page(ui);
        let of_page = |id: &str| of_page.iter().any(|one| one.eq_ignore_ascii_case(id));
        let turns = self.installs.turns.lock().unwrap();
        let asked = self.installs.asked.lock().unwrap();
        let going = turns.going().is_some_and(of_page) || asked.iter().any(|id| of_page(id));
        let queued = turns.waiting().any(|(id, _)| of_page(id));
        let leaving = self.installs.leaving.lock().unwrap().iter().any(|id| of_page(id));
        let ways = |here| match &game {
            _ if add_on.is_some() => add_on.iter().filter(|(is, _)| *is == here).map(|(_, way)| way.clone()).collect(),
            Some(game) => copies(game, here, self.platform.os),
            // Flathub's are free to have: nobody owns them first.
            None if here || self.platform.os != Os::Linux => Vec::new(),
            None => AppId::parse(&open)
                .into_iter()
                .flat_map(|id| std::iter::once(id.clone()).chain(self.also_at(&id)))
                .filter(|id| id.source == SourceKind::Flathub)
                .map(|id| way(&id))
                .collect(),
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
        drop((turns, asked));
        let now_here = !now.id.is_empty() && of_page(&now.id);
        store.set_install_here(now_here);
        // (Another may be going while this one is looked up.)
        store.set_page_status(if now_here { now.status.clone() } else { i18n::tr("Getting it ready…") }.into());
        store.set_page_share(if now_here { now.share } else { 0.0 });
        store.set_install_id(now.id.into());
        store.set_install_name(now.name.into());
        store.set_install_status(now.status.into());
        store.set_install_share(now.share);
        store.set_install_failed(now.failed);
        store.set_install_locked(now.locked);
        // (What plays the person's own games, from their page or from Settings.)
        store.set_game_get_coming(
            AppId::parse(&open)
                .is_some_and(|id| self.player_of_page(&id).is_some_and(|player| self.is_coming(&player))),
        );
        self.show_retro(ui);
    }

    /// Is this being looked up, or on its way, or behind something that is?
    pub(crate) fn is_coming(&self, id: &str) -> bool {
        let turns = self.installs.turns.lock().unwrap();
        turns.is_going(id) || turns.is_waiting(id) || self.installs.asked.lock().unwrap().contains(id)
    }

    /// What an install may be called that the open page is about: any copy of its game, and
    /// what plays it, where it is a file for an older console.
    fn of_page(&self, ui: &AppWindow) -> Vec<String> {
        let store = ui.global::<Store>();
        let open = store.get_game().id.to_string();
        let player = AppId::parse(&open).and_then(|id| self.player_of_page(&id));
        let mut ids: Vec<String> = match self.game(&open) {
            Some(game) => crate::shelf::ids(&game).iter().map(AppId::to_string).collect(),
            None => match AppId::parse(&open) {
                Some(id) => std::iter::once(id.clone()).chain(self.also_at(&id)).map(|id| id.to_string()).collect(),
                None => vec![open],
            },
        };
        ids.extend(player);
        let brought = self.installs.brought_for.lock().unwrap();
        let brought = brought.iter().filter(|(_, page)| ids.contains(page)).map(|(id, _)| id.clone());
        let brought: Vec<String> = brought.collect();
        ids.extend(brought);
        ids
    }

    /// Would closing the window cut something off? Then it is said, and the window stays.
    #[cfg(any(test, not(target_os = "android")))]
    pub(crate) fn stays_open(self: &Arc<Self>, ui: &AppWindow) -> bool {
        let going = self.installs.turns.lock().unwrap().going().is_some();
        let cores = [&self.installs.fetching_core, &self.installs.renewing_cores];
        let going = going || cores.iter().any(|one| one.load(SeqCst));
        let busy = going || !self.installs.leaving.lock().unwrap().is_empty();
        if busy {
            self.say(ui, "Something is still being installed. Close Crumpet Games when it has finished.", true);
        }
        busy
    }

    /// Have this copy of a game installed, once the PIN is given where each install asks
    /// for it.
    pub(crate) fn install(self: &Arc<Self>, id: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        if self.look_at_family("") {
            return; // (All begins anew, by what was chosen in another app.)
        }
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
            return self.ask_steam(&ui, id, &format!("steam://install/{}", copy.key), true);
            // (not shown)
        }
        let name = self.name_of(id);
        self.look_for(&ui, id, &name, move |app| match app.demo {
            true => Ok(LinedUp { all: Vec::new(), owed: Vec::new() }),
            false => app.line_up(&copy),
        });
    }

    /// Something the person's games need, which is no game itself: what plays a console's, a maker's
    /// launcher. It is put in, not asked of the person. `page` is the game it is for, which goes on
    /// once it is in; "" for none.
    pub(crate) fn bring_for(self: &Arc<Self>, ui: &AppWindow, first: First, page: &str) {
        let id = first.any.first().map(AppId::to_string).unwrap_or_default();
        let name = first.name.clone();
        if self.asks_before_installs() && !self.installs.allowed.swap(false, SeqCst) {
            self.installs.bringing.lock().unwrap().push_back((first, page.to_string()));
            return self.ask_pin(ui, &format!("Enter the PIN to install {name}"), Guarded::Bring);
        }
        if !page.is_empty() {
            let brought = (id.clone(), page.to_string());
            let mut brought_for = self.installs.brought_for.lock().unwrap();
            if !brought_for.contains(&brought) {
                brought_for.push(brought);
            }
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
        let first = self.installs.bringing.lock().unwrap().pop_front();
        if let Some((first, page)) = first {
            self.installs.allowed.store(true, SeqCst);
            self.bring_for(ui, first, &page);
        }
    }

    /// Or it was not.
    pub(crate) fn not_brought(&self) {
        self.installs.bringing.lock().unwrap().pop_front();
    }

    /// What was brought is in: what was pressed on the page it was for goes on by itself.
    pub(crate) fn go_on_after(self: &Arc<Self>, ui: &AppWindow, id: &str) {
        for page in self.no_longer_brought(id) {
            match AppId::parse(&page) {
                Some(launcher) if launcher.source == SourceKind::Launchers => self.open_launcher(launcher),
                // (Steam's own word is the last one: it is not brought twice.)
                Some(game) if game.source == SourceKind::Steam => {
                    self.ask_steam(ui, &page, &format!("steam://install/{}", game.key), false)
                    // (not shown)
                }
                _ => {}
            }
        }
    }

    /// The pages it was brought for, which wait for it no more.
    fn no_longer_brought(&self, id: &str) -> Vec<String> {
        let mut brought = self.installs.brought_for.lock().unwrap();
        brought.extract_if(.., |(one, _)| one.eq_ignore_ascii_case(id)).map(|(_, page)| page).collect()
    }

    /// Work out what goes in, away from the window, and then have its turn or ask.
    fn look_for(
        self: &Arc<Self>,
        ui: &AppWindow,
        id: &str,
        name: &str,
        work: impl FnOnce(&Arc<App>) -> std::result::Result<LinedUp, String> + Send + 'static,
    ) {
        // (It could not be put in the library: said before it is fetched, not after.)
        if let Some(why) = &self.unreadable {
            return self.say(ui, why, true);
        }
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
        self.lasting_job(work, move |app, ui, answer| {
            if !app.installs.asked.lock().unwrap().remove(&asked) {
                return; // (Cancelled meanwhile.)
            }
            match answer {
                Ok(LinedUp { all, owed }) => app.allowed_to(ui, Waiting { id: asked, name, all }, owed),
                Err(why) => app.went_wrong(ui, &asked, &name, &why),
            }
        });
    }

    /// What goes in is known. Where that is a new source of apps too, the PIN guards it, as it
    /// does in Crumpet Market, unless it was given for the install itself.
    fn allowed_to(self: &Arc<Self>, ui: &AppWindow, waiting: Waiting, owed: Vec<Agreement>) {
        match waiting.source().filter(|_| self.family().has_pin() && !self.asks_before_installs()) {
            Some(source) => {
                self.installs.sourcing.lock().unwrap().push_back((waiting, owed));
                self.ask_for_source(ui, source);
            }
            None => self.has_been_allowed(ui, waiting, owed),
        }
    }

    fn has_been_allowed(self: &Arc<Self>, ui: &AppWindow, waiting: Waiting, owed: Vec<Agreement>) {
        match owed.is_empty() {
            true => self.has_its_turn(ui, waiting),
            false => self.ask_to_accept(ui, waiting, &owed),
        }
    }

    /// The PIN was given for a new source of apps, or it was not.
    pub(crate) fn source_answered(self: &Arc<Self>, ui: &AppWindow, yes: bool) {
        let waiting = self.installs.sourcing.lock().unwrap().pop_front();
        match waiting {
            Some((waiting, owed)) if yes => self.has_been_allowed(ui, waiting, owed),
            Some((waiting, _)) => self.let_go(ui, &waiting),
            None => {}
        }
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
        carry::look_up(first, &self.catalog, &self.accepted_licences(), &|id, name, url| {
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
        self.installs.agreeing.lock().unwrap().push_back((waiting, owed.to_vec()));
        self.ask_to_agree(ui, &named.join("\n\n"));
    }

    /// The licences were read and accepted.
    pub(crate) fn accepted(self: &Arc<Self>, ui: &AppWindow) {
        let waiting = self.installs.agreeing.lock().unwrap().pop_front();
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
        let waiting = self.installs.agreeing.lock().unwrap().pop_front();
        if let Some((waiting, _)) = waiting {
            self.let_go(ui, &waiting);
        }
    }

    /// It was said no to before it had its turn.
    fn let_go(self: &Arc<Self>, ui: &AppWindow, waiting: &Waiting) {
        self.no_longer_brought(&waiting.id);
        if self.installs.turns.lock().unwrap().going().is_none() {
            *self.installs.now.lock().unwrap() = None;
        }
        self.show_installs(ui);
    }

    /// Begun, or behind the one that is going.
    pub(crate) fn has_its_turn(self: &Arc<Self>, ui: &AppWindow, waiting: Waiting) {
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
        let again = waiting.clone();
        let brings_a_source = waiting.source().is_some();
        let Waiting { id, name, all } = waiting;
        *self.installs.now.lock().unwrap() =
            Some(Now { id: id.clone(), name: name.clone(), status: percent(0), ..Now::default() });
        if self.demo && !self.stands_in() {
            // (Nothing is installed: it stands as one does that is under way.)
            self.now_is(ui, |now| (now.status, now.share) = (percent(42), 0.42));
            return;
        }
        self.show_installs(ui);
        self.lasting_job(
            move |app| app.carry_all(all),
            move |app, ui, answer| match answer {
                Ok(note) => {
                    match note {
                        // (That it is in is seen on its page.)
                        Some(note) => app.say(ui, &note, true),
                        None => app.say(ui, &format!("{name} is installed"), false),
                    }
                    app.next_one(ui, None);
                    if brings_a_source {
                        // (What this device has was read as this app started.)
                        return app.look_anew(id);
                    }
                    app.go_on_after(ui, &id);
                    // (What plays a console's games is no game: what waits for it is told.)
                    app.look_at_players();
                    app.show_add_ons_again(ui);
                    app.look();
                }
                Err(Error::Cancelled) => {
                    app.no_longer_brought(&id);
                    app.next_one(ui, None);
                }
                Err(e) => {
                    let why = why(&e, &name);
                    let settles = app.settles(ui, &e.told(&name).action, again, &why);
                    let failed = Now { id, name: name.clone(), status: why, failed: true, ..Now::default() };
                    app.next_one(ui, (!settles).then_some(failed));
                }
            },
        );
    }

    #[cfg(test)]
    fn stands_in(&self) -> bool {
        self.installs.stand_in.lock().unwrap().is_some()
    }
    #[cfg(not(test))]
    fn stands_in(&self) -> bool {
        false
    }

    /// Each in its turn, the game last, and into the library as it is in. What the person is
    /// to hear of it all the same is the answer.
    fn carry_all(self: &Arc<Self>, all: Vec<Wanted>) -> Result<Option<String>> {
        let mut note = None;
        let carrying = Carrying(self.clone());
        // (What went in while this one waited is there by now: this device is looked at anew.)
        let all = match self.demo {
            true => all,
            false => {
                let (platform, sources) = (Platform::detect(), self.catalog.available_sources());
                carry::still_needed(all, &|one| {
                    first::missing(&one.app.id, &one.option, &platform, &self.dirs, &sources, false)
                })
            }
        };
        let mut all = VecDeque::from(all);
        let mut had = HashSet::new();
        while let Some(wanted) = all.pop_front() {
            // The system's own question about the password, and its package manager at work,
            // are not cut short.
            let action = &wanted.option.plan.action;
            let locked = matches!(action, Action::RunCommand | Action::SystemPackage | Action::Click);
            self.show_latest(move |app, ui| app.now_is(ui, |now| now.locked = locked));
            let (app, called) = (self.clone(), wanted.name.clone());
            let tell = Rc::new(move |news: News| {
                let called = called.clone();
                app.show_latest(move |app, ui| app.news(ui, news, &called));
            });
            let dirs = self.dirs.clone();
            // (The turn is held until it is in the library.)
            let Carried { result, lines, turn: _turn, .. } = carry::carry_out(&wanted, &carrying, tell);
            // The one line of it that asks something of the person.
            note = lines.iter().find(|line| line.starts_with("Your GOG sign-in could not be kept")).cloned().or(note); // (not shown)
            if result.as_ref().is_err_and(|e| !matches!(e, Error::Cancelled)) {
                lines.iter().for_each(|line| eprintln!("crumpet-games: {line}"));
            }
            match result {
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
                        .and_then(|found| {
                            let one = Wanted::of(&found.details, &found.option, &found.version, &found.name);
                            self.with_what_it_needs(one, found.owed).ok()
                        })
                        // (Its licences are to be read first, and a new source of apps is
                        // asked about: from its own page then.)
                        .filter(|found| found.owed.is_empty() && source_of(&found.all).is_none());
                    let Some(found) = found else { return Err(e) };
                    all.push_front(wanted);
                    found.all.into_iter().rev().for_each(|one| all.push_front(one));
                }
            }
        }
        Ok(note)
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
        let another = next.is_some() || !self.installs.asked.lock().unwrap().is_empty();
        if let Some(failed) = failed.as_ref().filter(|_| another) {
            // (The next one takes its place in the corner.)
            self.say(ui, &failed.status, true);
            self.no_longer_brought(&failed.id);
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
        let none = self.installs.turns.lock().unwrap().going().is_none();
        if none {
            *self.installs.now.lock().unwrap() = Some(failed);
        } else {
            self.say(ui, why, true);
            self.no_longer_brought(id);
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
        // (What was pressed there does not go on.)
        ids.iter().for_each(|id| drop(self.no_longer_brought(id)));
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
            if self.demo && !self.stands_in() {
                return self.next_one(&ui, None);
            }
        }
        self.show_installs(&ui);
    }

    /// The corner was pressed: the page of the game it is about, or the one it is brought for.
    /// With neither, what went wrong is said whole, which the corner has no room for.
    pub(crate) fn corner(self: &Arc<Self>) {
        let (Some(ui), Some(now)) = (self.ui.upgrade(), self.installs.now.lock().unwrap().clone()) else { return };
        let brought = self.installs.brought_for.lock().unwrap();
        let page = brought.iter().find(|(id, _)| *id == now.id).map(|(_, page)| page.clone());
        drop(brought);
        let games = AppId::parse(&now.id)
            .is_some_and(|id| community::is_one(&id) || self.game(&now.id).is_some() || self.listed(&id).is_some());
        match page.or(games.then(|| now.id.clone())) {
            Some(page) => self.open(&page),
            None if now.failed => {
                self.say(&ui, &now.status, true);
                self.let_failed_go(&ui);
            }
            None => {}
        }
    }

    /// What went wrong was read: it leaves the corner.
    pub(crate) fn let_failed_go(self: &Arc<Self>, ui: &AppWindow) {
        let mut now = self.installs.now.lock().unwrap();
        let failed = now.take_if(|now| now.failed);
        drop(now);
        if let Some(failed) = failed {
            self.no_longer_brought(&failed.id);
        }
        self.show_installs(ui);
    }

    /// Take this copy of a game off the device, once the PIN is given where that is asked.
    pub(crate) fn uninstall(self: &Arc<Self>, id: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        if self.look_at_family("") {
            return; // (All begins anew, by what was chosen in another app.)
        }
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
            return self.ask_steam(&ui, id, &address, false);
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
        self.lasting_job(
            move |app| {
                let save: carry::Save = &|change| app.save(|library| change(library));
                // (What is left of an add-on, where the person changed something in it, is said.)
                if let By::AddOn(id) = &by {
                    let left = take_away::add_on(id, &app.dirs, &app.platform, save)?;
                    return Ok((Gone::Uninstalled, left));
                }
                let gone = match &by {
                    By::Flatpak { key, store, from_file } => {
                        take_away::flatpak(&id, (key, store.as_deref(), *from_file), &app.dirs, &[], save)
                    }
                    By::Files => take_away::files(&id, &app.dirs, save),
                    // (No game here came as a package of the system's.)
                    By::Steam(_) | By::Package { .. } | By::AddOn(_) => Ok(Gone::OutOfTheLibrary),
                };
                gone.map(|gone| (gone, None))
            },
            move |app, ui, answer| {
                app.installs.leaving.lock().unwrap().remove(&gone);
                match answer {
                    Ok((_, Some(left))) => app.say(ui, &left, true),
                    Ok((Gone::Uninstalled, None)) => app.say(ui, &format!("{name} uninstalled"), false),
                    Ok((Gone::StaysInTheGame | Gone::OutOfTheLibrary, None)) => {
                        app.say(ui, &format!("{name} removed from your library"), false)
                    }
                    Err(e) => app.say(ui, &why(&e, &name), true),
                }
                app.show_installs(ui);
                app.show_add_ons_again(ui);
                app.look();
            },
        );
    }

    /// Steam does it, and asks the person first. Where Steam is not on this device it is put in,
    /// if `may_bring`, and asked then.
    fn ask_steam(self: &Arc<Self>, ui: &AppWindow, id: &str, address: &str, may_bring: bool) {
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
            Err(e) => {
                let first = first::missing_after_all(&e, &self.platform, &self.catalog.available_sources());
                match first.filter(|first| may_bring && !first.any.is_empty()) {
                    Some(first) => {
                        // (The PIN was given for this, where it is asked for.)
                        self.installs.allowed.store(true, SeqCst);
                        self.bring_for(ui, first, id);
                        self.installs.allowed.store(false, SeqCst);
                    }
                    None => self.say(ui, &format!("Couldn't open it: {e}"), true),
                }
            }
        }
    }

    /// The question stands before what waits for it.
    fn ask_to_uninstall(self: &Arc<Self>, ui: &AppWindow, id: &str) {
        let title = format!("Enter the PIN to uninstall {}", self.name_of(id));
        self.ask_pin(ui, &title, Guarded::Uninstall(id.to_string()));
    }
}

#[cfg(test)]
mod tests;
