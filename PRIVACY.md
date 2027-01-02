# Privacy

Crumpet Games runs entirely on your device. It has no server, no account and no tracking of
its own, and sends nothing to the people who make it: no usage figures, no crash reports,
no device id.

## What stays on your device

In Crumpet's folder (`~/.config/crumpet` on Linux), in files only you can read:

- **Crumpet Games' own settings**, in `games/settings.json`: how it looks, the marks and lists
  you give your games, which folders hold your own files, and when you last started a game
  that is in no Crumpet app's library.
- **What every Crumpet app shares**: `library.json` (what was installed, and, if you sign in to
  Steam, GOG, Epic or Amazon, the list of what you own there), `family.json` (family mode and its PIN, which
  is not written as you typed it), and how long you played your Steam games.
- **The sign-in window's own storage** for Steam, GOG, Epic and Amazon (`steam-session`,
  `gog-session`, `epic-session`, `amazon-session`), as a browser keeps a site signed in.

If you sign in to Epic, what Epic says of the games you own is also kept by Legendary, the program
that speaks to Epic, in the folder `Epic` where the programs Crumpet's apps install go
(`~/Applications` on Linux). For Amazon it is Nile, in the folder `Amazon` there.

GOG's, Epic's and Amazon's keys to your accounts there are kept in your system's keyring where there is
one, and in `secrets.json`, a file only you can read, where there is none. Pictures and answers fetched
from the stores are kept for a while in the cache folder (`~/.cache/crumpet` on Linux).

Signing out of a store in Settings removes its list, what the store said of the games on it, its
key, the window's storage and what Legendary or Nile kept. Where
Crumpet Market had Steam make a Steam Web API key for you, signing out of Steam here asks
Steam to take it away, and says so if that did not get through.

On Android all of this is inside the app's own storage, which Android keeps from other apps,
and there the sign-in to Steam is only the list of what you own. Android's backup, to your
Google account or to a new phone, is told to leave it all out.

## Whom it talks to, for you

Each of these sees your network address and what was asked of it, as any website does, and its
own privacy policy applies. No sign-in is sent unless it is said here.

| When | Whom | What it learns |
|---|---|---|
| The store page opens | The stores: Steam, GOG, Epic and Flathub; on Android Google Play and F-Droid | That someone fetched their lists of games, and the country prices are asked for |
| You search | The same stores | The words you searched for |
| A game's page opens, or a game is shown large | The stores that have it, and where they keep their pictures | Which game: for its prices, reviews, pictures, how many play it and games like it |
| The page of a Steam game opens | ProtonDB | Which game (its Steam number), to say how it runs on Linux |
| Not on Android: the store page, and a page of a Flathub game | The ratings service GNOME and KDE use (ODRS) | That someone fetched the list of ratings, about once a day; and which game's reviews were asked for |
| Your library is shown | Steam, GOG and Epic; and where they and Amazon keep their pictures | Which of their games to give names and pictures for: together, these are the ones you have |
| Your library is shown while family mode is on, or a PIN is set | Steam, GOG, Epic and Flathub | The same games, once each, to learn which are for adults |
| You sign in to Steam or GOG | That store | That this device signed in, and that the list of what you own was read. With Steam's square code, the key Steam gives is used once to read the list and is not kept |
| You start a GOG game, signed in to GOG, on Linux | GOG; GitHub, where the makers of Comet publish it | As with Crumpet Market: your saves are brought from GOG's cloud and sent there, GOG is told how long you played, and Comet, an open program that stands in for GOG Galaxy, is fetched and records what the game reports. What you switched off about this in Crumpet Market stays off here |
| You sign in to Epic | Epic; GitHub, where the makers of Legendary publish it; and Legendary's own server (`api.legendary.gl`) | Epic learns that this device signed in, as its own launcher would. GitHub learns that this device fetched Legendary, the open program that speaks to Epic. Legendary asks its own server, at most once a day, for the numbers Epic's launcher goes by; nothing of your account is in that |
| You sign in to GOG or Epic on a TV with another device | GitHub Pages, and your home network | The other device opens a page of Crumpet's there (`oncrumpet.github.io/Crumpet-Market/signin`), which sees that somebody opened it. What it hands your TV, over your home network, is sealed with a key made from the code on the TV's screen |
| You are signed in to Epic | Epic, and Legendary's own server as above | About every six hours while Crumpet Games is open, Epic is asked what you own, so that a game you got there since is shown |
| You search | Microsoft, for the games in Xbox Cloud Gaming; and, not on Android, GitHub, for the list of games of Battle.net, Ubisoft Connect, the EA app and Rockstar's launcher | That someone fetched those lists, and the country Microsoft's is asked for. What you searched for is not sent there |
| You install a game | The store it is from: GOG, Epic or Flathub; and where it needs something first (Proton for a Windows game on Linux, RetroArch for your own files), whoever publishes that: GitHub, Flathub or your system's own package servers | That this device downloads it; for GOG and Epic, that your account does |
| You start a game for an older console, and RetroArch has nothing yet that plays that console's | RetroArch's makers (`buildbot.libretro.com`) | Which console it is, from what is fetched; not which game |
| Crumpet Games opens, or you come back to it after some hours, and a Crumpet app has fetched something for RetroArch before | The same (`buildbot.libretro.com`) | That someone fetched the list of what is new there. Which of it you have is compared on your device, and seen there once you press Update, from what is fetched |
| You start an Epic game, signed in to Epic | Epic; Legendary's own server (`api.legendary.gl`) | That you start a game there: it gives a one-time code, with which the game knows who plays. Legendary asks for it, and may ask its own server as it does when you sign in |

Installing a Steam game, uninstalling it and starting one is handed to the Steam app. Your own files for older
consoles are read on your device, and nobody is told which they are.

## Questions

Open an issue at https://github.com/OnCrumpet/Crumpet-Games/issues.
