# Run notes: single sensors on any row of a 2D eye (Dec 16, 2026)

## Why
On the camera path (eye 24×5, shape 1, photo 1, auto level on), a seed-1 lineage ran 850k ticks and climbed to likeness 0.35 at ×7–8 selectivity. **None** of its sensors were off the middle row. The 1D eye shows almost nothing of the picture: a same-grey cat and cup differ by about one pixel above noise (photo-likeness run notes). So the lineage could only go by the brightness cue that likeness removes.

The reason was in the code. Mutation drew new single sensors from `n_inputs(retina_pixels)`, which covers the middle row only (slots `0..cols`). Only sensor sheets, with their `rows` gene, could reach the other rows. A sheet is a costly way to try one pixel.

## Change
`Genome::mutate_rows` (used by births and copies). With an eye of `rows` rows:
- a new single sensor reads any pixel of the eye;
- a sensor that drifts to a neighbour can move up or down as well as sideways;
- it sits on the brain sheet at its column, shifted across a little by its row, as sheet neurons do.

With one row everything is exactly as before: a level 34 world gives the same save file, byte for byte.

## Test run
Both arms start from the same world: the seed-2 camera-path lineage at 150k ticks (likeness 0). Each runs 600k ticks with auto level on, single seed.

| | middle row only (before) | any row |
|---|---|---|
| sensors off the middle row | 12% → 5% | 12% → **86%** |
| first step up (likeness 0.1) | 425k | 350k |
| end | likeness 0.2, ×10.2 | likeness 0.2, ×13.9 |
| neurons | 36 | 47 |

Probes of the frozen populations, 30k ticks each:

| likeness | middle row only | any row |
|---|---|---|
| 0.2 (as evolved) | ×4.4 | ×6.1 |
| 0.67 | ×2.6 | ×3.7 |
| 1 | **×0.57** (prefers the cup) | **×1.34** |
| 1, control (both look alike) | ×0.82 | ×0.86 |

- With middle-row sensors only, the lineage falls into the old trap at likeness 1. It prefers the cup, so it still goes by the leftover brightness.
- With any-row sensors, it is above its control at likeness 1. It reads some of the picture before selection ever asked for it.
- One seed and one lineage, so this is a pointer, not a result. Next: the same comparison on seed 1, and an auto run left going to likeness 1.
