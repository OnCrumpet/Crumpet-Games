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

The last adds what cargo-apk cannot say in the manifest (the banner, and that Android's
backup leaves the app's files out, for they hold the sign-in to Steam), and signs the package
again. CI builds the package too (the job `android`), and looks for these, the entry a TV's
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
  cannot see what was chosen in Crumpet Market. In family mode the games owned at Steam that
  Steam marks as being for adults are left out. There is no PIN for it here yet. It goes
  by the age rating on a game's page at Google Play, which is read before the game is
  listed, so the store takes a few seconds longer in family mode. F-Droid gives its games no
  such rating, and they are still shown; so is a game whose page did not come.
- "Games on your PC" in Settings opens Steam Link or Moonlight, or their page in Google Play
  (Moonlight's in F-Droid, on a device without Google Play). The ones installed are on Play
  as well. A chosen game is not started there: Steam Link documents no way that was found,
  and Moonlight's needs the names its own list has for the PC and the game.
- Steam's games: Settings signs in with Steam's square code, scanned with the Steam app on
  another phone, or opened in the Steam app when it is on the same one. The games owned are
  then in the library, with their pages, and "Play on your PC" opens Steam Link or Moonlight.
  Nothing of Steam's is installed on the device, and none of its games are in the store here.
- GOG, Epic, Amazon and retro games are not there yet, and Settings does not show them.

## What is missing in Crumpet Fetch

- **Signing in to GOG.** GOG's sign-in and Steam's other one need a sign-in window
  (`crumpet-fetch-signin`), which Android has none of.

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

Built since: leaving out games by their age rating. The ages were read from Google Play's own
pages on a Linux computer standing in for a phone: all 114 games of four of its lists had one.
The app itself was not tried with them.

Steam's part is not tried with a real account. That the Steam app on the same phone takes the
code's address and asks to approve it is a guess: no page of Steam's was found that says so.

Not tried: a real phone or TV, hearing the quiet sounds (an emulated phone says it played them), a controller, installing a game from either store, Steam Link
itself, and playing a PC's game through either app. A game of F-Droid's has its page opened
in a browser; most TVs have none, and Android then says that no app can do it.

The store page shows each store's games as they come: the first opening took 5 to 11
seconds there, and F-Droid's row followed. F-Droid's search does not say what is a game, so
the app reads its lists of games in the background once the store page has opened, each time
the app is started. A search before they are read waits for them: about 20 seconds, on a day
its site took 5 to 15 seconds for a page.
