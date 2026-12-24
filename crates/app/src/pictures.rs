//! The games' pictures: fetched, kept and made ready away from the interface.

use crate::App;
use crumpet_fetch::icons;
use crumpet_fetch::model::AppId;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub(crate) type Pixels = SharedPixelBuffer<Rgba8Pixel>;

/// The most kept in memory at once. (A cover is a third of a megabyte on a plain screen
/// and over one on a dense one: several windows full of either.)
const MOST_KEPT: usize = 128 * 1024 * 1024;
/// A small window needs fewer to scroll back and forth without fetching them again: this
/// many times what fills it, and no fewer than the least.
const WINDOWS_KEPT: usize = 6;
const LEAST_KEPT: usize = 48 * 1024 * 1024;
/// How many may wait their turn. More than a window shows, so what is let go is only what
/// the person has scrolled past.
const MOST_WAITING: usize = 300;
/// How many are fetched at once.
const HANDS: usize = 4;

/// The pictures asked for: here, on their way, or not to be had.
#[derive(Default)]
pub(crate) struct Pictures(Mutex<Shelves>);

#[derive(Default)]
struct Shelves {
    /// The most kept, once it is known how large the window is.
    most: Option<usize>,
    /// By address: the picture, or that it was asked for and is not here (yet).
    known: HashMap<String, Known>,
    /// The newest last, and fetched first: what the person looks at now.
    waiting: Vec<Order>,
    hands: usize,
    bytes: usize,
    /// Counts looks, for which picture was looked at longest ago.
    clock: u64,
}

#[derive(Default)]
struct Known {
    pixels: Option<Pixels>,
    looked: u64,
}

impl Pictures {
    pub fn get(&self, address: &str) -> Option<Pixels> {
        let mut shelves = self.0.lock().unwrap();
        shelves.clock += 1;
        let now = shelves.clock;
        let known = shelves.known.get_mut(address)?;
        known.looked = now;
        known.pixels.clone()
    }

    /// Keep it, and let go of those looked at longest ago where there are too many. One let
    /// go is asked for again when it is next shown, and is then on the disk already.
    pub fn put(&self, address: &str, pixels: Option<Pixels>) {
        let mut shelves = self.0.lock().unwrap();
        shelves.clock += 1;
        let looked = shelves.clock;
        shelves.bytes += size(&pixels);
        let before = shelves.known.insert(address.to_string(), Known { pixels, looked });
        shelves.bytes -= before.map_or(0, |known| size(&known.pixels));
        while shelves.bytes > shelves.most.unwrap_or(MOST_KEPT) {
            let kept = shelves.known.iter().filter(|(of, known)| known.pixels.is_some() && *of != address);
            let Some(oldest) = kept.min_by_key(|(_, known)| known.looked).map(|(of, _)| of.clone()) else { break };
            let gone = shelves.known.remove(&oldest);
            shelves.bytes -= gone.map_or(0, |known| size(&known.pixels));
        }
    }

    /// The window is this large, in dots.
    pub fn shown_in(&self, window: slint::PhysicalSize) {
        let filled = window.width as usize * window.height as usize * std::mem::size_of::<Rgba8Pixel>();
        self.0.lock().unwrap().most = Some((WINDOWS_KEPT * filled).clamp(LEAST_KEPT, MOST_KEPT));
    }

    /// Put it in the line, unless it was asked for before. `true` when another hand should
    /// start on the line.
    fn queue(&self, order: Order) -> bool {
        let mut shelves = self.0.lock().unwrap();
        if order.address.is_empty() || shelves.known.contains_key(&order.address) {
            return false;
        }
        shelves.known.insert(order.address.clone(), Known::default());
        shelves.waiting.push(order);
        if shelves.waiting.len() > MOST_WAITING {
            let passed = shelves.waiting.remove(0);
            shelves.known.remove(&passed.address);
        }
        let more = shelves.hands < HANDS;
        shelves.hands += usize::from(more);
        more
    }

    /// The next one to fetch; with none left, this hand is done.
    fn next(&self) -> Option<Order> {
        let mut shelves = self.0.lock().unwrap();
        let next = shelves.waiting.pop();
        shelves.hands -= usize::from(next.is_none());
        next
    }
}

fn size(pixels: &Option<Pixels>) -> usize {
    pixels.as_ref().map_or(0, |pixels| pixels.as_bytes().len())
}

/// A picture to be had: where it is, what it is kept as, and the most it is drawn at.
#[derive(Debug, Clone)]
pub(crate) struct Order {
    pub address: String,
    pub key: String,
    pub most: (u32, u32),
    /// This very picture. Otherwise a larger one of the same game will do, and a wide one
    /// for a tall one: right for a logo, wrong for a cover.
    pub exactly: bool,
    /// The game itself, where its store has not said yet whether it has a cover: it is asked,
    /// and `address` is what will do if not.
    pub of: Option<AppId>,
}

impl Order {
    /// A tile's, on a screen with this many dots to a pixel.
    pub fn tile(address: &str, key: String, scale: f32) -> Order {
        let dots = |pixels: f32| (pixels * scale.clamp(1.0, 4.0)).ceil() as u32;
        Order { address: address.to_string(), key, most: (dots(240.0), dots(360.0)), exactly: false, of: None }
    }
    /// A store's own, on a card or a row.
    pub fn shop(address: &str, key: String, scale: f32) -> Order {
        let most = (420.0 * scale.clamp(1.0, 4.0)).ceil() as u32;
        Order { most: (most, most), ..Order::tile(address, key, scale) }
    }
    /// Across a page.
    pub fn wide(address: &str, key: String) -> Order {
        Order { address: address.to_string(), key, most: (1920, 1080), exactly: true, of: None }
    }
}

/// The biggest file a store's picture is taken at.
const MOST_BYTES: u64 = 8 * 1024 * 1024;

/// Read, and made no larger than it is drawn: whole, in its own shape.
fn read(path: &std::path::Path, most: (u32, u32)) -> Option<Pixels> {
    let picture = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let picture = match picture.width() > most.0 || picture.height() > most.1 {
        true => picture.resize(most.0, most.1, image::imageops::FilterType::Triangle),
        false => picture,
    };
    let picture = picture.to_rgba8();
    Some(Pixels::clone_from_slice(picture.as_raw(), picture.width(), picture.height()))
}

impl App {
    /// The picture, where it is here. Where it is not, it is fetched, and every card it is
    /// for is told when it comes (`picture_came`).
    pub(crate) fn picture(self: &Arc<Self>, order: Order) -> Option<Pixels> {
        if let Some(pixels) = self.pictures.get(&order.address) {
            return Some(pixels);
        }
        if self.inline {
            let pixels = self.picture_now(&order);
            self.pictures.put(&order.address, pixels.clone());
            return pixels;
        }
        if self.pictures.queue(order) {
            let app = self.clone();
            std::thread::spawn(move || {
                while let Some(order) = app.pictures.next() {
                    if let Some(pixels) = app.picture_now(&order) {
                        app.pictures.put(&order.address, Some(pixels));
                        app.show(move |app, ui| app.picture_came(ui, &order.address));
                    }
                }
            });
        }
        None
    }

    /// The picture, fetched here and now.
    pub(crate) fn picture_now(&self, order: &Order) -> Option<Pixels> {
        if self.demo {
            return crate::demo::picture(&order.address);
        }
        // (An app of Flathub's has its icon on this device already.)
        if order.address.starts_with('/') {
            return read(&PathBuf::from(&order.address), order.most);
        }
        let (http, dir) = (self.catalog.http(), self.dirs.cache.join("icons"));
        let cover = order.of.as_ref().and_then(|id| {
            let poster = self.catalog.page_art(id).poster?;
            let key = format!("{}-games-cover", icons::app_key(id));
            read(&icons::fetch_exactly(http.as_ref(), &dir, &key, &poster, MOST_BYTES).ok()??, order.most)
        });
        if cover.is_some() {
            return cover;
        }
        let fetch = if order.exactly { icons::fetch_exactly } else { icons::fetch_picture };
        let kept = fetch(http.as_ref(), &dir, &order.key, &order.address, MOST_BYTES);
        read(&kept.ok()??, order.most)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(address: &str) -> Order {
        Order::tile(address, address.to_string(), 1.0)
    }

    #[test]
    fn what_was_looked_at_longest_ago_is_let_go_first() {
        let pictures = Pictures::default();
        // A quarter of the most each, and a little: three fit.
        let big = || Some(Pixels::new(1024, (MOST_KEPT / 4 / 4096 + 1) as u32));
        for address in ["a", "b", "c"] {
            pictures.put(address, big());
        }
        assert!(pictures.get("a").is_some());
        pictures.put("d", big());
        let here: Vec<bool> = ["a", "b", "c", "d"].map(|of| pictures.get(of).is_some()).into();
        assert_eq!(here, [true, false, true, true]);
        assert!(pictures.queue(order("b")), "one let go can be asked for again");
        // The same one put again is counted once.
        pictures.put("d", big());
        assert!(pictures.get("a").is_some());
    }

    #[test]
    fn a_small_window_keeps_fewer_and_a_large_one_no_more_than_the_most() {
        // How many of the largest covers there are after many were looked at.
        let kept = |width, height| {
            let pictures = Pictures::default();
            pictures.shown_in(slint::PhysicalSize::new(width, height));
            let cover = Pixels::new(240, 360);
            (0..500).for_each(|n| pictures.put(&n.to_string(), Some(cover.clone())));
            (0..500).filter(|n| pictures.get(&n.to_string()).is_some()).count()
        };
        let bytes = 240 * 360 * 4;
        assert_eq!(kept(1280, 820), LEAST_KEPT / bytes);
        assert_eq!(kept(3840, 2160), MOST_KEPT / bytes);
        let between = kept(2560, 1440);
        assert!(LEAST_KEPT / bytes < between && between < MOST_KEPT / bytes);
        assert_eq!(kept(0, 0), LEAST_KEPT / bytes, "a window not yet on screen");
    }

    #[test]
    fn the_newest_is_fetched_first_and_what_was_scrolled_past_is_dropped() {
        let pictures = Pictures::default();
        for n in 0..=MOST_WAITING {
            assert_eq!(pictures.queue(order(&n.to_string())), n < HANDS, "no more hands than that");
        }
        assert!(!pictures.queue(order("5")), "asked for once");
        assert_eq!(pictures.next().unwrap().address, MOST_WAITING.to_string());
        pictures.queue(order("0"));
        assert_eq!(pictures.next().unwrap().address, "0", "dropped, and asked for again");
        while pictures.next().is_some() {}
        assert!(pictures.queue(order("new")), "a hand that is done is replaced");
    }
}
