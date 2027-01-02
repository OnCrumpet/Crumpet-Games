//! The games the person has, as cards: on Play, in the library, and on a page each.

use crate::gate::Guarded;
use crate::marks::{renewed, Mark};
use crate::pictures::Order as PictureOrder;
use crate::{i18n, App, AppWindow, GameCard, Layout, Page, Store, StoreMark};
use crumpet_fetch::games::{self, Game, Order, Wanted, Who};
use crumpet_fetch::icons::app_key;
use crumpet_fetch::library::now_unix;
use crumpet_fetch::model::{AppId, AppSummary, SourceKind};
use crumpet_fetch::platform::Os;
use crumpet_fetch::steam_titles::Players;
use crumpet_fetch_accounts::my_games;
use slint::{ComponentHandle, Model, ModelNotify, ModelRc, ModelTracker, VecModel};
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Weak};

/// The library's choices, by the numbers the page has for them.
pub(crate) fn who(number: i32) -> Option<Who> {
    [Who::Alone, Who::Together, Who::SameScreen].get(usize::try_from(number - 1).ok()?).copied()
}
pub(crate) fn order(number: i32) -> Order {
    match number {
        1 => Order::Recent,
        2 => Order::Longest,
        _ => Order::Name,
    }
}

/// A store's place in the theme's list of colours (`source-hues` in Crumpet Kit).
pub(crate) fn hue(store: SourceKind) -> i32 {
    match store {
        SourceKind::Flathub => 2,
        SourceKind::Steam => 15,
        SourceKind::Gog => 18,
        SourceKind::Epic => 23,
        SourceKind::Amazon => 14,
        SourceKind::Launchers => 19,
        SourceKind::XboxCloud => 17,
        SourceKind::Retro => 5,
        SourceKind::FDroid => 9,
        SourceKind::GooglePlay => 12,
        SourceKind::Own | SourceKind::Elsewhere => 1,
        SourceKind::Itch => 21,
        SourceKind::AddOns => 22,
        SourceKind::FreeToGame => 20,
        _ => 0,
    }
}

pub(crate) fn marks(stores: impl IntoIterator<Item = SourceKind>) -> ModelRc<StoreMark> {
    let mut seen: Vec<SourceKind> = Vec::new();
    for store in stores {
        if !seen.contains(&store) {
            seen.push(store);
        }
    }
    let name = |store: SourceKind| match store {
        SourceKind::Retro => i18n::tr("Retro games"),
        SourceKind::Own => i18n::tr("From elsewhere"),
        SourceKind::Launchers => i18n::tr("Game launchers"),
        store => store.label().to_string(),
    };
    let marks: Vec<StoreMark> =
        seen.iter().map(|store| StoreMark { name: name(*store).into(), hue: hue(*store) }).collect();
    ModelRc::new(VecModel::from(marks))
}

/// The folders of the person's own console games, as their games are looked for.
#[derive(Clone, Copy, PartialEq)]
enum Folders {
    /// Left for later.
    Left,
    Read,
    /// Read a moment ago, and not again: they may be on a slow drive.
    JustRead,
}

/// The stores a game is from, and the other programs that have it, by name.
fn marks_of(game: &Game) -> ModelRc<StoreMark> {
    let known = game.copies.iter().map(|copy| copy.id.source).filter(|store| *store != SourceKind::Elsewhere);
    let mut all: Vec<StoreMark> = marks(known).iter().collect();
    for through in game.copies.iter().filter_map(|copy| copy.through.as_ref()) {
        let name: slint::SharedString = through.launcher.name().into();
        if all.iter().all(|mark| mark.name != name) {
            all.push(StoreMark { name, hue: hue(SourceKind::Elsewhere) });
        }
    }
    ModelRc::new(VecModel::from(all))
}

/// When each was last started and how long it was played, where only Crumpet Games wrote it
/// down.
pub(crate) fn recall(copies: &mut [games::Copy], started: &BTreeMap<String, u64>, timed: &BTreeMap<String, u64>) {
    for copy in copies {
        let id = copy.id.to_string();
        copy.last = copy.last.max(started.get(&id).copied().unwrap_or(0));
        copy.played += timed.get(&id).copied().unwrap_or(0);
    }
}

/// "41 hours", "25 minutes"; nothing for less than a minute.
pub(crate) fn long(seconds: u64) -> String {
    match seconds / 60 {
        0 => String::new(),
        minutes @ 1..=119 => i18n::trn("{n} minute", "{n} minutes", minutes as usize),
        minutes => i18n::trn("{n} hour", "{n} hours", (minutes / 60) as usize),
    }
}

/// "today", "3 days ago"; nothing where it is not known.
pub(crate) fn ago(when: u64, now: u64) -> String {
    match (when, now.saturating_sub(when) / 86_400) {
        (0, _) => String::new(),
        (_, 0) => i18n::tr("Less than a day ago"),
        (_, days @ 1..=59) => i18n::trn("{n} day ago", "{n} days ago", days as usize),
        (_, days @ 60..=729) => i18n::trn("{n} month ago", "{n} months ago", (days / 30) as usize),
        (_, days) => i18n::trn("{n} year ago", "{n} years ago", (days / 365) as usize),
    }
}

/// The line under a game's name. Among games of which some are here and some are not,
/// it says which.
fn note(game: &Game, all_here: bool) -> String {
    let played = match long(game.played()) {
        // (Played, but for less than a minute, or by something that keeps no time.)
        played if played.is_empty() => ago(game.last(), now_unix()),
        played => i18n::tr(&format!("{played} played")),
    };
    match (game.installed(), played.is_empty()) {
        (true, true) => i18n::tr("Not played yet"),
        (true, false) if !all_here => format!("{} · {played}", i18n::tr("Installed")),
        // (On a phone only Steam's are not here, and they are for the PC.)
        (false, true) if cfg!(target_os = "android") => i18n::tr("On your PC"),
        (false, true) => i18n::tr("Not installed"),
        _ => played,
    }
}

/// Who can play it, in a line.
pub(crate) fn who_plays(players: Players) -> String {
    let said = [
        (players.alone, "One player"),
        (players.same_screen, "Same screen"),
        (players.together, "Together"),
        // (Against others is said only where nothing better is known.)
        (players.others && !players.together && !players.same_screen, "With others"),
    ];
    said.into_iter()
        .filter(|(true_of_it, _)| *true_of_it)
        .map(|(_, words)| i18n::tr(words))
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Games as a page's cards, each made when it is shown: of a library of thousands only
/// those on screen, with their pictures, are ever made.
struct Cards {
    app: Weak<App>,
    games: Vec<Game>,
    /// Every one of them is installed.
    all_here: bool,
    changed: ModelNotify,
}

impl Model for Cards {
    type Data = GameCard;
    fn row_count(&self) -> usize {
        self.games.len()
    }
    fn row_data(&self, row: usize) -> Option<GameCard> {
        Some(self.app.upgrade()?.card(self.games.get(row)?, self.all_here))
    }
    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.changed
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl App {
    pub(crate) fn card(self: &Arc<Self>, game: &Game, all_here: bool) -> GameCard {
        let mark = self.settings.lock().unwrap().said.mark(game);
        let marked = mark.map(|mark| i18n::tr(mark.name()) + " · ").unwrap_or_default();
        let (address, tall) = game.picture();
        let kind = if tall { "cover" } else { "logo" };
        let scale = self.ui.upgrade().map_or(1.0, |ui| ui.window().scale_factor());
        let order = PictureOrder::tile(address, format!("{}-games-{kind}", app_key(&game.first().id)), scale);
        // (GOG names a game's cover only when asked for that one game.)
        let of = Some(&game.first().id).filter(|id| !tall && id.source == SourceKind::Gog).cloned();
        let covered = self.covers_own(game);
        let pixels = if covered { None } else { self.picture(PictureOrder { exactly: tall, of, ..order }) };
        GameCard {
            id: game.first().id.to_string().into(),
            name: game.name().into(),
            note: (marked + &note(game, all_here)).into(),
            installed: game.installed(),
            has_picture: pixels.is_some(),
            tall: pixels.as_ref().is_some_and(|picture| picture.height() > picture.width()),
            picture: pixels.map(slint::Image::from_rgba8).unwrap_or_default(),
            stores: match game.first().system {
                "" => marks_of(game),
                // (Of the person's own files, what each is for says more.)
                system => {
                    let mark = StoreMark { name: system.into(), hue: hue(SourceKind::Retro) };
                    ModelRc::new(VecModel::from(vec![mark]))
                }
            },
        }
    }

    fn cards(self: &Arc<Self>, games: Vec<&Game>, all_here: bool) -> ModelRc<GameCard> {
        let games = games.into_iter().cloned().collect();
        ModelRc::new(Cards { app: Arc::downgrade(self), games, all_here, changed: ModelNotify::default() })
    }

    /// Find out which games the person has: what is known already at once, then what the
    /// stores have to be asked.
    pub(crate) fn look(self: &Arc<Self>) {
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Store>().set_looking(true);
            self.show_pc_apps(&ui);
        }
        let this = self.looks.fetch_add(1, SeqCst) + 1;
        self.job(
            move |app| {
                let meanwhile = |known: Vec<Game>| {
                    app.show(move |app, ui| {
                        app.looked(ui, this, known);
                    });
                };
                // (The first time without the person's own folders, which may be on a slow drive.)
                if app.games.lock().unwrap().is_empty() && !app.retro.lock().unwrap().kept().folders.is_empty() {
                    meanwhile(app.for_whom(app.all_copies(&|| false, Folders::Left), &|| false, &|_| ()));
                }
                meanwhile(app.for_whom(app.all_copies(&|| false, Folders::Read), &|| false, &|_| ()));
                let going = || app.goes_on(this);
                app.for_whom(app.all_copies(&going, Folders::JustRead), &going, &meanwhile)
            },
            move |app, ui, all| {
                if app.looked(ui, this, all) {
                    ui.global::<Store>().set_looked(true);
                    ui.global::<Store>().set_looking(false);
                    app.look_for_newer_cores();
                }
            },
        );
    }

    /// What a look at the games found, if it is the latest one: one begun before a sign-in
    /// may end after the one the sign-in began, and knows nothing of the new account's games.
    pub(crate) fn looked(self: &Arc<Self>, ui: &AppWindow, this: usize, all: Vec<Game>) -> bool {
        let latest = self.looks.load(SeqCst) == this;
        if latest {
            self.have(ui, all);
        }
        latest
    }

    /// Is the look with this number still the latest one?
    pub(crate) fn goes_on(&self, look: usize) -> bool {
        self.looks.load(SeqCst) == look && !self.over.load(SeqCst)
    }

    /// Every copy of every game the person has. With a `going` that says no at once nobody is
    /// asked.
    fn all_copies(&self, going: &dyn Fn() -> bool, folders: Folders) -> Vec<games::Copy> {
        let own = folders != Folders::Left;
        let (kept, here) = if own { self.own_games_go_by() } else { Default::default() };
        let held = if folders == Folders::JustRead { self.held(&kept) } else { None };
        if self.demo {
            self.have_own_games(crate::demo::shelf(), here, &kept);
            // (None on Android but what a test puts there.)
            return crate::demo::copies(now_unix()).into_iter().chain(self.on_android()).collect();
        }
        self.catch_up();
        let library = self.library.lock().unwrap().0.clone();
        // What the accounts own there has pages here, sold to anyone else or not.
        self.catalog.set_epic_owned(library.epic.as_ref().map(|a| a.owned.clone()).unwrap_or_default());
        // (A game that no store here gives a page to has it from the library.)
        self.catalog.set_theirs(&library.library, &library.favourites);
        // (By what is switched on in any Crumpet app. What is for adults is this app's to find out
        // and to cover: it asks the stores, and shows them once the PIN is given.)
        let found = my_games::found_here(&self.catalog, &self.dirs, &library, (&kept, held), &here, going);
        if own {
            self.have_own_games(found.own, here, &kept);
        }
        let mut copies: Vec<_> = found.copies.into_iter().chain(self.on_android()).collect();
        let settings = self.settings.lock().unwrap();
        recall(&mut copies, &settings.started, &settings.timed);
        copies
    }

    /// Where other programs on this device have games (see Crumpet Fetch's `elsewhere`).
    pub(crate) fn other_programs(&self, library: &crumpet_fetch::library::Library) -> crumpet_fetch::elsewhere::Places {
        let mut places = crumpet_fetch::elsewhere::Places::here(&self.dirs);
        places.steamid = library.steam.as_ref().map(|account| account.steamid.clone());
        places.own = vec![self.dirs.applications.clone()];
        places
    }

    /// These games, without those for adults in family mode. While the stores are asked which
    /// those are, `meanwhile` is given the games as far as that is known.
    fn for_whom(&self, copies: Vec<games::Copy>, going: &dyn Fn() -> bool, meanwhile: &dyn Fn(Vec<Game>)) -> Vec<Game> {
        let now = |copies: Vec<games::Copy>| {
            let mut games = games::joined(copies);
            self.leave_out_adults(&mut games);
            games
        };
        self.learn_adults(&copies, going, &|| meanwhile(now(copies.clone())));
        now(copies)
    }

    /// The games on an Android device, whichever store they came from, as Android has them.
    #[cfg(target_os = "android")]
    fn on_android(&self) -> Vec<games::Copy> {
        let found = crate::android::games(&self.dirs.cache.join("on-this-device")); // (not shown)
                                                                                    // (Steam Link and Moonlight say they are games. They are shown as what they are.)
        let found = found.into_iter().filter(|game| !crate::pc::shows_a_pc(&game.package));
        let copies = found.map(|game| {
            let source = match game.from.as_str() {
                "com.android.vending" => SourceKind::GooglePlay,
                "org.fdroid.fdroid" | "org.fdroid.basic" => SourceKind::FDroid,
                _ => SourceKind::Own,
            };
            let mut copy = games::Copy::new(source, game.package, game.name);
            copy.installed = true;
            copy.icon = game.icon;
            copy
        });
        copies.collect()
    }
    /// The Android games Crumpet Market put on this Linux, which its library knows.
    #[cfg(not(target_os = "android"))]
    fn on_android(&self) -> Vec<games::Copy> {
        let library = self.library.lock().unwrap().0.library.clone();
        crumpet_fetch_install::teacake::games_here(&self.dirs, &library)
    }

    /// See whether anything was installed, removed or signed in to meanwhile, and only then
    /// look at everything again: what is on screen is not made anew for nothing.
    pub(crate) fn look_again(self: &Arc<Self>) {
        if self.looking_again.swap(true, SeqCst) {
            return;
        }
        self.job(
            |app| {
                let copies = app.all_copies(&|| false, Folders::Read);
                let now = app.for_whom(copies.clone(), &|| false, &|_| ());
                let changed = *app.games.lock().unwrap() != now;
                changed || app.adults_owed(&copies)
            },
            |app, ui, changed| {
                app.looking_again.store(false, SeqCst);
                app.show_accounts(ui);
                app.show_retro(ui);
                // (One that is under way will say.)
                match changed && !ui.global::<Store>().get_looking() {
                    true => app.look(),
                    false => app.look_for_newer_cores(),
                }
            },
        );
    }

    /// The window is in front again: something may have been installed, or signed in to, or
    /// family mode switched on, in another.
    pub(crate) fn come_back(self: &Arc<Self>) {
        if !self.demo && !self.look_at_family("") {
            self.look_again();
            self.ask_what_is_owned();
        }
    }

    pub(crate) fn have(self: &Arc<Self>, ui: &AppWindow, all: Vec<Game>) {
        let any = |shelf: SourceKind| all.iter().flat_map(|game| &game.copies).any(|copy| copy.id.source == shelf);
        let stays = |shelf: SourceKind| !crate::only_with_games(self.platform.os, shelf) || any(shelf);
        let store = ui.global::<Store>();
        *self.shelves.lock().unwrap() =
            crate::shelves(self.platform.os).iter().copied().filter(|shelf| stays(*shelf)).collect();
        let shelves = self.shelves.lock().unwrap().clone();
        store.set_stores(renewed(store.get_stores(), marks(shelves).iter().collect()));
        // (The last of them may have gone while only they were shown.)
        self.wanted.lock().unwrap().0.source.take_if(|source| !stays(*source));
        let before = std::mem::replace(&mut *self.games.lock().unwrap(), all);
        self.show_retro(ui);
        self.show_games(ui);
        // The store's pages say which games the person has, and which are here.
        let has = |games: &[Game]| -> HashSet<(AppId, bool)> {
            games.iter().flat_map(|game| &game.copies).map(|copy| (copy.id.clone(), copy.installed)).collect()
        };
        if has(&before) != has(&self.games.lock().unwrap()) {
            self.show_found_again(ui);
        }
    }

    /// Play's and the library's cards, made again.
    pub(crate) fn show_games(self: &Arc<Self>, ui: &AppWindow) {
        let store = ui.global::<Store>();
        let all = self.games.lock().unwrap().clone();
        let said = self.said();
        let mut ready = games::shown(&all, &Wanted { installed: true, ..Wanted::default() }, Order::Recent);
        ready.retain(|game| !said.hides(game));
        store.set_ready(self.cards(ready.clone(), true));
        let last = ready.first().filter(|game| game.last() > 0);
        store.set_has_last(last.is_some());
        if let Some(last) = last {
            store.set_last(self.card(last, true));
            let shown = last.first().id.to_string();
            self.wide_picture(ids(last), move |ui, picture| {
                let store = ui.global::<Store>();
                // (Another game may have been played since.)
                if store.get_last().id != shown.as_str() {
                    return;
                }
                store.set_last_has_wide(picture.is_some());
                store.set_last_wide(picture.unwrap_or_default());
            });
        }
        // (With every one of them hidden, there are still some.)
        let in_sight = all.iter().filter(|game| !said.hides(game)).count();
        store.set_total(if in_sight == 0 { all.len() } else { in_sight } as i32);
        self.show_picking(ui, &all, &said);
        self.show_library(ui, &all);
        let open = store.get_game();
        // (A TV shows one large with no page open too.)
        let shown = store.get_game_open() || store.get_layout() == Layout::Tv;
        if let Some(game) = all.iter().find(|game| shown && has(game, &open.id)) {
            self.show_game(ui, game);
        }
        // (It became the person's while its page was open, or is that no more: a free game was
        // installed or taken off. The whole page goes by it: what starts it, its marks, where
        // it is had.)
        if store.get_game_open() && store.get_game_mine() != all.iter().any(|game| has(game, &open.id)) {
            self.tell_again(ui);
            self.show_installs(ui);
        }
        self.peek_first(ui);
    }

    fn show_library(self: &Arc<Self>, ui: &AppWindow, all: &[Game]) {
        let store = ui.global::<Store>();
        let (wanted, order) = self.wanted.lock().unwrap().clone();
        let said = self.said();
        let chip = self.show_mark_chips(ui, all, &said);
        let mut shown = games::shown(all, &wanted, order);
        shown.retain(|game| said.fits(game, chip.as_ref()));
        store.set_games(self.cards(shown, false));
        store.set_only_installed(wanted.installed);
        let shelves = self.shelves.lock().unwrap().clone();
        store.set_store(wanted.source.and_then(|of| shelves.iter().position(|s| *s == of)).map_or(-1, |at| at as i32));
        store.set_who(match wanted.players {
            None => 0,
            Some(Who::Alone) => 1,
            Some(Who::Together) => 2,
            Some(Who::SameScreen) => 3,
        });
        store.set_order(order as i32);
    }

    pub(crate) fn narrow(self: &Arc<Self>, change: impl FnOnce(&mut Wanted, &mut Order)) {
        {
            let mut now = self.wanted.lock().unwrap();
            let (wanted, order) = &mut *now;
            change(wanted, order);
        }
        let all = self.games.lock().unwrap().clone();
        if let Some(ui) = self.ui.upgrade() {
            // Other games, or in another order: from the top.
            let store = ui.global::<Store>();
            store.set_library_y(0.0);
            store.set_library_top(store.get_library_top() + 1);
            ui.global::<Store>().set_library_at(0);
            self.show_library(&ui, &all);
        }
    }

    /// Tell the cards a picture is for that it has come.
    pub(crate) fn picture_came(self: &Arc<Self>, ui: &AppWindow, address: &str) {
        self.pictures.shown_in(ui.window().size());
        let store = ui.global::<Store>();
        for cards in [store.get_ready(), store.get_games()] {
            let Some(cards) = cards.as_any().downcast_ref::<Cards>() else { continue };
            for (row, _) in cards.games.iter().enumerate().filter(|(_, game)| game.picture().0 == address) {
                cards.changed.row_changed(row);
            }
        }
        // (Those that stand alone. Of the library only they are copied, not all of it for
        // every picture.)
        let theirs = |game: &&Game| game.picture().0 == address;
        let games: Vec<Game> = self.games.lock().unwrap().iter().filter(theirs).cloned().collect();
        for game in &games {
            let id = game.first().id.to_string();
            if store.get_last().id == id.as_str() {
                store.set_last(self.card(game, true));
            }
            if store.get_picked().id == id.as_str() {
                store.set_picked(self.card(game, true));
            }
            if store.get_game().id == id.as_str() {
                store.set_game(self.card(game, true));
            }
        }
        self.found_picture_came(ui, address);
    }

    /// The store's wide picture of a game, now or when it is here; none where no store
    /// of it has one.
    pub(crate) fn wide_picture(
        self: &Arc<Self>,
        ids: Vec<AppId>,
        show: impl Fn(&AppWindow, Option<slint::Image>) + Send + 'static,
    ) {
        // (Of something for adults there is none before the PIN.)
        let covered = ids.iter().any(|id| self.game(&id.to_string()).is_some_and(|game| self.covers_own(&game)));
        self.job(
            move |app| {
                ids.iter().filter(|_| !covered).find_map(|id| {
                    let address = match app.demo {
                        true => crate::demo::wide(id),
                        false => app.catalog.page_art(id).hero,
                    }?;
                    if let Some(kept) = app.pictures.get(&address) {
                        return Some(kept);
                    }
                    let got = app.picture_now(&PictureOrder::wide(&address, format!("{}-games-wide", app_key(id))));
                    app.pictures.put(&address, got.clone());
                    got
                })
            },
            move |_, ui, pixels| show(ui, pixels.map(slint::Image::from_rgba8)),
        );
    }

    pub(crate) fn turn_to(self: &Arc<Self>, page: Page) {
        if let Some(ui) = self.ui.upgrade() {
            // (Changed in another Crumpet app, it is gone by here as well.)
            let _ = self.look_at_family("");
            self.no_folder_for_it(&ui);
            ui.global::<Store>().set_game_open(false);
            self.trail.lock().unwrap().clear();
            self.let_empty_lists_go(&ui);
            ui.global::<Store>().set_page(page);
            ui.global::<Store>().set_back_on_shelf(false);
            match page {
                Page::Store => self.open_store(),
                Page::Settings => {
                    // (Another Crumpet app may have signed in, or out.)
                    self.catch_up();
                    self.show_settings(&ui);
                }
                Page::Play | Page::Library => {
                    // (On a TV these show one game large: not the one looked at in the store.)
                    let shown = self.game(&ui.global::<Store>().get_game().id);
                    if !shown.is_some_and(|game| game.installed() || page == Page::Library) {
                        ui.global::<Store>().set_game(GameCard::default());
                        self.peek_first(&ui);
                    }
                }
            }
        }
    }

    pub(crate) fn game(&self, id: &str) -> Option<Game> {
        self.games.lock().unwrap().iter().find(|game| has(game, id)).cloned()
    }

    pub(crate) fn open(self: &Arc<Self>, id: &str) {
        let (Some(ui), Some(at)) = (self.ui.upgrade(), AppId::parse(id)) else { return };
        let listed = self.listed(&at);
        // Something for adults: whether they are one is asked first, once, or the PIN.
        let mine = self.game(id);
        let page = self.extra(&at).page;
        let adult = listed.iter().chain(&page).any(|game| self.covers(game, mine.is_some()))
            || mine.as_ref().is_some_and(|game| self.covers_own(game));
        if adult && !self.lets_through(&ui, mine.is_some(), Guarded::Open(id.to_string())) {
            return;
        }
        self.remember_page(&ui, id);
        self.open_known(id, listed);
    }

    /// Its page, with what its store's list said of it.
    fn open_known(self: &Arc<Self>, id: &str, listed: Option<AppSummary>) {
        let (Some(ui), Some(at)) = (self.ui.upgrade(), AppId::parse(id)) else { return };
        let store = ui.global::<Store>();
        let mine = self.game(id);
        // Asked for at the start, before the games are known: once they are.
        if mine.is_none() && listed.is_none() && !store.get_looked() {
            let (id, app) = (id.to_string(), self.clone());
            slint::Timer::single_shot(std::time::Duration::from_millis(100), move || app.open(&id));
            return;
        }
        let copies = match &mine {
            Some(game) => ids(game),
            None => std::iter::once(at.clone()).chain(self.also_at(&at)).collect(),
        };
        self.no_folder_for_it(&ui);
        // (Shown already in the TV layout, where the page was opened from.)
        store.set_game_has_wide(store.get_game().id == id && store.get_game_has_wide());
        match (&mine, &listed) {
            (Some(game), _) => self.show_game(&ui, game),
            (None, Some(game)) => {
                self.show_other(&ui, self.unowned(game, &copies[1..]));
            }
            // (Known by its number alone until its store answers.)
            (None, None) => self.show_other(&ui, GameCard { id: id.into(), ..GameCard::default() }),
        }
        if store.get_game_open() {
            // (Opened from another game's page: it begins at its top.)
            store.set_other_page(!store.get_other_page());
        }
        store.set_game_open(true);
        self.show_others(&ui);
        let shown = store.get_game().id;
        self.show_wide(&shown, copies.clone());
        self.ask_about(&ui, copies, listed);
    }

    /// The game's wide picture, once it is here.
    pub(crate) fn show_wide(self: &Arc<Self>, shown: &str, ids: Vec<AppId>) {
        let shown = shown.to_string();
        self.wide_picture(ids, move |ui, picture| {
            let store = ui.global::<Store>();
            // (Another game's page may be open by now.)
            if store.get_game().id == shown.as_str() {
                store.set_game_has_wide(picture.is_some());
                store.set_game_wide(picture.unwrap_or_default());
            }
        });
    }

    /// The page that asked where an add-on's game is has been left.
    fn no_folder_for_it(&self, ui: &AppWindow) {
        if ui.global::<Store>().get_finding_game() {
            self.stop_choosing();
        }
    }

    /// A game that is not the person's.
    fn show_other(self: &Arc<Self>, ui: &AppWindow, card: GameCard) {
        let store = ui.global::<Store>();
        store.set_game(card);
        store.set_game_who(Default::default());
        store.set_game_played(Default::default());
        store.set_game_last(Default::default());
        store.set_on_pc(false);
        store.set_game_opens_in(Default::default());
        self.show_installs(ui);
    }

    pub(crate) fn show_game(self: &Arc<Self>, ui: &AppWindow, game: &Game) {
        let store = ui.global::<Store>();
        store.set_game(self.card(game, true));
        let said = self.said();
        // (A launcher that opens only the page of its game does not play it.)
        let opens = game.first().through.as_ref().filter(|through| through.only_page);
        store.set_game_opens_in(opens.map(|through| through.launcher.name()).unwrap_or_default().into());
        store.set_game_mark(Mark::number(said.mark(game)));
        store.set_game_hidden(said.hides(game));
        self.show_lists(ui, game, &said);
        store.set_game_who(who_plays(game.players()).into());
        store.set_game_played(long(game.played()).into());
        store.set_game_last(ago(game.last(), now_unix()).into());
        let steams = game.copies.iter().any(|copy| copy.id.source == SourceKind::Steam);
        let on_pc = self.platform.os == Os::Android;
        store.set_on_pc(steams && on_pc && !game.installed());
        self.show_retro_game(ui);
        self.show_installs(ui);
    }

    pub(crate) fn close(self: &Arc<Self>) {
        if let Some(ui) = self.ui.upgrade() {
            if ui.global::<Store>().get_install_here() {
                self.let_failed_go(&ui);
            }
            self.let_empty_lists_go(&ui);
            self.no_folder_for_it(&ui);
            match self.page_before() {
                Some((id, known)) => self.open_known(&id, known),
                None => ui.global::<Store>().set_game_open(false),
            }
        }
    }
}

/// Every copy of it, by its id.
pub(crate) fn ids(game: &Game) -> Vec<AppId> {
    game.copies.iter().map(|copy| copy.id.clone()).collect()
}

/// Is this the game one of whose copies has this id?
pub(crate) fn has(game: &Game, id: &str) -> bool {
    game.copies.iter().any(|copy| copy.id.to_string().eq_ignore_ascii_case(id))
}
