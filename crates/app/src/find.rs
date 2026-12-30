//! Finding a game to get: one search across the stores, each game once.

use crate::marks::renewed;
use crate::pictures::Order as PictureOrder;
use crate::shelf::marks;
use crate::{i18n, App, AppWindow, Store, StoreRow};
use crumpet_fetch::model::{AppId, AppSummary, Discount, Rating, SourceKind};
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
pub(crate) fn rating(app: &AppSummary) -> String {
    let Some(rating) = app.rating.as_ref().filter(|rating| rating.count > 0) else { return String::new() };
    format!("{} · {}", liked(app.id.source, rating), crate::choose::counted(rating.count))
}

/// What it costs, in words.
pub(crate) fn price(app: &AppSummary) -> String {
    match &app.price {
        Some(price) => i18n::tr(price),
        None if crate::always_free(app.id.source) => i18n::tr("Free"),
        None => String::new(),
    }
}

/// "−50%"
pub(crate) fn off(discount: &Discount) -> String {
    match discount.percent {
        0 => String::new(),
        percent => format!("−{percent}%"),
    }
}

/// A game, rather than one of the tools and soundtracks a store also has. (Everything
/// Steam, GOG, Epic, the launchers' list and FreeToGame are searched for is a
/// game; Flathub has apps of every kind.)
pub(crate) fn is_a_game(app: &AppSummary) -> bool {
    match app.id.source {
        // (Steam says which finds are a soundtrack, a demo or an add-on.)
        SourceKind::Steam | SourceKind::Gog | SourceKind::Epic | SourceKind::Launchers | SourceKind::FreeToGame => {
            app.beside.is_none()
        }
        _ => app.game_kind.is_some() || app.categories.contains(&"games"),
    }
}

/// The games among what was found, each once whichever stores have it. (That they are one
/// is remembered by the grouping, and `App::row` names the other stores from there.)
fn each_once(found: Vec<AppSummary>) -> Vec<AppSummary> {
    let games = found.into_iter().filter(is_a_game).collect();
    crumpet_fetch::merge::group(games).into_iter().map(|game| game.lead).take(40).collect()
}

/// What of a found game the words are in, where that is not its name, which shows it by
/// itself: "Description: lamps".
fn matched(words: &str, app: &AppSummary) -> String {
    use crumpet_fetch::rank::Matched;
    match crumpet_fetch::rank::why(words, app, None) {
        None | Some(Matched::Name | Matched::Family(_)) => String::new(),
        Some(Matched::Developer) => format!("{}: {}", i18n::tr("Developer"), app.author),
        Some(Matched::Tag(kind)) => format!("{}: {}", i18n::tr("Tag"), i18n::tr(kind)),
        Some(Matched::Description(word)) => format!("{}: {word}", i18n::tr("Description")),
        // (Found by the launcher's name: "battle.net".)
        Some(Matched::Source) if app.id.source == SourceKind::Launchers => app.origin.clone().unwrap_or_default(),
        Some(Matched::Source) => i18n::tr(&format!("{}’s own search", app.id.source.label())),
    }
}

impl App {
    /// Its store's picture of a game, where that is here.
    pub(crate) fn shop_picture(self: &Arc<Self>, app: &AppSummary) -> Option<crate::pictures::Pixels> {
        let scale = self.ui.upgrade().map_or(1.0, |ui| ui.window().scale_factor());
        let key = format!("{}-games-row", crumpet_fetch::icons::app_key(&app.id));
        self.picture(PictureOrder::shop(app.icon_url.as_deref()?, key, scale))
    }

    pub(crate) fn row(self: &Arc<Self>, app: &AppSummary) -> StoreRow {
        let page = self.extra(&app.id).page;
        // (The picture stays the list's: the page may name another.)
        let page = page.map(|page| AppSummary { icon_url: app.icon_url.clone().or(page.icon_url), ..page });
        let app = page.as_ref().unwrap_or(app);
        let ids: Vec<AppId> = std::iter::once(app.id.clone()).chain(self.also_at(&app.id)).collect();
        let mine = ids.iter().find_map(|id| self.game(&id.to_string()));
        let installed = mine.as_ref().is_some_and(|game| game.installed()) || self.has_add_on(&app.id);
        // (Something for adults has no picture, and says only that it is, until it is chosen.)
        let covered = self.covers(app, mine.is_some());
        let pixels = if covered { None } else { self.shop_picture(app) };
        let through_proton = app.through_proton;
        // (Nobody buys a game at Flathub or F-Droid: there, it is only installed or not.)
        let owned =
            mine.as_ref().is_some_and(|game| game.copies.iter().any(|copy| !crate::always_free(copy.id.source)));
        let stores: Vec<SourceKind> = ids.iter().map(|id| id.source).collect();
        StoreRow {
            told: self.told(app, owned, installed, &stores).into(),
            // (Play starts the copy that is here, whichever store's it is.)
            id: match (&mine, installed) {
                (Some(game), true) if game.installed() => game.first().id.to_string().into(),
                _ => app.id.to_string().into(),
            },
            name: app.name.as_str().into(),
            summary: match covered {
                true => format!("{}. {}", i18n::tr("Adult content"), i18n::tr("Select to view")).into(),
                false => app.summary.as_str().into(),
            },
            rating: rating(app).into(),
            bare: app.icon_url.is_none(),
            price: price(app).into(),
            was: app.discount.as_ref().map(|discount| discount.was.as_str()).unwrap_or_default().into(),
            off: app.discount.as_ref().map(off).unwrap_or_default().into(),
            who: crate::shelf::who_plays(match &mine {
                Some(game) if game.players() != Default::default() => game.players(),
                _ => self.extra(&app.id).players,
            })
            .into(),
            owned,
            installed,
            runs: match (app.id.source, through_proton) {
                (_, true) => i18n::tr("Windows game, through Proton").into(),
                _ => Default::default(),
            },
            runs_well: !through_proton,
            why: Default::default(),
            has_picture: pixels.is_some(),
            picture: pixels.map(slint::Image::from_rgba8).unwrap_or_default(),
            stores: marks(stores),
        }
    }

    /// What a screen reader says of a game among others, after its name: all that is drawn
    /// there, in one breath.
    fn told(&self, app: &AppSummary, owned: bool, installed: bool, stores: &[SourceKind]) -> String {
        let mut said = vec![rating(app)];
        match (installed, owned) {
            (true, _) => said.push(i18n::tr("Installed")),
            (_, true) => said.push(i18n::tr("You have it")),
            _ => {
                said.push(price(app));
                if let Some(discount) = &app.discount {
                    said.push(off(discount));
                    said.push(i18n::tr(&format!("Usually {}", discount.was)));
                }
            }
        }
        said.extend(marks(stores.iter().copied()).iter().map(|mark| mark.name.to_string()));
        said.retain(|part| !part.is_empty());
        said.join(", ")
    }

    /// The store page: as it opens, unless something was looked for.
    pub(crate) fn open_store(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<Store>();
        if !store.get_searching() && store.get_results().row_count() == 0 && store.get_shelves().row_count() == 0 {
            self.open_front(&ui);
        }
    }

    /// Search the stores; with no words, back to the page as it opens.
    pub(crate) fn find(self: &Arc<Self>, words: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        let words = words.trim().to_string();
        // (Family mode may have been switched on in another Crumpet app: then all begins
        // anew, this search with it.)
        if self.look_at_family(&format!("store:{words}")) {
            return;
        }
        let store = ui.global::<Store>();
        store.set_kind(0);
        if words.is_empty() {
            return self.open_front(&ui);
        }
        let this = self.search.fetch_add(1, SeqCst) + 1;
        let looked_for = words.clone();
        store.set_front(false);
        store.set_searching(true);
        store.set_trouble(Default::default());
        self.job(
            move |app| {
                if app.demo {
                    return (crate::demo::store(&words), Vec::new());
                }
                app.load_ratings();
                let mut found = app.catalog.search(&words);
                // (F-Droid's search does not say which of its apps are games.)
                app.catalog.file_games(&mut found.apps);
                app.for_the_family(&mut found.apps);
                (each_once(found.apps), found.errors)
            },
            move |app, ui, (found, errors)| {
                if app.search.load(SeqCst) == this {
                    *app.looked_for.lock().unwrap() = looked_for;
                    app.show_found(ui, found, errors);
                }
            },
        );
    }

    /// The games found, each with what was found in it.
    fn found_rows(self: &Arc<Self>) -> Vec<StoreRow> {
        let found = self.found.lock().unwrap().clone();
        let words = self.looked_for.lock().unwrap().clone();
        found.iter().map(|game| StoreRow { why: matched(&words, game).into(), ..self.row(game) }).collect()
    }

    fn show_found(self: &Arc<Self>, ui: &AppWindow, found: Vec<AppSummary>, errors: Vec<String>) {
        let store = ui.global::<Store>();
        *self.found.lock().unwrap() = found;
        store.set_store_y(0.0);
        store.set_store_top(store.get_store_top() + 1);
        store.set_store_at(-1);
        store.set_results(ModelRc::new(VecModel::from(self.found_rows())));
        store.set_trouble(errors.iter().map(|e| i18n::tr(e)).collect::<Vec<_>>().join("\n").into());
        store.set_searched(true);
        store.set_searching(false);
    }

    /// The same games, in another language, or once the person has other games.
    pub(crate) fn show_found_again(self: &Arc<Self>, ui: &AppWindow) {
        // (In the places they have: the keyboard may be on one of them.)
        let store = ui.global::<Store>();
        store.set_results(renewed(store.get_results(), self.found_rows()));
        self.show_front_again(ui);
    }

    /// A picture that may be of something on the store page.
    pub(crate) fn found_picture_came(self: &Arc<Self>, ui: &AppWindow, address: &str) {
        let rows = ui.global::<Store>().get_results();
        let found = self.found.lock().unwrap().clone();
        for (at, game) in found.iter().enumerate().take(rows.row_count()) {
            if game.icon_url.as_deref() == Some(address) {
                let why = rows.row_data(at).unwrap_or_default().why;
                rows.set_row_data(at, StoreRow { why, ..self.row(game) });
            }
        }
        self.front_picture_came(ui, address);
        self.told_picture_came(ui, address);
        self.alike_picture_came(ui, address);
        self.gift_picture_came(ui, address);
        self.add_on_picture_came(ui, address);
    }

    /// A game of the store page's, as its store lists it.
    pub(crate) fn listed(&self, id: &AppId) -> Option<AppSummary> {
        let found = self.found.lock().unwrap().iter().find(|game| game.id == *id).cloned();
        let alike = || self.alike.lock().unwrap().games.iter().find(|game| game.id == *id).cloned();
        let given = || self.gifts.lock().unwrap().iter().map(|one| &one.app).find(|game| game.id == *id).cloned();
        let to_add = || {
            let found = self.add_ons.lock().unwrap();
            found.makers.iter().chain(&found.made).find(|one| one.id == *id).cloned()
        };
        found.or_else(alike).or_else(given).or_else(to_add).or_else(|| {
            let front = self.front.lock().unwrap();
            let mut there = front.picks.iter().chain(front.games());
            there.find(|game| game.id == *id).cloned()
        })
    }

    /// The game's own page at a store, in the browser; or its maker's launcher, opened on it.
    pub(crate) fn see_page(self: &Arc<Self>, id: &str) {
        let Some(id) = AppId::parse(id) else { return };
        if id.source == SourceKind::Launchers {
            return self.open_launcher(id);
        }
        // (GOG's pages go by a name, which only the game's entry has.)
        let name = self.listed(&id).map(|game| game.name).unwrap_or_default();
        let page = crumpet_fetch::model::source_page(&id, &name).or_else(|| self.told_page(&id));
        let (Some(page), false, Some(ui)) = (page, self.demo, self.ui.upgrade()) else { return };
        if let Err(e) = crate::open_address(&page) {
            self.say(&ui, &format!("Couldn't open it: {e}"), true);
        }
    }

    /// The launcher installs the game and runs it. Where it is not on this device, it is
    /// installed first.
    pub(crate) fn open_launcher(self: &Arc<Self>, id: AppId) {
        if self.demo {
            return;
        }
        let page = id.to_string();
        self.job(
            move |app| {
                let details = app.catalog.details(&id)?;
                let option = details.release.iter().flat_map(|release| &release.options).next();
                let option = option.ok_or_else(|| crumpet_fetch::error::Error::NotFound(id.to_string()))?;
                crumpet_fetch_install::install::launcher::carry_out(&app.dirs, &option.asset)
            },
            move |app, ui, answer| match answer {
                Ok(done) => app.say(ui, &done.message, false),
                Err(e) => {
                    let sources = app.catalog.available_sources();
                    match crumpet_fetch_install::first::missing_after_all(&e, &app.platform, &sources) {
                        Some(first) if !first.any.is_empty() => app.bring_for(ui, first, &page),
                        _ => app.say(ui, &e.told("").summary, true),
                    }
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_two_stores_have_is_found_once() {
        let game = |store, key: &str, name: &str| AppSummary::new(AppId::new(store, key), name);
        let found = vec![
            game(SourceKind::Steam, "9000001", "Lantern Bay"),
            game(SourceKind::Gog, "8000001", "Lantern Bay"),
            game(SourceKind::Gog, "8000002", "Lantern Bay II"),
            game(SourceKind::Flathub, "org.example.Lamp", "Lamp"),
        ];
        let names: Vec<String> = each_once(found).into_iter().map(|game| game.name).collect();
        assert_eq!(names, ["Lantern Bay", "Lantern Bay II"], "and an app is no game");
    }
}
