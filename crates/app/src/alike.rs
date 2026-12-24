//! Games like the one whose page is open, for someone who is not sure of it or has finished
//! it, and the way back through the pages opened from there.

use crate::{App, AppWindow, Store, StoreShelf};
use crumpet_fetch::model::{AppId, AppSummary};
use slint::ComponentHandle;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

/// How many are asked for.
const MANY: usize = 8;

/// Games like another.
#[derive(Debug, Clone, Default)]
pub(crate) struct Alike {
    pub games: Vec<AppSummary>,
    /// Found by what they say of themselves, not by what a store or a person put together.
    pub guessed: bool,
}

/// A game's page that Back leads to, and what was known of the game if it is not theirs.
pub(crate) type Page = (String, Option<AppSummary>);

impl App {
    /// Asked once the page has the rest: it can be read without them.
    pub(crate) fn look_for_alike(self: &Arc<Self>, game: AppSummary, others: Vec<AppId>) {
        let this = self.asked.load(SeqCst);
        self.job(
            move |app| {
                if app.demo {
                    return crate::demo::alike(&game.id);
                }
                let found = app.catalog.similar(&game, &others, MANY);
                let games: Vec<AppSummary> = found.apps.into_iter().filter(crate::find::is_a_game).collect();
                app.learn_extras(&games, &[]);
                Alike { games, guessed: found.guessed }
            },
            move |app, ui, alike| {
                // (Another game's page may be open by now.)
                if app.asked.load(SeqCst) == this {
                    app.show_alike(ui, alike);
                }
            },
        );
    }

    pub(crate) fn show_alike(self: &Arc<Self>, ui: &AppWindow, alike: Alike) {
        let store = ui.global::<Store>();
        store.set_alike_guessed(alike.guessed);
        store.set_alike(self.shelf("Similar games", alike.games.clone(), false)); // (not shown)
        *self.alike.lock().unwrap() = alike;
    }

    /// The same, in another language.
    pub(crate) fn show_alike_again(self: &Arc<Self>, ui: &AppWindow) {
        let alike = self.alike.lock().unwrap().clone();
        self.show_alike(ui, alike);
    }

    pub(crate) fn alike_picture_came(self: &Arc<Self>, ui: &AppWindow, address: &str) {
        let shelf = ui.global::<Store>().get_alike();
        crate::front::changed(&shelf, &|game| game.icon_url.as_deref() == Some(address));
    }

    pub(crate) fn turn_alike(&self, ui: &AppWindow) {
        let store = ui.global::<Store>();
        let shelf = store.get_alike();
        store.set_alike(StoreShelf { open: !shelf.open, ..shelf });
    }

    /// A page is opened from another's: Back leads to that one first.
    pub(crate) fn remember_page(&self, ui: &AppWindow, next: &str) {
        let store = ui.global::<Store>();
        let here = store.get_game().id;
        if store.get_game_open() && here != next {
            let known = self.told.lock().unwrap().game.clone().filter(|_| self.game(&here).is_none());
            self.trail.lock().unwrap().push((here.to_string(), known));
        }
    }

    /// The page Back leads to, where that is another game's.
    pub(crate) fn page_before(&self) -> Option<Page> {
        self.trail.lock().unwrap().pop()
    }
}
