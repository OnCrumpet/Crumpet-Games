//! Which of the person's own games are for adults. Family mode leaves those out of the
//! library until the PIN is given, and with a PIN they are asked for before they open.
//!
//! What an account owns comes as numbers and names, with no word on this; so the stores are
//! asked for it, only where it matters, and each game once.

use crate::App;
use crumpet_fetch::error::{Error, Result};
use crumpet_fetch::games::{Copy, Game};
use crumpet_fetch::http::{url_encode, Http};
use crumpet_fetch::library::{read, write_private};
use crumpet_fetch::model::{AppId, AppSummary, SourceKind};
use crumpet_fetch::source::steam::adult_only;
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::SeqCst;
use std::time::{Duration, Instant};

/// How many games Steam is asked about at a time: more make the address too long.
const AT_A_TIME: usize = 100;
/// After this many questions in a row that a store gave no answer to, its others wait for
/// another time.
const PATIENCE: usize = 3;
/// How many of those that are asked about one by one are shown and written down together.
const A_FEW: usize = 10;
/// How long a store that gave no answer is left alone.
const ASK_AGAIN: Duration = Duration::from_secs(10 * 60);

/// By a copy's id: whether it is for adults, as far as is known.
pub(crate) type Known = BTreeMap<String, bool>;

/// What Steam says of these, by their numbers; nothing where it gave no answer. (One it has
/// nothing to say of is not marked, like every game without a rating.)
fn from_steam(http: &dyn Http, ids: &[u64]) -> Option<Known> {
    #[derive(Deserialize)]
    struct Answer {
        response: Items,
    }
    #[derive(Deserialize)]
    struct Items {
        store_items: Vec<Item>,
    }
    #[derive(Deserialize, Default)]
    #[serde(default)]
    struct Item {
        appid: u64,
        content_descriptorids: Vec<u32>,
    }
    let wanted: Vec<String> = ids.iter().map(|id| format!("{{\"appid\":{id}}}")).collect();
    let input = format!(
        "{{\"ids\":[{}],\"context\":{{\"language\":\"english\",\"country_code\":\"US\"}},\"data_request\":{{\"include_ratings\":true}}}}",
        wanted.join(",")
    );
    let address = format!(
        "https://api.steampowered.com/IStoreBrowseService/GetItems/v1?input_json={}", // (not shown)
        url_encode(&input)
    );
    let answer: Answer = serde_json::from_str(&http.get(&address).ok()?).ok()?;
    let marked = |id: &u64| {
        let said = answer.response.store_items.iter().find(|item| item.appid == *id);
        said.is_some_and(|item| adult_only(&item.content_descriptorids))
    };
    Some(ids.iter().map(|id| (AppId::new(SourceKind::Steam, id.to_string()).to_string(), marked(id))).collect())
}

/// Can its store say? (Of the person's own files nobody can.)
fn can_be_asked(id: &AppId) -> bool {
    matches!(
        id.source,
        SourceKind::Steam | SourceKind::Gog | SourceKind::Epic | SourceKind::Amazon | SourceKind::Flathub
    )
}

/// Where there is nobody to ask (a game that another launcher was given by hand, a file of the
/// person's own), its name is all there is to go by.
fn says_so(copy: &Copy) -> bool {
    !can_be_asked(&copy.id) && crumpet_fetch::parental::speaks_of_adult_things([copy.name.as_str()])
}

/// What is known of the person's games.
#[derive(Default)]
pub(crate) struct Adults {
    known: Known,
    /// Asked about to the end, and their store gave no answer.
    unanswered: HashSet<String>,
    /// When that was.
    asked: Option<Instant>,
}

impl Adults {
    /// Is this left out for the children? One that may be for adults is held back until its
    /// store was asked: it would otherwise be there for a moment. (`sure`: there is nobody
    /// to ask. Where a store was asked and gave no answer, its game is shown, and stays.)
    fn leaves_out(&self, game: &Game, sure: bool) -> bool {
        game.copies.iter().any(|copy| {
            let id = copy.id.to_string();
            match self.known.get(&id) {
                Some(adult) => *adult,
                None => says_so(copy) || (!sure && can_be_asked(&copy.id) && !self.unanswered.contains(&id)),
            }
        })
    }

    /// Those of which nothing is known yet, though their store could say.
    fn open<'a>(&'a self, copies: &'a [Copy]) -> impl Iterator<Item = String> + 'a {
        let ids = copies.iter().filter(|copy| can_be_asked(&copy.id)).map(|copy| copy.id.to_string());
        ids.filter(|id| !self.known.contains_key(id))
    }

    /// Nothing is known any more of the games of a store that was signed out of.
    fn forget(&mut self, store: SourceKind) {
        let stays = |id: &str| AppId::parse(id).is_some_and(|id| id.source != store);
        self.known.retain(|id, _| stays(id));
        self.unanswered.retain(|id| stays(id));
    }
}

fn kept(file: &Path) -> Known {
    read(file).ok().flatten().unwrap_or_default()
}

fn keep(file: &Path, known: &Known) {
    if known.is_empty() {
        let _ = std::fs::remove_file(file);
    } else if let Ok(text) = serde_json::to_vec(known) {
        let _ = file.parent().map(std::fs::create_dir_all);
        let _ = write_private(file, &text);
    }
}

/// Ask the stores about those of which nothing is `known`, for as long as `going` says to.
/// What they said is handed over every few games: of a large library the last is asked
/// about minutes after the first.
fn ask_stores(
    copies: &[Copy],
    known: &Known,
    http: &dyn Http,
    page: &dyn Fn(&AppId) -> Result<AppSummary>,
    going: &dyn Fn() -> bool,
    learnt: &mut dyn FnMut(Known),
) {
    let unknown = |store: SourceKind| {
        let ids = copies.iter().map(|copy| &copy.id);
        ids.filter(move |id| id.source == store && !known.contains_key(&id.to_string()))
    };
    let steam: Vec<u64> = unknown(SourceKind::Steam).filter_map(|id| id.key.parse().ok()).collect();
    for some in steam.chunks(AT_A_TIME) {
        match going().then(|| from_steam(http, some)).flatten() {
            Some(said) => learnt(said),
            None => break,
        }
    }
    let mut said = Known::new();
    for store in [SourceKind::Gog, SourceKind::Epic, SourceKind::Amazon, SourceKind::Flathub] {
        let mut unanswered = 0;
        for id in unknown(store) {
            if !going() || unanswered >= PATIENCE {
                break;
            }
            match page(id) {
                Ok(game) => {
                    said.insert(id.to_string(), game.adult);
                    unanswered = 0;
                }
                // (No longer sold: nobody says anything of it.)
                Err(Error::NotFound(_)) => {
                    said.insert(id.to_string(), false);
                }
                Err(_) => unanswered += 1,
            }
            if said.len() >= A_FEW {
                learnt(std::mem::take(&mut said));
            }
        }
    }
    if !said.is_empty() {
        learnt(said);
    }
}

impl App {
    fn adults_file(&self) -> PathBuf {
        self.dirs.cache.join("games-for-adults.json") // (not shown)
    }

    /// Does it matter which are for adults?
    pub(crate) fn minds_adults(&self) -> bool {
        let family = self.family();
        family.family_mode || family.has_pin()
    }

    /// Find out which of these are for adults, for as long as `going` says to. `meanwhile` is
    /// told each time that changes what is shown.
    pub(crate) fn learn_adults(&self, copies: &[Copy], going: &dyn Fn() -> bool, meanwhile: &dyn Fn()) {
        if !self.minds_adults() {
            return;
        }
        // (What a Crumpet app installed was marked then.)
        let library = self.library.lock().unwrap().0.library.clone();
        let marked = library.into_iter().filter(|app| app.adult).map(|app| (app.id, true));
        // (Of a console's game no store is asked: Crumpet Fetch knows some.)
        let own: Vec<_> = self.retro.lock().unwrap().adults().iter().map(|id| (id.to_string(), true)).collect();
        let known = {
            let mut adults = self.adults.lock().unwrap();
            if adults.known.is_empty() && !self.demo {
                adults.known = kept(&self.adults_file());
            }
            adults.known.extend(marked.chain(own));
            adults.known.clone()
        };
        if self.demo || !going() {
            return;
        }
        let page = |id: &AppId| self.catalog.source_summary(id);
        ask_stores(copies, &known, self.catalog.http().as_ref(), &page, going, &mut |said| {
            if self.learnt(said, going) {
                meanwhile();
            }
        });
        let mut adults = self.adults.lock().unwrap();
        if going() {
            adults.unanswered = adults.open(copies).collect();
            adults.asked = Some(Instant::now());
        }
    }

    /// Take in what a store said, and write it down for the next start. Says whether that
    /// changes what is shown. (Whether it is `going` still is asked with the lock held: a
    /// sign-out in between has the last word.)
    pub(crate) fn learnt(&self, said: Known, going: &dyn Fn() -> bool) -> bool {
        let mut adults = self.adults.lock().unwrap();
        if !going() {
            return false;
        }
        let shows = self.family().family_mode || said.values().any(|adult| *adult);
        adults.known.extend(said);
        keep(&self.adults_file(), &adults.known);
        shows
    }

    /// The store was signed out of: what it said of the account's games goes too, here and in
    /// the file. A look that is under way ends; whoever signs out begins another.
    pub(crate) fn forget_adults(&self, store: SourceKind) {
        let mut adults = self.adults.lock().unwrap();
        self.looks.fetch_add(1, SeqCst);
        if adults.known.is_empty() {
            adults.known = kept(&self.adults_file());
        }
        adults.forget(store);
        keep(&self.adults_file(), &adults.known);
    }

    /// Is there reason to look at everything again for this? There is where a store was never
    /// asked about one of these. One that gave no answer is asked again now and then,
    /// here and unseen, and there is reason if it says something then.
    pub(crate) fn adults_owed(&self, copies: &[Copy]) -> bool {
        if self.demo || !self.minds_adults() {
            return false;
        }
        let this = self.looks.load(SeqCst);
        let before = {
            let adults = self.adults.lock().unwrap();
            if adults.open(copies).any(|id| !adults.unanswered.contains(&id)) {
                return true;
            }
            let lately = adults.asked.is_some_and(|asked| asked.elapsed() < ASK_AGAIN);
            if lately || adults.open(copies).next().is_none() {
                return false;
            }
            adults.known.clone()
        };
        self.learn_adults(copies, &|| self.goes_on(this), &|| ());
        self.adults.lock().unwrap().known != before
    }

    /// In family mode, take out those for adults.
    pub(crate) fn leave_out_adults(&self, games: &mut Vec<Game>) {
        if self.family().family_mode && !self.adults_shown() {
            let adults = self.adults.lock().unwrap();
            // (Of made-up games there is nobody to ask.)
            games.retain(|game| !adults.leaves_out(game, self.demo));
        }
    }

    /// One of the person's own that is known to be for adults.
    pub(crate) fn is_for_adults(&self, game: &Game) -> bool {
        let adults = self.adults.lock().unwrap();
        game.copies.iter().any(|copy| adults.known.get(&copy.id.to_string()) == Some(&true) || says_so(copy))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crumpet_fetch::games::joined;
    use std::cell::Cell;

    struct Steam;
    impl Http for Steam {
        fn get(&self, _: &str) -> Result<String> {
            Ok(r#"{"response":{"store_items":[{"appid":7,"content_descriptorids":[1,3]},{"appid":8,"content_descriptorids":[1,2,5]}]}}"#.into())
        }
        fn download(&self, url: &str, _: &Path, _: &mut dyn FnMut(u64, Option<u64>) -> bool) -> Result<String> {
            Err(Error::NotFound(url.into()))
        }
    }

    #[test]
    fn a_game_marked_for_adults_at_one_store_is_left_out_whichever_store_it_is_from() {
        let known = from_steam(&Steam, &[7, 8, 9]).unwrap();
        assert_eq!(known.values().copied().collect::<Vec<_>>(), [true, false, false]);
        let game = |copies: &[(SourceKind, &str)]| joined(some(copies)).remove(0);
        let twice = game(&[(SourceKind::Gog, "1"), (SourceKind::Steam, "7")]);
        assert_eq!(twice.copies.len(), 2);
        let mut adults = Adults { known, ..Adults::default() };
        assert!(adults.leaves_out(&twice, true));
        assert!(!adults.leaves_out(&game(&[(SourceKind::Steam, "8")]), false));
        assert!(!adults.leaves_out(&game(&[(SourceKind::Retro, "/games/moss.nes")]), false), "their own file");
        // Nobody can be asked about another launcher's game: what it is called decides.
        let elsewhere = |name: &str| {
            let mut one = game(&[(SourceKind::Elsewhere, "lutris/7")]);
            one.copies[0].name = name.into();
            one
        };
        assert!(adults.leaves_out(&elsewhere("Hentai Puzzle"), true) && !adults.leaves_out(&elsewhere("Moss"), false));
        // Not asked about yet: held back until it was, and from then on shown if nobody
        // answered.
        let new = game(&[(SourceKind::Steam, "10")]);
        assert!(adults.leaves_out(&new, false) && !adults.leaves_out(&new, true));
        assert_eq!(adults.open(&new.copies).collect::<Vec<_>>(), ["steam:10"]);
        adults.unanswered.insert("steam:10".into());
        assert!(!adults.leaves_out(&new, false));
        // Unless its store says so later.
        adults.known.insert("steam:10".into(), true);
        assert!(adults.leaves_out(&new, false) && adults.open(&new.copies).next().is_none());

        adults.known.insert("gog:7".into(), true);
        adults.forget(SourceKind::Steam);
        assert_eq!(adults.known, [("gog:7".to_string(), true)].into());
        assert!(adults.unanswered.is_empty());
    }

    fn some(copies: &[(SourceKind, &str)]) -> Vec<Copy> {
        copies.iter().map(|(store, key)| Copy::new(*store, *key, "Moss")).collect()
    }

    #[test]
    fn what_the_stores_say_is_handed_over_as_it_comes() {
        let keys: Vec<String> = (0..25).map(|n| n.to_string()).collect();
        let mut copies = some(&[(SourceKind::Steam, "7"), (SourceKind::Steam, "8"), (SourceKind::Retro, "/a.nes")]);
        copies.extend(keys.iter().map(|key| Copy::new(SourceKind::Gog, key, "Moss")));
        copies.push(Copy::new(SourceKind::Epic, "aa11", "Moss"));
        let asked = Cell::new(0);
        let page = |id: &AppId| {
            asked.set(asked.get() + 1);
            let mut game = AppSummary::new(id.clone(), "Moss");
            game.adult = ["3", "aa11"].contains(&id.key.as_str());
            Ok(game)
        };
        let handed = |known: &Known, going: &dyn Fn() -> bool, page: &dyn Fn(&AppId) -> Result<AppSummary>| {
            let mut all = Vec::new();
            ask_stores(&copies, known, &Steam, page, going, &mut |said| all.push(said));
            all
        };
        let all = handed(&Known::new(), &|| true, &page);
        assert_eq!(all.iter().map(Known::len).collect::<Vec<_>>(), [2, 10, 10, 6]);
        assert!(all[0]["steam:7"] && all[1]["gog:3"] && !all[1]["gog:4"] && all[3]["epic:aa11"]);
        // Each is asked about once.
        let known: Known = all.into_iter().flatten().collect();
        asked.set(0);
        assert!(handed(&known, &|| true, &page).is_empty() && asked.get() == 0);
        // Stopped on the way, what was said until then is there; and after a few without an
        // answer the others wait.
        assert_eq!(handed(&Known::new(), &|| asked.get() < 12, &page).len(), 3);
        asked.set(0);
        let silent = |_: &AppId| {
            asked.set(asked.get() + 1);
            Err(Error::Cancelled)
        };
        assert!(handed(&Known::from([("steam:7".into(), true)]), &|| true, &silent).len() == 1);
        assert_eq!(asked.get(), PATIENCE + 1, "and Epic's one game was asked about all the same");
        // One store that does not answer keeps the others from nothing.
        let only_epic = |id: &AppId| match id.source {
            SourceKind::Epic => page(id),
            _ => Err(Error::Cancelled),
        };
        let all = handed(&Known::new(), &|| true, &only_epic);
        assert!(all.last().unwrap()["epic:aa11"]);
    }
}
