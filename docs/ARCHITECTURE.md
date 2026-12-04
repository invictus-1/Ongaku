# Architecture

Ongaku is a native Windows 11 app written in Rust, with no webview. The design system in `design/project/` is the specification: the native UI must match its reference components in every theme.

## Stack

| Concern | Choice | Why |
| --- | --- | --- |
| Window + UI | `eframe`/`egui` on the `wgpu` backend (D3D12/Vulkan), custom painting for every widget | Immediate mode is fast for long, virtualized lists. Every widget is drawn by us, so themes can change shape (chamfers, glow), not just colour. The same stack works in Shōrui. |
| Decoding | `symphonia` (FLAC, MP3, AAC/M4A/M4B, ALAC, WAV, AIFF, Vorbis) + `libopus` binding for Opus | Pure Rust for most formats, and fast |
| Output | `wasapi` (shared and exclusive, event-driven) | Bit-perfect exclusive mode, low latency, and device change handling |
| Resampling | `rubato` | Only when shared mode needs it. Exclusive mode never resamples. |
| Speed with pitch kept | `signalsmith-stretch` | Audiobook speeds from 0.5× to 3× without chipmunk voices |
| DSP | own biquads (10-band EQ), ReplayGain, crossfade, `realfft` for the visualizer | Small and predictable |
| Tags + art | `lofty` | Reads everything common, including chapters in M4B |
| Library | `rusqlite` (bundled SQLite, WAL) + an in-memory search index | Fast to start, instant search |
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
- **Scenes and motion**: each theme's scene is drawn as one GPU pass behind the UI (gradients, the Synthwave floor, the Netrunner city as instanced quads), with glass regions blurred from it. One animation clock drives springs and fades; the UI requests frames only while something moves. The theme sweep and the Netrunner glitch draw the previous frame from a texture.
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
3. **Library**: folder scan, tags, art cache, search, albums, artists, playlists, and the Deck layout.
4. **Audiobooks**: shelf, book player, chapters, bookmarks, speed, sleep timer.
5. **Make it yours**: settings, custom themes, hotkeys, mini-player, EQ.
6. **Ship**: the animated installer (a small native `ongaku-setup.exe` that shares the theme and scene code; the app payload is appended zstd-compressed and streamed out while the UI animates; per-user install, no admin prompt, ≤ 2 s), uninstaller, signed self-update (as in Dōga), portable mode, CI.
