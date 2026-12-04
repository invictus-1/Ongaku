# BookPlayer

The audiobook hero: art, title and chapter, time left adjusted for speed, a seek bar that can follow the chapter or the whole book, 30-second skips, speed chips, the sleep timer and bookmarking.

- Provide `book`, `chapter` (`{title, index, count}`), `position` and `duration` (book), `chapterPosition`, `chapterDuration` and `chapterStart` (seconds), `playing`, `speed`, `sleep`, `scope` and `marks`, plus handlers `onPlayPause`, `onSkip(delta)`, `onSeek(sec, scope)`, `onSpeed`, `onSleep`, `onScope` and `onBookmark`.
- Everything in it is `book`-toned and the title is serif. The theme motif runs along its top edge.
- See the Audiobooks section for resume, sleep and bookmark behaviour.
