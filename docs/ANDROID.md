# Crumpet Games on Android

One package serves phones, tablets and TVs. It is not released yet.

## Building it

Needed: the Android SDK with platform 34, build-tools 35 (those of 34 fail with Java 21),
an NDK (30 was used), and `cargo install cargo-apk`.

```sh
rustup target add aarch64-linux-android x86_64-linux-android
export ANDROID_HOME=~/Android/Sdk ANDROID_NDK_ROOT=~/Android/Sdk/ndk/<version>
cd crates/app
cargo apk build --lib                                  # a phone (64-bit ARM)
cargo apk build --lib --target x86_64-linux-android    # an emulator on a PC
```

`android_main` in `crates/app/src/lib.rs` and `src/android.rs` are compiled for Android
only: a desktop build does not check them.

## What is different there

- Its stores are Google Play and F-Droid. A game is installed by its store, on the
  store's page. Google closes its search to programs, so only well-known games of Google
  Play are found by searching.
- The library is the games on the device, as Android itself knows them: an app says of
  itself that it is a game. One that does not say so is not listed.
- Steam, GOG and retro games are not there yet, and Settings does not show them.

## What was tried

On emulated phones. With made-up games on Android 10: the pages, listing, starting and
coming back to them, one installed meanwhile, and Back. With the real stores on Android 17:
Google Play's and F-Droid's lists, a game's page, and opening it at Google Play (as far as
its sign-in). Not tried: a real phone, a TV, and installing a game from either store.

The store page shows each store's games as they come: the first opening took 5 to 11
seconds there, and F-Droid's row followed. F-Droid's search does not say what is a game, so
the app reads its lists of games in the background once the store page has opened, each time
the app is started. A search before they are read waits for them: about 20 seconds, on a day
its site took 5 to 15 seconds for a page.
