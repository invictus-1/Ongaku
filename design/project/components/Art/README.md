# Art

Album or book art. When there is no image it draws a placeholder from the title in the theme's colours, so there is no request and nothing jumps when the real art arrives.

- Provide `title`, and optionally `src` (a thumbnail at the exact size), `seed` and `size` (`sm` 40, `md` 168, `lg` 320, or a number).
- Never filter or tint real art. Corners follow `--og-corner`, and art at 48px or smaller uses `radius-xs`.
