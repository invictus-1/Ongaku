# Slider

The horizontal slider under seek and volume. The value is 0 to 1.

- Provide `value`, `onChange(v, how)` (`how` is `drag` or `key`) and `label`. `onCommit` fires when a drag ends: seek there, not on every move.
- Optional: `tip(v)` for the hover label, `marks` (`[{at, kind}]`, where `kind: 'bookmark'` draws a `book` tick), `buffered`, `step` and `tone`.
- The thumb appears on hover or focus. Arrow keys step, Page Up/Down step ×4, and Home/End jump to the ends.
