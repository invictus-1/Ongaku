# IconButton

A square icon button. It is the workhorse of the player bar and rows.

- Provide `icon` and `label`, which is required and becomes the tooltip and the accessible name. Pass `active` for toggles (shuffle, repeat, like): it sets `aria-pressed` and shows the accent dot.
- `variant="play"` is the round accent play button, one per region. `size` is `sm` (32), `md` (36) or `lg` (44, or 64 for play). `badge` prints a small number in the glyph, such as the skip seconds.
