# Search hover flicker, 2026-12-28

Leonardo reported that hovering Search sometimes made the button flicker on screen before it disappeared.

## Cause

The hover dwell is 20ms. The frame sequence was:

1. Cursor enters Search. The button paints enabled, then the hover trigger records entry and schedules a repaint for the remaining dwell.
2. A repaint inside the dwell, from the timer or from pointer movement, paints the pending button disabled with dimmed input colors.
3. At 20ms the search fires. Checking starts and Search hides on the next frame.

So a dimmed Search could show for one or two frames between the enabled button and no button. Whether it was noticeable depended on repaint and vsync timing, which is why it happened only sometimes. The PC log around the report shows overlay repaints at 54 to 92 fps with search triggered by hover, so extra frames inside a 20ms dwell are expected.

Geometry, cursor and label were already identical in both states. Only background, border and text color changed.

## Fix in v0.4.182

Pending Search stays functionally disabled with hover sense only. Leaving still cancels, a click still cannot bypass the 20ms dwell, and a parked cursor still never repeats. Its paint and geometry are now identical to the enabled button, so the only visible transition is Search disappearing when checking starts.

The same helper serves gear, gem and currency Search buttons.

## Tests

- Core frame sequence test: visible enabled, visible pending through the dwell, fire once, hidden while checking, parked cursor does not repeat, leaving cancels and re-arms.
- App source test: pending branch uses hover sense, shared width and enabled paint constants, with no dimmed input colors.

Windows proof is still Leonardo hovering Search in game after updating.
