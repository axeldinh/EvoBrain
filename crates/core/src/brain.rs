//! A sparse spiking brain grown from a genome, which keeps rewiring itself
//! during life.
//!
//! * Neurons: leaky integrate-and-fire, one step per world tick.
//! * Birth wiring: connection rules between neuron types, gated by distance
//!   on a 2D brain sheet, so the initial network is sparse and structured.
//! * Weight learning: spike-timing-dependent plasticity (STDP) writes an
//!   *eligibility trace* on each synapse; the change only becomes real when
//!   dopamine is present (three-factor learning).
//! * Structural plasticity: neurons that are active together and close on
//!   the sheet grow new synapses; weak old synapses are pruned.

use crate::genome::{Genome, Role, N_MOTORS};
use crate::rng::Rng;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Synapse {
    pub post: u16,
    /// Magnitude (>= 0). The sign comes from the presynaptic neuron.
    pub w: f32,
    pub elig: f32,
    /// Ticks since this synapse was created.
    pub age: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Brain {
    /// Index into genome.types for every neuron.
    pub ntype: Vec<u16>,
    pub pos: Vec<(f32, f32)>,
    pub v: Vec<f32>,
    pub refr: Vec<u8>,
    pub spiked: Vec<bool>,
    /// STDP trace (jumps by 1 at a spike, decays with trace_tau).
    pub trace: Vec<f32>,
    /// Smoothed firing rate (spikes per tick), ~10 tick window.
    pub rate: Vec<f32>,
    pub input: Vec<f32>,
    pub out: Vec<Vec<Synapse>>,
    /// (neuron, input it reads) for every sensor neuron.
    pub sensor_neurons: Vec<(u16, u16)>,
    pub motor_neurons: Vec<Vec<u16>>,
    pub dopamine: f32,
    pub spikes_last_tick: u32,
    pub ticks: u32,
    pub synapses_grown: u32,
    pub synapses_pruned: u32,

    // Per-neuron parameters cached from the genome.
    decay: Vec<f32>,
    thr: Vec<f32>,
    refractory: Vec<u8>,
    sign: Vec<f32>,
    noise: Vec<f32>,
    gain: Vec<f32>,
    plast: Vec<f32>,
    is_sensor: Vec<bool>,
}

impl Brain {
    /// Grow a brain from a genome (development).
    pub fn develop(g: &Genome, rng: &mut Rng) -> Brain {
        let mut ntype = Vec::new();
        let mut pos = Vec::new();
        let mut sensor_neurons = Vec::new();
        let mut motor_neurons = vec![Vec::new(); N_MOTORS];
        let mut by_type: Vec<Vec<u16>> = vec![Vec::new(); g.types.len()];

        for (ti, t) in g.types.iter().enumerate() {
            for _ in 0..t.count {
                let id = ntype.len() as u16;
                ntype.push(ti as u16);
                let x = (t.x + rng.normal() * t.spread).clamp(0.0, 1.0);
                let y = (t.y + rng.normal() * t.spread).clamp(0.0, 1.0);
                pos.push((x, y));
                by_type[ti].push(id);
                match t.role {
                    Role::Sensor(s) => sensor_neurons.push((id, s)),
                    Role::Motor(m) => motor_neurons[m as usize].push(id),
                    Role::Hidden => {}
                }
            }
        }
        let n = ntype.len();
        let mut out: Vec<Vec<Synapse>> = vec![Vec::new(); n];

        // Birth wiring from the type-level rules.
        for r in &g.rules {
            let (Some(fi), Some(ti)) = (g.type_index(r.from), g.type_index(r.to)) else {
                continue;
            };
            let two_r2 = 2.0 * r.radius * r.radius;
            for &pre in &by_type[fi] {
                for &post in &by_type[ti] {
                    if pre == post || out[pre as usize].len() >= g.max_out as usize {
                        continue;
                    }
                    let (ax, ay) = pos[pre as usize];
                    let (bx, by) = pos[post as usize];
                    let d2 = (ax - bx).powi(2) + (ay - by).powi(2);
                    let p = r.prob * (-d2 / two_r2.max(1e-6)).exp();
                    if rng.chance(p) && !out[pre as usize].iter().any(|s| s.post == post) {
                        let w = (r.weight * (1.0 + 0.2 * rng.normal())).clamp(0.0, g.w_max);
                        out[pre as usize].push(Synapse {
                            post,
                            w,
                            elig: 0.0,
                            age: 0,
                        });
                    }
                }
            }
        }

        let tp = |i: usize| &g.types[ntype[i] as usize];
        Brain {
            decay: (0..n).map(|i| (-1.0 / tp(i).tau.max(0.5)).exp()).collect(),
            thr: (0..n).map(|i| tp(i).threshold).collect(),
            refractory: (0..n).map(|i| tp(i).refractory).collect(),
            sign: (0..n)
                .map(|i| if tp(i).excitatory { 1.0 } else { -1.0 })
                .collect(),
            noise: (0..n).map(|i| tp(i).noise).collect(),
            gain: (0..n).map(|i| tp(i).gain).collect(),
            plast: (0..n).map(|i| tp(i).plasticity).collect(),
            is_sensor: (0..n)
                .map(|i| matches!(tp(i).role, Role::Sensor(_)))
                .collect(),
            ntype,
            pos,
            v: vec![0.0; n],
            refr: vec![0; n],
            spiked: vec![false; n],
            trace: vec![0.0; n],
            rate: vec![0.0; n],
            input: vec![0.0; n],
            out,
            sensor_neurons,
            motor_neurons,
            dopamine: 0.0,
            spikes_last_tick: 0,
            ticks: 0,
            synapses_grown: 0,
            synapses_pruned: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.ntype.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ntype.is_empty()
    }

    pub fn synapse_count(&self) -> usize {
        self.out.iter().map(|o| o.len()).sum()
    }

    /// One tick. `sensors` = every world value in [0,1] (see
    /// `genome::input_name`); `reward` is added to dopamine.
    /// Returns motor activity in [0,1] per motor channel.
    pub fn step(
        &mut self,
        g: &Genome,
        sensors: &[f32],
        reward: f32,
        dopamine_decay: f32,
        structural_period: u32,
        rng: &mut Rng,
    ) -> [f32; N_MOTORS] {
        let n = self.len();
        self.dopamine = self.dopamine * dopamine_decay + reward;

        // 1. Sensor drive.
        for &(i, s) in &self.sensor_neurons {
            let x = sensors.get(s as usize).copied().unwrap_or(0.0);
            self.input[i as usize] += self.gain[i as usize] * x;
        }

        // 2. Membrane update and spikes.
        let mut spikes = 0u32;
        for i in 0..n {
            if self.refr[i] > 0 {
                self.refr[i] -= 1;
                self.v[i] = 0.0;
                self.spiked[i] = false;
                continue;
            }
            let mut v = self.v[i] * self.decay[i] + self.input[i];
            if self.noise[i] > 0.0 {
                v += self.noise[i] * rng.normal();
            }
            if v >= self.thr[i] {
                self.spiked[i] = true;
                self.v[i] = 0.0;
                self.refr[i] = self.refractory[i];
                spikes += 1;
            } else {
                self.spiked[i] = false;
                self.v[i] = v.max(-self.thr[i]);
            }
        }
        self.spikes_last_tick = spikes;
        for x in self.input.iter_mut() {
            *x = 0.0;
        }

        // 3. Spike delivery + three-factor STDP (uses traces from before this tick).
        let elig_decay = (-1.0 / g.elig_tau.max(1.0)).exp();
        let lr_d = g.learning_rate * self.dopamine;
        let learn = lr_d.abs() > 1e-7;
        for pre in 0..n {
            let pre_spk = self.spiked[pre];
            let pre_trace = self.trace[pre];
            let sign = self.sign[pre];
            for syn in self.out[pre].iter_mut() {
                let post = syn.post as usize;
                syn.elig *= elig_decay;
                if pre_spk {
                    self.input[post] += sign * syn.w;
                    syn.elig -= g.a_minus * self.trace[post];
                }
                if self.spiked[post] {
                    syn.elig += g.a_plus * pre_trace;
                }
                if learn {
                    syn.w = (syn.w + lr_d * self.plast[post] * syn.elig).clamp(0.0, g.w_max);
                }
            }
        }

        // 4. Traces and rates.
        let trace_decay = (-1.0 / g.trace_tau.max(1.0)).exp();
        for i in 0..n {
            let s = if self.spiked[i] { 1.0 } else { 0.0 };
            self.trace[i] = self.trace[i] * trace_decay + s;
            self.rate[i] = self.rate[i] * 0.9 + 0.1 * s;
        }

        // 5. Structural plasticity, now and then.
        self.ticks += 1;
        if structural_period > 0 && self.ticks % structural_period == 0 {
            self.rewire(g, structural_period, rng);
        }

        // 6. Motors: mean smoothed firing of each motor population.
        let mut m = [0.0f32; N_MOTORS];
        for (k, ids) in self.motor_neurons.iter().enumerate() {
            if !ids.is_empty() {
                let sum: f32 = ids.iter().map(|&i| self.rate[i as usize]).sum();
                m[k] = (sum / ids.len() as f32 * 2.0).min(1.0);
            }
        }
        m
    }

    /// Synaptogenesis ("fire together, wire together") and pruning.
    fn rewire(&mut self, g: &Genome, period: u32, rng: &mut Rng) {
        let n = self.len();
        // Pruning of weak synapses that had time to prove themselves.
        for o in self.out.iter_mut() {
            for s in o.iter_mut() {
                s.age += period;
            }
            let before = o.len();
            o.retain(|s| !(s.w < g.prune_below && s.age > 400));
            self.synapses_pruned += (before - o.len()) as u32;
        }
        if n < 2 {
            return;
        }
        // Growth.
        let attempts = (g.growth_rate * n as f32).floor() as usize
            + if rng.chance((g.growth_rate * n as f32).fract()) {
                1
            } else {
                0
            };
        let r2 = g.growth_radius * g.growth_radius;
        for _ in 0..attempts {
            let pre = rng.below(n);
            let post = rng.below(n);
            if pre == post || self.is_sensor[post] || self.out[pre].len() >= g.max_out as usize {
                continue;
            }
            let (ax, ay) = self.pos[pre];
            let (bx, by) = self.pos[post];
            if (ax - bx).powi(2) + (ay - by).powi(2) > r2 {
                continue;
            }
            // Co-activity: rates are spikes/tick, so this is ~1 for two
            // neurons firing every 10 ticks and ~0 for silent ones.
            let co = (self.rate[pre] * self.rate[post] * 100.0).min(1.0);
            if !rng.chance(co) {
                continue;
            }
            let post16 = post as u16;
            if self.out[pre].iter().any(|s| s.post == post16) {
                continue;
            }
            self.out[pre].push(Synapse {
                post: post16,
                w: g.growth_weight.min(g.w_max),
                elig: 0.0,
                age: 0,
            });
            self.synapses_grown += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn develops_and_runs() {
        let mut rng = Rng::new(11);
        let g = Genome::random(&mut rng, 24);
        let mut b = Brain::develop(&g, &mut rng);
        assert_eq!(b.len(), g.total_neurons());
        let sensors = [0.5f32; 75];
        for _ in 0..1000 {
            let m = b.step(&g, &sensors, 0.0, 0.97, 50, &mut rng);
            assert!(m.iter().all(|x| x.is_finite() && *x >= 0.0 && *x <= 1.0));
        }
        assert!(b.v.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn sensor_drives_motor_through_direct_rule() {
        use crate::genome::ConnRule;
        let mut rng = Rng::new(5);
        let mut g = Genome::random(&mut rng, 24);
        g.rules.clear();
        for t in g.types.iter_mut() {
            t.noise = 0.0;
        }
        let s0 = g
            .types
            .iter()
            .find(|t| matches!(t.role, Role::Sensor(_)))
            .unwrap();
        let (s0, input) = match s0.role {
            Role::Sensor(i) => (s0.id, i as usize),
            _ => unreachable!(),
        };
        let m0 = g
            .types
            .iter()
            .find(|t| t.role == Role::Motor(0))
            .unwrap()
            .id;
        g.rules.push(ConnRule {
            from: s0,
            to: m0,
            prob: 1.0,
            weight: 1.5,
            radius: 10.0,
        });
        let mut b = Brain::develop(&g, &mut rng);
        let mut on = [0.0f32; 75];
        on[input] = 1.0;
        let mut m = [0.0; N_MOTORS];
        for _ in 0..200 {
            m = b.step(&g, &on, 0.0, 0.97, 0, &mut rng);
        }
        assert!(m[0] > 0.05, "motor 0 should be driven, got {m:?}");
        assert!(m[1] < 1e-6, "motor 1 has no input, got {m:?}");
    }
}
