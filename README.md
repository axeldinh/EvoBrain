# EvoBrain

Brains that are not trained: they **evolve**.

Agents in a 2D world carry small spiking brains grown from a genome. Nobody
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

- **Neuron types**: each with a *count gene*, excitatory or inhibitory,
  firing threshold, membrane time constant, refractory period, a place on a
  2D "brain sheet", spontaneous noise, and a plasticity multiplier.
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
- All learning parameters (learning rate, trace lengths, growth rate,
  pruning threshold…) are genes and evolve.

### Body and world
- Eyes: 3 sectors (left, centre, right) × 2 colours, reporting the nearest
  item. Plus hunger and two taste channels. Two wheels.
- Food of two colours drifts around; one is edible, the other is poison.
  Each colour regrows at a limited rate, so the world has a carrying capacity.
- **Energy is everything**: every neuron, synapse, spike and movement costs
  energy. A bigger brain only survives if it pays for itself.
- Reproduction is asexual: at an evolvable energy threshold, the parent gives
  part of its energy to a mutated copy. The mutation rate evolves too.

### The levers (environment only)
All in `Config` (`evobrain config` prints an editable file):

| Lever | Pressure it creates |
|---|---|
| Poison vs food energy | Colour vision and avoidance |
| `flip_period` (edible colour swaps) | Learning within a lifetime, since a fixed preference fails half the time |
| Neuron/synapse/spike costs | Small, efficient brains unless intelligence pays |
| Food regrowth | Competition, carrying capacity |

Presets: `forage` (colours fixed) and `learn` (colours swap every 2500 ticks).

## What happens (first runs)
With colours fixed, a self-sustaining lineage appears after ~100k ticks.
After ~250 generations only ~12% of the food lying around is edible (poison
piles up because it is avoided), yet ~55% of meals are edible: evolution
discovered colour-selective foraging, often with Braitenberg-like reflex
brains (eyes wired almost directly to the wheels). Next step: switch on the
colour flips and see whether learning brains take over.

## What we measure
Every 500 ticks the simulation records a row of stats (shown as graphs in the
viewer, columns in the CLI and in the `--csv` log). Measuring never changes
the simulation.

| Page | Stats | Question it answers |
|---|---|---|
| Overview | population, edible meals vs a colour-blind eater, generation, energy, births/deaths/reseeds, founder lineages | Is evolution running, and do they pick the right colour? |
| Learning | accuracy of an agent's first 5 meals vs later meals, accuracy right after a colour flip, synapses grown/pruned, learning/growth/mutation-rate genes | Do brains learn within a lifetime? |
| Offspring | share of the dead that had a child, children per dead agent, old age vs starvation, lifespan, reproduction genes, biggest family | Who passes on their genes, and how? |
| Brains | neurons, synapses, hidden types, share of energy spent on the brain, firing rate, inhibitory share | What do the brains look like and what do they cost? |

New properties of the simulation should come with their stats.

## Layout
- `crates/core`: genome, development, spiking brain, plasticity, world,
  stats. Deterministic: same seed (or same save file) → same history.
- `crates/app`: viewer (macroquad) for Android, macOS, Windows, Linux. Tap an
  agent to see its brain fire and its family highlighted; the other tabs
  hold the graphs, one page per theme. "World off" hides the world so the
  frame time goes to simulating (at Max speed the screen then refreshes
  about 10 times a second). The switch in the world's corner picks the
  look: **Simple** (plain dots, cheapest) or **Showcase** for demos
  (creatures with eyes, beating fins and trails, glowing food, spiky
  poison, brains that glow when they fire, animated births and deaths). The world autosaves and resumes on the next
  launch.
- `crates/cli`: headless runner for long evolutions.

```sh
cargo run --release -p evobrain-app                 # viewer
cargo run --release -p evobrain-cli -- run --preset learn --ticks 2000000 \
    --csv log.csv --save world.json                 # long headless run
cargo run --release -p evobrain-cli -- run --load world.json   # resume
```

## Releases
Every push to `main` builds the APK, the Mac app and the Windows app and
publishes them to the `latest` release (`.github/workflows/release.yml`).
To keep the same Android signing key across builds (so updates install over
the old app and keep its saved world), add repository secrets
`ANDROID_KEYSTORE_B64` (base64 of a keystore) and `ANDROID_KEYSTORE_PASSWORD`.
