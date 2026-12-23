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
# What Crumpet Fetch calls each store's own list of what is popular.
# What stands under a game's facts: they begin small, and look like commands.
FACTS = [
    "in your language", "into your language", "is needed as well", "of space needed", "reviews, last 30 days",
    "runs this Windows game here", "since it came out", "with a controller", "ends within a day",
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
ROWS = ["Popular now", "On sale", "New on Steam", "Free of charge", "To play together"]
# What the person says of a game, and what one is picked by.
MARKS = ["Want to play", "Playing", "Finished", "Dropped", "Hidden", "Installed", "Not played yet"]
LISTS = ["Top sellers on Steam", "Best sellers on GOG", "Most installed on Flathub"]

if __name__ == "__main__":
    slint = sorted(glob.glob(os.path.join(APP, "ui", "*.slint")))
    # (The made-up games keep their names in every language.)
    rust = [path for path in sorted(glob.glob(os.path.join(APP, "src", "*.rs"))) if not path.endswith(("demo.rs", "tests.rs"))]
    messages = words.rust_strings(rust) + ONE_WORD + LISTS + REVIEWS + FACTS + KINDS + DEVICES + ROWS + MARKS
    words.gather(ROOT, os.path.join(APP, "i18n"), slint, messages, words.rust_counted(rust), "crumpet-games", words.shared())
