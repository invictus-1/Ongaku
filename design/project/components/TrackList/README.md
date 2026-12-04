# TrackList

The song table. Its rows are fixed at `row-h` so the app can virtualize 100k rows.

- Provide `tracks` (`[{id, title, artist, album, duration, codec?, detail?}]`), `currentId`, `playing`, `selectedId` and `liked` (a map), plus handlers `onPlay(id)`, `onSelect(id)` and `onLike(id, v)`. Set `compact` for `row-h-compact`.
- Double-click or Enter plays. Hovering the number shows a play button. The playing row shows a live meter and an `accent-ink` title on `accent-soft`.
- Columns can be hidden but never wrap. Durations are right-aligned in `time`.
