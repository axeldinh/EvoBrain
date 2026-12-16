# Run notes: photo likeness, and how much a 12-pixel eye can see (Dec 15, 2026)

## Photo-native path (no pattern)
Old level-7 lineages (brightness readers, seeds 1 and 2) went straight to photo 1 (cat vs cup, no pattern; cheap brains, poison 45, food ×2), then raised **likeness** in uniform steps of 400k ticks:

| likeness | seed 1 | seed 2 |
|---|---|---|
| 0 (cat +0.25 brighter, cup −0.25 darker) | ×9.9 | ×7.3 |
| 0.33 | ×6.7 | ×5.2 |
| 0.67 | ×2.5 | ×2.2 |
| 0.67 → 1 (old level 25) | collapse | collapse |
| 0.67 → 0.85 | collapse | collapse |
| 0.67 → 1 with spread 0.6 | collapse | collapse |

Probes of the frozen likeness-0.67 populations:
- as is: ×2.4 in both seeds;
- both kinds look alike (control): ×1.07 and ×1.04, so they do use what they see;
- at likeness 0.85: ×1.35 and ×1.42;
- at likeness 1: ×0.72 and ×0.67. They now *prefer* the cup, so they still go by the leftover brightness difference and not the picture.

Same trap as before, in a new place: the easiest cue (brightness) carries the lineage while it lasts, and nothing reads the picture's arrangement.

## Is the picture even visible?
Ideal-observer check (`photo_separability_probe`, ignored test): same-grey cat vs cup, at photo 1 and likeness 1. The table counts the pixels that differ by more than twice the eye's noise.

| eye | item at 8 | 15 | 25 | 40 |
|---|---|---|---|---|
| 12×1 (default) | 4 | 1 | 1 | 1 |
| 12×5 | 24 | 9 | 5 | 1 |
| 24×5 | 44 | 21 | 14 | 1 |
| 48×9 | 182 | 77 | 48 | 14 |

With the default 1D eye, a cat and a same-grey cup differ by about one pixel above noise beyond touching distance. The photo cliff is at least partly an eye problem: there is almost nothing to read. Eye rows (switchable live) give 5–10× more evidence.

## The same ladder with 5 eye rows
From the likeness-0.67 worlds, switched to 5 eye rows (live), 400k ticks per step:

| | seed 1 | seed 2 |
|---|---|---|
| 0.67, now 5 rows | ×3.0 (from ×2.5), reads 3.5 pixels, **no** sensors off the middle row | ×2.7 (from ×2.2), reads 7 pixels, 23% of sensors off the middle row |
| 0.85 | collapse | **survives**, ×1.2–1.4, reads 10.6 pixels |
| 1 | collapse | collapse |

The lineage that took up the new rows is the one that survived 0.85; the one that ignored them died as before. Two seeds only, but it points the same way as the ideal-observer table. The picture has to reach the brain before selection can favour reading it, and a lineage has to grow its eye while an easier cue still pays.

## Next
- Grow the eye first: rows on from the start of the photo path (likeness 0), and longer steps (≥800k) near the end, where the cue runs out.
- Make the eye's size cheaper or evolvable so it can grow when it pays.

## Eye first: 5 rows from the start of the photo path
Old level-7 lineages, photo 1, **5 eye rows from the first step**, steps of 400k ticks (likeness 0, 0.33) then 800k (0.67, 0.8, 0.9, 1):

| likeness | seed 1 | seed 2 |
|---|---|---|
| 0 | ×9.8 | ×7.4 |
| 0.33 | ×6.7 | ×5.2 |
| 0.67 | ×2.7 | ×2.4 |
| 0.8 | ×1.5 (survives) | ×1.4 (survives) |
| 0.9 | collapse | collapse |
| 1 (from the dead 0.9 worlds) | collapse | collapse |

Rows from the start got both seeds one step further than before (0.8, where the 1-row ladder died at 0.85). But probes of the frozen likeness-0.8 brains are ×1.6 at 0.8, ×1.1 at 0.9, and ×0.68 and ×0.81 at 1. At likeness 1 they still prefer the cup, so they still go by brightness, not the picture.
- Seed 1 never used the extra rows (no sensors off the middle row, 3.4 pixels read).
- Seed 2 used some (15% of sensors off the middle row, 10.8 pixels read).

## What this says
- Each step of likeness removes brightness, and the lineages keep tracking what is left of it rather than switching to the picture.
- Rows help only a little, and only if they are taken up.
- The shape ladder worked because the last cue standing (bright–dark–bright vs dark–bright–dark) is a simple arrangement 12 pixels can carry. A cat vs a same-grey cup at 12 columns is not.

Candidates:
- a wider eye (24–48 columns; a new world) on this same path;
- photos that are easier as pictures (two objects with clearly different shapes);
- many more ticks per step near the end (auto level, on the Mac, overnight).

## Wider eye: 24 columns × 5 rows (new worlds), from scratch on the photo path
Seeds 1 and 2: photo 1, likeness 0 from scratch (no level-7 start), then up the likeness dial; steps of 800k / 400k / 800k… ticks. The chain stops when a lineage collapses.

| likeness | seed 1 | seed 2 | (12×5 eye, for comparison) |
|---|---|---|---|
| 0 | ×9.2 | ×12.8 | ×9.8 / ×7.4 |
| 0.33 | ×7.5 | ×9.4 | ×6.7 / ×5.2 |
| 0.67 | ×4.2 | ×4.5 | ×2.7 / ×2.4 |
| 0.8 | ×2.7 | ×2.3 | ×1.5 / ×1.4 |
| 0.9 | ×1.5 → ×1.8 (survives) | collapse | collapse / collapse |
| **1 (old level 25)** | **×1.4 (survives, 800k ticks)** | — | — |

**Seed 1 is the first lineage to tell a cat from a cup with exactly the same greys.**
- Frozen probe at likeness 1: ×1.42.
- Control probe (both kinds look alike): ×0.97.
- The one-pixel cue is 0.

Its brains grew from 39 to 83 neurons between likeness 0.9 and 1, now read 12.4 pixels (from 2.4), and 11% of their sensors are motion cells.

At likeness 1 the likeness-0.67 brains still preferred the cup (×0.55); the likeness-0.9 brains were already neutral (×1.02). The picture-reading formed during the 0.9 and 1 steps.

One seed of two, so this is a first existence proof, not a rate.

Takeaway: the wider eye was what was missing. Every step held a better selectivity than with 12 columns, and the last steps became possible.

## More seeds, and photo views
**Seed 3**, the same 24×5 path, reached likeness 1 too:

| likeness | 0 | 0.33 | 0.67 | 0.8 | 0.9 | 1 |
|---|---|---|---|---|---|---|
| selectivity | ×11.4 | ×7.8 | ×3.8 | ×3.0 | ×2.3 | ×2.1 |

Frozen probe at likeness 1: ×2.02. Control: ×1.00. Its brains have 117 neurons and read 21 pixels, 24% of them off the middle row; 11% of its sensors are motion cells.

So far the 24×5 path reaches old level 25 in **2 seeds of 3** (1 and 3). Seed 2 died at 0.9.

**Photo views** (each item shows its photo zoomed by up to ±30%, shifted and mirrored):
- Added to seed 1's likeness-1 lineage: views 0.5 brought the population down to newcomers, views 1 killed it at once, and so did views 0.25. That lineage is too fragile at likeness 1 to absorb a new difficulty.
- **Seed 4**, views 0.5 from the very start of the 24×5 path: ×7.6 at likeness 0, ×5.3, ×3.1, ×1.9 at 0.8. It died at 0.9.

Next for views: their own small steps, *after* a lineage is established at likeness 1 and has time to strengthen (seed 3, at ×2, is the better candidate).
