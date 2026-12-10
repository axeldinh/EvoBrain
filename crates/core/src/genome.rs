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

/// Total number of inputs for a retina of `px` pixels.
pub fn n_inputs(px: usize) -> usize {
    N_BODY + px * CHANNELS.len()
}

/// (pixel, channel) for a retina input, `None` for a body input.
pub fn input_pixel(input: usize) -> Option<(usize, usize)> {
    input
        .checked_sub(N_BODY)
        .map(|k| (k / CHANNELS.len(), k % CHANNELS.len()))
}

pub fn input_name(input: usize) -> String {
    match input_pixel(input) {
        None => BODY_INPUTS[input].to_owned(),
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
    Motor(u8),
    Hidden,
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

    // Life history.
    /// Energy level at which the agent splits off a child.
    pub repro_energy: f32,
    /// Fraction of the parent's energy given to the child.
    pub child_share: f32,
    /// Mutation step size; evolves too.
    pub mutation_rate: f32,
}

fn clamp(x: f32, lo: f32, hi: f32) -> f32 {
    x.max(lo).min(hi)
}

/// Where a sensor for `input` sits on the brain sheet: retina sensors in
/// retina order along y, one column per colour; body sensors anywhere.
fn sensor_place(input: usize, px: usize, rng: &mut Rng) -> (f32, f32) {
    match input_pixel(input) {
        Some((p, c)) => (0.03 + 0.06 * c as f32, (p as f32 + 0.5) / px.max(1) as f32),
        None => (0.2, rng.f32()),
    }
}

/// A new world value for a sensor that mutates.
fn retarget(input: usize, px: usize, rng: &mut Rng) -> usize {
    let n = n_inputs(px);
    match input_pixel(input) {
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
            repro_energy: rng.range(140.0, 220.0),
            child_share: rng.range(0.3, 0.6),
            mutation_rate: 0.1,
        };

        let n_sensors = 4 + rng.below(5);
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

    fn new_type(&mut self, role: Role, count: u16, px: usize, rng: &mut Rng) -> NeuronType {
        let id = self.next_id;
        self.next_id += 1;
        // Rough default layout: sensors on the left, motors on the right.
        // Retina sensors are laid out like the retina (top of the sheet =
        // left of the eye), so wiring rules with a short reach give local
        // receptive fields.
        let (x, y, spread) = match role {
            Role::Sensor(i) => {
                let (x, y) = sensor_place(i as usize, px, rng);
                (x, y, 0.01)
            }
            Role::Motor(_) => (rng.range(0.75, 1.0), rng.f32(), rng.range(0.02, 0.15)),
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
        }
    }

    fn random_rule(&self, rng: &mut Rng) -> Option<ConnRule> {
        // Any type can send; sensors never receive (they are driven by the body).
        let targets: Vec<u32> = self
            .types
            .iter()
            .filter(|t| !matches!(t.role, Role::Sensor(_)))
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

    /// Number of sensor neuron types (each reads one world value).
    pub fn sensor_types(&self) -> usize {
        self.types
            .iter()
            .filter(|t| matches!(t.role, Role::Sensor(_)))
            .count()
    }

    /// Return a mutated copy (asexual reproduction).
    pub fn mutated(&self, rng: &mut Rng, max_neurons: usize, px: usize) -> Genome {
        let mut g = self.clone();
        g.mutate(rng, max_neurons, px);
        g
    }

    pub fn mutate(&mut self, rng: &mut Rng, max_neurons: usize, px: usize) {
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
            if !matches!(t.role, Role::Motor(_)) && rng.chance(0.01) {
                t.excitatory = !t.excitatory;
            }
            // A sensor drifts to another world value: usually the
            // neighbouring pixel, sometimes another colour, rarely anywhere.
            if let Role::Sensor(i) = t.role {
                if rng.chance(0.01) {
                    let new = retarget(i as usize, px, rng);
                    let (x, y) = sensor_place(new, px, rng);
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
                let delta: i32 = if rng.chance(0.5) {
                    1 + rng.below(2) as i32
                } else {
                    -1 - rng.below(2) as i32
                };
                let c = self.types[i].count as i32;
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
        let hidden: Vec<usize> = (0..self.types.len())
            .filter(|&i| self.types[i].role == Role::Hidden)
            .collect();
        if !hidden.is_empty() && rng.chance(0.02) {
            let src = hidden[rng.below(hidden.len())];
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

        // --- Senses: a sensor for a random world value appears, or one is
        // lost. Useless ones cost energy, so selection removes them.
        if rng.chance(0.02) && self.total_neurons() < max_neurons {
            let input = rng.below(n_inputs(px)) as u16;
            let t = self.new_type(Role::Sensor(input), 1, px, rng);
            let from = t.id;
            self.types.push(t);
            // Born with one outgoing rule so that it can matter at once.
            if let Some(mut r) = self.random_rule(rng) {
                r.from = from;
                self.rules.push(r);
            }
        }
        let sensors: Vec<usize> = (0..self.types.len())
            .filter(|&i| matches!(self.types[i].role, Role::Sensor(_)))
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
        assert!(g.sensor_types() >= 4);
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
                assert!(!matches!(g.types[to].role, Role::Sensor(_)));
            }
            for t in &g.types {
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
    fn input_layout() {
        assert_eq!(n_inputs(24), 3 + 72);
        assert_eq!(input_pixel(0), None);
        assert_eq!(input_pixel(N_BODY), Some((0, 0)));
        assert_eq!(input_pixel(N_BODY + 5), Some((1, 2)));
        assert_eq!(input_name(N_BODY + 5), "pixel 2 blue");
    }
}
