//! The genome: rules for *growing* a brain, not a list of synapses.
//!
//! A genome holds a handful of neuron types (each with a count gene, firing
//! parameters and a place on a 2D "brain sheet") plus connection rules
//! between types. Development turns this into a concrete sparse network;
//! two siblings with the same genome get different but similar brains.
//!
//! Mutations can change any number, change neuron counts, duplicate a whole
//! neuron type (gene duplication), delete one, and add or remove rules. So
//! both the size and the architecture of the brain evolve.
//!
//! Eyes come in two kinds of genes: single sensors (one world value each)
//! and **sensor sheets**: one gene for a row of sensor neurons that covers a
//! stretch of the eye, one neuron per column. A sheet is placed in eye
//! coordinates (0 = left edge, 1 = right edge), not in pixels, so the same
//! gene works on a 12-pixel eye or a 48-pixel one, and its resolution is
//! just its count gene. A bigger eye costs neurons, not genes.

use crate::rng::Rng;
use serde::{Deserialize, Serialize};

/// Inputs ("world values") a sensor neuron can read. The first few come
/// from the body; the rest are the retina: `retina_pixels` pixels from left
/// to right, each with a red, green and blue channel. Which values a brain
/// reads is not fixed: sensor neuron types are genes that pick one input,
/// appear at random, move to another input, and disappear when they do not
/// pay for their energy.
pub const BODY_INPUTS: [&str; 3] = ["hunger", "taste A", "taste B"];
pub const N_BODY: usize = BODY_INPUTS.len();
pub const CHANNELS: [&str; 3] = ["red", "green", "blue"];

/// Motion cells: besides its pixels, the eye's middle row has two
/// *transient* cells per column, as real retinas do: one fires when that
/// spot of the world gets brighter, one when it gets darker, since the last
/// tick, after the eye's own turning is undone (see [`crate::motion`]).
/// Still things are silent; things that move, and their edges, light up.
/// Only sensor sheets read them (channels 3 and 4).
pub const MOTION: [&str; 2] = ["brightening", "darkening"];
/// The biggest eye: columns (`retina_pixels`) and rows (`retina_rows`).
pub const MAX_EYE_COLS: usize = 64;
pub const MAX_EYE_ROWS: usize = 15;
/// Motion inputs sit after room for the biggest eye's pixels, so their
/// places never move when the eye changes under a living population.
pub const MOTION_BASE: usize = N_BODY + MAX_EYE_COLS * MAX_EYE_ROWS * 3;
/// Length of the world-value vector the world and the camera fill.
pub const N_SENSES: usize = MOTION_BASE + MAX_EYE_COLS * MOTION.len();
/// Channels a sensor sheet can read: red, green, blue, brightening,
/// darkening.
pub const SHEET_CHANNELS: usize = CHANNELS.len() + MOTION.len();

/// The motion input for an eye column (`kind` 0 = brightening, 1 =
/// darkening).
pub fn motion_input(col: usize, kind: usize) -> usize {
    MOTION_BASE + col.min(MAX_EYE_COLS - 1) * 2 + kind.min(1)
}

/// (column, kind) for a motion input, `None` otherwise.
pub fn input_motion(input: usize) -> Option<(usize, usize)> {
    input
        .checked_sub(MOTION_BASE)
        .filter(|&k| k < MAX_EYE_COLS * 2)
        .map(|k| (k / 2, k % 2))
}

/// Total number of inputs for a retina of `px` pixels (all rows).
pub fn n_inputs(px: usize) -> usize {
    N_BODY + px * CHANNELS.len()
}

/// The eye's size: `cols` pixels across (`retina_pixels`) and `rows` rows
/// (`retina_rows`, odd, 1 = a 1D eye). Pixels are stored middle row first,
/// so slots `0..cols` are exactly a 1D eye's pixels whatever the number of
/// rows: switching rows on or off never moves what a sensor reads. The
/// other rows follow, top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Eye {
    pub cols: usize,
    pub rows: usize,
}

impl Eye {
    pub fn new(cols: usize, rows: usize) -> Eye {
        Eye {
            cols: cols.max(1),
            rows: rows.max(1) | 1,
        }
    }
    pub fn pixels(&self) -> usize {
        self.cols * self.rows
    }
    /// The middle row (row 0 = top).
    pub fn mid(&self) -> usize {
        self.rows / 2
    }
    /// Storage slot of the pixel at (`col`, `row`).
    pub fn slot(&self, col: usize, row: usize) -> usize {
        let (col, row) = (col.min(self.cols - 1), row.min(self.rows - 1));
        let mid = self.mid();
        let block = match row.cmp(&mid) {
            std::cmp::Ordering::Equal => 0,
            std::cmp::Ordering::Less => row + 1,
            std::cmp::Ordering::Greater => row,
        };
        block * self.cols + col
    }
    /// (`col`, `row`) of a storage slot.
    pub fn place(&self, slot: usize) -> (usize, usize) {
        let (block, col) = (slot / self.cols, slot % self.cols);
        let mid = self.mid();
        let row = match block {
            0 => mid,
            b if b <= mid => b - 1,
            b => b,
        };
        (col, row.min(self.rows - 1))
    }
}

/// (pixel, channel) for a retina input, `None` for a body input.
pub fn input_pixel(input: usize) -> Option<(usize, usize)> {
    if input >= MOTION_BASE {
        return None;
    }
    input
        .checked_sub(N_BODY)
        .map(|k| (k / CHANNELS.len(), k % CHANNELS.len()))
}

pub fn input_name(input: usize) -> String {
    if let Some((col, k)) = input_motion(input) {
        return format!("column {} {}", col + 1, MOTION[k]);
    }
    match input_pixel(input) {
        None => BODY_INPUTS.get(input).copied().unwrap_or("?").to_owned(),
        Some((p, c)) => format!("pixel {} {}", p + 1, CHANNELS[c]),
    }
}

/// Motor channels (outputs to the body).
pub const MOTOR_NAMES: [&str; 2] = ["left wheel", "right wheel"];
pub const N_MOTORS: usize = MOTOR_NAMES.len();

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    /// Reads one input (see [`input_name`]).
    Sensor(u16),
    /// A sensor sheet on one colour channel: `count` neurons spread evenly
    /// over the eye from `eye_from` to `eye_to`, each reading the pixel
    /// under it.
    Sheet(u8),
    Motor(u8),
    Hidden,
    /// A mouth sheet: `count` neurons spread over the eye from `eye_from`
    /// to `eye_to`, like a sensor sheet but as an output. Each neuron
    /// stands for the eye column under it; when it is busy, a bite takes
    /// that column (see `Config::bite_range`). Biting just the columns an
    /// item fills = outlining it: segmentation through eating.
    Mouth,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NeuronType {
    /// Stable id so connection rules survive duplication/deletion.
    pub id: u32,
    pub role: Role,
    /// How many neurons of this type are grown.
    pub count: u16,
    /// Excitatory (positive) or inhibitory (negative) output synapses.
    pub excitatory: bool,
    /// Firing threshold (membrane units).
    pub threshold: f32,
    /// Membrane time constant in ticks.
    pub tau: f32,
    /// Refractory period in ticks.
    pub refractory: u8,
    /// Centre and spread on the 2D brain sheet ([0,1]^2).
    pub x: f32,
    pub y: f32,
    pub spread: f32,
    /// Sensor drive gain (only used by sensor types).
    pub gain: f32,
    /// Spontaneous noise current (std per tick).
    pub noise: f32,
    /// Learning-rate multiplier for synapses *onto* this type.
    pub plasticity: f32,
    /// Sheets only: the stretch of the eye covered, in [0,1] (left to right).
    #[serde(default)]
    pub eye_from: f32,
    #[serde(default)]
    pub eye_to: f32,
    /// Sheets only: rows of the sheet (1 for a 1D eye; for 2D eyes later).
    #[serde(default = "one")]
    pub rows: u16,
    /// Hidden types only: neurons laid out evenly along the brain sheet's y
    /// axis (in eye order) instead of scattered, giving one neuron per
    /// stretch of the eye: a layer with local receptive fields everywhere.
    #[serde(default)]
    pub tiled: bool,
}

fn one() -> u16 {
    1
}

impl NeuronType {
    /// Reads the world (single sensor or sheet): never receives synapses.
    pub fn is_sensor(&self) -> bool {
        matches!(self.role, Role::Sensor(_) | Role::Sheet(_))
    }
}

/// The eye column bitten by neuron `k` of a mouth sheet, and where the
/// neuron sits on the brain sheet (next to the sensor sheets, in eye order,
/// so short-reach rules from a sensor sheet reach the mouth neurons of the
/// same columns).
pub fn mouth_neuron(t: &NeuronType, k: usize, eye: Eye) -> (usize, (f32, f32)) {
    let n = (t.count as usize).max(1);
    let (a, b) = (t.eye_from.min(t.eye_to), t.eye_from.max(t.eye_to));
    let u = a + (b - a) * (k as f32 + 0.5) / n as f32;
    let col = ((u * eye.cols as f32) as usize).min(eye.cols - 1);
    (col, (t.x, u.clamp(0.0, 1.0)))
}

/// The pixel and input read by neuron `k` of a sheet, and where it sits on
/// the brain sheet (in eye order, like single sensors). A sheet has
/// `rows` rows (no more than the eye has), centred on the middle row;
/// its neurons fill the rows one after the other.
pub fn sheet_neuron(t: &NeuronType, k: usize, eye: Eye) -> (usize, (f32, f32)) {
    let c = match t.role {
        Role::Sheet(c) => (c as usize).min(SHEET_CHANNELS - 1),
        _ => 0,
    };
    let n = (t.count as usize).max(1);
    let rows = (t.rows as usize).clamp(1, eye.rows).min(n);
    let cols = n.div_ceil(rows);
    let (ci, ri) = (k % cols, k / cols);
    let (a, b) = (t.eye_from.min(t.eye_to), t.eye_from.max(t.eye_to));
    let u = a + (b - a) * (ci as f32 + 0.5) / cols as f32;
    let col = ((u * eye.cols as f32) as usize).min(eye.cols - 1);
    // Rows centred on the middle row.
    let row = (eye.mid() + ri).saturating_sub(rows / 2).min(eye.rows - 1);
    // Motion cells only on the middle row.
    let (input, row) = if c >= CHANNELS.len() {
        (motion_input(col, c - CHANNELS.len()), eye.mid())
    } else {
        (N_BODY + eye.slot(col, row) * CHANNELS.len() + c, row)
    };
    let off = row as f32 - eye.mid() as f32;
    (
        input,
        (
            (0.03 + 0.06 * c as f32 + 0.012 * off).clamp(0.0, 1.0),
            u.clamp(0.0, 1.0),
        ),
    )
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConnRule {
    pub from: u32,
    pub to: u32,
    /// Base connection probability for a pair at distance 0.
    pub prob: f32,
    /// Initial synaptic weight (magnitude).
    pub weight: f32,
    /// Spatial reach on the brain sheet.
    pub radius: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Genome {
    pub types: Vec<NeuronType>,
    pub rules: Vec<ConnRule>,
    pub next_id: u32,

    // Plasticity during life.
    /// Global learning rate of dopamine-gated STDP.
    pub learning_rate: f32,
    pub a_plus: f32,
    pub a_minus: f32,
    /// STDP trace time constant (ticks).
    pub trace_tau: f32,
    /// Eligibility trace time constant (ticks): how long a pre/post pairing
    /// stays "taggable" by a later dopamine pulse.
    pub elig_tau: f32,
    /// Expected new-synapse attempts per neuron per structural pass.
    pub growth_rate: f32,
    /// Max distance on the sheet for new synapses.
    pub growth_radius: f32,
    /// Weight given to a newly grown synapse.
    pub growth_weight: f32,
    /// Synapses weaker than this (and old enough) are removed.
    pub prune_below: f32,
    /// Max outgoing synapses per neuron (keeps the brain sparse).
    pub max_out: u16,
    pub w_max: f32,
    /// Learning without dopamine: weight change = learning rate ×
    /// (hebb_mix + dopamine) × eligibility. 0 = only dopamine teaches; above
    /// 0, spike timing changes weights all the time (Hebbian learning), so
    /// features can be learned between meals.
    #[serde(default)]
    pub hebb_mix: f32,
    /// Self-adjusting thresholds (homeostasis): each spike raises the
    /// neuron's threshold by this much, and the extra decays with
    /// `homeo_tau` ticks. Busy neurons calm down, quiet ones wake up. 0 = off.
    #[serde(default)]
    pub homeo_plus: f32,
    #[serde(default = "default_homeo_tau")]
    pub homeo_tau: f32,
    /// Weight normalisation: every structural pass, the excitatory input
    /// weights of each neuron are scaled to sum to this. Neurons then compete
    /// for inputs and learn different things. 0 = off.
    #[serde(default)]
    pub in_norm: f32,
    /// Childhood, in ticks: a newborn stays put and looks around (it turns
    /// slowly on the spot), cannot eat or breed, and pays for its brain.
    /// Plasticity is on, so it can learn what the world looks like first.
    #[serde(default)]
    pub childhood: f32,
    /// Evolved plasticity rule ("ABCD", Najarro & Risi 2020): every
    /// structural pass each synapse changes by `abcd_rate` × the
    /// postsynaptic plasticity × (A·pre·post + B·pre + C·post + D), where
    /// pre and post are the two neurons' firing over the pass (1 = a spike
    /// every 10 ticks). One rule for the whole brain, as in a genome that
    /// cannot afford a rule per synapse. Evolution picks the rule: Hebbian
    /// (A > 0), anti-Hebbian, pre- or post-only decay… 0 = off.
    #[serde(default)]
    pub abcd_rate: f32,
    #[serde(default)]
    pub abcd: [f32; 4],

    // Life history.
    /// Energy level at which the agent splits off a child.
    pub repro_energy: f32,
    /// Fraction of the parent's energy given to the child.
    pub child_share: f32,
    /// Mutation step size; evolves too.
    pub mutation_rate: f32,
}

fn default_homeo_tau() -> f32 {
    500.0
}

fn clamp(x: f32, lo: f32, hi: f32) -> f32 {
    x.max(lo).min(hi)
}

/// Where a sensor for `input` sits on the brain sheet: retina sensors in
/// retina order along y, one column per colour; body sensors anywhere.
///
/// `px` = eye columns, `rows` = eye rows. A pixel off the middle row sits
/// at its column, shifted across a little by its row (as sheets do).
fn sensor_place(input: usize, px: usize, rows: usize, rng: &mut Rng) -> (f32, f32) {
    match input_pixel(input) {
        Some((p, c)) if p >= px && px > 0 && rows > 1 => {
            let (col, row) = Eye::new(px, rows).place(p);
            let off = row as f32 - (rows / 2) as f32;
            (
                (0.03 + 0.06 * c as f32 + 0.012 * off).clamp(0.0, 1.0),
                (col as f32 + 0.5) / px as f32,
            )
        }
        Some((p, c)) => (0.03 + 0.06 * c as f32, (p as f32 + 0.5) / px.max(1) as f32),
        None => (0.2, rng.f32()),
    }
}

/// A new world value for a sensor that mutates.
///
/// With rows (`rows` > 1), a pixel's neighbour can be the one above or
/// below, and "anywhere" is any pixel of the whole eye.
fn retarget(input: usize, px: usize, rows: usize, rng: &mut Rng) -> usize {
    let n = n_inputs(px * rows.max(1));
    match input_pixel(input) {
        Some((p, c)) if rows > 1 && px > 0 && p < px * rows && rng.chance(0.7) => {
            let eye = Eye::new(px, rows);
            if rng.chance(0.7) {
                let (col, row) = eye.place(p);
                let up = rng.chance(0.5);
                let (col, row) = if rng.chance(0.5) {
                    // Across.
                    (if up { col.saturating_sub(1) } else { col + 1 }, row)
                } else {
                    // Up or down.
                    (col, if up { row.saturating_sub(1) } else { row + 1 })
                };
                N_BODY + eye.slot(col, row) * CHANNELS.len() + c
            } else {
                N_BODY + p * CHANNELS.len() + rng.below(CHANNELS.len())
            }
        }
        Some((p, c)) if p < px && rng.chance(0.7) => {
            if rng.chance(0.7) {
                let q = if rng.chance(0.5) {
                    p.saturating_sub(1)
                } else {
                    (p + 1).min(px - 1)
                };
                N_BODY + q * CHANNELS.len() + c
            } else {
                N_BODY + p * CHANNELS.len() + rng.below(CHANNELS.len())
            }
        }
        _ => rng.below(n),
    }
}

impl Genome {
    /// A tiny random genome: a few sensor neurons reading random world
    /// values, the two motors, one small hidden type and a few random wiring
    /// rules. `px` = retina width in pixels.
    pub fn random(rng: &mut Rng, px: usize) -> Genome {
        let mut g = Genome {
            types: Vec::new(),
            rules: Vec::new(),
            next_id: 0,
            learning_rate: rng.range(0.0, 0.05),
            a_plus: rng.range(0.2, 1.0),
            a_minus: rng.range(0.2, 1.0),
            trace_tau: rng.range(5.0, 20.0),
            elig_tau: rng.range(50.0, 400.0),
            growth_rate: rng.range(0.0, 0.3),
            growth_radius: rng.range(0.1, 0.4),
            growth_weight: rng.range(0.1, 0.4),
            prune_below: rng.range(0.01, 0.1),
            max_out: 12,
            w_max: 2.0,
            hebb_mix: if rng.chance(0.5) {
                rng.range(0.0, 0.1)
            } else {
                0.0
            },
            homeo_plus: if rng.chance(0.5) {
                rng.range(0.0, 0.1)
            } else {
                0.0
            },
            homeo_tau: rng.range(100.0, 2000.0),
            in_norm: if rng.chance(0.3) {
                rng.range(0.5, 3.0)
            } else {
                0.0
            },
            childhood: 0.0,
            abcd_rate: if rng.chance(0.3) {
                rng.range(0.0, 0.02)
            } else {
                0.0
            },
            abcd: std::array::from_fn(|_| rng.range(-1.0, 1.0)),
            repro_energy: rng.range(140.0, 220.0),
            child_share: rng.range(0.3, 0.6),
            mutation_rate: 0.1,
        };

        // Half the founders start with a small sheet and few single sensors.
        let n_sensors = if rng.chance(0.5) {
            let t = g.new_sheet(3 + rng.below(4) as u16, rng);
            g.types.push(t);
            1 + rng.below(3)
        } else {
            4 + rng.below(5)
        };
        for _ in 0..n_sensors {
            let input = rng.below(n_inputs(px)) as u16;
            let t = g.new_type(Role::Sensor(input), 1, px, rng);
            g.types.push(t);
        }
        for m in 0..N_MOTORS {
            let t = g.new_type(Role::Motor(m as u8), 1, px, rng);
            g.types.push(t);
        }
        let hidden_count = 2 + rng.below(4) as u16;
        let t = g.new_type(Role::Hidden, hidden_count, px, rng);
        g.types.push(t);

        let n_rules = 4 + rng.below(6);
        for _ in 0..n_rules {
            if let Some(r) = g.random_rule(rng) {
                g.rules.push(r);
            }
        }
        g
    }

    /// A new mouth sheet of `count` neurons over a stretch of the eye
    /// around its middle.
    fn new_mouth(&mut self, count: u16, rng: &mut Rng) -> NeuronType {
        let mut t = self.new_type(Role::Mouth, count, 1, rng);
        let centre = rng.range(0.3, 0.7);
        let half = rng.range(0.15, 0.5);
        t.eye_from = clamp(centre - half, 0.0, 1.0);
        t.eye_to = clamp(centre + half, 0.0, 1.0);
        // Next to the sensor sheets (x = 0.03), in eye order: a short-reach
        // rule wires each eye column to the mouth neuron of that column.
        t.x = 0.1;
        t.y = centre;
        t
    }

    /// Mouth sheets in the genome.
    pub fn mouths(&self) -> usize {
        self.types.iter().filter(|t| t.role == Role::Mouth).count()
    }

    /// A new sensor sheet of `count` columns on a random stretch of the eye.
    fn new_sheet(&mut self, count: u16, rng: &mut Rng) -> NeuronType {
        let mut t = self.new_type(Role::Sheet(rng.below(SHEET_CHANNELS) as u8), count, 1, rng);
        let centre = rng.f32();
        let half = rng.range(0.1, 0.5);
        t.eye_from = clamp(centre - half, 0.0, 1.0);
        t.eye_to = clamp(centre + half, 0.0, 1.0);
        t.x = 0.03;
        t.y = centre;
        t
    }

    fn new_type(&mut self, role: Role, count: u16, px: usize, rng: &mut Rng) -> NeuronType {
        self.new_type_rows(role, count, px, 1, rng)
    }

    fn new_type_rows(
        &mut self,
        role: Role,
        count: u16,
        px: usize,
        rows: usize,
        rng: &mut Rng,
    ) -> NeuronType {
        let id = self.next_id;
        self.next_id += 1;
        // Rough default layout: sensors on the left, motors on the right.
        // Retina sensors are laid out like the retina (top of the sheet =
        // left of the eye), so wiring rules with a short reach give local
        // receptive fields.
        let (x, y, spread) = match role {
            Role::Sensor(i) => {
                let (x, y) = sensor_place(i as usize, px, rows, rng);
                (x, y, 0.01)
            }
            Role::Sheet(_) => (0.03, 0.5, 0.0),
            Role::Motor(_) => (rng.range(0.75, 1.0), rng.f32(), rng.range(0.02, 0.15)),
            Role::Mouth => (0.1, 0.5, 0.0),
            Role::Hidden => (rng.range(0.25, 0.75), rng.f32(), rng.range(0.02, 0.15)),
        };
        NeuronType {
            id,
            role,
            count,
            excitatory: !matches!(role, Role::Hidden) || rng.chance(0.75),
            threshold: 1.0,
            tau: rng.range(4.0, 20.0),
            refractory: 2,
            x,
            y,
            spread,
            gain: rng.range(0.2, 0.8),
            noise: rng.range(0.1, 0.5),
            plasticity: rng.range(0.5, 1.5),
            eye_from: 0.0,
            eye_to: 0.0,
            rows: 1,
            tiled: false,
        }
    }

    fn random_rule(&self, rng: &mut Rng) -> Option<ConnRule> {
        // Any type can send; sensors never receive (they are driven by the body).
        let targets: Vec<u32> = self
            .types
            .iter()
            .filter(|t| !t.is_sensor())
            .map(|t| t.id)
            .collect();
        if targets.is_empty() || self.types.is_empty() {
            return None;
        }
        let from = self.types[rng.below(self.types.len())].id;
        let to = targets[rng.below(targets.len())];
        Some(ConnRule {
            from,
            to,
            prob: rng.range(0.2, 1.0),
            weight: rng.range(0.2, 1.5),
            radius: rng.range(0.3, 1.5),
        })
    }

    pub fn type_index(&self, id: u32) -> Option<usize> {
        self.types.iter().position(|t| t.id == id)
    }

    pub fn total_neurons(&self) -> usize {
        self.types.iter().map(|t| t.count as usize).sum()
    }

    pub fn hidden_types(&self) -> usize {
        self.types.iter().filter(|t| t.role == Role::Hidden).count()
    }

    /// Number of sensor neuron types (single sensors and sheets).
    pub fn sensor_types(&self) -> usize {
        self.types.iter().filter(|t| t.is_sensor()).count()
    }

    /// Number of sensor sheets.
    pub fn sheets(&self) -> usize {
        self.types
            .iter()
            .filter(|t| matches!(t.role, Role::Sheet(_)))
            .count()
    }

    /// Genome length: neuron types plus wiring rules. Brain size can grow
    /// without it (count genes, sheets).
    pub fn genes(&self) -> usize {
        self.types.len() + self.rules.len()
    }

    /// Return a mutated copy (asexual reproduction).
    pub fn mutated(&self, rng: &mut Rng, max_neurons: usize, px: usize) -> Genome {
        self.mutated_rows(rng, max_neurons, px, 1)
    }

    /// [`Genome::mutated`] for an eye of `rows` rows: new single sensors
    /// can read any pixel of it, not only the middle row.
    pub fn mutated_rows(
        &self,
        rng: &mut Rng,
        max_neurons: usize,
        px: usize,
        rows: usize,
    ) -> Genome {
        let mut g = self.clone();
        g.mutate_rows(rng, max_neurons, px, rows);
        g
    }

    /// [`Genome::mutated`] in a world where bites pay: mouth sheets can
    /// also appear (with a wiring rule into them) or be lost.
    pub fn mutated_with_mouths(
        &self,
        rng: &mut Rng,
        max_neurons: usize,
        px: usize,
        rows: usize,
        mouths: bool,
    ) -> Genome {
        let mut g = self.mutated_rows(rng, max_neurons, px, rows);
        if mouths {
            if rng.chance(0.03) && g.mouths() == 0 && g.total_neurons() + 8 <= max_neurons {
                g.add_mouth(rng);
            }
            let m: Vec<usize> = (0..g.types.len())
                .filter(|&i| g.types[i].role == Role::Mouth)
                .collect();
            if !m.is_empty() && rng.chance(0.005) {
                let id = g.types[m[rng.below(m.len())]].id;
                g.types.retain(|t| t.id != id);
                g.rules.retain(|r| r.from != id && r.to != id);
            }
        }
        g
    }

    /// Add a small mouth sheet, fed by one rule from a random sender (a
    /// sensor sheet if there is one: eye columns to mouth columns).
    pub fn add_mouth(&mut self, rng: &mut Rng) {
        let t = self.new_mouth(4 + rng.below(5) as u16, rng);
        let to = t.id;
        let senders: Vec<u32> = self
            .types
            .iter()
            .filter(|t| matches!(t.role, Role::Sheet(_)))
            .map(|t| t.id)
            .collect();
        self.types.push(t);
        let from = if senders.is_empty() {
            self.types[rng.below(self.types.len() - 1)].id
        } else {
            senders[rng.below(senders.len())]
        };
        self.rules.push(ConnRule {
            from,
            to,
            prob: rng.range(0.3, 1.0),
            weight: rng.range(0.3, 1.5),
            radius: rng.range(0.05, 0.3),
        });
    }

    pub fn mutate(&mut self, rng: &mut Rng, max_neurons: usize, px: usize) {
        self.mutate_rows(rng, max_neurons, px, 1)
    }

    pub fn mutate_rows(&mut self, rng: &mut Rng, max_neurons: usize, px: usize, rows: usize) {
        let rows = rows.max(1);
        // The mutation rate itself evolves (log-normal step).
        self.mutation_rate = clamp(self.mutation_rate * (0.15 * rng.normal()).exp(), 0.01, 0.5);
        let s = self.mutation_rate;
        let p = 0.15; // chance that a given number is perturbed

        macro_rules! nudge {
            ($field:expr, $scale:expr, $lo:expr, $hi:expr) => {
                if rng.chance(p) {
                    $field = clamp($field + rng.normal() * s * $scale, $lo, $hi);
                }
            };
        }

        nudge!(self.learning_rate, 0.02, 0.0, 0.5);
        nudge!(self.a_plus, 0.3, 0.0, 2.0);
        nudge!(self.a_minus, 0.3, 0.0, 2.0);
        nudge!(self.trace_tau, 5.0, 1.0, 50.0);
        nudge!(self.elig_tau, 80.0, 5.0, 2000.0);
        nudge!(self.growth_rate, 0.1, 0.0, 2.0);
        nudge!(self.growth_radius, 0.1, 0.02, 1.5);
        nudge!(self.growth_weight, 0.1, 0.01, 1.0);
        nudge!(self.prune_below, 0.03, 0.0, 0.5);
        nudge!(self.w_max, 0.5, 0.2, 5.0);
        nudge!(self.repro_energy, 30.0, 0.0, 10_000.0);
        nudge!(self.child_share, 0.1, 0.1, 0.9);
        nudge!(self.hebb_mix, 0.05, 0.0, 1.0);
        nudge!(self.homeo_plus, 0.03, 0.0, 0.5);
        nudge!(self.homeo_tau, 300.0, 10.0, 5000.0);
        nudge!(self.childhood, 150.0, 0.0, 3000.0);
        if self.abcd_rate > 0.0 {
            nudge!(self.abcd_rate, 0.005, 0.0, 0.2);
        }
        for k in 0..4 {
            nudge!(self.abcd[k], 0.2, -2.0, 2.0);
        }
        // The evolved rule switches on or off now and then.
        if rng.chance(0.005) {
            self.abcd_rate = if self.abcd_rate > 0.0 {
                0.0
            } else {
                rng.range(0.0, 0.02)
            };
        }
        if self.in_norm > 0.0 {
            nudge!(self.in_norm, 0.5, 0.05, 10.0);
        }
        // Normalisation switches on or off now and then.
        if rng.chance(0.005) {
            self.in_norm = if self.in_norm > 0.0 {
                0.0
            } else {
                rng.range(0.5, 3.0)
            };
        }
        if rng.chance(p) {
            let v = self.max_out as f32 + rng.normal() * s * 10.0;
            self.max_out = clamp(v.round(), 1.0, 64.0) as u16;
        }

        for t in self.types.iter_mut() {
            nudge!(t.threshold, 0.3, 0.1, 5.0);
            nudge!(t.tau, 4.0, 1.0, 100.0);
            nudge!(t.x, 0.2, 0.0, 1.0);
            nudge!(t.y, 0.2, 0.0, 1.0);
            nudge!(t.spread, 0.05, 0.0, 0.5);
            nudge!(t.gain, 0.3, 0.0, 3.0);
            nudge!(t.noise, 0.05, 0.0, 1.0);
            nudge!(t.plasticity, 0.3, 0.0, 3.0);
            if rng.chance(p * s) {
                let r = t.refractory as i32 + if rng.chance(0.5) { 1 } else { -1 };
                t.refractory = r.clamp(0, 20) as u8;
            }
            // Hidden and sensor neurons may switch sign: an inhibitory
            // sensor lets one channel be compared with another directly
            // (red minus green, bright edges minus a dark centre).
            if !matches!(t.role, Role::Motor(_) | Role::Mouth) && rng.chance(0.01) {
                t.excitatory = !t.excitatory;
            }
            // A sheet slides along the eye, widens or narrows, and rarely
            // switches channel.
            if t.role == Role::Mouth && rng.chance(p) {
                let centre = (t.eye_from + t.eye_to) / 2.0 + rng.normal() * s * 0.3;
                let half = (t.eye_to - t.eye_from).abs() / 2.0;
                let half = clamp(half * (rng.normal() * s * 2.0).exp(), 0.01, 0.5);
                t.eye_from = clamp(centre - half, 0.0, 1.0);
                t.eye_to = clamp(centre + half, 0.0, 1.0);
                t.y = clamp(centre, 0.0, 1.0);
            }
            if let Role::Sheet(c) = t.role {
                if rng.chance(p) {
                    let centre = (t.eye_from + t.eye_to) / 2.0 + rng.normal() * s * 0.3;
                    let half = (t.eye_to - t.eye_from).abs() / 2.0;
                    let half = clamp(half * (rng.normal() * s * 2.0).exp(), 0.01, 0.5);
                    t.eye_from = clamp(centre - half, 0.0, 1.0);
                    t.eye_to = clamp(centre + half, 0.0, 1.0);
                    t.y = clamp(centre, 0.0, 1.0);
                }
                if rng.chance(0.005) {
                    t.role = Role::Sheet(
                        ((c as usize + 1 + rng.below(SHEET_CHANNELS - 1)) % SHEET_CHANNELS) as u8,
                    );
                }
                // Rows (they only count where the eye has them).
                if rng.chance(0.01) {
                    t.rows = if rng.chance(0.5) {
                        t.rows.saturating_sub(1).max(1)
                    } else {
                        (t.rows + 1).min(31)
                    };
                }
            }
            if t.role == Role::Hidden && rng.chance(0.005) {
                t.tiled = !t.tiled;
            }
            // A sensor drifts to another world value: usually the
            // neighbouring pixel, sometimes another colour, rarely anywhere.
            if let Role::Sensor(i) = t.role {
                if rng.chance(0.01) {
                    let new = retarget(i as usize, px, rows, rng);
                    let (x, y) = sensor_place(new, px, rows, rng);
                    t.role = Role::Sensor(new as u16);
                    t.x = x;
                    t.y = y;
                }
            }
        }
        for r in self.rules.iter_mut() {
            nudge!(r.prob, 0.2, 0.0, 1.0);
            nudge!(r.weight, 0.3, 0.0, 5.0);
            nudge!(r.radius, 0.2, 0.02, 2.0);
        }

        // --- Brain size: neuron counts ---
        let mut total = self.total_neurons();
        for i in 0..self.types.len() {
            if rng.chance(0.06) {
                let c = self.types[i].count as i32;
                // Sheets and tiled layers change resolution by a fraction.
                let scaled = matches!(self.types[i].role, Role::Sheet(_) | Role::Mouth)
                    || self.types[i].tiled;
                let step = if scaled { 1 + c / 5 } else { 1 };
                let delta: i32 = if rng.chance(0.5) {
                    step + rng.below(2) as i32
                } else {
                    -step - rng.below(2) as i32
                };
                let new_c = (c + delta).max(1);
                let grow = new_c - c;
                if grow > 0 && total + grow as usize > max_neurons {
                    continue;
                }
                self.types[i].count = new_c as u16;
                total = (total as i32 + new_c - c) as usize;
            }
        }

        // --- Architecture: gene duplication / deletion of hidden types ---
        // (sheets can be duplicated too: an ON/OFF pair, or a second
        // channel, starts as a copy)
        let hidden: Vec<usize> = (0..self.types.len())
            .filter(|&i| self.types[i].role == Role::Hidden)
            .collect();
        let dup: Vec<usize> = (0..self.types.len())
            .filter(|&i| matches!(self.types[i].role, Role::Hidden | Role::Sheet(_)))
            .collect();
        if !dup.is_empty() && rng.chance(0.02) {
            let src = dup[rng.below(dup.len())];
            let count = self.types[src].count as usize;
            if total + count <= max_neurons {
                let mut copy = self.types[src].clone();
                let old_id = copy.id;
                copy.id = self.next_id;
                self.next_id += 1;
                copy.x = clamp(copy.x + rng.normal() * 0.1, 0.0, 1.0);
                copy.y = clamp(copy.y + rng.normal() * 0.1, 0.0, 1.0);
                let new_id = copy.id;
                self.types.push(copy);
                // The duplicate inherits every rule of the original.
                let mut extra = Vec::new();
                for r in &self.rules {
                    if r.from == old_id || r.to == old_id {
                        let mut r2 = r.clone();
                        if r2.from == old_id {
                            r2.from = new_id;
                        }
                        if r2.to == old_id {
                            r2.to = new_id;
                        }
                        extra.push(r2);
                    }
                }
                self.rules.extend(extra);
            }
        } else if !hidden.is_empty() && rng.chance(0.01) {
            let victim = hidden[rng.below(hidden.len())];
            let id = self.types[victim].id;
            self.types.remove(victim);
            self.rules.retain(|r| r.from != id && r.to != id);
        }
        // A brand-new small hidden type now and then.
        let total = self.total_neurons();
        if rng.chance(0.005) && total + 2 <= max_neurons {
            let t = self.new_type(Role::Hidden, 2, px, rng);
            self.types.push(t);
        }

        // A new small sheet now and then.
        if rng.chance(0.005) && self.total_neurons() + 4 <= max_neurons {
            let t = self.new_sheet(2 + rng.below(3) as u16, rng);
            let from = t.id;
            self.types.push(t);
            if let Some(mut r) = self.random_rule(rng) {
                r.from = from;
                self.rules.push(r);
            }
        }

        // --- Senses: a sensor for a random world value appears, or one is
        // lost. Useless ones cost energy, so selection removes them.
        if rng.chance(0.02) && self.total_neurons() < max_neurons {
            let input = rng.below(n_inputs(px * rows)) as u16;
            let t = self.new_type_rows(Role::Sensor(input), 1, px, rows, rng);
            let from = t.id;
            self.types.push(t);
            // Born with one outgoing rule so that it can matter at once.
            if let Some(mut r) = self.random_rule(rng) {
                r.from = from;
                self.rules.push(r);
            }
        }
        let sensors: Vec<usize> = (0..self.types.len())
            .filter(|&i| self.types[i].is_sensor())
            .collect();
        if !sensors.is_empty() && rng.chance(0.015) {
            let victim = sensors[rng.below(sensors.len())];
            let id = self.types[victim].id;
            self.types.remove(victim);
            self.rules.retain(|r| r.from != id && r.to != id);
        }

        // --- Wiring rules ---
        if rng.chance(0.05) {
            if let Some(r) = self.random_rule(rng) {
                self.rules.push(r);
            }
        }
        if !self.rules.is_empty() && rng.chance(0.03) {
            let i = rng.below(self.rules.len());
            self.rules.remove(i);
        }
        if !self.rules.is_empty() && rng.chance(0.03) {
            // Re-target one end of a rule.
            let i = rng.below(self.rules.len());
            if let Some(r) = self.random_rule(rng) {
                if rng.chance(0.5) {
                    self.rules[i].from = r.from;
                } else {
                    self.rules[i].to = r.to;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_genome_is_tiny() {
        let mut rng = Rng::new(3);
        let g = Genome::random(&mut rng, 24);
        assert!(g.total_neurons() <= 8 + N_MOTORS + 6);
        for seed in 0..50 {
            let g = Genome::random(&mut Rng::new(seed), 24);
            assert!(g.total_neurons() <= 9 + N_MOTORS + 6, "seed {seed}");
        }
        let sensor_neurons: usize = g
            .types
            .iter()
            .filter(|t| t.is_sensor())
            .map(|t| t.count as usize)
            .sum();
        assert!(sensor_neurons >= 4);
        assert!(g
            .rules
            .iter()
            .all(|r| g.type_index(r.from).is_some() && g.type_index(r.to).is_some()));
    }

    #[test]
    fn mutation_respects_cap_and_rule_integrity() {
        let mut rng = Rng::new(7);
        let mut g = Genome::random(&mut rng, 24);
        let mut saw_new_input = false;
        let first: Vec<Role> = g.types.iter().map(|t| t.role).collect();
        for _ in 0..5000 {
            g.mutate(&mut rng, 60, 24);
            assert!(g.total_neurons() <= 60);
            for r in &g.rules {
                assert!(g.type_index(r.from).is_some());
                let to = g.type_index(r.to).unwrap();
                assert!(!g.types[to].is_sensor());
            }
            for t in &g.types {
                if matches!(t.role, Role::Sheet(_)) {
                    assert!(t.eye_from >= 0.0 && t.eye_to <= 1.0 && t.count >= 1);
                }
                if let Role::Sensor(i) = t.role {
                    assert!((i as usize) < n_inputs(24));
                    saw_new_input |= !first.contains(&t.role);
                }
            }
            // Motors are never lost (sensors may be).
            for m in 0..N_MOTORS {
                assert!(g.types.iter().any(|t| t.role == Role::Motor(m as u8)));
            }
        }
        assert!(saw_new_input, "sensors should explore new world values");
    }

    #[test]
    fn single_sensors_reach_every_row_of_a_2d_eye() {
        // Count single sensors on and off the middle row after many
        // mutations, for a 1-row and a 5-row eye of 24 columns.
        let count = |rows: usize| {
            let mut rng = Rng::new(11);
            let (mut on, mut off) = (0usize, 0usize);
            for _ in 0..40 {
                let mut g = Genome::random(&mut rng, 24);
                for _ in 0..400 {
                    g.mutate_rows(&mut rng, 200, 24, rows);
                }
                for t in &g.types {
                    if let Role::Sensor(i) = t.role {
                        if let Some((p, _)) = input_pixel(i as usize) {
                            assert!(p < 24 * rows, "pixel {p} outside the eye");
                            assert!((0.0..=1.0).contains(&t.x) && (0.0..=1.0).contains(&t.y));
                            if p < 24 {
                                on += 1;
                            } else {
                                off += 1;
                            }
                        }
                    }
                }
            }
            (on, off)
        };
        assert_eq!(count(1).1, 0, "a 1D eye has only the middle row");
        let (on, off) = count(5);
        assert!(
            off > on,
            "most of a 5-row eye is off the middle row: {on} on, {off} off"
        );
    }

    #[test]
    fn input_layout() {
        assert_eq!(n_inputs(24), 3 + 72);
        assert_eq!(input_pixel(0), None);
        assert_eq!(input_pixel(N_BODY), Some((0, 0)));
        assert_eq!(input_pixel(N_BODY + 5), Some((1, 2)));
        assert_eq!(input_name(N_BODY + 5), "pixel 2 blue");
    }

    /// Slots: middle row first (a 1D eye's pixels), then the others.
    #[test]
    fn eye_slots_keep_the_middle_row_first() {
        let e = Eye::new(12, 5);
        assert_eq!(e.mid(), 2);
        for col in 0..12 {
            assert_eq!(e.slot(col, 2), col, "middle row = 1D eye");
        }
        let mut seen = std::collections::HashSet::new();
        for row in 0..5 {
            for col in 0..12 {
                let s = e.slot(col, row);
                assert!(s < e.pixels() && seen.insert(s));
                assert_eq!(e.place(s), (col, row));
            }
        }
        assert_eq!(Eye::new(12, 4).rows, 5, "rows are odd");
        // A sheet with 3 rows on a 5-row eye: rows 1, 2, 3.
        let mut rng = Rng::new(2);
        let mut g = Genome::random(&mut rng, 12);
        let mut t = g.new_sheet(12, &mut rng);
        (t.eye_from, t.eye_to, t.rows) = (0.0, 1.0, 3);
        t.role = Role::Sheet(0);
        let rows: std::collections::BTreeSet<usize> = (0..12)
            .map(|k| e.place(input_pixel(sheet_neuron(&t, k, e).0).unwrap().0).1)
            .collect();
        assert_eq!(rows.into_iter().collect::<Vec<_>>(), vec![1, 2, 3]);
        // On a 1D eye the same sheet is one row of 12.
        let one: Vec<usize> = (0..12)
            .map(|k| {
                input_pixel(sheet_neuron(&t, k, Eye::new(12, 1)).0)
                    .unwrap()
                    .0
            })
            .collect();
        assert_eq!(one.len(), 12);
        assert!(one.iter().all(|&p| p < 12));
    }

    /// A sheet covers its stretch of the eye at any eye width: same gene,
    /// more pixels when the eye is wider.
    #[test]
    fn sheets_cover_the_eye_whatever_its_width() {
        let mut rng = Rng::new(1);
        let mut g = Genome::random(&mut rng, 12);
        let mut t = g.new_sheet(8, &mut rng);
        t.role = Role::Sheet(1);
        t.eye_from = 0.0;
        t.eye_to = 1.0;
        for px in [12usize, 48] {
            let pixels: Vec<usize> = (0..8)
                .map(|k| input_pixel(sheet_neuron(&t, k, Eye::new(px, 1)).0).unwrap())
                .map(|(p, c)| {
                    assert_eq!(c, 1);
                    p
                })
                .collect();
            assert_eq!(pixels[0], px / 16);
            assert_eq!(pixels[7], px * 15 / 16);
            assert!(pixels.windows(2).all(|w| w[0] < w[1]), "{pixels:?}");
        }
        t.count = 48;
        let p48: std::collections::HashSet<usize> = (0..48)
            .map(|k| {
                input_pixel(sheet_neuron(&t, k, Eye::new(48, 1)).0)
                    .unwrap()
                    .0
            })
            .collect();
        assert_eq!(
            p48.len(),
            48,
            "48 columns read every pixel of a 48-pixel eye"
        );
    }
}
