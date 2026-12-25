//! Made-up games, for trying Crumpet Games out and for pictures of it. None of them
//! exists, and their covers are painted here.

use crate::pictures::Pixels;
use crumpet_fetch::games::Copy;
use crumpet_fetch::index::Section;
use crumpet_fetch::model::{AppId, AppSummary, Discount, Rating, SourceKind};
use crumpet_fetch::ratings::Review;
use crumpet_fetch::steam_titles::Players;
use slint::Rgba8Pixel;

const DAY: u64 = 86_400;
const HOUR: u64 = 3_600;

/// Name, stores (S, G, E for Epic, A for Amazon, F, R for a file: a capital where it is installed; all after a dash: not owned), hours played, days since,
/// who can play (1 alone, 2 together, 3 on one screen as well), sky, ground, sun.
type Made = (&'static str, &'static str, u64, u64, u8, u32, u32, u32);
const GAMES: [Made; 30] = [
    ("Saltwick Station", "S", 41, 0, 1, 0x234a73, 0xb9543a, 0xf3e6c4),
    ("Kite Harbour", "Sg", 12, 3, 3, 0x8fd0dc, 0x2c7567, 0xf6c453),
    ("Orbit Post", "Ge", 5, 9, 2, 0x2a1d52, 0xef8354, 0xf4e9ff),
    ("Moss & Lantern", "F", 2, 20, 1, 0x1f3d31, 0xd4573f, 0xf6e7c8),
    ("Pocket Rally", "S", 0, 0, 3, 0x3a2f8f, 0x2f8f5b, 0xffd84d),
    ("Paper Comet", "s", 0, 0, 1, 0xf0dfbf, 0xd9482b, 0xf6b65f),
    ("Hollow Ferry", "g", 0, 0, 1, 0x86a09a, 0x1f3230, 0xffd36b),
    ("Dune Courier", "s", 63, 210, 2, 0xf0ad55, 0x7f3520, 0xfbe3ae),
    ("Night Allotment", "sg", 8, 90, 3, 0x17304a, 0x4f7a35, 0xeef0d8),
    ("Brass Lion", "s", 0, 0, 1, 0x0f5552, 0xb9792c, 0xf0d49a),
    ("Glass Orchard", "g", 19, 400, 1, 0xe4d3ee, 0x7a5aa8, 0xfff4d6),
    ("Snow Signal", "s", 0, 0, 2, 0x3f6f94, 0xb9d0dd, 0xff5d4a),
    ("Copper Reef", "f", 0, 0, 1, 0x0c5c74, 0xe07a4a, 0xf2b056),
    ("Velvet Cipher", "sa", 27, 45, 2, 0x5b1f45, 0xa5587f, 0xe9b9c9),
    ("Tin Meridian", "e", 0, 0, 0, 0xcf4d35, 0x22384a, 0xf3dcb8),
    // Not the person's: these are only sold.
    ("Lighthouse Relay", "-s", 0, 0, 2, 0x274b6d, 0x16384a, 0xffe08a),
    ("Wren & Cog", "-g", 0, 0, 1, 0xd8c7a0, 0x5d6b3a, 0xc4552d),
    ("Tidal Clock", "-s", 0, 0, 1, 0x3b8f94, 0x1d4a55, 0xf7e2b0),
    ("Cinder Post", "-s", 0, 0, 3, 0x4a2430, 0x9c3a2e, 0xffb36b),
    ("Marrow Lane", "-f", 0, 0, 1, 0xb7c9a3, 0x4e6b4a, 0xfff1c9),
    // The person's own files, for older consoles.
    ("Pixel Lantern", "R", 6, 30, 0, 0x2b2350, 0x3f7d4e, 0xffd25e),
    ("Rocket Allotment", "R", 0, 0, 0, 0x101828, 0xa8452f, 0xe9e4d0),
    // Only sold, too.
    ("Gantry Nine and a Half", "-s", 0, 0, 3, 0x33475b, 0xc7772e, 0xf4d9a0),
    ("The Teacup Cartographer", "-g", 0, 0, 1, 0xf2d8c2, 0x8c5a3c, 0xfff3dc),
    ("Fox at the Switchboard", "-s", 0, 0, 1, 0x1e2a44, 0xc8553d, 0xffd9a0),
    ("Barnacle Parade", "-s", 0, 0, 3, 0x58b7c4, 0xe0a13a, 0xfff0b8),
    ("Quiet Ballast", "-e", 0, 0, 1, 0x4b5f74, 0x23303d, 0xd6e4ea),
    ("Umbrella Weather", "-s", 0, 0, 2, 0x7d8fb3, 0x3d4a75, 0xf2c14e),
    ("Pudding Lane Express", "-f", 0, 0, 2, 0xe9b872, 0x7a3b2e, 0xfff6de),
    ("Knots and Lanterns", "-f", 0, 0, 1, 0x2c2a4a, 0x4f7a6b, 0xffcf70),
];

/// The consoles of the made-up files: what their folders are called, and they are.
const CONSOLES: [(&str, &str); 2] = [("snes", "Super Nintendo"), ("psx", "PlayStation")];

/// The folders of a made-up computer.
pub(crate) fn folders(at: &std::path::Path) -> Vec<std::path::PathBuf> {
    let under: &[&str] = match at.to_str().unwrap_or_default() {
        "" => &["/home/you", "/run/media/you/Cartridge"],
        "/home/you" => &["Documents", "Games", "Pictures"],
        "/home/you/Games" => &["psx", "snes"],
        _ => &[],
    };
    under.iter().map(|name| at.join(name)).collect()
}

pub(crate) fn copies(now: u64) -> Vec<Copy> {
    let mut found = Vec::new();
    for (at, (name, stores, hours, days, who, ..)) in
        GAMES.iter().enumerate().filter(|(_, game)| !game.1.starts_with('-'))
    {
        for store in stores.chars() {
            let (source, key) = match store.to_ascii_lowercase() {
                's' => (SourceKind::Steam, (9_000_000 + at).to_string()),
                'g' => (SourceKind::Gog, (8_000_000 + at).to_string()),
                'e' => (SourceKind::Epic, format!("game{at}")), // (not shown)
                'a' => (SourceKind::Amazon, format!("game{at}")), // (not shown)
                'r' => (SourceKind::Retro, format!("/home/you/Games/{}/{name}.zip", CONSOLES[at % 2].0)),
                _ => (SourceKind::Flathub, format!("org.example.Game{at}")), // (not shown)
            };
            let first = found.last().is_none_or(|copy: &Copy| copy.name != *name);
            // As the real stores do: Steam has tall covers, the others a square picture.
            let cover = if source == SourceKind::Steam { format!("cover:{at}") } else { String::new() };
            found.push(Copy {
                installed: store.is_ascii_uppercase(),
                cover,
                icon: if at == 14 { String::new() } else { format!("logo:{at}") },
                players: players(*who),
                played: if first { hours * HOUR } else { 0 },
                last: if first && *hours > 0 { now - days * DAY - HOUR } else { 0 },
                system: if source == SourceKind::Retro { CONSOLES[at % 2].1 } else { "" },
                ..Copy::new(source, key, *name)
            });
        }
    }
    found
}

/// What a made-up person says of some of them.
pub(crate) fn said() -> crate::marks::Said {
    use crate::marks::Mark::{Dropped, Finished, Playing, Want};
    let marks = [(0, Playing), (5, Want), (11, Want), (4, Want), (7, Finished), (13, Dropped)];
    let id = |at: usize| AppId::new(SourceKind::Steam, (9_000_000 + at).to_string()).to_string();
    let lists = [("Short ones", [11, 4]), ("With the kids", [4, 7])]
        .map(|(name, games)| (name.to_string(), games.map(id).into())) // (not shown)
        .into();
    crate::marks::Said { marks: marks.map(|(at, mark)| (id(at), mark)).into(), lists, ..Default::default() }
}

/// The made-up stores' own list: a line about it, share of people who like it, how many
/// said so, price, usual price (0: the same), runs through Proton.
type Sold = (usize, &'static str, u32, u32, u32, u32, bool);
const SOLD: [Sold; 17] = [
    (15, "Two lookouts, one coast, and a radio that nearly works.", 96, 41_000, 1249, 2499, true),
    (16, "Mend clockwork birds and let them go.", 91, 2_310, 1499, 0, false),
    (19, "Look after a crooked street, one front garden at a time.", 90, 1_150, 0, 0, false),
    (0, "Run a railway station at the end of the line.", 97, 88_000, 2499, 0, false),
    (17, "The sea comes in every six minutes. Plan around it.", 88, 6_120, 1999, 0, false),
    (10, "Grow trees of glass, and take care where you walk.", 91, 3_300, 1499, 0, false),
    (18, "A post office inside a volcano, four on one sofa.", 73, 540, 599, 1199, true),
    (4, "Racing the length of a kitchen table.", 85, 9_700, 899, 0, false),
    (13, "Crack codes at a masked ball before the music stops.", 82, 12_400, 899, 1799, true),
    (22, "Four cranes, one ship, and very little time.", 94, 15_800, 999, 1999, false),
    (23, "Draw the map of a kitchen, from the inside of a cup.", 89, 1_870, 1299, 0, false),
    (24, "Connect the calls of a small town, and listen in a little.", 92, 7_450, 1499, 0, false),
    (25, "A race for people who dress up as shellfish.", 87, 3_020, 749, 1499, false),
    (26, "One submarine, one keeper, one long winter.", 84, 960, 1699, 0, false),
    (27, "Lend umbrellas to a city where it always rains.", 95, 22_300, 1799, 0, true),
    (28, "Deliver puddings while they are still warm.", 86, 640, 0, 0, false),
    (29, "Untie the harbour before the lamps go out.", 88, 410, 0, 0, false),
];

/// What they answer to these words; with none, their most popular.
pub(crate) fn store(words: &str) -> Vec<AppSummary> {
    let words = words.to_lowercase();
    let price = |cents: u32| format!("${}.{:02}", cents / 100, cents % 100);
    let mut found = Vec::new();
    for (at, about, liked, said, now, usual, proton) in SOLD {
        let (name, stores, ..) = GAMES[at];
        let text = format!("{name} {about}").to_lowercase();
        if !words.split_whitespace().all(|word| text.contains(word)) {
            continue;
        }
        let (source, key) = match stores.trim_start_matches('-').to_lowercase().chars().next() {
            Some('s') => (SourceKind::Steam, (9_000_000 + at).to_string()),
            Some('g') => (SourceKind::Gog, (8_000_000 + at).to_string()),
            Some('e') => (SourceKind::Epic, format!("game{at}")), // (not shown)
            _ => (SourceKind::Flathub, format!("org.example.Game{at}")), // (not shown)
        };
        found.push(AppSummary {
            summary: about.into(),
            rating: Some(Rating { stars: liked as f32 / 20.0, count: said, spread: [0; 5] }),
            price: (source != SourceKind::Flathub).then(|| price(now)),
            discount: (usual > 0).then(|| Discount { percent: ((usual - now) * 100 / usual) as u8, was: price(usual) }),
            categories: vec!["games"],
            through_proton: proton,
            icon_url: Some(format!("shop:{at}")),
            ..AppSummary::new(AppId::new(source, key), name)
        });
    }
    // One that only its maker's launcher has: in no store's list, and found by its words.
    let (name, launcher) = ("Copper Tides", "Marlin Launcher"); // (not shown)
    let text = format!("{name} {launcher}").to_lowercase();
    if !words.is_empty() && words.split_whitespace().all(|word| text.contains(word)) {
        found.push(AppSummary {
            categories: vec!["games"],
            origin: Some(launcher.into()),
            ..AppSummary::new(AppId::new(SourceKind::Launchers, "battle-net/copper-tides"), name)
        });
    }
    // One that is only played in a browser, with a membership.
    let name = "Paper Comets"; // (not shown)
    if !words.is_empty() && words.split_whitespace().all(|word| name.to_lowercase().contains(word)) {
        found.push(AppSummary {
            categories: vec!["games"],
            price: Some("Included with Xbox Game Pass".into()),
            ..AppSummary::new(AppId::new(SourceKind::XboxCloud, "9NBLGGH00001"), name)
        });
    }
    found
}

/// The made-up stores' lists, as the store page asks for them: what is popular at each (of
/// one kind of game, the few that happen to be it), and what is on sale and new.
pub(crate) fn lists(kind: Option<&str>) -> (Vec<Section>, Vec<Section>) {
    let section = |title: &str, apps: Vec<AppSummary>| Section { title: title.into(), apps };
    let mut all = store("");
    if let Some(kind) = kind {
        let mut at = kind.len();
        all.retain(|_| {
            at += 1;
            at % 3 == 0
        });
    }
    let popular = [
        ("Top sellers on Steam", SourceKind::Steam),
        ("Best sellers on GOG", SourceKind::Gog),
        ("Most installed on Flathub", SourceKind::Flathub),
    ]
    .map(|(title, source)| section(title, all.iter().filter(|game| game.id.source == source).cloned().collect()));
    let steam = |from: usize| all.iter().skip(from).filter(|game| game.id.source == SourceKind::Steam);
    let others = match kind {
        Some(_) => Vec::new(),
        None => vec![
            section("On sale", steam(0).filter(|game| game.discount.is_some()).cloned().collect()),
            section("New on Steam", steam(7).cloned().collect()),
            section(
                "Free on Epic right now",
                all.iter().filter(|game| game.id.source == SourceKind::Epic).cloned().map(given_away).collect(),
            ),
        ],
    };
    (popular.into(), others)
}

/// Who can play one of them, and what players call it.
pub(crate) fn extra(id: &AppId) -> crate::front::Extra {
    let who = store("").iter().find(|game| game.id == *id).and_then(|game| made(&game.name)).map_or(0, |made| made.4);
    crate::front::Extra {
        players: players(who),
        tags: TAGS.map(String::from).into(),
        standing: told(id, crumpet_fetch::library::now_unix()).standing,
        ..Default::default()
    }
}

/// As a store shows a game that costs nothing for a few days.
fn given_away(game: AppSummary) -> AppSummary {
    let was = game.price.clone().unwrap_or_default();
    AppSummary { price: Some("Free".into()), discount: Some(Discount { percent: 100, was }), ..game }
}

fn made(name: &str) -> Option<&'static Made> {
    GAMES.iter().find(|made| made.0 == name)
}

fn players(who: u8) -> Players {
    Players { alone: who > 0, others: who > 1, together: who > 1, same_screen: who > 2 }
}

const TAGS: [&str; 6] = ["Relaxing", "Story Rich", "Hand-drawn", "Exploration", "Atmospheric", "Weather"];

/// What the made-up stores and the people who play there say of one of them. (Of the
/// games that are not sold, only that nobody has said anything.)
pub(crate) fn told(id: &AppId, now: u64) -> crate::choose::Told {
    use crumpet_fetch::model::date_from_unix;
    use crumpet_fetch::standing::{Standing, Translated};
    let Some(mut game) = store("").into_iter().find(|game| game.id == *id) else {
        return crate::choose::Told::default();
    };
    game.icon_url = None;
    game.space = Some(3_400_000_000);
    game.controls.gamepad = true;
    let day = |back: u64| date_from_unix((now - back * DAY) as i64);
    let said = |likes: bool, hours: u32, back: u64, text: &str| Review {
        stars: if game.id.source == SourceKind::Steam { 0 } else { 1 + 4 * u8::from(likes) },
        title: match (game.id.source, likes) {
            (SourceKind::Steam, true) => "Recommended",
            (SourceKind::Steam, false) => "Not recommended",
            (_, true) => "Stayed up for it",
            (_, false) => "Not for me",
        }
        .into(),
        text: text.into(),
        author: if game.id.source == SourceKind::Steam { format!("{hours} hours played") } else { "mossfoot".into() },
        date: day(back),
        version: String::new(),
        link: String::new(),
        cut: false,
        language: "en".into(),
    };
    let steam = game.id.source == SourceKind::Steam;
    let who = made(&game.name).map_or(0, |made| made.4);
    let rating = game.rating.unwrap();
    let likes = said(true, 34, 40, "The first hour is slow and I nearly put it down. Then the second storm came in, the radio went quiet, and I understood what the first hour had been teaching me. Every small job you do comes back later as something you are glad you did. It runs well, the controls never got in my way, and it knows when to end.");
    let not = said(false, 6, 12, "Lovely to look at, and I wanted to like it more than I do. By the third evening every day is the same four errands in another order, the map is no help, and saving only happens when you sleep, so a wrong turn costs twenty minutes. Wait for a sale, or for the update they keep promising.");
    let more = [
        said(true, 112, 3, "Played it twice, once alone and once with my sister. Better with my sister."),
        said(true, 9, 70, "Short, kind, and finished in a weekend."),
        said(false, 2, 200, "It would not start until I turned the overlay off."),
    ];
    crate::choose::Told {
        standing: Standing {
            // (The post office has got better since it came out.)
            lately: steam.then(|| Rating {
                stars: if game.name == "Cinder Post" { 4.4 } else { rating.stars - 0.05 },
                count: rating.count / 40 + 12,
                spread: [0; 5],
            }),
            playing: steam.then_some(u64::from(rating.count) / 31),
            players: players(who),
            released: day(420),
            sale_ends: game.discount.as_ref().map(|_| now + 9 * DAY + HOUR),
            language: Some(Translated::Written),
            ..Standing::default()
        },
        proton: if game.through_proton { "Gold".into() } else { String::new() },
        tags: TAGS.map(String::from).into(),
        reviews: [likes.clone(), not.clone()].into_iter().chain(more).collect(),
        sides: [Some(likes), Some(not)],
        pictures: match wide(id) {
            Some(own) => {
                let at: usize = own[5..].parse().unwrap_or(0);
                (0..5).map(|n| format!("inside:{}", (at + n * 3) % GAMES.len())).collect()
            }
            None => Vec::new(),
        },
        elsewhere: Vec::new(),
        game: Some(game),
    }
}

/// The ones like it: whichever come next in the made-up store.
pub(crate) fn alike(id: &AppId) -> crate::alike::Alike {
    let all = store("");
    let at = all.iter().position(|game| game.id == *id).map_or(0, |at| at + 1);
    let games = all.iter().cycle().skip(at).take(6).cloned().collect();
    crate::alike::Alike { games, guessed: id.source == SourceKind::Flathub }
}

/// Where the made-up store has a wide picture of it: Steam and GOG do.
pub(crate) fn wide(id: &AppId) -> Option<String> {
    let at = id.key.parse::<usize>().ok()? % 1_000_000;
    (at < GAMES.len() && at != 14).then(|| format!("wide:{at}"))
}

/// Paint one of its pictures, in the shape a store has it in.
pub(crate) fn picture(address: &str) -> Option<Pixels> {
    let (shape, at) = address.split_once(':')?;
    let (_, _, _, _, _, sky, ground, sun) = *GAMES.get(at.parse::<usize>().ok()?)?;
    let at = at.parse::<f32>().ok()?;
    let (width, height) = match shape {
        "cover" => (300u32, 450u32),
        "wide" => (1440, 465),
        "inside" => (960, 540),
        "shop" => (460, 215),
        _ => (220, 220),
    };
    let part = |colour: u32| [16, 8, 0].map(|by| (colour >> by & 0xff) as f32);
    let (sky, ground, sun) = (part(sky), part(ground), part(sun));
    let mut pixels = Pixels::new(width, height);
    let (w, h) = (width as f32, height as f32);
    let size = w.min(h);
    let centre = (w * (0.3 + 0.4 * (at * 0.37).fract()), h * 0.34);
    for (n, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
        let (x, y) = ((n as u32 % width) as f32, (n as u32 / width) as f32);
        // Hills, nearer ones darker, under a sky that lightens towards them.
        let hill = |k: f32| {
            let along = x / size * (2.2 + k) + at * 1.7 + k * 2.0;
            h * (0.56 + 0.13 * k) + size * 0.07 * (along.sin() + 0.5 * (along * 2.3 + k).sin())
        };
        let mut colour = sky.map(|c| c + (255.0 - c) * 0.35 * (y / h));
        // (An edge is a pixel wide, not a step.)
        let mut lay = |over: [f32; 3], much: f32| {
            let much = much.clamp(0.0, 1.0);
            for (c, o) in colour.iter_mut().zip(over) {
                *c += (o - *c) * much;
            }
        };
        lay(sun, size * 0.15 - (x - centre.0).hypot(y - centre.1));
        for k in 0..3 {
            let shade = 1.0 - 0.26 * k as f32;
            lay(ground.map(|c| c * shade), y - hill(k as f32));
        }
        let [r, g, b] = colour.map(|c| c.round() as u8);
        *pixel = Rgba8Pixel { r, g, b, a: 255 };
    }
    Some(pixels)
}
