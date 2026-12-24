//! Family mode on Android. There an app's files are its own: Crumpet Games cannot see what
//! was chosen in Crumpet Market, nor Market what is chosen here. So the person is asked as
//! it is first started, and can change it in Settings; elsewhere it is one choice for
//! every Crumpet app, made in Market.
//!
//! Without a PIN, so far: one can only be set in Market. Whoever has the device can switch
//! family mode off again, and Settings says so.

use crate::{App, AppWindow, Store};
use crumpet_fetch::parental::{Family, AGES};
use crumpet_fetch::platform::Os;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

impl App {
    /// Is family mode chosen here? (The page that asks can be seen elsewhere, to try it.)
    fn has_own_family(&self) -> bool {
        self.platform.os == Os::Android || self.options.page == "family" // (not shown)
    }

    /// Is the person yet to say whether children play here?
    pub(crate) fn asks_about_family(&self) -> bool {
        let known = || Family::read(&Family::file(&self.files.library)).is_some();
        let ask = !self.demo || self.options.page == "family"; // (not shown)
        self.has_own_family() && ask && !self.settings.lock().unwrap().family_asked && !known()
    }

    pub(crate) fn show_family(&self, ui: &AppWindow) {
        let store = ui.global::<Store>();
        let family = Family::open(&self.files.library);
        store.set_family_mode(family.family_mode);
        store.set_family_age(family.family_age.unwrap_or(0).into());
        // (Where there is a PIN after all, what it guards is not changed without it.)
        store.set_family_here(self.has_own_family() && !family.has_pin());
        store.set_family_ages(ModelRc::new(VecModel::from_iter(AGES.map(i32::from))));
    }

    /// Whether what it says now is kept.
    fn keep_family(self: &Arc<Self>, ui: &AppWindow, on: bool, age: i32) -> bool {
        let mut family = Family::open(&self.files.library);
        let mut was = family.clone();
        family.family_mode = on;
        family.family_age = u8::try_from(age).ok().filter(|age| on && AGES.contains(age));
        let kept = family.save_beside(&Family::file(&self.files.library), &mut was);
        if kept.is_err() {
            self.say(ui, "Your choice about family mode could not be kept. Try again.", true);
        }
        kept.is_ok()
    }

    /// The answer to the question at the start.
    pub(crate) fn answer_family(self: &Arc<Self>, on: bool, age: i32) {
        let Some(ui) = self.ui.upgrade() else { return };
        // (A yes that could not be kept is no yes: it goes on asking.)
        if self.keep_family(&ui, on, age) {
            self.change(&ui, |settings| settings.family_asked = true);
            self.begin_again(true);
        }
    }

    /// Changed in Settings.
    pub(crate) fn set_family(self: &Arc<Self>, on: bool, age: i32) {
        let Some(ui) = self.ui.upgrade() else { return };
        if self.keep_family(&ui, on, age) {
            self.begin_again(false);
        }
        self.show_family(&ui);
    }

    /// What the stores list was decided as it started, and much of it is on screen or being
    /// asked for: all of it begins anew, so that nothing from before is left or still comes.
    fn begin_again(self: &Arc<Self>, asked: bool) {
        let app = self.clone();
        // (Not at once: a callback cannot be put in the place of the one that is running.)
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            let Some(ui) = app.ui.upgrade().filter(|_| !app.over.swap(true, SeqCst)) else { return };
            let store = ui.global::<Store>();
            store.set_query(Default::default());
            store.set_kind(0);
            store.set_searching(false);
            store.set_searched(false);
            store.set_shelves(Default::default());
            store.set_day_picks(Default::default());
            store.set_results(Default::default());
            store.set_game(Default::default());
            let next = crate::begin(&ui, &app.options, Some(&app));
            if store.get_asking_family() {
                // (Its button is gone with it, and an empty page has nothing to come to.)
                ui.invoke_let_go();
                store.set_asking_family(false);
            }
            next.look();
            if asked {
                next.go_to(&next.options.page);
            }
        });
    }
}
