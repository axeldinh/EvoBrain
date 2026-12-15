# Run notes: common fate, motion cells and the ABCD rule (Dec 15, 2026)

Build: PR #26 (ABCD rule, camouflage levels 42–44, retina motion cells). CLI, 2-core cloud box.

## Setup
- Level 34 from scratch (light food glides, dark poison sways), seeds 1 and 2, 800k ticks.
- Each saved lineage then moved to **level 42** (food camouflaged in the brick wall's texture, drifting; poison plainly dark) for 500k ticks, twice: motion cells on (`motion_cells=true`) and silenced (`motion_cells=false`).

## Results
| | level 34 at 800k | level 42, cells on (last 10 rows) | level 42, cells silenced |
|---|---|---|---|
| seed 1 selectivity | ×6.1 | ×2.81 | ×2.94 |
| seed 2 selectivity | ×5.0 (700k) | ×2.12 | ×2.20 |
| share of sensors that are motion cells | — | 0.4% / 0.7% | (3.2% / 0.4%, silent) |

- **Motion cells: no effect yet.** Lineages barely grow them (under 1% of sensor neurons), and silencing them changes nothing. Likely reason: on level 42 selectivity can come from avoiding the plainly dark poison alone, so finding camouflaged food by its motion is not what separates winners. Level 43 (both kinds camouflaged) is the cleaner test; not run yet.
- **ABCD rule spreads.** 30% of founders start with it; after 1.3M ticks 55–90% of agents carry it. Both lineages evolved B ≈ +1 to +1.3 (a synapse strengthens when its presynaptic neuron fires, whatever the postsynaptic one does); seed 1 also C ≈ +1.1 (strengthens when the postsynaptic neuron fires), seed 2 A ≈ +0.4 with D ≈ +0.4. Not yet shown to help: no run with the rule forced off.
- Selectivity drops from ×5–6 (level 34) to ×2–3 (level 42): the camouflage is hard.

## Next
- Level 43 (both camouflaged), cells on vs silenced, from these lineages.
- ABCD forced off vs evolvable, same start.
- Phone: undo the phone's own rotation (gyroscope) before the motion cells, as the arena undoes the body's turn.
