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
- **The scene** drifts and breathes slowly while music plays: the Synthwave floor rolls, the Cassette reels turn, the Netrunner rain falls, the Club lasers sweep. It stops when playback pauses or the window is hidden.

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

The native app implements the same curves and durations. Springs and fades run on the UI thread from one animation clock. The theme sweep draws the old frame from a texture under the new one with a circular mask. The glitch draws the view's texture three times with channel offsets for a few frames. The scene is one GPU pass behind the UI.
