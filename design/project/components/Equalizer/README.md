# Equalizer

A 10-band graphic EQ (31 Hz to 16 kHz, ±12 dB in 0.5 dB steps), with presets and a curve drawn through the bands.

- Provide `gains` (10 numbers), `onChange(gains)`, `enabled` and `onToggle`. Presets come from `Ongaku.eqPresets`. If the gains match no preset, none is selected.
- Double-click a band, or press 0 on it, to reset it. The arrow keys step 0.5 dB.
- The engine applies a matching pre-gain so boosts never clip. Show a `danger` "Clipping" note only if clipping still happens.
