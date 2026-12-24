#!/usr/bin/env python3
"""The translations of Crumpet Games.

    python3 scripts/i18n.py          gather the English into i18n/en.json and write the
                                     .po files Slint reads
    python3 scripts/i18n.py --check  the same, but fail if anything would change or
                                     any translation is missing, left over or broken

How, and what the files hold: see words.py in Crumpet Kit, which this uses, as it does
the kit's translations of what is shared.
"""
import glob
import os
import sys

from crates import folder

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
APP = os.path.join(ROOT, "crates", "app")
sys.path.insert(0, os.path.join(folder("crumpet-kit"), "scripts"))
import words  # noqa: E402

# One-word texts of the Rust side, which are not told from names and marks by themselves.
ONE_WORD = ["Together", "Free", "Works"]
# ProtonDB's tiers, as its pages write them (see Crumpet Fetch's `meta::protondb::tier_label`).
TIERS = ["Platinum", "Gold", "Silver", "Bronze", "Borked"]
# What stands under a game's facts: they begin small, and look like commands.
FACTS = [
    "in your language", "into your language", "is needed as well", "of space needed", "reviews, last 30 days",
    "runs this Windows game here", "since it came out", "with a controller", "ends within a day",
    "{} in the last 30 days", "installs", "Purchases", "offered in the game", "Ads", "shown in the game",
    "age rating",
]
# And of a review at Steam, by someone who has played for so long.
REVIEWS = ["Recommended", "Not recommended", "1 hour played", "{} hours played"]
# The kinds of game, and what the device is called: Crumpet Fetch's words.
KINDS = [
    "Action", "Adventure", "Arcade and platform", "Puzzle and word", "Board and card", "Role-playing", "Shooter",
    "Strategy", "Simulation", "Racing", "Sports", "Kids and family", "All",
]
DEVICES = [
    "This handheld", "This TV", "This Windows PC", "This phone", "This Linux computer", "This Mac",
    "This Android device", "This iPhone or iPad",
]
# The rows of the store page.
ROWS = ["Popular now", "On sale", "New on Steam", "New on Epic", "Free on Epic right now", "Free of charge", "To play together", "Similar games"]
# What a game costs, where that is a membership.
PRICES = ["Included with Xbox Game Pass"]
# What the person says of a game, and what one is picked by.
MARKS = ["Want to play", "Playing", "Finished", "Dropped", "Hidden", "Installed", "Not played yet"]
# What of a found game the words are in.
FOUND = ["Developer", "Tag", "Description", "Games"]
# What a sign-in that its store no longer knows is told as. (The rest of Crumpet Fetch's
# `said.rs` is of installing, which is Crumpet Market's.)
SAID = [
    "Sign in to Epic again.", "Epic no longer knows this sign-in.",
    "Sign in to Amazon again.", "Amazon no longer knows this sign-in.",
    "Install {} first.",
]

# What Crumpet Fetch says when something it does here goes wrong: signing in, reading a
# store, starting a game. (The rest of its words belong to what only Crumpet Market does.)
FETCH = {
    "crumpet-fetch": [
        "catalog.rs", "error.rs", "http.rs", "library.rs", "told.rs", "source/fdroid.rs", "source/flathub.rs",
        "source/gog.rs", "source/play.rs", "source/steam.rs", "source/epic.rs", "source/amazon.rs", "source/launchers.rs",
    ],
    "crumpet-fetch-accounts": [
        "amazon_account.rs", "epic_account.rs", "gog_account.rs", "gog_keys.rs", "gog_played.rs", "secrets.rs", "steam_account.rs", "steam_qr.rs", "window.rs",
    ],
    "crumpet-fetch-install": [
        "galaxy.rs", "gog_play.rs", "gog_play/comet.rs", "gog_play/saves.rs", "gog_saves.rs", "install/launch.rs",
        "install/launch/steam_link.rs", "install/launcher.rs", "legendary.rs", "nile.rs", "side_program.rs",
    ],
}

if __name__ == "__main__":
    slint = sorted(glob.glob(os.path.join(APP, "ui", "*.slint")))
    # (The made-up games keep their names in every language.)
    rust = [path for path in sorted(glob.glob(os.path.join(APP, "src", "*.rs"))) if not path.endswith(("demo.rs", "tests.rs"))]
    fetch = [os.path.join(folder(crate), "src", path) for crate, paths in FETCH.items() for path in paths]
    messages = words.rust_strings(rust) + ONE_WORD + FOUND + SAID + REVIEWS + FACTS + KINDS + DEVICES + ROWS + PRICES + MARKS + TIERS + words.rust_strings(fetch)
    words.gather(ROOT, os.path.join(APP, "i18n"), slint, messages, words.rust_counted(rust + fetch), "crumpet-games", words.shared())
