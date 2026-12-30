//! Signing in to Steam, GOG and Epic, for what the person owns there. A sign-in is every
//! Crumpet app's: made in Crumpet Market it counts here, and the other way round.
//!
//! Crumpet Fetch does it (`crumpet-fetch-accounts`); this shows how far it has got.

use crate::{i18n, App, AppWindow, SigningIn, Store, StoreAccount};
use crumpet_fetch::error::{Error, Result};
use crumpet_fetch::http::Http;
use crumpet_fetch::library::{Library, Opened};
use crumpet_fetch::parental::Family;
use crumpet_fetch_accounts::steam_key::Owed;
use crumpet_fetch_accounts::{sealed, secrets, steam_key, steam_qr, sync, window};
use crumpet_fetch_install::install::Dirs;
use crumpet_fetch_install::sign_in::{self, Account, Asked, Asks, Shop, SignedIn, Step, Way, KEY_STAYS};
use slint::ComponentHandle;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;
use std::time::Instant;

/// Did the window say that Steam took the key away? Only Steam's own word counts.
pub(crate) fn is_gone(line: Option<&str>) -> bool {
    let said = line.and_then(|line| serde_json::from_str::<serde_json::Value>(line.trim()).ok());
    said.is_some_and(|said| said["state"] == "revoked")
}

/// What to tell the person of the files read at the start: which was damaged or could not
/// be read, and what became of it. Nothing where all was well.
pub(crate) fn told_of(settings: &Opened, library: &Opened, own: &Opened, family: &(Family, Opened)) -> Vec<String> {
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
    match own {
        Opened::Read | Opened::Fresh => {}
        Opened::SetAside(file) => told.push(i18n::tr(&format!("The list of folders with your retro games was damaged, and starts empty. What could not be read is kept in the file {}.", aside(file)))),
        Opened::Unreadable(_) => told.push(i18n::tr("The list of folders with your retro games could not be read. It is left as it is, and nothing you change in it is kept.")),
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

/// A square code, dark on light whatever the theme (phones read no other).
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

/// What a sign-in of Crumpet Fetch's borrows of this app.
struct Asking {
    app: Arc<App>,
    shop: Shop,
    /// Which sign-in it is, by [`App::asked_in`].
    this: usize,
}

impl Asking {
    /// Change what is on screen, unless this sign-in is over by then.
    fn show(&self, change: impl FnOnce(&Arc<App>, &AppWindow) + Send + 'static) {
        let this = self.this;
        self.app.show(move |app, ui| {
            if app.asked_in.load(SeqCst) == this {
                change(app, ui);
            }
        });
    }
}

impl Asks for Asking {
    fn app(&self) -> &str {
        "Crumpet Games"
    }
    fn http(&self) -> Arc<dyn Http> {
        self.app.catalog.http()
    }
    fn dirs(&self) -> &Dirs {
        &self.app.dirs
    }
    fn going(&self) -> bool {
        self.app.asked_in.load(SeqCst) == self.this
    }
    fn step(&self, step: Step) {
        let shop = self.shop;
        self.show(move |app, ui| app.step(ui, shop, step));
    }
    fn translated(&self, words: &str) -> String {
        i18n::tr(words)
    }
    fn language(&self) -> String {
        i18n::language().to_string()
    }
    fn window(&self, site: &str, folder: &std::path::Path) -> Result<Option<String>> {
        self.app.window.ask(site, folder)
    }
}

/// The letters to type, `ABCD-EFGH-JKLM-NPQR`, with the second half under the first: beside
/// the code to scan there is no room for all of them, and they are not to break within four.
fn on_two_lines(letters: &str) -> String {
    match letters.match_indices('-').nth(1) {
        Some((at, _)) => format!("{}\n{}", &letters[..=at], &letters[at + 1..]),
        None => letters.to_string(),
    }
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
        let signing = *self.signing.lock().unwrap();
        store.set_signing(signing.is_some());
        let accounts = Shop::ALL.map(|shop| {
            let has = match shop {
                Shop::Steam => library.0.steam.as_ref().map(|a| games_and_tools(a.owned.len())),
                Shop::Gog => library.0.gog.as_ref().map(|a| games(a.owned.len())),
                Shop::Epic => library.0.epic.as_ref().map(|a| games(a.owned.len())),
            };
            let state = signing.filter(|(which, _)| *which == shop).map_or(SigningIn::No, |(_, how)| how);
            StoreAccount { inside: shop.signed_in(&library.0), has: has.unwrap_or_default().into(), state }
        });
        store.set_accounts(crate::marks::renewed(store.get_accounts(), accounts.to_vec()));
        store.set_keys_place(match () {
            _ if self.keeper.place() == secrets::Place::File => 1,
            _ if self.keeper.in_trouble() => 2,
            _ => 0,
        });
    }

    /// How the sign-in that is under way goes on, or that there is none.
    fn signing_is(&self, ui: &AppWindow, signing: Option<(Shop, SigningIn)>) {
        *self.signing.lock().unwrap() = signing;
        self.show_accounts(ui);
    }

    /// Sign in to a store: Crumpet Fetch does it, and this shows how far it has got. One at a
    /// time: another one that is under way is stopped, as is the same one where the person
    /// goes on in another way.
    pub(crate) fn sign_in(self: &Arc<Self>, shop: Shop, how: SigningIn) {
        let Some(ui) = self.ui.upgrade() else { return };
        let way = match how {
            SigningIn::No => return,
            SigningIn::Window => Way::Window,
            SigningIn::Elsewhere => Way::Elsewhere,
            SigningIn::Browser => Way::Browser,
        };
        self.sign_in_stop();
        let this = self.asked_in.fetch_add(1, SeqCst) + 1;
        match shop {
            Shop::Steam => self.clear_earlier_session(),
            Shop::Gog => {
                self.gog_play.keys.changed();
            }
            Shop::Epic => {}
        }
        let store = ui.global::<Store>();
        store.set_signin_code(Default::default());
        store.set_signin_letters(Default::default());
        store.set_signin_lines(Default::default());
        store.set_signin_scanned(false);
        store.set_signin_answered(false);
        store.set_signin_alone(false);
        store.set_signin_page(sealed::PAGE.trim_start_matches("https://").trim_end_matches('/').into());
        self.signing_is(&ui, Some((shop, how)));
        if self.demo {
            if how == SigningIn::Elsewhere {
                let address = "https://example.org/a-code-that-signs-in-to-nothing".to_string();
                self.step(&ui, shop, Step::Codes { address, letters: Some("ABCD-EFGH-JKLM-NPQR".into()) });
            }
            return;
        }
        self.job(
            move |app| sign_in::ask(shop, way, &Asking { app: app.clone(), shop, this }),
            move |app, ui, Asked { answer, turn }| {
                // (Stopped meanwhile: it is for nobody.)
                let signed_in = app.asked_in.load(SeqCst) == this && app.signed_in(ui, shop, answer);
                drop(turn);
                if !signed_in {
                    app.came_to_nothing(shop);
                }
            },
        );
    }

    /// Show how far a sign-in has got.
    fn step(self: &Arc<Self>, ui: &AppWindow, shop: Shop, step: Step) {
        let store = ui.global::<Store>();
        match step {
            Step::Codes { address, letters } => {
                store.set_signin_code(code_image(&address));
                let letters = letters.unwrap_or_default();
                store.set_signin_lines(on_two_lines(&letters).into());
                store.set_signin_letters(letters.into());
                *self.steam_address.lock().unwrap() = address;
            }
            Step::NoOtherDevice => store.set_signin_alone(true),
            Step::Scanned(scanned) => store.set_signin_scanned(scanned),
            Step::Answered => store.set_signin_answered(true),
            Step::WindowInstead(why) => {
                self.say(ui, &why, false);
                self.signing_is(ui, Some((shop, SigningIn::Window)));
            }
        }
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

    /// Stop the sign-in that is under way, where there is one.
    pub(crate) fn sign_in_stop(self: &Arc<Self>) {
        let Some((shop, _)) = self.signing.lock().unwrap().take() else { return };
        self.asked_in.fetch_add(1, SeqCst);
        if shop == Shop::Gog {
            self.gog_play.keys.changed();
        }
        sign_in::forget_hand_back(&self.dirs, shop);
        self.window.close();
        if let Some(ui) = self.ui.upgrade() {
            self.show_accounts(&ui);
        }
    }

    /// Says whether somebody is signed in now.
    pub(crate) fn signed_in(self: &Arc<Self>, ui: &AppWindow, shop: Shop, answer: Result<Option<SignedIn>>) -> bool {
        self.signing_is(ui, None);
        let new = match answer {
            Ok(Some(new)) => new,
            // Closed, or stopped: nothing changes.
            Ok(None) => return false,
            Err(e) => {
                self.say(ui, &shop.could_not(&e), true);
                return false;
            }
        };
        let many = new.account.owned();
        let said = match &new.account {
            Account::Steam(_) => format!("Signed in to Steam. In your library: {}.", games_and_tools(many)),
            Account::Gog(_) => format!("Signed in to GOG. In your library: {}.", games(many)),
            Account::Epic(_) => format!("Signed in to Epic. In your library: {}.", games(many)),
        };
        let kept = sign_in::keep(new, &self.dirs, &self.keeper, &|change| self.save(|library| change(library)));
        self.show_accounts(ui);
        match kept {
            Err(e) => {
                self.say(ui, &shop.could_not(&e), true);
                false
            }
            Ok(kept) => {
                match kept.key_stays {
                    true => self.say(ui, KEY_STAYS, true),
                    false => self.say(ui, &said, false),
                }
                self.look();
                true
            }
        }
    }

    /// After a sign-in that came to nothing, and at the start, for one Crumpet Games was
    /// closed in the middle of. (Another one that has begun since clears up after itself.)
    pub(crate) fn came_to_nothing(self: &Arc<Self>, shop: Shop) {
        let under_way = self.signing.lock().unwrap().is_some_and(|(which, _)| which == shop);
        if under_way || shop.signed_in(&self.library.lock().unwrap().0) {
            return;
        }
        self.job(
            move |app| sign_in::came_to_nothing(shop, &app.dirs, &app.files.library, &app.window),
            |app, ui, cleared| {
                if let Err(e) = cleared {
                    app.say(ui, &e.to_string(), true);
                }
            },
        );
    }

    /// Ask Epic what the person owns there now, every few hours: a game got on Epic's own site
    /// is then here too.
    pub(crate) fn ask_what_is_owned(self: &Arc<Self>) {
        let shop = Shop::Epic;
        let android = self.platform.os == crumpet_fetch::platform::Os::Android;
        if self.demo || android || !shop.signed_in(&self.library.lock().unwrap().0) {
            return;
        }
        let mut asked = self.owned_asked.lock().unwrap();
        if asked.is_some_and(|asked| asked.elapsed() < sign_in::OWNED_FOR) {
            return;
        }
        *asked = Some(Instant::now());
        drop(asked);
        self.job(
            move |app| {
                let mut going = || !app.over.load(SeqCst) && shop.signed_in(&app.library.lock().unwrap().0);
                sign_in::owned_again(shop, app.catalog.http().as_ref(), &app.dirs, &app.keeper, &mut going)
            },
            |app, ui, owned| match owned {
                Ok(Some(account)) => {
                    let save = |change: &mut dyn FnMut(&mut Library)| app.save(|library| change(library));
                    if sign_in::keep_owned(account, &save).unwrap_or(false) {
                        app.show_accounts(ui);
                        app.look();
                    }
                }
                Err(e) if sign_in::sign_in_again(&e) => app.say(ui, &e.to_string(), true),
                // (No network, say: at the next look, not in some hours.)
                Err(_) => *app.owned_asked.lock().unwrap() = None,
                Ok(None) => {}
            },
        );
    }

    /// Clear the window's session of Steam: it must not be there for whoever signs in next.
    fn clear_steams_session(self: &Arc<Self>) {
        let session = Shop::Steam.session(&self.dirs);
        self.window.sign_out(&session);
        self.job(
            move |app| app.window.settle(Shop::Steam.site(), &session),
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
        Shop::ALL.iter().for_each(|shop| self.came_to_nothing(*shop));
        let signed_in = self.library.lock().unwrap().0.steam.as_ref().map(|account| account.steamid.clone());
        let session = window::session_kept(&Shop::Steam.session(&self.dirs));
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
                for shop in Shop::ALL {
                    let _ = app.window.settle(shop.site(), &shop.session(&app.dirs));
                }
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
                let session = Shop::Steam.session(&app.dirs);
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
                        app.clear_steams_session();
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
        self.steam_asked.fetch_add(1, SeqCst);
        let signed_in = self.library.lock().unwrap().0.steam.is_some();
        if self.key_going.swap(false, SeqCst) && !signed_in {
            self.clear_steams_session();
        }
    }

    /// Forget an account on this device; the games that are here stay.
    pub(crate) fn sign_out(self: &Arc<Self>, shop: Shop) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.sign_in_stop();
        // (Another Crumpet app may have signed out meanwhile.)
        self.catch_up();
        if !shop.signed_in(&self.library.lock().unwrap().0) {
            self.forget_adults(shop.kind());
            return self.show_accounts(&ui);
        }
        if shop == Shop::Gog {
            self.gog_play.signed_out(self.as_ref());
        }
        let save = |change: &mut dyn FnMut(&mut Library)| self.save(|library| change(library));
        let signed_out = match sign_in::sign_out(shop, &self.dirs, &self.keeper, &self.window, &save) {
            Ok(signed_out) => signed_out,
            Err(e) => return self.say(&ui, &format!("Could not sign out: {e}"), true),
        };
        self.forget_adults(shop.kind());
        self.show_accounts(&ui);
        self.say(&ui, shop.signed_out_said(), false);
        if signed_out.revoke {
            self.take_key_away();
        }
        self.job(
            move |app| sign_in::after_sign_out(signed_out, &app.dirs, &app.window),
            |app, ui, cleared| {
                if let Err(e) = cleared {
                    app.say(ui, &e.to_string(), true);
                }
            },
        );
        self.look();
    }
}
