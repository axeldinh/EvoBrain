# Towards seeing: object segmentation and recognition from a camera

Design doc · December 2026 · status: proposal

## 1. Goal

**End goal:** an evolved EvoBrain brain, running on a phone camera or a
laptop webcam, that picks out an object from the background
(segmentation: *which pixels are the object*) and tells a few kinds of
object apart (recognition), and keeps learning while it watches.

**The project's rules still hold:** no fitness function, no loss, no
labels given to the brain. The only thing we design is the environment.
Brains grow from a genome, learn during life, and lineages that eat
enough reproduce.

**Honest target.** No spiking, plasticity-based network today segments
natural images the way deep networks do. A realistic and still striking
end point:

- a 32×24 to 64×48 greyscale view;
- one hand-held object separated from a fairly plain background;
- 2–4 kinds of object told apart;
- improving within minutes from the user's taps.

Anything beyond that is a bonus.

## 2. Decisions

| Decision | Choice |
|---|---|
| Starting point | **From scratch.** No hand-designed ancestor brain. |
| Colour | **Greyscale first** for the vision path; colour can come back later. |
| World | **One world: the arena.** No separate picture world. It grows towards photos and the camera. |
| Body | **Wheels stay.** In a first-person view turning slides the image sideways; it never rotates it. |
| Eye | **1D by default.** The number of eye rows is a setting (`retina_rows`, default 1). 2D is an option that can be switched on, or never used. |
| Rendering | **Stays 1D ray casting**, to keep the cost down. One ray per column, as today; a 2D eye never casts extra rays. Its rows are filled from each column's hit (distance, item height), like old column-based 3D games. |

The final camera stage needs a 2D eye to outline objects. Everything
before it works with 1D, and the same genome works for both (§5.2), so
2D can be switched on when 1D runs out of room, and switched off again.

## 3. Where we are

From the README and a quick benchmark (Dec 10, 2026):

- **World:** a 2D arena seen through a **1D colour retina**: 12 pixels ×
  RGB, ray-cast, first person. Six hand-raised levels: colours → hues →
  shades → patterns → clutter → switch.
- **Genome:** neuron types with count genes, sheet position and spread;
  wiring rules with probability, weight and radius. Each sensor type reads
  **one world value** (one channel of one pixel), and sensors can move,
  appear and disappear.
- **Learning:** STDP that is **entirely dopamine-gated**
  (`Δw = lr · dopamine · eligibility`), plus co-activity synapse growth and
  pruning of weak synapses. There is no homeostasis.
- **Results:** level 1 evolves a lineage in 150k–350k ticks, with
  selectivity ×4–×7 (Braitenberg-like reflexes). Levels 3–4 stall at
  ×1.1–×2. Big steps between levels kill lineages; small steps work.
- **Speed:** level 1 runs at about **5,800 ticks/s** with about 40 agents of
  about 11 neurons and 4 synapses (2-core cloud box, `--release`). The
  synapse loop touches every synapse every tick.

## 4. The core problem: evolution's search cost

Evolution is a very slow search. Animal vision took hundreds of millions
of years and enormous populations. We have a laptop and a phone. Whatever
the genome has to *specify directly* sets how hard the search is:

- If every sensor and synapse is a gene, a bigger eye means many more
  sensor genes. Most mutations break something, and the search stops
  making progress. Today one sensor type per pixel-channel scales
  linearly with eye size.
- If the features (edge detectors, blob detectors) have to be *evolved*,
  every generation must find them again by chance.

Real brains get around this in three ways. This design copies all three.

1. **The genome is a growth program, not a wiring diagram.** About 20k
   genes build billions of synapses from rules such as "this cell type,
   tiled over this area, connects to neighbours within this radius". Zador
   calls this the *genomic bottleneck*. EvoBrain already does it for
   hidden types; we extend it to the eye.
2. **Learning during life finds the features.** Simple Hebbian learning
   with competition, on natural images, gives V1-like edge detectors
   (Olshausen & Field). Evolution then only has to find *learning rules
   and layouts that learn well*. That is a much smaller search, and it is
   the reason the result can carry over to a camera: a learning rule adapts
   to new images, fixed wiring does not.
3. **Motion is a free teacher.** Infants group pixels that move together
   into one object long before they know categories (Spelke). A world
   where things move gives a segmentation signal without labels.

## 5. Design

### Principles

| # | Principle | Why |
|---|---|---|
| P1 | **Evolve rules, not wiring.** Genome size must not grow with eye size. | Keeps the search small as the eye grows. |
| P2 | **Topographic sheets.** The eye and early layers are retina-ordered grids whose size is a gene. | Local receptive fields and repeated structure, with no extra genes. |
| P3 | **Learning finds features; evolution tunes learning.** | Features are found once per life, not once per lucky mutation. |
| P4 | **Childhood.** Young agents look around with plasticity on before they must feed. | Selects for rules that learn good features from experience. |
| P5 | **Segmentation pays through the body.** Eating rewards precise outlines. | IoU-like pressure with no fitness function. |
| P6 | **The image source is pluggable early.** | Any brain can be dropped onto a camera at any stage; the gap between simulation and reality shows early. |
| P7 | **Probes measure; they never select.** | Frozen copies are tested on held-out scenes for the stats only. |
| P8 | **Small steps.** Every milestone or level is one new difficulty. | Our own level 2 result: big jumps kill lineages. |

### 5.1 One world, from 1D arena to camera

The arena stays the only world. It grows in small, optional steps, and
agents carry on through each change as they do through today's levels:

1. **Greyscale levels.** A greyscale option for the eye (one channel
   instead of R, G, B). Brightness and shape tell food from poison.
2. **Eye rows (optional).** `retina_rows` adds rows above and below the
   horizon. **Rendering stays 1D:** each column is still one ray, exactly
   as today, and no ray is cast per row. Each row only checks whether it falls on the hit item, the
   floor or the sky, using the item's distance and height. Items become
   standing objects (cylinders, or flat cut-outs facing the viewer, like
   sprites in old 3D games). With `retina_rows = 1` the renderer is exactly
   today's.
3. **Textures and motion.** Items with patterns and outlines, floor and
   sky textures, items that wobble and drift.
4. **Photos.** Cut-out photos of real objects as items (your own photos:
   no licence questions, small APK), then a real panorama photo as the
   background.
5. **Camera.** The same body on live frames (§5.8).

**Free masks.** The renderer knows which item each ray hits, so every
pixel comes with the identity of the object it shows, at no cost. The
mouth sheet (§5.6) and the IoU stats use those masks; the brain never
sees them.

### 5.2 Sensor sheets (1D or 2D, same genes)

A new gene kind next to today's single-pixel sensors (which stay):

```text
SensorSheet {
    centre (x, y) and extent (w, h) on the eye, in [0,1] coordinates,
    columns, rows (count genes; rows is capped by retina_rows),
    channel: luminance | R | G | B | R−G | B−Y,
    polarity: ON | OFF,          // excitatory / inhibitory input
    gain, threshold, …           // as other types
}
```

- Each neuron of the sheet reads its own pixel (or a small average),
  placed on the brain sheet in eye order.
- **Genome size is constant** whatever the resolution. Resolution evolves
  through the count genes, and energy cost per neuron keeps it honest.
- **1D is just rows = 1.** Positions are in eye coordinates, not pixel
  indices, so the same genome works on a 12-pixel 1D eye, a 32×24 eye or
  a camera crop. When eye rows are switched on, existing sheets sit on the
  middle row and their row gene can grow; when switched off, they fall
  back to one row. Old single-pixel sensors are mapped the same way.
- Gene duplication of sheets gives several channels or ON/OFF pairs, and
  a small high-resolution sheet at the centre plus a coarse one at the
  periphery gives a **fovea** for free.

### 5.3 Tiled hidden sheets

Today hidden neurons are scattered around a centre with a spread. We add
a `tiled` flag: neurons are placed on a regular grid over the type's area.
With the existing distance-based wiring rules, a tiled layer above a
sensor sheet gets local receptive fields at every position: a
convolution-like layer grown from a couple of genes.

### 5.4 Learning without dopamine, and stability

This is the biggest gap in the code today. STDP only changes weights
when dopamine arrives, so **no feature learning happens between meals**.
Feature learning needs:

- **Two-factor + three-factor STDP.** A new gene `hebb_mix` sets how much
  of each weight update ignores dopamine:
  `Δw = lr · (hebb_mix + dopamine) · eligibility`.
  Evolution decides the mix. Starting at 0 keeps the current behaviour.
- **Homeostasis.** Adaptive thresholds (a neuron that fires a lot raises
  its threshold), as in Diehl & Cook's unsupervised STDP network on MNIST.
  The target rate and time constant are genes.
- **Competition.** Lateral inhibition inside a tiled sheet (already
  possible with wiring rules) and optional normalisation of incoming
  weights (a gene), so neurons learn *different* features.

The co-activity synapse growth that exists already is unsupervised, and
fits in as is.

### 5.5 Childhood

A newborn gets a **childhood**: an evolvable number of ticks during which
it turns on the spot and looks around without paying movement costs, with
plasticity on. Reproduction is impossible before it ends. The energy spent
on the brain during childhood is still paid, so a long childhood has to
pay for itself.

This is the analogue of retinal waves and early visual experience. It
selects for learning rules that turn raw pixels into useful features.

### 5.6 Mouth sheet: segmentation through eating

A new motor kind: a **mouth sheet**, a grid of motor neurons mapped onto
the centre of the view (a row of cells with a 1D eye, a K×K grid with a
2D eye).

- When the agent bites (any mouth neuron fires within a short window) and
  an item is within reach, the bitten area is the set of cells whose
  neurons fired.
- Energy gained = food pixels covered × food value − background pixels
  covered × bite cost − poison pixels covered × poison penalty, using the
  renderer's masks.
- Dopamine follows the gain, as it does now for meals.

A brain that bites only the object gains most, and one that bites everything
loses energy on the background. Precise outlines are favoured purely by
the environment. With a 1D eye this is already segmentation along a line
(where does the object start and end?), a useful first step. Staged:

1. Today's eating (no segmentation needed), as the baseline.
2. Mouth sheet with a low bite cost.
3. Higher bite cost and objects of varied size and distance, so outlines
   must be tight.

Measured as **IoU per bite** (overlap between the bitten area and the
object's mask).

### 5.7 Motion

Items drift and wobble, and their texture moves with them; the agent's
own turning moves the whole view. Grouping by shared motion is then
something evolution can use, for example through delay lines or slow
neurons. Nothing is hard-coded.

### 5.8 Image sources and the camera

The eye reads from a source; the renderer is one source among several:

```rust
trait ImageSource { fn view(&mut self, body: &Body) -> ImageRef; }
// Arena (ray-cast), ImageFolder, VideoFile, Webcam, PhoneCamera
```

- **The body on a camera frame:** the agent looks at a crop of the live
  frame. Turning moves the crop left or right; driving forward zooms in.
  Same wheels, same brain.
- **Mac webcam first** (a crate such as `nokhwa`). Android camera access
  from macroquad probably needs JNI; it is a later engineering task,
  not a blocker.
- **Camera view in the app:** the live frame, the agent's crop, its
  sensor sheets, its spikes, and the bitten area drawn on top. It works
  with any saved brain, 1D or 2D.
- **Live learning:** on the camera there are no masks. Tapping the object
  gives good-food dopamine; tapping the background or a "wrong" object
  gives poison dopamine. You are the environment.
- **Evaluation clips:** short phone videos of real objects, with masks
  made once offline by an existing segmentation model, used only by the
  probes, never given to the brain.

### 5.9 Probes

Every N ticks, copy a few adult agents, freeze them, and run them on
held-out scenes: IoU, recognition accuracy, receptive fields. The copies
are thrown away afterwards. In keeping with the README's rule that
measuring never changes the simulation, probe results never affect who
survives.

## 6. Milestones

Each milestone is one new difficulty, with its stats (every new property
comes with stats). "Done when" values are first targets, to revise once
we see real numbers. Milestones marked **(2D)** only apply when eye rows
are switched on.

| M | Change | New stats | Done when |
|---|---|---|---|
| **M0** | **Speed for big brains:** event-driven synapse updates (lazy trace decay, only touch synapses of neurons that spiked); benchmark brain of about 2k neurons | ticks/s, synapse updates per tick, time per agent | ≥5× faster on the 2k-neuron benchmark; level 1 results unchanged statistically |
| **M1** | **Greyscale eye option** and greyscale levels (brightness, then shape) | channels read, selectivity per level | self-sustaining lineage with selectivity ≥ ×3 at the brightness level |
| **M2** | **Sensor sheets + tiled hidden sheets** (1D and 2D genes, rows = 1 for now) | genome length vs neuron count, number of sheets, columns/rows, fovea vs periphery | genome length stays flat while a 1D eye of 48+ pixels is read; selectivity at least as in M1 |
| **M3** | **Unsupervised plasticity + homeostasis + childhood** | `hebb_mix` gene, childhood length, receptive-field gallery, share of weight change without dopamine | structured receptive fields (edges, centre-surround) in a clear share of first-layer neurons; `hebb_mix` stays > 0 under selection |
| **M4** | **Image source + camera viewer** (image folder, video file, Mac webcam); any saved brain can watch a crop | camera fps, spikes per frame, sensor activity heatmap | a saved brain runs on the webcam at ≥15 fps |
| **M5** | **Shape, texture and motion levels** | selectivity per level, accuracy on moving vs still items | selectivity ≥ ×3 at the shape level (where colour levels 3–4 stalled at ×1.1–×2) |
| **M6** | **Mouth sheet** (segmentation, 1D first), staged bite cost | IoU per bite, bitten area vs object area, background pixels bitten | mean IoU ≥ 0.5 on rendered items |
| **M7** **(2D)** | **Eye rows**: `retina_rows` > 1, raised in small steps (3, 6, 12, 24 rows) | rows read, IoU per bite in 2D, render time per agent | lineages survive each step; 2D IoU ≥ 0.5 |
| **M8** | **Photos:** cut-out photos as items, then a panorama background | IoU and accuracy per object kind; probe IoU on held-out photos | probe IoU ≥ 0.4 on held-out photos |
| **M9** | **Live camera:** crop body, tap-dopamine, continued learning, phone camera | taps until lock-on, IoU on evaluation clips, accuracy over a session | after a short session of taps, it keeps outlining a hand-held object in front of a plain wall |

**M0 result (Dec 2026).** Lazy synapse updates give the same weights and
spikes as the old update (test `lazy_matches_dense`), and level 1 behaves
as before (selectivity ×3.6–×5.2 vs ×4.0–×5.5, 3 seeds, 600k ticks). On a
brain of about 2,300 neurons (`evobrain bench`), against the old code:
×3.5 at 1.7% of neurons firing per tick, ×2.2 at 5.5%. That is below the
×5 target: synapse work drops about 7×, but about half of the remaining
time is the per-neuron loop (mostly noise). Speeding that up is the next
lever if big brains are too slow.

**M1 result (Dec 2026).** Greyscale eyes and levels 7–9 (README). Level
7 from scratch: a lineage in 2 of 3 seeds, selectivity ×3.1–×5.8 in 600k
ticks (done). A level-1 lineage moved through levels 7 and 8: ×4.3–×7.6
and ×3.0–×5.2. Level 9 (same grey, dark core) stays at ×1.3–×2.0, as the
colour patterns did: shape needs the next milestones (sheets, learning
without dopamine).

**M2 result (Dec 2026).** Sensor sheets (eye coordinates, count gene =
columns, `rows` kept for 2D) and tiled hidden types. Level 7, 600k ticks:
sheets take over (65–94% of sensor neurons). 12-pixel eye: ×4.7–×7.4
(M1 same seed ×3.6–×5.8). 48-pixel eye: ×4.5–×6.9 and ×2.0 (two seeds),
genome length 14–17 genes as with 12 pixels. A 48-column sheet reads every
pixel of a 48-pixel eye with one gene (test), but at level 7 evolution
reads only about 8 pixels: wide, sharp vision will only spread where it
pays (shape levels, M5).

**M3 result (Dec 2026): mechanisms in, target not met.** Genes
`hebb_mix`, `homeo_plus`/`homeo_tau`, `in_norm`, `childhood`, with tests;
receptive-field stats and gallery. Level 7 improves (×6.2–×8.2 and
×5.2–×8.7, two seeds; seed 1 had no lineage in M1). Both lineages keep
normalisation and drop homeostasis; childhood stays short. `hebb_mix`
stays > 0 in one lineage (0.05–0.14) but near 0 in the other: no clear
selection for it yet. Level 9 (shape) is unchanged, ×1.2–×2.1 (12 px) and
×1.3–×2.2 (48 px), with hidden layers mostly absent. Reading: Hebbian
features only pay once a level needs them, and level 9 is too big a step
from level 8 for evolution to find them. Next: a finer shape ladder (part
of M5) before or alongside M4.

**Shape ladder (Dec 2026).** Levels 9–15 (README): from a darker spotted
kind to the same average grey, big items to small. Two lineages, 400k
ticks per level: ×6–×10 (9), ×4–×6.5 (10), ×2.3–×3.7 (11, average grey
still differs), ×1.4–×2.2 (12), ×1.4–×1.8 (13, same average), chance at
14–15. Brains stay at 7–21 neurons and 2–6 pixels: no hidden pattern
detector appears; they use one-pixel cues while those last (at 13 the
spotted kind's bright rim is still a one-pixel cue). Candidates: much
longer runs per step, stronger pressure (worse poison, cheaper neurons),
a wider eye with bigger items, more time to look (slower bodies).

**More pressure on the shape levels (Dec 2026).** Still food, poison 60,
brains at a quarter price on levels 9–16, plus an extra step (13). Level
12: ×1.5–×2.7, slower approach (speed at meals 0.94 → 0.58), bigger
brains. One lineage of two reaches the same average grey (14) at
×1.7–×2.5 with 56–132 neurons, mostly sensor sheets wired straight to the
wheels; the other dies at 13. A harsh poison makes every too-big step
deadly. Open: is it a pattern (sides minus middle) or the bright rim?
A probe level where the spotted kind's rim is no brighter than the plain
kind (the spot then makes it darker on average, so the brightness cue
points the other way) would tell.

**Probe (Dec 2026).** `evobrain probe` (frozen population, changed world,
measurement only, as in §5.9). Lineage B's level-14 brains keep ×1.9–×3.1
when the brightness cues point the wrong way, but drop to ×0.31 when the
plain kind is as dark as the spot (×0.21 with no spots at all): they
avoid dark pixels. A one-pixel reflex again. Next shape step: two kinds
with the same pixel values in a different order (bright rim + dark middle
vs dark rim + bright middle), so no single pixel tells them apart.

**Inside out (Dec 2026): first shape discrimination.** Levels 17–20 move
the plain kind towards the spotted kind inside out; at 20 both show the
same greys in equal shares (one-pixel cue 0). Lineage B: ×3.1–×6.2 (17),
×3.8–×5.8 (18), ×2.8–×3.8 (19), ×2.7–×3.7 (20), 185–205 neurons, all 12
pixels. Frozen probes at 20: ×3.3 as is, ×0.80–×1.01 with identical
kinds, ×0.24 with the patterns swapped: the arrangement drives the
choice. Eye patches (`blind_pixels`) answer how: without the middle 2
of 12 pixels ×2.8; with only those 2, chance; either half covered, ×1.5.
They compare pixels across the eye, not fixate and check the middle.
Receptive-field stats still show few hidden neurons fed by the eye: the
comparison seems to happen in sheets wired to the wheels.

**M4, part 1 (Dec 2026).** `camera` module (gaze = crop; turning pans,
driving zooms; light adaptation) and `evobrain watch` (image folders;
fps, spikes per frame, sensor spikes per pixel, CSV, strip image). About
19,000 frames/s for a 181-neuron brain at 4 ticks per frame. The level-20
brain tracks a food-pattern object on synthetic frames (gaze 0.07 from it,
zoom 0.65) and keeps away from a poison-pattern one (0.20, zoom 0.80).

**M4, part 2 (Dec 2026).** App Camera tab: webcam via `nokhwa` on macOS
and Windows (background thread, latest frame only, shrunk to 320 px),
the selected or best agent watching through its camera eye, gaze
overlay, retina, sensor spikes per pixel, camera and brain fps, Good /
Bad dopamine buttons. `EVOBRAIN_FAKE_CAMERA=1` for a synthetic camera on
any platform. Android camera: later (JNI).

**M7 (Dec 2026).** `retina_rows` (odd, default 1; middle row = the 1D
eye, same inputs at any number of rows; one ray per column, rows filled
from its nearest hit; round discs with round spots; sheet `rows` gene).
Lineage B at level 20: ×2.8–×3.9 through 3, 5 and 9 rows; pixels read
15 → 34, sensors off the middle row 2% → 19%, sheet rows 1.2 → 2.5. Not
needed at level 20 but adopted. Population size matters: with the usual
food the 5-row run died out (250-neuron brains, 80% of the energy, 40–60
agents); with twice the food, 110–140 agents.

**M8, first attempt (Dec 2026).** `photo` module, built-in CC0 photos
(cat, cup, cup with the cat's greys, brick panorama), custom photos from
the CLI, `photo_mix` to blend a photo into level 20's pattern, levels
21–26. Lineage B carries level 20's skill up to 60% photo (×2.8–×2.9)
and dies at 70%, even with poison 45 and twice the food: while the
pattern works nothing selects for the photo, and when it fades the brains
fail at once. Next ideas: make the photo useful *before* the pattern
fades (e.g. the pattern unreliable on a share of items), soften poison
further around the cliff, or evolve on photos from scratch with
Hebbian learning and childhood.

**Speed, part 2 (Dec 2026).** Profiling real runs (not the 2k-neuron
benchmark) showed the eye, not the brain, was most of the time: every item
within range was coloured and measured (atan2, asin) whatever the heading.
Now the eye scans only cells in a box around its view's wedge, culls items
behind it with one dot product, and colours an item only if it is drawn.
Same pictures (test `view_box_sees_the_same`) and the same history at a
fixed seed; ×1.9 fewer instructions at levels 1 and 20 (3k ticks), ×2.0
at level 1. The neuron loop is one pass over parallel arrays with
table-based noise: `bench` lazy 11.2k → 13.8k ticks/s. New stats: *Eye
work* (items checked and drawn per agent per tick).

**M8, decoys (Dec 2026).** Levels 27–31 keep 60% photo but let a growing
share of items wear the other kind's pattern (their photo stays their
own: 10%, 25%, 40%, 50%, then 80% photo at 50%), so the pattern becomes
unreliable while it is still visible. Stats: accuracy on decoys vs
honest items. From scratch at level 30 (photo only, 800k ticks) a
population sustains itself (poison 35 < food 50) but stays at chance.
The intended test, lineage B from level 20 through 27–31, needs a
level-20 population: two new ladders from level 7 (300k ticks per level)
died at levels 12–13.

**M5, motion (Dec 2026).** Levels 32–33: level 20's items drifting (half,
then all; stats: accuracy on moving vs still items). 34–36: food glides,
poison sways side to side across its course; light vs dark (34), nearly
the same grey (35), the same (36). A first version made poison really
wander (random turns): a blind control (every pixel covered) still ate
food 3.6× more than poison, because a wanderer sweeps less ground than a
glider. The sway is now seen only (both kinds travel the same straight
paths) and the blind control is at chance. Run from scratch (seed 5):
a lineage at 34 (selectivity ×5.9, 600k ticks) that goes by brightness
only (probes: sway off ×2.96 vs ×2.95 as is; same grey ×0.84). It
fades at 35 (×1.2, 60–90 agents) and dies at 36. Motion was not
discovered while brightness worked, the same trap as the photos. Next:
make the sway pay before brightness fades (as decoys do for photos: some
items with the wrong brightness), or start from a lineage that already
compares pixels over time.
**M6, first version (Dec 2026): bites, 1D.** Mouth sheet gene
(`Role::Mouth`: a row of output neurons over a stretch of the eye, placed
next to the sensor sheets in eye order); a busy mouth neuron bites its
column; the target is the item filling the most middle-row columns within
25 units. A bite takes IoU × what is left of the item (so sloppy bites
need many tries) and costs per bitten column that is not the item.
Levels 37–40 phase touching out (60%, 40%, 20%, 0%) on level 7's light
food and dark poison; 41 is level 20's patterns, bites only. Mouths can
appear by mutation where bites pay. A first try where any bite ate the
whole item failed: sloppy bites destroyed food for little gain, and mouth
neurons sat far from the sensor sheets on the brain sheet, so short-reach
rules never wired them. Run (seed 1's level-7 lineage, 400k ticks per
level, then 800k more at 40): mouths spread to every agent within 100k
ticks at 37 (bites give 66% of the food energy while touching still gives
60%); the lineage lives on bites alone at 40 (150–180 agents). IoU on
edible items 0.18 → 0.35 (37) → 0.39 (40, plateau), all bites 0.22;
share of the item taken per bite 0.32; 81% of bitten columns are
background; half the bites hit nothing in reach; accuracy rises from 0.52
(37, mouths bite anything) to 0.81 (40). Target (IoU ≥ 0.5) not met: the
brains bite wide and often. Next: raise the background cost further
(staged), and see whether hidden layers start to shape the bite.

**M9, first part (Dec 2026): teaching on the camera.** In the Camera
tab the user taps the object (or drags across it) to mark it: a tap
gives dopamine, and the brain keeps learning while it watches. Session
stats: taps, share of time the gaze's centre is on the object, taps until
lock-on (gaze held on it for 360 ticks, about 3 s), and for brains with a
mouth, the IoU of the bitten columns with the marked object. *Keep what it
learned* gives the world's agent the session's brain (continued
learning). The mark is a fixed stretch of the frame: a moving object
needs marking again. Not tried on real objects yet.

M4 comes before the harder levels on purpose: it is motivating, and it
shows early how far the brains are from real images.

## 7. Compute budget

Rough estimates, to replace with M0 measurements:

- Today: about 40 agents × 11 neurons at about 5,800 ticks/s on 2 cores.
- Rendering stays cheap: one ray per column (×4 sub-rays) as now; rows
  only add a per-pixel check against the hit item. A 32×24 eye is under
  1k pixels per agent per tick.
- The brain dominates: 32×24 sensors + about 2,000 hidden neurons with
  about 50 synapses each is about 140k synapses. With the current dense
  synapse loop, 100 such agents is about 14M synapse updates per tick, so
  tens of ticks per second on a laptop.
- With event-driven updates and about 2% of neurons firing per tick, the
  work drops by about 10×. Fewer agents (50–100), a fovea, and keeping the
  eye 1D as long as it is enough help further.
- Level 1 took 150k–350k ticks. At 300 ticks/s, 1M ticks is about an hour;
  at 30 ticks/s, about 9 hours. Long evolutions run **headless on the Mac
  overnight**; the phone is for watching, the camera and demos.

## 8. Risks and fallbacks

| Risk | Sign | Fallback |
|---|---|---|
| Evolution stalls at a level (as at levels 3–4) | selectivity flat for over 1M ticks | smaller step between levels; longer runs; bigger population |
| Eyes wither (seen in the first level-2 attempt) | sensors read and sheet resolution fall | cheaper sensors, smaller step, more valuable food |
| Plasticity runs away or goes silent | firing rate drifts to 0 or saturates | homeostasis genes (M3); clamp ranges |
| Mouth hack: bite everything | bitten area ≫ object area | raise background bite cost |
| A jump from 1D to 2D kills lineages | population collapses after rows go up | raise rows in small steps; switch rows back down |
| Sim-to-real gap | brains fine in the arena, useless on the camera | M4 viewer early; photo items and backgrounds (M8) |
| Too slow | ticks/s < 30 with vision brains | M0 first; fovea; fewer agents; neuron cap; stay 1D longer |
| Android camera from macroquad | no frames on Android | Mac webcam and video files first; JNI later |

## 9. Open questions

1. When to bring colour back (after M8, or as an optional eye setting at
   any time)?
2. How far 1D can go: if 1D segmentation (M6) works well, how much of the
   camera stage can a 1D eye do before rows are needed?

## 10. References

- Zador, *A critique of pure learning and what artificial neural networks
  can learn from animal brains*, Nature Communications, 2019:
  the genomic bottleneck.
- Olshausen & Field, *Emergence of simple-cell receptive field properties
  by learning a sparse code for natural images*, Nature, 1996.
- Diehl & Cook, *Unsupervised learning of digit recognition using
  spike-timing-dependent plasticity*, Frontiers in Computational
  Neuroscience, 2015: adaptive thresholds and lateral inhibition.
- Izhikevich, *Solving the distal reward problem through linkage of STDP
  and dopamine signaling*, Cerebral Cortex, 2007: dopamine-gated STDP.
- Spelke, *Principles of object perception*, Cognitive Science, 1990:
  objects from common motion.
- Stanley, D'Ambrosio & Gauci, *A hypercube-based encoding for evolving
  large-scale neural networks* (HyperNEAT), Artificial Life, 2009:
  indirect encodings with geometry.
- Najarro & Risi, *Meta-learning through Hebbian plasticity in random
  networks*, NeurIPS, 2020: evolving learning rules instead of weights.
