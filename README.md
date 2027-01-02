# Crumpet Games

Every game you have in one library, whichever store it came from, and help choosing what
to play next: at a desk, on the sofa, or on a phone.

It reads what you have at Steam, GOG, Epic and Flathub, shows each game once, and starts it.
There is no server, no account and no telemetry; [PRIVACY.md](PRIVACY.md) says whom it talks
to and what it keeps. It is not made or endorsed by any of
these stores.

**This is an early version and nothing is released yet.**

| What | How ready is it |
|---|---|
| Play: the last game, what is installed, and a game picked for you by who is playing, what you want to play and what is new to you | Tried with a list of 992 real Steam and GOG titles nobody bought, the choices for a pick with made-up games only; not yet with a real account |
| Similar games on a game's page | Tried with made-up games. From Steam they are Steam's own list, elsewhere what the store files alike; not yet tried with the real stores |
| Marking games (want to play, playing, finished, dropped, hidden) and lists of your own | Tried with made-up games. Crumpet Market does not show the marks or the lists |
| Library: search, who can play, by store, in order | The same |
| Store: a few picks for today, what is popular, on sale, new and good to play together, by kind of game, and one search across the stores | Tried with the real lists of Steam, GOG and Flathub on Linux; searching GOG and Flathub not yet. Epic's games are there too, with what it gives away this week; tried here with made-up ones only. Each store's own short lists are what is shown, so the rows end |
| A game's page | Price at each store, reviews from both sides, how it is liked lately, how many play it now, tags and how it runs here; tried with real games from Steam, GOG and Flathub, not yet with games of a real account |
| Starting a game | Written for Steam, Flathub, GOG (saves and time included), Epic (signed in and time included, its cloud saves not) and Amazon (time included); not yet tried with a real game |
| Retro games | Folders you choose, listed by console, the same in every Crumpet app. Crumpet Games finds what plays them on the device (RetroArch and fifteen other free emulators), one press installs what is missing, and Play fetches the core a console needs in RetroArch, where its licence is free. Those cores are kept up to date by the device itself, without a new version of Crumpet Games: it looks as it opens, says so where there is a newer one, and one press puts it in (tried on Linux with the core for the NES). A core you put in, updated or locked in RetroArch is left alone. Where several would do, you choose, for one game or for every game of its console. No games are searched for or downloaded. Tried on Linux with freely licensed homebrew: for the NES and the Game Boy in RetroArch, a GameCube disc in Dolphin and two small DOS programs in DOSBox Staging, each put in from Flathub with one press. mGBA was put in the same way and opened its game, though its picture did not show on the test machine, nor without Crumpet Games. What the other emulators were tried with is said in Crumpet Fetch |
| Signing in to Steam or GOG | Here, and shared with Crumpet Market. The stores' sign-in pages and Steam's QR code open; on a TV there is also a code to scan and one to type on any other device. Nobody has signed in through them yet |
| Signing in to Epic Games | Here, and shared with Crumpet Market. Epic has no official way for other apps to read a library, so this uses [Legendary](https://github.com/legendary-gl/legendary), a separate program that is fetched at the first sign-in, and can stop working when Epic changes something. On a TV the page opens in Crumpet Browser, which a remote can drive, where that is installed and new enough. Family mode's age limit goes by Epic's own ratings, and hides the few games without one. Tried with stand-ins only; nobody has signed in to a real account yet |
| Games played through Battle.net, Ubisoft Connect, the EA app or Rockstar's launcher | Found by the search, from a list kept by hand, and opened in that launcher, which installs and runs them. The launcher itself is installed first where it is missing. What you own there is not read. Tried here with made-up games only; Crumpet Fetch, which does the opening, was tried with the real Battle.net, Ubisoft Connect and EA app on Linux, as far as their sign-in pages |
| Xbox Cloud Gaming | Its games are in the search where Microsoft offers it, and open on xbox.com in your browser, where you sign in. Playing takes an Xbox Game Pass membership that has the game, and mostly a controller. Which games there are is read from Microsoft's own lists, which it does not document for others and may change. Nobody has played one from here yet; Microsoft does not name Linux among the systems it supports |
| Family mode and the PIN | Chosen in Crumpet Market, for every Crumpet app. Family mode leaves out what the stores mark as being for adults, your own games too, until the PIN is given; with a PIN, such a game opens only with it, and so does each install where that was chosen. An age chosen there goes for the store, not for the games you have. Tried with made-up games; the stores' own marks for owned games not yet |
| One window | Started again while it is open, it brings back the window there is. On Wayland a window may only ask to be noticed; how desktops show that is not tried |
| Settings | Accounts, light or dark, the layout, the controller, sounds and the language |
| The quiet sounds of moving about | Crumpet Market's, on for a TV and off elsewhere until switched on. Not yet heard on a real device |
| Names in Chinese, Japanese and Korean | On Linux a font with the characters in common use comes along, for systems that have none; rare characters stay blank there |
| Signing in on Windows and macOS | Not yet; this is a Linux app so far |
| Installing and uninstalling a game | Here, on Linux, macOS and Windows: GOG's, Epic's and Flathub's, with what they need put in first, several one after the other. Steam's are handed to Steam. Shared with Crumpet Market, which lists them too and updates them. Nobody has installed a bought game through it yet |
| Android games on Linux | The ones Crumpet Market installed there are in the library and open from it, where their makers say they are games. They are removed in Crumpet Market. Google Play tells other apps no age rating, so family mode covers only those it knows by name. Needs a Teacake release that knows of Google Play and of games; until then none are shown. How long you play them is not counted. Tried with a stand-in for Teacake only |
| Games of your other computers | New, on Linux, Windows and macOS. A game that another computer of yours has gets a "Play from" button on its page, with [Moonlight](https://moonlight-stream.org) on this device. Which computers those are is chosen in Crumpet Market. Tried here with a made-up computer only; what was tried with real ones is said in Crumpet Market |
| A controller, and the TV layout | Built, with a keyboard on screen; tried with made-up games and scripted presses, not yet with a controller in a hand or on a television |
| The phone layout | A window as narrow as a phone has it, and the Android app |
| Android | Not released. It builds, lists the games on the device and starts them, and opens Steam Link or Moonlight for a PC's games; tried on emulated phones and an emulated Android TV, with Google Play's and F-Droid's real lists too, not on a real device. It asks about family mode, which goes by Google Play's age ratings; F-Droid gives none. The first search after starting it can take twenty seconds. Signed in with Steam's code from another phone, it lists the games owned at Steam, which are played on the PC; that part is not tried with a real account. GOG, Epic and retro games are not there yet ([more](docs/ANDROID.md)) |

## Building

Rust 1.95 or newer. `cargo run -p crumpet-games -- --demo` opens it with made-up games
and reads nothing of yours. `--page library`, `--layout tv`,
`--size 1920x1080` and `--screenshot out.png` take a picture of a page.

The engine is [Crumpet Fetch](https://github.com/OnCrumpet/Crumpet-Fetch); the look and
the languages are shared with [Crumpet Market](https://github.com/OnCrumpet/Crumpet-Market)
through Crumpet Kit. The root `Cargo.toml` says how to work on them together.

## Licence

GPL-3.0-only. The font for Chinese, Japanese and Korean is Noto Sans CJK, cut down
(`scripts/cjk-font.py`), under the
[SIL Open Font License](crates/app/ui/fonts/NotoSansCJK-LICENSE.txt).
