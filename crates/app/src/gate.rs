//! Questions that stand in front of an action, as in Crumpet Market: whether the person is
//! an adult, and the PIN. What was chosen, and the PIN, are one for every Crumpet app
//! (`crumpet_fetch::parental`); it is set in Crumpet Market, and asked for here too.

use crate::{i18n, App, AppWindow, GateStep, Store};
use crumpet_fetch::games::Game;
use crumpet_fetch::model::AppSummary;
use crumpet_fetch::parental::{Family, Gate, Misses};
use slint::ComponentHandle;
use std::collections::VecDeque;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// What waits for the answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Guarded {
    Open(String),
    Play(String),
    Install(String),
    Uninstall(String),
    /// What plays this game, one of the person's own, goes in, and then it starts.
    Core(String),
    /// Something a game needs, which waits in `installing.rs`; and the licences of an install.
    Bring,
    Accept,
    /// A new source of apps goes in with something.
    Source,
    /// Something is where an add-on goes, and is moved away for it (`add_ons.rs`).
    Replace,
    /// Show the person's own games for adults in family mode.
    ShowAdults,
}

#[derive(Default)]
pub(crate) struct Gates {
    waiting: Mutex<Option<Guarded>>,
    /// Questions that came while another was on screen: each is asked once that is answered.
    later: Mutex<VecDeque<(GateStep, String, String, Guarded)>>,
    /// The digits entered so far.
    entry: Mutex<String>,
    misses: Mutex<Misses>,
    /// The PIN was given to open something for adults: it holds for the rest of this sitting.
    unlocked: AtomicBool,
    /// And to have the person's own of that kind shown in family mode.
    shown: AtomicBool,
}

/// How long the PIN is.
const DIGITS: usize = 4;

impl App {
    /// What was chosen, as last read.
    pub(crate) fn family(&self) -> Family {
        self.family.lock().unwrap().clone()
    }

    /// The person's own games for adults are shown in family mode, for the PIN was given.
    pub(crate) fn adults_shown(&self) -> bool {
        self.gates.shown.load(SeqCst)
    }

    /// The PIN given in this sitting holds in the app that takes over from `before`.
    pub(crate) fn unlocked_as(&self, before: &App) {
        self.gates.unlocked.store(before.gates.unlocked.load(SeqCst), SeqCst);
        self.gates.shown.store(before.gates.shown.load(SeqCst), SeqCst);
    }

    /// What stands before something for adults. The person's own games ask nobody's age:
    /// whoever bought them said so then.
    fn gate_for(&self, theirs: bool) -> Gate {
        let family = self.family();
        if family.family_mode {
            return if theirs && self.adults_shown() { Gate::Open } else { Gate::Blocked };
        }
        match family.to_open_adult(self.gates.unlocked.load(SeqCst)) {
            Gate::ConfirmAdult if theirs => Gate::Open,
            gate => gate,
        }
    }

    /// Is this one of a list's to be covered: no picture of it, nor what it says of itself?
    pub(crate) fn covers(&self, app: &AppSummary, theirs: bool) -> bool {
        app.adult && self.gate_for(theirs) != Gate::Open
    }

    /// The same of one of the person's own.
    pub(crate) fn covers_own(&self, game: &Game) -> bool {
        self.gate_for(true) != Gate::Open && self.is_for_adults(game)
    }

    /// May it go on with something for adults? If not, the question is on screen, or it is
    /// said why not.
    pub(crate) fn lets_through(self: &Arc<Self>, ui: &AppWindow, theirs: bool, waiting: Guarded) -> bool {
        match self.gate_for(theirs) {
            Gate::Open => return true,
            Gate::Blocked => self.say(ui, "This is not available while Family mode is on.", true),
            Gate::ConfirmAdult => self.ask(
                ui,
                GateStep::Adult,
                &i18n::tr("This is marked for adults"),
                &i18n::tr("Its pictures and description stay hidden until you say so. Are you 18 or over?"),
                waiting,
            ),
            Gate::Pin => self.ask(
                ui,
                GateStep::Pin,
                &i18n::tr("Enter the PIN"),
                &i18n::tr("This is meant for adults, and a PIN guards it on this device."),
                waiting,
            ),
        }
        false
    }

    /// Is the PIN to be given before each install?
    pub(crate) fn asks_before_installs(&self) -> bool {
        let family = self.family();
        family.pin_for_installs && family.has_pin()
    }

    pub(crate) fn ask_to_install(self: &Arc<Self>, ui: &AppWindow, id: &str, name: &str) {
        self.ask_pin(ui, &format!("Enter the PIN to install {name}"), Guarded::Install(id.to_string()));
    }

    /// The PIN for putting something on this device or taking it off.
    pub(crate) fn ask_pin(self: &Arc<Self>, ui: &AppWindow, title: &str, waiting: Guarded) {
        let why = i18n::tr("Installing and removing apps on this device needs the PIN.");
        self.ask(ui, GateStep::Pin, &i18n::tr(title), &why, waiting);
    }

    /// The PIN for a new source of apps, where an install brings one.
    pub(crate) fn ask_for_source(self: &Arc<Self>, ui: &AppWindow, name: &str) {
        let title = i18n::tr(&format!("Enter the PIN to install {name}"));
        let why = i18n::tr(&format!("{name} brings a new source of apps, which the PIN guards."));
        self.ask(ui, GateStep::Pin, &title, &why, Guarded::Source);
    }

    /// Licences an install accepts for the person, by name and address, to be read first.
    pub(crate) fn ask_to_agree(self: &Arc<Self>, ui: &AppWindow, licences: &str) {
        let title = i18n::tr("Licences installing it accepts for you");
        self.ask(ui, GateStep::Agree, &title, licences, Guarded::Accept);
    }

    /// An add-on would take the place of something that no Crumpet app put there.
    pub(crate) fn ask_to_replace(self: &Arc<Self>, ui: &AppWindow, there: &str, why: &str) {
        self.ask(ui, GateStep::Replace, &i18n::tr(&format!("Replace {there}?")), why, Guarded::Replace);
    }

    fn ask(&self, ui: &AppWindow, step: GateStep, title: &str, text: &str, waiting: Guarded) {
        if self.gates.waiting.lock().unwrap().is_some() {
            // (Play was pressed twice: it is one question.)
            let same = |one: &Guarded| matches!(one, Guarded::Core(_)) && *one == waiting;
            let asked = self.gates.waiting.lock().unwrap().as_ref().is_some_and(same);
            if asked || self.gates.later.lock().unwrap().iter().any(|(.., one)| same(one)) {
                return;
            }
            let later = (step, title.to_string(), text.to_string(), waiting);
            return self.gates.later.lock().unwrap().push_back(later);
        }
        *self.gates.waiting.lock().unwrap() = Some(waiting);
        self.gates.entry.lock().unwrap().clear();
        let store = ui.global::<Store>();
        store.set_gate_title(title.into());
        store.set_gate_text(text.into());
        store.set_gate_error(Default::default());
        store.set_gate_filled(0);
        // (What has the keyboard goes with the page.)
        ui.invoke_take_keyboard();
        store.set_gate(step);
    }

    fn close_gate(&self, ui: &AppWindow) -> Option<Guarded> {
        self.gates.entry.lock().unwrap().clear();
        ui.invoke_take_keyboard();
        ui.global::<Store>().set_gate(GateStep::None);
        self.gates.waiting.lock().unwrap().take()
    }

    /// A question that waited until there was none on screen.
    fn ask_next(&self, ui: &AppWindow) {
        let none = self.gates.waiting.lock().unwrap().is_none();
        let next = if none { self.gates.later.lock().unwrap().pop_front() } else { None };
        if let Some((step, title, text, waiting)) = next {
            self.ask(ui, step, &title, &text, waiting);
        }
    }

    /// The person stepped back from the question: nothing happens.
    pub(crate) fn gate_cancel(self: &Arc<Self>) {
        if let Some(ui) = self.ui.upgrade() {
            match self.close_gate(&ui) {
                Some(Guarded::Accept) => self.not_accepted(&ui),
                Some(Guarded::Bring) => self.not_brought(),
                Some(Guarded::Source) => self.source_answered(&ui, false),
                Some(Guarded::Replace) => self.not_replaced(),
                _ => {}
            }
            self.ask_next(&ui);
        }
    }

    /// The answer to whether they are an adult. A yes is remembered, for every Crumpet app.
    pub(crate) fn gate_answer(self: &Arc<Self>, yes: bool) {
        let Some(ui) = self.ui.upgrade() else { return };
        let waiting = self.close_gate(&ui);
        if waiting == Some(Guarded::Accept) {
            match yes {
                true => self.accepted(&ui),
                false => self.not_accepted(&ui),
            }
            return self.ask_next(&ui);
        }
        if waiting == Some(Guarded::Replace) {
            match yes {
                true => self.replace(&ui),
                false => self.not_replaced(),
            }
            return self.ask_next(&ui);
        }
        if !yes {
            return self.ask_next(&ui);
        }
        let kept = {
            let mut family = self.family.lock().unwrap();
            let mut was = family.clone();
            family.adult_confirmed = true;
            family.save_beside(&Family::file(&self.files.library), &mut was)
        };
        if kept.is_err() {
            eprintln!("crumpet-games: the answer could not be written down, and is asked for again next time");
        }
        self.carry_on(&ui, waiting);
    }

    /// A digit of the PIN; with the last one it is tried.
    pub(crate) fn gate_digit(self: &Arc<Self>, digit: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<Store>();
        let entry = {
            let mut entry = self.gates.entry.lock().unwrap();
            entry.extend(digit.chars().filter(char::is_ascii_digit).take(1));
            store.set_gate_filled(entry.len() as i32);
            if entry.len() < DIGITS {
                return;
            }
            std::mem::take(&mut *entry)
        };
        store.set_gate_filled(0);
        // After three wrong in a row, a wait before the next is taken.
        let now = Instant::now();
        let wait = self.gates.misses.lock().unwrap().wait(now);
        if let Some(seconds) = wait {
            let words = format!("Too many wrong tries. Try again in {seconds} seconds.");
            return store.set_gate_error(i18n::tr(&words).into());
        }
        let right = self.family().is_the_pin(&entry);
        self.gates.misses.lock().unwrap().entered(right, now);
        if !right {
            return store.set_gate_error(i18n::tr("That is not the PIN. Try again.").into());
        }
        let waiting = self.close_gate(&ui);
        self.carry_on(&ui, waiting);
    }

    pub(crate) fn gate_clear(&self) {
        self.gates.entry.lock().unwrap().clear();
        if let Some(ui) = self.ui.upgrade() {
            ui.global::<Store>().set_gate_filled(0);
        }
    }

    /// Do what was waiting. Given to open something for adults, the PIN holds for this
    /// sitting; given for an install, for that one alone.
    fn carry_on(self: &Arc<Self>, ui: &AppWindow, waiting: Option<Guarded>) {
        if matches!(waiting, Some(Guarded::Open(_) | Guarded::Play(_))) {
            self.gates.unlocked.store(true, SeqCst);
            self.show_games(ui);
            self.show_found_again(ui);
        }
        match waiting {
            Some(Guarded::Open(id)) => self.open(&id),
            Some(Guarded::Play(id)) => self.play(&id),
            Some(Guarded::Install(id)) => self.install_now(&id),
            Some(Guarded::Uninstall(id)) => self.uninstall_now(&id),
            Some(Guarded::Core(id)) => self.play_with_core(ui, &id),
            Some(Guarded::Bring) => self.bring_now(ui),
            Some(Guarded::Accept) => self.accepted(ui),
            Some(Guarded::Source) => self.source_answered(ui, true),
            Some(Guarded::Replace) => self.replace(ui),
            Some(Guarded::ShowAdults) => {
                self.gates.shown.store(true, SeqCst);
                self.show_family(ui);
                self.look();
            }
            None => {}
        }
        self.ask_next(ui);
    }

    /// In family mode: show the person's own games for adults, once the PIN was given, or
    /// leave them out again.
    pub(crate) fn show_adults(self: &Arc<Self>, show: bool) {
        let Some(ui) = self.ui.upgrade() else { return };
        if show {
            let text = i18n::tr("Until Crumpet Games is closed, your library then has your games for adults too.");
            return self.ask(&ui, GateStep::Pin, &i18n::tr("Enter the PIN"), &text, Guarded::ShowAdults);
        }
        self.gates.shown.store(false, SeqCst);
        self.show_family(&ui);
        self.look();
    }

    /// Family mode or the PIN was changed in another Crumpet app: a PIN given before was the
    /// one before.
    pub(crate) fn lock_again(&self) {
        self.gates.unlocked.store(false, SeqCst);
        self.gates.shown.store(false, SeqCst);
    }
}
