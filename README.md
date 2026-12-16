# EvoBrain

Brains that are not trained: they **evolve**.

Agents in a 2D world carry small spiking brains grown from a genome, and see
the world through a small colour retina. Nobody
tells them what to do: there is no fitness function, no loss, no score. An
agent that gathers enough energy splits off a mutated child; one that runs out
dies. Whatever helps a lineage leave descendants spreads. The only thing we
design is the **environment**: if we want a trait to appear, we make a world
where it pays.

**Download (latest build):** [Android APK](https://github.com/axeldinh/EvoBrain/releases/download/latest/EvoBrain.apk) ·
[macOS (Apple Silicon)](https://github.com/axeldinh/EvoBrain/releases/download/latest/EvoBrain-macOS-AppleSilicon.dmg) ·
[Windows](https://github.com/axeldinh/EvoBrain/releases/download/latest/EvoBrain-Windows.zip)

## How it works

### Genome → brain (development)
The genome does not list synapses. It holds rules for growing a brain:

- **Sensor neuron types**: each reads one *world value* picked at random:
  one channel (red, green or blue) of one retina pixel, hunger, or a taste.
  New sensors appear at random, drift to a neighbouring pixel or another
  colour, flip to inhibitory, and disappear; useless ones cost energy, so
  selection removes them. Which pixels and colours a brain reads evolves.
  Retina sensors sit on the brain sheet in retina order, so short-reach
  wiring rules give local receptive fields.
- **Motion cells**: as in real retinas, each column of the eye's middle
  row also has two transient cells: one fires when that spot of the world
  gets brighter since the last tick, one when it gets darker. The angle the
  body just turned is undone first (the brain's own motor command
  predicts how the view slides: an efference copy), so a still world is
  silent and what moves lights up. A sensor sheet can read them (channels
  4 and 5, brightening and darkening, next to red, green and blue); the
  camera eye undoes the gaze's own pan and zoom the same way, and on the
  phone also the phone's own turn (gyroscope, see Camera below). Setting
  `motion_cells` (on by default) silences them, for controls. Stats:
  share of sensors that are motion cells (Eyes page).
- **Sensor sheets**: one gene for a whole row of sensor neurons on one
  colour channel, covering a stretch of the eye (placed in eye coordinates,
  0 = left edge, 1 = right edge), one neuron per column, each reading the
  pixel under it. Its count gene is its resolution, so a bigger or sharper
  eye costs neurons and energy, not genes, and the same gene works on a
  12-pixel eye or a 48-pixel one. Sheets slide, widen, narrow, switch
  channel, change sign, and get duplicated (an ON/OFF pair or a second
  channel starts as a copy).
- **Neuron types**: each with a *count gene*, excitatory or inhibitory,
  firing threshold, membrane time constant, refractory period, a place on a
  2D "brain sheet", spontaneous noise, and a plasticity multiplier.
- **Tiled layers**: a hidden type can be *tiled*: its neurons are laid
  out evenly along the sheet in eye order instead of scattered, so with
  short-reach wiring each one looks at its own stretch of the eye (a
  convolution-like layer from a couple of genes).
- **Wiring rules** between types: connection probability, initial weight,
  and spatial reach on the sheet. This gives a sparse, structured network at
  birth; siblings get different but similar brains.
- **Brain size evolves**: counts go up and down, whole neuron types are
  duplicated (gene duplication) or deleted, rules are added, removed or
  re-targeted. Brains start tiny (~15 neurons).

### Neurons and learning during life
- Leaky integrate-and-fire neurons, one step per world tick.
- **Dopamine-gated STDP**: spike timing writes an eligibility trace on each
  synapse; the weight only changes when dopamine arrives. For now dopamine
  is hand-wired: +1 after eating edible food, −1 after poison.
- **Structural plasticity**: neurons that fire together and are close on the
  sheet grow new synapses (with a per-neuron budget, so the brain stays
  sparse); weak old synapses are pruned.
- **Learning without reward**: a gene, `hebb_mix`, sets how much spike
  timing changes weights with no dopamine at all:
  Δw = learning rate × (hebb_mix + dopamine) × eligibility. At 0 only
  meals teach; above 0 the brain also learns what goes with what while it
  just looks around (Hebbian learning), the way eyes learn edges.
- **An evolved learning rule** (genes `abcd_rate`, `abcd`): besides spike
  timing, every structural pass each synapse changes by
  rate × (A·pre·post + B·pre + C·post + D), pre and post being the two
  neurons' firing over the pass (Najarro & Risi 2020). One rule for the
  whole brain, so evolution searches over learning rules, not weights:
  Hebbian (A > 0), anti-Hebbian, decay (D < 0)… 30% of founders have it
  on; it switches on or off by mutation. Stats (Learning page): share of
  agents with the rule on, mean coefficients, rate and weight change per
  synapse. Setting `abcd_rule` (on by default) holds every agent's rule
  rate at 0, for controls (`--set abcd_rule=false`).
- **Self-adjusting thresholds** (homeostasis): each spike raises a
  neuron's threshold a little, and the extra fades (genes `homeo_plus`,
  `homeo_tau`). Busy neurons calm down, quiet ones wake up, so Hebbian
  learning does not run away.
- **Weight normalisation** (gene `in_norm`, on or off): every structural
  pass, each neuron's excitatory input weights are scaled to a fixed sum,
  so inputs compete and neurons learn different things.
- **Childhood** (gene `childhood`, in ticks): a newborn stays put and turns
  slowly to look around; it cannot eat or breed, and still pays for its
  brain. With learning on, it can learn what the world looks like before
  it has to feed. Founders start without one; it evolves.
- All learning parameters (learning rate, trace lengths, growth rate,
  pruning threshold…) are genes and evolve.
- Speed: synapses are updated only when one of their two neurons spikes;
  they then catch up on the ticks they missed in one step (the dopamine
  between two spikes is summed as it arrives). This gives the same weights
  as updating every synapse every tick, at a fraction of the cost:
  `evobrain bench` compares the two on a brain of about 2,300 neurons.
  Neuron noise comes from a table (one random number per draw), and the
  eye only looks at items near its field of view (a box around the view's
  wedge, then a quick cull before the exact angles): in real runs the eye,
  not the brain, was most of the work. Stats: *Eye work* (items checked
  and drawn per agent per tick).

### Body and world
- Eyes: a 1D colour retina, 12 pixels × (red, green, blue) over a 120°
  field of view, rendered by casting rays: items are discs, near ones look
  big and bright, far ones small and dim, and near ones hide far ones. The
  brain gets raw pixels and has to find the food itself. Plus hunger and two
  taste channels. Two wheels.
- Food of two kinds drifts around; one is edible, the other is poison.
  Each kind regrows at a limited rate, so the world has a carrying capacity.
- **Energy is everything**: every neuron, synapse, spike and movement costs
  energy. A bigger brain only survives if it pays for itself.
- Reproduction is asexual: at an evolvable energy threshold, the parent gives
  part of its energy to a mutated copy. The mutation rate evolves too.
- Safety net: if the population falls below *min agents* (40), the world
  adds newcomers. By default 80% are mutated copies of survivors picked
  at random (no score: being alive is the only thing that counts) and 20%
  are fully random brains for fresh variety (setting *Random newcomers*),
  but only for the first 200 births: after that, newcomers are copies of
  survivors only. A random brain arriving later meets lineages that have
  evolved for thousands of generations; in the runs looked at, none of
  them ever left descendants, while they still took food. With nobody
  left alive, all newcomers are random. (Stat: share of the living that
  descend from a random newcomer.)

### Dials: a world that gets harder, by hand or by itself
Five dials, each from 0 (easy) to 1 (hardest), set the world (Settings ›
Dials; CLI `--dials shape=0.5,motion=0.2`). They replace the numbered
levels below, which were the rungs of these same ladders:

| Dial | 0 → 1 | Old levels it covers |
|---|---|---|
| Shape | lighter food vs darker poison → the same greys in a different order | 7–20 (their greys, sizes, poison and brain costs, interpolated) |
| Motion | still → drifting (0.5: all drift) → poison also seen swaying (1) | 32–36 |
| Bites | touching feeds 1 − bites; outlining (mouth bites) takes over, biting background costs | 37–40 |
| Camouflage | items take on the brick wall's texture, food first (0.5), then poison; the wall fades in | 42–43 |
| Photo | the patterns blend into real photos (cat vs cup) | 21–24 |
| Photo likeness | the cat shown brighter and the cup darker (a cue inside the photos) → the cup with exactly the cat's greys | 25 |

All at 0 is old level 7; shape at k/13 is exactly old level 7 + k.

Why likeness: on the old photo levels the pattern kept working while the
photo faded in, so nothing selected for reading the photo, and lineages
died once the pattern was gone. With photo at 1 and likeness at 0 the
easy cue lives *inside* the photos (brighter vs darker), so a brain reads
photo pixels from the start; raising likeness then moves the cue from
brightness to the picture itself, in small steps, as the shape dial does
for patterns.

**Photo views** (setting `photo_views`, 0–1): each item shows its photo
zoomed by up to ±30%, shifted and mirrored, from its own shade, so an
object never looks quite the same twice (as through the camera).
Any dial but shape above 0 also makes the world gentler the way the old
photo and motion levels did (poison 45, food twice as fast), faded in over
the dial's first quarter. The agents stay when a dial moves.

**Map gradient** (Settings › Dials › Map gradient; CLI `--spread X`): the
dials vary across the map. An item is born `spread × (x / width − ½)` dials
harder than the setting, on every dial in play (above 0, or the next one
auto level will raise): easy on the left edge, hard on the right. Instead
of the whole world jumping a step, lineages can creep towards harder
ground when they are ready, and the easy side keeps feeding them while
they do. Stats (Eyes page): accuracy on items born on the easy and hard
half, and the share of meals eaten on the hard half.

**Auto level with dials.** When the population has settled (no
newcomers, steady size, selectivity above the bar and no longer rising),
auto level raises the next dial and watches for a collapse; if one comes,
it goes back, and puts back the agents it had just before the step (see
Auto level below).
- **Which dial:** a dial you already started (above 0, below 1) is
  finished first, and photo likeness counts as started once photo is at 1.
  Otherwise the order is the path that has worked: shape → photo → photo
  likeness → motion → bites → camouflage.
- **Photo** jumps straight to 1. With likeness at 0, the photos carry their
  own easy cue: the cat is brighter, the cup darker. Blending photos in
  slowly let the pattern hide the photo.
- **Step size adapts:** 0.1 to start, halved after each collapse (down to
  0.025), and ×1.5 after two steps in a row that held (up to 0.25). The
  Auto level chart shows it.
- **Auto boost** (cheaper brains, more food when stuck below the bar) is
  kept across dial steps, up to 3 in all.
- **Values you set by hand** that the dials would otherwise reset (poison,
  food, brain costs, item size…) are kept across every dial move, by
  auto level or by you. Settings › Kept across dial moves lists them; tap
  it to hand them back to the dials.
- **Camera path** (Settings): one tap sets up the next world the way that
  reached same-grey cat vs cup: eye 24×5, shape 1, photo 1, likeness 0,
  auto level and boost on. Then tap New world.

### Old numbered levels (presets)
The old levels are still there (Settings › Old numbered levels; CLI
`--level N`), for older saves and to repeat old runs; picking one turns
the dials off. A level changes the
world while the agents stay, so a lineage that copes with one level gets a
chance at the next. Or turn on **Auto level** (below) and let the world
raise it when the population is ready. Levels only change what things look like and how the
world behaves; they never tell an agent what to do.

| Level | World | What it takes |
|---|---|---|
| 1 Colours | red food vs blue food | one pixel channel |
| 2 Hues | red-orange vs purple, each item a bit different, noisy eyes | channels, roughly |
| 3 Shades | orange vs yellow-green | comparing red with green (brightness falls with distance) |
| 4 Patterns | same colour; poison has a dark core | several pixels: bright edges, dark centre, up close |
| 5 Clutter | patterns plus 120 rocks that look a bit like food | telling an object from the rest |
| 6 Switch | clutter, and the edible kind swaps every 2500 ticks | learning during life |
| 7 Grey | greyscale eyes, grey ground; light food vs dark food | lighter or darker than the ground: one pixel and a threshold |
| 8 Grey shades | light grey vs dark grey, both close to the ground's grey | a finer threshold, despite noise |
| 9 Big spots | big items; the darker kind also has a big dark spot | brightness still works; the spot is seen from far |
| 10 Spots | the spotted kind is only a little darker | brightness barely works |
| 11 Same rim, big spot | same grey around the spot: darker only on average | the average grey of an item (one pixel covers it) |
| 12 Brighter rim | the spotted kind's rim brightens: a little darker on average | the average still works, barely |
| 13 Bright rim | brighter still: barely darker on average | the average hardly works |
| 14 Same average | same average grey: only the pattern tells | several pixels: bright sides, dark middle |
| 15 Same average, smaller | smaller items: the spot is seen from closer | the same, from closer |
| 16 Same average, small | small items: the spot is seen up close only | the same, up close |
| 17 Lit middle | the plain kind gets a bright middle; the spotted kind keeps its dark one | the darkest pixel still works |
| 18 Dim rim | the plain kind's rim dims | the darkest pixel barely works |
| 19 Dark rim | its rim nearly as dark as the spot | hardly any single pixel works |
| 20 Inside out | same greys in equal shares: one kind dark–bright–dark, the other bright–dark–bright | only the arrangement: several pixels |
| 21 Photo hints | level 20's patterns with a quarter of a photo blended in: kind A a cat, kind B a coffee cup | the pattern, while the photo creeps in |
| 22 Half photos | half pattern, half photo | pattern and photo |
| 23 Mostly photos | three quarters photo | mostly the photo |
| 24 Photos | the photos alone | anything that tells the two pictures apart |
| 25 Same-grey photos | the cup with exactly the cat's greys | only the picture, not a single pixel |
| 26 Photos on bricks | as 25, in front of a brick wall all around | the same, with a busy background |
| 27 Decoys | 60% photo; one item in ten wears the other kind's pattern (its photo stays its own) | the pattern still, but the photo starts to pay |
| 28 More decoys | one item in four | pattern and photo |
| 29 Many decoys | two in five | mostly the photo |
| 30 Pattern says nothing | half the items are decoys | only the photo |
| 31 Photo takes over | 80% photo, half decoys | only the photo, clearer |
| 32 On the move | level 20's items, half of them drifting | tracking a moving target |
| 33 All moving | every item drifts | the same, all the time |
| 34 Wobblers | light food glides; dark poison sways side to side as it drifts | brightness (or motion) |
| 35 Faint wobblers | nearly the same grey | motion more than brightness |
| 36 Only the wobble | the same grey: only the sway tells | comparing one tick with the next |
| 37 Mouths | level 7's light food and dark poison, big still items; bites from afar, touching gives 60% | a mouth sheet |
| 38 Neat bites | touching gives 40%; biting background costs | outlining, roughly |
| 39 Mostly bites | touching gives 20% | outlining |
| 40 Only bites | touching gives nothing | eating = outlining the item (segmentation) |
| 41 Bites inside out | level 20's same-grey patterns, eaten by bites only | telling and outlining |
| 42 Camouflage | food wears the brick wall's own texture and drifts; poison plainly dark | seeing what moves together (common fate) |
| 43 Both hidden | both kinds camouflaged; poison sways as it drifts | finding and telling apart by motion alone |
| 44 Hidden bites | level 42, eaten mostly by bites (touching gives 20%) | outlining what moves together (segmentation by common fate) |

On levels 9–31 food stays still (time to look before eating), poison costs
60 energy instead of 25, and neurons, synapses and spikes cost a quarter
of the usual: looking carefully has to pay. On the photo levels (21–26)
poison costs 45 and food grows twice as fast: at 60, any step that briefly
confuses a lineage starves it (food gives 50), and bigger populations
survive bad luck.

**Decoys (27–31)**: on levels 21–24 nothing selected for the photo while
the old pattern still worked, and lineages died once it faded. Here the
blend stays at 60% photo, but a growing share of items wear the other
kind's pattern: the pattern becomes unreliable while it is still visible,
so reading the photo pays before the pattern fades. Poison costs 35.
Stats: accuracy on decoys vs honest items (above 50% on decoys = going by
the photo).

**Motion (32–36)**: items drift at 0.3 per tick; on 34–36 the poison kind
is seen *swaying* side to side across its course (2.5 units, every 12
ticks) while food glides straight. Only what the eyes see sways: both
kinds travel the same paths. (A first version made poison really wobble,
turning at random; blind agents then ate 3× more food than poison, just
because a wanderer sweeps less ground than a glider and bumps into fewer
agents.) At 36 both look exactly the same. Stats: accuracy on moving vs
still items, drift speed, sway.

**Common fate (42–44)**: the brick-wall panorama all around, and items
that wear patches of the same bricks, each its own patch, with no haze.
Held still they all but vanish into the wall (a camouflaged item changes
the eye about a fifth as much as a plain dark one); moving, their texture
moves together while the wall's does not. This is the cue infants use to
find objects before they know any (Spelke), and the main teacher in the
phone research plan (`research/phone-only-segmenting-brain.md` in the
project): selection should favour brains that group what moves together.
Start from a level-34 lineage. Stat: camouflaged kinds (Eyes, Motion
chart), with accuracy on moving vs still items.

**Mouths (37–41)**: a **mouth sheet** gene (`Role::Mouth`) is a row of
neurons over a stretch of the eye, like a sensor sheet but as an output;
it sits next to the sensor sheets on the brain sheet, in eye order. When a
mouth neuron is busy (smoothed rate above 0.15), a bite takes its eye
column. The target is the item filling the most columns of the middle
row within 25 units; the bite takes IoU × what is left of it (bitten
columns vs the item's columns: all of it for a perfect outline), and each
bitten column that is not the item costs energy. Sloppy bites need many
tries, so a neat outline pays: segmentation through eating. Touching
still feeds at first, less at each level. Mouths appear by mutation in
worlds where bites pay (and half of the random founders have one). Stats:
IoU per bite (all, edible only), share of the item taken, background
bitten, bites at nothing, share of food energy from bites, agents with a
mouth, mouth neurons. The viewer shows the last bite over the retina.

Levels 7–26 start the path towards camera images
([docs/vision-roadmap.md](docs/vision-roadmap.md)). The eyes see in
greyscale: every pixel shows its brightness on all three channels, so
existing sensors keep working whichever channel they read. Far items fade
into the ground's grey (haze) instead of going dark, so "lighter than the
ground" means the same thing near and far. A lineage can be moved there
from any level.

Next steps towards real images: eye genes that work for
1D and 2D, learning without dopamine, and an optional 2D eye (more rows).
The full plan, up to segmenting objects on a phone or webcam image, is in
[docs/vision-roadmap.md](docs/vision-roadmap.md).

### Auto level
**Settings › Auto level** (CLI: `--set auto_level=true`; off by default)
raises the level by one when the population has settled, so a long run
keeps getting harder without anyone touching the settings. Every 5000
ticks the world takes a sample; it steps up when, over the last 100k
ticks:

- no newcomers were needed (the population feeds itself),
- the population's size has settled (two halves within 15%),
- selectivity is at least *Selectivity needed* (×2 by default),
- and selectivity has stopped improving (less than +10%),

after at least *Ticks per level* (200k by default) at the level. Then it
watches the new level for 150k ticks: if the population needs newcomers or
falls below 40% of what it was, it steps back down and waits twice as long
before the next try (×4, ×8 after more failures). A smaller population at
a harder level is expected and is not a collapse.

**Agents put back.** Before each step up the world keeps a copy of its
agents. On a collapse it puts them back along with the old level or dials,
as if the step had not happened (what "save, try, reload" did by hand), so
a failed step costs no lineage. The toast says so, and the Auto level
chart counts it ("agents put back"; stats column `auto_rollbacks`). The
copy is not saved in the world file: a world saved during a trial goes
back by its level or dials only. Otherwise the history depends only on the
world's state, so runs stay reproducible. A level picked by hand resets its count.

**Auto boost** (Settings › Auto boost; CLI `--set auto_boost=true`; off
by default) helps the brains when the population is settled but stuck
below *Selectivity needed* and no longer improving: neurons, synapses and
spikes get 25% cheaper and food grows 25% faster (bigger brains pay off
sooner, and bigger populations ride out bad luck), at most 3 times per
level (brains at 42% of the price, food ×1.95). Each boost restarts the
count, so the next one waits another *Ticks per level*. A new level, by
hand or auto, starts again from its own settings. It works with or
without Auto level.

First run (level 1 from scratch, both on, 100k ticks per level): up to 2
at 190k ticks, up to 3 at 380k, collapse (newcomers needed) and back to 2
at 400k, up again at 590k after twice the wait. Level 3 then sits at
selectivity ×1.3–×1.6, below the bar: three boosts at 720k, 840k and
940k took the population from ~70 to ~210, and brains from ~43 to ~50
neurons; selectivity had not moved yet at 1.2M (as by hand, level 3 is
one to leave running).

A phone run that went up to level 5 with both on stopped there at ×1.6
with all 3 boosts used, its brains down to ~5 neurons: see
[docs/run-notes-2026-12-level5-clutter.md](docs/run-notes-2026-12-level5-clutter.md)
(probes, and a test with costlier poison).

### The levers (environment only)
All in `Config` (`evobrain config` prints an editable file):

| Lever | Pressure it creates |
|---|---|
| Poison vs food energy | Colour vision and avoidance |
| `flip_period` (edible colour swaps) | Learning within a lifetime, since a fixed preference fails half the time |
| Neuron/synapse/spike costs | Small, efficient brains unless intelligence pays |
| Food regrowth | Competition, carrying capacity |

Presets: `level1` … `level41`, `forage` (= level 1) and `learn` (level 1
colours swapping every 2500 ticks).

## What happens (first runs, retina)
- **Level 1**: a self-sustaining lineage appears after 150k–350k ticks.
  By 600k ticks edible food is eaten ~5× more readily than poison
  (selectivity ×4–×7). The brains read red and blue and drop green (useless
  here), mostly from the sides of the retina: Braitenberg-like reflexes,
  pixels wired almost straight to the wheels.
- **Level 2** (from that lineage): selectivity ×3–×4.6 after 800k ticks.
  A first version that jumped straight to orange vs ochre was too big a
  step: the eyes withered (×1.1). A harsher poison to force it killed the
  lineage outright. Small steps work; big ones do not.
- **Levels 3–4** are hard: ×1.3–×2 at level 3 and ×1.1–×1.5 at level 4 after
  900k ticks. Letting sensors evolve to be inhibitory (direct "red minus
  green") helped a little. These are the levels to leave running for long.

- **Grey levels** (greyscale eyes, 600k ticks per step): level 7 from
  scratch found a lineage in 2 of 3 seeds (selectivity ×3.1–×5.8); a
  level-1 lineage moved to level 7 kept going (×4.3–×7.6), then level 8
  (×3.0–×5.2). The dark-core level (then level 9, since replaced by 14–16) stays at
  ×1.3–×2.0, like the colour patterns of level 4: telling shapes apart is
  the next problem (see the roadmap).

- **Sensor sheets** (level 7, 600k ticks): founders start with a sheet
  half the time, and sheets take over: 65–94% of sensor neurons end up in
  sheets. With the usual 12-pixel eye, selectivity ×4.7–×7.4 (seed 2,
  ×3.6–×5.8 before sheets). With a 48-pixel eye, ×4.5–×6.9 for one seed
  and ×2.0 for a slower one, with 14–17 genes, as with 12 pixels. The
  brains read only about 8 of the 48 pixels: at this level one bright pixel
  is enough, and every extra sensor costs energy.

- **Learning without reward, homeostasis, childhood** (600k ticks per
  step): level 7 gets better: ×6.2–×8.2 for seed 1 (which found no lineage
  before) and ×5.2–×8.7 for seed 2. Both lineages kept weight
  normalisation on (30% of founders have it); both lost self-adjusting
  thresholds; childhood stays short (5–80 ticks). The Hebbian mix stays at
  0.05–0.14 in seed 2's lineage but near 0 in seed 1's, so selection does
  not clearly favour it yet. The dark-core level (then 9) does not move: ×1.2–×2.1 with
  12 pixels, ×1.3–×2.2 with 48, and most of those brains wire sensors
  straight to the wheels, without a hidden feature layer. Brightness to
  shape is one step too big; hence levels 9–16, a ladder of smaller steps.

- **Shape ladder** (two lineages from level 8, 400k ticks per level):
  levels 9–10 go well (×4–×10), 11 still works on the average grey
  (×2.3–×3.7), then selectivity fades as that cue goes: ×1.4–×2.2 at 12,
  ×1.4–×1.8 at 13 (same average grey), chance (×0.8–×2.0) at 14–15. The
  brains stay tiny (7–21 neurons, 2–6 pixels): they never build a pattern
  detector, and fall back on one-pixel cues while those last. Open
  question: too little time per step, too little pressure, or too small an
  eye.

- **Shape levels with more pressure** (still food, poison 60, brains at a
  quarter price; 800k ticks per level, from the two level-11 lineages):
  level 12 rises to ×1.5–×2.7 (from ×1.4–×2.2), agents slow down before
  eating (speed at meals 0.94 → 0.58) and brains grow (25–41 neurons). A
  first version jumped from 12 straight to the same average grey: both
  lineages died at once, because with a harsh poison a wrong guess is
  deadly. With level 13 added in between, lineage B gets through 13
  (×1.6–×2.8) and 14, the same average grey (×1.7–×2.5), with brains of
  56–132 neurons reading ~10 pixels; lineage A dies at 13. B's brains grow
  sideways, not deep: 8–12 sensor sheets (a third inhibitory) wired almost
  straight to the wheels, hardly any hidden neurons fed by the eye. That
  wiring could compute "bright sides minus dark middle", or just react to
  the spotted kind's brighter rim (a one-pixel cue): not settled yet.

- **Probes: pattern or one pixel?** `evobrain probe` freezes a saved
  population (no births, no newcomers) and changes the world to test what
  its brains use. Lineage B's level-14 brains (×2.8 at level 14):
  - edible plain kind made *brighter* (peak and average) than the spotted
    poison: still ×1.9–×3.1, though without spots the same brains prefer
    the dimmer kind (×0.72). So the spot drives the choice, not the bright
    rim.
  - plain kind made *dark* (0.19, as dark as the spot): ×0.31, the same as
    a plain dark kind with no spots anywhere (×0.21).
  So they avoid anything darker than the ground: a one-pixel dark-spot
  reflex, not a bright–dark–bright pattern detector. The "same average
  grey" levels still leave that cue (the spot is the darkest thing in
  sight). A true pattern level needs both kinds to show the same pixel
  values in a different order.

- **Inside out: shape at last** (lineage B from level 14, 800k ticks per
  level): level 17 ×3.1–×6.2, 18 ×3.8–×5.8, 19 ×2.8–×3.8, and **20, same
  greys in a different order: ×2.7–×3.7**, with brains of 185–205 neurons
  reading all 12 pixels. Probes on the frozen level-20 population: ×3.3 as
  is, ×0.80–×1.01 when both kinds are made identical, and **×0.24 when the
  two patterns are swapped** (they then pick the poison). No single pixel
  tells the kinds apart, so they read the arrangement of greys. Eye
  patches (`blind_pixels`) show how: covering the middle 2 of 12 pixels
  barely matters (×2.8), seeing only those 2 gives chance (×0.83),
  covering either half of the eye leaves ×1.5, covering all gives chance.
  The skill is spread across the eye: they compare pixels with each other,
  not just aim at an item and check its middle.

- **First look through a camera** (`evobrain watch`): the level-20
  brain watching synthetic frames (a grey wall, one object moving left
  and right) through its camera eye. On the food pattern (dark–bright–dark)
  its gaze follows the object (mean distance 0.07 of the frame width,
  always in view) and zooms in (crop width 0.65); on the poison pattern
  (bright–dark–bright) it stays away (0.20) and zoomed out (0.80). The
  arena's approach-and-avoid carries over to images it never saw.

## Eye rows (a 2D eye)

The eye is 1D by default: one row of `retina_pixels` pixels. The setting
`retina_rows` (odd: 1, 3, 5…) adds rows above and below; pixels are
square, so each row looks as far up or down as a column looks sideways.
Rendering stays 1D: one ray per column, as before; each row is filled
from that ray's nearest item. Items are round discs facing the eye (their
spot a smaller disc in the middle), so a near item fills several rows and
a far one only the middle row. The middle row is exactly the 1D eye, and
its pixels keep their inputs at any number of rows, so rows can be
switched on, raised or switched off under a living population (app:
Settings › Eye rows; CLI: `--set retina_rows=3`). Sensor sheets have a
`rows` gene (centred on the middle row; only rows the eye has count).
Single sensors can read any pixel of the eye: a new one picks any pixel,
and one that drifts can move to the pixel above or below as well as to
the side. (Founders start on the middle row. Before Dec 16, 2026 single
sensors stayed on the middle row; only sheets reached the other rows. See
`docs/run-notes-2026-12-any-row-sensors.md`.) With one row nothing
changes.

**Only what is read is drawn.** Off the middle row, an agent's eye draws
only the pixels its brain reads (its sensor neurons, sheets included); the
rest show the plain background. The middle row is always drawn (motion
cells, mouths), and so is the whole eye of the agent the app follows. The
brain reads nothing else, so the history is exactly the same, bit for bit,
and a 24×5 eye runs about 1.7× as fast. The "what there is to see" stat
(`retina_contrast`) counts the drawn pixels only, so with rows it reads a
little higher than before.
## Photos

Items can show real photos and the background can be a 360° panorama
(`photo_a`, `photo_b`, `panorama`; levels 21–26). `photo_mix` blends a
photo with the item's own pattern, so levels 21–24 turn level 20's
patterns into the photos in four steps. Built in, all CC0, from
scikit-image's sample data (`crates/core/assets/make_photos.py`): Chelsea
the cat (photo: Stefan van der Walt), a coffee cup (Rachel Michetti), the
cup remapped to exactly the cat's greys, and a brick wall (cc0textures.com)
tiled all around. A photo is seen through the same round disc as other
items, with the same haze. Your own: `evobrain run --load world.json
--level 24 --photo-a my_cat.jpg --photo-b my_mug.jpg --panorama
my_room.jpg` (items: the centre square at 32×32 greys; panorama: a centre
band at 360×60), kept in the world's config.

## The camera eye

`evobrain_core::camera` lets any saved brain look at real images with the
body it evolved: its eye reads a crop of the frame (the gaze) as one
horizontal band, split into as many pixels as in the arena. Turning pans
the gaze; driving faster than a quarter of full speed zooms in, slower
zooms out. Body senses are neutral (half hungry, no taste) and dopamine
only comes from outside. Light adaptation (on by default) shows each pixel
relative to the band's mean, around the arena ground's grey, so a dark
room and a bright one look alike.

In the app, the **Camera** tab (Android, macOS and Windows) lets a brain
from your world watch your camera (the phone's back camera on Android,
through the NDK's Camera2 API; the app asks for the permission at first
use): the selected agent, or the best eater.
It shows the live frame with the brain's gaze on it, what its eye sees,
which pixels its sensors fire on, camera and brain frames per second,
spikes per frame, zoom and wheels, and two buttons, Good and Bad, that
give it dopamine. The camera starts only when you press Start camera;
nothing is recorded or saved. `EVOBRAIN_FAKE_CAMERA=1` replaces the
webcam with a synthetic one (an object sliding on a grey wall, switching
between the two level-20 patterns every 5 s), on any platform;
`EVOBRAIN_FAKE_CAMERA=turn` puts it on a textured wall that sweeps left
and right as if the phone turned, with a matching fake gyroscope.

**The phone's own turn, undone** (Android): when you turn the phone, the
whole picture slides and every motion cell would fire. The app reads the
gyroscope (NDK sensor API, no permission) and, before the motion cells,
undoes the slide the turn caused, as the arena undoes the body's turn:
the last frame is sampled again through the gaze shifted back, so a still
room stays silent and only what moves by itself fires. Nothing about the
phone is assumed: which gyroscope axis slides the picture (portrait or
landscape), its sign, how many frame widths a radian is (field of view)
and the delay between the gyroscope's and the camera's clocks (up to
200 ms) are learned from the camera itself, by matching each frame's
column profile with the last one and fitting the turn that predicts the
slide best (`evobrain_core::ego`); it takes about 30 frames of turning the
phone a little, and slowly re-learns (e.g. after turning to landscape).
Stats under the picture: share of motion cells firing, slide left after
undoing (% of the width per frame), how much turn was undone, the axis,
scale, delay and fit (r) learned; **Undo turn** switches it off to
compare. In tests, a still textured room swept by the phone lights 35% of
the motion cells without undoing and 1% with it, while an object drifting
by itself still lights 11%.

**Teaching live**: tap the object in the picture (or drag across it) to
mark it and say "that one" (+ dopamine); Good and Bad still work. The
brain keeps learning as it watches. The tab measures the session: taps,
share of time the gaze is on the object, taps it took to *lock on* (gaze
held on it for 3 s), and, for brains with a mouth, the IoU of what the
mouth bites (pink, under the band) with the marked object. **Keep what it
learned** gives the agent in the world the brain as the session left it.

![Camera tab](docs/camera-tab.png)

- **Eye rows** (lineage B from level 20; 3 rows 800k ticks, then 5 and 9
  rows 500k each, with food growing twice as fast): selectivity holds at
  ×2.8–×3.9 through 3, 5 and 9 rows, and the brains take up the new rows
  bit by bit: pixels read 15 → 34, share of sensors off the middle row
  2% → 14–19%, the sheets' rows gene 1.2 → 2.5. Level 20 can be solved
  with the middle row alone, so rows are not needed yet; they are adopted
  anyway. With the usual food, the 5-row run died out at 300k ticks:
  brains of 250 neurons took 80% of the energy and the population fell
  to 40–60, too few to ride out bad luck; with twice the food, 110–140.

- **Photos** (lineage B from level 20, food twice as fast): with poison
  at 60, it holds a quarter of a photo blended in (level 21: ×3.2–×3.5,
  150–180 agents) but dies at once at half (22). With poison at 45 (now
  the photo levels' setting) it holds half (×2.8–×3.5) and 60% (×2.8–×2.9,
  in 10% steps), then dies within 100k ticks at 70%. While the old
  pattern still works there is no pressure to use the photo, and once it
  fades too far the brains fail before they can adapt: a curriculum trap.
  Real photos alone (24–26) are not reached yet.

## What we measure
Every 500 ticks the simulation records a row of stats (shown as graphs in the
viewer, columns in the CLI and in the `--csv` log). Measuring never changes
the simulation.

| Page | Stats | Question it answers |
|---|---|---|
| Overview | population, edible meals vs a colour-blind eater, generation, energy, births/deaths/reseeds, founder lineages | Is evolution running, and do they pick the right colour? |
| Learning | accuracy of an agent's first 5 meals vs later meals, accuracy right after a colour flip, synapses grown/pruned, share of learning without reward, Hebbian mix, homeostasis and normalisation genes, childhood length and share of children, learning/growth/mutation-rate genes | Do brains learn within a lifetime, and from what? |
| Offspring | share of the dead that had a child, children per dead agent, old age vs starvation, lifespan, reproduction genes, biggest family, newcomers (copies, random) and the share of the living descending from random newcomers | Who passes on their genes, and how? |
| Brains | genome length (genes vs neurons), receptive fields (share of hidden neurons fed by the eye, their width, light-and-dark ones), tiled layers, neurons, synapses, synapse work (updates per agent per tick vs. all synapses), hidden types, share of energy spent on the brain, firing rate, inhibitory share | What do the brains look like and what do they cost, in energy and in computer time? |
| Eyes | level, auto level (steps up, back down, agents put back, share of the way to the next step), auto boosts with food regrowth and neuron cost, eye rows, share of sensors off the middle row, sheet rows, photos and panorama, one-pixel cue left (how much a single pixel still tells the kinds apart), sensor sheets (per agent, columns), share of sensors in sheets, sensor neurons and pixels read, colour channels read, centre vs periphery, inhibitory sensors, body senses, what there is to see (mean difference between a pixel and the empty background) | What do the eyes look at, and how much is there to see? |

**Selectivity** (Overview) = (edible meals / poison meals) ÷ (edible lying /
poison lying): ×1 means no preference. It is the number to watch, because
the plain share of edible meals sticks near 50% when edible food is so
scarce that it is eaten as soon as it grows. The items lying are counted
every tick and averaged over the stats row (and over each auto-level
sample): on a grazed map one count swings by half from one moment to the
next, and selectivity swung with it (×1.0–×2.7 from row to row in a run
that held steady). To check that a selectivity comes from seeing, probe
the population with `--control` (see below).

New properties of the simulation should come with their stats.

## Sharing an experiment (with Claude, or anyone)
**Settings → Share this experiment** exports the running world as three
files, in a folder named after the run (`evobrain-L7-t1.2M-20261210-2130`):

- `summary.md`: level, settings that differ from the level's defaults, a
  table of how the main stats moved, and the best eaters' brains. Short
  and readable: pasting it in a chat is enough for a first look.
- `stats.csv`: every stats row (same columns as `run --csv`).
- `world.json`: the save file, with its history (`world.json.gz` above
  20 MB). It resumes in the app and works with every CLI command.

On **Android** the files go to *Downloads/EvoBrain/…* and the share sheet
opens with them attached and the summary as text: pick Claude. On
**macOS / Windows** they go to *~/Downloads/EvoBrain/…*, the folder
opens and the summary is copied: drag the files into a Claude chat, or
paste. From the **CLI**:

```sh
evobrain report --load world.json --out ~/Downloads   # same three files
```

`run --save` now writes the same save format as the app (world plus stats
history), and every `--load` reads both that and older bare-world files,
so a world from the phone can be probed or resumed on the laptop.

## Settings (in the app)
The **Settings** tab lets you pick any level, switch Auto level and Auto
boost on or off (the cards say what they are waiting for), and change the main
numbers with − / + (hold to repeat): food regrowth, food amount and energy,
poison, how often the edible kind swaps, max / min / starting agents, max age,
speed, eye range, brain size limit, costs, and the world's size.
Most changes apply to the running world at once. Starting agents, the brain
size limit and the world's size apply to the next new world (shown in amber
until then). "New world" keeps your settings; "Reset to defaults" brings them
back. Settings are kept in `settings.json` next to the saved world.

## Layout
- `crates/core`: genome, development, spiking brain, plasticity, world,
  stats. Deterministic: same seed (or same save file) → same history.
- `crates/app`: viewer (macroquad) for Android, macOS, Windows, Linux. Tap an
  agent to see its brain fire and its family highlighted; the other tabs
  hold the graphs, one page per theme. The agent page shows what its retina
  sees right now, which pixels its sensor neurons read, and the receptive
  fields of up to 8 hidden neurons (how much each pixel excites or inhibits
  them). "World off" hides the world so the
  frame time goes to simulating (at Max speed the screen then refreshes
  about 10 times a second). Worlds saved before the retina are not resumed:
  the app starts a new one. The switch in the world's corner picks the
  look: **Simple** (plain dots, cheapest) or **Showcase** for demos
  (creatures with eyes, beating fins and trails, glowing food, spiky
  poison, brains that glow when they fire, animated births and deaths). The world autosaves and resumes on the next
  launch.
- `crates/cli`: headless runner for long evolutions.

```sh
cargo run --release -p evobrain-app                 # viewer
cargo run --release -p evobrain-cli -- run --preset level1 --ticks 2000000 \
    --csv log.csv --save world.json                 # long headless run
cargo run --release -p evobrain-cli -- run --load world.json --level 2   # resume, harder
cargo run --release -p evobrain-cli -- bench --drive 0  # brain speed, new vs old update
# A saved brain watches a folder of images (PNG/JPEG) through its camera
# eye: speed, spikes per frame, sensor spikes per pixel, a CSV per frame
# and a strip image (what the eye saw | where the gaze was):
cargo run --release -p evobrain-cli -- watch --load world.json --images frames/ \
    --csv watch.csv --strip strip.png
# What does a saved population rely on? Freeze it and change the world:
cargo run --release -p evobrain-cli -- probe --load world.json --level 14 \
    --set 'colour_a=[0.19,0.19,0.19]' --ticks 6000
# … or cover part of the eye (pixels 0 = far left):
cargo run --release -p evobrain-cli -- probe --load world.json --set 'blind_pixels=[5,6]'
# … or check that a preference comes from seeing: the same frozen population
# again in a world where poison looks like food (×1 there = it was sight).
# Plenty of food shows the preference best: nothing is eaten for lack of choice.
cargo run --release -p evobrain-cli -- probe --load world.json --set food_regrowth=20 \
    --ticks 20000 --control
```

## Releases
Every push to `main` builds the APK, the Mac app and the Windows app and
publishes them to the `latest` release (`.github/workflows/release.yml`).
To keep the same Android signing key across builds (so updates install over
the old app and keep its saved world), add repository secrets
`ANDROID_KEYSTORE_B64` (base64 of a keystore) and `ANDROID_KEYSTORE_PASSWORD`.
