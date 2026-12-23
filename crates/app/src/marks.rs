//! What the person says of their games: which they want to play, are playing, have finished
//! or gave up on, and which are not to be shown. And, from that and a few more choices, a
//! game picked for them to play.
//!
//! Kept with the settings of Crumpet Games, not in the library it shares with Crumpet
//! Market: a Market that knows nothing of these would drop them as it writes that file.

use crate::shelf::{has, ids};
use crate::{i18n, App, AppWindow, Choice, GameCard, Layout, Store};
use crumpet_fetch::games::{self, Game, Order, Wanted, Who};
use crumpet_fetch::model::AppId;
use serde::{Deserialize, Serialize};
use slint::{ComponentHandle, ModelRc, VecModel};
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

/// What the library's last chip shows: the games that are shown nowhere else.
const HIDDEN: i32 = Mark::ALL.len() as i32 + 1;

/// What the person said of each game, by the id of one of its copies.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Said {
    pub marks: BTreeMap<String, Mark>,
    pub hidden: BTreeSet<String>,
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

    /// Is it among what the library's chips ask for? Hidden games only where they are.
    pub fn fits(&self, game: &Game, chip: i32) -> bool {
        match (self.hides(game), chip) {
            (hidden, HIDDEN) => hidden,
            (true, _) => false,
            (_, 0) => true,
            (_, chip) => self.mark(game) == Mark::from(chip),
        }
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
    pub(crate) fn show_mark_chips(&self, ui: &AppWindow, all: &[Game], said: &Said) -> i32 {
        let names = Mark::ALL.iter().map(|mark| mark.name()).chain(["Hidden"]); // (one word)
        let mut chosen = self.marked.lock().unwrap();
        if *chosen != 0 && !all.iter().any(|game| said.fits(game, *chosen)) {
            *chosen = 0;
        }
        let chips: Vec<Choice> = names
            .zip(1..)
            .filter(|(_, at)| all.iter().any(|game| said.fits(game, *at)))
            .map(|(name, at)| Choice { name: i18n::tr(name).into(), at, on: at == *chosen })
            .collect();
        ui.global::<Store>().set_marks(ModelRc::new(VecModel::from(chips)));
        *chosen
    }

    /// Show only the games with this mark, or the hidden ones; with 0, all.
    pub(crate) fn show_mark(self: &Arc<Self>, chip: i32) {
        *self.marked.lock().unwrap() = chip;
        self.narrow(|_, _| {});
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
        store.set_pick_by(ModelRc::new(VecModel::from(chips)));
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
