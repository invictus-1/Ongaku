# Installer

Setup is part of the product: it opens instantly, installs in about two seconds and animates the whole way. It is a small native window (720 × 440) on the theme's `Scene`.

- **Welcome**: the logo's stripes slide in from alternating sides, then the panel's lines come in with the theme's entrance. One primary button, Install. Options sits beside it. "Pick a look" re-themes the installer on the spot with the circular reveal, and the app starts in that theme.
- **Installing**: the logo is the progress meter. Its five stripes fill in turn, the percentage counts in mono, the current step swaps in below, and a rain strip plays. The scene moves while it works (the Synthwave floor rolls, the Cassette reels turn).
- **Ready**: the sun pulses once and a check pops in. Open Ongaku launches the app straight into the library.
- **Options**: install location, shortcuts, file types, and per-machine install (the only path that asks for admin).
- Props: `step` (`welcome`, `options`, `installing`, `done`), `progress` (0–1), `theme`, `options`, and handlers `onInstall`, `onOptions`, `onBack`, `onOption(key, value)`, `onTheme(id, point)`, `onBrowse`, `onLaunch` and `onClose`.
- Progress is the real copy progress, smoothed with a spring. The animation never adds time: if the copy finishes first, the meter catches up within 250 ms. Install is per user by default (`%LOCALAPPDATA%\\Programs\\Ongaku`), so there's no admin prompt. The uninstaller uses the same window and keeps your library and bookmarks unless you say otherwise.
