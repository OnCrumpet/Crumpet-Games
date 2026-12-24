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
cd ../..
python3 scripts/android-finish.py target/debug/apk     # the banner a TV shows
```

The last adds what cargo-apk cannot say in the manifest, and signs the package again. CI
builds the package too (the job `android`), and looks for the banner, the entry a TV's
home screen needs and the icon in one colour.

`android_main` in `crates/app/src/lib.rs` and `src/android.rs` are compiled for Android
only: a desktop build does not check them.

## What is different there

- Its stores are Google Play and F-Droid. A game is installed by its store, on the
  store's page. Google closes its search to programs, so only well-known games of Google
  Play are found by searching.
- The library is the games on the device, as Android itself knows them: an app says of
  itself that it is a game. One that does not say so is not listed.
- Family mode is asked about on the first start and changed in Settings. Elsewhere it is
  one choice for every Crumpet app; on Android an app's files are its own, so Crumpet Games
  cannot see what was chosen in Crumpet Market. There is no PIN for it here yet. **It leaves
  out next to nothing so far**: Crumpet Fetch does not read the ratings of Google Play's and
  F-Droid's games (see below), and the question says so.
- "Games on your PC" in Settings opens Steam Link or Moonlight, or their page in Google Play
  (Moonlight's in F-Droid, on a device without Google Play). The ones installed are on Play
  as well. A chosen game is not started there: Steam Link documents no way that was found,
  and Moonlight's needs the names its own list has for the PC and the game.
- Steam, GOG and retro games are not there yet, and Settings does not show them.

## What is missing in Crumpet Fetch

- **Ratings**, for family mode. Google Play's page says one (`contentRating`, in the same
  description the name is read from; it is in Fetch's own test page), and `source/play.rs`
  does not read it: `AppSummary::min_age` and `adult` stay empty. The lists give a name and a
  picture only, so a game's page has to be read before it can be left out. F-Droid's have no
  ages; whether its index marks what is for adults was not looked into.
- **Owned Steam and GOG games.** Steam's sign-in by QR code needs no window and would work
  (on a TV, scanned with a phone), and so would reading what is owned. But the Steam and GOG
  sources say they are for Windows, macOS and Linux alone (`available_on`), and the catalog
  refuses a source that is not for the device: such a game would have no page, picture, facts
  or reviews. Fetch would have to tell "can be read about here" from "can be installed here".
- **Signing in on the phone itself.** A phone cannot scan its own screen, and GOG's sign-in and
  Steam's other one need a sign-in window (`crumpet-fetch-signin`), which Android has none of.

## What was tried

On emulated phones. With made-up games on Android 10: the pages, listing, starting and
coming back to them, one installed meanwhile, and Back. With the real stores on Android 17:
Google Play's and F-Droid's lists, a game's page, and opening it at Google Play (as far as
its sign-in).

On 24 December 2026, on an emulated Android TV (Android 16) with remote key presses, and an
emulated Android 17 phone by touch: the question about family mode, that it is not asked
again, changing it in Settings, every page of the TV layout and the keyboard on screen,
"Get Steam Link" (Google Play opens, as far as its sign-in), opening Moonlight and coming
back, the banner on the TV's home screen, and the icon in one colour on the phone's.

Not tried: a real phone or TV, a controller, installing a game from either store, Steam Link
itself, and playing a PC's game through either app. A game of F-Droid's has its page opened
in a browser; most TVs have none, and Android then says that no app can do it.

The store page shows each store's games as they come: the first opening took 5 to 11
seconds there, and F-Droid's row followed. F-Droid's search does not say what is a game, so
the app reads its lists of games in the background once the store page has opened, each time
the app is started. A search before they are read waits for them: about 20 seconds, on a day
its site took 5 to 15 seconds for a page.
