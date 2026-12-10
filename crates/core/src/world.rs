//! The 2D world: drifting food of two colours, bodies, energy, death and
//! reproduction. There is no fitness function anywhere: an agent copies
//! itself when it has gathered enough energy, and dies when it runs out.

use crate::brain::Brain;
use crate::config::Config;
use crate::genome::{Genome, N_SENSORS};
use crate::rng::Rng;
use crate::stats::{Stats, Window};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Food {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    /// Colour: 0 = A, 1 = B.
    pub kind: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Agent {
    pub id: u64,
    pub parent: u64,
    /// Id of the randomly seeded ancestor this agent descends from.
    #[serde(default)]
    pub founder: u64,
    pub generation: u32,
    pub born_tick: u64,
    pub x: f32,
    pub y: f32,
    pub heading: f32,
    pub speed: f32,
    pub energy: f32,
    pub age: u32,
    pub genome: Genome,
    pub brain: Brain,
    pub rng: Rng,
    /// Taste pulses for colour A and B (decay after eating).
    pub taste: [f32; 2],
    /// Reward to deliver to dopamine on the next tick.
    pub pending_reward: f32,
    pub ate_good: u32,
    pub ate_bad: u32,
    pub children: u32,
    pub last_sensors: [f32; N_SENSORS],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct World {
    pub cfg: Config,
    pub tick: u64,
    pub rng: Rng,
    pub agents: Vec<Agent>,
    pub food: Vec<Food>,
    /// Which colour is currently edible.
    pub good_kind: u8,
    pub next_id: u64,
    #[serde(default)]
    pub regrow_budget: f32,
    pub stats: Stats,
}

/// Uniform grid over food positions, rebuilt each tick.
struct FoodGrid {
    cell: f32,
    cols: usize,
    rows: usize,
    cells: Vec<Vec<u32>>,
}

impl FoodGrid {
    fn build(food: &[Food], w: f32, h: f32, cell: f32) -> FoodGrid {
        let cols = ((w / cell).ceil() as usize).max(1);
        let rows = ((h / cell).ceil() as usize).max(1);
        let mut cells = vec![Vec::new(); cols * rows];
        for (i, f) in food.iter().enumerate() {
            let c = ((f.x / cell) as usize).min(cols - 1);
            let r = ((f.y / cell) as usize).min(rows - 1);
            cells[r * cols + c].push(i as u32);
        }
        FoodGrid {
            cell,
            cols,
            rows,
            cells,
        }
    }

    /// Visit food indices in the cells around (x, y) within `radius`
    /// (toroidal wrap-around).
    fn around(&self, x: f32, y: f32, radius: f32, mut f: impl FnMut(u32)) {
        let reach = (radius / self.cell).ceil() as i64;
        let cx = (x / self.cell) as i64;
        let cy = (y / self.cell) as i64;
        let span_x = (2 * reach + 1).min(self.cols as i64);
        let span_y = (2 * reach + 1).min(self.rows as i64);
        for dy in 0..span_y {
            for dx in 0..span_x {
                let c = (cx - reach + dx).rem_euclid(self.cols as i64) as usize;
                let r = (cy - reach + dy).rem_euclid(self.rows as i64) as usize;
                for &i in &self.cells[r * self.cols + c] {
                    f(i);
                }
            }
        }
    }
}

/// Shortest signed difference on a torus.
#[inline]
fn wrap_delta(d: f32, size: f32) -> f32 {
    if d > size * 0.5 {
        d - size
    } else if d < -size * 0.5 {
        d + size
    } else {
        d
    }
}

#[inline]
fn angle_diff(a: f32) -> f32 {
    let mut a = a % TAU;
    if a > PI {
        a -= TAU;
    } else if a < -PI {
        a += TAU;
    }
    a
}

impl World {
    /// A world with nothing in it (cheap placeholder).
    pub fn empty() -> World {
        World {
            cfg: Config::default(),
            tick: 0,
            rng: Rng::new(0),
            agents: Vec::new(),
            food: Vec::new(),
            good_kind: 0,
            next_id: 1,
            regrow_budget: 0.0,
            stats: Stats::default(),
        }
    }

    pub fn new(cfg: Config, seed: u64) -> World {
        let mut rng = Rng::new(seed);
        let food = (0..cfg.food_count)
            .map(|_| Self::random_food(&cfg, &mut rng))
            .collect();
        let mut w = World {
            cfg,
            tick: 0,
            rng,
            agents: Vec::new(),
            food,
            good_kind: 0,
            next_id: 1,
            regrow_budget: 0.0,
            stats: Stats::default(),
        };
        for _ in 0..w.cfg.initial_population {
            w.spawn_random();
        }
        w
    }

    fn random_food(cfg: &Config, rng: &mut Rng) -> Food {
        let a = rng.range(0.0, TAU);
        let s = cfg.food_speed * rng.range(0.5, 1.5);
        Food {
            x: rng.range(0.0, cfg.width),
            y: rng.range(0.0, cfg.height),
            vx: a.cos() * s,
            vy: a.sin() * s,
            kind: if rng.chance(0.5) { 1 } else { 0 },
        }
    }

    fn spawn_random(&mut self) {
        let mut arng = self.rng.fork();
        let genome = Genome::random(&mut arng);
        let x = self.rng.range(0.0, self.cfg.width);
        let y = self.rng.range(0.0, self.cfg.height);
        let energy = self.cfg.start_energy;
        self.add_agent(genome, arng, x, y, energy, 0, 0, None);
        self.stats.reseeds += 1;
    }

    #[allow(clippy::too_many_arguments)]
    fn add_agent(
        &mut self,
        genome: Genome,
        mut rng: Rng,
        x: f32,
        y: f32,
        energy: f32,
        parent: u64,
        generation: u32,
        founder: Option<u64>,
    ) {
        let brain = Brain::develop(&genome, &mut rng);
        let heading = rng.range(0.0, TAU);
        let id = self.next_id;
        self.next_id += 1;
        self.agents.push(Agent {
            id,
            parent,
            founder: founder.unwrap_or(id),
            generation,
            born_tick: self.tick,
            x,
            y,
            heading,
            speed: 0.0,
            energy,
            age: 0,
            genome,
            brain,
            rng,
            taste: [0.0; 2],
            pending_reward: 0.0,
            ate_good: 0,
            ate_bad: 0,
            children: 0,
            last_sensors: [0.0; N_SENSORS],
        });
    }

    /// Advance the world by one tick.
    pub fn step(&mut self) {
        let cfg = self.cfg.clone();
        self.tick += 1;

        // 1. Environment: food drifts, edible colour may flip.
        for f in self.food.iter_mut() {
            f.x = (f.x + f.vx).rem_euclid(cfg.width);
            f.y = (f.y + f.vy).rem_euclid(cfg.height);
        }
        if cfg.food_speed > 0.0 && self.tick % 97 == 0 {
            for f in self.food.iter_mut() {
                if self.rng.chance(0.1) {
                    let a = self.rng.range(0.0, TAU);
                    let s = cfg.food_speed * self.rng.range(0.5, 1.5);
                    f.vx = a.cos() * s;
                    f.vy = a.sin() * s;
                }
            }
        }
        if cfg.flip_period > 0 && self.tick % cfg.flip_period == 0 {
            self.good_kind ^= 1;
            self.stats.flips += 1;
            self.stats.last_flip_tick = self.tick;
        }

        // 2. Sense, think, move (in parallel; each agent owns its RNG).
        let grid = FoodGrid::build(
            &self.food,
            cfg.width,
            cfg.height,
            cfg.eye_range.max(cfg.eat_radius),
        );
        let food = &self.food;
        let think = |a: &mut Agent| {
            let sensors = sense(a, food, &grid, &cfg);
            a.last_sensors = sensors;
            let reward = a.pending_reward;
            a.pending_reward = 0.0;
            let m = a.brain.step(
                &a.genome,
                &sensors,
                reward,
                cfg.dopamine_decay,
                cfg.structural_period,
                &mut a.rng,
            );
            let (l, r) = (m[0], m[1]);
            a.speed = cfg.max_speed * 0.5 * (l + r);
            a.heading = (a.heading + cfg.turn_rate * (r - l)).rem_euclid(TAU);
            a.x = (a.x + a.heading.cos() * a.speed).rem_euclid(cfg.width);
            a.y = (a.y + a.heading.sin() * a.speed).rem_euclid(cfg.height);
            let n = a.brain.len() as f32;
            let syn = a.brain.synapse_count() as f32;
            a.energy -= cfg.base_cost
                + cfg.neuron_cost * n
                + cfg.synapse_cost * syn
                + cfg.spike_cost * a.brain.spikes_last_tick as f32
                + cfg.move_cost * a.speed;
            a.age += 1;
            a.taste[0] *= 0.9;
            a.taste[1] *= 0.9;
        };
        #[cfg(feature = "parallel")]
        {
            use rayon::prelude::*;
            self.agents.par_iter_mut().for_each(think);
        }
        #[cfg(not(feature = "parallel"))]
        {
            self.agents.iter_mut().for_each(think);
        }

        // 3. Eating (sequential, deterministic order).
        let grid = FoodGrid::build(
            &self.food,
            cfg.width,
            cfg.height,
            cfg.eye_range.max(cfg.eat_radius),
        );
        let mut eaten = vec![false; self.food.len()];
        let r2 = cfg.eat_radius * cfg.eat_radius;
        for a in self.agents.iter_mut() {
            let mut hit: Option<u32> = None;
            grid.around(a.x, a.y, cfg.eat_radius, |i| {
                if hit.is_some() || eaten[i as usize] {
                    return;
                }
                let f = &self.food[i as usize];
                let dx = wrap_delta(f.x - a.x, cfg.width);
                let dy = wrap_delta(f.y - a.y, cfg.height);
                if dx * dx + dy * dy <= r2 {
                    hit = Some(i);
                }
            });
            if let Some(i) = hit {
                eaten[i as usize] = true;
                let kind = self.food[i as usize].kind;
                let good = kind == self.good_kind;
                self.stats.record_meal(
                    good,
                    a.ate_good + a.ate_bad,
                    self.tick - self.stats.last_flip_tick,
                    cfg.flip_period,
                );
                a.taste[kind as usize] = 1.0;
                if good {
                    a.energy = (a.energy + cfg.food_energy).min(cfg.max_energy);
                    a.pending_reward += 1.0; // hand-wired dopamine: "that was good"
                    a.ate_good += 1;
                    self.stats.window.ate_good += 1;
                } else {
                    a.energy += cfg.poison_energy;
                    a.pending_reward -= 1.0; // "that was bad"
                    a.ate_bad += 1;
                    self.stats.window.ate_bad += 1;
                }
            }
        }
        if eaten.iter().any(|e| *e) {
            let mut i = 0;
            self.food.retain(|_| {
                let keep = !eaten[i];
                i += 1;
                keep
            });
        }
        // Regrowth at a limited rate: the world's carrying capacity.
        self.regrow_budget += cfg.food_regrowth;
        // Each colour regrows towards its own cap, so uneaten poison never
        // blocks edible food from growing back.
        while self.regrow_budget >= 1.0 {
            self.regrow_budget -= 1.0;
            let f = Self::random_food(&cfg, &mut self.rng);
            let same = self.food.iter().filter(|g| g.kind == f.kind).count();
            if same < cfg.food_count / 2 {
                self.food.push(f);
            }
        }

        // 4. Death.
        let stats = &mut self.stats;
        self.agents.retain(|a| {
            let dead = a.energy <= 0.0 || a.age >= cfg.max_age;
            if dead {
                stats.window.deaths += 1;
                stats.window.lifespan_sum += a.age as u64;
                if a.children > 0 {
                    stats.window.deaths_with_children += 1;
                }
                stats.window.children_sum += a.children as u64;
                stats.grown_dead += a.brain.synapses_grown as u64;
                stats.pruned_dead += a.brain.synapses_pruned as u64;
                if a.age >= cfg.max_age {
                    stats.window.old_age_deaths += 1;
                }
            }
            !dead
        });

        // 5. Reproduction (asexual, mutated copy).
        let mut births = Vec::new();
        let mut pop = self.agents.len();
        for a in self.agents.iter_mut() {
            let threshold = a
                .genome
                .repro_energy
                .clamp(cfg.min_repro_energy, cfg.max_energy);
            if a.energy >= threshold && pop < cfg.max_population {
                let share = a.genome.child_share.clamp(0.1, 0.9);
                let child_energy = a.energy * share;
                a.energy -= child_energy;
                a.children += 1;
                let mut crng = a.rng.fork();
                let genome = a.genome.mutated(&mut crng, cfg.max_neurons);
                let ang = crng.range(0.0, TAU);
                let x = (a.x + ang.cos() * 8.0).rem_euclid(cfg.width);
                let y = (a.y + ang.sin() * 8.0).rem_euclid(cfg.height);
                births.push((
                    genome,
                    crng,
                    x,
                    y,
                    child_energy,
                    a.id,
                    a.generation + 1,
                    a.founder,
                ));
                pop += 1;
            }
        }
        for (g, r, x, y, e, p, gen, founder) in births {
            self.add_agent(g, r, x, y, e, p, gen, Some(founder));
            self.stats.window.births += 1;
        }

        // 6. Safety net against extinction.
        while self.agents.len() < cfg.min_population {
            self.spawn_random();
        }
    }

    /// Summary of the current population plus counters since the last call.
    pub fn snapshot(&mut self) -> Window {
        self.stats.take_window(
            self.tick,
            self.good_kind,
            &self.agents,
            &self.food,
            &self.cfg,
        )
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("world serializes")
    }

    pub fn from_json(s: &str) -> Result<World, serde_json::Error> {
        serde_json::from_str(s)
    }
}

/// Body sensors: three eye sectors x two colours, hunger, two taste pulses.
fn sense(a: &Agent, food: &[Food], grid: &FoodGrid, cfg: &Config) -> [f32; N_SENSORS] {
    let mut s = [0.0f32; N_SENSORS];
    let range = cfg.eye_range;
    let r2 = range * range;
    let third = cfg.eye_half_fov / 3.0;
    grid.around(a.x, a.y, range, |i| {
        let f = &food[i as usize];
        let dx = wrap_delta(f.x - a.x, cfg.width);
        let dy = wrap_delta(f.y - a.y, cfg.height);
        let d2 = dx * dx + dy * dy;
        if d2 > r2 {
            return;
        }
        let rel = angle_diff(dy.atan2(dx) - a.heading);
        if rel.abs() > cfg.eye_half_fov {
            return;
        }
        // Sector: 0 = left (positive angle = counter-clockwise = left), 1 = centre, 2 = right.
        let sector = if rel > third {
            0
        } else if rel < -third {
            2
        } else {
            1
        };
        // Each sector reports its nearest item of each colour (1 = touching,
        // 0 = at the edge of sight), like a simple retina without saturation.
        let closeness = 1.0 - d2.sqrt() / range;
        let idx = f.kind as usize * 3 + sector;
        s[idx] = s[idx].max(closeness);
    });
    s[6] = (1.0 - a.energy / cfg.max_energy).clamp(0.0, 1.0);
    s[7] = a.taste[0];
    s[8] = a.taste[1];
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_history() {
        let cfg = Config {
            initial_population: 30,
            min_population: 10,
            ..Config::default()
        };
        let mut a = World::new(cfg.clone(), 9);
        let mut b = World::new(cfg, 9);
        for _ in 0..300 {
            a.step();
            b.step();
        }
        assert_eq!(a.agents.len(), b.agents.len());
        for (x, y) in a.agents.iter().zip(b.agents.iter()) {
            assert_eq!(x.id, y.id);
            assert_eq!(x.x.to_bits(), y.x.to_bits());
            assert_eq!(x.energy.to_bits(), y.energy.to_bits());
        }
    }

    #[test]
    fn save_and_resume_is_exact() {
        let cfg = Config {
            initial_population: 20,
            min_population: 5,
            ..Config::default()
        };
        let mut a = World::new(cfg, 4);
        for _ in 0..100 {
            a.step();
        }
        let mut b = World::from_json(&a.to_json()).unwrap();
        for _ in 0..100 {
            a.step();
            b.step();
        }
        assert_eq!(a.to_json(), b.to_json());
    }

    #[test]
    fn left_food_lights_left_eye() {
        let cfg = Config::default();
        let mut rng = Rng::new(1);
        let g = Genome::random(&mut rng);
        let brain = Brain::develop(&g, &mut rng);
        let agent = Agent {
            id: 1,
            founder: 1,
            parent: 0,
            generation: 0,
            born_tick: 0,
            x: 100.0,
            y: 100.0,
            heading: 0.0,
            speed: 0.0,
            energy: 100.0,
            age: 0,
            genome: g,
            brain,
            rng,
            taste: [0.0; 2],
            pending_reward: 0.0,
            ate_good: 0,
            ate_bad: 0,
            children: 0,
            last_sensors: [0.0; N_SENSORS],
        };
        // Heading 0 = +x. Food at +y is counter-clockwise = left.
        let food = vec![Food {
            x: 120.0,
            y: 125.0,
            vx: 0.0,
            vy: 0.0,
            kind: 1,
        }];
        let grid = FoodGrid::build(&food, cfg.width, cfg.height, cfg.eye_range);
        let s = sense(&agent, &food, &grid, &cfg);
        assert!(s[3] > 0.0, "left eye colour B should see it: {s:?}");
        assert_eq!(s[0] + s[1] + s[2] + s[4] + s[5], 0.0);
    }

    #[test]
    fn stats_stay_in_range() {
        let mut w = World::new(Config::preset_learn(), 9);
        for _ in 0..6000 {
            w.step();
        }
        let s = w.snapshot();
        let unit = |v: f32| (0.0..=1.0).contains(&v);
        assert!(s.lineages >= 1 && s.lineages <= s.population);
        assert!(unit(s.top_lineage_share) && unit(s.brain_energy_share));
        assert!(unit(s.inhibitory_share) && unit(s.mean_firing_rate));
        for v in [
            s.accuracy_novice,
            s.accuracy_experienced,
            s.accuracy_post_flip,
            s.reproduced_share,
            s.old_age_share,
        ]
        .into_iter()
        .flatten()
        {
            assert!(unit(v), "{v}");
        }
        assert!(s.accuracy_post_flip.is_some(), "flips are on");
        assert!(s.synapses_grown_rate >= 0.0 && s.children_per_death.unwrap_or(0.0) >= 0.0);
    }
}

/// Everything an app needs to resume: the world plus its measurement history.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SaveFile {
    pub world: World,
    #[serde(default)]
    pub history: Vec<Window>,
}

impl SaveFile {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("save serializes")
    }

    pub fn from_json(s: &str) -> Result<SaveFile, serde_json::Error> {
        serde_json::from_str(s)
    }
}
