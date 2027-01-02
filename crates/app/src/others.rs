//! A game that one of the person's other computers has, opened from there: it runs on that
//! computer and is shown here, by Moonlight. Which computers those are is said in Crumpet
//! Market (one list for both, see Crumpet Fetch's `servers::nearby`).

use crate::{App, AppWindow, Options, Store};
use crumpet_fetch::platform::{Os, Platform};
use crumpet_fetch_install::install::Dirs;
use crumpet_fetch_install::servers::moonlight;
use crumpet_fetch_install::servers::nearby::{same_app, Computer};
use crumpet_fetch_install::servers::others::{AtHand, Others, Pretend};
use crumpet_fetch_install::servers::Here;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

/// How long what a computer has is taken for granted.
const FRESH: Duration = Duration::from_secs(300);

/// What a made-up computer has.
const MADE_UP: [&str; 2] = ["Brass Lion", "Dune Courier"]; // (not shown)

/// Made-up computers that a test looks at afterwards.
#[derive(Clone)]
pub struct MadeUp(pub Arc<Pretend>);

impl std::fmt::Debug for MadeUp {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        to.write_str("MadeUp") // (not shown)
    }
}

/// What each of them has ready.
#[derive(Default)]
pub(crate) struct Known {
    have: Vec<(Computer, Vec<moonlight::App>)>,
    asked: Option<Instant>,
}

/// (Not on a phone or an Android TV, where Moonlight can't be asked what a computer has.)
pub(crate) fn of(platform: &Platform, dirs: &Dirs, options: &Options) -> Option<Arc<dyn Others>> {
    match options.demo {
        true if options.others.is_some() => options.others.clone().map(|MadeUp(made)| made as Arc<dyn Others>),
        true => Some(Arc::new(Pretend::with_study_of(&MADE_UP))),
        false if platform.os == Os::Android => None,
        false => Some(Arc::new(AtHand::new(Arc::new(Here { elevate: dirs.elevate.clone() }), &dirs.config))),
    }
}

impl App {
    fn that_have(&self, name: &str) -> Vec<(Computer, moonlight::App)> {
        let known = self.elsewhere.lock().unwrap_or_else(PoisonError::into_inner);
        let found = known.have.iter().filter_map(|(computer, apps)| {
            let app = apps.iter().find(|app| app.can_start && same_app(&app.name, name))?;
            Some((computer.clone(), app.clone()))
        });
        found.collect()
    }

    /// The computers that have the game whose page is open. They are asked again where that
    /// was long ago.
    pub(crate) fn show_others(self: &Arc<Self>, ui: &AppWindow) {
        self.name_others(ui);
        let Some(others) = self.others.clone() else { return };
        {
            let mut known = self.elsewhere.lock().unwrap_or_else(PoisonError::into_inner);
            if known.asked.is_some_and(|asked| asked.elapsed() < FRESH) {
                return;
            }
            known.asked = Some(Instant::now());
        }
        self.job(
            move |app| {
                let kept = match others.ready() {
                    // (A list that can't be read is said so, and mended, in Crumpet Market.)
                    true => others.kept().unwrap_or_default(),
                    false => Vec::new(),
                };
                let mut known = app.elsewhere.lock().unwrap_or_else(PoisonError::into_inner);
                known.have.retain(|(computer, _)| kept.iter().any(|one| one.id == computer.id));
                kept
            },
            |app, ui, kept| {
                app.name_others(ui);
                // (Each on its own: one that is off takes half a minute not to answer.)
                kept.into_iter().for_each(|one| app.ask_other(one));
            },
        );
    }

    fn ask_other(self: &Arc<Self>, computer: Computer) {
        let Some(others) = self.others.clone() else { return };
        self.job(
            move |app| {
                // (One that is off, or doesn't know this device, has nothing to open.)
                let apps = others.apps(&computer).unwrap_or_default();
                let mut known = app.elsewhere.lock().unwrap_or_else(PoisonError::into_inner);
                known.have.retain(|(one, _)| one.id != computer.id);
                known.have.push((computer, apps));
            },
            |app, ui, ()| app.name_others(ui),
        );
    }

    fn name_others(&self, ui: &AppWindow) {
        let store = ui.global::<Store>();
        let all = self.that_have(&store.get_game().name);
        let names: Vec<SharedString> = all.iter().map(|(computer, _)| computer.name.as_str().into()).collect();
        store.set_from_others(ModelRc::new(VecModel::from(names)));
    }

    pub(crate) fn play_from(self: &Arc<Self>, at: i32) {
        let (Some(ui), Some(others)) = (self.ui.upgrade(), self.others.clone()) else { return };
        let all = self.that_have(&ui.global::<Store>().get_game().name);
        let Some((computer, app)) = all.into_iter().nth(at as usize) else { return };
        self.say(&ui, &format!("Opening {} from {}…", app.name, computer.name), false);
        self.job(
            move |_| others.play(&computer, &app).map_err(|e| e.told("Moonlight").summary),
            |app, ui, done| {
                if let Err(why) = done {
                    app.say(ui, &why, true);
                }
            },
        );
    }
}
