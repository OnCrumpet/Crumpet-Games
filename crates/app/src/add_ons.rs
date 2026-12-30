//! What there is to add to the game whose page is open: what its makers sell or give for it,
//! and what other players made. Each has a page of its own, and what players made is put into
//! the game from there (`crumpet_fetch_install::community`), with all that it needs itself.
//! Here too are the two questions that can bring: something is in its place already, and the
//! game is not where it usually is.

use crate::installing::Waiting;
use crate::{i18n, App, AppWindow, Store, StoreShelf};
use crumpet_fetch::model::{AppId, AppSummary};
use crumpet_fetch::told::Action;
use crumpet_fetch_install::{addons, community};
use slint::ComponentHandle;
use std::path::PathBuf;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

#[derive(Debug, Clone, Default)]
pub(crate) struct AddOns {
    pub makers: Vec<AppSummary>,
    pub made: Vec<AppSummary>,
    /// What is said below those, in English.
    pub note: &'static str,
    /// The page is an add-on's itself: the game it is for.
    pub of: String,
}

impl App {
    pub(crate) fn look_for_add_ons(self: &Arc<Self>, game: AppId, others: &[AppId]) {
        let this = self.asked.load(SeqCst);
        let ids: Vec<AppId> = std::iter::once(game).chain(others.iter().cloned()).collect();
        self.job(
            move |app| match app.demo {
                true => crate::demo::add_ons(&ids[0]),
                false => app.to_add(&ids),
            },
            move |app, ui, found| {
                // (Another game's page may be open by now.)
                if app.asked.load(SeqCst) == this {
                    app.show_add_ons(ui, found);
                }
            },
        );
    }

    fn to_add(&self, ids: &[AppId]) -> AddOns {
        let of = self.catalog.add_on_to(&ids[0]).map(|game| game.name).unwrap_or_default();
        if community::is_one(&ids[0]) {
            return AddOns { of, ..AddOns::default() };
        }
        // (The same extra content at each store it is sold at: one list of it is enough.)
        let makers = ids.iter().map(|id| self.catalog.add_ons(id)).find(|found| !found.is_empty());
        let made = ids.iter().map(|id| self.catalog.community_add_ons(id)).find(|found| !found.apps.is_empty());
        let note = made.as_ref().map(|made| made.note(false)).unwrap_or_default();
        AddOns { makers: makers.unwrap_or_default(), made: made.map(|made| made.apps).unwrap_or_default(), note, of }
    }

    pub(crate) fn show_add_ons(self: &Arc<Self>, ui: &AppWindow, found: AddOns) {
        let store = ui.global::<Store>();
        store.set_makers_add_ons(self.shelf("From its makers", found.makers.clone(), false)); // (not shown)
        store.set_made_add_ons(self.shelf("Made by other players", found.made.clone(), false)); // (not shown)
        store.set_add_ons_note(i18n::tr(found.note).into());
        store.set_add_on_of(found.of.as_str().into());
        *self.add_ons.lock().unwrap() = found;
    }

    /// The same, in another language, or with another of them installed.
    pub(crate) fn show_add_ons_again(self: &Arc<Self>, ui: &AppWindow) {
        let found = self.add_ons.lock().unwrap().clone();
        self.show_add_ons(ui, found);
    }

    pub(crate) fn add_on_picture_came(&self, ui: &AppWindow, address: &str) {
        let store = ui.global::<Store>();
        for shelf in [store.get_makers_add_ons(), store.get_made_add_ons()] {
            crate::front::changed(&shelf, &|one| one.icon_url.as_deref() == Some(address));
        }
    }

    /// All of a row, or its beginning again.
    pub(crate) fn turn_add_ons(&self, ui: &AppWindow, made: bool) {
        let store = ui.global::<Store>();
        let turned = |shelf: StoreShelf| StoreShelf { open: !shelf.open, ..shelf };
        match made {
            true => store.set_made_add_ons(turned(store.get_made_add_ons())),
            false => store.set_makers_add_ons(turned(store.get_makers_add_ons())),
        }
    }

    /// Is this add-on in its game?
    pub(crate) fn has_add_on(&self, id: &AppId) -> bool {
        community::is_one(id)
            && match self.demo {
                true => id.key == crate::demo::ADD_ON_HERE,
                false => self.library.lock().unwrap().0.installed(&id.to_string()).is_some(),
            }
    }

    /// Did an add-on stop at something the person can settle? Then they are asked, and it goes
    /// on by itself.
    pub(crate) fn settles(self: &Arc<Self>, ui: &AppWindow, action: &Action, waiting: Waiting, why: &str) -> bool {
        match action {
            Action::TakeOver(there) => {
                self.installs.replacing.lock().unwrap().push_back((waiting, there.clone()));
                self.ask_to_replace(ui, there, why);
                true
            }
            // (Asked on its own page. Where another is open by now it failed, and the corner says
            // so and leads there.)
            Action::FindGame => {
                let store = ui.global::<Store>();
                if !store.get_game_open() || !store.get_game().id.eq_ignore_ascii_case(&waiting.id) {
                    return false;
                }
                *self.installs.finding.lock().unwrap() = Some(waiting);
                self.choose_folder();
                self.say(ui, why, true);
                true
            }
            _ => false,
        }
    }

    /// What was there may be moved away.
    pub(crate) fn replace(self: &Arc<Self>, ui: &AppWindow) {
        let waiting = self.installs.replacing.lock().unwrap().pop_front();
        if let Some((waiting, there)) = waiting {
            self.has_its_turn(ui, waiting.accepting(there));
        }
    }

    pub(crate) fn not_replaced(&self) {
        self.installs.replacing.lock().unwrap().pop_front();
    }

    /// The folder of the game was chosen: it is remembered, and the add-on goes in.
    pub(crate) fn found_the_game(self: &Arc<Self>, folder: PathBuf) {
        self.job(
            // (It waits for its turn where another add-on is just being put in.)
            move |app| match app.demo {
                true => Ok(()),
                false => addons::remember_folder(&app.dirs, &app.platform, &folder).map(|_| ()),
            },
            |app, ui, remembered| match remembered {
                Ok(()) => {
                    let waiting = app.installs.finding.lock().unwrap().take();
                    app.stop_choosing();
                    if let Some(waiting) = waiting {
                        app.has_its_turn(ui, waiting);
                    }
                }
                // (Another can be chosen.)
                Err(e) => app.say(ui, &crate::installing::why(&e, ""), true),
            },
        );
    }
}
