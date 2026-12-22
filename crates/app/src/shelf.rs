//! The games the person has, as cards: on Play, in the library, and on a page each.

use crate::pictures::Order as PictureOrder;
use crate::{i18n, App, AppWindow, GameCard, Page, Store, StoreMark, STORES};
use crumpet_fetch::games::{self, Game, Order, Wanted, Who};
use crumpet_fetch::icons::app_key;
use crumpet_fetch::library::now_unix;
use crumpet_fetch::model::{AppId, SourceKind};
use crumpet_fetch::source::steam;
use crumpet_fetch::steam_titles::Players;
use crumpet_fetch_accounts::my_games;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::sync::Arc;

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
fn hue(store: SourceKind) -> i32 {
    match store {
        SourceKind::Flathub => 2,
        SourceKind::Steam => 15,
        SourceKind::Gog => 18,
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
    let marks: Vec<StoreMark> =
        seen.iter().map(|store| StoreMark { name: store.label().into(), hue: hue(*store) }).collect();
    ModelRc::new(VecModel::from(marks))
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

/// The line under a game's name.
fn note(game: &Game) -> String {
    match (game.installed(), long(game.played())) {
        (_, played) if !played.is_empty() => i18n::tr(&format!("{played} played")),
        (true, _) => i18n::tr("Not played yet"),
        (false, _) => i18n::tr("Not installed"),
    }
}

/// Who can play it, in a line.
fn who_plays(players: Players) -> String {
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

impl App {
    fn card(&self, game: &Game) -> GameCard {
        let (address, tall) = game.picture();
        let pixels = self.pictures.get(address);
        GameCard {
            id: game.first().id.to_string().into(),
            name: game.name().into(),
            note: note(game).into(),
            installed: game.installed(),
            has_picture: pixels.is_some(),
            picture: pixels.map(slint::Image::from_rgba8).unwrap_or_default(),
            tall,
            stores: marks(game.copies.iter().map(|copy| copy.id.source)),
        }
    }

    fn cards<'a>(&self, games: impl IntoIterator<Item = &'a Game>) -> ModelRc<GameCard> {
        ModelRc::new(VecModel::from(games.into_iter().map(|game| self.card(game)).collect::<Vec<_>>()))
    }

    /// Find out which games the person has: what is known already at once, then what the
    /// stores have to be asked.
    pub(crate) fn look(self: &Arc<Self>) {
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Store>().set_looking(true);
            ui.global::<Store>().set_stores(marks(STORES));
        }
        self.job(
            |app| {
                let known = app.all_games(&|| false);
                app.show(move |app, ui| app.have(ui, known));
                app.all_games(&|| true)
            },
            |app, ui, all| {
                app.have(ui, all);
                ui.global::<Store>().set_looked(true);
                ui.global::<Store>().set_looking(false);
            },
        );
    }

    fn all_games(&self, going: &dyn Fn() -> bool) -> Vec<Game> {
        if self.demo {
            return games::joined(crate::demo::copies(now_unix()));
        }
        self.catch_up();
        let library = self.library.lock().unwrap().0.clone();
        let os = self.platform.os;
        let places = my_games::Places {
            steam: library.steam.as_ref(),
            gog: library.gog.as_ref(),
            library: &library.library,
            flatpak_roots: &self.dirs.flatpak_roots,
            steam_roots: &steam::roots(os),
            steam_libraries: &steam::default_libraries(os),
            steam_played: &self.dirs.config.join("steam-played.json"),
            cache: &self.dirs.cache,
        };
        games::joined(my_games::copies(&places, self.catalog.http().as_ref(), going))
    }

    fn have(self: &Arc<Self>, ui: &AppWindow, all: Vec<Game>) {
        let orders = all
            .iter()
            .map(|game| {
                let (address, tall) = game.picture();
                let kind = if tall { "cover" } else { "logo" };
                PictureOrder::tile(address, format!("{}-games-{kind}", app_key(&game.first().id)))
            })
            .collect();
        *self.games.lock().unwrap() = all;
        self.show_games(ui);
        self.fetch(orders, |app, address| {
            let address = address.to_string();
            app.show(move |app, ui| app.picture_came(ui, &address));
        });
    }

    /// Play's and the library's cards, made again.
    pub(crate) fn show_games(self: &Arc<Self>, ui: &AppWindow) {
        let store = ui.global::<Store>();
        let all = self.games.lock().unwrap().clone();
        let ready = games::shown(&all, &Wanted { installed: true, ..Wanted::default() }, Order::Recent);
        store.set_ready(self.cards(ready.iter().copied()));
        let last = ready.first().filter(|game| game.last() > 0);
        store.set_has_last(last.is_some());
        if let Some(last) = last {
            store.set_last(self.card(last));
            let shown = last.first().id.to_string();
            self.wide_picture(last, move |ui, picture| {
                let store = ui.global::<Store>();
                // (Another game may have been played since.)
                if store.get_last().id != shown.as_str() {
                    return;
                }
                store.set_last_has_wide(picture.is_some());
                store.set_last_wide(picture.unwrap_or_default());
            });
        }
        store.set_total(all.len() as i32);
        self.show_library(ui, &all);
        let open = store.get_game();
        if let Some(game) = all.iter().find(|game| store.get_game_open() && has(game, &open.id)) {
            self.show_game(ui, game);
        }
    }

    fn show_library(&self, ui: &AppWindow, all: &[Game]) {
        let store = ui.global::<Store>();
        let (wanted, order) = self.wanted.lock().unwrap().clone();
        store.set_games(self.cards(games::shown(all, &wanted, order)));
        store.set_only_installed(wanted.installed);
        store.set_store(wanted.source.and_then(|of| STORES.iter().position(|s| *s == of)).map_or(-1, |at| at as i32));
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
            self.show_library(&ui, &all);
        }
    }

    /// Put a picture that has come on the cards it is for, leaving the rest as they are.
    fn picture_came(&self, ui: &AppWindow, address: &str) {
        let store = ui.global::<Store>();
        let games = self.games.lock().unwrap().clone();
        for game in games.iter().filter(|game| game.picture().0 == address) {
            let id = game.first().id.to_string();
            for cards in [store.get_ready(), store.get_games()] {
                if let Some(at) = cards.iter().position(|card| card.id == id.as_str()) {
                    cards.set_row_data(at, self.card(game));
                }
            }
            if store.get_last().id == id.as_str() {
                store.set_last(self.card(game));
            }
            if store.get_picked().id == id.as_str() {
                store.set_picked(self.card(game));
            }
            if store.get_game().id == id.as_str() {
                store.set_game(self.card(game));
            }
        }
    }

    /// The store's wide picture of a game, now or when it is here; none where no store
    /// of it has one.
    fn wide_picture(self: &Arc<Self>, game: &Game, show: impl Fn(&AppWindow, Option<slint::Image>) + Send + 'static) {
        let ids: Vec<AppId> = game.copies.iter().map(|copy| copy.id.clone()).collect();
        self.job(
            move |app| {
                ids.iter().find_map(|id| {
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
            ui.global::<Store>().set_game_open(false);
            ui.global::<Store>().set_page(page);
            if page == Page::Store {
                self.open_store();
            }
        }
    }

    /// One of the installed games, and not the one offered just before.
    pub(crate) fn pick(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<Store>();
        let ready: Vec<GameCard> = store.get_ready().iter().collect();
        let before = store.get_picked().id;
        let others: Vec<&GameCard> = ready
            .iter()
            .filter(|card| card.id != before && (card.id != store.get_last().id || ready.len() < 3))
            .collect();
        // (The clock is chance enough for this.)
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.subsec_nanos());
        if let Some(card) = others.get((now / 1000) as usize % others.len().max(1)) {
            store.set_picked((*card).clone());
            store.set_has_picked(true);
        }
    }

    pub(crate) fn game(&self, id: &str) -> Option<Game> {
        self.games.lock().unwrap().iter().find(|game| has(game, id)).cloned()
    }

    pub(crate) fn open(self: &Arc<Self>, id: &str) {
        let (Some(ui), Some(game)) = (self.ui.upgrade(), self.game(id)) else {
            // Asked for at the start, before the games are known: once they are.
            if self.games.lock().unwrap().is_empty() {
                let id = id.to_string();
                let app = self.clone();
                slint::Timer::single_shot(std::time::Duration::from_millis(100), move || app.open(&id));
            }
            return;
        };
        let store = ui.global::<Store>();
        store.set_game_has_wide(false);
        store.set_game_open(true);
        self.show_game(&ui, &game);
        let shown = game.first().id.to_string();
        self.wide_picture(&game, move |ui, picture| {
            let store = ui.global::<Store>();
            // (Another game's page may be open by now.)
            if store.get_game().id == shown.as_str() {
                store.set_game_has_wide(picture.is_some());
                store.set_game_wide(picture.unwrap_or_default());
            }
        });
    }

    fn show_game(&self, ui: &AppWindow, game: &Game) {
        let store = ui.global::<Store>();
        store.set_game(self.card(game));
        store.set_game_who(who_plays(game.players()).into());
        store.set_game_played(long(game.played()).into());
        store.set_game_last(ago(game.last(), now_unix()).into());
        store.set_can_install(game.copies.iter().any(|copy| copy.id.source == SourceKind::Steam));
    }

    pub(crate) fn close(self: &Arc<Self>) {
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Store>().set_game_open(false);
        }
    }
}

/// Is this the game one of whose copies has this id?
pub(crate) fn has(game: &Game, id: &str) -> bool {
    game.copies.iter().any(|copy| copy.id.to_string().eq_ignore_ascii_case(id))
}
