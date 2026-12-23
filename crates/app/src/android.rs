//! What only Android can do for Crumpet Games, asked for through its Java side: whether
//! this is a TV, and showing an address in the browser or in the app it belongs to.
//!
//! The same way Crumpet Market does it (its `android.rs`). [Checked by the compiler only:
//! not yet built into a package or run.]

use crumpet_fetch::{Error, Result};
use jni::objects::{JObject, JValue};
use jni::{jni_sig, jni_str, Env};
use slint::android::AndroidApp;
use std::sync::OnceLock;

static APP: OnceLock<AndroidApp> = OnceLock::new();

/// Keep hold of the activity, once, at start-up.
pub fn remember(app: &AndroidApp) {
    let _ = APP.set(app.clone());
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
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Error::Unsupported(format!("Refusing to open \"{url}\": not an https link")));
    }
    let app = APP.get().ok_or_else(|| Error::Unsupported("Android is not ready to open things yet.".to_string()))?;
    let outcome = with_java(app, |env, activity| {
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
