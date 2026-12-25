![Ongaku, music and audiobooks](docs/banner.svg)

<div align="center">

<img src="crates/ongaku-app/assets/icon/256.png" width="96" alt="Ongaku's icon">

# Ongaku 音楽

**A fast, good-looking music and audiobook player for Windows 11.**

Gapless · Bit-perfect · Synced lyrics · Audiobooks · 18 themes · Free and open source (GPLv3)

[**⬇ Download Ongaku**](../../releases/latest)

[Get started](#getting-started) · [Build from source](#building-from-source)

An installer that takes five seconds, or a single portable exe. No account, no ads, no tracking.

**Want the whole suite?** [Get Seikatsu](https://github.com/invictus-1/Seikatsu/releases/latest): one installer for every app, and it keeps them up to date.

![Ongaku in its Synthwave theme, showing synced lyrics in the Deck layout](docs/images/hero.png)

</div>

## Why Ongaku

Most desktop music players feel decades old. Ongaku is built to feel like a modern app, so
it's quick and it looks the part:

- ⚡ **Fast.** The window is up in about half a second, search answers as you type, and a
  100,000-song library scrolls smoothly. It's native Rust with no web view inside.
- 🎧 **Your music, played properly.** Playback is gapless, so live albums and DJ mixes never
  hiccup. Exclusive mode supports bit-perfect playback, and there's a 10-band equalizer and ReplayGain.
  Crossfade is there if you want it.
- 🎨 **Eighteen themes with real character.** Each one has its own drawn and animated scene,
  fonts, colours, visualizer and motion. You can also make your own.
- 📚 **Audiobooks done right.** A separate shelf remembers your place in every book. It has
  chapters, bookmarks with notes, speed control that keeps the pitch, and a sleep timer.
- 🔒 **Everything stays on your PC.** There's no account and no cloud.
- 🌏 **English, Deutsch, Español, Русский, 中文, 日本語 and 한국어.** In the language of Windows, or the
  one you choose in Settings.

## Eighteen themes

Studio · Liner notes · Hi-Fi · Cassette · Club · Kissa · Netrunner · Synthwave · Hearth ·
Lo-fi · Yatai · Last train

**Extra themes:** Jiangnan · Satoyama · Night Shift · Orbital · Sea of Ink · Glasshouse

![All eighteen themes](docs/images/themes.png)

Each theme is more than a colour swap. It's a hand-drawn place, and it moves:
- Studio's level meters dance on a mixing desk at night
- Synthwave has a roadster on a neon coast road
- Netrunner has rain in front of a turning red sign
- Cassette has tape reels that turn
- Kissa has a record spinning beside a steaming coffee
- Hearth has a fire in the stove and snow outside
- Lo-fi has a cat asleep above the city
- Last train has another train rushing past the window

And the extra ones, four of them in pixel art:
- Jiangnan has lanterns and koi on an old canal
- Satoyama has carp streamers over summer rice fields
- Night Shift has the night trains above the rooftops
- Orbital has a small ship passing a ringed planet
- Sea of Ink has a great wave with flying spray
- Glasshouse has butterflies among the plants

Rather have it quiet? Settings › Look holds the scene still, or turns it off.

Pick your own accent colour, match Windows' light or dark mode automatically, or write a
theme file and watch it reload as you save.

![Glass Weather, an invented album in the Last train theme](docs/images/train-album.jpg)

## Two layouts

**Modern** gives you a sidebar, your library and a player bar.

![The Modern layout in Synthwave](docs/images/modern.png)

**Deck** puts big art up front, with a playlist, tabs, a full-width visualizer and a waveform
seek bar.

![The Deck layout in Netrunner](docs/images/deck.png)

## Features

### Library
- Songs, albums, artists, folders and playlists, with liked songs
- Search as you type across everything
- **Folder watching**: songs you add, change or delete show up on their own in a couple of
  seconds
- **Coming from AIMP?** Your playlists come over in one click (Settings › Library), and so
  does any `.m3u` playlist
- Drag a folder onto the window to add it
- Plays FLAC, ALAC, MP3, AAC/M4A, Ogg, Opus, WAV, AIFF and more, and shows each song's format
  and resolution at a glance (`FLAC 24/96`)

### Smart playlists
Playlists that fill themselves from rules: *played more than 20 times in the last year*,
*added this month*, *liked but not heard lately*, *hi-res only*. Mix and match any rules, set
the order, and cap the length.

![Editing a smart playlist](docs/images/smart.png)

### Synced lyrics
Press the lyrics button beside the heart in the player bar (or **L**) for a full page of
lyrics to sing along to: they scroll with the song, the current line lights up, and
clicking a line jumps there. A dot on the button means the song has lyrics. In the Deck
layout they're a tab beside the queue. They come from `.lrc` files beside your songs or from the song's own tags. You can
also turn on [LRCLIB](https://lrclib.net) lookup to fetch lyrics online (off by default).

### Audiobooks
`.m4b` files and MP3 folders become books on their own shelf:
- Your place is kept in every book
- Chapters, and bookmarks with notes
- Speed from 0.5× to 3× with the pitch kept
- A sleep timer that fades out gently
- Skip buttons and a rewind-on-resume, all adjustable

![The audiobook shelf](docs/images/audiobooks.png)

### Stats and Wrapped
See how long you've listened this hour, today, this month, this year and in all. There are
play counts, your top songs, artists and albums, your listening streaks, and the time of day
you listen most. **Wrapped** sums up the year so far: your song of the year,
your listening personality, and a picture you can save.

![Listening stats](docs/images/stats.png)

![Wrapped](docs/images/wrapped.png)

### Sound
- **Gapless** playback, sample for sample
- **WASAPI exclusive mode**: for bit-perfect playback, use a supported source format at its own sample rate, 100% volume and normal speed, with equalizer, ReplayGain and crossfade off
- **Crossfade** of 2 to 12 seconds. Albums from the same folder still play gaplessly.
- **Volume boost** to 125%, with a limiter so nothing distorts
- **10-band equalizer** with presets
- **ReplayGain**, per track or per album

![The 10-band equalizer](docs/images/eq.png)

### Mini player
Press **Ctrl+M** and the window shrinks to a small bar with the art, the title and the
controls:
- It can stay on top of other windows, or not
- It can go see-through while your mouse is elsewhere
- It snaps to the edges of the screen

![The mini player](docs/images/mini.png)

### Fits into Windows
- Media keys and the Windows media overlay
- A song you open from Explorer plays in the Ongaku that is already open
- Listed under **Open with** for music and audiobooks, and on Windows' Default apps page. Settings › Library › **Default apps** opens it; Ongaku never makes itself the default
- Play, pause and skip buttons on the taskbar thumbnail
- Hotkeys you can rebind, including ones that work from any app
- Full screen with **F11**
- It reopens at the size and place you left it, and can resume your queue paused at the
  same second
- Built-in updates: when a new version is out, a card offers it (Update now, Later, or Skip this version) and installs it for you, after checking that it's signed by Ongaku's maker

## Keyboard shortcuts

| Keys | Does |
| --- | --- |
| Space | Play or pause |
| Ctrl+← / Ctrl+→ | Previous or next song (chapter in a book) |
| ← / → | Back or forward 5 seconds |
| Ctrl+↑ / Ctrl+↓ | Volume |
| Ctrl+K | Search |
| Ctrl+M | Mini player |
| L | Lyrics |
| Ctrl+D | Switch between Modern and Deck |
| F11 | Full screen |
| B | Bookmark (in a book) |

All of them can be changed in Settings › Keys, and you can add global hotkeys that work
while another app has focus.

## Getting started

![Ongaku Setup: the welcome screen and the finish](docs/images/setup.png)

1. Download **`Ongaku-Setup-….exe`** from [Releases](../../releases/latest) and run it.
   It installs just for you, so it never asks for admin, and adds Ongaku to the Start menu.
   - Rather not install? Download **`Ongaku-….exe`** instead and run it from anywhere.
2. Choose **Add folder**, or drop your music folder on the window.

The exes aren't code-signed, so Windows SmartScreen may warn you the first time. Choose
*More info › Run anyway*.

To remove Ongaku, use *Settings › Apps › Installed apps › Ongaku › Uninstall*. Your library
and settings are kept unless you tick the box to remove them, and your music files are
never touched.

Requires Windows 11 on x64.

## Privacy

Ongaku doesn't send anything about you or your music anywhere. It only goes online for two
things, and you control both:
- **The update check.** It's on by default and runs twice a day while Ongaku is open,
  asking GitHub for the newest release of this repository. You can turn it off in Settings › Updates.
- **Online lyrics** from LRCLIB. This is off unless you turn it on.

Settings live in `%APPDATA%\Ongaku`, and the library and listening history in
`%LOCALAPPDATA%\Ongaku`.

When something goes wrong, Ongaku writes down what, when, and in which part of the app, for
30 days and only on your PC. It never writes down songs, artists, books or folders. Settings ›
Problems shows the list, copies it for when you ask for help, and turns it off.

## Building from source

You need Rust 1.88 or newer, CMake and Windows (MSVC toolchain).

```powershell
cargo run --release -p ongaku-app -- <music folder>
```

To build the installer with Ongaku packed inside it:

```powershell
tools\build-installer.ps1
```

| Path | What |
| --- | --- |
| `crates/ongaku-app/` | The app: window, themes, scenes, both layouts, the library store and folder watching, search, views, lyrics, smart playlists, stats and Wrapped, AIMP import, settings, updates, taskbar buttons |
| `crates/ongaku-engine/` | The audio engine: gapless decoding, crossfade, speed with the pitch kept, WASAPI shared and exclusive output, the equalizer, ReplayGain and limiter, the visualizer tap |
| `crates/ongaku-media/` | The Windows media overlay and media keys |
| `crates/ongaku-problems/` | The list of what went wrong |
| `crates/ongaku-setup/` | The animated installer and uninstaller |
| `design/` | The design system: tokens, the brand book, reference components, icons and logos, and the tools that generate them (Node 20+) |
| `docs/ARCHITECTURE.md` | How the app is put together |

Both exes have a self-test that drives every screen and saves screenshots:
`ONGAKU_SELFTEST=<folder>` for the app and `ONGAKU_SETUP_SELFTEST=<folder>` for the setup
(which installs into that folder and never touches the real Start menu or registry entry).

## Part of the 生活 Suite

<a href="https://github.com/invictus-1/Seikatsu/releases/latest"><img src="https://raw.githubusercontent.com/invictus-1/Seikatsu/main/docs/banner.svg" width="100%" alt="Seikatsu: one home for the whole suite"></a>

Ongaku is one of the apps in the 生活 Suite. [**Seikatsu**](https://github.com/invictus-1/Seikatsu/releases/latest) is the hub: pick the apps you want, install them together, and update them all from one window. [See the whole suite](https://github.com/invictus-1/Seikatsu).

## Licences

Ongaku is free software under the [GNU GPL v3](LICENSE) with [additional terms](ADDITIONAL-TERMS.md):
use it, change it and share it, but share the source too, keep the credits, and don't pass it
off as your own. Versions up to 0.3.2 stay under the MIT licence.

Ongaku is free. The official copy is here. If you paid someone for it, the money didn't go to
the people who made it.

The fonts, libopus, SQLite and the Rust libraries inside it keep their own licences:
see [THIRD_PARTY.md](THIRD_PARTY.md).

<sub>The screenshots use made-up demo songs, artists and books.</sub>
