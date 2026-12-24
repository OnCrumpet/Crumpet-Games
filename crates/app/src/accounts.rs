//! Signing in to Steam and GOG, for what the person owns there. A sign-in is every
//! Crumpet app's: made in Crumpet Market it counts here, and the other way round.
//!
//! Crumpet Fetch does it (`crumpet-fetch-accounts`); this shows how far it has got.

use crate::{i18n, App, AppWindow, Store};
use crumpet_fetch::account::{GogAccount, SteamAccount};
use crumpet_fetch::error::{Error, Result};
use crumpet_fetch::library::{Library, Opened};
use crumpet_fetch::model::SourceKind;
use crumpet_fetch::parental::Family;
use crumpet_fetch_accounts::steam_key::Owed;
use crumpet_fetch_accounts::steam_qr::{self, Poll};
use crumpet_fetch_accounts::{gog_account, my_games, secrets, steam_account, steam_key, steam_played, sync, window};
use slint::ComponentHandle;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How a sign-in stands, by the numbers the page has for it.
const NOT_ASKED: i32 = 0;
const IN_WINDOW: i32 = 1;
const BY_CODE: i32 = 2;

/// A key could not be taken away on Steam.
const KEY_STAYS: &str = "A Steam Web API key Crumpet Market made may still be on your Steam account. You can remove it on Steam's own page for it.";

/// Did the window say that Steam took the key away? Only Steam's own word counts.
pub(crate) fn is_gone(line: Option<&str>) -> bool {
    let said = line.and_then(|line| serde_json::from_str::<serde_json::Value>(line.trim()).ok());
    said.is_some_and(|said| said["state"] == "revoked")
}

/// What to tell the person of the files read at the start: which was damaged or could not
/// be read, and what became of it. Nothing where all was well.
pub(crate) fn told_of(settings: &Opened, library: &Opened, family: &(Family, Opened)) -> Vec<String> {
    let aside = |file: &std::path::Path| file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut told = Vec::new();
    match &family.1 {
        Opened::Read | Opened::Fresh => {}
        // (Crumpet Market's own settings still said it, or there is a PIN: nothing is lost.)
        _ if family.0.has_pin() || !family.0.family_mode => {}
        _ => {
            let mut said =
                i18n::tr("Your Family mode settings could not be read. Family mode is on, and there is no PIN.");
            // (On Android they are this app's own, and in its settings.)
            if !cfg!(target_os = "android") {
                said = said + " " + &i18n::tr("Set them again in Crumpet Market.");
            }
            told.push(said);
        }
    }
    match library {
        Opened::Read | Opened::Fresh => {}
        Opened::SetAside(file) => told.push(i18n::tr(&format!(
            "Your library was damaged, and is started anew. What could not be read is kept in the file {}.",
            aside(file)
        ))),
        Opened::Unreadable(_) => {
            told.push(i18n::tr("Your library could not be read. It is left as it is, and nothing is written to it."))
        }
    }
    match settings {
        Opened::Read | Opened::Fresh => {}
        Opened::SetAside(file) => told.push(i18n::tr(&format!("Your settings and lists were damaged, and are started anew. What could not be read is kept in the file {}.", aside(file)))),
        Opened::Unreadable(_) => told.push(i18n::tr("Your settings and lists could not be read. They are left as they are, and nothing you change is kept.")),
    }
    told
}

fn games(many: usize) -> String {
    i18n::trn("{n} game", "{n} games", many)
}

/// (Steam's list of what is owned does not tell them apart.)
fn games_and_tools(many: usize) -> String {
    i18n::trn("{n} game or tool", "{n} games and tools", many)
}

/// Steam's square code, dark on light whatever the theme (phones read no other).
fn code_image(text: &str) -> slint::Image {
    let Some(code) = steam_qr::code(text) else { return slint::Image::default() };
    const MARGIN: usize = 2;
    let side = code.size + 2 * MARGIN;
    let mut pixels = crate::pictures::Pixels::new(side as u32, side as u32);
    for (at, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = (at % side, at / side);
        let inside = (MARGIN..MARGIN + code.size).contains(&x) && (MARGIN..MARGIN + code.size).contains(&y);
        let dark = inside && code.dark[(y - MARGIN) * code.size + (x - MARGIN)];
        let shade = if dark { 0 } else { 255 };
        *pixel = slint::Rgba8Pixel { r: shade, g: shade, b: shade, a: 255 };
    }
    slint::Image::from_rgba8(pixels)
}

/// The library as the file holds it, with a name for this device's entries in the
/// system's keyring: made here where no Crumpet app has made one yet, and written down
/// at once, for the next app to find.
pub(crate) fn open_library(file: &std::path::Path, demo: bool) -> (Library, Opened) {
    let (mut library, opened) = Library::open(file);
    if !demo && library.sign_ins.keys_id.is_empty() && matches!(opened, Opened::Read | Opened::Fresh) {
        let mut was = library.clone();
        library.sign_ins.keys_id = sync::new_device_id();
        if library.save_beside(file, &mut was).is_err() {
            library.sign_ins.keys_id.clear();
        }
    }
    (library, opened)
}

impl App {
    /// Change the library every Crumpet app shares, and write it down.
    pub(crate) fn save(&self, change: impl FnOnce(&mut Library)) -> Result<()> {
        if let Some(why) = &self.unreadable {
            // (Written over, everything another app has in it would be lost.)
            return Err(Error::Unsupported(why.clone()));
        }
        let mut library = self.library.lock().unwrap();
        let (mine, was) = &mut *library;
        mine.take_in(&self.files.library, was);
        change(mine);
        if mine == was && self.files.library.exists() {
            return Ok(());
        }
        mine.save_beside(&self.files.library, was).map(|_| ())
    }

    pub(crate) fn show_accounts(&self, ui: &AppWindow) {
        let store = ui.global::<Store>();
        let library = self.library.lock().unwrap();
        let (steam, gog) = (&library.0.steam, &library.0.gog);
        store.set_steam_in(steam.is_some());
        store.set_gog_in(gog.is_some());
        store.set_steam_has(steam.as_ref().map(|a| games_and_tools(a.owned.len())).unwrap_or_default().into());
        store.set_gog_has(gog.as_ref().map(|a| games(a.owned.len())).unwrap_or_default().into());
        store.set_keys_place(match () {
            _ if self.keeper.place() == secrets::Place::File => 1,
            _ if self.keeper.in_trouble() => 2,
            _ => 0,
        });
    }

    /// Steam's own page, in a small window beside this one.
    pub(crate) fn steam_window(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let this = self.steam_asked.fetch_add(1, SeqCst) + 1;
        self.clear_earlier_session();
        ui.global::<Store>().set_steam_state(IN_WINDOW);
        if self.demo {
            return;
        }
        self.job(
            |app| {
                let line = app.window.ask("steam", &app.dirs.config.join("steam-session"))?; // (not shown)
                let read = |line: String| {
                    steam_account::parse(&line).ok_or_else(|| Error::Parse("Steam's answer could not be read.".into()))
                };
                line.map(read).transpose()
            },
            move |app, ui, answer| {
                if app.steam_asked.load(SeqCst) == this {
                    app.steam_answered(ui, answer);
                }
            },
        );
    }

    /// A code to scan with the Steam app on a phone, and to approve there.
    pub(crate) fn steam_code(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let this = self.steam_asked.fetch_add(1, SeqCst) + 1;
        self.clear_earlier_session();
        let store = ui.global::<Store>();
        store.set_steam_state(BY_CODE);
        store.set_steam_scanned(false);
        store.set_steam_code(Default::default());
        if self.demo {
            store.set_steam_code(code_image("https://example.org/a-code-that-signs-in-to-nothing"));
            return;
        }
        self.job(
            move |app| app.wait_for_scan(this),
            move |app, ui, answer| {
                if app.steam_asked.load(SeqCst) == this {
                    app.steam_answered(ui, answer);
                }
            },
        );
    }

    /// The sign-in the code stands for, shown to the Steam app on this same device: a phone
    /// cannot scan its own screen. [Tried up to asking the Steam app; that it takes the
    /// address and asks for approval was not seen. Where it does not, Android says so.]
    pub(crate) fn steam_here(self: &Arc<Self>) {
        #[cfg(target_os = "android")]
        if let Some(ui) = self.ui.upgrade().filter(|_| !self.demo) {
            const STEAM_APP: &str = "com.valvesoftware.android.steam.community";
            let address = self.steam_address.lock().unwrap().clone();
            if let Err(e) = crate::android::view_in(&address, Some(STEAM_APP)) {
                self.say(&ui, &format!("Couldn't open it: {e}"), true);
            }
        }
    }

    /// Show Steam's code, a new one each time it changes, until it is approved: `None`
    /// where the person stopped waiting.
    fn wait_for_scan(self: &Arc<Self>, this: usize) -> Result<Option<SteamAccount>> {
        const LONGEST: Duration = Duration::from_secs(300);
        let http = self.catalog.http();
        let mut session = steam_qr::start(http.as_ref(), "Crumpet Games")
            .map_err(|e| Error::Unsupported(format!("Could not start signing in to Steam: {e}")))?;
        let (mut shown, mut was_scanned, began) = (String::new(), false, Instant::now());
        loop {
            if session.challenge_url != shown {
                shown = session.challenge_url.clone();
                let address = shown.clone();
                *self.steam_address.lock().unwrap() = shown.clone();
                self.show(move |app, ui| {
                    if app.steam_asked.load(SeqCst) == this {
                        ui.global::<Store>().set_steam_code(code_image(&address));
                    }
                });
            }
            // In short steps, so that being stopped is noticed at once.
            let until = Instant::now() + Duration::from_secs(session.interval);
            while Instant::now() < until {
                if self.steam_asked.load(SeqCst) != this {
                    return Ok(None);
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            match steam_qr::poll(http.as_ref(), &mut session)? {
                Poll::Done(account) => return Ok(Some(account)),
                Poll::Expired => {
                    return Err(Error::Unsupported(
                        "The code ran out, or the sign-in was refused in the Steam app. Try again.".into(),
                    ))
                }
                Poll::Waiting { .. } if began.elapsed() > LONGEST => {
                    return Err(Error::Unsupported(
                        "Nobody scanned the code in five minutes. Try again when you are ready.".into(),
                    ))
                }
                Poll::Waiting { scanned } if scanned != was_scanned => {
                    was_scanned = scanned;
                    self.show(move |app, ui| {
                        if app.steam_asked.load(SeqCst) == this {
                            ui.global::<Store>().set_steam_scanned(scanned);
                        }
                    });
                }
                Poll::Waiting { .. } => {}
            }
        }
    }

    pub(crate) fn steam_stop(&self) {
        self.steam_asked.fetch_add(1, SeqCst);
        self.window.close();
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Store>().set_steam_state(NOT_ASKED);
        }
    }

    pub(crate) fn steam_answered(self: &Arc<Self>, ui: &AppWindow, answer: Result<Option<SteamAccount>>) {
        ui.global::<Store>().set_steam_state(NOT_ASKED);
        let account = match answer {
            Ok(Some(account)) => account,
            // Closed, or stopped: nothing changes.
            Ok(None) => return,
            Err(e) => return self.say(ui, &e.to_string(), true),
        };
        let (many, played) = (account.owned.len(), account.played.clone());
        let mut key_stays = false;
        let another = self.library.lock().unwrap().0.steam.as_ref().is_some_and(|was| was.steamid != account.steamid);
        if let Err(e) = self.save(|library| library.steam = Some(account)) {
            return self.say(ui, &format!("Could not sign in to Steam: {e}"), true);
        }
        // (The window is signed in as the new account by now: it cannot take away a key of
        // the other's.)
        if another && self.forget_steam_key() {
            steam_key::settled(&self.dirs.config);
            key_stays = true;
        }
        // How long each game was played, where Steam said, beside what the Steam app's own
        // files here say.
        let hours = self.played_file();
        let _ = match played.is_empty() {
            true => std::fs::remove_file(&hours).map_err(Error::from),
            false => steam_played::keep(&hours, &played),
        };
        self.show_accounts(ui);
        match key_stays {
            true => self.say(ui, KEY_STAYS, true),
            false => self.say(ui, &format!("Signed in to Steam. In your library: {}.", games_and_tools(many)), false),
        }
        self.look();
    }

    /// The Steam key Crumpet Market may keep for the account, to bring the hours up to
    /// date: with the account gone from here, so is its key. Says whether Crumpet Market had
    /// Steam make it: it is then to be taken away there too, and that is noted.
    fn forget_steam_key(&self) -> bool {
        if steam_key::kept(&self.dirs.config).is_none() {
            return false;
        }
        self.keeper.forget(secrets::STEAM_KEY);
        steam_key::forget(&self.dirs.config)
    }

    /// The folder in which the sign-in window keeps a store's session.
    fn session(&self, site: &str) -> std::path::PathBuf {
        self.dirs.config.join(format!("{site}-session")) // (not shown)
    }

    /// Clear the window's session of a store that was signed out of: it must not be there
    /// for whoever signs in next.
    fn clear_session(self: &Arc<Self>, site: &'static str) {
        if self.demo {
            let _ = std::fs::remove_dir_all(self.session(site));
            return;
        }
        self.window.sign_out(&self.session(site));
        self.job(
            move |app| app.window.settle(site, &app.session(site)),
            |app, ui, cleared| {
                if let Err(e) = cleared {
                    app.say(ui, &e.to_string(), true);
                }
            },
        );
    }

    /// At start: what the app was closed in the middle of. A key that is still to be taken
    /// away on Steam, and a session that could not be cleared.
    pub(crate) fn finish_signing_out(self: &Arc<Self>, ui: &AppWindow) {
        if self.demo || self.platform.os == crumpet_fetch::platform::Os::Android {
            return;
        }
        let signed_in = self.library.lock().unwrap().0.steam.as_ref().map(|account| account.steamid.clone());
        let session = window::session_kept(&self.session("steam")); // (not shown)
        match steam_key::owed(&self.dirs.config, signed_in.as_deref(), session) {
            Owed::Nothing => {}
            Owed::Ask => self.take_key_away(),
            Owed::Tell => {
                steam_key::settled(&self.dirs.config);
                self.say(ui, KEY_STAYS, true);
            }
        }
        self.job(
            |app| {
                // (Said as a window opens on it, if it still cannot be cleared then.)
                let _ = app.window.settle("steam", &app.session("steam")); // (not shown)
                let _ = app.window.settle("gog", &app.session("gog")); // (not shown)
            },
            |_, _, ()| {},
        );
    }

    /// Have Steam take away the key Crumpet Market made, in the window that is still signed
    /// in there, and clear its session then. Where that does not get through, the person is
    /// told: with the session gone nobody can ask again.
    fn take_key_away(self: &Arc<Self>) {
        let this = self.steam_asked.load(SeqCst);
        self.key_going.store(true, SeqCst);
        self.job(
            move |app| {
                let session = app.session("steam"); // (not shown)
                let still = app.steam_asked.load(SeqCst) == this && window::session_kept(&session);
                let said = still.then(|| app.window.ask("steam-key-revoke", &session)); // (not shown)
                is_gone(said.and_then(|said| said.ok()).flatten().as_deref())
            },
            move |app, ui, gone| {
                steam_key::settled(&app.dirs.config);
                // (Signed in again meanwhile: the session is the new sign-in's.)
                let signed_in = app.library.lock().unwrap().0.steam.is_some();
                if app.steam_asked.load(SeqCst) == this {
                    app.key_going.store(false, SeqCst);
                    if !signed_in {
                        app.clear_session("steam"); // (not shown)
                    }
                }
                if !gone {
                    app.say(ui, KEY_STAYS, true);
                }
            },
        );
    }

    /// Someone signs in while the account before is still signed in in the window, for its key
    /// to be taken away: that ends here, and its session goes, so that the new sign-in has
    /// nothing of it. (Whoever pressed the button hears if the key may still be there.)
    fn clear_earlier_session(self: &Arc<Self>) {
        self.catch_up();
        let signed_in = self.library.lock().unwrap().0.steam.is_some();
        if self.key_going.swap(false, SeqCst) && !signed_in {
            self.clear_session("steam"); // (not shown)
        }
    }

    pub(crate) fn steam_sign_out(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.steam_stop();
        let made = self.forget_steam_key();
        let owed = self.keeper.owed();
        let written = self.save(|library| {
            library.steam = None;
            library.sign_ins.signed_out = owed;
        });
        if let Err(e) = written {
            return self.say(&ui, &format!("Could not sign out: {e}"), true);
        }
        match made {
            true => self.take_key_away(),
            false => self.clear_session("steam"), // (not shown)
        }
        let _ = std::fs::remove_file(self.played_file());
        my_games::forget(&self.dirs.cache, SourceKind::Steam);
        self.forget_adults(SourceKind::Steam);
        self.show_accounts(&ui);
        self.say(&ui, "Signed out of Steam on this device", false);
        self.look();
    }

    /// GOG's own page, in a small window beside this one.
    pub(crate) fn gog_window(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let this = self.gog_play.keys.changed();
        ui.global::<Store>().set_gog_state(IN_WINDOW);
        if self.demo {
            return;
        }
        self.job(
            |app| {
                let line = app.window.ask("gog", &app.dirs.config.join("gog-session"))?; // (not shown)
                let Some(line) = line else { return Ok(None) };
                let code = gog_account::code_of(&line)
                    .ok_or_else(|| Error::Parse("GOG's answer could not be read.".into()))?;
                gog_account::library(app.catalog.http().as_ref(), &code).map(Some)
            },
            move |app, ui, answer| {
                if app.gog_play.keys.sign_in() == this {
                    app.gog_answered(ui, answer);
                }
            },
        );
    }

    pub(crate) fn gog_stop(&self) {
        self.gog_play.keys.changed();
        self.window.close();
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Store>().set_gog_state(NOT_ASKED);
        }
    }

    pub(crate) fn gog_answered(self: &Arc<Self>, ui: &AppWindow, answer: Result<Option<(GogAccount, String)>>) {
        ui.global::<Store>().set_gog_state(NOT_ASKED);
        let (account, key) = match answer {
            Ok(Some(got)) => got,
            Ok(None) => return,
            Err(e) => return self.say(ui, &format!("Could not read your GOG library: {e}"), true),
        };
        // GOG's key goes where sign-ins are kept and nowhere else. Not kept, the person is
        // not signed in: half would be worse.
        if let Err(e) = self.keeper.put(secrets::GOG, &key) {
            return self.say(ui, &format!("Could not sign in to GOG: {e}"), true);
        }
        let (many, owed) = (account.owned.len(), self.keeper.owed());
        let written = self.save(|library| {
            library.gog = Some(account);
            library.sign_ins.signed_out = owed;
        });
        if let Err(e) = written {
            self.keeper.forget(secrets::GOG);
            return self.say(ui, &format!("Could not sign in to GOG: {e}"), true);
        }
        self.show_accounts(ui);
        self.say(ui, &format!("Signed in to GOG. In your library: {}.", games(many)), false);
        self.look();
    }

    pub(crate) fn gog_sign_out(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.gog_stop();
        self.gog_play.signed_out(self.as_ref());
        self.keeper.forget(secrets::GOG);
        let owed = self.keeper.owed();
        let written = self.save(|library| {
            library.gog = None;
            library.sign_ins.signed_out = owed;
        });
        if let Err(e) = written {
            return self.say(&ui, &format!("Could not sign out: {e}"), true);
        }
        self.clear_session("gog"); // (not shown)
        my_games::forget(&self.dirs.cache, SourceKind::Gog);
        self.forget_adults(SourceKind::Gog);
        self.show_accounts(&ui);
        self.say(&ui, "Signed out of GOG on this device", false);
        self.look();
    }

    pub(crate) fn played_file(&self) -> std::path::PathBuf {
        self.dirs.config.join("steam-played.json") // (not shown)
    }
}
