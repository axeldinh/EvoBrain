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

## Up the shape dial with the gradient, then the photo cliff

**Shape to 1.** Both lineages above went shape 0.55 → 0.8 → 1, with spread 0.8 throughout and 400k ticks per step. In total that is 1.2M ticks from old level 7 to shape 1 (items from 0.6 to 1).
- Selectivity at the end: ×3.3 and ×2.6.
- Probed frozen at exactly old level 20 (shape 1, no spread): ×3.0 and ×2.6.
- Control probe (both kinds look alike): ×0.89 and ×0.92, so they read the pattern.
- The old numbered ladder (levels 8 → 20) took about ten steps of 400–800k ticks to reach ×2.7–3.7, and lost one of its two lineages on the way.

**Photo.** From those shape-1 worlds, 400k ticks per step:
| | uniform (spread 0) | gradient (spread 0.8) |
|---|---|---|
| jump 0 → 0.8 | both seeds collapse | both seeds collapse |
| 0 → 0.4 | ×2.6, ×1.8, no newcomers | ×2.0, ×1.8, no newcomers |
| then 0.4 → 0.7 | seed 1 holds at ×1.4 (population ~215); seed 2 collapses | seed 1 sinks to ×1.1, population 239 → 126, newcomers again; seed 2 collapses |

So the gradient rescues **shape** jumps but not the **photo cliff**. That fits the old diagnosis. On the photo levels the problem was never surviving a jump: while the pattern still works, nothing selects for reading the photo. A gradient keeps pattern-heavy items on the easy side, so it doesn't change that. The targeted fix is still decoys (`pattern_swap`, a plain setting that works with dials).

Fix found on the way: `probe --control` did nothing with dials on (the items' look came from the dials). It now drops the dials first.

**Decoys at the cliff.** From the photo-0.4 worlds (uniform) to photo 0.7 with 30% decoys (`pattern_swap=0.3`), 400k ticks: both seeds collapse (×1.0, population at the floor, decoy and honest accuracy both 0.50). That includes seed 1, which held photo 0.7 without decoys. Two pressures at once is too much. Next: small automatic steps (auto level with dials moves 0.05 at a time) left running for millions of ticks, on the phone or the Mac.
