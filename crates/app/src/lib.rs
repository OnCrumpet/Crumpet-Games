//! Crumpet Games: every game a person has in one library, whichever store it came from,
//! and help choosing the next one.
//!
//! Crumpet Fetch decides (what is owned, what is installed, what runs here, how it is
//! started); this shows it. What Crumpet Games shares with Crumpet Market on screen is
//! Crumpet Kit's.

use crumpet_fetch::catalog::Catalog;
use crumpet_fetch::dirs::Dirs;
use crumpet_fetch::games::{Game, Order, Wanted};
use crumpet_fetch::library::{Files, Library, Opened};
use crumpet_fetch::model::SourceKind;
use crumpet_fetch::parental::Family;
use crumpet_fetch::platform::{Os, Platform};
use crumpet_fetch::switches::Switches;
use crumpet_fetch_accounts::secrets::Keeper;
use crumpet_fetch_install::sign_in::Shop;
use settings::Settings;
use slint::{ComponentHandle, SharedString};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

slint::include_modules!();

mod accounts;
mod add_ons;
mod adults;
mod alike;
#[cfg(target_os = "android")]
mod android;
mod choose;
mod compare;
mod cores;
mod demo;
mod family;
mod find;
mod fonts;
mod front;
mod gate;
mod gifts;
mod i18n;
mod installing;
mod marks;
pub mod others;
mod pc;
mod pictures;
mod play;
mod retro;
mod settings;
mod shelf;
mod sofa;
mod sounds;
mod strength;
mod welcome;

/// The stores games are looked for in: those with games for this device.
pub(crate) const fn stores(os: Os) -> &'static [SourceKind] {
    match os {
        Os::Android => &[SourceKind::GooglePlay, SourceKind::FDroid],
        _ => &[
            SourceKind::Steam,
            SourceKind::Gog,
            SourceKind::Epic,
            SourceKind::Launchers,
            SourceKind::Flathub,
            SourceKind::FreeToGame,
        ],
    }
}

/// Where what other players made for a game is from. Neither is looked for games in.
const ADD_ONS: [SourceKind; 2] = [SourceKind::AddOns, SourceKind::GitHub];

/// What the library is made of: those, the person's own files, and what other programs or
/// stores put on the device. (On Android, also the games that came from neither store, and
/// those the person has at Steam.)
pub(crate) const fn shelves(os: Os) -> &'static [SourceKind] {
    match os {
        Os::Android => &[SourceKind::GooglePlay, SourceKind::FDroid, SourceKind::Own, SourceKind::Steam],
        _ => &[
            SourceKind::Steam,
            SourceKind::Gog,
            SourceKind::Epic,
            SourceKind::Flathub,
            SourceKind::Itch,
            SourceKind::Amazon,
            SourceKind::Elsewhere,
            SourceKind::GooglePlay,
            SourceKind::FDroid,
            SourceKind::Retro,
        ],
    }
}

/// Is this one offered as a choice only while there is a game of it?
pub(crate) fn only_with_games(os: Os, shelf: SourceKind) -> bool {
    use SourceKind::{Amazon, Elsewhere, FDroid, GooglePlay, Itch, Retro, Steam};
    matches!(shelf, Retro | Elsewhere | Amazon | Itch) || (os == Os::Android && shelf == Steam)
        // (Android games are on a computer only where the person had Market put some there.)
        || (os != Os::Android && matches!(shelf, GooglePlay | FDroid))
}

/// Is all this store has free, though it names no price?
pub(crate) fn always_free(store: SourceKind) -> bool {
    matches!(store, SourceKind::Flathub | SourceKind::FDroid | SourceKind::FreeToGame | SourceKind::AddOns)
}

/// How it was started.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Made-up games and stores: nothing of this device is read or written.
    pub demo: bool,
    /// Where to open: `play`, `library`, `store`, `settings`, `store:words to look for`,
    /// `game:steam:620`, `type:` for the TV's keyboard, or a step of the first start, which
    /// the made-up games otherwise go without: `welcome` for its notice, `family` for what
    /// Android is asked.
    pub page: String,
    pub size: Option<(u32, u32)>,
    /// Take a picture of the window here, once it has settled, and end.
    pub screenshot: Option<PathBuf>,
    pub light: Option<bool>,
    pub language: Option<String>,
    /// `desk` or `tv`, whatever the device is and Settings say.
    pub layout: Option<String>,
    /// Do everything on one thread, one thing after another, so that a test sees what
    /// each press led to.
    pub inline: bool,
    /// The folders to keep things in, where they are not those of a user of a computer.
    pub dirs: Option<Dirs>,
    /// In a demonstration, other computers than the usual made-up one.
    pub others: Option<others::MadeUp>,
}

impl Options {
    pub fn from_args(args: impl Iterator<Item = String>) -> Result<Options, String> {
        let mut options = Options::default();
        let mut args = args;
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or(format!("{arg} needs a value")); // (not shown)
            match arg.as_str() {
                "--demo" => options.demo = true,
                "--light" => options.light = Some(true),
                "--dark" => options.light = Some(false),
                "--page" => options.page = value()?,
                "--layout" => options.layout = Some(value()?),
                "--lang" => options.language = Some(value()?),
                "--screenshot" => options.screenshot = Some(value()?.into()),
                "--size" => {
                    let size = value()?;
                    let parts = size.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                    let parts = parts.ok_or(format!("not a size: {size}")); // (not shown)
                    options.size = Some(parts?);
                }
                other => return Err(format!("unknown option {other}")), // (not shown)
            }
        }
        Ok(options)
    }
}

/// Everything behind the window.
pub(crate) struct App {
    ui: slint::Weak<AppWindow>,
    /// How it was started, to start it again when family mode changes (see `family.rs`):
    /// this one is `over` then, and shows nothing more.
    options: Options,
    over: std::sync::atomic::AtomicBool,
    demo: bool,
    /// What was switched off as this one started.
    switches: Switches,
    inline: bool,
    catalog: Catalog,
    dirs: Dirs,
    platform: Platform,
    files: Files,
    /// The library Crumpet's apps share: as it is here, and as the file last was.
    library: Mutex<(Library, Library)>,
    /// Why the library's file could not be read, where it could not: it is then left alone.
    unreadable: Option<String>,
    /// Family mode and the PIN, as last read: another Crumpet app may change them.
    family: Mutex<Family>,
    gates: gate::Gates,
    /// Which of the person's games are for adults, as far as their stores were asked.
    adults: Mutex<adults::Adults>,
    settings: Mutex<Settings>,
    /// Their file is there and could not be read: it is then left alone too.
    settings_unread: bool,
    /// What to say of files that were damaged or could not be read.
    damaged: Vec<String>,
    sounds: sounds::Sounds,
    /// A store's sign-in page, while one is open.
    window: crumpet_fetch_accounts::window::SignInWindow,
    /// Steam is being asked to take away the key of an account that was signed out of here.
    key_going: std::sync::atomic::AtomicBool,
    /// The games that are being started, where that takes a moment.
    opening: Mutex<std::collections::HashSet<String>>,
    /// Counts sign-ins to a store, so that one stopped is let go; and those to Steam, which
    /// end the taking away of a key.
    asked_in: std::sync::atomic::AtomicUsize,
    steam_asked: std::sync::atomic::AtomicUsize,
    /// The sign-in that is under way, and how the person is doing it.
    signing: Mutex<Option<(Shop, SigningIn)>>,
    /// When Epic was last asked what the person owns there.
    owned_asked: Mutex<Option<std::time::Instant>>,
    /// What the code on screen says, for the Steam app on this same device.
    steam_address: Mutex<String>,
    asked_layout: Option<String>,
    asked_light: Option<bool>,
    /// How large the system draws, while the TV layout is drawn its own way.
    own_scale: Mutex<Option<f32>>,
    /// Counts games gone past in the TV layout, so that only one rested on is shown whole.
    peeks: std::sync::atomic::AtomicUsize,
    typing: Mutex<sofa::Typing>,
    keeper: Arc<Keeper>,
    gog_play: crumpet_fetch_install::gog_play::GogPlay,
    /// The person's other computers, and what each has ready.
    others: Option<Arc<dyn crumpet_fetch_install::servers::others::Others>>,
    elsewhere: Mutex<others::Known>,
    /// Every game the person has, by name.
    games: Mutex<Vec<Game>>,
    wanted: Mutex<(Wanted, Order)>,
    /// Which of the library's chips for marks and lists is on.
    marked: Mutex<Option<marks::Chip>>,
    /// The stores its games can be narrowed to.
    shelves: Mutex<Vec<SourceKind>>,
    /// What a game to play is picked by.
    picking: Mutex<marks::Picking>,
    retro: Mutex<retro::Retro>,
    pictures: pictures::Pictures,
    /// What there is a newer version of, to play those with.
    newer_cores: Mutex<cores::NewerCores>,
    /// What was found on the store page.
    found: Mutex<Vec<crumpet_fetch::model::AppSummary>>,
    /// Games like the one whose page is open, and the pages it was opened from.
    alike: Mutex<alike::Alike>,
    /// What there is to add to it.
    add_ons: Mutex<add_ons::AddOns>,
    trail: Mutex<Vec<alike::Page>>,
    /// The words it was found with.
    looked_for: Mutex<String>,
    /// The store page as it opens.
    front: Mutex<front::Front>,
    /// What was learnt of the games on it, one by one.
    extras: Mutex<std::collections::HashMap<crumpet_fetch::model::AppId, front::Extra>>,
    /// What the stores give away just now, and which time it was asked.
    gifts: Mutex<Vec<crumpet_fetch::giveaways::Giveaway>>,
    gift_turn: std::sync::atomic::AtomicUsize,
    /// Whether nothing at all came the last time: it is asked again sooner.
    gifts_missed: std::sync::atomic::AtomicBool,
    /// What was found out of the game whose page is open, beside what its store says.
    looked: Mutex<strength::Looked>,
    /// What is known of the game whose page is open.
    told: Mutex<choose::Told>,
    /// Keys pressed while an arrow is being followed.
    waiting: Mutex<std::collections::VecDeque<slint::SharedString>>,
    /// Counts games asked about, so that an answer about an earlier one is let go.
    asked: std::sync::atomic::AtomicUsize,
    /// Counts looks at what games there are, so that an answer to an older one is let go.
    looks: std::sync::atomic::AtomicUsize,
    /// It is being looked whether anything changed while another window was in front.
    looking_again: std::sync::atomic::AtomicBool,
    /// Whether a look at where the keyboard is has been asked for.
    minding: std::sync::atomic::AtomicBool,
    /// Counts searches, so that an answer to an older one is let go.
    search: std::sync::atomic::AtomicUsize,
    /// What is being installed or taken off.
    installs: Arc<installing::Installs>,
    /// The one that took this one's place when family mode changed (see `family.rs`).
    next: Mutex<Option<Arc<App>>>,
    /// Counts notices, so that a line goes away only if it is still the one shown.
    notices: std::sync::atomic::AtomicUsize,
}

pub fn run(options: Options) -> Result<(), Box<dyn std::error::Error>> {
    // One window at a time: two would write over each other's settings, and the marks and
    // lists in them. (Not a demonstration, which has files of its own, nor a picture.)
    #[cfg(not(target_os = "android"))]
    let heard = {
        use crumpet_kit::instance::{claim, Claim};
        let dirs = options.dirs.clone().unwrap_or_else(Dirs::for_current_user);
        match options.demo || options.screenshot.is_some() {
            true => None,
            false => match claim(&dirs.cache, "crumpet-games", &options.page) {
                // (At once: the window takes longer than a second start waits for its answer.)
                Claim::First(listening) => listening.map(crumpet_kit::instance::listen),
                Claim::Second => return Ok(()),
            },
        }
    };
    #[cfg(not(target_os = "android"))]
    let note = heard.as_ref().map(|_| {
        let dirs = options.dirs.clone().unwrap_or_else(Dirs::for_current_user);
        crumpet_kit::instance::note(&dirs.cache, "crumpet-games") // (not shown)
    });
    let ui = open(&options)?;
    #[cfg(not(target_os = "android"))]
    {
        if let Some(heard) = heard {
            let window = ui.as_weak();
            std::thread::spawn(move || {
                for page in heard {
                    let _ = window.upgrade_in_event_loop(move |ui| come_forward(&ui, &page));
                }
            });
        }
        // Closing the window ends the program, and that must not cut off what is being
        // installed: the system's package manager, stopped half way, can leave it broken.
        let weak = ui.as_weak();
        ui.window().on_close_requested(move || {
            let running = RUNNING.lock().unwrap().upgrade();
            match weak.upgrade().zip(running).is_some_and(|(ui, app)| app.stays_open(&ui)) {
                true => slint::CloseRequestResponse::KeepWindowShown,
                false => slint::CloseRequestResponse::HideWindow,
            }
        });
        // Something may have been installed, or signed in to, in another window.
        use slint::winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor};
        ui.window().on_winit_window_event(|_, event| {
            if let WindowEvent::Focused(true) = event {
                come_back();
            }
            EventResult::Propagate
        });
    }
    // A controller's arrows, OK and Back are a keyboard's: `main.slint` says where they go.
    // (Android makes keys of them itself.)
    #[cfg(not(target_os = "android"))]
    crumpet_kit::gamepad::listen(&ui, |ui: &AppWindow| ui.global::<Store>().get_gamepad().then_some(true));
    let timer = options.screenshot.clone().map(|path| take_picture(&ui, path));
    let ran = ui.run();
    #[cfg(not(target_os = "android"))]
    if let Some(note) = note {
        let _ = std::fs::remove_file(note);
    }
    ran?;
    drop(timer);
    Ok(())
}

/// It was started again while it is running: here is its window, at the page asked for.
/// [On Wayland a window may only ask to be noticed, not bring itself forward; how a desktop
/// shows that was not tried.]
#[cfg(not(target_os = "android"))]
fn come_forward(ui: &AppWindow, page: &str) {
    use slint::winit_030::{winit::window::UserAttentionType, WinitWindowAccessor};
    let _ = ui.show();
    ui.window().set_minimized(false);
    ui.window().with_winit_window(|window| {
        window.focus_window();
        window.request_user_attention(Some(UserAttentionType::Informational));
    });
    let running = RUNNING.lock().unwrap().upgrade();
    if let Some(app) = running.filter(|_| !page.is_empty()) {
        app.called_to(page);
    }
}

/// The person has come back to the window.
fn come_back() {
    let running = RUNNING.lock().unwrap().upgrade();
    if let Some(app) = running {
        app.come_back();
    }
}

/// What is running, to tell that the person has come back to it. (On Android, left and
/// opened again, it may be started afresh in the same process; and it begins anew when
/// family mode changes.)
static RUNNING: Mutex<std::sync::Weak<App>> = Mutex::new(std::sync::Weak::new());

/// Where Android starts it.
#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: slint::android::AndroidApp) {
    use slint::android::android_activity::{MainEvent, PollEvent};
    let internal = app.internal_data_path().unwrap_or_else(std::env::temp_dir);
    android::remember(&app);
    // A TV by Android's own word, before the layout is chosen from it.
    crumpet_fetch::platform::android_says_tv(android::is_tv(&app));
    // (Without Google Play on it, a device is not shown its games.)
    crumpet_fetch::platform::android_says_device(android::features(), android::has("com.android.vending"));
    // Come back to from another app, a store for one: a game may have been installed there,
    // or removed. (Android says so as it starts, too, before there is anything to ask.)
    let listener = |event: &PollEvent| {
        if let PollEvent::Main(MainEvent::GainedFocus) = event {
            come_back();
        }
    };
    slint::android::init_with_event_listener(app, listener).expect("Slint Android backend failed to start"); // (not shown)
    let dirs = Dirs {
        downloads: internal.join("downloads"),
        applications: internal.join("apps"),
        menu: internal.join("menu"),
        flatpak: internal.join("flatpak-program"),
        elevate: internal.join("elevate-program"),
        terminal: None,
        flatpak_roots: Vec::new(),
        programs: Vec::new(),
        cache: internal.join("cache"),
        config: internal.join("config"),
        desktop: None,
    };
    if let Err(e) = run(Options { dirs: Some(dirs), ..Options::default() }) {
        eprintln!("crumpet-games: {e}");
    }
}

/// Show an address: in the browser, or in the app it belongs to.
pub(crate) fn open_address(address: &str) -> crumpet_fetch::Result<()> {
    #[cfg(target_os = "android")]
    return android::view(address);
    #[cfg(not(target_os = "android"))]
    crumpet_fetch_install::install::open_url(address)
}

/// The window, ready to be shown.
pub fn open(options: &Options) -> Result<AppWindow, Box<dyn std::error::Error>> {
    start(options).map(|(ui, _)| ui)
}

fn start(options: &Options) -> Result<(AppWindow, Arc<App>), Box<dyn std::error::Error>> {
    // Before the window: its texts are put in the language as it is made.
    let ui = AppWindow::new()?;
    fonts::carry();
    if let Some((width, height)) = options.size {
        ui.window().set_size(slint::LogicalSize::new(width as f32, height as f32));
    }
    let app = begin(&ui, options, None);
    app.finish_signing_out(&ui);
    app.forget_amazon();
    app.ask_what_is_owned();
    // (Where that is still to be asked, looking begins with the answer.)
    if !app.asks_about_family() {
        app.look();
        app.go_to(&options.page);
    }
    Ok((ui, app))
}

/// Everything behind the window, put there for the first time or in place of the one
/// `before`. What it has is not looked for yet.
fn begin(ui: &AppWindow, options: &Options, before: Option<&App>) -> Arc<App> {
    let dirs = App::folders(options);
    let files = Files::of(&dirs.config, "games", options.demo); // (not shown)
    let (mut settings, opened) = Settings::open(&files.settings);
    if options.demo {
        settings.said = demo::said();
        settings.welcomed = options.page != "welcome"; // (not shown)
    }
    let language = options.language.clone().unwrap_or_else(|| i18n::chosen(&settings.language));
    i18n::set_language(&language);
    let _ = slint::select_bundled_translation(i18n::language());
    // (What is being installed goes on, whatever begins anew.)
    let installs = before.map(|before| before.installs.clone()).unwrap_or_default();
    let app = App::new(ui, options, dirs, files, (settings, opened), installs);
    if let Some(before) = before {
        *app.own_scale.lock().unwrap() = *before.own_scale.lock().unwrap();
        *before.next.lock().unwrap() = Some(app.clone());
    }
    // (Tests, which do all at once, run side by side.)
    if !options.inline {
        *RUNNING.lock().unwrap() = Arc::downgrade(&app);
    }
    wire(ui, &app);
    ui.global::<Theme>().set_jam(true);
    ui.global::<Store>().set_device_name(i18n::tr(app.platform.friendly()).into());
    ui.global::<Store>().set_android(app.platform.os == Os::Android);
    ui.global::<Store>().set_handheld(app.platform.friendly() == "This handheld"); // (not shown)
    app.show_kinds(ui);
    app.show_settings(ui);
    app.show_welcome(ui);
    app.show_layout(ui);
    if !app.damaged.is_empty() {
        app.say(ui, &app.damaged.join("\n"), true);
    }
    app
}

impl App {
    /// The folders of whoever is using the device; a demonstration has its own.
    fn folders(options: &Options) -> Dirs {
        let mut dirs = options.dirs.clone().unwrap_or_else(Dirs::for_current_user);
        if options.demo {
            // Nothing real is read: not the settings, nor the device's own Flatpaks. (And
            // each is as the first was. Tests run side by side in one process, each on a
            // thread of its own: with one folder for them all, one took another's away.)
            let own = format!("crumpet-games-demo-{}-{:?}", std::process::id(), std::thread::current().id()); // (not shown)
            let own = std::env::temp_dir().join(own);
            dirs.config = own.join("config");
            dirs.cache = own.join("cache");
            dirs.applications = own.join("apps");
            dirs.flatpak_roots = Vec::new();
        }
        dirs
    }

    fn new(
        ui: &AppWindow,
        options: &Options,
        dirs: Dirs,
        files: Files,
        settings: (Settings, Opened),
        installs: Arc<installing::Installs>,
    ) -> Arc<App> {
        use crumpet_fetch_accounts::secrets;
        let platform = Platform::detect();
        let (library, opened) = accounts::open_library(&files.library, options.demo);
        // Family mode is chosen once, for every Crumpet app.
        let family = Family::open_told(&files.library);
        let (retro, own) = retro::Retro::open(&files.library, &settings.0.retro_folders);
        let damaged = accounts::told_of(&settings.1, &opened, &own, &family);
        let family = family.0;
        let unreadable = match opened {
            Opened::Unreadable(why) => Some(why),
            _ => None,
        };
        let on_disk = library.clone();
        // The sign-ins made in Crumpet Market are these too: one library, one keyring.
        let vault = if options.demo || library.sign_ins.keys_id.is_empty() {
            Arc::new(secrets::FileVault::new(dirs.config.join("secrets.json"))) as Arc<dyn secrets::Vault>
        } else {
            secrets::open(&dirs.config, &library.sign_ins.keys_id)
        };
        let keeper = Arc::new(Keeper::new(vault));
        // Into a copy, which is let go: what the keyring holds must never reach the library
        // file, and all that is wanted of it here is GOG's key, asked for when a game starts.
        keeper.fill(&mut library.sign_ins.clone(), secrets::AT_START);
        let mut catalog = match options.demo {
            true => Catalog::demo(platform.clone()),
            false => {
                let country = crumpet_fetch::region::from_env().unwrap_or_else(|| "US".to_string()); // (not shown)
                Catalog::live_for(platform.clone(), None, &dirs, &country)
            }
        };
        // (What the person switched off, in whichever Crumpet app, is off here too.)
        let switches = Switches::look(&files.library);
        let off = if options.demo { Vec::new() } else { switches.disabled() };
        catalog.ask_protondb(options.demo || switches.asks(crumpet_fetch::switches::PROTONDB));
        let not_here = |kind: &SourceKind| !stores(platform.os).contains(kind) && !ADD_ONS.contains(kind);
        catalog.only_add_ons = ADD_ONS.to_vec();
        catalog.disabled = catalog.available_sources().into_iter().filter(not_here).chain(off).collect();
        catalog.set_parental(family.policy());
        catalog.set_language(i18n::language());
        catalog.use_flatpak(dirs.flatpak_roots.clone(), i18n::language());
        crumpet_fetch::source::steam::speak(i18n::language());
        Arc::new(App {
            ui: ui.as_weak(),
            options: options.clone(),
            over: Default::default(),
            demo: options.demo,
            switches,
            inline: options.inline,
            gog_play: crumpet_fetch_install::gog_play::GogPlay::new(&dirs),
            library: Mutex::new((library, on_disk)),
            unreadable,
            family: Mutex::new(family),
            gates: Default::default(),
            adults: Mutex::default(),
            settings: Mutex::new(settings.0),
            settings_unread: matches!(settings.1, Opened::Unreadable(_)),
            damaged,
            sounds: sounds::Sounds::new(options.inline || options.screenshot.is_some()),
            window: Default::default(),
            key_going: Default::default(),
            opening: Default::default(),
            asked_in: Default::default(),
            steam_asked: Default::default(),
            signing: Default::default(),
            owned_asked: Default::default(),
            steam_address: Default::default(),
            asked_layout: options.layout.clone(),
            asked_light: options.light,
            own_scale: Mutex::default(),
            peeks: Default::default(),
            typing: Mutex::default(),
            others: others::of(&platform, &dirs, options),
            elsewhere: Mutex::default(),
            keeper,
            catalog,
            dirs,
            platform,
            files,
            games: Mutex::default(),
            wanted: Mutex::default(),
            marked: Mutex::default(),
            shelves: Mutex::default(),
            picking: Mutex::default(),
            retro: Mutex::new(retro),
            pictures: Default::default(),
            newer_cores: Mutex::default(),
            found: Mutex::default(),
            alike: Mutex::default(),
            add_ons: Mutex::default(),
            trail: Mutex::default(),
            looked_for: Mutex::default(),
            front: Mutex::default(),
            extras: Mutex::default(),
            gifts: Mutex::default(),
            gift_turn: Default::default(),
            gifts_missed: Default::default(),
            looked: Mutex::default(),
            told: Mutex::default(),
            waiting: Mutex::default(),
            asked: Default::default(),
            looks: Default::default(),
            looking_again: Default::default(),
            minding: Default::default(),
            search: Default::default(),
            installs,
            next: Mutex::default(),
            notices: Default::default(),
        })
    }

    /// Crumpet's apps have nothing to do with Amazon's games any more: a sign-in made in an
    /// earlier Crumpet Market is taken back, once.
    fn forget_amazon(&self) {
        #[cfg(not(target_os = "android"))]
        if !self.demo && self.unreadable.is_none() {
            let library = self.library.lock().unwrap().0.clone();
            crumpet_fetch_install::nile::forget_amazon(&self.dirs, &self.files.library, &library, &self.keeper, |_| ());
        }
    }

    /// May this place be asked about games? (What the person said in any Crumpet app counts,
    /// also while this one is open.)
    pub(crate) fn asks(&self, place: &str) -> bool {
        self.demo || Switches::look(&self.files.library).asks(place)
    }

    /// Was a store, or a place that is asked, switched on or off since, in another Crumpet app?
    pub(crate) fn other_switches(&self) -> bool {
        let now = Switches::look(&self.files.library);
        // (Those this app has a use for. The others it asks about are read as they are asked.)
        let used = stores(self.platform.os).iter().chain(&ADD_ONS);
        used.into_iter().any(|kind| now.source_on(*kind) != self.switches.source_on(*kind))
            || now.asks(crumpet_fetch::switches::PROTONDB) != self.switches.asks(crumpet_fetch::switches::PROTONDB)
    }

    /// What another Crumpet app wrote to the library since it was last read: a game
    /// installed there, or a store signed in to or out of.
    pub(crate) fn catch_up(&self) {
        if !self.demo {
            let mut library = self.library.lock().unwrap();
            let (mine, was) = &mut *library;
            mine.take_in(&self.files.library, was);
        }
    }

    /// Something done away from the interface, and what is then shown.
    pub(crate) fn job<T: Send + 'static>(
        self: &Arc<Self>,
        work: impl FnOnce(&Arc<App>) -> T + Send + 'static,
        then: impl FnOnce(&Arc<App>, &AppWindow, T) + Send + 'static,
    ) {
        let app = self.clone();
        if self.inline {
            let answer = work(&app);
            return self.show(move |app, ui| then(app, ui, answer));
        }
        std::thread::spawn(move || {
            let answer = work(&app);
            app.show(move |app, ui| then(app, ui, answer));
        });
    }

    /// Change what is on screen, from any thread.
    pub(crate) fn show(self: &Arc<Self>, change: impl FnOnce(&Arc<App>, &AppWindow) + Send + 'static) {
        use std::sync::atomic::Ordering::SeqCst;
        if let (true, false, Some(ui)) = (self.inline, self.over.load(SeqCst), self.ui.upgrade()) {
            change(self, &ui);
            return self.mind_keyboard();
        }
        let app = self.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = app.ui.upgrade().filter(|_| !app.over.load(SeqCst)) {
                change(&app, &ui);
                app.mind_keyboard();
            }
        });
    }

    /// The one that is in the window now: this one, or what took its place.
    pub(crate) fn latest(self: &Arc<Self>) -> Arc<App> {
        let mut app = self.clone();
        loop {
            let next = app.next.lock().unwrap().clone();
            match next {
                Some(next) => app = next,
                None => return app,
            }
        }
    }

    /// As [`App::job`] and [`App::show`], for an install: it goes on when all begins anew, and
    /// is told of by whatever is in the window then.
    pub(crate) fn lasting_job<T: Send + 'static>(
        self: &Arc<Self>,
        work: impl FnOnce(&Arc<App>) -> T + Send + 'static,
        then: impl FnOnce(&Arc<App>, &AppWindow, T) + Send + 'static,
    ) {
        let app = self.clone();
        if self.inline {
            let answer = work(&app);
            return self.show_latest(move |app, ui| then(app, ui, answer));
        }
        std::thread::spawn(move || {
            let answer = work(&app);
            app.show_latest(move |app, ui| then(app, ui, answer));
        });
    }

    pub(crate) fn show_latest(self: &Arc<Self>, change: impl FnOnce(&Arc<App>, &AppWindow) + Send + 'static) {
        if self.inline {
            return self.latest().show(change);
        }
        let app = self.clone();
        let _ = slint::invoke_from_event_loop(move || {
            let app = app.latest();
            if let Some(ui) = app.ui.upgrade() {
                change(&app, &ui);
                app.mind_keyboard();
            }
        });
    }

    /// A line at the bottom of the window, which goes by itself.
    pub(crate) fn say(self: &Arc<Self>, ui: &AppWindow, text: &str, bad: bool) {
        use std::sync::atomic::Ordering::SeqCst;
        let store = ui.global::<Store>();
        store.set_notice(i18n::tr(text).into());
        store.set_notice_bad(bad);
        let this = self.notices.fetch_add(1, SeqCst) + 1;
        let app = self.clone();
        // (What went wrong stays long enough to be read twice.)
        let time = std::time::Duration::from_secs(if bad { 12 } else { 5 });
        slint::Timer::single_shot(time, move || {
            if let Some(ui) = app.ui.upgrade().filter(|_| app.notices.load(SeqCst) == this) {
                ui.global::<Store>().set_notice(SharedString::new());
            }
        });
    }

    /// Started again to show a page, while something else may be on screen: a game's page, for
    /// one, which would stay in front of it.
    #[cfg(not(target_os = "android"))]
    fn called_to(self: &Arc<Self>, page: &str) {
        // (Where family mode was changed meanwhile, all begins anew at that page.)
        if self.look_at_family(page) {
            return;
        }
        match page.split_once(':').unwrap_or((page, "")) {
            ("play", _) => self.turn_to(Page::Play),
            ("library", _) => self.turn_to(Page::Library),
            ("settings", _) => self.turn_to(Page::Settings),
            ("store", "") => self.turn_to(Page::Store),
            ("store" | "type", _) => {
                self.turn_to(Page::Store);
                self.go_to(page);
            }
            _ => self.go_to(page),
        }
    }

    fn go_to(self: &Arc<Self>, page: &str) {
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<Store>();
        let (page, rest) = page.split_once(':').unwrap_or((page, ""));
        match page {
            "play" => store.set_page(Page::Play),
            "library" => store.set_page(Page::Library),
            "settings" => store.set_page(Page::Settings),
            "type" => {
                store.set_page(Page::Store);
                store.set_query(rest.into());
                self.type_for(sofa::For::Store);
            }
            "store" => {
                store.set_page(Page::Store);
                store.set_query(rest.into());
                self.find(rest);
            }
            "game" => {
                store.set_page(Page::Library);
                self.open(rest);
            }
            _ => {}
        }
    }
}

fn wire(ui: &AppWindow, app: &Arc<App>) {
    let store = ui.global::<Store>();
    macro_rules! on {
        ($callback:ident, |$app:ident $(, $argument:ident)*| $body:expr) => {{
            let $app = app.clone();
            store.$callback(move |$($argument),*| {
                $app.mind_keyboard();
                $body
            });
        }};
    }
    on!(on_go, |app, page| app.turn_to(page));
    on!(on_move_to, |app, way, fresh| app.move_to(way, fresh));
    on!(on_wait, |app, key, repeats| app.wait(key, repeats));
    on!(on_waited, |app| app.waited());
    on!(on_resized, |app| if let Some(ui) = app.ui.upgrade() {
        app.fit(&ui)
    });
    on!(on_peek, |app, id| app.peek(&id));
    on!(on_lay_out, |app, layout| app.lay_out(layout));
    on!(on_set_gamepad, |app, on| app.set_gamepad(on));
    on!(on_type, |app, library| app.type_for(if library { sofa::For::Library } else { sofa::For::Store }));
    on!(on_type_list, |app| app.type_for(sofa::For::List));
    on!(on_turn_list, |app, at| app.turn_list(at));
    on!(on_add_to_list, |app, name| app.add_to_list(&name));
    on!(on_key_move, |app, way| app.key_move(way));
    on!(on_key_press, |app, line, at| app.key_press(line, at));
    on!(on_key_type, |app, text| app.key_type(&text));
    on!(on_pick, |app| app.pick());
    on!(on_turn_pick_by, |app, at| app.pick_by(at));
    on!(on_set_mark, |app, mark| app.set_mark(mark));
    on!(on_hide, |app, hide| app.hide(hide));
    on!(on_show_mark, |app, at| app.show_mark(at));
    on!(on_play, |app, id| app.play(&id));
    on!(on_install, |app, id| app.install(&id));
    on!(on_uninstall, |app, id| app.uninstall(&id));
    on!(on_stop_install, |app| app.stop_install());
    on!(on_corner, |app| app.corner());
    on!(on_bring_player, |app, program| app.bring_player(&program));
    on!(on_play_in, |app, at| app.play_in(at));
    on!(on_play_all_in, |app, all| app.play_all_in(all));
    on!(on_start_with, |app, at| app.start_with(at));
    on!(on_open, |app, id| app.open(&id));
    on!(on_close, |app| app.close());
    on!(on_search, |app, words| app.find(&words));
    on!(on_set_kind, |app, kind| app.set_kind(kind));
    on!(on_open_shelf, |app, at| app.open_shelf(at));
    on!(on_compare, |app| app.compare());
    on!(on_set_sounds, |app, on| app.set_sounds(on));
    on!(on_welcome_done, |app| app.welcome_done());
    ui.global::<Sounds>().on_play({
        let app = app.clone();
        move |sound| app.sound(sound)
    });
    on!(on_set_still, |app, still| app.set_still(still));
    on!(on_open_in_store, |app, id| app.see_page(&id));
    on!(on_sign_in, |app, shop, how| {
        if let Some(shop) = Shop::ALL.get(shop as usize) {
            app.sign_in(*shop, how);
        }
    });
    on!(on_sign_in_stop, |app| app.sign_in_stop());
    on!(on_sign_out, |app, shop| {
        if let Some(shop) = Shop::ALL.get(shop as usize) {
            app.sign_out(*shop);
        }
    });
    on!(on_steam_here, |app| app.steam_here());
    on!(on_play_on_pc, |app| app.play_on_pc());
    on!(on_play_from, |app, at| app.play_from(at));
    on!(on_set_look, |app, look| app.set_look(look));
    on!(on_speak, |app, at| app.speak(at));
    on!(on_narrow, |app, words| app.narrow(|wanted, _| wanted.words = words.to_string()));
    on!(on_set_installed, |app, only| app.narrow(|wanted, _| wanted.installed = only));
    on!(on_set_who, |app, who| app.narrow(|wanted, _| wanted.players = shelf::who(who)));
    on!(on_set_order, |app, order| app.narrow(|_, now| *now = shelf::order(order)));
    on!(on_set_store, |app, at| app
        .narrow(|wanted, _| wanted.source = app.shelves.lock().unwrap().get(at as usize).copied()));
    on!(on_choose_folder, |app| app.choose_folder());
    on!(on_choose_into, |app, row| app.choose_into(row));
    on!(on_choose_up, |app| app.choose_up());
    on!(on_choose_this, |app| app.choose_this());
    on!(on_stop_choosing, |app| app.stop_choosing());
    on!(on_drop_folder, |app, at| app.drop_folder(&at));
    on!(on_answer_family, |app, on, age| app.answer_family(on, age));
    on!(on_set_family, |app, on, age| app.set_family(on, age));
    on!(on_show_adults, |app, show| app.show_adults(show));
    on!(on_gate_answer, |app, yes| app.gate_answer(yes));
    on!(on_gate_digit, |app, digit| app.gate_digit(&digit));
    on!(on_gate_clear, |app| app.gate_clear());
    on!(on_gate_cancel, |app| app.gate_cancel());
    on!(on_open_pc_app, |app, at| app.open_pc_app(at));
    on!(on_open_retroarch, |app| app.open_retroarch());
    on!(on_update_cores, |app| app.update_cores());
}

/// Once nothing has been out for a moment, a picture of the window, and the end.
fn take_picture(ui: &AppWindow, path: PathBuf) -> slint::Timer {
    let (weak, timer, began) = (ui.as_weak(), slint::Timer::default(), std::time::Instant::now());
    let mut calm = 0;
    timer.start(slint::TimerMode::Repeated, std::time::Duration::from_millis(100), move || {
        let Some(ui) = weak.upgrade() else { return };
        let store = ui.global::<Store>();
        calm = if store.get_searching() || store.get_looking() || store.get_game_asking() { 0 } else { calm + 1 };
        if calm < 12 && began.elapsed().as_secs() < 30 {
            return;
        }
        let taken = ui.window().take_snapshot().map_err(|e| e.to_string()).and_then(|pixels| {
            image::save_buffer(&path, pixels.as_bytes(), pixels.width(), pixels.height(), image::ColorType::Rgba8)
                .map_err(|e| e.to_string())
        });
        if let Err(e) = taken {
            eprintln!("no picture was taken: {e}");
        }
        let _ = slint::quit_event_loop();
    });
    timer
}

#[cfg(test)]
mod tests;
