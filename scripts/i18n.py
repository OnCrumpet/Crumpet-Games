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
    "{} in the last 30 days", "installs", "Purchases", "offered in the game",
    "age rating", "the year it came out", "made it",
]
# And of a review at Steam, by someone who has played for so long.
REVIEWS = ["Recommended", "Not recommended", "1 hour played", "{} hours played"]
# The kinds of game, and what the device is called: Crumpet Fetch's words.
KINDS = [
    "Action", "Adventure", "Arcade and platform", "Puzzle and word", "Board and card", "Role-playing", "Shooter",
    "Strategy", "Simulation", "Racing", "Sports", "Kids and family", "All",
]
# And those of games for older consoles, finer than that (its `retro::facts::GENRES`).
GENRES = [
    "Survival horror", "Point and click", "Interactive fiction", "Pinball", "Fighting", "Beat 'em up", "Shoot 'em up",
    "Platform", "Music", "Quiz", "Casino", "Board game", "Card game", "Puzzle", "Educational", "Party games",
]
DEVICES = [
    "This handheld", "This TV", "This Windows PC", "This phone", "This Linux computer", "This Mac",
    "This Android device", "This iPhone or iPad",
]
# The rows of the store page.
ROWS = ["Popular now", "On sale", "New on Steam", "New on Epic", "Free for a limited time", "Free of charge", "To play together", "Similar games", "From its makers", "Made by other players"]
# The one-word texts of the comparison, and who updates what this app installed.
COMPARED = [
    "By Crumpet Market", "Price", "Version", "Checked", "Sandbox", "Rating", "Licence", "Yes", "None", "Older", "Confirmed",
    "It can run programs outside its sandbox, which can do whatever you can.", "It can read all your files.",
    "It can read and change all your files.", "It can reach the settings and data of your other apps.",
]
# What the parts of a computer and the groups of what a store ticks off are called.
PARTS = ["Processor", "Memory", "Accessibility", "Sound", "Sharing", "Controllers", "Picture", "Anti-cheat"]
# What the person says of a game, and what one is picked by.
MARKS = ["Want to play", "Playing", "Finished", "Dropped", "Hidden", "Installed", "Not played yet"]
# What of a found game the words are in.
FOUND = ["Developer", "Tag", "Description", "Games"]
# What Crumpet Fetch says when something it does here goes wrong: signing in, reading a
# store, starting a game, and all of installing. (The rest of its words belong to what only
# Crumpet Market does.)
FETCH = {
    "crumpet-fetch": [
        "addons.rs", "source/addons.rs", "source/addons/balatro.rs", "source/addons/hollow_knight.rs", "source/addons/kerbal.rs", "source/addons/luanti.rs",
        "advice.rs", "catalog.rs", "compare.rs", "elsewhere.rs", "error.rs", "http.rs", "library.rs", "made.rs", "marks.rs", "needs.rs", "told.rs", "retro/starts.rs", "source/fdroid.rs", "source/flathub.rs",
        "source/gog.rs", "source/play.rs", "source/steam.rs", "source/epic.rs", "source/launchers.rs",
    ],
    "crumpet-fetch-accounts": [
        "epic_account.rs", "gog_account.rs", "gog_keys.rs", "gog_played.rs", "phone.rs", "sealed.rs", "secrets.rs", "steam_account.rs", "steam_qr.rs", "window.rs",
    ],
}

# Of the installing crate everything but these: torrents, the updates of the system itself and of
# a Mac's apps, Android's apps on a computer, AI models, fonts, Scoop and apps for a home server,
# which are Crumpet Market's; and tests.
NOT_HERE = {
    "tests", "tests.rs", "test_program.rs", "qbittorrent.rs", "torrent_client.rs", "teacake.rs", "image_steps.rs", "crumpet_os.rs",
    "sparkle.rs", "ai_models", "ai_models.rs", "fonts.rs", "scoop.rs", "servers",
}
# What it takes for words there and nobody is shown: what programs print, which it looks for,
# and updates, which are Crumpet Market's.
NOT_FOR_PEOPLE = {"files {}", "Kept from the version before: {}", ":: unable to satisfy", "requires the runtime", "ID de l’Editeur", "{} updates were left half-installed."}


def of_installing():
    inside = os.path.join(folder("crumpet-fetch-install"), "src")
    found = sorted(glob.glob(os.path.join(inside, "**", "*.rs"), recursive=True))
    return [path for path in found if not NOT_HERE & set(os.path.relpath(path, inside).split(os.sep))]


if __name__ == "__main__":
    slint = sorted(glob.glob(os.path.join(APP, "ui", "*.slint")))
    # (The made-up games keep their names in every language.)
    rust = [path for path in sorted(glob.glob(os.path.join(APP, "src", "*.rs"))) if not path.endswith(("demo.rs", "tests.rs"))]
    fetch = [os.path.join(folder(crate), "src", path) for crate, paths in FETCH.items() for path in paths] + of_installing()
    messages = words.rust_strings(rust) + ONE_WORD + FOUND + REVIEWS + FACTS + KINDS + GENRES + DEVICES + ROWS + COMPARED + PARTS + MARKS + TIERS + words.rust_strings(fetch)
    messages = [text for text in messages if text not in NOT_FOR_PEOPLE]
    words.gather(ROOT, os.path.join(APP, "i18n"), slint, messages, words.rust_counted(rust + fetch), "crumpet-games", words.shared())
