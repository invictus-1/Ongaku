# TrackRow

One row of the song table. Usually rendered by `TrackList`; use it alone for search results and the queue.

- Provide `track`, `index`, `current`, `playing`, `selected`, `liked` and `compact`, plus handlers `onPlay`, `onSelect` and `onLike(v)`.
- The grid columns are fixed: number, title, artist, album, format, time, like. Keep that order wherever rows appear.
