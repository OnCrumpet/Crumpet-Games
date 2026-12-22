//! Finding a game to get: one search across the stores, each game once.

use crate::pictures::Order as PictureOrder;
use crate::shelf::marks;
use crate::{i18n, App, AppWindow, Store, StoreRow, STORES};
use crumpet_fetch::model::{AppId, AppSummary, SourceKind};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

/// How well liked it is, as its store says it: a share of people at Steam, stars
/// elsewhere, and always how many said so.
fn rating(app: &AppSummary) -> String {
    let Some(rating) = app.rating.as_ref().filter(|rating| rating.count > 0) else { return String::new() };
    let many = rating.count as usize;
    let people = match many {
        0..=999 => many.to_string(),
        1_000..=999_999 => format!("{}k", many / 1_000),
        _ => format!("{:.1}M", many as f32 / 1e6),
    };
    let liked = match app.id.source {
        SourceKind::Steam => format!("{}%", (rating.stars * 20.0).round() as u32),
        _ => format!("{:.1} ★", rating.stars),
    };
    format!("{liked} · {}", crumpet_kit::i18n::trn_shown("{n} review", "{n} reviews", many, &people))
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
    fn row(&self, app: &AppSummary, why: &str) -> StoreRow {
        let copies: Vec<AppSummary> = self.catalog.elsewhere(app);
        let ids: Vec<String> = std::iter::once(app).chain(&copies).map(|copy| copy.id.to_string()).collect();
        let mine = ids.iter().find_map(|id| self.game(id));
        let installed = mine.as_ref().is_some_and(|game| game.installed());
        let pixels = app.icon_url.as_deref().and_then(|address| self.pictures.get(address));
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
            price: match &app.price {
                Some(price) => i18n::tr(price).into(),
                None if app.id.source == SourceKind::Flathub => i18n::tr("Free of charge").into(),
                None => Default::default(),
            },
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
            stores: marks(std::iter::once(app).chain(&copies).map(|a| a.id.source).filter(|s| STORES.contains(s))),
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
                if popular {
                    return (app.catalog.top_this_week(30), Vec::new());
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

    fn show_found(self: &Arc<Self>, ui: &AppWindow, found: Vec<(AppSummary, String)>, errors: Vec<String>) {
        let store = ui.global::<Store>();
        let rows: Vec<StoreRow> = found.iter().map(|(game, why)| self.row(game, why)).collect();
        store.set_results(ModelRc::new(VecModel::from(rows)));
        store.set_trouble(errors.iter().map(|e| i18n::tr(e)).collect::<Vec<_>>().join("\n").into());
        store.set_searched(true);
        store.set_searching(false);
        let orders = found
            .iter()
            .filter_map(|(game, _)| {
                let key = format!("{}-games-row", crumpet_fetch::icons::app_key(&game.id));
                Some(PictureOrder::tile(game.icon_url.as_deref()?, key))
            })
            .collect();
        *self.found.lock().unwrap() = found;
        self.fetch(orders, |app, address| {
            let address = address.to_string();
            app.show(move |app, ui| {
                let rows = ui.global::<Store>().get_results();
                let found = app.found.lock().unwrap().clone();
                for (at, (game, why)) in found.iter().enumerate() {
                    if game.icon_url.as_deref() == Some(&address) && at < rows.row_count() {
                        rows.set_row_data(at, app.row(game, why));
                    }
                }
            });
        });
    }

    /// The game's own page at its store, in the browser, until Crumpet Games has one.
    pub(crate) fn see_page(self: &Arc<Self>, id: &str) {
        let page = AppId::parse(id).and_then(|id| crumpet_fetch::model::source_page(&id, ""));
        let (Some(page), false, Some(ui)) = (page, self.demo, self.ui.upgrade()) else { return };
        if let Err(e) = crumpet_fetch_install::install::open_url(&page) {
            self.say(&ui, &format!("Couldn't open it: {e}"), true);
        }
    }
}
