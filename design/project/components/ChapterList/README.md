# ChapterList

The chapters of the playing book, in the right panel. Finished chapters get a check, and the current one shows a `book-soft` row with its own progress and time left.

- Provide `chapters` (`[{title, duration}]`), `current` (index), `position` (seconds into the current chapter) and `onSelect(i)`.
- Selecting a chapter starts it from the beginning, and "Back to …" offers the old place for 10 seconds.
