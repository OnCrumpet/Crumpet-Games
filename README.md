# Crumpet Games

Every game you have in one library, whichever store it came from, and help choosing what
to play next: at a desk, on the sofa, or on a phone.

It reads what you have at Steam, GOG and Flathub, shows each game once, and starts it.
There is no server, no account and no telemetry. It is not made or endorsed by any of
these stores.

**This is an early version and nothing is released yet.**

| What | How ready is it |
|---|---|
| Play: the last game, a pick, what is installed | Works with made-up games; not yet tried with a real library |
| Library: search, who can play, by store, in order | The same |
| Store: what is popular, and one search across the stores | Searching Steam was tried for real; GOG and Flathub not yet |
| A game's page | What was played and Play; the help with choosing is to come |
| Starting a game | Written for Steam, Flathub and GOG (saves and time included); not yet tried with a real game |
| Signing in to Steam or GOG | In Crumpet Market, whose sign-ins are shared; not here yet |
| Installing a game | Steam's are handed to Steam; others in Crumpet Market |
| Settings, a controller, the TV and phone layouts | Not yet |

## Building

Rust 1.95 or newer. `cargo run -p crumpet-games -- --demo` opens it with made-up games
and reads nothing of yours. `--page library`, `--size 1280x820` and
`--screenshot out.png` take a picture of a page.

The engine is [Crumpet Fetch](https://github.com/OnCrumpet/Crumpet-Fetch); the look and
the languages are shared with [Crumpet Market](https://github.com/OnCrumpet/Crumpet-Market)
through Crumpet Kit. The root `Cargo.toml` says how to work on them together.

## Licence

GPL-3.0-only.
