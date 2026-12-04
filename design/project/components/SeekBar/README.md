# SeekBar

Time on the left, the slider, and length on the right. Clicking the length switches it to time left.

- Provide `position` and `duration` in seconds, and `onSeek(seconds)`. While dragging, the left time follows the thumb and the seek only happens on release.
- `marks`: `[{time, kind}]` in seconds. Chapter edges draw as `line-strong` ticks and `kind: 'bookmark'` as `book` ticks. Use `tone="book"` in books.
