# Architecture

Ongaku is a native Windows 11 app written in Rust, with no webview. The design system in `design/project/` is the specification: the native UI must match its reference components in every theme.

## Stack

| Concern | Choice | Why |
| --- | --- | --- |
| Window + UI | `eframe`/`egui` on the `glow` (OpenGL) backend, custom painting for every widget | Immediate mode is fast for long, virtualized lists. Every widget is drawn by us, so themes can change shape (chamfers, glow), not just colour. `glow` starts faster than `wgpu` and is what Shōrui ships; nothing here needs custom shaders, because the scene is rendered on the CPU (below). |
| Decoding | `symphonia` (FLAC, MP3, AAC/M4A/M4B, ALAC, WAV, AIFF, Vorbis) + `libopus` binding for Opus | Pure Rust for most formats, and fast |
| Output | `wasapi` (shared and exclusive, event-driven) | Bit-perfect exclusive mode, low latency, and device change handling |
| Resampling | `rubato` | Only when shared mode needs it. Exclusive mode never resamples. |
| Speed with pitch kept | `signalsmith-stretch` | Audiobook speeds from 0.5× to 3× without chipmunk voices |
| DSP | own biquads (10-band EQ), ReplayGain, crossfade, a small radix-2 FFT for the visualizer | Small and predictable |
| Tags + art | `lofty` | Reads everything common, including chapters in M4B |
| Library | `rusqlite` (bundled SQLite, WAL) + an in-memory search index (milestone 3; the Shell reads folders straight into memory) | Fast to start, instant search |
| Scene | `resvg` (SVG on the CPU, `tiny-skia`) | The still part of each theme's scene is built as SVG from the theme's colours and rendered off the UI thread |
| Windows integration | `windows` crate: SMTC (media overlay and media keys), taskbar thumbnail buttons, tray, global hotkeys, single instance | Native behaviour |

## Shape

```
ongaku.exe
├─ ui thread        egui frame loop; redraws only on input, a timer tick, or audio events
├─ audio thread     decode → DSP (EQ, ReplayGain, stretch) → WASAPI; lock-free ring buffers
├─ analysis         FFT levels for the visualizer (sent to UI ~60 Hz while visible)
├─ library worker   folder scan, tags, art thumbnails, waveform peaks (1 KB per track)
└─ store            SQLite: tracks, playlists, play counts, book progress, bookmarks
```

- **Themes** are generated at build time: `build.rs` reads `design/project/tokens.json` and emits a Rust table for the eight built-in themes. Custom theme files (`%APPDATA%\Ongaku\themes\*.json`) are read at runtime, contrast-checked and hot-reloaded.
- **Scenes and motion**: the still part of each scene (sky, glows, sun, the Netrunner city and its signs, the theme's texture, scan lines) is built as SVG from the theme's colours, the same generator and seed as the design, and rendered by `resvg` on a worker thread, with a blurred, saturated quarter-size copy for the glass to show through. It is redrawn only when the theme, the window size or the cover colour changes (30–140 ms at 1.5× on this machine, off the UI thread; the old scene stays up and cross-fades). Textures and scan lines are computed per pixel, because SVG masks and filters cost up to a second. The moving part (rain, the grid floor, laser beams, tape reels, steam, the Hi-Fi sweep) is painted each frame with the egui painter and only moves while music plays. The UI requests frames only while something moves: 60 fps while playing, none when paused once the bars settle, one a second when minimized.
- **Audiobook progress** is saved every 5 s while playing, and on pause, seek, quit and Windows sleep. Writes are atomic (`.tmp`, then rename). A book is matched by its duration, chapter count and tags, not by path.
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
   - **Waveform seek**: peaks are decoded on a worker thread when a track starts (milestone 3 stores them during the scan).
   - **Checks**: `ONGAKU_SELFTEST=<dir>` screenshots every theme and view and logs timings; `ONGAKU_SELFTEST_SOAK=<s>` adds a playing and a paused phase. Measured on this machine at 1.5× scale: first frame 240–350 ms after launch, 0.15 ms of UI work per frame, about 10% of one core while playing at 60 fps, 0% paused.
   The design's fonts (Geist, Geist Mono, Bricolage Grotesque, Newsreader, DotGothic16, Rajdhani, Audiowide) are built into the exe from `crates/ongaku-app/assets/fonts`; the variable ones are set to each weight and width through egui's axis tweaks, and display text sits on Bricolage's baseline whatever the face. Yu Gothic and Segoe UI Symbol still come from Windows for Japanese and symbols. A release must ship the `*-OFL.txt` licence files next to the exe.
   Still open: memory settles near 140 MB but peaks around 190 MB while themes change (scene renders and the GL driver), over the 150 MB budget. Theme motion details (hover, press, entrance and swap animations, the theme sweep) and keyboard navigation of the lists are not in yet. Liked songs are not saved yet.
3. **Library**: folder scan, tags, art cache, search, albums, artists, playlists, and the Deck layout.
4. **Audiobooks**: shelf, book player, chapters, bookmarks, speed, sleep timer.
5. **Make it yours**: settings, custom themes, hotkeys, mini-player, EQ.
6. **Ship**: the animated installer (a small native `ongaku-setup.exe` that shares the theme and scene code; the app payload is appended zstd-compressed and streamed out while the UI animates; per-user install, no admin prompt, ≤ 2 s), uninstaller, signed self-update (as in Dōga), portable mode, CI.
