//! Which of the person's own games are for adults. Family mode leaves those out of the
//! library until the PIN is given, and with a PIN they are asked for before they open.
//!
//! What an account owns comes as numbers and names, with no word on this; so the stores are
//! asked for it, only where it matters, and each game once.

use crate::App;
use crumpet_fetch::error::Error;
use crumpet_fetch::games::{Copy, Game};
use crumpet_fetch::http::{url_encode, Http};
use crumpet_fetch::library::{read, write_private};
use crumpet_fetch::model::{AppId, SourceKind};
use crumpet_fetch::source::steam::adult_only;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// How many games Steam is asked about at a time: more make the address too long.
const AT_A_TIME: usize = 100;
/// After this many questions in a row without an answer the others wait for another time.
const PATIENCE: usize = 3;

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
    matches!(id.source, SourceKind::Steam | SourceKind::Gog | SourceKind::Flathub)
}

/// Is this left out for the children? Until its store was asked, one that may be for adults
/// is held back (`sure` is false): it would otherwise be there for a moment.
pub(crate) fn left_out(game: &Game, known: &Known, sure: bool) -> bool {
    game.copies.iter().any(|copy| match known.get(&copy.id.to_string()) {
        Some(adult) => *adult,
        None => !sure && can_be_asked(&copy.id),
    })
}

fn kept(file: &Path) -> Known {
    read(file).ok().flatten().unwrap_or_default()
}

impl App {
    /// Find out which of these are for adults, for as long as `going` says to.
    pub(crate) fn learn_adults(&self, copies: &[Copy], going: &dyn Fn() -> bool) {
        let file = self.dirs.cache.join("games-for-adults.json"); // (not shown)
        let mut known = self.adults.lock().unwrap().clone();
        if known.is_empty() && !self.demo {
            known = kept(&file);
        }
        let before = known.clone();
        // (What a Crumpet app installed was marked then.)
        for app in self.library.lock().unwrap().0.library.iter().filter(|app| app.adult) {
            known.insert(app.id.clone(), true);
        }
        let unknown = |known: &Known, store: SourceKind| -> Vec<AppId> {
            let ids = copies.iter().map(|copy| &copy.id);
            ids.filter(|id| id.source == store && !known.contains_key(&id.to_string())).cloned().collect()
        };
        if !self.demo {
            let steam: Vec<u64> =
                unknown(&known, SourceKind::Steam).iter().filter_map(|id| id.key.parse().ok()).collect();
            for some in steam.chunks(AT_A_TIME) {
                match going().then(|| from_steam(self.catalog.http().as_ref(), some)).flatten() {
                    Some(said) => known.extend(said),
                    None => break,
                }
            }
            let mut unanswered = 0;
            let mut others = unknown(&known, SourceKind::Gog);
            others.extend(unknown(&known, SourceKind::Flathub));
            for id in others {
                if !going() || unanswered >= PATIENCE {
                    break;
                }
                match self.catalog.source_summary(&id) {
                    Ok(game) => {
                        known.insert(id.to_string(), game.adult);
                        unanswered = 0;
                    }
                    // (No longer sold: nobody says anything of it.)
                    Err(Error::NotFound(_)) => {
                        known.insert(id.to_string(), false);
                    }
                    Err(_) => unanswered += 1,
                }
            }
            if known != before {
                if let Ok(text) = serde_json::to_vec(&known) {
                    let _ = std::fs::create_dir_all(&self.dirs.cache);
                    let _ = write_private(&file, &text);
                }
            }
        }
        *self.adults.lock().unwrap() = known;
    }

    /// One of the person's own that is known to be for adults.
    pub(crate) fn is_for_adults(&self, game: &Game) -> bool {
        let known = self.adults.lock().unwrap();
        game.copies.iter().any(|copy| known.get(&copy.id.to_string()) == Some(&true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crumpet_fetch::error::Result;
    use crumpet_fetch::games::joined;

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
        let game = |copies: &[(SourceKind, &str)]| {
            joined(copies.iter().map(|(store, key)| Copy::new(*store, *key, "Moss"))).remove(0)
        };
        let twice = game(&[(SourceKind::Gog, "1"), (SourceKind::Steam, "7")]);
        assert_eq!(twice.copies.len(), 2);
        assert!(left_out(&twice, &known, true));
        assert!(!left_out(&game(&[(SourceKind::Steam, "8")]), &known, false));
        // Not asked about yet: held back until it was, and then shown if nobody answered.
        let new = game(&[(SourceKind::Steam, "10")]);
        assert!(left_out(&new, &known, false) && !left_out(&new, &known, true));
        assert!(!left_out(&game(&[(SourceKind::Retro, "/games/moss.nes")]), &known, false), "their own file");
    }
}
