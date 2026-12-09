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

/// Sensor channels (inputs from the body).
pub const SENSOR_NAMES: [&str; 9] = [
    "eye L colour A",
    "eye C colour A",
    "eye R colour A",
    "eye L colour B",
    "eye C colour B",
    "eye R colour B",
    "hunger",
    "taste A",
    "taste B",
];
pub const N_SENSORS: usize = SENSOR_NAMES.len();

/// Motor channels (outputs to the body).
pub const MOTOR_NAMES: [&str; 2] = ["left wheel", "right wheel"];
pub const N_MOTORS: usize = MOTOR_NAMES.len();

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Sensor(u8),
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

impl Genome {
    /// A tiny random genome: every sensor and motor type with one neuron,
    /// one small hidden type, and a few random wiring rules.
    pub fn random(rng: &mut Rng) -> Genome {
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

        for s in 0..N_SENSORS {
            let t = g.new_type(Role::Sensor(s as u8), 1, rng);
            g.types.push(t);
        }
        for m in 0..N_MOTORS {
            let t = g.new_type(Role::Motor(m as u8), 1, rng);
            g.types.push(t);
        }
        let hidden_count = 2 + rng.below(4) as u16;
        let t = g.new_type(Role::Hidden, hidden_count, rng);
        g.types.push(t);

        let n_rules = 4 + rng.below(6);
        for _ in 0..n_rules {
            if let Some(r) = g.random_rule(rng) {
                g.rules.push(r);
            }
        }
        g
    }

    fn new_type(&mut self, role: Role, count: u16, rng: &mut Rng) -> NeuronType {
        let id = self.next_id;
        self.next_id += 1;
        // Rough default layout: sensors on the left, motors on the right.
        let x = match role {
            Role::Sensor(_) => rng.range(0.0, 0.25),
            Role::Motor(_) => rng.range(0.75, 1.0),
            Role::Hidden => rng.range(0.25, 0.75),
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
            y: rng.f32(),
            spread: rng.range(0.02, 0.15),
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

    /// Return a mutated copy (asexual reproduction).
    pub fn mutated(&self, rng: &mut Rng, max_neurons: usize) -> Genome {
        let mut g = self.clone();
        g.mutate(rng, max_neurons);
        g
    }

    pub fn mutate(&mut self, rng: &mut Rng, max_neurons: usize) {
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
            if t.role == Role::Hidden && rng.chance(0.01) {
                t.excitatory = !t.excitatory;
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
        if rng.chance(0.005) && total + 2 <= max_neurons {
            let t = self.new_type(Role::Hidden, 2, rng);
            self.types.push(t);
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
        let g = Genome::random(&mut rng);
        assert!(g.total_neurons() <= N_SENSORS + N_MOTORS + 6);
        assert!(g
            .rules
            .iter()
            .all(|r| g.type_index(r.from).is_some() && g.type_index(r.to).is_some()));
    }

    #[test]
    fn mutation_respects_cap_and_rule_integrity() {
        let mut rng = Rng::new(7);
        let mut g = Genome::random(&mut rng);
        for _ in 0..5000 {
            g.mutate(&mut rng, 60);
            assert!(g.total_neurons() <= 60);
            for r in &g.rules {
                assert!(g.type_index(r.from).is_some());
                let to = g.type_index(r.to).unwrap();
                assert!(!matches!(g.types[to].role, Role::Sensor(_)));
            }
            // Sensors and motors are never lost.
            for s in 0..N_SENSORS {
                assert!(g.types.iter().any(|t| t.role == Role::Sensor(s as u8)));
            }
            for m in 0..N_MOTORS {
                assert!(g.types.iter().any(|t| t.role == Role::Motor(m as u8)));
            }
        }
    }
}
