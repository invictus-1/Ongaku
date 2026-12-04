# Icons

The Ongaku icon set has 40 glyphs on a 24×24 grid with a 1.75 stroke and round caps and joins. `play`, `pause`, `prev`, `next` and `more` are filled; the rest are outlines.

- The files draw in `currentColor`, which shows as **black** when used through `<img>`. In the app, use the `Icon` component (the same paths inline) so icons take the text colour: `ink-muted` at rest, `ink` on hover, `accent-ink` or `book-ink` when active.
- Transport: `play`, `pause`, `prev`, `next`, `shuffle`, `repeat`, `repeat-one`, `skip-back`, `skip-fwd` (the skip seconds are printed over them by `IconButton`'s `badge`).
- Library: `note` (Songs), `disc` (Albums), `mic` (Artists), `folder`, `playlist`, `queue`, `grid`, `list`, `search`, `heart`.
- Audiobooks: `book`, `bookmark`, `bookmark-add`, `speed`, `moon` (sleep timer), `clock`.
- Sound and settings: `volume`, `volume-low`, `mute`, `eq`, `tune` (Settings), `wave`, `headphones`, `palette` (themes).
- Utility: `more`, `plus`, `check`, `close`, `chevron-right`, `chevron-down`, `expand`.
- The source of truth is `design/tools/icons.mjs` in the app repo, which builds both these files and the bundle.
