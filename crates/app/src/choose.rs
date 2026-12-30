//! What a game's page says to help someone decide: what it is, how it is liked, how many
//! play it, what someone who likes it and someone who does not have to say, and what it
//! costs where.
//!
//! The page opens with what is known already; its stores are asked for the rest meanwhile.

use crate::find::liked;
use crate::gate::Guarded;
use crate::pictures::Order as PictureOrder;
use crate::shelf::{ago, marks};
use crate::{i18n, App, AppWindow, Fact, GameCard, Offer, Shot, Store, Tone, Words};
use crumpet_fetch::games::Game;
use crumpet_fetch::icons::app_key;
use crumpet_fetch::library::now_unix;
use crumpet_fetch::model::{days_since, human_size, AppId, AppSummary, Rating, SourceKind};
use crumpet_fetch::ratings::Review;
use crumpet_fetch::standing::{Standing, Translated};
use crumpet_kit::i18n::trn_shown;
use slint::{ComponentHandle, Model, ModelNotify, ModelRc, ModelTracker, VecModel};
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Weak};

const DAY: u64 = 86_400;
/// How many pictures from inside a game are shown.
const PICTURES: usize = 10;
/// How many reviews there are to read below the two shown first.
const MORE: usize = 8;

/// All that is known of the game whose page is open.
#[derive(Debug, Clone, Default)]
pub(crate) struct Told {
    pub game: Option<AppSummary>,
    /// The same game at the other stores.
    pub elsewhere: Vec<AppSummary>,
    pub standing: Standing,
    /// ProtonDB's word for how a Windows game runs on Linux: "Gold".
    pub proton: String,
    pub tags: Vec<String>,
    /// Where its store has pictures from inside it.
    pub pictures: Vec<String>,
    /// From someone who likes it, and from someone who does not.
    pub sides: [Option<Review>; 2],
    pub reviews: Vec<Review>,
}

/// Rounded as people say it: "870", "41k", "1.2M".
pub(crate) fn many(count: u64) -> String {
    match count {
        0..=999 => count.to_string(),
        1_000..=9_999 => format!("{:.1}k", (count / 100) as f64 / 10.0).replace(".0k", "k"),
        10_000..=999_999 => format!("{}k", count / 1_000),
        _ => format!("{:.1}M", count as f64 / 1e6).replace(".0M", "M"),
    }
}

/// The few plain facts to decide by, the most telling first. Only what is known is said.
pub(crate) fn facts(told: &Told, installed: bool, now: u64) -> Vec<Fact> {
    let Some(game) = &told.game else { return Vec::new() };
    let mut facts = Vec::new();
    let mut say = |value: String, about: String, tone: Tone| {
        facts.push(Fact { value: value.into(), about: about.into(), tone });
    };
    let share = |stars: f32| (stars * 20.0).round() as i32;
    let rating = game.rating.as_ref().filter(|rating| rating.count > 0);
    if let Some(rating) = rating {
        let tone = match share(rating.stars) {
            80.. => Tone::Good,
            ..=49 => Tone::Poor,
            _ => Tone::Plain,
        };
        say(liked(game.id.source, rating), counted(rating.count), tone);
    }
    if let Some(lately) = &told.standing.lately {
        say(liked(game.id.source, lately), i18n::tr("reviews, last 30 days"), turned(rating, lately));
    }
    if let Some(playing) = told.standing.playing {
        say(many(playing), i18n::tr("playing now"), Tone::Plain);
    }
    // (Google Play tells installs by the step: "at least this many". Elsewhere they are
    // something else: files downloaded, or a month's.)
    if let Some(installs) = game.downloads.filter(|_| game.id.source == SourceKind::GooglePlay) {
        say(format!("{}+", many(installs)), i18n::tr("installs"), Tone::Plain);
    }
    if told.standing.inside.purchases {
        say(i18n::tr("Purchases"), i18n::tr("offered in the game"), Tone::Plain);
    }
    // (A store's "Everyone" is kept as an age of six or less: nothing to say of it.)
    if let Some(age) = game.min_age.filter(|age| *age > 6) {
        say(format!("{age}+"), i18n::tr("age rating"), Tone::Plain);
    }
    if game.through_proton {
        match told.proton.as_str() {
            "" => say("Proton".into(), i18n::tr("runs this Windows game here"), Tone::Plain),
            tier => {
                let tone = match tier {
                    "Platinum" | "Gold" => Tone::Good,
                    "Bronze" | "Borked" => Tone::Poor,
                    _ => Tone::Plain,
                };
                say(i18n::tr(tier), i18n::tr("through Proton, says ProtonDB"), tone);
            }
        }
    }
    if game.controls.gamepad || game.controls.partly {
        let how = if game.controls.gamepad { "Works" } else { "Works in part" };
        say(i18n::tr(how), i18n::tr("with a controller"), Tone::Plain);
    }
    if let Some(days) = days_since(&told.standing.released, now) {
        say(age(days as u64), i18n::tr("since it came out"), Tone::Plain);
    }
    if let Some(space) = game.space.filter(|_| !installed) {
        say(human_size(space), i18n::tr("of space needed"), Tone::Plain);
    }
    match told.standing.language {
        Some(Translated::No) => say(i18n::tr("Not translated"), i18n::tr("into your language"), Tone::Poor),
        // (Of a game in English, nobody who reads English has to be told.)
        Some(how) if i18n::language() != "en" => {
            let how = if how == Translated::Spoken { "Voices and texts" } else { "Texts only" };
            say(i18n::tr(how), i18n::tr("in your language"), Tone::Plain);
        }
        _ => {}
    }
    if let Some(needs) = &game.also_needs {
        let what = needs.launcher.as_ref().unwrap_or(&needs.account);
        say(what.clone(), i18n::tr("is needed as well"), Tone::Poor);
    }
    facts
}

/// Has it become another game than its rating says, by what was said of it lately?
fn turned(rating: Option<&Rating>, lately: &Rating) -> Tone {
    let share = |rating: &Rating| (rating.stars * 20.0).round() as i32;
    match rating.map_or(0, |all| share(lately) - share(all)) {
        10.. => Tone::Good,
        ..=-10 => Tone::Poor,
        _ => Tone::Plain,
    }
}

/// How it is liked lately, in a line: "Liked less lately: 40% in the last 30 days".
pub(crate) fn lately(game: &AppSummary, standing: &Standing) -> (String, Tone) {
    let Some(lately) = &standing.lately else { return (String::new(), Tone::Plain) };
    let tone = turned(game.rating.as_ref().filter(|rating| rating.count > 0), lately);
    let words = match tone {
        Tone::Good => "Liked more lately: {} in the last 30 days",
        Tone::Poor => "Liked less lately: {} in the last 30 days",
        Tone::Plain => "{} in the last 30 days",
    };
    (i18n::tr(words).replace("{}", &liked(game.id.source, lately)), tone)
}

/// "14 months", as long as it has been out.
fn age(days: u64) -> String {
    match days {
        0..=59 => i18n::trn("{n} day", "{n} days", days.max(1) as usize),
        60..=729 => i18n::trn("{n} month", "{n} months", (days / 30) as usize),
        _ => i18n::trn("{n} year", "{n} years", (days / 365) as usize),
    }
}

/// "ends in 3 days", for a price that is lower for now.
pub(crate) fn ends(when: Option<u64>, now: u64) -> String {
    match when.and_then(|when| when.checked_sub(now)).map(|left| left / DAY) {
        None => String::new(),
        Some(0) => i18n::tr("ends within a day"),
        Some(days) => i18n::trn("ends in {n} day", "ends in {n} days", days as usize),
    }
}

/// What the place that has it is called: a maker's launcher by its own name, a store by its.
pub(crate) fn at(copy: &AppSummary) -> String {
    match copy.id.source {
        SourceKind::Launchers => copy.origin.clone(),
        _ => None,
    }
    .unwrap_or_else(|| copy.id.source.label().into())
}

/// What it costs at each store that has it.
fn offers(told: &Told, stores: &[SourceKind], now: u64) -> Vec<Offer> {
    let Some(game) = &told.game else { return Vec::new() };
    std::iter::once(game)
        .chain(&told.elsewhere)
        .filter(|copy| stores.contains(&copy.id.source))
        .map(|copy| {
            let was = copy.discount.as_ref().map(|discount| discount.was.as_str()).unwrap_or_default();
            // (Only the store the page is on was asked until when.)
            let until = told.standing.sale_ends.filter(|_| copy.id == game.id && !was.is_empty());
            Offer {
                id: copy.id.to_string().into(),
                store: at(copy).into(),
                price: crate::find::price(copy).into(),
                was: was.into(),
                off: copy.discount.as_ref().map(crate::find::off).unwrap_or_default().into(),
                ends: ends(until, now).into(),
            }
        })
        .collect()
}

fn words(review: &Review, now: u64) -> Words {
    let stars = review.stars;
    let day = days_since(&review.date, now).map(|days| ago(now - days as u64 * DAY, now)).unwrap_or_default();
    // (Steam's say how long their writer played, which is ours to translate; elsewhere it
    // is a name.)
    let by = if stars == 0 { i18n::tr(&review.author) } else { review.author.clone() };
    let who: Vec<String> = [by, day].into_iter().filter(|part| !part.is_empty()).collect();
    Words {
        likes: review.likes_it() == Some(true),
        verdict: if stars == 0 { i18n::tr(&review.title) } else { format!("{stars} ★") }.into(),
        title: if stars == 0 { Default::default() } else { review.title.as_str().into() },
        text: review.text.as_str().into(),
        who: who.join(" · ").into(),
    }
}

/// The pictures of a game's page. One is fetched when it is first shown: most people look at
/// two or three of them, and on a phone the others would cost data for nothing.
struct Shots {
    app: Weak<App>,
    id: String,
    pictures: Vec<String>,
    changed: ModelNotify,
}

impl Model for Shots {
    type Data = Shot;
    fn row_count(&self) -> usize {
        self.pictures.len()
    }
    fn row_data(&self, row: usize) -> Option<Shot> {
        let address = self.pictures.get(row)?;
        let order = PictureOrder::inside(address, format!("{}-games-inside-{row}", self.id));
        let pixels = self.app.upgrade()?.picture(order);
        Some(Shot { here: pixels.is_some(), picture: pixels.map(slint::Image::from_rgba8).unwrap_or_default() })
    }
    fn model_tracker(&self) -> &dyn ModelTracker {
        &self.changed
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

pub(crate) fn model<T: Clone + 'static>(all: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(all))
}

impl App {
    /// The store to ask about a game: Steam where it is there, which says the most.
    fn best_told(ids: &[AppId]) -> Option<&AppId> {
        ids.iter().find(|id| id.source == SourceKind::Steam).or(ids.first())
    }

    /// Ask the stores about the game whose page has just opened.
    pub(crate) fn ask_about(self: &Arc<Self>, ui: &AppWindow, ids: Vec<AppId>, known: Option<AppSummary>) {
        // (Of the person's own files there is nobody to ask.)
        if ids.iter().all(crate::retro::is_retro) {
            self.forget_told(ui);
            return self.look_at_players();
        }
        let this = self.asked.fetch_add(1, SeqCst) + 1;
        let known = Told { game: known, ..Told::default() };
        ui.global::<Store>().set_game_more_open(false);
        ui.global::<Store>().set_game_shot(0);
        ui.global::<Store>().set_game_asking(true);
        self.show_alike(ui, Default::default());
        self.show_add_ons(ui, Default::default());
        self.show_looked(ui, Default::default());
        self.tell(ui, known);
        self.offer_to_compare(ui);
        self.job(
            move |app| app.learn(&ids),
            move |app, ui, told| {
                // (Another game's page may be open by now.)
                if app.asked.load(SeqCst) == this {
                    app.answered(ui, told);
                }
            },
        );
    }

    /// The stores' answer about the game whose page is open.
    pub(crate) fn answered(self: &Arc<Self>, ui: &AppWindow, told: Told) {
        let store = ui.global::<Store>();
        store.set_game_asking(false);
        let id = store.get_game().id.to_string();
        let theirs = self.game(&id).is_some();
        match &told.game {
            // (Only its page says that it is for adults: its list did not.)
            Some(game) if self.covers(game, theirs) => {
                self.close();
                // (A question on screen by now is about something the person asked for since:
                // it stays, and this page only goes.)
                if store.get_gate() == crate::GateStep::None {
                    self.lets_through(ui, theirs, Guarded::Open(id));
                }
            }
            Some(game) => {
                let others: Vec<AppId> = told.elsewhere.iter().map(|copy| copy.id.clone()).collect();
                self.look_into(game.clone(), &others);
                self.look_for_add_ons(game.id.clone(), &others);
                // (Nobody looks for add-ons like another.)
                if !crumpet_fetch_install::community::is_one(&game.id) {
                    self.look_for_alike(game.clone(), others);
                }
                self.tell(ui, told);
                self.offer_to_compare(ui);
            }
            None if self.demo => {}
            None => self.say(ui, "The store did not answer, so what it says of this game is missing.", true),
        }
    }

    /// Nothing is known of a game that is only looked at in passing.
    pub(crate) fn forget_told(self: &Arc<Self>, ui: &AppWindow) {
        self.asked.fetch_add(1, SeqCst);
        ui.global::<Store>().set_game_asking(false);
        self.show_alike(ui, Default::default());
        self.show_add_ons(ui, Default::default());
        self.show_looked(ui, Default::default());
        self.tell(ui, Told::default());
        self.offer_to_compare(ui);
    }

    fn learn(self: &Arc<Self>, ids: &[AppId]) -> Told {
        let Some(id) = App::best_told(ids) else { return Told::default() };
        if self.demo {
            return crate::demo::told(id, now_unix());
        }
        let language = i18n::language();
        let catalog = &self.catalog;
        // Of a game GOG or Epic has, Steam says more, where it has it too.
        let there = Some(id).filter(|id| matches!(id.source, SourceKind::Gog | SourceKind::Epic)).and_then(|id| {
            let game = catalog.source_summary(id).ok()?;
            self.other_copies(&game).into_iter().map(|copy| copy.id).find(|id| id.source == SourceKind::Steam)
        });
        let id = there.as_ref().unwrap_or(id);
        self.load_ratings();
        std::thread::scope(|scope| {
            let standing = scope.spawn(|| catalog.standing(id, language));
            let tags = scope.spawn(|| catalog.tags_of(id));
            let pictures = scope.spawn(|| catalog.pictures(id));
            let sides = scope.spawn(|| (catalog.both_sides(id, language), catalog.reviews_in(id, language)));
            let game = catalog.source_summary(id).ok().map(|mut game| {
                game.rating = game.rating.or_else(|| catalog.rating_for(id));
                game
            });
            let proton = game.as_ref().filter(|game| game.through_proton && id.source == SourceKind::Steam);
            let proton = proton.filter(|_| self.asks(crumpet_fetch::switches::PROTONDB));
            let proton = proton.and_then(|_| {
                let found = crumpet_fetch::meta::protondb::of_steam_game(catalog.http().as_ref(), &id.key);
                found.ok().flatten().map(|found| crumpet_fetch::meta::protondb::tier_label(&found.tier).to_string())
            });
            let elsewhere = game.as_ref().map(|game| self.other_copies(game)).unwrap_or_default();
            let (sides, reviews) = sides.join().unwrap_or_default();
            Told {
                elsewhere,
                game,
                standing: standing.join().unwrap_or_default(),
                proton: proton.unwrap_or_default(),
                tags: tags.join().unwrap_or_default(),
                pictures: pictures.join().unwrap_or_default().into_iter().take(PICTURES).collect(),
                sides,
                reviews,
            }
        })
    }

    /// The same game at the other stores, with what it costs there.
    fn other_copies(&self, game: &AppSummary) -> Vec<AppSummary> {
        let mut found = self.catalog.elsewhere(game);
        // (Each game is looked for once; after that, where it was found is known.)
        for id in self.also_at(&game.id) {
            if !found.iter().any(|copy| copy.id == id) {
                found.extend(self.catalog.source_summary(&id));
            }
        }
        found
    }

    /// The other stores the game is known to be at. Asks nobody.
    pub(crate) fn also_at(&self, id: &AppId) -> Vec<AppId> {
        let members = self.catalog.sources_of(id);
        members.iter().filter_map(|member| AppId::parse(&member.id)).filter(|other| other != id).collect()
    }

    fn tell(self: &Arc<Self>, ui: &AppWindow, told: Told) {
        self.show_told(ui, &told);
        *self.told.lock().unwrap() = told;
    }

    /// The same, in another language.
    pub(crate) fn tell_again(self: &Arc<Self>, ui: &AppWindow) {
        let told = self.told.lock().unwrap().clone();
        self.show_told(ui, &told);
        self.show_looked_again(ui);
    }

    fn show_told(self: &Arc<Self>, ui: &AppWindow, told: &Told) {
        let store = ui.global::<Store>();
        let now = now_unix();
        let mine = self.game(&store.get_game().id);
        store.set_game_mine(mine.is_some());
        // (Flathub's reviews are written in every app store of Linux, not at Flathub.)
        let by = told.game.as_ref().map(|game| game.id.source).filter(|source| *source != SourceKind::Flathub);
        store.set_game_told_by(by.map(SourceKind::label).unwrap_or_default().into());
        store.set_game_about(told.game.as_ref().map(|game| game.summary.as_str()).unwrap_or_default().into());
        store.set_game_facts(model(facts(told, mine.as_ref().is_some_and(Game::installed), now)));
        store.set_game_tags(model(told.tags.iter().map(|tag| tag.as_str().into()).collect()));
        // (Not made anew for a word or a picture that came: the one in sight would blink.)
        let shown = store.get_game_shots();
        let there = shown.as_any().downcast_ref::<Shots>().map(|shots| shots.pictures.as_slice()).unwrap_or_default();
        if there != told.pictures.as_slice() {
            store.set_game_shots(ModelRc::new(Shots {
                app: Arc::downgrade(self),
                id: told.game.as_ref().map(|game| app_key(&game.id)).unwrap_or_default(),
                pictures: told.pictures.clone(),
                changed: ModelNotify::default(),
            }));
        }
        store.set_game_sides(model(told.sides.iter().flatten().map(|review| words(review, now)).collect()));
        let others = told.reviews.iter().filter(|review| !told.sides.iter().flatten().any(|shown| shown == *review));
        store.set_game_more(model(others.take(MORE).map(|review| words(review, now)).collect()));
        store.set_game_offers(model(if mine.is_some() {
            Vec::new()
        } else {
            offers(told, crate::stores(self.platform.os), now)
        }));
        // Who can play is known of a game in the library, as a rule, before it is asked.
        if mine.is_none_or(|game| game.players() == Default::default()) {
            store.set_game_who(crate::shelf::who_plays(told.standing.players).into());
        }
        if self.game(&store.get_game().id).is_none() {
            if let Some(game) = &told.game {
                let elsewhere: Vec<AppId> = told.elsewhere.iter().map(|copy| copy.id.clone()).collect();
                // (Still the copy it was opened as, though another store may say more of it.)
                let id = store.get_game().id;
                store.set_game(GameCard { id, ..self.unowned(game, &elsewhere) });
            }
        }
        self.show_retro_game(ui);
    }

    pub(crate) fn told_page(&self, id: &AppId) -> Option<String> {
        let told = self.told.lock().unwrap();
        let mut copies = told.game.iter().chain(&told.elsewhere);
        copies.find(|copy| copy.id == *id).map(|copy| copy.homepage.clone()).filter(|page| page.starts_with("https://"))
    }

    pub(crate) fn told_picture_came(self: &Arc<Self>, ui: &AppWindow, address: &str) {
        let of_it = |told: &Told| told.game.as_ref().is_some_and(|game| game.icon_url.as_deref() == Some(address));
        if of_it(&self.told.lock().unwrap()) {
            self.tell_again(ui);
        }
        let shots = ui.global::<Store>().get_game_shots();
        if let Some(shots) = shots.as_any().downcast_ref::<Shots>() {
            if let Some(row) = shots.pictures.iter().position(|picture| picture == address) {
                shots.changed.row_changed(row);
            }
        }
    }

    /// A game the person does not have, as a card.
    pub(crate) fn unowned(self: &Arc<Self>, game: &AppSummary, elsewhere: &[AppId]) -> GameCard {
        let pixels = self.shop_picture(game);
        GameCard {
            id: game.id.to_string().into(),
            name: game.name.as_str().into(),
            note: game.author.as_str().into(),
            installed: false,
            has_picture: pixels.is_some(),
            tall: pixels.as_ref().is_some_and(|picture| picture.height() > picture.width()),
            picture: pixels.map(slint::Image::from_rgba8).unwrap_or_default(),
            stores: marks(std::iter::once(&game.id).chain(elsewhere).map(|id| id.source)),
        }
    }
}

/// How many said so: "41k reviews".
pub(crate) fn counted(count: u32) -> String {
    trn_shown("{n} review", "{n} reviews", count as usize, &many(count as u64))
}
