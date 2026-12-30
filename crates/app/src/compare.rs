//! A game at each store that has it, side by side, for whoever wants to choose where to get
//! it. Which rows there are and what stands in them is the same in every Crumpet app, and in
//! Crumpet Fetch (`crumpet_fetch::compare`). Here the stores are asked, and it is shown.

use crate::{i18n, App, AppWindow, CompareCell, CompareRow, Store, Tone};
use crumpet_fetch::compare::{self, Answer, Cell, Reads, Side};
use crumpet_fetch::library::now_unix;
use crumpet_fetch::model::{AppDetails, AppSummary};
use crumpet_fetch::safety::Fact;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;

/// One store's copy of the game, and what the store said of it: `None` where it is not known
/// yet, and nothing inside where it could not be asked.
type Asked = (AppSummary, Option<Option<(AppDetails, Vec<Fact>)>>);

/// One cell, in the person's language.
fn shown(cell: Cell) -> CompareCell {
    let said = |text: &str| -> SharedString {
        if text.is_empty() {
            text.into()
        } else {
            i18n::tr(text).into()
        }
    };
    CompareCell {
        text: if cell.name { cell.text.as_str().into() } else { said(&cell.text) },
        note: said(&cell.note),
        was: cell.was.as_str().into(),
        off: cell.off.as_str().into(),
        tone: match cell.reads {
            Reads::Plain => Tone::Plain,
            Reads::Better => Tone::Good,
            Reads::Mind => Tone::Poor,
        },
        asking: cell.asking,
    }
}

impl App {
    /// The stores that have the game whose page is open, as far as this device goes.
    fn sold_at(&self) -> Vec<AppSummary> {
        let told = self.told.lock().unwrap();
        let stores = crate::stores(self.platform.os);
        let copies = told.game.iter().chain(&told.elsewhere);
        copies.filter(|copy| stores.contains(&copy.id.source)).cloned().collect()
    }

    /// Whether there is anything to compare, said as the page opens. Another game's
    /// comparison is gone then.
    pub(crate) fn offer_to_compare(&self, ui: &AppWindow) {
        let store = ui.global::<Store>();
        let sold = self.sold_at();
        let names: Vec<SharedString> = sold.iter().map(|copy| crate::choose::at(copy).into()).collect();
        store.set_compare_stores(ModelRc::new(VecModel::from(names)));
        store.set_compare_rows(Default::default());
        store.set_compare_same(Default::default());
        store.set_compare_open(false);
    }

    /// Open it, or put it away. The stores are asked when it is opened, not before.
    pub(crate) fn compare(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<Store>();
        let open = !store.get_compare_open();
        store.set_compare_open(open);
        // (One that did not answer is asked again.)
        if !open || (slint::Model::row_count(&store.get_compare_rows()) > 0 && !store.get_compare_silent()) {
            return;
        }
        let sold = self.sold_at();
        self.show_compared(&ui, &sold.iter().map(|copy| (copy.clone(), None)).collect::<Vec<Asked>>());
        let this = self.asked.load(SeqCst);
        self.job(
            move |app| {
                std::thread::scope(|scope| {
                    let ask = |copy: AppSummary| {
                        let said = match app.demo {
                            true => Some((crate::demo::details(&copy), Vec::new())),
                            false => {
                                app.catalog.details(&copy.id).ok().map(|page| (page, app.catalog.safety(&copy.id)))
                            }
                        };
                        (copy, Some(said))
                    };
                    let asked: Vec<_> = sold.into_iter().map(|copy| scope.spawn(move || ask(copy))).collect();
                    asked.into_iter().filter_map(|asked| asked.join().ok()).collect::<Vec<Asked>>()
                })
            },
            move |app, ui, asked| {
                // (Another game's page may be open by now.)
                if app.asked.load(SeqCst) == this {
                    app.show_compared(ui, &asked);
                }
            },
        );
    }

    fn show_compared(&self, ui: &AppWindow, asked: &[Asked]) {
        let system = i18n::tr(self.platform.friendly());
        let sides: Vec<Side> = asked
            .iter()
            .map(|(copy, said)| {
                let answer = match said {
                    None => Answer::Waiting,
                    Some(None) => Answer::Silent,
                    Some(Some((page, facts))) => Answer::Has(page, facts),
                };
                let mut side = Side::new(copy.clone(), answer);
                side.price.text = compare::price_said(Some(copy.id.source), &crate::find::price(copy), true);
                if let Some(discount) = &copy.discount {
                    (side.price.was, side.price.off) = (discount.was.clone(), crate::find::off(discount));
                }
                if self.asks(crumpet_fetch::switches::ANTICHEAT) {
                    side.blocked = crumpet_fetch::anticheat::of(&copy.id, &copy.name, &self.platform);
                }
                side.rating = crate::find::rating(copy);
                side
            })
            .collect();
        let mut rows = compare::rows(&sides, "By Crumpet Market", &system, now_unix());
        // (Else the dashes under a store that did not answer would say that it lacks the thing.)
        for price in rows.iter_mut().filter(|row| row.price) {
            for (cell, _) in price.cells.iter_mut().zip(asked).filter(|(_, (_, said))| matches!(said, Some(None))) {
                cell.note = "It did not answer.".to_string();
            }
        }
        let (rows, same) = compare::worth_showing(rows, asked.iter().any(|(_, said)| said.is_none()));
        let rows: Vec<CompareRow> = rows
            .into_iter()
            .map(|row| CompareRow {
                name: i18n::tr(row.name).into(),
                price: row.price,
                cells: ModelRc::new(VecModel::from(row.cells.into_iter().map(shown).collect::<Vec<_>>())),
            })
            .collect();
        let same: Vec<String> =
            same.into_iter().map(|(name, cell)| format!("{}: {}", i18n::tr(name), shown(cell).text)).collect(); // (not shown)
        let store = ui.global::<Store>();
        store.set_compare_silent(asked.iter().any(|(_, said)| matches!(said, Some(None))));
        store.set_compare_rows(ModelRc::new(VecModel::from(rows)));
        store.set_compare_same(same.join("  ·  ").into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crumpet_fetch::parental::Family;
    use slint::Model;

    /// A store that did not answer is said not to have, and is asked again the next time.
    #[test]
    fn a_store_that_did_not_answer_is_said_not_to_have() {
        let (ui, app) = crate::tests::with_family("store", &Family::default());
        let store = ui.global::<Store>();
        let copy = |id: &str| AppSummary::new(crumpet_fetch::model::AppId::parse(id).unwrap(), "Moss");
        app.show_compared(&ui, &[(copy("steam:9000027"), Some(None)), (copy("gog:8000027"), None)]);
        let price = store.get_compare_rows().iter().find(|row| row.price).unwrap();
        let notes: Vec<String> = price.cells.iter().map(|cell| cell.note.into()).collect();
        assert_eq!(notes, ["It did not answer.", ""]);
        assert!(store.get_compare_silent());
        // Not one of them did, and no price is known: that is said all the same.
        app.show_compared(&ui, &[(copy("steam:9000027"), Some(None)), (copy("gog:8000027"), Some(None))]);
        let price = store.get_compare_rows().iter().find(|row| row.price).expect("the row it is said in");
        assert!(price.cells.iter().all(|cell| cell.note == "It did not answer."));
        app.show_compared(&ui, &[(copy("steam:9000027"), None), (copy("gog:8000027"), None)]);
        assert!(!store.get_compare_silent());
    }
}
