# Run notes: level 5 (Clutter), stuck at selectivity ×1.6

A phone run exported on 2026-12-12 (build `f560779`): tick 5.16M, 400
agents, one founder lineage, generation 2179. Auto level and auto boost on.
It reached level 5 at tick 4.63M, used all 3 boosts there and stopped
("Stuck at ×1.6 below ×2.0: all 3 boosts used here").

## What the stats show

- **Edible meals stay at 50%.** Across the level-5 rows: 50.1% of 473k
  meals. Level 4 was the same (49.7% of 25k). Novices and experienced
  agents match (0.497 vs 0.503), so nothing is learned in a lifetime.
- **That is the grazed map, not blindness.** Of the 600 items the world
  can hold, 117 were lying (49 edible, 68 poison). Regrowth was 1.56 items
  a tick and the agents ate 1.56 a tick: everything that grows is eaten
  by someone, so the meals match the 50/50 regrowth whatever the brains
  prefer. (The README already says the edible share "sticks near 50%";
  selectivity is the number to watch.)
- **Selectivity was a real preference, measured noisily.** In a grazed
  world the meals are fixed at 50/50, so selectivity is just
  poison lying ÷ edible lying, and it was read from a single count of the
  map at the end of each row. That count swung from 29% to 52% edible, so
  selectivity swung from ×0.9 to ×2.7 from row to row while the population
  held steady (correlation with the edible share: −0.91). Pooled, it was
  about ×1.6.
- **Brains shrank as the boosts made them cheaper.** The brain's share of
  energy fell from 34% to 11%; brains went to about 4.8 neurons, 6
  synapses, reading 1.3 pixels. The Hebbian mix fell from 0.021 to 0.003.
  Boosts cut brain costs by 58% and nearly doubled regrowth; at the
  400-agent cap the extra food was eaten too, and selectivity did not move.

## Probes (frozen population, 20k ticks)

| World | Meals good / poison | Selectivity |
|---|---|---|
| As saved (grazed) | 3951 / 3757 | ×1.11 |
| As saved, pattern removed | 3849 / 3820 | ×1.00 |
| Plenty of food (`food_regrowth=20`) | 14912 / 11039 | ×1.35 |
| Plenty of food, poison looks like food | 11641 / 11648 | ×1.00 |

With plenty of food the brains eat 57% edible, and the preference
disappears exactly when the two kinds look alike: **they do see the
banded pattern**, weakly. My first reading of the summary ("a coin flip,
they haven't learned") was wrong; it took the 50% meals at face value.

## Experiment: does costlier poison help?

From the save, 400k more ticks each, auto level and boost off:

| | A: as saved (poison −25, boosted) | B: poison −48.8, regrowth back to 0.8 |
|---|---|---|
| Population | 400 (cap) | 55–100, 93 newcomers from the safety net |
| Edible meals (last 200k ticks) | 50.0% | 53.2% |
| Neurons / brain energy | 4.5 / 10% | 26 / 50% |
| Probe, plenty of food | ×1.42 | ×1.32 |
| Probe control (look-alike) | ×1.01 | ×0.90 |

With poison at −48.8, eating blind no longer pays (+50 and −48.8 at
50/50). The population fell close to the safety net and brains grew five
times larger, but the probe shows no better discrimination after 400k
ticks (about 670 generations in B, 110 in A). B's higher share of edible meals comes from
fewer mouths: less grazing leaves more choice. So "make mistakes costly"
is not a quick fix, and the auto boost was left as it is.

## Code changes

- **Selectivity counts the items lying every tick** (`stats.rs`,
  `world.rs`, `auto.rs`): the stats row and each auto-level sample now
  divide by the items lying averaged over the row or sample, not by one
  count at its end. Edible share in the stats is that average too. Old
  save files load as before (new fields default to zero, and a sample
  with no ticks counted falls back to the old count). New test:
  `selectivity_uses_items_lying_over_the_period`.
  Resuming this save for 20k ticks, rows of 2000 ticks now read
  ×1.61–×1.74 (they swung ×0.9–×2.7 before).
- **`evobrain probe --control`** runs the same frozen population a second
  time in a world where poison looks like food (same colour, no spot,
  same photo, no sway, no decoys). ×1 there means the first selectivity
  came from sight. Probe now also turns auto boost off, and reports
  selectivity from the stats row (same per-tick averaging).

- **Random newcomers only for the first 200 births.** Neither run ever
  kept a random newcomer's lineage: the phone run's 150 random newcomers
  (all before tick 2.3M) left no descendants, and in test B the 70
  survivors all still descend from founder 81 after 16 random and 78
  copied newcomers. After 200 births the safety net copies survivors
  only (random again if nobody is left). New stat: share of the living
  descending from a random newcomer (`newcomer_lineage_share`). A safety
  net that adds nobody was considered and left out: one collapse would
  end the whole experiment.

## Ideas not tried yet

- **A cap that scales with the population**, or a smaller `max_population`
  at levels where the map is grazed: choosing only changes a diet when
  something is left to choose from.
- **Auto level on probe-style selectivity**: measure with plenty of food
  every so often instead of in the grazed world.
- **Step back down** to level 4 and let it run without boosts: level 4's
  50% meals came from grazing too, and its probe value is unknown.

## Commands

```
evobrain probe --load world.json --ticks 20000 --set food_regrowth=20 --control
evobrain run --load world.json --ticks 400000 --set auto_level=false \
    --set auto_boost=false --set poison_energy=-48.8 --set food_regrowth=0.8
```
