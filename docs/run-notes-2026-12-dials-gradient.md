# Run notes: dials and the map gradient (Dec 15, 2026)

## Setup
- Seeds 1 and 2: dials all at 0 (= old level 7) from scratch, 600k ticks. Both found a lineage (selectivity ×6.3 and ×5.3).
- Each lineage then jumped to **shape 0.55** (between old levels 14 and 15: same average grey, smaller items, poison −60), for 400k ticks:
  - **uniform**: `--spread 0`, every item at 0.55;
  - **gradient**: `--spread 0.8`, items born from 0.15 (left edge) to 0.95 (right edge); the same 0.55 on average.

## Results (400k ticks after the jump)
| | uniform | gradient |
|---|---|---|
| seed 1 | collapsed at once: population at the floor (40), ~700 newcomers per 50k ticks, selectivity ×0.9–1.2, brains shrink to ~6 neurons | survived, no newcomers; selectivity ×1.7 → ×2.2; brains 24 → 41–45 neurons |
| seed 2 | collapsed the same way (~830 newcomers per 50k ticks, ×1.0) | some newcomers early (86–100 per 50k), none after 150k; ×1.5 → ×2.2; brains 38 → 55 neurons |

- The same jump that kills a lineage outright is survived with the gradient, and brains grow to cope.
- Accuracy is about the same on items born on the easy and hard half (0.61/0.61 and 0.60/0.59), and meals are split 50/50 between the halves. So the lineages did not just retreat to the easy side; they ate everywhere at the same accuracy. How much of the rescue comes from the easy half keeping them fed vs from learning step by step is not settled by these runs.

## Next
- Same comparison at the cliffs the old levels hit: photos (old 22→23), camouflage.
- Auto level with dials and a gradient, from all at 0, left running.
