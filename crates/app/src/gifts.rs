//! Games that usually cost money and are given away for a while: a banner at the top of the
//! store page. Which they are is Crumpet Fetch's to know (`Catalog::giveaways`), and how the
//! banner looks Crumpet Kit's.

use crate::{App, AppWindow, Store, StoreRow};
use crumpet_fetch::giveaways::{next_look, Giveaway as Given, Left};
use crumpet_fetch::library::now_unix;
use crumpet_kit::ui::Giveaway;
use slint::{Color, ComponentHandle};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;
use std::time::Duration;

/// More than the stores ever give away at once.
const MOST: usize = 24;
/// Where nothing came: the device may have been offline. (What a store did answer is kept for
/// an hour, so this asks no store twice.)
const SOONER: u64 = 5 * 60;

impl App {
    /// Ask the stores what they give away right now.
    pub(crate) fn load_gifts(self: &Arc<Self>) {
        let turn = self.gift_turn.fetch_add(1, SeqCst) + 1;
        self.job(
            |app| match app.demo {
                true => crate::demo::gifts(now_unix()),
                false => app.catalog.giveaways(MOST),
            },
            move |app, ui, given| {
                if app.gift_turn.load(SeqCst) == turn {
                    app.given_are(ui, given);
                    app.gifts_again(turn);
                }
            },
        );
    }

    /// (Nothing at all is what comes offline: those that last still are kept then.)
    pub(crate) fn given_are(self: &Arc<Self>, ui: &AppWindow, given: Vec<Given>) {
        self.gifts_missed.store(given.is_empty(), SeqCst);
        if !given.is_empty() {
            *self.gifts.lock().unwrap() = given;
        }
        self.show_gifts(ui);
    }

    /// And again before what the banner says is no longer so.
    fn gifts_again(self: &Arc<Self>, turn: usize) {
        if self.demo || self.inline {
            return;
        }
        let given = self.gifts.lock().unwrap();
        let wait = match self.gifts_missed.load(SeqCst) {
            true => SOONER,
            false => next_look(now_unix(), given.iter().filter_map(|one| one.until)),
        };
        drop(given);
        let app = Arc::downgrade(self);
        slint::Timer::single_shot(Duration::from_secs(wait), move || {
            let app = app.upgrade().filter(|app| !app.over.load(SeqCst));
            if let Some(app) = app.filter(|app| app.gift_turn.load(SeqCst) == turn) {
                // (A store may have been switched off meanwhile: then all of it begins anew.)
                if !app.look_at_family("") {
                    app.load_gifts();
                }
            }
        });
    }

    /// What is given away still and is not the person's already. (Nothing for adults: a
    /// banner has no cover for it.)
    fn gifts_left(&self) -> Vec<Given> {
        let now = now_unix();
        let given = self.gifts.lock().unwrap().clone();
        let theirs = |one: &Given| {
            let ids = std::iter::once(one.app.id.clone()).chain(self.also_at(&one.app.id));
            ids.into_iter().any(|id| self.game(&id.to_string()).is_some())
        };
        given.into_iter().filter(|one| one.lasts(now) && !one.app.adult && !theirs(one)).collect()
    }

    pub(crate) fn show_gifts(self: &Arc<Self>, ui: &AppWindow) {
        let (store, now, given) = (ui.global::<Store>(), now_unix(), self.gifts_left());
        let banner: Vec<Giveaway> = given.iter().map(|one| gift(one, self.row(&one.app), now)).collect();
        store.set_gifts(crate::marks::renewed(store.get_gifts(), banner));
        let games = given.into_iter().map(|one| one.app).collect();
        store.set_gift_row(self.shelf("Free for a limited time", games, true)); // (not shown)
    }

    pub(crate) fn gift_picture_came(self: &Arc<Self>, ui: &AppWindow, address: &str) {
        let of_one = |one: &Given| one.app.icon_url.as_deref() == Some(address);
        let any = self.gifts.lock().unwrap().iter().any(of_one);
        if any {
            self.show_gifts(ui);
        }
    }
}

fn gift(one: &Given, row: StoreRow, now: u64) -> Giveaway {
    let (left_in, left) = match one.left(now) {
        Left::Unsaid => (0, 0),
        Left::Days(days) => (1, days as i32),
        Left::Hours(hours) => (2, hours as i32),
        Left::Soon => (3, 0),
    };
    let first = |word: &str| word.chars().find(|letter| letter.is_alphanumeric());
    Giveaway {
        id: row.id,
        line: row.summary,
        store: one.app.id.source.label().into(),
        hue: crate::shelf::hue(one.app.id.source),
        picture: row.picture,
        initials: row.name.split_whitespace().filter_map(first).take(2).collect::<String>().to_uppercase().into(),
        tint: Color::from_rgb_u8(0x4a, 0x5d, 0x8c),
        name: row.name,
        was: row.was,
        left_in,
        left,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crumpet_fetch::model::{AppId, AppSummary, SourceKind};

    #[test]
    fn a_gift_says_whose_it_is_and_how_long_it_lasts() {
        let given = |left: Option<u64>| {
            let app = AppSummary::new(AppId::new(SourceKind::Epic, "tide"), "the tidal Clock");
            let row = StoreRow { id: "epic:tide".into(), name: "the tidal Clock".into(), ..Default::default() };
            gift(&Given { app, until: left.map(|left| 1_000 + left) }, row, 1_000)
        };
        let one = given(Some(5 * 86_400));
        assert_eq!((one.left_in, one.left), (1, 5));
        assert_eq!((one.store.as_str(), one.initials.as_str(), one.id.as_str()), ("Epic Games", "TT", "epic:tide"));
        assert_eq!([Some(7_300), Some(60), None].map(|left| given(left).left_in), [2, 3, 0]);
    }
}
