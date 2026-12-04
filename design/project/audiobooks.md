# Audiobooks

Audiobooks are a separate part of the app, not a filtered view of the music library. A book remembers its place, so it never shuffles, never scrobbles and never auto-advances into music. On this side everything uses the `book` colour and the serif type.

## What counts as a book

- A folder of files, or a single `.m4b`/`.m4a`/`.mp3` with chapters, under a folder the listener marked as an audiobook folder. The listener can also move any album into Audiobooks from its menu, with "This is an audiobook".
- One book is one item, however many files it has. Embedded chapters are used when present. Otherwise each file is a chapter, named by its title tag and then its file name.

## Shelf

- Order: **Continue listening** (started, not finished, most recent first), then **New** (never started), then **Finished** (collapsed).
- `BookCard` shows the art, the title in `book-title`, the author in `ink-muted`, a `book` progress bar and the time left as words ("6 h 40 m left"). A finished book shows "Finished" with a check, with no progress bar.
- The primary action is **Resume** (a `book` fill with `on-book` text). It jumps 5 seconds back from the saved place so the listener can catch the sentence again. The rewind amount is a setting.

## Book player

- Hero area: art at `art-lg`, title, author, narrator, then the current chapter in `book-ink`.
- Time left is the big number (`time-xl`), adjusted for speed: "4:12:07 left at 1.25×". Chapter progress shows below it with its own small time left.
- The seek bar can follow the book or the chapter (a toggle beside it, chapter by default). Bookmarks appear as `book` ticks on the seek bar, chapter edges as `line-strong` ticks.
- Transport: skip back 30, play/pause, skip forward 30. The skip amounts (10/15/30/60) are a setting and the number is shown in the glyph. Previous and next chapter sit in the chapter list, not the transport.
- **Speed**: 0.8×, 1×, 1.1×, 1.25×, 1.5×, 1.75×, 2× as chips, plus ± steps of 0.05× for fine control. Speed is kept per book, and pitch is always preserved.
- **Sleep timer**: Off, 15 m, 30 m, 45 m, 60 m and *End of chapter*. The last 10 seconds fade out. Shaking the mouse or pressing a key in the final minute adds 5 minutes.

## Bookmarks

- Press `B` or the bookmark button to add one at the current time, labelled with its chapter. A note is optional: the note field opens focused and Enter saves it, so a bookmark never interrupts listening.
- `BookmarkItem` shows the time (`time`, in `book-ink`), the chapter, the note in `book-body` and when it was made ("Yesterday"). Clicking it jumps there, and its menu has edit, copy timestamp and delete.
- The Bookmarks view lists every bookmark across books, grouped by book, and is searchable.
- Ongaku also adds an automatic **last place** marker that is not a bookmark. If the listener jumps far away by accident, "Back to 1:02:14" appears for 10 seconds.

## Progress is sacred

- The position is saved every 5 seconds while playing, and again on pause, on seek, on quit and on Windows sleep. Writes are atomic (`.tmp` then rename), so a crash never loses more than 5 seconds.
- Progress belongs to the book, not the file path. Renaming or moving the folder keeps it, because books are matched by duration, chapter count and tags.
