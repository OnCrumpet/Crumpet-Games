//! What the TV layout needs that a desk does not: the page made as large as the screen
//! wants it, the game the remote is on shown large, and a keyboard on screen. And, for
//! every layout, getting about with arrows alone.

use crate::settings::LAYOUTS;
use crate::{i18n, App, AppWindow, KeyCap, KeyRow, Layout, Reach, Store};
use crumpet_fetch::platform::FormFactor;
use crumpet_kit::around::{self, Place, Told, Way};
use crumpet_kit::osk::{self, Kind};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;
use std::time::Duration;

/// How high the TV layout is drawn, whatever the screen: Android TV's own measure, at
/// which words as large as on a desk can be read from a sofa.
const HIGH: f32 = 540.0;

/// How long the remote rests on a game before its wide picture is asked for: gone past
/// quickly, a hundred would be.
const REST: Duration = Duration::from_millis(250);

/// More controls than any page has.
const STOPS: usize = 400;

/// The keyboard on screen, and what it types for.
#[derive(Debug, Default)]
pub(crate) struct Typing {
    keys: osk::Model,
    text: String,
    what: For,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum For {
    /// The library's search.
    #[default]
    Library,
    /// The store's.
    Store,
    /// The name of a list, for the game whose page is open.
    List,
}

/// Where the control is that the keyboard came to last.
fn told(ui: &AppWindow) -> Told {
    let reach = ui.global::<Reach>();
    Told {
        tick: reach.get_tick(),
        place: Place { x: reach.get_x(), y: reach.get_y(), width: reach.get_width(), height: reach.get_height() },
        field: Place {
            x: reach.get_field_x(),
            y: reach.get_field_y(),
            width: reach.get_field_width(),
            height: reach.get_field_height(),
        },
    }
}

/// Whether anything has the keyboard: Slint does not say, so it is given a key that no
/// keyboard has, which the window keeps from whatever does.
fn heard(ui: &AppWindow) -> bool {
    ui.global::<Store>().set_heard(false);
    ui.window().dispatch_event(WindowEvent::KeyPressed { text: "\u{f8ff}".into() });
    ui.global::<Store>().get_heard()
}

/// Take the keyboard to the control nearest to `was`: once round all of them, as Tab goes,
/// and on to that one.
fn come_near(ui: &AppWindow, was: Place) {
    let next = || {
        let before = told(ui).tick;
        let text: slint::SharedString = Key::Tab.into();
        ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        ui.window().dispatch_event(WindowEvent::KeyReleased { text });
        let now = told(ui);
        if now.tick == before {
            now.field
        } else {
            now.place
        }
    };
    let far = |place: &Place| (place.x - was.x).abs() + (place.y - was.y).abs();
    let mut places = vec![next()];
    while places.len() < STOPS {
        let place = next();
        if place == places[0] {
            break;
        }
        places.push(place);
    }
    let nearest = (0..places.len()).min_by(|a, b| far(&places[*a]).total_cmp(&far(&places[*b])));
    (0..nearest.unwrap_or(0)).for_each(|_| {
        next();
    });
}

/// Where nothing has the keyboard, the window takes it; and the control nearest to where it
/// was, for whoever gets about with keys.
fn find_keyboard(ui: &AppWindow) {
    let store = ui.global::<Store>();
    if store.get_going_round() || heard(ui) {
        return;
    }
    let was = told(ui).place;
    ui.invoke_take_keyboard();
    if store.get_by_keys() && !store.get_typing() {
        store.set_going_round(true);
        ui.global::<Reach>().set_going_round(true);
        come_near(ui, was);
        store.set_going_round(false);
        ui.global::<Reach>().set_going_round(false);
    }
}

impl App {
    pub(crate) fn move_to(&self, way: i32, fresh: bool) {
        if let (Some(ui), Some(way)) = (self.ui.upgrade(), Way::from(way)) {
            ui.global::<Store>().set_going_round(true);
            ui.global::<Reach>().set_going_round(true);
            // (Found by then; and the page goes to where it is.)
            // (On a TV the pages are named along the top, not at the side: an arrow stays in
            // its row.)
            let out_of_row = ui.global::<Store>().get_layout() != Layout::Tv;
            around::step(&ui, way, fresh, out_of_row, told, |ui| {
                ui.global::<Store>().set_going_round(false);
                ui.global::<Reach>().set_going_round(false);
                ui.global::<Store>().invoke_waited();
            });
        }
    }

    /// What was pressed may be gone with what it did (a chip, a line, a button in place of
    /// another), and the keyboard with it: Slint then gives keys to nothing at all, and a
    /// remote is dead. Looked at once whatever is going on is done with.
    pub(crate) fn mind_keyboard(self: &Arc<Self>) {
        if !self.minding.swap(true, SeqCst) {
            let app = self.clone();
            slint::Timer::single_shot(Duration::ZERO, move || {
                app.minding.store(false, SeqCst);
                if let Some(ui) = app.ui.upgrade() {
                    find_keyboard(&ui);
                }
            });
        }
    }

    /// Keep a key for after the arrow at hand: a slow device may take longer over one than
    /// a thumb does over the next. Of an arrow held down only the presses it keeps up with.
    pub(crate) fn wait(&self, key: slint::SharedString, repeats: bool) {
        if !repeats {
            self.waiting.lock().unwrap().push_back(key);
        }
    }

    /// Press what was kept, in turn, until one of them is an arrow to follow again.
    pub(crate) fn waited(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        while !ui.global::<Store>().get_going_round() {
            let Some(text) = self.waiting.lock().unwrap().pop_front() else { return };
            ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            ui.window().dispatch_event(WindowEvent::KeyReleased { text });
        }
    }

    /// The layout asked for as it was started, else the one chosen, else the device's.
    pub(crate) fn layout(&self) -> Layout {
        let asked = self.asked_layout.as_deref().filter(|asked| !asked.is_empty());
        let chosen = self.settings.lock().unwrap().layout.clone();
        match asked.unwrap_or(&chosen) {
            "tv" => Layout::Tv,
            "desk" => Layout::Desk,
            _ if self.platform.form_factor == FormFactor::Tv => Layout::Tv,
            _ => Layout::Desk,
        }
    }

    pub(crate) fn lay_out(self: &Arc<Self>, layout: i32) {
        let (Some(ui), Some(layout)) = (self.ui.upgrade(), LAYOUTS.get(layout as usize)) else { return };
        self.change(&ui, |settings| settings.layout = layout.to_string());
        self.show_layout(&ui);
    }

    pub(crate) fn show_layout(self: &Arc<Self>, ui: &AppWindow) {
        let store = ui.global::<Store>();
        let layout = self.layout();
        store.set_by_keys(layout == Layout::Tv);
        store.set_layout(layout);
        // (Which has sounds of its own accord, and which not.)
        let settings = self.settings.lock().unwrap().clone();
        self.show_sounds(ui, &settings);
        self.show_look(ui);
        self.fit(ui);
        if layout == Layout::Tv {
            self.peek_first(ui);
        }
    }

    /// Draw the TV layout as large as the window is high. The desk's is as large as the
    /// system says.
    pub(crate) fn fit(&self, ui: &AppWindow) {
        let window = ui.window();
        let (size, now) = (window.size(), window.scale_factor());
        let wanted = match self.layout() {
            Layout::Tv if size.height > 0 => {
                // (Kept for when the desk's layout is back.)
                self.own_scale.lock().unwrap().get_or_insert(now);
                size.height as f32 / HIGH
            }
            _ => self.own_scale.lock().unwrap().take().unwrap_or(now),
        };
        if (wanted - now).abs() > 0.01 {
            window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: wanted });
            window.dispatch_event(WindowEvent::Resized { size: size.to_logical(wanted) });
            // (The pages are made again: Slint goes on drawing some words as large as they
            // were.)
            ui.global::<Store>().set_fitted(false);
            let weak = ui.as_weak();
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(ui) = weak.upgrade() {
                    ui.global::<Store>().set_fitted(true);
                }
            });
        }
    }

    /// The game shown large before the remote is on any: the one played last.
    pub(crate) fn peek_first(self: &Arc<Self>, ui: &AppWindow) {
        use slint::Model;
        let store = ui.global::<Store>();
        if store.get_game().id.is_empty() {
            let first = match store.get_has_last() {
                true => Some(store.get_last()),
                false => store.get_ready().row_data(0),
            };
            if let Some(first) = first {
                self.peek(&first.id);
            }
        }
    }

    pub(crate) fn peek(self: &Arc<Self>, id: &str) {
        let Some(ui) = self.ui.upgrade().filter(|ui| ui.global::<Store>().get_layout() == Layout::Tv) else { return };
        let store = ui.global::<Store>();
        let Some(game) = self.game(id).filter(|_| store.get_game().id != id) else { return };
        store.set_game_has_wide(false);
        self.show_game(&ui, &game);
        self.forget_told(&ui);
        let this = self.peeks.fetch_add(1, SeqCst) + 1;
        let app = self.clone();
        slint::Timer::single_shot(REST, move || {
            if app.peeks.load(SeqCst) == this {
                app.show_wide(&game.first().id.to_string(), crate::shelf::ids(&game));
            }
        });
    }

    pub(crate) fn set_gamepad(self: &Arc<Self>, on: bool) {
        if let Some(ui) = self.ui.upgrade() {
            self.change(&ui, |settings| settings.ignore_gamepad = !on);
        }
    }

    // ---- the keyboard on screen ----

    pub(crate) fn type_for(&self, what: For) {
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<Store>();
        let text = match what {
            For::Library => store.get_words(),
            For::Store => store.get_query(),
            For::List => Default::default(),
        };
        *self.typing.lock().unwrap() = Typing { keys: osk::Model::default(), text: text.to_string(), what };
        store.set_typing_list(what == For::List);
        // (Back is to where it was asked for, not to a game that was open before.)
        store.set_back_on_shelf(false);
        self.show_keys(&ui);
        store.set_typing(true);
    }

    fn show_keys(&self, ui: &AppWindow) {
        let typing = self.typing.lock().unwrap();
        let store = ui.global::<Store>();
        let cap = |key: &osk::Key| KeyCap {
            label: match key.kind {
                Kind::Char => key.label.clone().into(),
                // (Capitals are asked for with capitals, and back with small ones.)
                Kind::Shift if typing.keys.face == osk::Face::Upper => "abc".into(), // (not shown)
                Kind::Shift => "ABC".into(),                                         // (not shown)
                Kind::Submit if typing.what == For::List => i18n::tr("Add").into(),
                _ => i18n::tr(&key.label).into(),
            },
            span: key.span as i32,
            finishes: key.kind == Kind::Submit,
        };
        let rows = typing.keys.rows();
        let rows = rows.iter().map(|row| KeyRow { caps: ModelRc::new(VecModel::from_iter(row.iter().map(cap))) });
        store.set_keys(ModelRc::new(VecModel::from_iter(rows)));
        self.show_key(ui, &typing);
    }

    fn show_key(&self, ui: &AppWindow, typing: &Typing) {
        let store = ui.global::<Store>();
        store.set_typed(typing.text.as_str().into());
        store.set_key_line(typing.keys.row as i32);
        store.set_key_at(typing.keys.index as i32);
    }

    pub(crate) fn key_move(&self, way: i32) {
        let (Some(ui), Some(dir)) = (self.ui.upgrade(), osk::Dir::from(way)) else { return };
        let mut typing = self.typing.lock().unwrap();
        typing.keys.step(dir);
        self.show_key(&ui, &typing);
    }

    pub(crate) fn key_press(self: &Arc<Self>, line: i32, at: i32) {
        let Some(ui) = self.ui.upgrade() else { return };
        let kind = {
            let mut typing = self.typing.lock().unwrap();
            let there = typing.keys.rows().get(line as usize).is_some_and(|row| (at as usize) < row.len());
            if !there {
                return;
            }
            (typing.keys.row, typing.keys.index) = (line as usize, at as usize);
            let key = typing.keys.key();
            match key.kind {
                Kind::Char => typing.text.push_str(&key.label),
                Kind::Space => typing.text.push(' '),
                Kind::Delete => {
                    typing.text.pop();
                }
                _ => {}
            }
            typing.keys.switch_face();
            self.show_key(&ui, &typing);
            key.kind
        };
        match kind {
            Kind::Submit => self.typed(&ui),
            Kind::Shift | Kind::Symbols | Kind::Letters => self.show_keys(&ui),
            _ => {}
        }
    }

    /// From a real keyboard: more, or for nothing the last letter away.
    pub(crate) fn key_type(&self, text: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        let mut typing = self.typing.lock().unwrap();
        match text {
            "" => {
                typing.text.pop();
            }
            // (Keys that write nothing come as signs of their own.)
            text if text.chars().all(|c| !c.is_control() && !('\u{E000}'..='\u{F8FF}').contains(&c)) => {
                typing.text.push_str(text)
            }
            _ => {}
        }
        self.show_key(&ui, &typing);
    }

    fn typed(self: &Arc<Self>, ui: &AppWindow) {
        let (text, what) = {
            let typing = self.typing.lock().unwrap();
            (typing.text.trim().to_string(), typing.what)
        };
        let store = ui.global::<Store>();
        // To what was found, where there is any.
        if what != For::List {
            store.set_back_on_shelf(what == For::Library);
        }
        store.set_typing(false);
        match what {
            For::Library => {
                store.set_words(text.as_str().into());
                self.narrow(|wanted, _| wanted.words = text);
            }
            For::Store => {
                store.set_query(text.as_str().into());
                self.find(&text);
            }
            For::List => {
                store.set_new_list(text.as_str().into());
                self.add_to_list(&text)
            }
        }
    }
}
