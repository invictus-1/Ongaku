# Volume

The mute button and volume slider, as one unit.

- Provide `value` (0 to 1), `onChange`, `muted` and `onMute`. The icon follows the level. Muting keeps the level so unmuting restores it.
- The volume is linear on screen and mapped to a perceptual curve in the engine. The scroll wheel over it steps 2%.
