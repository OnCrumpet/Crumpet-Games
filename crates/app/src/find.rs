//! Finding a game to get: one search across the stores, each game once.

use crate::pictures::Order as PictureOrder;
use crate::shelf::marks;
use crate::{i18n, App, AppWindow, Store, StoreRow};
use crumpet_fetch::catalog::Catalog;
use crumpet_fetch::model::{AppId, AppSummary, Rating, SourceKind};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

/// How well liked it is, as its store says it: a share of people at Steam, stars
/// elsewhere.
pub(crate) fn liked(store: SourceKind, rating: &Rating) -> String {
    match store {
        SourceKind::Steam => format!("{}%", (rating.stars * 20.0).round() as u32),
        _ => format!("{:.1} ★", rating.stars),
    }
}

/// The same with how many said so.
fn rating(app: &AppSummary) -> String {
    let Some(rating) = app.rating.as_ref().filter(|rating| rating.count > 0) else { return String::new() };
    format!("{} · {}", liked(app.id.source, rating), crate::choose::counted(rating.count))
}

/// What it costs, in words.
pub(crate) fn price(app: &AppSummary) -> String {
    match &app.price {
        Some(price) => i18n::tr(price),
        None if app.id.source == SourceKind::Flathub => i18n::tr("Free of charge"),
        None => String::new(),
    }
}

/// A game, rather than one of the tools and soundtracks a store also has. (Everything
/// Steam and GOG are searched for is a game; Flathub has apps of every kind.)
fn is_a_game(app: &AppSummary) -> bool {
    match app.id.source {
        SourceKind::Steam | SourceKind::Gog => true,
        _ => app.game_kind.is_some() || app.categories.contains(&"games"),
    }
}

impl App {
    /// Its store's picture of a game, where that is here.
    pub(crate) fn shop_picture(self: &Arc<Self>, app: &AppSummary) -> Option<crate::pictures::Pixels> {
        let scale = self.ui.upgrade().map_or(1.0, |ui| ui.window().scale_factor());
        let key = format!("{}-games-row", crumpet_fetch::icons::app_key(&app.id));
        self.picture(PictureOrder::tile(app.icon_url.as_deref()?, key, scale))
    }

    fn row(self: &Arc<Self>, app: &AppSummary, why: &str) -> StoreRow {
        let ids: Vec<AppId> = std::iter::once(app.id.clone()).chain(self.also_at(&app.id)).collect();
        let mine = ids.iter().find_map(|id| self.game(&id.to_string()));
        let installed = mine.as_ref().is_some_and(|game| game.installed());
        let pixels = self.shop_picture(app);
        let through_proton = app.through_proton;
        StoreRow {
            // (Play starts the copy that is here, whichever store's it is.)
            id: match (&mine, installed) {
                (Some(game), true) => game.first().id.to_string().into(),
                _ => app.id.to_string().into(),
            },
            name: app.name.as_str().into(),
            summary: app.summary.as_str().into(),
            rating: rating(app).into(),
            price: price(app).into(),
            was: app.discount.as_ref().map(|discount| discount.was.as_str()).unwrap_or_default().into(),
            // (Nobody buys a game at Flathub: there, it is only installed or not.)
            owned: mine.is_some_and(|game| game.copies.iter().any(|copy| copy.id.source != SourceKind::Flathub)),
            installed,
            runs: match (app.id.source, through_proton) {
                (_, true) => i18n::tr("Windows game, through Proton").into(),
                _ => Default::default(),
            },
            runs_well: !through_proton,
            why: i18n::tr(why).into(),
            has_picture: pixels.is_some(),
            picture: pixels.map(slint::Image::from_rgba8).unwrap_or_default(),
            stores: marks(ids.iter().map(|id| id.source)),
        }
    }

    /// The store page as it opens: what is popular, unless something was looked for.
    pub(crate) fn open_store(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<Store>();
        if !store.get_searching() && store.get_results().row_count() == 0 {
            self.find("");
        }
    }

    /// Search the stores; with no words, what is popular at each.
    pub(crate) fn find(self: &Arc<Self>, words: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        let words = words.trim().to_string();
        let popular = words.is_empty();
        let this = self.search.fetch_add(1, SeqCst) + 1;
        let store = ui.global::<Store>();
        store.set_searching(true);
        store.set_trouble(Default::default());
        self.job(
            move |app| {
                if app.demo {
                    return (crate::demo::store(&words), Vec::new());
                }
                // (Flathub's come from a service of their own.)
                app.catalog.load_ratings(&app.dirs.cache);
                if popular {
                    return (app.popular(), Vec::new());
                }
                let found = app.catalog.search(&words);
                let games = found.apps.into_iter().filter(is_a_game).take(40);
                (games.map(|game| (game, String::new())).collect(), found.errors)
            },
            move |app, ui, (found, errors)| {
                if app.search.load(SeqCst) == this {
                    ui.global::<Store>().set_popular(popular);
                    app.show_found(ui, found, errors);
                }
            },
        );
    }

    /// The first of each store's own list of what is popular, then the second of each, and
    /// so on: their numbers (sales, installs) cannot be weighed against each other.
    ///
    /// \[Flathub's own list of games was, on 2026-12-22, launchers and emulators for its first
    /// fourteen places: what does not say which kind of game it is, is left out.\]
    fn popular(&self) -> Vec<(AppSummary, String)> {
        const EACH: usize = 12;
        let mut lists = self.catalog.category_lists("Games", EACH); // (not shown)
        lists.retain(|list| list.title != Catalog::PICKS);
        let mut seen = std::collections::HashSet::new();
        let turns =
            (0..EACH).flat_map(|at| lists.iter().filter_map(move |list| Some((list.apps.get(at)?, &list.title))));
        turns
            // (Flathub lists what helps games run among them. A game says what kind it is.)
            .filter(|(game, _)| game.id.source != SourceKind::Flathub || game.game_kind.is_some())
            .filter(|(game, _)| seen.insert(crumpet_fetch::meta::plain_name(&game.name).to_lowercase()))
            .map(|(game, why)| (game.clone(), why.clone()))
            .collect()
    }

    fn show_found(self: &Arc<Self>, ui: &AppWindow, found: Vec<(AppSummary, String)>, errors: Vec<String>) {
        let store = ui.global::<Store>();
        let rows: Vec<StoreRow> = found.iter().map(|(game, why)| self.row(game, why)).collect();
        store.set_store_y(0.0);
        store.set_store_at(-1);
        store.set_results(ModelRc::new(VecModel::from(rows)));
        store.set_trouble(errors.iter().map(|e| i18n::tr(e)).collect::<Vec<_>>().join("\n").into());
        store.set_searched(true);
        store.set_searching(false);
        *self.found.lock().unwrap() = found;
    }

    /// The same games, in another language.
    pub(crate) fn show_found_again(self: &Arc<Self>, ui: &AppWindow) {
        let found = self.found.lock().unwrap().clone();
        let rows: Vec<StoreRow> = found.iter().map(|(game, why)| self.row(game, why)).collect();
        ui.global::<Store>().set_results(ModelRc::new(VecModel::from(rows)));
    }

    /// A picture that may be of something on the store page.
    pub(crate) fn found_picture_came(self: &Arc<Self>, ui: &AppWindow, address: &str) {
        let rows = ui.global::<Store>().get_results();
        let found = self.found.lock().unwrap().clone();
        for (at, (game, why)) in found.iter().enumerate().take(rows.row_count()) {
            if game.icon_url.as_deref() == Some(address) {
                rows.set_row_data(at, self.row(game, why));
            }
        }
        self.told_picture_came(ui, address);
    }

    /// A game of the store page's, as its store lists it.
    pub(crate) fn listed(&self, id: &AppId) -> Option<AppSummary> {
        self.found.lock().unwrap().iter().map(|(game, _)| game).find(|game| game.id == *id).cloned()
    }

    /// The game's own page at a store, in the browser.
    pub(crate) fn see_page(self: &Arc<Self>, id: &str) {
        let Some(id) = AppId::parse(id) else { return };
        // (GOG's pages go by a name, which only the game's entry has.)
        let page = crumpet_fetch::model::source_page(&id, "").or_else(|| self.told_page(&id));
        let (Some(page), false, Some(ui)) = (page, self.demo, self.ui.upgrade()) else { return };
        if let Err(e) = crumpet_fetch_install::install::open_url(&page) {
            self.say(&ui, &format!("Couldn't open it: {e}"), true);
        }
    }
}
