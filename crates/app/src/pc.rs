//! The games on the person's PC, played on this device over the network: Steam Link and
//! Moonlight do that, and are opened from here, or found in their store. (Which game is
//! chosen in them: neither says how another app may start one, but for Moonlight's
//! shortcuts, which need the names its own list has for the PC and the game.)

use crate::{App, AppWindow, Store};
use crumpet_fetch::platform::Os;
use slint::ComponentHandle;
use std::sync::Arc;

/// Each app's name and what Android calls it, in the order Settings has them.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
const APPS: [(&str, &str); 2] = [
    ("Steam Link", "com.valvesoftware.steamlink"), // (not shown)
    ("Moonlight", "com.limelight"),
];

/// Is this one of them?
#[cfg(target_os = "android")]
pub(crate) fn shows_a_pc(package: &str) -> bool {
    APPS.iter().any(|(_, app)| *app == package)
}

impl App {
    pub(crate) fn show_pc_apps(&self, ui: &AppWindow) {
        if self.platform.os == Os::Android {
            #[cfg(target_os = "android")]
            {
                let store = ui.global::<Store>();
                store.set_steam_link(crate::android::has(APPS[0].1));
                store.set_moonlight(crate::android::has(APPS[1].1));
            }
        } else if self.demo {
            // (One of each, to see both.)
            ui.global::<Store>().set_steam_link(true);
        }
    }

    /// Play a game that is on the person's PC: in Steam Link for one of Steam's, else in
    /// whichever of the two is here; with neither, Settings says what they are.
    pub(crate) fn play_on_pc(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<Store>();
        match (store.get_steam_link(), store.get_moonlight()) {
            (true, _) => self.open_pc_app(0),
            (_, true) => self.open_pc_app(1),
            _ => {
                self.turn_to(crate::Page::Settings);
                self.say(&ui, "Get one of these apps to play your PC's games here.", false);
            }
        }
    }

    /// Open the app, or where it is not here its page in a store.
    pub(crate) fn open_pc_app(self: &Arc<Self>, at: i32) {
        let (Some(ui), Some((name, package))) = (self.ui.upgrade(), APPS.get(at as usize)) else { return };
        match open(package) {
            Ok(()) => self.say(&ui, &format!("Opening {name}…"), false),
            Err(e) => self.say(&ui, &format!("Couldn't open it: {e}"), true),
        }
    }
}

#[cfg(target_os = "android")]
fn open(package: &str) -> crumpet_fetch::Result<()> {
    use crate::android;
    if android::has(package) {
        return android::launch(package);
    }
    // (Moonlight is in F-Droid's store as well, for a device without Google Play.)
    if package == APPS[1].1 && !android::has("com.android.vending") {
        return android::view(&format!("https://f-droid.org/packages/{package}/"));
        // (not shown)
    }
    android::view(&format!("https://play.google.com/store/apps/details?id={package}"))
    // (not shown)
}

/// (Only Android's Settings and Play show them; made-up ones open nothing.)
#[cfg(not(target_os = "android"))]
fn open(_: &str) -> crumpet_fetch::Result<()> {
    Ok(())
}
