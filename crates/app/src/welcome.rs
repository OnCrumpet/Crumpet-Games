//! What is shown before anything else, the first time Crumpet Games is opened: one step
//! after another, each until the person has been through it. (`ui/welcome.slint` has the
//! page of each.)

use crate::settings::Settings;
use crate::{App, Store, WelcomeStep};
use slint::ComponentHandle;
use std::sync::Arc;

/// The first step the person has not been through. Another one goes in here, in the order
/// they come, with a field of its own in the settings; `none` is the app itself.
/// `family`: whether children play here is still to be asked.
pub(crate) fn next(settings: &Settings, family: bool) -> WelcomeStep {
    match (settings.welcomed, family) {
        (false, _) => WelcomeStep::Notice,
        (true, true) => WelcomeStep::Family,
        (true, false) => WelcomeStep::None,
    }
}

impl App {
    /// The step that is shown was read, or answered: on to the next, or to the app.
    pub(crate) fn welcome_done(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        // (Before its button goes; what comes in its place may then take the keyboard.)
        ui.invoke_take_keyboard();
        match ui.global::<Store>().get_welcome() {
            WelcomeStep::Notice => self.change(&ui, |settings| settings.welcomed = true),
            // (Answered in `family.rs`.)
            WelcomeStep::Family | WelcomeStep::None => {}
        }
        self.show_welcome(&ui);
    }

    pub(crate) fn show_welcome(&self, ui: &crate::AppWindow) {
        let family = self.asks_about_family();
        let step = next(&self.settings.lock().unwrap(), family);
        ui.global::<Store>().set_welcome(step);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notice_comes_first_then_the_question_then_the_app() {
        let mut settings = Settings::default();
        assert_eq!(next(&settings, true), WelcomeStep::Notice);
        settings.welcomed = true;
        assert_eq!(next(&settings, true), WelcomeStep::Family);
        assert_eq!(next(&settings, false), WelcomeStep::None);
    }
}
