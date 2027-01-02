//! The store page as it opens: a few games picked for today, then rows of what is popular,
//! cheaper for now, new, and good to play together. Or, once a kind of game is chosen, what
//! is popular of that kind.
//!
//! The stores are asked for lists they keep anyway; what is picked from them is decided
//! here, on this device, and the same for everyone on the same day.

use crate::marks::renewed;
use crate::{i18n, App, AppWindow, DayPick, Store, StoreRow, StoreShelf};
use crumpet_fetch::catalog::Catalog;
use crumpet_fetch::categories::{is_no_game, GameKind, GAME_KINDS};
use crumpet_fetch::index::Section;
use crumpet_fetch::library::now_unix;
use crumpet_fetch::meta::plain_name;
use crumpet_fetch::model::{AppId, AppSummary, SourceKind};
use crumpet_fetch::parental::{Family, Policy};
use crumpet_fetch::platform::Os;
use crumpet_fetch::standing::Standing;
use crumpet_fetch::steam_titles::{self, Players};
use slint::{ComponentHandle, Model, ModelNotify, ModelRc, ModelTracker, VecModel};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

/// How many of each store's own list are asked for.
const EACH: usize = 16;
/// How many of Flathub's: launchers and emulators are most of what leads its list of games.
/// (The most Crumpet Fetch gives.)
const FROM_FLATHUB: usize = 60;
/// The most in a row, all of it shown.
const MOST: usize = 24;
/// Fewer than this are no row of their own.
const FEWEST: usize = 3;
/// Those whose games have a row under the store's own name, and are not called popular:
/// F-Droid counts no installs and lists its games in an order of its own, and FreeToGame's
/// list is of nothing but what costs nothing.
const UNDER_THEIR_NAME: [SourceKind; 2] = [SourceKind::FDroid, SourceKind::FreeToGame];
/// Epic does not say what is popular there: its own list of games is of what is new.
const NEW_ON_EPIC: &str = "New on Epic";
/// How many are picked each day.
const PICKS: usize = 5;

/// What the stores' lists hold, sorted into rows.
#[derive(Debug, Clone, Default)]
pub(crate) struct Front {
    pub picks: Vec<AppSummary>,
    /// Each with its name, in English.
    pub shelves: Vec<(&'static str, Vec<AppSummary>)>,
}

/// May this be shown in family mode?
fn suits(policy: &Policy, game: &AppSummary) -> bool {
    !game.adult && !game.restricted && !policy.too_old(game)
}

/// How long the first stores to answer wait for the others.
const PATIENCE: Duration = Duration::from_secs(4);

/// And how long they wait for the store with the most to choose from (Steam, or Google Play
/// on Android). A page without it opens on games few have heard of, as it did on a slow
/// phone where F-Droid was first.
const PATIENCE_FOR_THE_LARGEST: Duration = Duration::from_secs(12);

/// What one store, or one question, came to.
enum Part {
    Popular(SourceKind, Vec<Section>),
    /// What is on sale and what is new, from all of them.
    Others(Vec<Section>),
}

impl Part {
    fn has_games(&self) -> bool {
        let (Part::Popular(_, lists) | Part::Others(lists)) = self;
        lists.iter().any(|list| !list.apps.is_empty())
    }

    /// Is this the answer of the largest store, whatever it was?
    fn is_the_largest(&self) -> bool {
        matches!(self, Part::Popular(store, _) if is_largest(*store))
    }
}

/// What came within `patience`, or by the time the largest store answered if that is within
/// `longest`; or, where nothing had, the first that has games to show.
fn in_time(parts: &Receiver<Part>, patience: Duration, longest: Duration) -> Vec<Part> {
    let start = Instant::now();
    let mut came: Vec<Part> = Vec::new();
    loop {
        let next = if came.iter().any(Part::has_games) {
            let wait = if came.iter().any(Part::is_the_largest) { patience } else { longest };
            let until = start + wait;
            parts.recv_timeout(until.saturating_duration_since(Instant::now())).ok()
        } else {
            parts.recv().ok()
        };
        match next {
            Some(part) => came.push(part),
            None => return came,
        }
    }
}

/// The rows to add for what came late: a store's games under the store's name, and the
/// others that are not there yet. No game that is on the page already.
fn late_rows(shown: &Front, part: Part) -> Vec<(&'static str, Vec<AppSummary>)> {
    let mut rows = match part {
        Part::Popular(SourceKind::Epic, lists) => vec![(NEW_ON_EPIC, in_turn(&lists))],
        Part::Popular(store, lists) => vec![(store.label(), in_turn(&lists))],
        Part::Others(lists) => sorted(&[], &lists),
    };
    rows.retain(|(name, _)| !shown.shelves.iter().any(|(there, _)| there == name));
    let there: HashSet<String> = shown.games().map(|game| plain_name(&game.name).to_lowercase()).collect();
    for (_, games) in &mut rows {
        games.retain(|game| !there.contains(&plain_name(&game.name).to_lowercase()));
        games.truncate(MOST);
    }
    rows.retain(|(_, games)| !games.is_empty());
    rows
}

/// What is asked about the games of a page once they are shown.
#[derive(Debug, Clone, Default)]
pub(crate) struct Extra {
    pub players: Players,
    pub tags: Vec<String>,
    /// The game in a line, where its store's list has none.
    pub about: String,
    /// How it is liked lately, and until when it is cheaper.
    pub standing: Standing,
    /// What its own page says of it, where its store's list gives a name and a picture only
    /// (Google Play's).
    pub page: Option<AppSummary>,
}

fn is_largest(store: SourceKind) -> bool {
    matches!(store, SourceKind::Steam | SourceKind::GooglePlay)
}

/// The stores in the order their games are shown in: those with the most to choose from
/// first, so that a page does not open on what few have heard of.
fn stores_in_order(lists: &mut [Section]) {
    let place = |list: &Section| match list.apps.first().map(|game| game.id.source) {
        Some(store) if is_largest(store) => 0,
        Some(SourceKind::Gog | SourceKind::Epic) => 1,
        _ => 2,
    };
    lists.sort_by_key(place);
}

/// One from each list in turn, and each game once, whichever stores it is in.
fn in_turn(lists: &[Section]) -> Vec<AppSummary> {
    let most = lists.iter().map(|list| list.apps.len()).max().unwrap_or(0);
    let mut seen = HashSet::new();
    (0..most)
        .flat_map(|at| lists.iter().filter_map(move |list| list.apps.get(at)))
        .filter(|game| seen.insert(plain_name(&game.name).to_lowercase()))
        .cloned()
        .collect()
}

/// What Flathub files as games with a kind of its own ("Adventure"), and is an emulator, an
/// interpreter or a launcher all the same: as its own list of games had them on 2026-12-24.
/// (Flathub files none of these as an emulator or a launcher: those that it does, Crumpet
/// Fetch tells.)
const HELPERS: [&str; 7] = [
    "com.fightcade.Fightcade",
    "com.modrinth.ModrinthApp",
    "com.pokemmo.PokeMMO",
    "com.supermodel3.Supermodel",
    "org.easyrpg.player",
    "org.mamedev.MAME",
    "org.scummvm.ScummVM",
];

/// Is this something games are run or fetched with, and no game itself? Flathub lists both
/// together. A game says there what kind it is; a launcher says none, or that it installs
/// things ("PackageManager", which Crumpet Fetch files under utilities as well), and an
/// emulator that it is one.
fn helps_games_run(app: &AppSummary) -> bool {
    let filed = app.game_kind.is_none() || is_no_game(app.game_kind) || app.categories.contains(&"utilities"); // (not shown)
    app.id.source == SourceKind::Flathub && (filed || HELPERS.contains(&app.id.key.as_str()))
}

/// Today's few: well liked by many, each at a store that has a wide picture of it, and none
/// the person has. Another day begins further down the list.
pub(crate) fn picks(listed: &[AppSummary], mine: &dyn Fn(&AppId) -> bool, day: u64) -> Vec<AppSummary> {
    let good = |game: &&AppSummary| {
        let liked = game.rating.is_some_and(|rating| rating.stars >= 4.0 && rating.count >= 100);
        liked && !game.adult && matches!(game.id.source, SourceKind::Steam | SourceKind::Gog) && !mine(&game.id)
    };
    let good: Vec<&AppSummary> = listed.iter().filter(good).collect();
    let from = (day as usize).wrapping_mul(PICKS) % good.len().max(1);
    good.iter().cycle().skip(from).take(good.len().min(PICKS)).map(|game| (*game).clone()).collect()
}

/// The rows of the page. `popular` is each store's own list of what sells or is installed
/// most; `others` are its lists of what is on sale and what is new.
pub(crate) fn sorted(popular: &[Section], others: &[Section]) -> Vec<(&'static str, Vec<AppSummary>)> {
    let from = |store: SourceKind| move |list: &Section| list.apps.first().is_some_and(|game| game.id.source == store);
    let named_after = |list: &Section| UNDER_THEIR_NAME.iter().any(|store| from(*store)(list));
    let (own, popular): (Vec<Section>, Vec<Section>) = popular.iter().cloned().partition(named_after);
    let (epic, popular): (Vec<Section>, Vec<Section>) = popular.into_iter().partition(from(SourceKind::Epic));
    let (mut epic, popular) = (in_turn(&epic), in_turn(&popular));
    let mut own = UNDER_THEIR_NAME.map(|store| {
        let lists: Vec<Section> = own.iter().filter(|list| from(store)(list)).cloned().collect();
        in_turn(&lists)
    });
    for games in own.iter_mut().chain([&mut epic]) {
        games.retain(|game| {
            !popular.iter().any(|there| plain_name(&there.name).eq_ignore_ascii_case(&plain_name(&game.name)))
        });
    }
    let named = |title: &str| {
        let list: Vec<Section> = others.iter().filter(|list| list.title == title).cloned().collect();
        in_turn(&list)
    };
    let of = |wanted: fn(&AppSummary) -> bool| popular.iter().chain(&epic).filter(move |game| wanted(game)).cloned();
    let free = |game: &AppSummary| {
        crate::always_free(game.id.source) || game.price.as_deref() == Some("Free")
        // (not shown)
    };
    // (GOG has no short list of its own of these: its popular ones that are cheaper now join.)
    let mut sale: Vec<AppSummary> = of(|game| game.discount.is_some()).chain(named("On sale")).collect(); // (not shown)
    let mut seen = HashSet::new();
    sale.retain(|game| seen.insert(plain_name(&game.name).to_lowercase()));
    sale.sort_by_key(|game| std::cmp::Reverse(game.discount.as_ref().map_or(0, |discount| discount.percent)));
    let mut shelves = vec![
        ("On sale", sale),
        ("New on Steam", named("New on Steam")), // (not shown)
        (NEW_ON_EPIC, epic.clone()),
        ("Free of charge", of(free).collect()),
    ];
    shelves.retain(|(_, games)| games.len() >= FEWEST);
    // (Where all that is popular is free, as on F-Droid, it would be the same row again.)
    shelves.retain(|(name, games)| *name != "Free of charge" || games.len() < popular.len());
    if !popular.is_empty() {
        shelves.insert(0, ("Popular now", popular));
    }
    for (store, games) in UNDER_THEIR_NAME.into_iter().zip(own).filter(|(_, games)| !games.is_empty()) {
        shelves.push((store.label(), games));
    }
    for (_, games) in &mut shelves {
        games.truncate(MOST);
    }
    shelves
}

/// A row's games, each made when it is shown.
struct Rows {
    app: Weak<App>,
    games: Vec<AppSummary>,
    changed: ModelNotify,
}

/// These games of a row are to be shown afresh.
pub(crate) fn changed(shelf: &StoreShelf, which: &dyn Fn(&AppSummary) -> bool) {
    let Some(rows) = shelf.games.as_any().downcast_ref::<Rows>() else { return };
    for (at, _) in rows.games.iter().enumerate().filter(|(_, game)| which(game)) {
        rows.changed.row_changed(at);
    }
}

impl Model for Rows {
    type Data = StoreRow;
    fn row_count(&self) -> usize {
        self.games.len()
    }
    fn row_data(&self, row: usize) -> Option<StoreRow> {
        Some(self.app.upgrade()?.row(self.games.get(row)?))
    }
    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.changed
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl App {
    /// The kinds of game there are to choose, "All" before them.
    pub(crate) fn show_kinds(&self, ui: &AppWindow) {
        let kinds = GAME_KINDS.iter().filter(|kind| !is_no_game(Some(kind.key))).map(|kind| kind.title);
        let names: Vec<slint::SharedString> =
            std::iter::once("All").chain(kinds).map(|name| i18n::tr(name).into()).collect();
        let store = ui.global::<Store>();
        store.set_kinds(renewed(store.get_kinds(), names));
    }

    /// Show one kind of game, or with 0 the page as it opens.
    pub(crate) fn set_kind(self: &Arc<Self>, kind: i32) {
        let Some(ui) = self.ui.upgrade() else { return };
        ui.global::<Store>().set_query(Default::default());
        ui.global::<Store>().set_kind(kind);
        self.open_front(&ui);
    }

    /// Ask the stores for the page as it opens, or for the kind that is chosen.
    pub(crate) fn open_front(self: &Arc<Self>, ui: &AppWindow) {
        let store = ui.global::<Store>();
        let kind = usize::try_from(store.get_kind() - 1).ok().and_then(|at| GAME_KINDS.get(at));
        let this = self.search.fetch_add(1, SeqCst) + 1;
        store.set_searching(true);
        store.set_front(true);
        store.set_trouble(Default::default());
        store.set_store_y(0.0);
        store.set_store_top(store.get_store_top() + 1);
        store.set_store_at(-1);
        self.show_front(ui, Front::default(), false);
        if kind.is_none() {
            self.load_gifts();
        }
        self.job(
            move |app| match (app.demo, kind) {
                (true, kind) => {
                    let (popular, others) = crate::demo::lists(kind.map(|kind| kind.key));
                    (app.front_of((popular, others), kind.is_none()), None)
                }
                (false, kind) => {
                    app.load_ratings();
                    let parts = app.ask_stores(kind);
                    let (mut popular, mut others) = (Vec::new(), Vec::new());
                    for part in in_time(&parts, PATIENCE, PATIENCE_FOR_THE_LARGEST) {
                        match part {
                            Part::Popular(_, lists) => popular.extend(lists),
                            Part::Others(lists) => others.extend(lists),
                        }
                    }
                    (app.front_of((popular, others), kind.is_none()), Some(parts))
                }
            },
            move |app, ui, (front, late)| {
                if app.search.load(SeqCst) != this {
                    return;
                }
                let games: Vec<AppSummary> = front.picks.iter().chain(front.games()).cloned().collect();
                let picks: Vec<AppId> = front.picks.iter().map(|game| game.id.clone()).collect();
                app.show_front(ui, front, kind.is_some());
                let store = ui.global::<Store>();
                store.set_searched(true);
                store.set_searching(false);
                app.job(
                    move |app| app.learn_extras(&games, &picks),
                    move |app, ui, ()| {
                        if app.search.load(SeqCst) == this {
                            app.show_extras(ui, kind.is_none());
                        }
                    },
                );
                if let Some(late) = late {
                    let app = app.clone();
                    std::thread::spawn(move || {
                        for part in late {
                            app.show(move |app, ui| {
                                if app.search.load(SeqCst) == this {
                                    app.add_late(ui, part, kind.is_some());
                                }
                            });
                        }
                    });
                }
            },
        );
    }

    /// Ask every store for its games at the same time, each on its own: what it lists of
    /// this kind and, for the page as it opens, what is on sale and new.
    fn ask_stores(self: &Arc<Self>, kind: Option<&'static GameKind>) -> Receiver<Part> {
        let (tell, parts) = std::sync::mpsc::channel();
        let title = kind.map_or("Games", |kind| kind.title); // (not shown)
        let most = if kind.is_some() { MOST } else { EACH };
        for &store in crate::stores(self.platform.os) {
            let (app, tell) = (self.clone(), tell.clone());
            std::thread::spawn(move || {
                // (Of what Flathub has installed most, two in three are left out below.)
                let ask = if store == SourceKind::Flathub { most.max(FROM_FLATHUB) } else { most };
                let mut popular = app.catalog.category_lists_from(store, title, ask);
                popular.retain(|list| list.title != Catalog::PICKS);
                for list in &mut popular {
                    list.apps.retain(|game| !helps_games_run(game));
                    list.apps.truncate(most);
                    app.for_the_family(&mut list.apps);
                }
                let _ = tell.send(Part::Popular(store, popular));
                drop(tell);
                // (Its search needs them. After its lists, not beside them: its site is slow.)
                if store == SourceKind::FDroid {
                    app.catalog.learn_games();
                }
            });
        }
        if kind.is_none() {
            let app = self.clone();
            std::thread::spawn(move || {
                let _ = tell.send(Part::Others(app.catalog.collections(EACH)));
            });
        }
        parts
    }

    /// What came after the page was shown goes at its end, in rows of its own: nothing the
    /// person may be reaching for moves.
    fn add_late(self: &Arc<Self>, ui: &AppWindow, part: Part, open: bool) {
        let shown = self.front.lock().unwrap().clone();
        let rows = late_rows(&shown, part);
        let shelves = ui.global::<Store>().get_shelves();
        let Some(shelves) = shelves.as_any().downcast_ref::<VecModel<StoreShelf>>() else { return };
        let games: Vec<AppSummary> = rows.iter().flat_map(|(_, games)| games).cloned().collect();
        for (name, games) in rows {
            shelves.push(self.shelf(name, games.clone(), open));
            self.front.lock().unwrap().shelves.push((name, games));
        }
        let ids: HashSet<AppId> = games.iter().map(|game| game.id.clone()).collect();
        self.job(
            move |app| app.learn_extras(&games, &[]),
            move |app, ui, ()| {
                let front = app.front.lock().unwrap().clone();
                app.front_changed(ui, &front, &|game| ids.contains(&game.id));
            },
        );
    }

    fn front_of(&self, (mut popular, others): (Vec<Section>, Vec<Section>), whole: bool) -> Front {
        stores_in_order(&mut popular);
        if !whole {
            let mut shelves = sorted(&popular, &[]);
            let own = UNDER_THEIR_NAME.map(SourceKind::label);
            shelves.retain(|(name, _)| ["Popular now", NEW_ON_EPIC].contains(name) || own.contains(name));
            return Front { picks: Vec::new(), shelves };
        }
        let mine = |id: &AppId| self.game(&id.to_string()).is_some();
        let listed = in_turn(&popular);
        Front { picks: picks(&listed, &mine, now_unix() / 86_400), shelves: sorted(&popular, &others) }
    }

    /// Who can play each game; and of today's picks also what players call them, how they are
    /// liked lately and how long they are cheaper. (Steam says the first of many at once, and
    /// keeps it; the rest is asked game by game, so only for those few.)
    pub(crate) fn learn_extras(&self, games: &[AppSummary], picks: &[AppId]) {
        let mut learnt: HashMap<AppId, Extra> = HashMap::new();
        if self.demo {
            for game in games {
                learnt.insert(game.id.clone(), crate::demo::extra(&game.id));
            }
        } else {
            let known = |id: &AppId| self.extras.lock().unwrap().contains_key(id);
            let ids: Vec<u32> = games
                .iter()
                .filter(|game| game.id.source == SourceKind::Steam && !known(&game.id))
                .filter_map(|game| game.id.key.parse().ok())
                .collect();
            let kept = self.dirs.cache.join("steam-store-titles.json"); // (not shown)
            for title in steam_titles::of(self.catalog.http().as_ref(), &kept, &ids, &|| true) {
                let id = AppId::new(SourceKind::Steam, title.id.to_string());
                learnt.insert(id, Extra { players: title.players, ..Default::default() });
            }
            let told: Vec<(AppId, Vec<String>, String, Standing)> = std::thread::scope(|scope| {
                let ask = |id: &AppId| {
                    // (GOG's list says no more of a game than which systems it is for.)
                    let gog = id.source == SourceKind::Gog;
                    let about = gog.then(|| self.catalog.source_summary(id).ok()).flatten();
                    let about = about.map(|game| game.summary).unwrap_or_default();
                    (id.clone(), self.catalog.tags_of(id), about, self.catalog.standing(id, i18n::language()))
                };
                let asked: Vec<_> = picks.iter().map(|id| scope.spawn(move || ask(id))).collect();
                asked.into_iter().filter_map(|asked| asked.join().ok()).collect()
            });
            for (id, tags, about, standing) in told {
                let players = learnt.get(&id).map_or_else(|| self.extra(&id).players, |extra| extra.players);
                learnt.insert(id, Extra { players, tags, about, standing, page: None });
            }
            learnt.extend(self.read_pages(games));
        }
        self.extras.lock().unwrap().extend(learnt);
    }

    /// In family mode, only what suits the age: Google Play says how old a game is for on
    /// its own page alone, so those are read before any of them is shown. (One whose page
    /// did not come stays, as every game without a rating does.)
    pub(crate) fn for_the_family(&self, games: &mut Vec<AppSummary>) {
        let policy = Family::open(&self.files.library).policy();
        if policy.family_mode && games.iter().any(|game| game.id.source == SourceKind::GooglePlay) {
            let pages = self.read_pages(games);
            self.extras.lock().unwrap().extend(pages);
            games.retain(|game| self.extra(&game.id).page.is_none_or(|page| suits(&policy, &page)));
        }
    }

    /// The pages of those games whose list says next to nothing of them, a few at a time.
    /// (Kept on the device for a while, as everything fetched is.)
    fn read_pages(&self, games: &[AppSummary]) -> Vec<(AppId, Extra)> {
        let bare = |game: &&AppSummary| game.id.source == SourceKind::GooglePlay && self.extra(&game.id).page.is_none();
        let mut seen = HashSet::new();
        let ids: Vec<&AppId> = games.iter().filter(bare).map(|game| &game.id).filter(|id| seen.insert(*id)).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|scope| {
            let read = || {
                let mut found = Vec::new();
                while let Some(id) = ids.get(next.fetch_add(1, SeqCst)) {
                    if let Ok(page) = self.catalog.source_summary(id) {
                        found.push(((*id).clone(), Extra { page: Some(page), ..Default::default() }));
                    }
                }
                found
            };
            let hands: Vec<_> = (0..4).map(|_| scope.spawn(read)).collect();
            hands.into_iter().filter_map(|hand| hand.join().ok()).flatten().collect()
        })
    }

    /// Flathub's stars, which come from a service of their own. (Nothing of Flathub's is
    /// shown on Android.)
    pub(crate) fn load_ratings(&self) {
        if self.platform.os != Os::Android && self.asks(crumpet_fetch::switches::RATINGS) {
            self.catalog.load_ratings(&self.dirs.cache);
        }
    }

    pub(crate) fn extra(&self, id: &AppId) -> Extra {
        self.extras.lock().unwrap().get(id).cloned().unwrap_or_default()
    }

    pub(crate) fn shelf(self: &Arc<Self>, name: &str, games: Vec<AppSummary>, open: bool) -> StoreShelf {
        let rows = Rows { app: Arc::downgrade(self), games, changed: ModelNotify::default() };
        StoreShelf { title: i18n::tr(name).into(), games: ModelRc::new(rows), open }
    }

    fn show_front(self: &Arc<Self>, ui: &AppWindow, front: Front, open: bool) {
        let store = ui.global::<Store>();
        *self.front.lock().unwrap() = front.clone();
        store.set_day_at(0);
        let picks: Vec<DayPick> = front.picks.iter().map(|game| self.day_pick(game)).collect();
        store.set_day_picks(ModelRc::new(VecModel::from(picks)));
        let shelves: Vec<StoreShelf> =
            front.shelves.into_iter().map(|(name, games)| self.shelf(name, games, open)).collect();
        store.set_shelves(ModelRc::new(VecModel::from(shelves)));
        for (at, game) in front.picks.iter().enumerate() {
            let id = game.id.to_string();
            self.wide_picture(vec![game.id.clone()], move |ui, picture| {
                let picks = ui.global::<Store>().get_day_picks();
                // (Other games may be there by now.)
                let Some(pick) = picks.row_data(at).filter(|pick| pick.game.id == id.as_str()) else { return };
                let has_wide = picture.is_some();
                picks.set_row_data(at, DayPick { wide: picture.unwrap_or_default(), has_wide, ..pick });
            });
        }
    }

    fn day_pick(self: &Arc<Self>, game: &AppSummary) -> DayPick {
        let extra = self.extra(&game.id);
        let tags: Vec<slint::SharedString> = extra.tags.iter().take(4).map(|tag| tag.into()).collect();
        let mut row = self.row(game);
        if !extra.about.is_empty() {
            row.summary = extra.about.into();
        }
        let (lately, lately_tone) = crate::choose::lately(game, &extra.standing);
        let cheaper = extra.standing.sale_ends.filter(|_| game.discount.is_some());
        DayPick {
            game: row,
            tags: ModelRc::new(VecModel::from(tags)),
            wide: Default::default(),
            has_wide: false,
            lately: lately.into(),
            lately_tone,
            ends: crate::choose::ends(cheaper, now_unix()).into(),
        }
    }

    /// What was learnt of the games since they were shown; and those to play with others,
    /// in a row at the end, where nothing moves for it.
    fn show_extras(self: &Arc<Self>, ui: &AppWindow, whole: bool) {
        let front = self.front.lock().unwrap().clone();
        self.front_changed(ui, &front, &|_| true);
        let mut seen = HashSet::new();
        let together = |game: &AppSummary| {
            let players = self.extra(&game.id).players;
            players.together || players.same_screen
        };
        let mut games: Vec<AppSummary> = front.shelves.iter().flat_map(|(_, games)| games).cloned().collect();
        games.retain(|game| together(game) && seen.insert(plain_name(&game.name).to_lowercase()));
        games.truncate(MOST);
        if whole && games.len() >= FEWEST {
            let shelves = ui.global::<Store>().get_shelves();
            if let Some(shelves) = shelves.as_any().downcast_ref::<VecModel<StoreShelf>>() {
                shelves.push(self.shelf("To play together", games.clone(), false)); // (not shown)
                self.front.lock().unwrap().shelves.push(("To play together", games));
            }
        }
    }

    /// Say again what is shown of these games.
    fn front_changed(self: &Arc<Self>, ui: &AppWindow, front: &Front, which: &dyn Fn(&AppSummary) -> bool) {
        let store = ui.global::<Store>();
        let picks = store.get_day_picks();
        for (at, game) in front.picks.iter().enumerate().filter(|(_, game)| which(game)) {
            if let Some(pick) = picks.row_data(at) {
                picks.set_row_data(at, DayPick { wide: pick.wide, has_wide: pick.has_wide, ..self.day_pick(game) });
            }
        }
        for shelf in store.get_shelves().iter() {
            changed(&shelf, which);
        }
    }

    pub(crate) fn front_picture_came(self: &Arc<Self>, ui: &AppWindow, address: &str) {
        let front = self.front.lock().unwrap().clone();
        self.front_changed(ui, &front, &|game| game.icon_url.as_deref() == Some(address));
    }

    /// The same page, in another language, or once the person has other games.
    pub(crate) fn show_front_again(self: &Arc<Self>, ui: &AppWindow) {
        self.show_kinds(ui);
        self.show_gifts(ui);
        let front = self.front.lock().unwrap().clone();
        self.front_changed(ui, &front, &|_| true);
        let shelves = ui.global::<Store>().get_shelves();
        for (at, (name, _)) in front.shelves.iter().enumerate() {
            if let Some(shelf) = shelves.row_data(at) {
                shelves.set_row_data(at, StoreShelf { title: i18n::tr(name).into(), ..shelf });
            }
        }
    }

    /// All of a row, or its beginning again.
    pub(crate) fn open_shelf(&self, at: i32) {
        let Some(ui) = self.ui.upgrade() else { return };
        match at {
            // (All that is given away, which its banner opened.)
            -3 => return ui.global::<Store>().set_gifts_open(false),
            // (And those on a game's own page.)
            -4 => return self.turn_add_ons(&ui, false),
            -5 => return self.turn_add_ons(&ui, true),
            ..0 => return self.turn_alike(&ui),
            _ => {}
        }
        let shelves = ui.global::<Store>().get_shelves();
        if let Some(shelf) = shelves.row_data(at as usize) {
            shelves.set_row_data(at as usize, StoreShelf { open: !shelf.open, ..shelf });
        }
    }
}

impl Front {
    pub fn games(&self) -> impl Iterator<Item = &AppSummary> {
        self.shelves.iter().flat_map(|(_, games)| games)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crumpet_fetch::model::{Discount, Rating};

    fn game(source: SourceKind, name: &str, liked: f32) -> AppSummary {
        AppSummary {
            rating: Some(Rating { stars: liked, count: 5_000, spread: [0; 5] }),
            ..AppSummary::new(AppId::new(source, name), name)
        }
    }

    fn names(listed: &[AppSummary]) -> Vec<&str> {
        listed.iter().map(|game| game.name.as_str()).collect()
    }

    fn list(title: &str, apps: Vec<AppSummary>) -> Section {
        Section { title: title.to_string(), apps }
    }

    /// As Flathub files them, read by Crumpet Fetch as it reads its lists.
    #[test]
    fn launchers_and_emulators_are_not_shown_among_the_games() {
        let filed = |id: &str, names: &[&str]| {
            let (categories, game_kind) = crumpet_fetch::categories::map::freedesktop(names);
            AppSummary { categories, game_kind, ..AppSummary::new(AppId::new(SourceKind::Flathub, id), id) }
        };
        let launcher = ["Game", "ActionGame", "AdventureGame", "Simulation", "PackageManager"];
        for helper in [
            filed("org.example.Launcher", &launcher),
            filed("org.example.Emulator", &["Game", "Emulator"]),
            filed("org.example.Shop", &["Game", "LauncherStore"]),
            filed("org.scummvm.ScummVM", &["Game", "AdventureGame", "RolePlaying"]),
        ] {
            assert!(helps_games_run(&helper), "{}", helper.id.key);
        }
        assert!(!helps_games_run(&filed("org.example.Quest", &["Game", "AdventureGame", "RolePlaying"])));
        assert!(!helps_games_run(&game(SourceKind::Steam, "Says no kind", 4.0)), "Steam sells games alone");
    }

    #[test]
    fn in_family_mode_a_game_for_older_children_is_left_out_and_one_without_a_rating_is_not() {
        let policy = Policy { family_mode: true, adult_on_home: false, up_to_age: Some(12) };
        let rated = |min_age| AppSummary { min_age, ..game(SourceKind::GooglePlay, "Moss", 4.0) };
        assert_eq!([None, Some(10), Some(13)].map(|age| suits(&policy, &rated(age))), [true, true, false]);
        assert!(!suits(&Policy { up_to_age: None, ..policy }, &AppSummary { adult: true, ..rated(None) }));
    }

    /// One slow store does not hold back the others, and what it has comes in a row of its
    /// own at the end.
    #[test]
    fn a_slow_store_is_not_waited_for_and_comes_at_the_end() {
        let popular = |store, name| Part::Popular(store, vec![list("popular", vec![game(store, name, 4.0)])]);
        let (tell, parts) = std::sync::mpsc::channel();
        tell.send(Part::Popular(SourceKind::Gog, Vec::new())).unwrap();
        tell.send(popular(SourceKind::GooglePlay, "Lantern")).unwrap();
        let came = in_time(&parts, Duration::from_millis(30), Duration::from_secs(30));
        assert_eq!(came.len(), 2, "the store that has not answered is left for later");
        let shown = Front {
            picks: Vec::new(),
            shelves: vec![("Popular now", vec![game(SourceKind::GooglePlay, "Lantern", 4.0)])],
        };
        let late = vec![list(
            "popular",
            vec![game(SourceKind::FDroid, "lantern", 4.0), game(SourceKind::FDroid, "Moss", 4.0)],
        )];
        let rows = late_rows(&shown, Part::Popular(SourceKind::FDroid, late));
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].0, names(&rows[0].1)), ("F-Droid", vec!["Moss"]), "not what is there already");
        // The largest store is waited for longer than the others are.
        let (tell, parts) = std::sync::mpsc::channel();
        tell.send(popular(SourceKind::FDroid, "Moss")).unwrap();
        let slow = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            tell.send(popular(SourceKind::GooglePlay, "Lantern")).unwrap();
        });
        assert_eq!(in_time(&parts, Duration::ZERO, Duration::from_secs(30)).len(), 2);
        slow.join().unwrap();
        // But not for ever.
        let (tell, parts) = std::sync::mpsc::channel();
        tell.send(popular(SourceKind::FDroid, "Moss")).unwrap();
        assert_eq!(in_time(&parts, Duration::ZERO, Duration::from_millis(30)).len(), 1);
        drop(tell);
        // Where nobody has answered in time, the first with a game is waited for.
        let (tell, parts) = std::sync::mpsc::channel();
        let slow = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            tell.send(popular(SourceKind::Steam, "Moss")).unwrap();
        });
        assert_eq!(in_time(&parts, Duration::ZERO, Duration::ZERO).len(), 1);
        slow.join().unwrap();
        // And where none answers at all, that is the end of it.
        let (tell, parts) = std::sync::mpsc::channel();
        drop(tell);
        assert!(in_time(&parts, Duration::ZERO, Duration::ZERO).is_empty());
    }

    #[test]
    fn todays_picks_are_well_liked_not_the_persons_and_others_tomorrow() {
        let listed: Vec<AppSummary> = (0..14)
            .map(|n| match n {
                0 => game(SourceKind::Steam, "disliked", 2.0),
                1 => game(SourceKind::Flathub, "without a wide picture", 5.0),
                2 => game(SourceKind::Steam, "mine", 5.0),
                n => game(SourceKind::Gog, &format!("game {n}"), 4.5),
            })
            .collect();
        let on = |day| -> Vec<String> {
            let mine = |id: &AppId| id.key == "mine";
            picks(&listed, &mine, day).into_iter().map(|game| game.name).collect()
        };
        assert_eq!(on(0), ["game 3", "game 4", "game 5", "game 6", "game 7"]);
        assert_eq!(on(1), ["game 8", "game 9", "game 10", "game 11", "game 12"]);
        assert_eq!(on(2)[..2], ["game 13", "game 3"], "round again from the start");
        assert!(picks(&[], &|_| false, 9).is_empty());
        assert_eq!(picks(&listed[..4], &|_| false, 9).len(), 2, "never the same one twice");
    }

    #[test]
    fn the_rows_hold_each_game_once_and_what_is_cheapest_leads_the_sale() {
        let cheaper = |name: &str, percent: u8| AppSummary {
            discount: Some(Discount { percent, was: "$20".into() }),
            ..game(SourceKind::Steam, name, 4.0)
        };
        let popular = [
            Section {
                title: "Top sellers on Steam".into(),
                apps: vec![cheaper("A", 20), game(SourceKind::Steam, "B", 4.0)],
            },
            Section {
                title: "Best sellers on GOG".into(),
                apps: vec![game(SourceKind::Gog, "b", 4.0), game(SourceKind::Gog, "C", 4.0)],
            },
        ];
        let others = [
            Section { title: "On sale".into(), apps: vec![cheaper("A", 20), cheaper("D", 75), cheaper("E", 50)] },
            Section { title: "New on Steam".into(), apps: vec![game(SourceKind::Steam, "F", 4.0)] },
            Section { title: "Trending on Flathub".into(), apps: vec![game(SourceKind::Flathub, "An editor", 4.0)] },
        ];
        let shelves = sorted(&popular, &others);
        assert_eq!(shelves.iter().map(|(name, _)| *name).collect::<Vec<_>>(), ["Popular now", "On sale"]);
        assert_eq!(names(&shelves[0].1), ["A", "b", "C"], "B is there from GOG already");
        assert_eq!(names(&shelves[1].1), ["D", "E", "A"]);
        let free: Vec<AppSummary> = (0..9).map(|n| game(SourceKind::Flathub, &format!("game {n}"), 4.0)).collect();
        let mut popular = vec![Section { title: "Popular on Flathub".into(), apps: free }];
        let rows = |popular: &[Section]| sorted(popular, &[]).iter().map(|(name, _)| *name).collect::<Vec<_>>();
        assert_eq!(rows(&popular), ["Popular now"], "not the same row twice");
        popular[0].apps.push(cheaper("A", 20));
        assert_eq!(rows(&popular), ["Popular now", "Free of charge"]);
        // F-Droid does not know what is popular, so it is not said of its games.
        let theirs = vec![game(SourceKind::FDroid, "GAME 1", 4.0), game(SourceKind::FDroid, "Moss", 4.0)];
        popular.push(Section { title: "As F-Droid's website lists them".into(), apps: theirs });
        let shelves = sorted(&popular, &[]);
        assert_eq!(shelves.last().map(|(name, games)| (*name, names(games))), Some(("F-Droid", vec!["Moss"])));
    }

    #[test]
    fn what_is_new_on_epic_is_not_called_popular_nor_what_is_only_free() {
        let list = |title: &str, apps: Vec<AppSummary>| Section { title: title.into(), apps };
        let popular = [
            list("Top sellers on Steam", (0..5).map(|n| game(SourceKind::Steam, &format!("game {n}"), 4.5)).collect()),
            list("Games", ["Game 1", "Tide", "Reed", "Loom"].map(|name| game(SourceKind::Epic, name, 0.0)).into()),
            list("Games", ["Game 2", "Moss"].map(|name| game(SourceKind::FreeToGame, name, 0.0)).into()),
        ];
        let shelves = sorted(&popular, &[]);
        let rows: Vec<(&str, Vec<&str>)> = shelves.iter().map(|(name, games)| (*name, names(games))).collect();
        assert_eq!(rows[0].1.len(), 5);
        assert_eq!(rows[1..], [(NEW_ON_EPIC, vec!["Tide", "Reed", "Loom"]), ("FreeToGame", vec!["Moss"])]);
    }
}
