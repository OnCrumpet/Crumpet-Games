//! What only Android can do for Crumpet Games, asked for through its Java side: whether
//! this is a TV, showing an address in the browser or in the app it belongs to, and the
//! games that are installed.
//!
//! What it shares with Crumpet Market it does the same way (Market's `android.rs`).

use crumpet_fetch::{Error, Result};
use jni::objects::{JObject, JObjectArray, JString, JValue};
use jni::{jni_sig, jni_str, Env};
use slint::android::AndroidApp;
use std::path::Path;
use std::sync::Mutex;

static APP: Mutex<Option<AndroidApp>> = Mutex::new(None);

/// Keep hold of the activity, at start-up. (Left and opened again, there is a new one.)
pub fn remember(app: &AndroidApp) {
    *APP.lock().unwrap() = Some(app.clone());
}

fn activity() -> Option<AndroidApp> {
    APP.lock().unwrap().clone()
}

/// The Java machine this runs in, for what plays the sounds.
pub fn java() -> Option<jni::JavaVM> {
    activity().map(|app| unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) })
}

/// Do something through Java, with the activity. The virtual machine and the activity
/// are Android's own and outlive the call. Whatever Java throws on the way is caught
/// and comes back as the error (`CaughtJavaException`, with the exception's name).
fn with_java<T>(
    app: &AndroidApp,
    work: impl FnOnce(&mut Env, &JObject) -> jni::errors::Result<T>,
) -> jni::errors::Result<T> {
    let vm = unsafe { jni::JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| {
        let activity = unsafe { JObject::from_raw(env, app.activity_as_ptr().cast()) };
        work(env, &activity)
    })
}

/// Is this device a TV, as Android itself says? Its package manager has the leanback
/// feature (Android TV, Google TV) or the television one, or its UI mode is the
/// television's. Anything Java throws counts as no.
pub fn is_tv(app: &AndroidApp) -> bool {
    let feature = |env: &mut Env, activity: &JObject, name: &str| -> jni::errors::Result<bool> {
        let manager = env
            .call_method(
                activity,
                jni_str!("getPackageManager"),
                jni_sig!("()Landroid/content/pm/PackageManager;"),
                &[],
            )?
            .l()?;
        let name = env.new_string(name)?;
        env.call_method(
            &manager,
            jni_str!("hasSystemFeature"),
            jni_sig!("(Ljava/lang/String;)Z"),
            &[JValue::Object(&name)],
        )?
        .z()
    };
    with_java(app, |env, activity| {
        if feature(env, activity, "android.software.leanback")?
            || feature(env, activity, "android.hardware.type.television")?
        {
            return Ok(true);
        }
        // UiModeManager: UI_MODE_TYPE_TELEVISION is 4.
        let service = env.new_string("uimode")?;
        let manager = env
            .call_method(
                activity,
                jni_str!("getSystemService"),
                jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
                &[JValue::Object(&service)],
            )?
            .l()?;
        if manager.is_null() {
            return Ok(false);
        }
        let mode = env.call_method(&manager, jni_str!("getCurrentModeType"), jni_sig!("()I"), &[])?.i()?;
        Ok(mode == 4)
    })
    .unwrap_or(false)
}

/// Ask Android to show an address: a web page in the browser, an app's page in
/// Google Play. Only https addresses; the caller has checked which.
pub fn view(url: &str) -> Result<()> {
    view_in(url, None)
}

/// The same, in one app and no other.
pub fn view_in(url: &str, package: Option<&str>) -> Result<()> {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Error::Unsupported(format!("Refusing to open \"{url}\": not an https link")));
    }
    let app = activity().ok_or_else(|| Error::Unsupported("Android is not ready to open things yet.".to_string()))?;
    let outcome = with_java(&app, |env, activity| {
        let address = env.new_string(url)?;
        let uri = env
            .call_static_method(
                jni_str!("android/net/Uri"),
                jni_str!("parse"),
                jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
                &[JValue::Object(&address)],
            )?
            .l()?;
        let action = env.new_string("android.intent.action.VIEW")?;
        let intent = env.new_object(
            jni_str!("android/content/Intent"),
            jni_sig!("(Ljava/lang/String;Landroid/net/Uri;)V"),
            &[JValue::Object(&action), JValue::Object(&uri)],
        )?;
        if let Some(package) = package {
            let name = env.new_string(package)?;
            let sig = jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;");
            env.call_method(&intent, jni_str!("setPackage"), sig, &[JValue::Object(&name)])?;
        }
        // A new task: the page belongs to the app that shows it, not to Crumpet Games.
        const NEW_TASK: i32 = 0x1000_0000;
        env.call_method(
            &intent,
            jni_str!("addFlags"),
            jni_sig!("(I)Landroid/content/Intent;"),
            &[JValue::Int(NEW_TASK)],
        )?;
        env.call_method(
            activity,
            jni_str!("startActivity"),
            jni_sig!("(Landroid/content/Intent;)V"),
            &[JValue::Object(&intent)],
        )?;
        Ok(())
    });
    match outcome {
        Ok(()) => Ok(()),
        // Nothing on the device can show it (no browser, no store): Java says so by
        // throwing.
        Err(jni::errors::Error::CaughtJavaException { .. }) => {
            Err(Error::Unsupported("Nothing on this device can show that address.".to_string()))
        }
        Err(e) => Err(Error::Unsupported(format!("Android could not open it: {}", in_short(&e)))),
    }
}

/// What went wrong, in a line for the person. What Java threw is given by its own
/// message: the whole error would put a page of stack trace on the screen.
fn in_short(error: &jni::errors::Error) -> String {
    match error {
        jni::errors::Error::CaughtJavaException { name, msg, .. } if msg.is_empty() => name.clone(),
        jni::errors::Error::CaughtJavaException { msg, .. } => msg.clone(),
        other => other.to_string(),
    }
}

/// Android's list of what is installed.
fn packages<'a>(env: &mut Env<'a>, activity: &JObject) -> jni::errors::Result<JObject<'a>> {
    let sig = jni_sig!("()Landroid/content/pm/PackageManager;");
    env.call_method(activity, jni_str!("getPackageManager"), sig, &[])?.l()
}

/// A text Java gave, or "" for none.
fn text(env: &mut Env, of: JObject) -> jni::errors::Result<String> {
    if of.is_null() {
        return Ok(String::new());
    }
    let words = env.call_method(&of, jni_str!("toString"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
    JString::cast_local(env, words)?.try_to_string(env)
}

/// The device's features, as Android lists them ("android.software.leanback"); empty where
/// it could not be asked.
pub fn features() -> Vec<String> {
    let Some(app) = activity() else { return Vec::new() };
    let asked = with_java(&app, |env, activity| {
        let manager = packages(env, activity)?;
        let sig = jni_sig!("()[Landroid/content/pm/FeatureInfo;");
        let all = env.call_method(&manager, jni_str!("getSystemAvailableFeatures"), sig, &[])?.l()?;
        let all = JObjectArray::<JObject>::cast_local(env, all)?;
        let mut names = Vec::new();
        for at in 0..all.len(env)? {
            let name = env.with_local_frame(8, |env| {
                let feature = all.get_element(env, at)?;
                let name = env.get_field(&feature, jni_str!("name"), jni_sig!("Ljava/lang/String;"))?.l()?;
                text(env, name)
            })?;
            names.push(name);
        }
        Ok::<_, jni::errors::Error>(names)
    });
    // (One of them, OpenGL's version, has no name.)
    asked.unwrap_or_default().into_iter().filter(|name| !name.is_empty()).collect()
}

/// Is this app installed, and switched on? No where Android could not be asked.
pub fn has(package: &str) -> bool {
    let Some(app) = activity() else { return false };
    let asked = with_java(&app, |env, activity| {
        let manager = packages(env, activity)?;
        let name = env.new_string(package)?;
        // (Android throws where there is none.)
        let sig = jni_sig!("(Ljava/lang/String;I)Landroid/content/pm/ApplicationInfo;");
        let asked = [JValue::Object(&name), JValue::Int(0)];
        let info = env.call_method(&manager, jni_str!("getApplicationInfo"), sig, &asked)?.l()?;
        env.get_field(&info, jni_str!("enabled"), jni_sig!("Z"))?.z()
    });
    asked.unwrap_or(false)
}

/// A game on this device.
pub struct Game {
    pub package: String,
    pub name: String,
    /// The app it was installed by, or "".
    pub from: String,
    /// Its icon: a file, or "" where it could not be made.
    pub icon: String,
}

/// How large an icon is kept, each way.
const ICON: i32 = 288;

/// The games on this device: what their makers call games, and Android then does too.
/// Their icons are written in `icons`.
pub fn games(icons: &Path) -> Vec<Game> {
    let Some(app) = activity() else { return Vec::new() };
    let _ = std::fs::create_dir_all(icons);
    let found = with_java(&app, |env, activity| {
        let manager = packages(env, activity)?;
        let sig = jni_sig!("(I)Ljava/util/List;");
        let all = env.call_method(&manager, jni_str!("getInstalledApplications"), sig, &[JValue::Int(0)])?.l()?;
        let count = env.call_method(&all, jni_str!("size"), jni_sig!("()I"), &[])?.i()?;
        let mut games = Vec::new();
        for at in 0..count {
            // (One that cannot be read, or was removed just now, is left out alone.)
            let game = env.with_local_frame(32, |env| {
                let sig = jni_sig!("(I)Ljava/lang/Object;");
                let info = env.call_method(&all, jni_str!("get"), sig, &[JValue::Int(at)])?.l()?;
                one_game(env, &manager, &info, icons)
            });
            match game {
                Ok(game) => games.extend(game),
                Err(_) => env.exception_clear(),
            }
        }
        Ok::<_, jni::errors::Error>(games)
    });
    found.unwrap_or_else(|e| {
        eprintln!("crumpet-games: Android's list of games could not be read: {}", in_short(&e));
        Vec::new()
    })
}

fn one_game(env: &mut Env, manager: &JObject, info: &JObject, icons: &Path) -> jni::errors::Result<Option<Game>> {
    // ApplicationInfo: FLAG_IS_GAME, which games said before Android 8 and still may, and
    // CATEGORY_GAME since.
    const IS_GAME: i32 = 0x0200_0000;
    const CATEGORY_GAME: i32 = 0;
    let flags = env.get_field(info, jni_str!("flags"), jni_sig!("I"))?.i()?;
    let category = match env.get_field(info, jni_str!("category"), jni_sig!("I")) {
        Ok(category) => category.i()?,
        Err(_) => {
            env.exception_clear();
            -1
        }
    };
    if flags & IS_GAME == 0 && category != CATEGORY_GAME {
        return Ok(None);
    }
    let package = env.get_field(info, jni_str!("packageName"), jni_sig!("Ljava/lang/String;"))?.l()?;
    let package = text(env, package)?;
    let name = env.new_string(&package)?;
    if start_of(env, manager, &package)?.is_null() {
        return Ok(None);
    }
    let sig = jni_sig!("(Landroid/content/pm/ApplicationInfo;)Ljava/lang/CharSequence;");
    let label = env.call_method(manager, jni_str!("getApplicationLabel"), sig, &[JValue::Object(info)])?.l()?;
    let label = text(env, label)?;
    let sig = jni_sig!("(Ljava/lang/String;)Ljava/lang/String;");
    let from = match env.call_method(manager, jni_str!("getInstallerPackageName"), sig, &[JValue::Object(&name)]) {
        Ok(from) => from.l()?,
        Err(_) => {
            env.exception_clear();
            JObject::null()
        }
    };
    let from = text(env, from)?;
    let file = icons.join(format!("{package}.png")); // (not shown)
    let drawn = draw_icon(env, manager, info, &file).unwrap_or_else(|_| {
        env.exception_clear();
        false
    });
    let icon = if drawn { file.to_string_lossy().into_owned() } else { String::new() };
    Ok(Some(Game { package, name: label, from, icon }))
}

/// The app's icon, whole, as a PNG file. (Written beside it and then put in its place: a
/// look at the games may be drawing the icon that another is writing.)
fn draw_icon(env: &mut Env, manager: &JObject, info: &JObject, file: &Path) -> jni::errors::Result<bool> {
    static ONE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let one = ONE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let beside = file.with_extension(format!("part{one}")); // (not shown)
    let drawn = draw_icon_to(env, manager, info, &beside);
    let written = matches!(drawn, Ok(true)) && std::fs::rename(&beside, file).is_ok();
    if !written {
        let _ = std::fs::remove_file(&beside);
    }
    drawn.map(|_| written)
}

fn draw_icon_to(env: &mut Env, manager: &JObject, info: &JObject, file: &Path) -> jni::errors::Result<bool> {
    let sig = jni_sig!("(Landroid/content/pm/ApplicationInfo;)Landroid/graphics/drawable/Drawable;");
    let icon = env.call_method(manager, jni_str!("getApplicationIcon"), sig, &[JValue::Object(info)])?.l()?;
    let config = jni_str!("android/graphics/Bitmap$Config");
    let sig = jni_sig!("Landroid/graphics/Bitmap$Config;");
    let colours = env.get_static_field(config, jni_str!("ARGB_8888"), sig)?.l()?;
    let sig = jni_sig!("(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;");
    let size = [JValue::Int(ICON), JValue::Int(ICON), JValue::Object(&colours)];
    let picture =
        env.call_static_method(jni_str!("android/graphics/Bitmap"), jni_str!("createBitmap"), sig, &size)?.l()?;
    let sig = jni_sig!("(Landroid/graphics/Bitmap;)V");
    let canvas = env.new_object(jni_str!("android/graphics/Canvas"), sig, &[JValue::Object(&picture)])?;
    let edges = [JValue::Int(0), JValue::Int(0), JValue::Int(ICON), JValue::Int(ICON)];
    env.call_method(&icon, jni_str!("setBounds"), jni_sig!("(IIII)V"), &edges)?;
    env.call_method(&icon, jni_str!("draw"), jni_sig!("(Landroid/graphics/Canvas;)V"), &[JValue::Object(&canvas)])?;
    let path = env.new_string(file.to_string_lossy())?;
    let out = jni_str!("java/io/FileOutputStream");
    let out = env.new_object(out, jni_sig!("(Ljava/lang/String;)V"), &[JValue::Object(&path)])?;
    let kind = jni_str!("android/graphics/Bitmap$CompressFormat");
    let sig = jni_sig!("Landroid/graphics/Bitmap$CompressFormat;");
    let png = env.get_static_field(kind, jni_str!("PNG"), sig)?.l()?;
    let sig = jni_sig!("(Landroid/graphics/Bitmap$CompressFormat;ILjava/io/OutputStream;)Z");
    let how = [JValue::Object(&png), JValue::Int(100), JValue::Object(&out)];
    let written = env.call_method(&picture, jni_str!("compress"), sig, &how)?.z()?;
    env.call_method(&out, jni_str!("close"), jni_sig!("()V"), &[])?;
    Ok(written)
}

/// What starts this app, as its entry in the launcher does (or in a TV's); null where it
/// has none.
fn start_of<'a>(env: &mut Env<'a>, manager: &JObject, package: &str) -> jni::errors::Result<JObject<'a>> {
    let name = env.new_string(package)?;
    let sig = jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;");
    let plain = env.call_method(manager, jni_str!("getLaunchIntentForPackage"), sig, &[JValue::Object(&name)])?.l()?;
    if !plain.is_null() {
        return Ok(plain);
    }
    let sig = jni_sig!("(Ljava/lang/String;)Landroid/content/Intent;");
    env.call_method(manager, jni_str!("getLeanbackLaunchIntentForPackage"), sig, &[JValue::Object(&name)])?.l()
}

/// Start an installed app.
pub fn launch(package: &str) -> Result<()> {
    let app = activity().ok_or_else(|| Error::Unsupported("Android is not ready to open things yet.".to_string()))?;
    let started = with_java(&app, |env, activity| {
        let manager = packages(env, activity)?;
        let intent = start_of(env, &manager, package)?;
        if intent.is_null() {
            return Ok(false);
        }
        let sig = jni_sig!("(Landroid/content/Intent;)V");
        env.call_method(activity, jni_str!("startActivity"), sig, &[JValue::Object(&intent)])?;
        Ok::<_, jni::errors::Error>(true)
    });
    match started {
        Ok(true) => Ok(()),
        Ok(false) => Err(Error::Unsupported("It has nothing to open: Android lists no way to start it.".to_string())),
        Err(e) => Err(Error::Unsupported(format!("Android could not open it: {}", in_short(&e)))),
    }
}
