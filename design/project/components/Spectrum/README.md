# Spectrum

The visualizer, drawn on one canvas. Its default style comes from the theme's `--og-viz`: rounded bars in Studio and Cassette, LED segments in Hi-Fi, bars with falling peak caps in Club, a single line in Liner notes and Kissa, **rain** in Netrunner (a dense full-width strip coloured from `accent` through `viz-mid` to `book` across the frequencies), and **mirror** in Synthwave (glowing bars around a centre line).

- Provide `playing`, and optionally `bars` (32 for a panel, 128–192 for a full-width strip), `height` (px) and `variant` (`auto`, `bars`, `segments`, `peaks`, `line`, `rain` or `mirror`). In Settings the listener can choose any style for any theme, or Off.
- **The strip** is a Spectrum across the full window width, between the main area and the transport (see the Deck screen). It is on by default in the Deck layout, and optional in the Modern layout.
- In the app, feed it real FFT levels from the audio thread. The preview fakes them. It stops when the window is hidden and draws a still frame under `prefers-reduced-motion`. Glow (Netrunner, Synthwave) is a canvas shadow and can be turned off in Settings.
