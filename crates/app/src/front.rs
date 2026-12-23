//! The store page as it opens: a few games picked for today, then rows of what is popular,
//! cheaper for now, new, and good to play together. Or, once a kind of game is chosen, what
//! is popular of that kind.
//!
//! The stores are asked for lists they keep anyway; what is picked from them is decided
//! here, on this device, and the same for everyone on the same day.

use crate::{i18n, App, AppWindow, DayPick, Store, StoreRow, StoreShelf};
use crumpet_fetch::catalog::Catalog;
use crumpet_fetch::categories::GAME_KINDS;
use crumpet_fetch::index::Section;
use crumpet_fetch::library::now_unix;
use crumpet_fetch::meta::plain_name;
use crumpet_fetch::model::{AppId, AppSummary, SourceKind};
use crumpet_fetch::platform::Os;
use crumpet_fetch::steam_titles::{self, Players};
use slint::{ComponentHandle, Model, ModelNotify, ModelRc, ModelTracker, VecModel};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Weak};

/// How many of each store's own list are asked for.
const EACH: usize = 16;
/// The most in a row, all of it shown.
const MOST: usize = 24;
/// Fewer than this are no row of their own.
const FEWEST: usize = 3;
/// How many are picked each day.
const PICKS: usize = 5;

/// What the stores' lists hold, sorted into rows.
#[derive(Debug, Clone, Default)]
pub(crate) struct Front {
    pub picks: Vec<AppSummary>,
    /// Each with its name, in English.
    pub shelves: Vec<(&'static str, Vec<AppSummary>)>,
}

/// What is asked about the games of a page once they are shown.
#[derive(Debug, Clone, Default)]
pub(crate) struct Extra {
    pub players: Players,
    pub tags: Vec<String>,
    /// The game in a line, where its store's list has none.
    pub about: String,
    /// What its own page says of it, where its store's list gives a name and a picture only
    /// (Google Play's).
    pub page: Option<AppSummary>,
}

/// The stores in the order their games are shown in: those with the most to choose from
/// first, so that a page does not open on what few have heard of.
fn stores_in_order(lists: &mut [Section]) {
    let place = |list: &Section| match list.apps.first().map(|game| game.id.source) {
        Some(SourceKind::Steam | SourceKind::GooglePlay) => 0,
        Some(SourceKind::Gog) => 1,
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

/// Today's few: well liked by many, each at a store that has a wide picture of it, and none
/// the person has. Another day begins further down the list.
pub(crate) fn picks(listed: &[AppSummary], mine: &dyn Fn(&AppId) -> bool, day: u64) -> Vec<AppSummary> {
    let good = |game: &&AppSummary| {
        let liked = game.rating.is_some_and(|rating| rating.stars >= 4.0 && rating.count >= 100);
        liked && matches!(game.id.source, SourceKind::Steam | SourceKind::Gog) && !mine(&game.id)
    };
    let good: Vec<&AppSummary> = listed.iter().filter(good).collect();
    let from = (day as usize).wrapping_mul(PICKS) % good.len().max(1);
    good.iter().cycle().skip(from).take(good.len().min(PICKS)).map(|game| (*game).clone()).collect()
}

/// The rows of the page. `popular` is each store's own list of what sells or is installed
/// most; `others` are its lists of what is on sale and what is new.
pub(crate) fn sorted(popular: &[Section], others: &[Section]) -> Vec<(&'static str, Vec<AppSummary>)> {
    let popular = in_turn(popular);
    let named = |title: &str| {
        let list: Vec<Section> = others.iter().filter(|list| list.title == title).cloned().collect();
        in_turn(&list)
    };
    let of = |wanted: fn(&AppSummary) -> bool| popular.iter().filter(move |game| wanted(game)).cloned();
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
        ("Free of charge", of(free).collect()),
    ];
    shelves.retain(|(_, games)| games.len() >= FEWEST);
    if !popular.is_empty() {
        shelves.insert(0, ("Popular now", popular));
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
        let kinds = GAME_KINDS.iter().filter(|kind| kind.key != "launchers").map(|kind| kind.title);
        let names: Vec<slint::SharedString> =
            std::iter::once("All").chain(kinds).map(|name| i18n::tr(name).into()).collect();
        ui.global::<Store>().set_kinds(ModelRc::new(VecModel::from(names)));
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
        self.job(
            move |app| match (app.demo, kind) {
                (true, kind) => app.front_of(crate::demo::lists(kind.map(|kind| kind.key)), kind.is_none()),
                (false, kind) => {
                    // (Flathub's come from a service of their own.)
                    app.catalog.load_ratings(&app.dirs.cache);
                    let title = kind.map_or("Games", |kind| kind.title); // (not shown)
                    let (popular, others) = std::thread::scope(|scope| {
                        let others = scope.spawn(|| match kind {
                            None => app.catalog.collections(EACH),
                            Some(_) => Vec::new(),
                        });
                        let mut popular = app.catalog.category_lists(title, if kind.is_some() { MOST } else { EACH });
                        popular.retain(|list| list.title != Catalog::PICKS);
                        for list in &mut popular {
                            // (Flathub lists what helps games run among them. A game says
                            // what kind it is.)
                            list.apps.retain(|game| game.id.source != SourceKind::Flathub || game.game_kind.is_some());
                        }
                        (popular, others.join().unwrap_or_default())
                    });
                    app.front_of((popular, others), kind.is_none())
                }
            },
            move |app, ui, front| {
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
            },
        );
    }

    fn front_of(&self, (mut popular, others): (Vec<Section>, Vec<Section>), whole: bool) -> Front {
        stores_in_order(&mut popular);
        if !whole {
            let games = in_turn(&popular);
            return Front { picks: Vec::new(), shelves: vec![("Popular now", games)] };
        }
        let mine = |id: &AppId| self.game(&id.to_string()).is_some();
        let listed = in_turn(&popular);
        Front { picks: picks(&listed, &mine, now_unix() / 86_400), shelves: sorted(&popular, &others) }
    }

    /// Who can play each game, and what players call today's picks. (Steam says the first of
    /// many at once, and keeps it; the second is asked game by game, so only for those few.)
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
            let told: Vec<(AppId, Vec<String>, String)> = std::thread::scope(|scope| {
                let ask = |id: &AppId| {
                    // (GOG's list says no more of a game than which systems it is for.)
                    let gog = id.source == SourceKind::Gog;
                    let about = gog.then(|| self.catalog.source_summary(id).ok()).flatten();
                    (id.clone(), self.catalog.tags_of(id), about.map(|game| game.summary).unwrap_or_default())
                };
                let asked: Vec<_> = picks.iter().map(|id| scope.spawn(move || ask(id))).collect();
                asked.into_iter().filter_map(|asked| asked.join().ok()).collect()
            });
            for (id, tags, about) in told {
                let players = learnt.get(&id).map_or_else(|| self.extra(&id).players, |extra| extra.players);
                learnt.insert(id, Extra { players, tags, about, page: None });
            }
            learnt.extend(self.read_pages(games));
        }
        self.extras.lock().unwrap().extend(learnt);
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
        if self.platform.os != Os::Android {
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
        DayPick { game: row, tags: ModelRc::new(VecModel::from(tags)), wide: Default::default(), has_wide: false }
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
        // (Below zero, the one on a game's own page.)
        if at < 0 {
            return self.turn_alike(&ui);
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
    }
}
