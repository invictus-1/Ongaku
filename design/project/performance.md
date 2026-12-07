# Snappy by design

Speed is part of the design, not an engineering afterthought. These budgets hold on a mid-range Windows 11 laptop with a library of 100,000 songs, and the components are shaped so the app can meet them.

| Moment | Budget |
| --- | --- |
| Cold start to a usable window | ≤ 600 ms. The last view and the queue are restored from a snapshot, not rebuilt. |
| Press play to first sound | ≤ 50 ms for a local file |
| Gapless transitions | 0 ms of silence, with the next track decoded ahead |
| Search, per keystroke | results ≤ 16 ms, from an in-memory index |
| Scrolling any list | 60 fps or better (120 on fast displays), with no blank rows |
| Theme switch | the new theme is ready in one frame; the sweep plays over it in ≤ 620 ms and never delays input |
| Scene | one GPU pass behind the UI, ≤ 1 ms per frame; still when hidden or minimized |
| Animations | start on the frame of the input, run at the display's refresh rate, and draw nothing when nothing moves |
| Install | ≤ 2 s on an SSD, with the window open in ≤ 150 ms |
| Idle while playing | < 1% CPU with the window minimized, and no visualizer work while it is hidden |
| Memory | < 150 MB with a 100k-song library |

## What the design does to meet them

- **Fixed row heights** (`row-h`, `row-h-compact`) let every list be virtualized. Never let a row grow to fit its content: truncate with an ellipsis and show the full text in a tooltip.
- **Art is decoded once per size** (`art-sm`, `art-md`, `art-lg`) into a thumbnail cache. Lists show a `Art` placeholder until a thumbnail lands, at the same size, so nothing shifts.
- **Placeholders are generated, not loaded**: `Art` draws from the title with token colours, with no image request.
- **No layout animation.** Motion is limited to colour, opacity, clip and transform, so nothing triggers layout. Entrances stagger at most 14 items, so a long list is never slow to appear.
- **The scene is drawn once** behind everything and blurred only where glass sits. Its moving parts (floor, reels, rain, lasers) run only while music plays.
- **The visualizer runs on one `requestAnimationFrame`**, reads levels from the audio thread and stops whenever the window is hidden, minimized or `prefers-reduced-motion` is set.
- **One click, one result.** No confirmation dialogs for things that can be undone. "Removed from queue" comes with an Undo instead.
- **Native, no webview.** The UI is drawn by the app's own renderer on the GPU, it only redraws when something changes, and while playing it redraws just the regions that move (seek, meters, visualizer).
- **Waveforms are precomputed**: peaks are calculated once during the library scan and stored at about 1 KB per track, so a waveform seek bar costs nothing at play time.
- **Keyboard first**: Space plays or pauses, ←/→ seek 5 s, Ctrl+←/→ go to the previous or next track or chapter, Ctrl+K searches, B adds a bookmark in a book, Ctrl+1…8 switch themes. The media keys and the Windows media overlay (SMTC) always work, even when the window is hidden.

## Where the app stands (speed pass, December 2026)

Measured by the self-test (`ONGAKU_SELFTEST`, with `ONGAKU_FAKE=100000` for the large library). It logs whole-frame CPU per frame, a start-up timeline with memory at each step, and a sampler that records the UI thread's call stacks whenever a frame runs past 25 ms.

| Moment | Measured |
| --- | --- |
| Cold start | first frame at 0.36–0.47 s; about 0.3–0.44 s of that is the window and OpenGL before the app's own code starts. Fonts take 0.5 ms (the Windows fallbacks are memory-mapped), and the media overlay registers on its own thread |
| Search, 100k songs | 0.3–3 ms |
| Frame cost | median 0.5–0.7 ms, 99th percentile under 5 ms |
| Playing | 58 fps at 12–14% of one core |
| Nothing moving on screen | about 15 frames a second while playing, 4 in the mini player or with Motion Off. 60 only while a live scene or visualizer shows; the Deck's spectrum strip no longer keeps it drawing after the Deck is closed |
| Minimized while playing | 1–1.7% of one core (budget < 1%) |
| Memory, demo library | 99 MB working set once loaded |
| Memory, 100k songs | 175–190 MB working set once loaded (budget 150). The library itself is about 80 MB: 24 MB for the song records, 10 MB for the search index, 8 MB for paths |

Known slow spots: on the first import of a very large library, one frame waits about 0.3 s on the graphics driver while the import is still writing to the database. The first visit to a cover-heavy view can spend 20–90 ms uploading covers, depending on how busy the GPU is; covers are uploaded at most 8 a frame, and list rows use 96 px covers.
