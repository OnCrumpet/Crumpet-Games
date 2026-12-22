//! The games' pictures: fetched, kept and made ready away from the interface.

use crate::App;
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub(crate) type Pixels = SharedPixelBuffer<Rgba8Pixel>;

/// What is known of each address: its picture, or that there is none to be had.
#[derive(Default)]
pub(crate) struct Pictures(Mutex<HashMap<String, Option<Pixels>>>);

impl Pictures {
    pub fn get(&self, address: &str) -> Option<Pixels> {
        self.0.lock().unwrap().get(address).cloned().flatten()
    }
    pub fn put(&self, address: &str, pixels: Option<Pixels>) {
        self.0.lock().unwrap().insert(address.to_string(), pixels);
    }
    pub fn asked(&self, address: &str) -> bool {
        self.0.lock().unwrap().contains_key(address)
    }
}

/// A picture to be had: where it is, what it is kept as, and the most it is drawn at.
pub(crate) struct Order {
    pub address: String,
    pub key: String,
    pub most: (u32, u32),
}

impl Order {
    /// A tile's (drawn at up to twice its size, for a dense screen).
    pub fn tile(address: &str, key: String) -> Order {
        Order { address: address.to_string(), key, most: (400, 600) }
    }
    /// Across a page.
    pub fn wide(address: &str, key: String) -> Order {
        Order { address: address.to_string(), key, most: (1920, 1080) }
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
    /// Have these pictures, a few at a time, saying `then` each time one is here.
    pub(crate) fn fetch(self: &Arc<Self>, orders: Vec<Order>, then: impl Fn(&Arc<App>, &str) + Send + Sync + 'static) {
        let orders: Vec<Order> = orders
            .into_iter()
            .filter(|order| !order.address.is_empty() && !self.pictures.asked(&order.address))
            .collect();
        for order in &orders {
            self.pictures.put(&order.address, None);
        }
        if self.inline {
            for order in &orders {
                self.pictures.put(&order.address, self.picture_now(order));
                then(self, &order.address);
            }
            return;
        }
        let (orders, then) = (Arc::new(Mutex::new(orders.into_iter())), Arc::new(then));
        let many = orders.lock().unwrap().len().min(4);
        for _ in 0..many {
            let (app, orders, then) = (self.clone(), orders.clone(), then.clone());
            std::thread::spawn(move || loop {
                let Some(order) = orders.lock().unwrap().next() else { return };
                if let Some(pixels) = app.picture_now(&order) {
                    app.pictures.put(&order.address, Some(pixels));
                    then(&app, &order.address);
                }
            });
        }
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
        let kept = crumpet_fetch::icons::fetch_picture(http.as_ref(), &dir, &order.key, &order.address, MOST_BYTES);
        read(&kept.ok()??, order.most)
    }
}
