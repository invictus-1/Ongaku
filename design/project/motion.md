# Motion

Motion is how Ongaku shows that it is fast. Everything answers on the frame you click, settles quickly and never makes you wait. Each theme also moves in its own way, the same way it has its own fonts and scene.

## Rules

- **Never wait for an animation.** Input lands on the new state at once, even mid-animation. If a real task finishes before its animation (a scan, an install), the animation catches up within 250 ms.
- Animate only transform, opacity, clip and colour. Never animate layout: sizes are fixed, so nothing reflows.
- Durations: press 90 ms, hover 160 ms, panels 280 ms, views and theme changes 420–620 ms, the scene's colour 900 ms.
- Easing: `--og-ease-out` (fast start, soft landing) for things arriving, `--og-ease-spring` (a small overshoot) for things you touch, such as buttons, the play glyph, hearts and selections. Ambient movement uses `--og-ease-in-out`.
- Draw at the display's refresh rate (60–240 Hz) while something moves, and not at all when nothing does.
- Under reduced motion (Windows *Animation effects* off, or Settings › Motion › Off), everything appears in its final state, the scene is still and the visualizer shows a static level.

## Entrances

Views, rows, cards and panels enter with the theme's entrance, staggered by item (`.og-enter`, with `--i` set to the item's index; the stagger stops after 14 items, so long lists never feel slow).

| Theme | Entrance | Feel |
| --- | --- | --- |
| Studio | rise 12px, 380 ms | calm and precise |
| Liner notes | rise, 440 ms | unhurried, like turning a page |
| Hi-Fi | flicker on in 12 steps, 420 ms | a fluorescent display warming up |
| Cassette | pop from 94% with a spring, 460 ms | soft and toy-like |
| Club | slide 20px from the left, 260 ms | hard and quick |
| Kissa | slow rise, 560 ms | relaxed |
| Netrunner | glitch in: sliced, shifted and colour-split, 380 ms | a signal locking on |
| Synthwave | scan down from the top with a flash, 520 ms | a CRT drawing the frame |

## Moments

- **Play / pause**: the glyph spins in with a spring and the button sends out one ring in `accent` (`book` in books).
- **Like**: the heart pops and throws a small burst of dots.
- **Selection**: the sidebar and segmented controls have one indicator that slides to the new item instead of jumping.
- **Album tiles**: on hover the art lifts 6px, zooms slightly inside its frame and casts a glow in the album's colour. The play button springs up.
- **Track change**: the art and title swap in (rise, scale and un-blur). The scene's tint fades to the new album's colour.
- **Seek**: the thumb grows under the pointer, and the fill follows keyboard steps smoothly.
- **Panels**: the queue, EQ and chapters slide in 18px from the right.
- **Theme change**: the new theme is revealed in its own way, starting from the point you clicked (see below).
- **The scene** drifts and breathes slowly, also while the music is paused: the Synthwave floor rolls, the Cassette reels turn, the Netrunner rain falls, the Club lasers sweep. It stops when the window is hidden or minimized, and when Motion is Off.

## Each theme's details

The moments above have one shape per theme, so a theme feels the same from the first hover to the theme switch. Every detail is a variable written by `design/tools/scene.mjs`, so a nested theme never borrows its parent's.

| Theme | Hover a row | Press | Selection | Track change | Title | Like | Theme switch | Ambient |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Studio | title eases 2px right | gentle squeeze | springy slide | art rises and un-blurs | plain | heart pops, dot burst | circle from the click | glow drifts |
| Liner notes | an ink underline draws itself | the button sinks into the paper | slides and settles, with an ink bar on its edge | art turns in like a page, title writes on left to right | plain | ink stamp, tilted | page wipe, left to right | still paper |
| Hi-Fi | phosphor flicker, then glows | segments flash | jumps in 4 steps like a display | flickers on | typed out with a block cursor ▌ | segments blink, square dots | the display flickers on | refresh band rolls down; clock digits flicker each second |
| Cassette | wobbles like a sticker | presses down like a deck key | bouncy overshoot | the cassette slots in from below | label pops in | sticker slap with a twist | circle with a spring | reels turn |
| Club | instant cut to the accent | strobe | hard snap | hard wipe with a white flash; title slams in | plain | strobe pop | hard wipe with a flash | lasers sweep |
| Kissa | warm lamplight glow fades in | soft | slow glide | the record drops and turns into place | slow rise | slow bloom | slow crossfade | steam rises |
| Netrunner | RGB split and jitter | glitch with a colour split | glitch-jumps in 3 frames, with RGB fringes | glitches in | decrypts from random katakana | pixel pop, square bits | sliced glitch | rain, blinking beacons, a sign that misfires; clock digits split |
| Synthwave | neon tube flickers on | neon flash | glides with a glow | scans down from the top | chrome flash as it scans in | neon heart glow | scanline wipe from the top | grid rolls, the sun breathes |

- The title effect (`FxText`) keeps the real text for screen readers and reaches the final text within 0.9 s. It runs once per change, never on a loop.
- The theme switch reveals the new theme the way that theme moves (`--og-switch`). The old frame is a still texture under the new one, so the switch costs one frame.
- Under reduced motion every detail is off: hovers only change colour, titles appear at once, and theme switches are instant.

## In the app

The native app (`crates/ongaku-app/src/motion.rs`) follows the same curves and durations. Each theme maps to one of eight feels (Lo-fi, Last train and Satoyama move like Studio; Sea of Ink like Liner notes; Orbital like Hi-Fi; Hearth, Jiangnan and Glasshouse like Kissa; Yatai and Night Shift like Synthwave). Everything runs from egui's clock on the UI thread and asks for frames only while something moves.

- **Settings › Look › Motion**: *Full* (everything), *Calm* (hovers fade and selections glide over a still scene; no entrances, pops, glitches or theme reveals) or *Off*. Windows' *Animation effects* off means Off.
- **Built**: hover fades, presses, the sidebar and segmented selections that glide, the play / pause swap with its ring, heart pops with a burst, album tiles that lift, zoom and glow, the seek thumb growing in, page entrances with staggered rows and tiles, the track swap in the player bar and the Deck (with Netrunner's decrypt and Hi-Fi's typed title), and the theme reveal.
- **The theme reveal** paints the old theme's background colour over the new frame and takes it away the new theme's way (circle, wipe, scan, slices or fade). Hi-Fi fades once instead of flickering: a whole window that blinks is unpleasant, and unsafe for some people. It is not a still of the old frame, so it costs nothing to start.
- **Not yet**: panels sliding in, per-theme hover details beyond the fades (RGB split, underline, sticker wobble), and the ambient extras listed above that the scenes don't already do.
- The self-test shoots four frames mid-motion (`view-mid-*.png`).
