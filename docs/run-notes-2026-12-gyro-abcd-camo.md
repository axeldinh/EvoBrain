# Run notes: phone turn undone, ABCD control, camouflage ladder (Dec 16, 2026)

Follows the revision plan (15 Dec) and the "Next" list of the common-fate run notes: undo the phone's own rotation before the motion cells; ABCD forced off vs evolvable; both kinds camouflaged, motion cells on vs silenced. CLI on a 2-core cloud box, seeds 1 and 2.

## 1. The phone's own turn, undone (code, tested offline)

New `ego` module and Android gyroscope reader (`android_gyro.rs`, NDK sensor API). The gyroscope axis, sign, scale (frame widths per radian) and the gyro–camera clock delay (0 to 200 ms) are all learned from the camera, by matching each frame's column profile with the last and picking the turn that predicts the slide best. The camera eye's motion cells now compare with the last frame sampled again through the shifted gaze (exact), not an interpolation of coarse retina columns.

Tests (synthetic textured room, phone sweeping about its y axis, 12-pixel eye):

| | motion cells firing |
|---|---|
| turn not undone | 35% |
| turn undone | 1% |
| turn undone, an object drifting by itself | 11% |

Calibration found: axis y, 1.09 widths/rad (true 1.1), delay exact, r = 0.9997. Not yet tried on a real phone: the stats line under the camera picture shows what it learned, and **Undo turn** switches it off to compare.

## 2. ABCD rule forced off vs evolvable (new setting `abcd_rule`)

Level 34 from scratch, 800k ticks, mean of the last 10 rows:

| | rule evolvable | rule forced off |
|---|---|---|
| seed 1 | ×8.0 (rule on in 12% of agents) | ×8.0 |
| seed 2 | ×3.8 (rule on in 85%) | **×10.1** |
| neurons (s1 / s2) | 15 / 55 | 88 / 88 |

Frozen probe of the seed-2 "evolvable" population (30k ticks): rule kept ×2.71, rule switched off ×2.81. So the lineage carries the rule but does not depend on it, and the forced-off arms did as well or better. **So far the ABCD rule does not help on level 34**; two seeds, so a pointer, not a result. It stays evolvable for now, but it is not the lever.

## 3. Both kinds camouflaged

**Jump.** Level-34 lineages (rule evolvable) moved straight to level 43 (both camouflaged, poison sways), 500k ticks: all four arms (2 seeds × cells on/off) collapse to ×1.0, population at the floor, newcomers again. Same cliff as the plain jumps in the dials notes.

**Ladder with the gradient.** From the rule-off level-34 lineages: dials motion = 1, camouflage 0.25 → 0.5 → 0.75 → 1, spread 0.8, 300k ticks per step, `abcd_rule=false`, motion cells on vs silenced:

| camouflage | s1 on | s1 silenced | s2 on | s2 silenced |
|---|---|---|---|---|
| 0.25 | ×3.4 | ×3.5 | ×4.8 | ×4.4 |
| 0.5 (food hidden) | ×2.3 | ×2.2 | ×3.1 | ×3.0 |
| 0.75 | ×1.3 | ×1.4 | ×2.1 | ×2.0 |
| 1 (both hidden) | ×1.0 | ×1.0 | ×1.1 | ×1.2 |
| motion cells, share of sensors | 10% → 18% | (silent) | 7% → 1% | (silent) |

- The gradient keeps lineages alive all the way (no collapse, no newcomers), unlike the jump, but selectivity melts to ×1 at full camouflage in every arm.
- Lineages do grow motion cells now (seed 1: 18% of sensors), but frozen probes show they do not use them: seed 2 at camouflage 0.5, ×2.70 with cells vs ×2.67 silenced; at 0.75, ×1.67 vs ×1.74.
- Likely reason: both kinds move, so ON/OFF transients fire for both. What tells them apart is *how* they move (food glides one way, poison sways back and forth), and a transient cell does not report direction.

## Next

- **Direction-selective motion cells** (leftward / rightward, Reichardt-style: a column's change paired with its neighbour's last-tick change). Glide vs sway is a direction-consistency cue; test with the same ladder and probes.
- Try the gyro undo on the phone: watch the stats line while turning slowly in a still room; it should settle in a few seconds with r above 0.9.
- ABCD: a third and fourth seed before deciding anything more.
