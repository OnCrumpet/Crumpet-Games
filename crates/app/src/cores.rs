//! Newer versions of what plays the person's own games in RetroArch, its cores. The device
//! fetches them from RetroArch's makers itself, so they come without a new version of this
//! app: it looks as it opens, says so where there is one, and one press puts it in. Which
//! those are, and that the person's own cores are left alone, is Crumpet Fetch's to know
//! (`crumpet_fetch_install::cores`).

use crate::{App, AppWindow, Store};
use crumpet_fetch::retro::retroarch::CoreToFetch;
use crumpet_fetch_install::cores::{self, Newer};
use slint::ComponentHandle;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long what the makers' server said holds, for a window that stays open for days.
const HOLDS: Duration = Duration::from_secs(6 * 3600);

#[derive(Default)]
pub(crate) struct NewerCores {
    /// Those there is a newer version of.
    found: Vec<Newer>,
    /// When that was asked last. Empty where no answer came (the device may be offline), and
    /// while there is nothing to ask about.
    asked: Option<Instant>,
    /// It is being looked just now.
    looking: bool,
    /// How often some were put in: what a look found that began before is not so any more.
    updates: u32,
}

/// Cores are on their way, until this is let go of: also where that ends badly.
struct Coming<'a>(&'a AtomicBool);

impl Drop for Coming<'_> {
    fn drop(&mut self) {
        self.0.store(false, SeqCst);
    }
}

/// The consoles these play games of, by name.
fn consoles(cores: &[Newer]) -> String {
    let mut names: Vec<&str> = cores.iter().flat_map(|one| &one.here.systems).copied().collect();
    names.sort_unstable();
    names.dedup();
    names.join(", ")
}

impl App {
    /// Look whether there is a newer version of a core: once the person's games are known, and
    /// each time they come back to the window after a while.
    pub(crate) fn look_for_newer_cores(self: &Arc<Self>) {
        // (What is on its way is looked at when it is in.)
        if self.installs.renewing_cores.load(SeqCst) {
            return;
        }
        let (due, known, updates) = {
            let mut now = self.newer_cores.lock().unwrap();
            if std::mem::replace(&mut now.looking, true) {
                return;
            }
            (now.asked.is_none_or(|at| at.elapsed() > HOLDS), now.found.clone(), now.updates)
        };
        self.job(
            move |app| {
                let here = app.cores_here();
                let any = !here.is_empty();
                let found = match app.demo {
                    true => Ok(crate::demo::newer_cores()),
                    false if due => cores::newer(app.catalog.http(), &app.files.library, here),
                    // (One may be gone since, or its folder of games, or be the person's own now.)
                    false => {
                        let there = |one: &Newer| here.iter().any(|here| here.core == one.here.core);
                        let known = known.into_iter().filter(there).collect();
                        Ok(cores::still_newer(&app.files.library, known))
                    }
                };
                (found, due && any)
            },
            move |app, ui, (found, asked)| {
                let mut now = app.newer_cores.lock().unwrap();
                now.looking = false;
                if let (Ok(found), true) = (found, now.updates == updates) {
                    now.found = found;
                    if asked {
                        now.asked = Some(Instant::now());
                    }
                }
                drop(now);
                app.show_newer_cores(ui);
            },
        );
    }

    pub(crate) fn show_newer_cores(&self, ui: &AppWindow) {
        let store = ui.global::<Store>();
        store.set_newer_cores(consoles(&self.newer_cores.lock().unwrap().found).into());
        store.set_cores_coming(self.installs.renewing_cores.load(SeqCst));
    }

    /// Put them all in now. (No PIN is asked for, as Crumpet Market asks for none to update.)
    pub(crate) fn update_cores(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        if self.look_at_family("") {
            return; // (All begins anew, by what was chosen in another app.)
        }
        let found = self.newer_cores.lock().unwrap().found.clone();
        if found.is_empty() || self.installs.renewing_cores.swap(true, SeqCst) {
            return;
        }
        self.show_newer_cores(&ui);
        self.lasting_job(
            move |app| {
                let _coming = Coming(&app.installs.renewing_cores);
                let (mut done, mut gone, mut failed) = (Vec::new(), Vec::new(), None);
                for one in found {
                    match cores::renew(app.catalog.http(), &app.files.library, &one.here.core, &mut |_, _| true) {
                        Ok(true) => done.push(one),
                        // (It became the person's own meanwhile.)
                        Ok(false) => gone.push(one),
                        Err(e) => failed = Some(crate::installing::why(&e, "RetroArch")),
                    }
                }
                (done, gone, failed)
            },
            |app, ui, (done, gone, failed)| {
                let mut now = app.newer_cores.lock().unwrap();
                // (By its core: a look that ended meanwhile may have found a still newer one of it.)
                let tried = |core: &CoreToFetch| done.iter().chain(&gone).any(|one| one.here.core == *core);
                now.found.retain(|one| !tried(&one.here.core));
                now.updates += 1;
                drop(now);
                app.show_newer_cores(ui);
                match failed {
                    Some(why) => app.say(ui, &why, true),
                    None if done.is_empty() => {}
                    None => app.say(ui, &format!("Updated what plays your games for: {}", consoles(&done)), false),
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::with_family;
    use crumpet_fetch::parental::Family;

    #[test]
    fn a_newer_core_is_said_as_it_opens_until_update_is_pressed() {
        let (ui, app) = with_family("library", &Family::default());
        let store = ui.global::<Store>();
        assert_eq!(store.get_newer_cores(), "Super Nintendo", "as it opens");
        // (The made-up one is no file: it is not Crumpet's to update any more, and nothing is
        // said to have been.)
        store.set_notice("".into());
        store.invoke_update_cores();
        assert!(store.get_newer_cores().is_empty() && !store.get_cores_coming());
        assert_eq!(store.get_notice(), "");
        app.installs.renewing_cores.store(true, SeqCst);
        assert!(app.stays_open(&ui), "the window is not closed over it");
        app.installs.renewing_cores.store(false, SeqCst);
    }

    #[test]
    fn where_it_does_not_come_the_old_one_stays_and_it_can_be_tried_again() {
        let (ui, app) = with_family("library", &Family::default());
        let store = ui.global::<Store>();
        // One that a Crumpet app fetched. (0x414fa339 is the CRC-32 of the text that is in it.)
        let mut one = crate::demo::newer_cores().remove(0);
        one.here.core.into = app.files.library.with_file_name("cores");
        std::fs::create_dir_all(&one.here.core.into).unwrap();
        std::fs::write(one.here.core.path(), "The quick brown fox jumps over the lazy dog").unwrap();
        let known = serde_json::json!({ "cores": { one.here.core.path().to_string_lossy(): [0x414f_a339u32] } });
        std::fs::write(app.files.library.with_file_name("demo-fetched-cores.json"), known.to_string()).unwrap();
        app.newer_cores.lock().unwrap().found = vec![one.clone()];
        // (The demonstration has no such server.)
        store.invoke_update_cores();
        assert!(store.get_notice_bad() && !store.get_notice().is_empty());
        assert!(store.get_newer_cores() == "Super Nintendo" && !store.get_cores_coming());
        assert!(one.here.core.path().is_file());
    }
}
