//! The quiet sounds of moving about and pressing things. Crumpet Kit makes them; here is
//! only when they are played.

use crate::{App, Layout, Settings, Store};
use crumpet_kit::sound::{Player, Sound};
use slint::ComponentHandle;
use std::sync::Arc;

/// As the person chose; else on, quietly, on a TV and off elsewhere, as in Crumpet Market.
pub(crate) fn on(settings: &Settings, layout: Layout) -> bool {
    settings.sounds.unwrap_or(layout == Layout::Tv)
}

/// What plays them, or with none stays silent: for tests and pictures.
#[derive(Default)]
pub(crate) struct Sounds {
    player: Option<Player>,
}

impl Sounds {
    #[cfg(not(target_os = "android"))]
    pub fn new(silent: bool) -> Sounds {
        Sounds { player: (!silent).then(Player::start) }
    }

    #[cfg(target_os = "android")]
    pub fn new(silent: bool) -> Sounds {
        Sounds { player: if silent { None } else { crate::android::java().map(Player::start) } }
    }

    fn play(&self, sound: Sound) {
        if let Some(player) = &self.player {
            player.play(sound);
        }
    }
}

impl App {
    /// By the number the interface has for it.
    pub(crate) fn sound(&self, number: i32) {
        let layout = self.layout();
        let on = on(&self.settings.lock().unwrap(), layout);
        if let Some(sound) = Sound::from_number(number).filter(|_| on) {
            self.sounds.play(sound);
        }
    }

    pub(crate) fn set_sounds(self: &Arc<Self>, on: bool) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.change(&ui, |settings| settings.sounds = Some(on));
        // Switched on, they are heard at once.
        self.sound(3);
    }

    pub(crate) fn show_sounds(&self, ui: &crate::AppWindow, settings: &Settings) {
        let store = ui.global::<Store>();
        store.set_sounds(on(settings, self.layout()));
    }
}
