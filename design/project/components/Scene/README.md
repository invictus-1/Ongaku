# Scene

The background of the whole window. Each theme paints its own scene, and every view sits on it, so the window reads as one picture rather than boxes on a pattern.

- **Studio**: a soft glow tinted by the playing album, and a faint 音 watermark. **Liner notes**: ruled paper fading down the page. **Hi-Fi**: the bloom of a fluorescent display over dot glass and scanlines. **Cassette**: label stripes along the top and two tape reels that turn while music plays. **Club**: two laser beams sweeping through haze. **Kissa**: warm lamplight and wood grain. **Netrunner**: a neon city with lit windows, digital rain and scanlines. **Synthwave**: a striped sun setting on the horizon, stars, and a grid floor that rolls toward you while music plays.
- Wrap the window in `Scene` and pass `playing` and `tint` (the playing album's colour; `Ongaku.artTint(title)` for placeholder art). The tint fades over 900 ms when the album changes.
- **Text never sits on the scene.** Anything with text goes on glass (`--og-glass`: `surface` at 84–92% with a background blur). Contrast is checked against glass over the brightest colour of every scene.
- Layouts place the horizon with `--og-horizon` and the sun with `--og-sun-x`. The scene is drawn once per frame behind everything and moves only while music plays. It stops when the window is hidden, and under reduced motion it is still.
