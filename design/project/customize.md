# Make it yours

Ongaku is meant to be customized, and every option is cheap. A change applies in the next frame, needs no restart and never moves a control while you are using it. All settings live in one `settings.json`, and Settings › Appearance shows a live preview beside each option.

## Look

| Setting | Options | Default |
| --- | --- | --- |
| Theme | the eight themes, or *Match Windows* (a light and a dark theme of your choice) | Studio |
| Layout | **Modern** (sidebar, view, player bar) or **Deck** (art panel, playlist, playlist tabs, visualizer strip, big transport) | Modern |
| Visualizer | Theme default, Bars, LED segments, Peaks, Line, Rain, Mirror, Off | Theme default |
| Visualizer strip | On or off, height 48–120px, above or below the transport | On in Deck |
| Seek bar | Waveform or line | Waveform in Deck, line in Modern |
| Glow | On, soft or off (Netrunner and Synthwave) | On |
| Motif | On or off (the theme's background texture) | On |
| Accent override | Any colour. Ongaku derives `accent-ink`, `accent-soft` and `on-accent` from it and refuses a colour that can't reach 4.5:1 for text, saying why | Theme accent |
| Density | Comfortable (`row-h`) or compact (`row-h-compact`) | Comfortable |
| Text size | 90–130% | 100% |
| Art | Square or rounded, panel size S / M / L | Theme |

## Custom themes

- A theme is a small JSON file in `%APPDATA%\Ongaku\themes\`. It has the same token names as `tokens.json` plus the character values (corners, chamfer, display font, motif, visualizer, glow). "Duplicate theme" in Settings writes one for you to edit.
- Ongaku reloads a theme file as soon as you save it, and checks its contrast with the same rules as the built-in themes. A failing pair is listed in Settings with the fix, and the theme still loads.
- Themes can be shared by sending the file. Built-in themes can't be overwritten, only duplicated.

## Behaviour

- **Playlist columns**: show, hide and reorder number, title, artist, album, format, rating, plays and time. Group by album, artist, folder or none.
- **Mini-player**: a compact always-on-top bar (art, title, transport, seek) that docks to a screen edge. Toggle it with Ctrl+M.
- **Hotkeys**: every action can be rebound, including global hotkeys that work while another app is focused. The media keys and the Windows media overlay always work.
- **Playback**: gapless, crossfade (0–10 s, never applied inside an album), ReplayGain (track, album or off), WASAPI shared or exclusive (bit-perfect), output device, and resume position for music too (on by default for tracks over 20 minutes).
- **Audiobooks**: skip amounts, rewind on resume, default speed and sleep options (see Audiobooks).
- **Start-up**: the view to open, whether to resume playback, and start minimized to tray.

## Rules for options

- Every option has a sensible default, so a new listener never has to open Settings.
- No option may break the theme rules. Contrast, focus rings and the accent/book split survive every combination.
- An option that costs speed (glow, a tall strip at 240 Hz) says so in its description. None of them may break the budgets in "Snappy by design".
