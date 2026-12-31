//! What the person chooses in Crumpet Games: how it looks and which language it speaks.
//! Kept in a file of its own; what every Crumpet app shares (the library, sign-ins,
//! family mode) is not here.

use crate::marks::renewed;
use crate::{i18n, App, AppWindow, Store};
use crumpet_fetch::library::{read, write_private, Opened};
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, SharedString};
use std::sync::Arc;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    /// `light` or `dark`; empty to go with the system.
    pub look: String,
    /// A language's code; empty for the system's.
    pub language: String,
    /// `desk` or `tv`; empty for what the device is.
    pub layout: String,
    /// Something else turns the controller into key presses already.
    pub ignore_gamepad: bool,
    /// Pages change at once instead of moving, and nothing turns by itself.
    pub still: bool,
    /// The quiet sounds of moving about: as chosen, else as the layout has them.
    pub sounds: Option<bool>,
    /// The first-run notice was read.
    pub welcomed: bool,
    /// Where the person keeps games for older consoles, as an earlier version kept it: it is in
    /// the file all Crumpet apps share now (`retro.rs`).
    pub retro_folders: Vec<std::path::PathBuf>,
    /// What they say of their games.
    pub said: crate::marks::Said,
    /// When games were last started from here, where nothing else writes it down: those no
    /// Crumpet app installed (all of Android's, for one), which are not in the library
    /// Crumpet's apps share.
    pub started: std::collections::BTreeMap<String, u64>,
    /// How many seconds they were played, likewise.
    pub timed: std::collections::BTreeMap<String, u64>,
    /// The person was asked about family mode, and answered.
    pub family_asked: bool,
}

/// The looks, in the order the page has them.
const LOOKS: [&str; 3] = ["", "light", "dark"]; // (not shown)

/// The layouts, likewise.
pub(crate) const LAYOUTS: [&str; 3] = ["", "desk", "tv"]; // (not shown)

impl Settings {
    /// As kept; as they come where there are none. And what became of the file: one that
    /// is there and could not be read is not written over, or the person's marks and lists
    /// in it would be lost.
    pub fn open(file: &std::path::Path) -> (Settings, Opened) {
        match read(file) {
            Ok(Some(kept)) => (kept, Opened::Read),
            Ok(None) => (Settings::default(), Opened::Fresh),
            Err(wrong) => (Settings::default(), wrong),
        }
    }

    /// The number the theme has for the look.
    pub fn mode(&self) -> i32 {
        LOOKS.iter().position(|look| *look == self.look).unwrap_or(0) as i32
    }
}

/// The languages there are to choose, the system's own first: codes, and names.
fn languages() -> Vec<(&'static str, String)> {
    let named = i18n::languages().into_iter().map(|(code, name)| (code, name.to_string()));
    std::iter::once(("", i18n::tr("Same as the system"))).chain(named).collect()
}

impl App {
    pub(crate) fn change(self: &Arc<Self>, ui: &AppWindow, change: impl FnOnce(&mut Settings)) {
        let kept = {
            let mut settings = self.settings.lock().unwrap();
            change(&mut settings);
            serde_json::to_vec_pretty(&*settings).ok()
        };
        let written =
            !self.settings_unread && kept.is_some_and(|text| write_private(&self.files.settings, &text).is_ok());
        if !written {
            self.say(ui, "Your settings could not be written down.", true);
        }
        self.show_settings(ui);
    }

    pub(crate) fn show_settings(&self, ui: &AppWindow) {
        let store = ui.global::<Store>();
        let settings = self.settings.lock().unwrap().clone();
        let languages = languages();
        store.set_look(settings.mode());
        store.set_laid_out(LAYOUTS.iter().position(|layout| *layout == settings.layout).unwrap_or(0) as i32);
        store.set_gamepad(!settings.ignore_gamepad);
        self.show_sounds(ui, &settings);
        ui.global::<crate::Theme>().set_reduce_motion(settings.still);
        store.set_language(languages.iter().position(|(code, _)| *code == settings.language).unwrap_or(0) as i32);
        let names: Vec<SharedString> = languages.into_iter().map(|(_, name)| name.into()).collect();
        store.set_languages(renewed(store.get_languages(), names));
        self.show_family(ui);
        self.show_accounts(ui);
        self.show_retro(ui);
        self.show_newer_cores(ui);
    }

    pub(crate) fn set_still(self: &Arc<Self>, still: bool) {
        if let Some(ui) = self.ui.upgrade() {
            self.change(&ui, |settings| settings.still = still);
        }
    }

    pub(crate) fn set_look(self: &Arc<Self>, look: i32) {
        let (Some(ui), Some(look)) = (self.ui.upgrade(), LOOKS.get(look as usize)) else { return };
        self.change(&ui, |settings| settings.look = look.to_string());
        self.show_look(&ui);
    }

    /// Light or dark, as asked for as it was started, else as chosen. With nothing chosen
    /// a TV is dark: it is watched in the evening, and mostly by itself says "light".
    pub(crate) fn show_look(&self, ui: &AppWindow) {
        let chosen = self.settings.lock().unwrap().mode();
        let mode = match self.asked_light {
            Some(light) if chosen == 0 => {
                if light {
                    1
                } else {
                    2
                }
            }
            _ if chosen == 0 && ui.global::<Store>().get_layout() == crate::Layout::Tv => 2,
            _ => chosen,
        };
        ui.global::<crate::Theme>().set_mode(mode);
    }

    pub(crate) fn speak(self: &Arc<Self>, at: i32) {
        let languages = languages();
        let (Some(ui), Some((code, _))) = (self.ui.upgrade(), languages.get(at as usize)) else { return };
        i18n::set_language(&i18n::chosen(code));
        let _ = slint::select_bundled_translation(i18n::language());
        crumpet_fetch::source::steam::speak(i18n::language());
        self.catalog.set_language(i18n::language());
        self.change(&ui, |settings| settings.language = code.to_string());
        // What was put in words already is said again.
        ui.global::<Store>().set_device_name(i18n::tr(self.platform.friendly()).into());
        self.show_games(&ui);
        self.show_found_again(&ui);
        self.tell_again(&ui);
        self.show_alike_again(&ui);
        self.show_add_ons_again(&ui);
    }
}
