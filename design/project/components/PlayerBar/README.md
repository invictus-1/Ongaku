# PlayerBar

The bottom bar: what's playing, the transport and seek, then the queue, EQ and volume. It is the same in every view.

- Provide `track` (`{title, artist, album, src?, seed?, chapter?}`), `playing`, `position` and `duration`, plus handlers: `onPlayPause`, `onSeek`, `onPrev`, `onNext`, `onShuffle`, `onRepeat` (`off` → `all` → `one`), `onLike`, `onVolume`, `onMute`, `onQueue`, `onEq` and `onExpand`.
- `mode="book"` swaps in book controls: 30-second skips, speed, sleep and bookmark, all in the `book` colour. Pass `speed`, `onSpeed`, `sleep`, `onSleep`, `onSkip`, `onBookmark` and `marks`.
- It spans the full window width, at `playerbar-h` tall. Never hide it while something is loaded.
