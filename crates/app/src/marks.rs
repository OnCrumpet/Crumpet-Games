//! What the person says of their games: which they want to play, are playing, have finished
//! or gave up on, which are not to be shown, and which are on lists of their own. And, from that and a few more choices, a
//! game picked for them to play.
//!
//! Kept with the settings of Crumpet Games, not in the library it shares with Crumpet
//! Market: a Market that knows nothing of these would drop them as it writes that file.

use crate::shelf::{has, ids};
use crate::{i18n, App, AppWindow, Choice, GameCard, Layout, Store};
use crumpet_fetch::games::{self, Game, Order, Wanted, Who};
use crumpet_fetch::model::AppId;
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Mark {
    Want,
    Playing,
    Finished,
    Dropped,
}

impl Mark {
    /// In the order the pages have them, counted from 1; 0 is none.
    pub const ALL: [Mark; 4] = [Mark::Want, Mark::Playing, Mark::Finished, Mark::Dropped];

    pub fn name(self) -> &'static str {
        match self {
            Mark::Want => "Want to play",
            Mark::Playing => "Playing",
            Mark::Finished => "Finished",
            Mark::Dropped => "Dropped",
        }
    }

    pub fn number(mark: Option<Mark>) -> i32 {
        mark.and_then(|mark| Mark::ALL.iter().position(|other| *other == mark)).map_or(0, |at| at as i32 + 1)
    }

    pub fn from(number: i32) -> Option<Mark> {
        Mark::ALL.get(usize::try_from(number - 1).ok()?).copied()
    }
}

/// What one of the library's chips shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Chip {
    Mark(Mark),
    /// The games that are shown nowhere else.
    Hidden,
    /// One of the person's own lists.
    List(String),
}

/// How long the name of a list may be: it stands on a chip.
const LONGEST: usize = 40;

impl Chip {
    fn name(&self) -> String {
        match self {
            Chip::Mark(mark) => i18n::tr(mark.name()),
            Chip::Hidden => i18n::tr("Hidden"),
            Chip::List(list) => list.clone(),
        }
    }
}

/// What the person said of each game, by the id of one of its copies.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Said {
    #[serde(deserialize_with = "those_known")]
    pub marks: BTreeMap<String, Mark>,
    pub hidden: BTreeSet<String>,
    /// The person's own lists, by their names. One is there for as long as it has a game.
    pub lists: BTreeMap<String, BTreeSet<String>>,
}

/// A mark of a later version's that this one does not know is no mark here. (It is no
/// reason to take the whole file, with all the others in it, for damaged.)
fn those_known<'a, D: serde::Deserializer<'a>>(read: D) -> Result<BTreeMap<String, Mark>, D::Error> {
    let marks = BTreeMap::<String, serde_json::Value>::deserialize(read)?;
    Ok(marks.into_iter().filter_map(|(id, mark)| Some((id, serde_json::from_value(mark).ok()?))).collect())
}

impl Said {
    pub fn mark(&self, game: &Game) -> Option<Mark> {
        ids(game).iter().find_map(|id| self.marks.get(&id.to_string()).copied())
    }

    pub fn hides(&self, game: &Game) -> bool {
        ids(game).iter().any(|id| self.hidden.contains(&id.to_string()))
    }

    /// (All its copies let go first: it may have been marked by another one, before the
    /// same game was found at a second store.)
    fn set_mark(&mut self, game: &[AppId], mark: Option<Mark>) {
        for id in game {
            self.marks.remove(&id.to_string());
        }
        if let (Some(first), Some(mark)) = (game.first(), mark) {
            self.marks.insert(first.to_string(), mark);
        }
    }

    fn hide(&mut self, game: &[AppId], hide: bool) {
        for id in game {
            self.hidden.remove(&id.to_string());
        }
        if let (Some(first), true) = (game.first(), hide) {
            self.hidden.insert(first.to_string());
        }
    }

    pub fn on_list(&self, game: &[AppId], list: &str) -> bool {
        self.lists.get(list).is_some_and(|games| game.iter().any(|id| games.contains(&id.to_string())))
    }

    /// (A list whose last game is taken off stays until the page is left: it may have been
    /// a slip.)
    fn put_on_list(&mut self, game: &[AppId], list: &str, on: bool) {
        let games = self.lists.entry(list.to_string()).or_default();
        for id in game {
            games.remove(&id.to_string());
        }
        if let (Some(first), true) = (game.first(), on) {
            games.insert(first.to_string());
        }
    }

    /// A list by the name typed: one of this name already, in capitals or not, is that one.
    fn list_named(&self, typed: &str) -> Option<String> {
        let name: String = typed.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LONGEST).collect();
        let there = self.lists.keys().find(|list| list.to_lowercase() == name.to_lowercase());
        there.cloned().or(Some(name)).filter(|name| !name.is_empty())
    }

    /// Is it among what the library's chip asks for? Hidden games only where they are.
    pub fn fits(&self, game: &Game, chip: Option<&Chip>) -> bool {
        match (self.hides(game), chip) {
            (hidden, Some(Chip::Hidden)) => hidden,
            (true, _) => false,
            (_, None) => true,
            (_, Some(Chip::Mark(mark))) => self.mark(game) == Some(*mark),
            (_, Some(Chip::List(list))) => self.on_list(&ids(game), list),
        }
    }

    /// The library's chips, in their order. The number of one is its place, from 1.
    fn chips(&self) -> Vec<Chip> {
        let marks = Mark::ALL.into_iter().map(Chip::Mark).chain([Chip::Hidden]);
        marks.chain(self.lists.keys().cloned().map(Chip::List)).collect()
    }
}

/// What a game to play is picked by.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Picking {
    /// The person chose something: until then only installed games, where there are any.
    chosen: bool,
    installed: bool,
    who: Option<Who>,
    wanted: bool,
    unplayed: bool,
}

impl Picking {
    /// The choices in the page's order: what each is called, and whether it is on.
    fn choices(&self) -> [(&'static str, bool); 6] {
        [
            ("Installed", self.installed),
            ("One player", self.who == Some(Who::Alone)),
            ("Together", self.who == Some(Who::Together)),
            ("Same screen", self.who == Some(Who::SameScreen)),
            ("Want to play", self.wanted),
            ("Not played yet", self.unplayed),
        ]
    }

    fn turn(&mut self, at: i32) {
        self.chosen = true;
        let mut who = |who: Who| self.who = (self.who != Some(who)).then_some(who);
        match at {
            0 => self.installed = !self.installed,
            1 => who(Who::Alone),
            2 => who(Who::Together),
            3 => who(Who::SameScreen),
            4 => self.wanted = !self.wanted,
            5 => self.unplayed = !self.unplayed,
            _ => {}
        }
    }

    /// The games to pick from. What is finished, given up on or hidden is not among them.
    fn from<'a>(&self, all: &'a [Game], said: &Said) -> Vec<&'a Game> {
        let wanted = Wanted { installed: self.installed, players: self.who, ..Wanted::default() };
        games::shown(all, &wanted, Order::Recent)
            .into_iter()
            .filter(|game| !said.hides(game))
            .filter(|game| match said.mark(game) {
                Some(Mark::Finished | Mark::Dropped) => false,
                mark => !self.wanted || mark == Some(Mark::Want),
            })
            .filter(|game| !self.unplayed || (game.played() == 0 && game.last() == 0))
            .collect()
    }
}

/// The same chips (or lines) with what they show now. Not new ones in their place: the one the
/// keyboard is on would be gone, and the arrows would lead nowhere.
pub(crate) fn renewed<T: Clone + 'static>(shown: ModelRc<T>, now: Vec<T>) -> ModelRc<T> {
    let Some(chips) = shown.as_any().downcast_ref::<VecModel<T>>() else {
        return ModelRc::new(VecModel::from(now));
    };
    while chips.row_count() > now.len() {
        chips.remove(chips.row_count() - 1);
    }
    for (at, choice) in now.into_iter().enumerate() {
        if at < chips.row_count() {
            chips.set_row_data(at, choice);
        } else {
            chips.push(choice);
        }
    }
    shown
}

impl App {
    pub(crate) fn said(&self) -> Said {
        self.settings.lock().unwrap().said.clone()
    }

    /// Mark the game whose page is open, or take its mark off.
    pub(crate) fn set_mark(self: &Arc<Self>, number: i32) {
        self.say_of_game(|said, game| said.set_mark(game, Mark::from(number)));
    }

    pub(crate) fn hide(self: &Arc<Self>, hide: bool) {
        self.say_of_game(|said, game| said.hide(game, hide));
        if let (Some(ui), true) = (self.ui.upgrade(), hide) {
            self.say(&ui, "Hidden. The library shows it again under “Hidden”.", false);
        }
    }

    fn say_of_game(self: &Arc<Self>, change: impl FnOnce(&mut Said, &[AppId])) {
        let Some(ui) = self.ui.upgrade() else { return };
        let Some(game) = self.game(&ui.global::<Store>().get_game().id) else { return };
        self.change(&ui, |settings| change(&mut settings.said, &ids(&game)));
        self.show_games(&ui);
    }

    /// The library's chips for these: only for marks some game has, and the one that is
    /// chosen, with nothing left under it, is let go.
    pub(crate) fn show_mark_chips(&self, ui: &AppWindow, all: &[Game], said: &Said) -> Option<Chip> {
        let mut chosen = self.marked.lock().unwrap();
        if chosen.is_some() && !all.iter().any(|game| said.fits(game, chosen.as_ref())) {
            *chosen = None;
        }
        let chips: Vec<Choice> = (1..)
            .zip(said.chips())
            .filter(|(_, chip)| all.iter().any(|game| said.fits(game, Some(chip))))
            .map(|(at, chip)| Choice { at, on: Some(&chip) == chosen.as_ref(), name: chip.name().into() })
            .collect();
        let store = ui.global::<Store>();
        store.set_marks(renewed(store.get_marks(), chips));
        chosen.clone()
    }

    /// Show only the games with this mark, the hidden ones, or those on a list; with 0, all.
    pub(crate) fn show_mark(self: &Arc<Self>, chip: i32) {
        let chips = self.said().chips();
        *self.marked.lock().unwrap() = usize::try_from(chip - 1).ok().and_then(|at| chips.get(at).cloned());
        self.narrow(|_, _| {});
    }

    /// The person's lists, on the page of one of their games: which it is on.
    pub(crate) fn show_lists(&self, ui: &AppWindow, game: &Game, said: &Said) {
        let on = |list: &str| said.on_list(&ids(game), list);
        let lists: Vec<Choice> =
            (0..).zip(said.lists.keys()).map(|(at, list)| Choice { name: list.into(), at, on: on(list) }).collect();
        let store = ui.global::<Store>();
        store.set_game_lists(renewed(store.get_game_lists(), lists));
    }

    /// Put the game whose page is open on one of the lists, or take it off.
    pub(crate) fn turn_list(self: &Arc<Self>, at: i32) {
        self.say_of_game(|said, game| {
            if let Some(list) = said.lists.keys().nth(at.max(0) as usize).cloned() {
                said.put_on_list(game, &list, !said.on_list(game, &list));
            }
        });
    }

    /// Put it on a list of this name, new or not.
    pub(crate) fn add_to_list(self: &Arc<Self>, name: &str) {
        self.say_of_game(|said, game| {
            if let Some(list) = said.list_named(name) {
                said.put_on_list(game, &list, true);
            }
        });
    }

    /// Lists nothing is left on go once the page is.
    pub(crate) fn let_empty_lists_go(self: &Arc<Self>, ui: &AppWindow) {
        if self.said().lists.values().any(BTreeSet::is_empty) {
            self.change(ui, |settings| settings.said.lists.retain(|_, games| !games.is_empty()));
        }
    }

    /// The choices a game is picked by, and how many games fit them.
    pub(crate) fn show_picking(self: &Arc<Self>, ui: &AppWindow, all: &[Game], said: &Said) {
        let store = ui.global::<Store>();
        let picking = {
            let mut picking = self.picking.lock().unwrap();
            if !picking.chosen {
                picking.installed = all.iter().any(|game| game.installed() && !said.hides(game));
            }
            picking.clone()
        };
        let fit = picking.from(all, said);
        store.set_pick_from(fit.len() as i32);
        let chips: Vec<Choice> = (0..)
            .zip(picking.choices())
            .map(|(at, (name, on))| Choice { name: i18n::tr(name).into(), at, on })
            .collect();
        store.set_pick_by(renewed(store.get_pick_by(), chips));
        // What was picked may fit no more: it was finished, hidden, or is not of this kind.
        let picked = store.get_picked().id;
        match fit.iter().find(|game| has(game, &picked)) {
            Some(game) => store.set_picked(self.card(game, true)),
            None if store.get_has_picked() => {
                store.set_has_picked(false);
                store.set_picked(GameCard::default());
            }
            None => {}
        }
    }

    pub(crate) fn pick_by(self: &Arc<Self>, at: i32) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.picking.lock().unwrap().turn(at);
        let all = self.games.lock().unwrap().clone();
        self.show_picking(&ui, &all, &self.said());
        if ui.global::<Store>().get_picking() && !ui.global::<Store>().get_has_picked() {
            self.pick();
        }
    }

    /// One of the games that fit, not the one offered just before, nor the one played last,
    /// which is offered above.
    pub(crate) fn pick(self: &Arc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<Store>();
        store.set_picking(true);
        let all = self.games.lock().unwrap().clone();
        let picking = self.picking.lock().unwrap().clone();
        let fit = picking.from(&all, &self.said());
        let (before, last) = (store.get_picked().id, store.get_last().id);
        let others: Vec<&&Game> =
            fit.iter().filter(|game| !has(game, &before) && (!has(game, &last) || fit.len() < 3)).collect();
        // (The clock is chance enough for this.)
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.subsec_nanos());
        if let Some(game) = others.get((now / 1000) as usize % others.len().max(1)) {
            store.set_picked(self.card(game, true));
            store.set_has_picked(true);
        }
        if store.get_layout() == Layout::Tv && store.get_has_picked() {
            self.peek(&store.get_picked().id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crumpet_fetch::games::Copy;
    use crumpet_fetch::model::SourceKind;

    fn game(key: &str, installed: bool, played: u64) -> Game {
        let copy = Copy { installed, played, last: played, ..Copy::new(SourceKind::Steam, key.to_string(), key) };
        games::joined(vec![copy]).remove(0)
    }

    #[test]
    fn a_game_is_picked_from_what_fits_and_is_not_done_with() {
        let all = [game("1", true, 9), game("2", true, 0), game("3", true, 5), game("4", false, 0), game("5", true, 1)];
        let mut said = Said::default();
        said.set_mark(&ids(&all[2]), Some(Mark::Finished));
        said.set_mark(&ids(&all[3]), Some(Mark::Want));
        said.hide(&ids(&all[4]), true);
        let from = |picking: &Picking| -> Vec<String> {
            let mut names: Vec<String> = picking.from(&all, &said).iter().map(|game| game.name().to_string()).collect();
            names.sort();
            names
        };
        let mut picking = Picking { installed: true, ..Picking::default() };
        assert_eq!(from(&picking), ["1", "2"]);
        picking.turn(5);
        assert_eq!(from(&picking), ["2"], "not played yet");
        picking.turn(0);
        assert_eq!(from(&picking), ["2", "4"], "installed or not");
        picking.turn(4);
        assert_eq!(from(&picking), ["4"], "of what they want to play");
        picking.turn(1);
        picking.turn(2);
        assert_eq!(picking.who, Some(Who::Together), "one of these at a time");
        assert!(from(&picking).is_empty(), "nothing says who can play it");
    }

    #[test]
    fn a_list_is_one_whatever_capitals_its_name_is_typed_in() {
        let (steam, gog) = (AppId::new(SourceKind::Steam, "1"), AppId::new(SourceKind::Gog, "2"));
        let mut said = Said::default();
        assert_eq!(said.list_named("  "), None);
        let list = said.list_named(" With   the kids ").unwrap();
        assert_eq!(list, "With the kids");
        said.put_on_list(std::slice::from_ref(&gog), &list, true);
        assert_eq!(said.list_named("with THE kids").as_deref(), Some("With the kids"));
        // Taken off by whichever copy it is known by now.
        assert!(said.on_list(&[steam.clone(), gog.clone()], &list));
        said.put_on_list(&[steam, gog.clone()], &list, false);
        assert!(!said.on_list(&[gog], &list));
        assert_eq!(said.list_named(&"x".repeat(90)).map(|name| name.len()), Some(LONGEST));
    }

    #[test]
    fn a_mark_is_the_games_whichever_copy_it_was_given_to() {
        let (steam, gog) = (AppId::new(SourceKind::Steam, "1"), AppId::new(SourceKind::Gog, "2"));
        let mut said = Said::default();
        said.set_mark(std::slice::from_ref(&gog), Some(Mark::Want));
        said.set_mark(&[steam.clone(), gog.clone()], Some(Mark::Playing));
        assert_eq!(said.marks.len(), 1);
        said.set_mark(&[gog, steam], None);
        assert!(said.marks.is_empty());
        let kept = serde_json::to_string(&Mark::Want).unwrap();
        assert_eq!(kept, "\"want\"", "as the settings file has it");
    }
}
