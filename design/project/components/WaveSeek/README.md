# WaveSeek

A seek bar drawn as the song's waveform. The played part is in `accent` (`book` in books), the rest is in `line-strong`, and an `ink` playhead marks the position. Hovering shows the time under the pointer.

- Provide `peaks` (an array of 0–1 values, about 1,000 per track), `position`, `duration` and `onSeek`, and optionally `marks` (bookmarks as `book` ticks), `tone` and `height` (default 48).
- The engine computes peaks once, during the library scan, and stores 1 KB per track, so drawing costs nothing at play time. While a track's peaks aren't ready yet, fall back to `SeekBar`.
- The seek bar style (waveform or line) is a setting. The Deck layout defaults to waveform.
