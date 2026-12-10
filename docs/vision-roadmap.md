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

- a 32×32 to 64×64 view, greyscale or low colour;
- one hand-held object separated from a fairly plain background;
- 2–4 kinds of object told apart;
- improving within minutes from the user's taps.

Anything beyond that is a bonus.

## 2. Where we are

From the README and a quick benchmark (Dec 10, 2026):

- **World:** a 2D arena seen through a **1D colour retina**: 12 pixels ×
  RGB, ray-cast. Six hand-raised levels: colours → hues → shades →
  patterns → clutter → switch.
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

## 3. The core problem: evolution's search cost

Evolution is a very slow search. Animal vision took hundreds of millions
of years and enormous populations. We have a laptop and a phone. Whatever
the genome has to *specify directly* sets how hard the search is:

- If every sensor and synapse is a gene, a 32×32 retina means more than a
  thousand sensor genes. Most mutations break something, and the search
  stops making progress. Even today one sensor type per pixel-channel would
  scale linearly with image size.
- If the features (edge detectors, blob detectors) have to be *evolved*,
  every generation must find them again by chance.

Real brains get around this in three ways. This design copies all three.

1. **The genome is a growth program, not a wiring diagram.** About 20k
   genes build billions of synapses from rules such as "this cell type,
   tiled over this area, connects to neighbours within this radius". Zador
   calls this the *genomic bottleneck*. EvoBrain already does it for
   hidden types; we extend it to the eye.
2. **Learning during life finds the features.** Simple Hebbian learning
   with competition, on natural images, gives V1-like oriented edge
   detectors (Olshausen & Field). Evolution then only has to find
   *learning rules and layouts that learn well*. That is a much smaller
   search, and it is the reason the result can carry over to a camera:
   a learning rule adapts to new images, fixed wiring does not.
3. **Motion is a free teacher.** Infants group pixels that move together
   into one object long before they know categories (Spelke). A world
   where things move gives a segmentation signal without labels.

## 4. Design principles

| # | Principle | Why |
|---|---|---|
| P1 | **Evolve rules, not wiring.** Genome size must not grow with pixel count. | Keeps the search small as images grow. |
| P2 | **Topographic sheets.** Eyes and early layers are retina-ordered grids whose size is one gene. | Local receptive fields and repeated structure, with no extra genes. |
| P3 | **Learning finds features; evolution tunes learning.** | Features are found once per life, not once per lucky mutation. |
| P4 | **Childhood.** Young agents see images with plasticity on before they must feed. | Selects for rules that learn good features from experience. |
| P5 | **Segmentation pays through the body.** Eating rewards precise outlines. | IoU-like pressure with no fitness function. |
| P6 | **The image source is pluggable from day one.** | Any brain can be dropped onto a camera at any stage; the gap between simulation and reality shows early. |
| P7 | **Probes measure; they never select.** | Frozen copies are tested on held-out images for the stats only. |
| P8 | **Small steps.** Every milestone is one new difficulty. | Our own level 2 result: big jumps kill lineages. |

## 5. Design changes

### 5.1 Image world: the ground is a picture, the body is the gaze

The README already lists "a ground made of real photographs" as the next
step. This design makes that world the main path to vision.

- The world is a large image (for example 512×512): procedural at first,
  then photographs. Food items are **regions of the image** (pasted
  objects, each with a mask the environment knows).
- An agent's retina is a **2D patch** of the image around its position
  (for example 16×16 sensors covering 32×32 world pixels). Moving the
  body moves the gaze. That is exactly what the agent will do on the
  camera: look around a frame.
- Motors: **translation** (four directions, or x/y) rather than wheels and
  heading, so the view does not rotate. A camera does not rotate the image
  either, and rotation invariance is an extra burden we do not need yet.
- Eaten regions regrow somewhere else (new object pasted), which keeps
  the carrying capacity as now.
- The current ray-cast world stays as it is. The image world is a second
  world *mode* with its own levels (I1, I2, …), so nothing done so far is
  lost.

Rendering is cheap: the world image is drawn once per tick (or not at all
when static), and each retina is a sample of it.

### 5.2 Sensor sheets

A new gene kind next to today's single-pixel sensors (which stay):

```text
SensorSheet {
    centre (x, y) on the retina, extent (w, h),
    resolution (count gene → n×n neurons),
    channel: luminance | R | G | B | R−G | B−Y,
    polarity: ON | OFF,          // excitatory / inhibitory input
    gain, threshold, …           // as other types
}
```

- Each neuron of the sheet reads its own pixel (or a small average),
  placed on the brain sheet in retina order.
- **Genome size is constant** whatever the resolution. Resolution evolves
  through the count gene, and energy cost per neuron keeps it honest.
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
it does not move or pay movement costs, its retina is scanned over images
(random saccades over the world image), and plasticity is on.
Reproduction is impossible before it ends. The energy spent on the brain
during childhood is still paid, so a long childhood has to pay for itself.

This is the analogue of retinal waves and early visual experience. It
selects for learning rules that turn raw pixels into useful features.

### 5.6 Mouth sheet: segmentation through eating

A new motor kind: a **mouth sheet**, a K×K grid of motor neurons mapped
onto the centre of the retina's field.

- When the agent bites (any mouth neuron fires within a short window), the
  bitten area is the set of cells whose neurons fired.
- Energy gained = food pixels covered × food value − background pixels
  covered × bite cost − poison pixels covered × poison penalty.
- Dopamine follows the gain, as it does now for meals.

A brain that bites only the object gains most, and one that bites everything
loses energy on the background. Precise outlines are favoured purely by
the environment. Staged:

1. Fixed disc mouth (no segmentation needed), as the baseline.
2. Mouth sheet with a low bite cost.
3. Higher bite cost and objects of varied size, so outlines must be tight.

Measured as **IoU per bite** (overlap between the bitten area and the
object's mask).

### 5.7 Motion

Objects in the image world drift and wobble, and their texture moves with
them. Later the background scrolls slowly as well (like a hand-held
camera). Grouping by shared motion is then something evolution can use,
for example through delay lines or slow neurons. Nothing is hard-coded.

### 5.8 Image sources and the camera

One trait, several implementations:

```rust
trait ImageSource { fn frame(&mut self, t: u64) -> ImageRef; }
// Procedural, ImageFolder, VideoFile, Webcam, PhoneCamera
```

- **Mac webcam first** (a crate such as `nokhwa`). Android camera access
  from macroquad probably needs JNI; it is a later engineering task,
  not a blocker.
- **Camera view in the app:** the live frame, the agent's gaze patch, its
  sensor sheets, its spikes, and the bitten area drawn on top. It works
  with any saved brain, so the gap between simulation and reality is
  visible at every milestone.
- **Live learning:** on the camera there are no masks. Tapping the object
  gives good-food dopamine; tapping the background or a "wrong" object
  gives poison dopamine. You are the environment.
- **Evaluation clips:** short phone videos of real objects, with masks
  made once offline by an existing segmentation model. They are used
  only by the environment (energy per bite) and by the probes, never
  given to the brain.
- **Assets:** prefer your own photos and clips (no licence questions,
  small APK), plus procedural textures.

### 5.9 Probes

Every N ticks, copy a few adult agents, freeze them, and run them on
held-out images: IoU, recognition accuracy, receptive fields. The copies
are thrown away afterwards. In keeping with the README's rule that
measuring never changes the simulation, probe results never affect who
survives.

## 6. Milestones

Each milestone is one new difficulty, with its stats (every new property
comes with stats). "Done when" values are first targets, to revise once
we see real numbers.

| M | Change | New stats | Done when |
|---|---|---|---|
| **M0** | **Speed for big brains:** event-driven synapse updates (lazy trace decay, only touch synapses of neurons that spiked); benchmark brain of about 2k neurons | ticks/s, synapse updates per tick, time per agent | ≥5× faster on the 2k-neuron benchmark; level 1 results unchanged statistically |
| **M1** | **Image sources + camera viewer** (image folder, video file, Mac webcam); any saved brain can watch | camera fps, spikes per frame, sensor activity heatmap | a saved brain runs on the webcam at ≥15 fps |
| **M2** | **Image world I1:** picture ground, coloured blobs as food, 2D retina patch, translation motors, fixed-disc mouth | selectivity, gaze heatmap, distance travelled | self-sustaining lineage with selectivity ≥ ×3 (like level 1) |
| **M3** | **Sensor sheets + tiled hidden sheets** | genome length vs neuron count, number of sheets, sheet resolutions, channels, fovea vs periphery | sensors read ≥256 pixels while genome length stays flat; selectivity at least as in M2 |
| **M4** | **Unsupervised plasticity + homeostasis + childhood** | `hebb_mix` gene, childhood length, receptive-field gallery, orientation selectivity index, share of weight change without dopamine | oriented or centre-surround receptive fields in a clear share of first-layer neurons; `hebb_mix` stays > 0 under selection |
| **M5** | **Shape, texture and motion levels** (I3–I5: same colour, different shape; textured objects on textured ground; moving objects) | selectivity per level, accuracy on moving vs still objects | selectivity ≥ ×3 at shape level (where the 1D retina stalled at ×1.1–×1.5) |
| **M6** | **Mouth sheet** (segmentation), staged bite cost | IoU per bite, bitten area vs object area, background pixels bitten | mean IoU ≥ 0.5 on synthetic objects |
| **M7** | **Real objects:** your own photos cut out and pasted on real backgrounds, then real video clips | IoU and accuracy per class; probe IoU on held-out images | probe IoU ≥ 0.4 on held-out photos |
| **M8** | **Live camera:** tap-dopamine, continued learning, phone camera | taps until lock-on, IoU on evaluation clips, accuracy over a session | after a short session of taps, it keeps outlining a hand-held object in front of a plain wall |

M1 is cheap and early on purpose: it is motivating, and it shows from
the start how far the brains are from real images.

## 7. Compute budget

Rough estimates, to replace with M0 measurements:

- Today: about 40 agents × 11 neurons at about 5,800 ticks/s on 2 cores.
- A vision brain: 32×32 sensors + about 2,000 hidden neurons with about 50
  synapses each is about 150k synapses. With the current dense synapse
  loop, 100 such agents is about 15M synapse updates per tick, so tens of
  ticks per second on a laptop.
- With event-driven updates and about 2% of neurons firing per tick, the
  work drops by about 10×. Fewer agents (50–100) and the fovea trick
  (a small sharp centre) help further.
- Level 1 took 150k–350k ticks. At 300 ticks/s, 1M ticks is about an hour;
  at 30 ticks/s, about 9 hours. Long evolutions run **headless on the Mac
  overnight**; the phone is for watching, the camera and demos.

## 8. Risks and fallbacks

| Risk | Sign | Fallback |
|---|---|---|
| Evolution stalls at a level (as at levels 3–4) | selectivity flat for over 1M ticks | smaller step between levels; longer runs; bigger population; seed from an ancestor (see §9) |
| Eyes wither (seen in the first level-2 attempt) | sensors read and sheet resolution fall | cheaper sensors, smaller step, more valuable food |
| Plasticity runs away or goes silent | firing rate drifts to 0 or saturates | homeostasis genes (M4); clamp ranges |
| Mouth hack: bite everything | bitten area ≫ object area | raise background bite cost |
| Sim-to-real gap | brains fine in the world, useless on the camera | M1 viewer from the start; real photo textures early; camera clips as a world (M7) |
| Too slow | ticks/s < 30 with vision brains | M0 first; fovea; fewer agents; neuron cap |
| Android camera from macroquad | no frames on Android | Mac webcam and video files first; JNI later |

## 9. Open decisions

1. **From scratch or from an ancestor?** Starting from scratch is purer.
   A hand-designed ancestor (for example ON/OFF centre-surround sensor
   sheets wired to a tiled layer) saves a lot of generations, much like
   the head start development gives real animals. Possible middle ground:
   scratch by default, with an "ancestor" button in the app for when a
   level stalls.
2. **Colour or greyscale** for the image world? Greyscale is cheaper and
   closer to the target. Colour keeps continuity with levels 1–3.
3. **Motors in the image world:** translation (proposed) or keep wheels
   and heading?
4. **Image world next to the current world** (proposed), or replacing it?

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
