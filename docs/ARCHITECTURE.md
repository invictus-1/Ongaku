# Architecture

Ongaku is a native Windows 11 app written in Rust, with no webview. The design system in `design/project/` is the specification: the native UI must match its reference components in every theme.

## Stack

| Concern | Choice | Why |
| --- | --- | --- |
| Window + UI | `eframe`/`egui` on the `glow` (OpenGL) backend, custom painting for every widget | Immediate mode is fast for long, virtualized lists. Every widget is drawn by us, so themes can change shape (chamfers, glow), not just colour. `glow` starts faster than `wgpu` and is what Shōrui ships; nothing here needs custom shaders, because the scene is rendered on the CPU (below). |
| Decoding | `symphonia` (FLAC, MP3, AAC/M4A/M4B, ALAC, WAV, AIFF, Vorbis) + `libopus` binding for Opus | Pure Rust for most formats, and fast |
| Output | `wasapi` (shared and exclusive, event-driven) | Bit-perfect exclusive mode, low latency, and device change handling |
| Resampling | `rubato` | Only when shared mode needs it. Exclusive mode never resamples. |
| Speed with pitch kept | own WSOLA stretcher (`stretch.rs`) | Audiobook speeds from 0.5× to 3× without chipmunk voices. `signalsmith-stretch` needs libclang to build; WSOLA is small and suits speech, and at 1× it is skipped, so music stays bit-perfect. |
| DSP | own biquads (10-band EQ, `dsp.rs`), ReplayGain, a small radix-2 FFT for the visualizer; crossfade later | Small and predictable |
| Tags + art | `lofty`, plus our own chapter readers (`chapters.rs`) | `lofty` reads tags and art; chapters come from the MP4 chapter track, Nero `chpl` and ID3 `CHAP` frames |
| Library | `rusqlite` (bundled SQLite, WAL) + an in-memory search index | Fast to start, instant search |
| Scene | `resvg` (SVG on the CPU, `tiny-skia`) | The still part of each theme's scene is built as SVG from the theme's colours and rendered off the UI thread |
| Windows integration | `windows` crate: SMTC (media overlay and media keys), taskbar thumbnail buttons, tray, global hotkeys, single instance | Native behaviour |

## Shape

```
ongaku.exe
├─ ui thread        egui frame loop; redraws only on input, a timer tick, or audio events
├─ audio thread     decode → DSP (EQ, ReplayGain, stretch) → WASAPI; lock-free ring buffers
├─ analysis         FFT levels for the visualizer (sent to UI ~60 Hz while visible)
├─ library worker   store load, rescan, tags, then waveform peaks at background priority (600 B per track)
├─ art loader       covers decoded once and cached as JPEG thumbnails in %LOCALAPPDATA%\Ongaku\art
└─ store            SQLite in %LOCALAPPDATA%\Ongaku\library.db: tracks (with chapters), peaks, likes, plays, playlists, session, book places, bookmarks
```

- **Themes** are generated at build time: `build.rs` reads `design/project/tokens.json` and emits a Rust table for the twelve built-in themes. Custom theme files (`%APPDATA%\Ongaku\themes\*.json`) are read at runtime, contrast-checked and hot-reloaded.
- **Scenes and motion**: the still part of each scene (sky, glows, sun, the Netrunner city and its signs, the theme's texture, scan lines) is built as SVG from the theme's colours, the same generator and seed as the design, and rendered by `resvg` on a worker thread, with a blurred, saturated quarter-size copy for the glass to show through. It is redrawn only when the theme, the window size or the cover colour changes (30–140 ms at 1.5× on this machine, off the UI thread; the old scene stays up and cross-fades). Textures and scan lines are computed per pixel, because SVG masks and filters cost up to a second. The moving part (rain, the grid floor, laser beams, tape reels, steam, the Hi-Fi sweep) is painted each frame with the egui painter and only moves while music plays. The UI requests frames only while something moves: 60 fps while playing, none when paused once the bars settle, one a second when minimized.
- **Settings** live in one `%APPDATA%\Ongaku\settings.json` (serde, every field defaulted, so older and newer files load). It is written whole through a `.tmp` file and a rename. The first launch reads the older `settings.txt` once and leaves it in place; a file that doesn't parse is moved to `settings.json.bad` rather than overwritten. A change on the Settings page applies in the same frame: the look restyles the theme, the output reopens, the equalizer and ReplayGain go to the engine, and hotkeys re-register.
- **Audiobook progress** is saved every 5 s while playing, and on pause, seek, switching books and quit. Each save is one SQLite statement in WAL mode, so a crash keeps the last complete save and loses at most 5 s. Windows sleep is covered by the 5-second save; there is no separate sleep hook yet. A book is matched by its title, author, chapter count and length (rounded to 5 s), not by path, so moving or renaming its folder keeps the place.
- **Budgets** (see `design/project/performance.md`): ≤ 600 ms cold start, ≤ 50 ms to first sound, 0 ms gaps, ≤ 16 ms search, < 1% CPU when minimized, < 150 MB with 100k songs.

## Milestones

1. **Engine**: open a file, play gaplessly through a folder, WASAPI shared and exclusive, seek, volume, and SMTC/media keys.
   *Done* (core): `crates/ongaku-engine` decodes with symphonia and reads ahead across tracks for gapless play (tested sample for sample). It skips broken files without a gap and seeks sample-accurately. Output is WASAPI in either mode:
   - **Shared**: Windows converts to its mix format. Volume is a smoothed perceptual curve.
   - **Exclusive**: the device plays each track at its own rate in the best format it takes (32-bit int, float, 24-in-32, packed 24, 16). Samples pass through untouched at 100% volume, so it is bit-perfect (tested). If the device refuses, the track plays in shared mode and `OutputInfo::note` says why in plain words.
   - **Devices**: pick one by id or follow the Windows default. Switching devices or modes mid-song carries on from what you were hearing. Device notifications reopen the stream when the default changes or the chosen device comes back. A lost device falls back to the default, and an output that can't open keeps retrying.
   - **`crates/ongaku-media`**: the Windows media overlay and media keys (SMTC) without a window. It shows the title, album, art and timeline, and passes play, pause, next, previous and seek back to the player.
   To try it, run `cargo run --release -p ongaku-engine --example ongaku-play -- <folder> [--exclusive] [--device <name>]`.
   The overlay names the app after the executable until the installer registers an AppUserModelID (milestone 6). Still open: unplugging a device was tested only through notifications, not physically. Resampling for devices that can't play a rate in exclusive mode is not done yet: those tracks fall back to shared mode.
2. **Shell**: the window, theme table from tokens, Modern layout, player bar, track list, the visualizer and waveform seek.
   *Done* (first pass): `crates/ongaku-app` builds `ongaku.exe`.
   - **Themes**: `build.rs` turns `tokens.json` into a palette per theme and the shared sizes, and `design/tools/icons.mjs` into the icon table; each theme's character (corners, chamfer, display face, case, glow, visualizer style, glass) is ported from `bundle.css`. Themes switch live from the Themes view and are remembered.
   - **Layout**: sidebar (brand, search, Songs, Albums, Themes, Add folder), the album page (hero with cover, actions and visualizer, then the track list), Songs, the Albums grid, and the player bar (now playing, transport, shuffle, repeat, waveform seek, format badge, exclusive-mode toggle, volume). Glass panels show the blurred scene; Netrunner's panels are chamfered.
   - **Library**: folders from the command line, drag and drop or Add folder are read on worker threads with `lofty` (21 demo tracks in 5 ms) and grouped into albums. Covers come from embedded art or the folder, decoded off the UI thread; the cover's main colour tints the scene. Albums without art get the design's placeholder compositions.
   - **Visualizer**: the engine keeps the audio it has sent to the device and where the listener is (`Player::recent_audio`), so the spectrum shows what is audible now. Each theme draws it its own way (bars, line, segments, peaks, rain, mirror).
   - **Waveform seek**: peaks are decoded on a worker thread when a track starts, unless the store already has them (milestone 3).
   - **Checks**: `ONGAKU_SELFTEST=<dir>` screenshots every theme and view and logs timings, with its own store in `<dir>\data` and nothing saved to your settings; `ONGAKU_SELFTEST_SOAK=<s>` adds a playing and a paused phase. Measured on this machine at 1.5× scale: first frame 240–350 ms after launch, 0.15 ms of UI work per frame, about 10% of one core while playing at 60 fps, 0% paused.
   The design's fonts (Geist, Geist Mono, Bricolage Grotesque, Newsreader, DotGothic16, Rajdhani, Audiowide) are built into the exe from `crates/ongaku-app/assets/fonts`; the variable ones are set to each weight and width through egui's axis tweaks, and display text sits on Bricolage's baseline whatever the face. Yu Gothic and Segoe UI Symbol still come from Windows for Japanese and symbols. A release must ship the `*-OFL.txt` licence files next to the exe.
   Still open: memory settles near 140 MB but peaks around 190 MB while themes change (scene renders and the GL driver), over the 150 MB budget. Theme motion details (hover, press, entrance and swap animations, the theme sweep) are not in yet.
3. **Library**: folder scan, tags, art cache, search, albums, artists, playlists, and the Deck layout.
   *Done* (first pass):
   - **Store**: `store.rs` keeps tracks (with their mtime and size), waveform peaks, liked songs, play counts, listening time (a row per minute or less of listening, in `listens`, and one per counted play, in `play_events`, which the Stats page in `app/stats.rs` totals in local time), playlists and the session in SQLite (WAL; each thread opens its own connection). At launch the stored library is shown first. A rescan then stats every file and reads tags only for new or changed ones, in parallel. A root that is offline (an unplugged drive) keeps its songs. A second launch on the demo library rescans in 1 ms with nothing changed.
   - **Library**: `library.rs` builds albums (by album artist, or by folder and title so "feat." credits don't split one), artists (album artists and track artists, not "Various artists") and the folder tree, sharing each name through `Arc<str>`. After the scan the peaks pass runs at Windows background priority. The waveform then comes from the store, so it draws at once.
   - **Art**: covers are decoded off the UI thread at two sizes (256 and 512 px) and cached on disk as JPEG, keyed by album and file time. Albums with no art are remembered, so their files aren't opened again. The memory cache keeps 160 thumbnails and evicts the least recently used.
   - **Search**: an in-memory index of folded text (lower case, accents removed, full-width to ASCII, katakana to hiragana) searched with `memchr`. Every word must match, and title matches rank first. Results are grouped into artists, albums and songs.
   - **Views**: Songs, Albums, Artists and an artist's page, Folders (with breadcrumbs; one root opens straight into its contents), Playlists, a playlist (rename, delete, drag to reorder, remove with Undo), Liked songs, Queue and Search. Every row has a menu: Play, Play next, Add to queue, Add to playlist, Go to album or artist, Show in Explorer, Remove. Lists are virtualized, and their rows are cached until the library, likes, playlists or queue change.
   - **Deck**: the second layout from the design: the now-playing panel, the list with a quick filter, tabs for the queue, all songs, liked songs and each playlist, the full-width visualizer strip, and the big transport with waveform seek. Switch layouts in Themes or from the Deck's palette button.
   - **Keyboard and session**: Ctrl+K or Ctrl+F searches. Up, Down, Page Up, Page Down, Home, End, Enter and Delete work in the current list. Space plays or pauses, the arrows seek 5 s, Ctrl+arrows skip, Alt+Left or the mouse back button goes back, and Ctrl+1 to 8 pick a theme. The queue, the song, the position, the view and the Deck tab come back paused at the next launch (`Player::set_queue_paused`; queue edits use `Player::edit_queue`, which never interrupts the song). A play counts at half the song or 30 s.
   - **At 100,000 songs** (`cargo test --release -p ongaku-app -- --ignored --nocapture hundred_thousand`, and `ONGAKU_FAKE=100000` with `ONGAKU_SELFTEST` for the real window): written to the store in 0.7 s, read back in 0.14 s, built in 0.19 s; search takes 0.2–2.8 ms per keystroke; UI work stays at 0.16 ms per frame on average. Memory rises by about 45 MB (working set about 200 MB against about 155 MB for the demo library).
   Still open: the 150 MB memory budget is missed, mostly by the scene and GL driver rather than the library. Sorting by column, multi-select, smart playlists and watching folders for changes (a rescan happens at launch and on Add folder) are not done. The demo library has no cover art, so its screenshots show placeholders; a unit test covers folder art, the JPEG cache and the no-art marker, and embedded art goes through the same path after `lofty` reads it.
4. **Audiobooks**: shelf, book player, chapters, bookmarks, speed, sleep timer.
   *Done* (first pass):
   - **What a book is**: files under a folder marked as an audiobook folder (*Add audiobook folder* on the Audiobooks page, kept as `book_folder` lines in the settings), any `.m4b`, and any album moved over with *This is an audiobook* in its menu (a book's menu moves it back). One album group is one book, its files in disc and track order. Chapters come from the files; without them each file is a chapter, named by its title tag. The narrator is the composer tag. Books stay out of Songs, Albums, Artists, Folders and search, and get no waveform pass.
   - **Speed**: `stretch.rs` is a WSOLA time stretcher (25 ms Hann windows at 50% overlap, a ±10 ms similarity search) in the engine's decode thread, so the pitch stays put from 0.5× to 3×. Positions stay in book time. Speed is kept per book, and music always plays at 1×. Tested: 4 s of audio at 1.5× plays in 2.67 s and reports the right position across a track change; the self-test measures 1.99× at 2×.
   - **Audiobooks page** (the design's AudiobookScreen):
     - The book player: art, title, author and narrator, the chapter, and the time left at the current speed. A seek bar follows the chapter or the whole book, with bookmark and chapter ticks. Then back 30, play and forward 30, Bookmark, speed chips with ±0.05 steps, and sleep chips.
     - The shelf below it: Continue listening (latest first), New, and Finished (folded).
     - The panel on the right: the chapters (done ones checked, the current one with its time left and progress), then the book's bookmarks.
   - **Bookmarks**: B or the Bookmark button adds one at the current time and opens its note field. Enter saves; Escape leaves it with no note. Each has Edit note, Copy time and Delete (with Undo). The Bookmarks page lists them all, grouped by book, with a search over notes, chapters and titles.
   - **Book mode** in the player bar and the Deck:
     - The bookmark button replaces the heart, and sleep and speed replace shuffle and repeat.
     - ±30 s replace previous and next, the seek bar follows the chapter, and the queue button opens the chapters.
     - The Deck shows the book in its now-playing panel and the chapters under "Now reading".
     - Arrows move 5 s, Ctrl+arrows move by chapter, and media keys skip 30 s.
   - **Place**: Resume starts 5 s back. A book that was playing comes back paused at the next launch. A jump of more than a minute offers "Back to h:mm:ss" for 10 s. A book that ends goes to Finished and starts over next time.
   - **Sleep timer**: 15, 30, 45 or 60 minutes, or the end of the chapter. The last 10 s fade out; moving the mouse or pressing a key in the last minute adds 5 minutes.
   - **Checks**: the self-test, given `ONGAKU_BOOKS=<folder>`, screenshots four book screens: the Audiobooks page, a book in Liner notes, the Bookmarks page and the Deck in book mode. It then plays the demo books through the real engine: a jump across files, 2× speed, a bookmark, the sleep timer's fade and pause, and a book running to its end. Unit tests cover the three chapter formats, grouping books and their chapters, and the store.
   - **Still open**:
     - ~~The rewind and skip amounts are fixed~~: they are settings now (milestone 5).
     - The stretcher is tuned for speech, not music.
     - Chapters in Vorbis comments (Ogg, Opus, FLAC) and cue sheets are not read.
5. **Make it yours**: settings, custom themes, hotkeys, mini-player, EQ.
   *Done* (first pass):
   - **Settings page** (sidebar › Settings, Ctrl+Comma), in six sections:
     - *Appearance*: the theme (built in or custom), Match Windows with a light and a dark theme, layout, visualizer (any theme's, or off), the Deck strip, glow (on, soft, off), scene (full, still, plain), scene follows the album, glass (clear, frosted, solid), an accent colour, density (compact rows) and interface size (90–130%).
     - *Playback*: output device, exclusive mode, what is playing now and what stands between it and bit-perfect, ReplayGain (off, track, album) and a pre-amp.
     - *Equalizer*: the design's Equalizer, with presets.
     - *Audiobooks*: back and forward amounts (also used by the media keys), rewind on resume, and the starting speed for new books.
     - *Keys*: every action, in Ongaku and everywhere.
     - *Library*: music and audiobook folders (add, stop reading), the page to open at start-up, and whether to resume.
   - **The look** is applied to a copy of the theme (`Theme::with_look`), so the built-in tables never change. An accent colour derives `accent-ink`, `accent-soft` and `on-accent`, and is refused, with the reason, when nothing can carry text on it at 4.5:1 or it is too close to the theme's book colour (1.5:1).
   - **Custom themes**: *Duplicate* writes the current theme to `%APPDATA%\Ongaku\themes\<id>-copy.json`: every colour token, plus corners, chamfer, display face, case, tracking, glow, visualizer, glass and blur, and the built-in theme whose scene it paints. The folder is checked once a second, and a saved file reloads at once. Each file is contrast-checked with the design's pairs (text 4.5:1, faint text and focus 3:1, accent against book 1.5:1); a failing pair is listed under *Your themes* with a colour that would pass, and the theme still loads. A file that doesn't parse is listed with the error. A file named after a built-in theme gets `-custom` added, so built-ins can't be overwritten.
   - **Equalizer and ReplayGain** (`dsp.rs`) run in the output thread as samples are written, so a change is heard within a buffer, with no re-decoding. Ten RBJ biquads in f64 (a low shelf at 31 Hz, peaks at octave spacing, a high shelf at 16 kHz), with headroom equal to the largest boost so nothing clips. ReplayGain tags are read with the file (ID3 `TXXX`, Vorbis comments, iTunes freeform atoms, APE), carried with each chunk, and limited by the tagged peak. With the equalizer off, ReplayGain off and the volume at 100%, the samples pass untouched, so exclusive mode stays bit-perfect. Tested: a 1 kHz cut lands at −12 dB while 100 Hz moves under 0.6 dB; the low shelf boosts the lows with headroom; tags read from FLAC, MP3, M4A and Ogg made with ffmpeg (`ONGAKU_TEST_RG`).
   - **Hotkeys** (`keys.rs`): twelve actions, each with a binding in Ongaku and one that works everywhere. Click a binding and press the keys; Backspace clears, Esc cancels, and keys already used by another action move. Everywhere hotkeys need Ctrl or Alt, are registered with `RegisterHotKey` on a thread of their own, and keys another app holds are named on the page. A test registers one and checks that a second registration is reported as taken. Ctrl+1–8 (themes), Esc, Alt+Left, arrows, Enter and Delete stay fixed.
   - **Mini player** (Ctrl+M): the same window as a 540×96 bar, always on top and without a frame, at the bottom right of the screen: art, title, the transport (book mode included) and a seek line. Drag it anywhere; it docks to a screen edge it ends near. Ctrl+M, a double click or the expand button bring the full window back where it was.
   - **Checks**: the self-test screenshots a listener's own look (another accent, solid glass, LED meters, compact rows), five Settings sections in five themes, and the mini player. Unit tests cover the settings file (migration, missing, unknown and bad values, a broken file), theme files (a duplicate loads back the same, a failing pair is listed), the accent check, the built-in palettes against the same check, key bindings, global hotkey registration, the equalizer's response and ReplayGain's peak limit.
   - **Still open**:
     - Crossfade, motion (reduced or off) and entrance styles, window material (Mica or Acrylic), art shape and size, the seek bar style, and playlist columns.
     - Resuming long music tracks where they stopped, and start minimized to the tray (there is no tray yet).
     - Theme files can't change the scene's own layers yet, only the colours it is drawn in.
6. **Ship**: the animated installer (a small native `ongaku-setup.exe` that shares the theme and scene code; the app payload is appended zstd-compressed and streamed out while the UI animates; per-user install, no admin prompt, ≤ 2 s), uninstaller, signed self-update (as in Dōga), portable mode, CI.
