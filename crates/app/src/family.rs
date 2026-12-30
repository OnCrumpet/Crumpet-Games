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
use slint::ComponentHandle;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

/// What stays as it was when all begins anew.
#[derive(Default)]
struct Kept {
    /// The page that is open, and what is being looked for.
    open: bool,
    /// This went in just now, and what waits for it goes on. (The PIN that was given holds.)
    brought: Option<String>,
}

fn busy(ui: &AppWindow) -> bool {
    let store = ui.global::<Store>();
    store.get_gate() != crate::GateStep::None || store.get_choosing() || store.get_typing()
}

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
        let family = self.family();
        store.set_family_pin(family.has_pin());
        store.set_adults_shown(self.adults_shown());
        store.set_family_mode(family.family_mode);
        store.set_family_age(family.family_age.unwrap_or(0).into());
        // (Where there is a PIN after all, what it guards is not changed without it.)
        store.set_family_here(self.has_own_family() && !family.has_pin());
        store.set_family_ages(crate::marks::renewed(store.get_family_ages(), AGES.map(i32::from).to_vec()));
    }

    /// Whether what it says now is kept.
    fn keep_family(self: &Arc<Self>, ui: &AppWindow, on: bool, age: i32) -> bool {
        let mut family = Family::open(&self.files.library);
        let mut was = family.clone();
        // (What is chosen here is no news from another app.)
        *self.family.lock().unwrap() = family.clone();
        family.family_mode = on;
        family.family_age = u8::try_from(age).ok().filter(|age| on && AGES.contains(age));
        let kept = family.save_beside(&Family::file(&self.files.library), &mut was);
        if kept.is_err() {
            self.say(ui, "Your choice about family mode could not be kept. Try again.", true);
        } else {
            *self.family.lock().unwrap() = family;
        }
        kept.is_ok()
    }

    /// The answer to the question at the start.
    pub(crate) fn answer_family(self: &Arc<Self>, on: bool, age: i32) {
        let Some(ui) = self.ui.upgrade() else { return };
        // (A yes that could not be kept is no yes: it goes on asking.)
        if self.keep_family(&ui, on, age) {
            self.change(&ui, |settings| settings.family_asked = true);
            self.begin_again(true, String::new(), Kept::default());
        }
    }

    /// Changed in Settings.
    pub(crate) fn set_family(self: &Arc<Self>, on: bool, age: i32) {
        let Some(ui) = self.ui.upgrade() else { return };
        if self.keep_family(&ui, on, age) {
            self.begin_again(false, String::new(), Kept::default());
        }
        self.show_family(&ui);
    }

    /// Go by what another Crumpet app wrote about family mode and the PIN since they were
    /// last read. Where that changes what may be shown, all begins anew, at `page` where one
    /// is named, and this says so.
    pub(crate) fn look_at_family(self: &Arc<Self>, page: &str) -> bool {
        let now = Family::open(&self.files.library);
        let was = std::mem::replace(&mut *self.family.lock().unwrap(), now.clone());
        // (What may be contacted is decided as this one starts, too.)
        let switched = self.other_switches();
        if was == now && !switched {
            return false;
        }
        if was != now {
            self.lock_again();
        }
        if switched || was.policy() != now.policy() {
            // (A switch says nothing against the page that is open.)
            let open = was.policy() == now.policy() && page.is_empty();
            self.begin_again(false, page.to_string(), Kept { open, ..Kept::default() });
            return true;
        }
        if let Some(ui) = self.ui.upgrade() {
            self.show_family(&ui);
            self.show_games(&ui);
            self.show_found_again(&ui);
        }
        if now.has_pin() && !was.has_pin() {
            // (It guards the person's own games too, and nobody asked until now which of them
            // are for adults.)
            self.look();
        }
        false
    }

    /// What the stores list was decided as it started, and much of it is on screen or being
    /// asked for: all of it begins anew, so that nothing from before is left or still comes.
    fn begin_again(self: &Arc<Self>, asked: bool, page: String, kept: Kept) {
        let app = self.clone();
        // (Not at once: a callback cannot be put in the place of the one that is running.)
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            let Some(ui) = app.ui.upgrade() else { return };
            // (Something was asked since.)
            if let Some(brought) = kept.brought.clone().filter(|_| busy(&ui)) {
                return app.latest().look_anew(brought);
            }
            if app.over.swap(true, SeqCst) {
                return;
            }
            let store = ui.global::<Store>();
            let open = (kept.open && store.get_game_open()).then(|| store.get_game().id);
            let sought = Some(store.get_query()).filter(|sought| kept.open && !sought.is_empty());
            store.set_query(Default::default());
            store.set_kind(0);
            store.set_searching(false);
            store.set_searched(false);
            store.set_shelves(Default::default());
            store.set_day_picks(Default::default());
            store.set_results(Default::default());
            store.set_gifts(Default::default());
            store.set_gift_row(Default::default());
            store.set_gifts_open(false);
            store.set_choosing(false);
            store.set_finding_game(false);
            store.set_game(Default::default());
            store.set_game_open(false);
            store.set_gate(crate::GateStep::None);
            store.set_front(true);
            if asked {
                // (Its button goes with the page, and an empty library has nothing to come to.)
                ui.invoke_take_keyboard();
            }
            app.installs.nobody_answers();
            let next = crate::begin(&ui, &app.options, Some(&app));
            if kept.brought.is_some() {
                next.unlocked_as(&app);
            }
            next.show_installs(&ui);
            next.look();
            match asked {
                true => next.go_to(&next.options.page),
                false if !page.is_empty() => next.go_to(&page),
                // (The page that is open is filled again, by the one there is now.)
                false => next.turn_to(store.get_page()),
            }
            if let Some(sought) = sought.filter(|_| store.get_page() == crate::Page::Store) {
                next.go_to(&format!("store:{sought}")); // (not shown)
            }
            if let Some(open) = open {
                next.open(&open);
            }
            if let Some(brought) = kept.brought {
                next.go_on_after(&ui, &brought);
            }
        });
    }

    /// A new source of apps went in with `brought`: there are other games to be had now, and
    /// they are installed another way.
    pub(crate) fn look_anew(self: &Arc<Self>, brought: String) {
        // Not while the person is being asked something, or is writing: that would be gone.
        if self.ui.upgrade().is_some_and(|ui| busy(&ui)) {
            let app = self.clone();
            let wait = std::time::Duration::from_secs(1);
            return slint::Timer::single_shot(wait, move || app.latest().look_anew(brought));
        }
        self.begin_again(false, String::new(), Kept { open: true, brought: Some(brought) });
    }
}
