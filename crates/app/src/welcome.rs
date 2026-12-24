//! What is shown before anything else, the first time Crumpet Games is opened: one step
//! after another, each until the person has been through it. (`ui/welcome.slint` has the
//! page of each.)

use crate::settings::Settings;
use crate::{App, Store, WelcomeStep};
use slint::ComponentHandle;
use std::sync::Arc;

/// The first step the person has not been through. Another one goes in here, in the order
/// they come, with a field of its own in the settings; `none` is the app itself.
pub(crate) fn next(settings: &Settings) -> WelcomeStep {
    if !settings.welcomed {
        return WelcomeStep::Notice;
    }
    WelcomeStep::None
}

impl App {
    /// The step that is shown was read, or answered: on to the next, or to the app.
    pub(crate) fn welcome_done(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        match ui.global::<Store>().get_welcome() {
            WelcomeStep::Notice => self.change(&ui, |settings| settings.welcomed = true),
            WelcomeStep::None => {}
        }
        self.show_welcome(&ui);
    }

    pub(crate) fn show_welcome(&self, ui: &crate::AppWindow) {
        let step = next(&self.settings.lock().unwrap());
        ui.global::<Store>().set_welcome(step);
    }
}
