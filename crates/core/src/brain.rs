//! A sparse spiking brain grown from a genome, which keeps rewiring itself
//! during life.
//!
//! * Neurons: leaky integrate-and-fire, one step per world tick.
//! * Birth wiring: connection rules between neuron types, gated by distance
//!   on a 2D brain sheet, so the initial network is sparse and structured.
//! * Weight learning: spike-timing-dependent plasticity (STDP) writes an
//!   *eligibility trace* on each synapse; the change only becomes real when
//!   dopamine is present (three-factor learning).
//! * Evolved rule (`Genome::abcd_rate`): every structural pass, each synapse
//!   also changes by A·pre·post + B·pre + C·post + D on the two neurons'
//!   firing over the pass, with coefficients from the genome.
//! * Structural plasticity: neurons that are active together and close on
//!   the sheet grow new synapses; weak old synapses are pruned.
//!
//! Speed: synapses are updated *lazily*. A synapse is only touched when its
//! pre- or postsynaptic neuron spikes; it then catches up on the ticks it
//! missed in one step. Between two touches its eligibility only decays and
//! dopamine is the same for every synapse, so the weight change over the gap
//! is a closed-form sum read from a running dopamine sum (`Sums`). Every
//! [`FLUSH`] ticks all synapses catch up and the sums restart. The result is
//! the same as updating every synapse every tick ([`Brain::step_reference`],
//! kept for tests and benchmarks). To keep it exact when weights hit 0 or
//! `w_max`, all synapses also catch up whenever dopamine changes sign (rare:
//! after a meal of the other kind), so within a gap a weight only moves one
//! way and clamping once at the end equals clamping every tick.

use crate::genome::{mouth_neuron, sheet_neuron, Eye, Genome, Role, N_MOTORS};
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
    /// Tick (counted from the last flush) up to which `w` and `elig` are
    /// current. See the module docs.
    #[serde(default)]
    pub t: u16,
}

/// All synapses catch up and the running sums restart every `FLUSH` ticks.
pub const FLUSH: usize = 64;

/// Running sums since the last flush, indexed by tick k (k = 0 is the
/// flush): `dop[k]` = sum over ticks i in 1..=k of (learning rate ×
/// dopamine at i) × e^i, `epow[k]` = e^k and `einv[k]` = e^-k, where e is the
/// eligibility decay per tick.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Sums {
    dop: Vec<f64>,
    epow: Vec<f64>,
    einv: Vec<f64>,
}

impl Sums {
    fn len(&self) -> usize {
        self.dop.len()
    }
    fn reset(&mut self) {
        self.dop.clear();
        self.epow.clear();
        self.einv.clear();
        self.dop.push(0.0);
        self.epow.push(1.0);
        self.einv.push(1.0);
    }
    fn push(&mut self, e: f64, lr_d: f64) {
        let k = self.dop.len() - 1;
        let epow = self.epow[k] * e;
        self.epow.push(epow);
        self.einv.push(self.einv[k] / e);
        self.dop.push(self.dop[k] + lr_d * epow);
    }
}

/// Bring a synapse up to date at tick `j` (counted from the last flush),
/// assuming no spike touched it in between.
#[inline]
fn catch_up(syn: &mut Synapse, j: usize, sums: &Sums, plast: f32, w_max: f32) {
    let t = syn.t as usize;
    if j <= t {
        return;
    }
    if syn.elig != 0.0 {
        let elig = syn.elig as f64;
        let einv_t = sums.einv[t];
        let dw = elig * einv_t * (sums.dop[j] - sums.dop[t]) * plast as f64;
        if dw != 0.0 {
            syn.w = (syn.w + dw as f32).clamp(0.0, w_max);
        }
        syn.elig = (elig * einv_t * sums.epow[j]) as f32;
    }
    syn.t = j as u16;
}

/// Tick `j` for a synapse touched by a spike: catch up to the tick before,
/// then do tick `j` exactly as the dense update does (decay, add the STDP
/// change `d`, apply dopamine `lr_d`, clamp). A second touch in the same
/// tick only adds its own change.
#[inline]
#[allow(clippy::too_many_arguments)]
fn touch(
    syn: &mut Synapse,
    j: usize,
    d: f32,
    lr_d: f32,
    e: f32,
    sums: &Sums,
    plast: f32,
    w_max: f32,
) {
    if (syn.t as usize) < j {
        catch_up(syn, j - 1, sums, plast, w_max);
        syn.elig = syn.elig * e + d;
        if lr_d != 0.0 {
            syn.w = (syn.w + lr_d * plast * syn.elig).clamp(0.0, w_max);
        }
        syn.t = j as u16;
    } else {
        syn.elig += d;
        if lr_d != 0.0 {
            syn.w = (syn.w + lr_d * plast * d).clamp(0.0, w_max);
        }
    }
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
    /// (neuron, eye column it bites) for every mouth neuron.
    #[serde(default)]
    pub mouth_neurons: Vec<(u16, u16)>,
    pub dopamine: f32,
    pub spikes_last_tick: u32,
    pub ticks: u32,
    pub synapses_grown: u32,
    pub synapses_pruned: u32,
    /// Synapse updates done during life (lazy catch-ups, flushes, deliveries):
    /// the brain's real work. A dense update would do `synapse_count()` per
    /// tick.
    #[serde(default)]
    pub synapse_updates: u64,

    // Lazy plasticity state (see module docs).
    #[serde(default)]
    sums: Sums,
    /// Incoming synapses of neuron i: `inc[inc_start[i]..inc_start[i + 1]]`,
    /// each (pre, index in `out[pre]`). Rebuilt when the wiring changes;
    /// not saved.
    #[serde(skip)]
    inc: Vec<(u16, u32)>,
    #[serde(skip)]
    inc_start: Vec<u32>,
    #[serde(skip)]
    inc_ok: bool,
    #[serde(skip)]
    fired: Vec<u16>,
    /// Extra threshold from recent spikes (homeostasis, see
    /// `Genome::homeo_plus`).
    #[serde(default)]
    pub theta: Vec<f32>,
    /// Learning drive accumulated during life: from spike timing alone
    /// (`hebb_mix`) and from dopamine. Their ratio says how much of the
    /// learning happens without reward.
    #[serde(default)]
    pub hebb_drive: f32,
    #[serde(default)]
    pub dop_drive: f32,
    /// Sign of dopamine since the last flush (0 = none yet).
    #[serde(default)]
    dop_sign: i8,
    /// Spikes per neuron since the last structural pass (for the evolved
    /// ABCD rule).
    #[serde(default)]
    pub win_spikes: Vec<u16>,
    /// Total |weight change| made by the evolved ABCD rule during life.
    #[serde(default)]
    pub abcd_drive: f32,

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
    /// Grow a brain from a genome (development). `eye` = the retina's size,
    /// which sensor sheets need to find their pixels.
    pub fn develop(g: &Genome, eye: Eye, rng: &mut Rng) -> Brain {
        let mut mouth_neurons = Vec::new();
        let mut ntype = Vec::new();
        let mut pos = Vec::new();
        let mut sensor_neurons = Vec::new();
        let mut motor_neurons = vec![Vec::new(); N_MOTORS];
        let mut by_type: Vec<Vec<u16>> = vec![Vec::new(); g.types.len()];

        for (ti, t) in g.types.iter().enumerate() {
            let n = t.count as usize;
            for k in 0..n {
                let id = ntype.len() as u16;
                ntype.push(ti as u16);
                let place = match t.role {
                    Role::Sheet(_) => {
                        let (input, place) = sheet_neuron(t, k, eye);
                        sensor_neurons.push((id, input as u16));
                        place
                    }
                    Role::Mouth => {
                        let (col, place) = mouth_neuron(t, k, eye);
                        mouth_neurons.push((id, col as u16));
                        place
                    }
                    // Tiled: evenly along y (eye order), over ±2 spreads.
                    Role::Hidden if t.tiled => {
                        let f = (k as f32 + 0.5) / n as f32 - 0.5;
                        (t.x, (t.y + 4.0 * t.spread * f).clamp(0.0, 1.0))
                    }
                    _ => (
                        (t.x + rng.normal() * t.spread).clamp(0.0, 1.0),
                        (t.y + rng.normal() * t.spread).clamp(0.0, 1.0),
                    ),
                };
                pos.push(place);
                by_type[ti].push(id);
                match t.role {
                    Role::Sensor(s) => sensor_neurons.push((id, s)),
                    Role::Motor(m) => motor_neurons[m as usize].push(id),
                    Role::Hidden | Role::Sheet(_) | Role::Mouth => {}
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
                            t: 0,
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
            is_sensor: (0..n).map(|i| tp(i).is_sensor()).collect(),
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
            mouth_neurons,
            dopamine: 0.0,
            spikes_last_tick: 0,
            ticks: 0,
            synapses_grown: 0,
            synapses_pruned: 0,
            synapse_updates: 0,
            sums: Sums::default(),
            inc: Vec::new(),
            inc_start: Vec::new(),
            inc_ok: false,
            fired: Vec::new(),
            theta: vec![0.0; n],
            hebb_drive: 0.0,
            dop_drive: 0.0,
            dop_sign: 0,
            win_spikes: vec![0; n],
            abcd_drive: 0.0,
        }
    }

    pub fn len(&self) -> usize {
        self.ntype.len()
    }

    /// Mouth activity per eye column (`cols` columns): the highest smoothed
    /// firing rate of the mouth neurons on that column, in [0,1].
    pub fn mouth(&self, cols: usize, out: &mut Vec<f32>) {
        out.clear();
        out.resize(cols, 0.0);
        for &(i, c) in &self.mouth_neurons {
            if let Some(m) = out.get_mut(c as usize) {
                *m = m.max(self.rate[i as usize]);
            }
        }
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
        self.begin_tick(g, sensors, reward, dopamine_decay, rng);
        self.learn_lazy(g);
        self.end_tick(g, structural_period, rng)
    }

    /// The same tick with the plain algorithm: every synapse updated every
    /// tick. Slow; kept to check and benchmark [`Brain::step`]. Do not mix
    /// the two on one brain.
    #[doc(hidden)]
    pub fn step_reference(
        &mut self,
        g: &Genome,
        sensors: &[f32],
        reward: f32,
        dopamine_decay: f32,
        structural_period: u32,
        rng: &mut Rng,
    ) -> [f32; N_MOTORS] {
        self.begin_tick(g, sensors, reward, dopamine_decay, rng);
        self.learn_dense(g);
        self.end_tick(g, structural_period, rng)
    }

    /// Bring every synapse up to date and restart the running sums. Call
    /// before reading `w` or `elig` if they must be exact (they are at most
    /// [`FLUSH`] ticks behind otherwise).
    pub fn settle(&mut self, g: &Genome) {
        self.settle_to(g.w_max);
    }

    fn settle_to(&mut self, w_max: f32) {
        let j = self.sums.len().saturating_sub(1);
        if j > 0 {
            for o in self.out.iter_mut() {
                for syn in o.iter_mut() {
                    catch_up(syn, j, &self.sums, self.plast[syn.post as usize], w_max);
                    syn.t = 0;
                }
            }
            self.synapse_updates += self.synapse_count() as u64;
        }
        self.sums.reset();
        self.dop_sign = 0;
    }

    /// Dopamine, sensor drive, membrane update and spikes.
    fn begin_tick(
        &mut self,
        g: &Genome,
        sensors: &[f32],
        reward: f32,
        dopamine_decay: f32,
        rng: &mut Rng,
    ) {
        let n = self.len();
        self.dopamine = self.dopamine * dopamine_decay + reward;
        // Learning drive this tick, for the stats.
        self.hebb_drive += (g.learning_rate * g.hebb_mix).abs();
        self.dop_drive += (g.learning_rate * self.dopamine).abs();
        let homeo = g.homeo_plus > 0.0;
        if self.theta.len() != n {
            self.theta.resize(n, 0.0);
        }
        let theta_decay = (-1.0 / g.homeo_tau.max(1.0)).exp();

        // 1. Sensor drive.
        for &(i, s) in &self.sensor_neurons {
            let x = sensors.get(s as usize).copied().unwrap_or(0.0);
            self.input[i as usize] += self.gain[i as usize] * x;
        }

        // 2. Membrane update and spikes (one pass over parallel arrays).
        self.fired.clear();
        let homeo_plus = g.homeo_plus;
        let cells = self
            .v
            .iter_mut()
            .zip(self.refr.iter_mut())
            .zip(self.spiked.iter_mut())
            .zip(self.theta.iter_mut())
            .zip(self.input.iter_mut())
            .zip(self.decay.iter())
            .zip(self.noise.iter())
            .zip(self.thr.iter())
            .zip(self.refractory.iter());
        for (
            i,
            ((((((((v, refr), spiked), theta), input), &decay), &noise), &thr0), &refractory),
        ) in cells.enumerate()
        {
            let inp = std::mem::take(input);
            if *refr > 0 {
                *refr -= 1;
                *v = 0.0;
                *spiked = false;
                continue;
            }
            let mut nv = *v * decay + inp;
            if noise > 0.0 {
                nv += noise * rng.normal_fast();
            }
            let thr = thr0 + *theta;
            if homeo {
                *theta *= theta_decay;
            }
            if nv >= thr {
                *spiked = true;
                *v = 0.0;
                *refr = refractory;
                self.fired.push(i as u16);
                if homeo {
                    *theta += homeo_plus;
                }
            } else {
                *spiked = false;
                *v = nv.max(-thr);
            }
        }
        self.spikes_last_tick = self.fired.len() as u32;
    }

    /// Step 3, spike delivery and three-factor STDP, on every synapse
    /// every tick (uses traces from before this tick).
    fn learn_dense(&mut self, g: &Genome) {
        let n = self.len();
        let elig_decay = (-1.0 / g.elig_tau.max(1.0)).exp();
        let lr_d = g.learning_rate * (g.hebb_mix + self.dopamine);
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
        self.synapse_updates += self.synapse_count() as u64;
    }

    /// Step 3 as in [`Brain::learn_dense`], but only synapses of neurons
    /// that spiked are touched; they catch up on the ticks they missed.
    fn learn_lazy(&mut self, g: &Genome) {
        if self.sums.len() == 0 {
            self.settle_to(g.w_max);
        }
        if !self.inc_ok {
            self.rebuild_incoming();
        }
        let lr_d = g.learning_rate * (g.hebb_mix + self.dopamine);
        let lr_d = if lr_d.abs() > 1e-7 { lr_d } else { 0.0 };
        // Dopamine changed sign: everybody catches up first (see module docs).
        let sign = if lr_d > 0.0 {
            1
        } else if lr_d < 0.0 {
            -1
        } else {
            0
        };
        if sign != 0 {
            if self.dop_sign != 0 && self.dop_sign != sign {
                self.settle_to(g.w_max);
            }
            self.dop_sign = sign;
        }
        // This tick's entry in the running sums.
        let e = (-1.0 / g.elig_tau.max(1.0) as f64).exp();
        let j = self.sums.len();
        self.sums.push(e, lr_d as f64);
        let e = e as f32;
        let sums = &self.sums;
        let w_max = g.w_max;
        let mut touched = 0u64;

        // Presynaptic spikes: deliver (with the weight from before this
        // tick, as the dense update does), then depress.
        for &pre in &self.fired {
            let pre = pre as usize;
            let sign = self.sign[pre];
            for syn in self.out[pre].iter_mut() {
                let post = syn.post as usize;
                let plast = self.plast[post];
                catch_up(syn, j - 1, sums, plast, w_max);
                self.input[post] += sign * syn.w;
                let d = -g.a_minus * self.trace[post];
                touch(syn, j, d, lr_d, e, sums, plast, w_max);
            }
            touched += self.out[pre].len() as u64;
        }
        // Postsynaptic spikes: potentiate incoming synapses.
        for &post in &self.fired {
            let post = post as usize;
            let plast = self.plast[post];
            let range = self.inc_start[post] as usize..self.inc_start[post + 1] as usize;
            touched += range.len() as u64;
            for &(pre, k) in &self.inc[range] {
                let pre = pre as usize;
                let syn = &mut self.out[pre][k as usize];
                let d = g.a_plus * self.trace[pre];
                touch(syn, j, d, lr_d, e, sums, plast, w_max);
            }
        }
        self.synapse_updates += touched;
        if j >= FLUSH {
            self.settle_to(w_max);
        }
    }

    /// Scale each neuron's excitatory input weights to sum to `in_norm`
    /// (on settled weights).
    fn normalise_inputs(&mut self, g: &Genome) {
        let n = self.len();
        let mut total = vec![0.0f32; n];
        for (pre, o) in self.out.iter().enumerate() {
            if self.sign[pre] > 0.0 {
                for syn in o {
                    total[syn.post as usize] += syn.w;
                }
            }
        }
        for (pre, o) in self.out.iter_mut().enumerate() {
            if self.sign[pre] > 0.0 {
                for syn in o.iter_mut() {
                    let t = total[syn.post as usize];
                    if t > 1e-6 {
                        syn.w = (syn.w * g.in_norm / t).min(g.w_max);
                    }
                }
            }
        }
        self.synapse_updates += 2 * self.synapse_count() as u64;
    }

    fn rebuild_incoming(&mut self) {
        let n = self.len();
        self.inc_start.clear();
        self.inc_start.resize(n + 1, 0);
        for o in &self.out {
            for syn in o {
                self.inc_start[syn.post as usize + 1] += 1;
            }
        }
        for i in 0..n {
            self.inc_start[i + 1] += self.inc_start[i];
        }
        self.inc.clear();
        self.inc.resize(self.inc_start[n] as usize, (0, 0));
        let mut fill = self.inc_start.clone();
        for (pre, o) in self.out.iter().enumerate() {
            for (k, syn) in o.iter().enumerate() {
                let p = syn.post as usize;
                self.inc[fill[p] as usize] = (pre as u16, k as u32);
                fill[p] += 1;
            }
        }
        self.inc_ok = true;
    }

    /// Traces, rates, structural plasticity and motors.
    fn end_tick(&mut self, g: &Genome, structural_period: u32, rng: &mut Rng) -> [f32; N_MOTORS] {
        let n = self.len();
        // 4. Traces and rates.
        let trace_decay = (-1.0 / g.trace_tau.max(1.0)).exp();
        if self.win_spikes.len() != n {
            self.win_spikes.resize(n, 0);
        }
        for i in 0..n {
            if self.spiked[i] {
                self.win_spikes[i] = self.win_spikes[i].saturating_add(1);
            }
            let s = if self.spiked[i] { 1.0 } else { 0.0 };
            self.trace[i] = self.trace[i] * trace_decay + s;
            self.rate[i] = self.rate[i] * 0.9 + 0.1 * s;
        }

        // 5. Structural plasticity, now and then (on settled weights).
        self.ticks += 1;
        if structural_period > 0 && self.ticks % structural_period == 0 {
            if self.sums.len() > 0 {
                self.settle_to(g.w_max);
            }
            self.rewire(g, structural_period, rng);
            if g.abcd_rate > 0.0 {
                self.apply_abcd(g, structural_period);
            }
            self.win_spikes.iter_mut().for_each(|c| *c = 0);
            if g.in_norm > 0.0 {
                self.normalise_inputs(g);
            }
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

    /// The evolved ABCD rule on settled weights: Δw = abcd_rate × plasticity
    /// × (A·pre·post + B·pre + C·post + D), with pre/post the firing over
    /// the last `period` ticks scaled so 1 = a spike every 10 ticks.
    fn apply_abcd(&mut self, g: &Genome, period: u32) {
        let scale = 10.0 / period.max(1) as f32;
        let act: Vec<f32> = self
            .win_spikes
            .iter()
            .map(|&c| (c as f32 * scale).min(3.0))
            .collect();
        let [a, b, c, d] = g.abcd;
        let mut drive = 0.0f32;
        for (pre, o) in self.out.iter_mut().enumerate() {
            let x = act[pre];
            for syn in o.iter_mut() {
                let post = syn.post as usize;
                let y = act[post];
                let dw = g.abcd_rate * self.plast[post] * (a * x * y + b * x + c * y + d);
                let w = (syn.w + dw).clamp(0.0, g.w_max);
                drive += (w - syn.w).abs();
                syn.w = w;
            }
        }
        self.abcd_drive += drive;
        self.synapse_updates += self.synapse_count() as u64;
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
            let pruned = before - o.len();
            if pruned > 0 {
                self.synapses_pruned += pruned as u32;
                self.inc_ok = false;
            }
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
                t: 0,
            });
            self.synapses_grown += 1;
            self.inc_ok = false;
        }
    }
}

/// A big brain for benchmarks and tests: a 16×16 sensor patch, `hidden`
/// hidden neurons (80% excitatory) with local wiring, and two motor
/// populations. About 50 synapses per neuron.
#[doc(hidden)]
pub fn benchmark_genome(rng: &mut Rng, hidden: u16) -> Genome {
    use crate::genome::{ConnRule, NeuronType, N_BODY};
    let mut g = Genome::random(rng, 12);
    g.types.clear();
    g.rules.clear();
    g.max_out = 64;
    g.learning_rate = 0.005;
    g.w_max = 1.0;
    g.growth_weight = 0.05;
    g.elig_tau = 200.0;
    g.growth_rate = 0.05;
    g.abcd_rate = 0.0;
    let ty = |id: u32, role: Role, count: u16, x: f32, spread: f32, exc: bool| NeuronType {
        id,
        role,
        count,
        excitatory: exc,
        threshold: 1.0,
        tau: 10.0,
        refractory: 2,
        x,
        y: 0.5,
        spread,
        gain: 0.2,
        noise: if matches!(role, Role::Sensor(_)) {
            0.3
        } else {
            0.06
        },
        plasticity: 1.0,
        eye_from: 0.0,
        eye_to: 0.0,
        rows: 1,
        tiled: false,
    };
    let exc = (hidden as f32 * 0.8) as u16;
    g.types
        .push(ty(0, Role::Sensor(N_BODY as u16), 256, 0.1, 0.08, true));
    g.types.push(ty(1, Role::Hidden, exc, 0.5, 0.2, true));
    g.types
        .push(ty(2, Role::Hidden, hidden - exc, 0.5, 0.2, false));
    g.types.push(ty(3, Role::Motor(0), 20, 0.9, 0.05, true));
    g.types.push(ty(4, Role::Motor(1), 20, 0.9, 0.05, true));
    g.next_id = 5;
    let rule = |from, to, prob, weight, radius| ConnRule {
        from,
        to,
        prob,
        weight,
        radius,
    };
    g.rules.push(rule(0, 1, 0.3, 0.3, 0.15));
    g.rules.push(rule(1, 1, 0.5, 0.03, 0.06));
    g.rules.push(rule(1, 2, 0.5, 0.1, 0.06));
    g.rules.push(rule(2, 1, 0.5, 0.6, 0.06));
    g.rules.push(rule(1, 3, 0.2, 0.3, 0.5));
    g.rules.push(rule(1, 4, 0.2, 0.3, 0.5));
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn develops_and_runs() {
        let mut rng = Rng::new(11);
        let g = Genome::random(&mut rng, 24);
        let mut b = Brain::develop(&g, Eye::new(24, 1), &mut rng);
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
        g.homeo_plus = 0.0;
        g.in_norm = 0.0;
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
        let mut b = Brain::develop(&g, Eye::new(24, 1), &mut rng);
        let mut on = [0.0f32; 75];
        on[input] = 1.0;
        let mut m = [0.0; N_MOTORS];
        for _ in 0..200 {
            m = b.step(&g, &on, 0.0, 0.97, 0, &mut rng);
        }
        assert!(m[0] > 0.05, "motor 0 should be driven, got {m:?}");
        assert!(m[1] < 1e-6, "motor 1 has no input, got {m:?}");
    }

    /// The lazy update gives the same weights and spikes as updating every
    /// synapse every tick.
    #[test]
    fn lazy_matches_dense() {
        let mut rng = Rng::new(3);
        let g = benchmark_genome(&mut rng, 400);
        let mut a = Brain::develop(&g, Eye::new(24, 1), &mut rng);
        let mut b = a.clone();
        let (mut ra, mut rb) = (Rng::new(9), Rng::new(9));
        let sensors = vec![0.6f32; 40];
        let mut same_spikes = 0;
        let ticks = 600;
        for t in 0..ticks {
            let reward = match t % 97 {
                0 => 1.0,
                50 => -1.0,
                _ => 0.0,
            };
            a.step(&g, &sensors, reward, 0.97, 150, &mut ra);
            b.step_reference(&g, &sensors, reward, 0.97, 150, &mut rb);
            if a.spiked == b.spiked {
                same_spikes += 1;
            }
        }
        assert!(
            same_spikes >= ticks * 9 / 10,
            "spikes diverged: {same_spikes}/{ticks}"
        );
        a.settle(&g);
        let (mut max_dw, mut sum_w) = (0.0f32, 0.0f32);
        for (oa, ob) in a.out.iter().zip(&b.out) {
            assert_eq!(oa.len(), ob.len());
            for (sa, sb) in oa.iter().zip(ob) {
                max_dw = max_dw.max((sa.w - sb.w).abs());
                sum_w += sb.w;
            }
        }
        assert!(sum_w > 0.0);
        assert!(max_dw < 1e-3, "weights differ by {max_dw}");
        assert!(a.synapse_updates < b.synapse_updates / 3);
    }

    /// The evolved rule: a Hebbian A strengthens synapses between neurons
    /// that fire together, a negative D weakens everything.
    #[test]
    fn abcd_rule_follows_its_coefficients() {
        let run = |abcd: [f32; 4]| -> (f32, f32) {
            let mut rng = Rng::new(3);
            let mut g = benchmark_genome(&mut rng, 40);
            g.learning_rate = 0.0;
            g.growth_rate = 0.0;
            g.prune_below = 0.0;
            g.abcd_rate = 0.02;
            g.abcd = abcd;
            let mut b = Brain::develop(&g, Eye::new(12, 1), &mut rng);
            b.settle(&g);
            let before: f32 = b.out.iter().flatten().map(|s| s.w).sum();
            let sensors = vec![0.8f32; crate::genome::n_inputs(12)];
            for _ in 0..500 {
                b.step(&g, &sensors, 0.0, 0.9, 50, &mut rng);
            }
            b.settle(&g);
            let after: f32 = b.out.iter().flatten().map(|s| s.w).sum();
            (after - before, b.abcd_drive)
        };
        let (hebb, drive) = run([1.0, 0.0, 0.0, 0.0]);
        assert!(
            hebb > 0.0 && drive > 0.0,
            "Hebbian A should strengthen: {hebb}"
        );
        let (decay, _) = run([0.0, 0.0, 0.0, -0.5]);
        assert!(decay < 0.0, "negative D should weaken: {decay}");
        let (off, drive_off) = run([0.0; 4]);
        assert!(off.abs() < 1e-3 && drive_off == 0.0, "all-zero rule: {off}");
    }

    /// Without dopamine, weights only change when hebb_mix > 0.
    #[test]
    fn hebbian_learning_needs_no_dopamine() {
        let mut changed = Vec::new();
        for hebb in [0.0, 0.2] {
            let mut rng = Rng::new(3);
            let mut g = benchmark_genome(&mut rng, 200);
            g.hebb_mix = hebb;
            g.in_norm = 0.0;
            g.homeo_plus = 0.0;
            let mut b = Brain::develop(&g, Eye::new(24, 1), &mut rng);
            let before: Vec<f32> = b.out.iter().flatten().map(|s| s.w).collect();
            let sensors = vec![0.8f32; 40];
            for _ in 0..300 {
                b.step(&g, &sensors, 0.0, 0.97, 0, &mut rng);
            }
            b.settle(&g);
            let diff: f32 = b
                .out
                .iter()
                .flatten()
                .zip(&before)
                .map(|(s, w)| (s.w - w).abs())
                .sum();
            changed.push(diff);
        }
        assert!(changed[0] < 1e-6, "no dopamine, no hebb: {changed:?}");
        assert!(
            changed[1] > 1e-2,
            "hebb_mix should change weights: {changed:?}"
        );
    }

    /// Self-adjusting thresholds calm a neuron that is driven hard.
    #[test]
    fn homeostasis_lowers_busy_firing() {
        let mut rates = Vec::new();
        for homeo in [0.0, 0.2] {
            let mut rng = Rng::new(5);
            let mut g = Genome::random(&mut rng, 24);
            g.rules.clear();
            g.homeo_plus = homeo;
            g.homeo_tau = 500.0;
            for t in g.types.iter_mut() {
                t.noise = 0.0;
                t.gain = 1.0;
                t.refractory = 1;
            }
            let mut b = Brain::develop(&g, Eye::new(24, 1), &mut rng);
            let sensors = vec![1.0f32; 75];
            let mut spikes = 0;
            for t in 0..2000 {
                b.step(&g, &sensors, 0.0, 0.97, 0, &mut rng);
                if t >= 1000 {
                    spikes += b.spikes_last_tick;
                }
            }
            rates.push(spikes);
        }
        assert!(
            rates[1] * 2 < rates[0],
            "homeostasis should halve busy firing: {rates:?}"
        );
    }
}
