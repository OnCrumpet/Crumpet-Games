//! Signing in to Steam, GOG, Epic and Amazon, for what the person owns there. A sign-in is every
//! Crumpet app's: made in Crumpet Market it counts here, and the other way round.
//!
//! Crumpet Fetch does it (`crumpet-fetch-accounts`); this shows how far it has got.

use crate::{i18n, App, AppWindow, Layout, Store};
use crumpet_fetch::account::{AmazonAccount, EpicAccount, GogAccount, SteamAccount};
use crumpet_fetch::error::{Error, Result};
use crumpet_fetch::library::{Library, Opened};
use crumpet_fetch::model::SourceKind;
use crumpet_fetch_accounts::gog_account::HandedBack;
use crumpet_fetch_accounts::steam_qr::{self, Poll};
use crumpet_fetch_accounts::{amazon_account, epic_account};
use crumpet_fetch_accounts::{gog_account, my_games, secrets, steam_account, steam_played, sync};
use crumpet_fetch_install::{install, legendary, nile, said};
use slint::ComponentHandle;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How a sign-in stands, by the numbers the page has for it.
const NOT_ASKED: i32 = 0;
const IN_WINDOW: i32 = 1;
const BY_CODE: i32 = 2;

/// The files Crumpet Browser's answers come back in.
const FROM_EPIC: &str = "epic.json"; // (not shown)
const FROM_AMAZON: &str = "amazon.json"; // (not shown)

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
        let (steam, gog, epic, amazon) = (&library.0.steam, &library.0.gog, &library.0.epic, &library.0.amazon);
        store.set_steam_in(steam.is_some());
        store.set_gog_in(gog.is_some());
        store.set_epic_in(epic.is_some());
        store.set_amazon_in(amazon.is_some());
        store.set_steam_has(steam.as_ref().map(|a| games_and_tools(a.owned.len())).unwrap_or_default().into());
        store.set_gog_has(gog.as_ref().map(|a| games(a.owned.len())).unwrap_or_default().into());
        store.set_epic_has(epic.as_ref().map(|a| games(a.owned.len())).unwrap_or_default().into());
        store.set_amazon_has(amazon.as_ref().map(|a| games(a.owned.len())).unwrap_or_default().into());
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
        let another = self.library.lock().unwrap().0.steam.as_ref().is_some_and(|was| was.steamid != account.steamid);
        if let Err(e) = self.save(|library| library.steam = Some(account)) {
            return self.say(ui, &format!("Could not sign in to Steam: {e}"), true);
        }
        if another {
            self.forget_steam_key();
        }
        // How long each game was played, where Steam said, beside what the Steam app's own
        // files here say.
        let hours = self.played_file();
        let _ = match played.is_empty() {
            true => std::fs::remove_file(&hours).map_err(Error::from),
            false => steam_played::keep(&hours, &played),
        };
        self.show_accounts(ui);
        self.say(ui, &format!("Signed in to Steam. In your library: {}.", games_and_tools(many)), false);
        self.look();
    }

    /// The Steam key Crumpet Market may keep for the account, to bring the hours up to
    /// date: with the account gone from here, so is its key.
    fn forget_steam_key(&self) {
        let marker = self.dirs.config.join("steam-key"); // (not shown)
        if marker.exists() {
            self.keeper.forget(secrets::STEAM_KEY);
            let _ = std::fs::remove_file(marker);
        }
    }

    pub(crate) fn steam_sign_out(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.steam_stop();
        self.forget_steam_key();
        let owed = self.keeper.owed();
        let written = self.save(|library| {
            library.steam = None;
            library.sign_ins.signed_out = owed;
        });
        if let Err(e) = written {
            return self.say(&ui, &format!("Could not sign out: {e}"), true);
        }
        let _ = std::fs::remove_dir_all(self.dirs.config.join("steam-session"));
        let _ = std::fs::remove_file(self.played_file());
        my_games::forget(&self.dirs.cache, SourceKind::Steam);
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
        let _ = std::fs::remove_dir_all(self.dirs.config.join("gog-session"));
        my_games::forget(&self.dirs.cache, SourceKind::Gog);
        self.show_accounts(&ui);
        self.say(&ui, "Signed out of GOG on this device", false);
        self.look();
    }

    /// Epic's own page, in a small window beside this one. What speaks to Epic from there on
    /// is Legendary, a program of its own that Crumpet Fetch fetches and runs, and that is
    /// where the keyring is given Epic's key. [Nobody has signed in to a real account yet.]
    pub(crate) fn epic_window(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let this = self.epic_asked.fetch_add(1, SeqCst) + 1;
        ui.global::<Store>().set_epic_state(IN_WINDOW);
        if self.demo {
            return;
        }
        let by_remote = ui.global::<Store>().get_layout() == Layout::Tv;
        self.job(
            move |app| {
                let mut going = || app.epic_asked.load(SeqCst) == this;
                let answer = if by_remote { app.ask_browser(FROM_EPIC, epic_account::browser_args, &going) } else { Err(None) };
                let code = match answer {
                    Ok(HandedBack::Code(code)) => Some(code),
                    Ok(HandedBack::Declined) => None,
                    other => {
                        let why = match other {
                            Err(why) => why,
                            Ok(_) => Some("The Crumpet Browser on this device is from before it could sign you in to Epic. Update Crumpet Browser to sign in with the remote. The sign-in window is opening instead.".to_string()),
                        };
                        if let Some(why) = why {
                            app.show(move |app, ui| app.say(ui, &why, false));
                        }
                        app.window.ask("epic", &app.dirs.config.join("epic-session"))? // (not shown)
                    }
                };
                let Some(code) = code else { return Ok(None) };
                let http = app.catalog.http();
                match legendary::sign_in(http.as_ref(), &app.dirs, &app.keeper, &code, &mut going) {
                    Err(Error::Cancelled) => Ok(None),
                    answer => answer.map(Some),
                }
            },
            move |app, ui, answer| match app.epic_asked.load(SeqCst) == this {
                true => app.epic_answered(ui, answer),
                false => app.forget_half_an_epic_sign_in(),
            },
        );
    }

    /// On a TV a store's page opens in Crumpet Browser, which a remote can drive, and the
    /// one-time code it ends with comes back in a file (`name`) only this person can read.
    /// Where that cannot be done, why not. [Tried with a stand-in for Crumpet Browser.]
    pub(crate) fn ask_browser(
        &self,
        name: &str,
        args: fn(&std::path::Path) -> Vec<String>,
        going: &dyn Fn() -> bool,
    ) -> std::result::Result<HandedBack, Option<String>> {
        let Some(browser) = install::find_tv_browser(&self.dirs) else {
            return Err(Some("Crumpet Browser, which a remote can drive, is not on this device. Crumpet Market can install it. The sign-in window is opening instead.".to_string()));
        };
        let answered = (|| {
            let folder = self.dirs.cache.join("hand-back"); // (not shown)
            std::fs::create_dir_all(&folder)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700))?;
            }
            self.forget_hand_back(name);
            let file = folder.join(name);
            install::launch_with(&browser.program, &browser.args_writing(&args(&file), &folder))?;
            // (One that knows the request says so as soon as it has started.)
            gog_account::await_hand_back(&file, Duration::from_secs(25), Duration::from_secs(600), going)
        })();
        self.forget_hand_back(name);
        answered.map_err(|e: Error| {
            Some(format!("Crumpet Browser could not be used to sign in ({e}). The sign-in window is opening instead."))
        })
    }

    /// Before asking, after the answer and when nobody waits any more: a Crumpet Browser
    /// that answers late must not leave a code lying there.
    fn forget_hand_back(&self, name: &str) {
        let file = self.dirs.cache.join("hand-back").join(name); // (not shown)
        let _ = std::fs::remove_file(file.with_extension("json.asked")); // (not shown)
        let _ = std::fs::remove_file(file);
    }

    /// A sign-in that came to nothing leaves no key behind with nobody signed in.
    fn forget_half_an_epic_sign_in(&self) {
        if self.library.lock().unwrap().0.epic.is_none() {
            self.keeper.forget(secrets::EPIC);
        }
    }

    pub(crate) fn epic_stop(&self) {
        self.epic_asked.fetch_add(1, SeqCst);
        self.forget_hand_back(FROM_EPIC);
        self.window.close();
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Store>().set_epic_state(NOT_ASKED);
        }
    }

    pub(crate) fn epic_answered(self: &Arc<Self>, ui: &AppWindow, answer: Result<Option<EpicAccount>>) {
        ui.global::<Store>().set_epic_state(NOT_ASKED);
        let account = match answer {
            Ok(Some(account)) => account,
            Ok(None) => return self.forget_half_an_epic_sign_in(),
            Err(e) => {
                self.forget_half_an_epic_sign_in();
                return self.say(ui, &format!("Could not sign in to Epic: {e}"), true);
            }
        };
        let (many, owed) = (account.owned.len(), self.keeper.owed());
        let written = self.save(|library| {
            library.epic = Some(account);
            library.sign_ins.signed_out = owed;
        });
        if let Err(e) = written {
            self.forget_half_an_epic_sign_in();
            return self.say(ui, &format!("Could not sign in to Epic: {e}"), true);
        }
        self.show_accounts(ui);
        self.say(ui, &format!("Signed in to Epic. In your library: {}.", games(many)), false);
        self.look();
    }

    pub(crate) fn epic_sign_out(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.epic_stop();
        self.keeper.forget(secrets::EPIC);
        let owed = self.keeper.owed();
        let written = self.save(|library| {
            library.epic = None;
            library.sign_ins.signed_out = owed;
        });
        if let Err(e) = written {
            return self.say(&ui, &format!("Could not sign out: {e}"), true);
        }
        let _ = std::fs::remove_dir_all(self.dirs.config.join("epic-session"));
        // What Legendary noted of the account goes too, once it is not in use.
        self.job(|app| legendary::signed_out(&app.dirs), |_, _, ()| {});
        self.show_accounts(&ui);
        self.say(&ui, "Signed out of Epic on this device", false);
        self.look();
    }

    /// Amazon's own page, in the same way. What speaks to Amazon from there on is Nile, a
    /// program of its own too, and the key it gets goes to the keyring from here.
    /// [Nobody has signed in to a real account yet.]
    pub(crate) fn amazon_window(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let this = self.amazon_asked.fetch_add(1, SeqCst) + 1;
        ui.global::<Store>().set_amazon_state(IN_WINDOW);
        if self.demo {
            return;
        }
        let by_remote = ui.global::<Store>().get_layout() == Layout::Tv;
        self.job(
            move |app| {
                let mut going = || app.amazon_asked.load(SeqCst) == this;
                let answer = match by_remote {
                    true => app.ask_browser(FROM_AMAZON, amazon_account::browser_args, &going),
                    false => Err(None),
                };
                let line = match answer {
                    Ok(HandedBack::Code(line)) => Some(line),
                    Ok(HandedBack::Declined) => None,
                    other => {
                        let why = match other {
                            Err(why) => why,
                            Ok(_) => Some("The Crumpet Browser on this device is from before it could sign you in to Amazon. Update Crumpet Browser to sign in with the remote. The sign-in window is opening instead.".to_string()),
                        };
                        if let Some(why) = why {
                            app.show(move |app, ui| app.say(ui, &why, false));
                        }
                        app.window.ask("amazon", &app.dirs.config.join("amazon-session"))? // (not shown)
                    }
                };
                let Some(line) = line else { return Ok(None) };
                let said = amazon_account::signed_in(&line).ok_or_else(said::sign_in_to_amazon_again)?;
                match nile::sign_in(app.catalog.http().as_ref(), &app.dirs, &said, &mut going) {
                    Err(Error::Cancelled) => Ok(None),
                    answer => answer.map(Some),
                }
            },
            move |app, ui, answer| match app.amazon_asked.load(SeqCst) == this {
                true => app.amazon_answered(ui, answer),
                // Stopped meanwhile: this device is none of the account's after all.
                false => app.tell_amazon_no_more(answer.ok().flatten().map(|(key, _)| key)),
            },
        );
    }

    /// Take this device off the account's own list of them, which is where the key ends.
    fn tell_amazon_no_more(self: &Arc<Self>, key: Option<String>) {
        let Some(key) = key else { return };
        self.job(
            move |app| nile::signed_out(&app.dirs, Some(&key)),
            |app, ui, told| {
                if !told {
                    app.say(ui, "Signed out of Amazon on this device, but Amazon could not be told. To end the sign-in there too, remove \"Amazon Games\" from the devices in your Amazon account.", false);
                }
            },
        );
    }

    pub(crate) fn amazon_stop(&self) {
        self.amazon_asked.fetch_add(1, SeqCst);
        self.forget_hand_back(FROM_AMAZON);
        self.window.close();
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Store>().set_amazon_state(NOT_ASKED);
        }
    }

    pub(crate) fn amazon_answered(self: &Arc<Self>, ui: &AppWindow, answer: Result<Option<(String, AmazonAccount)>>) {
        ui.global::<Store>().set_amazon_state(NOT_ASKED);
        let (key, account) = match answer {
            Ok(Some(signed_in)) => signed_in,
            Ok(None) => return,
            Err(e) => return self.say(ui, &format!("Could not sign in to Amazon: {e}"), true),
        };
        let many = account.owned.len();
        let written = self.keeper.put(secrets::AMAZON, &key).and_then(|()| {
            let owed = self.keeper.owed();
            self.save(|library| {
                library.amazon = Some(account);
                library.sign_ins.signed_out = owed;
            })
        });
        if let Err(e) = written {
            self.keeper.forget(secrets::AMAZON);
            self.tell_amazon_no_more(Some(key));
            return self.say(ui, &format!("Could not sign in to Amazon: {e}"), true);
        }
        self.show_accounts(ui);
        self.say(ui, &format!("Signed in to Amazon. In your library: {}.", games(many)), false);
        self.look();
    }

    pub(crate) fn amazon_sign_out(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.amazon_stop();
        let key = self.keeper.look(secrets::AMAZON).flatten();
        self.keeper.forget(secrets::AMAZON);
        let owed = self.keeper.owed();
        let written = self.save(|library| {
            library.amazon = None;
            library.sign_ins.signed_out = owed;
        });
        if let Err(e) = written {
            return self.say(&ui, &format!("Could not sign out: {e}"), true);
        }
        let _ = std::fs::remove_dir_all(self.dirs.config.join("amazon-session"));
        self.show_accounts(&ui);
        self.say(&ui, "Signed out of Amazon on this device", false);
        self.tell_amazon_no_more(key);
        self.look();
    }

    pub(crate) fn played_file(&self) -> std::path::PathBuf {
        self.dirs.config.join("steam-played.json") // (not shown)
    }
}
