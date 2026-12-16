//! The 2D world: drifting food of two kinds, rocks, bodies with a retina,
//! energy, death and reproduction. There is no fitness function anywhere:
//! an agent copies itself when it has gathered enough energy, and dies when
//! it runs out.

use crate::brain::Brain;
use crate::config::Config;
use crate::config::ItemLook;
use crate::genome::{Eye, Genome, N_BODY, N_SENSES};
use crate::motion::MotionEye;
use crate::photo::Photo;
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
    /// Kind: 0 = A, 1 = B.
    pub kind: u8,
    /// This item's own colour shift, in [-1,1] per channel (scaled by
    /// `colour_jitter`).
    #[serde(default)]
    pub shade: [f32; 3],
    /// Wears the other kind's colours and spot (see `pattern_swap`).
    #[serde(default)]
    pub decoy: bool,
    /// Does not drift (see `moving_share`).
    #[serde(default)]
    pub still: bool,
    /// Share of the item not eaten yet (bites take part of it).
    #[serde(default = "full")]
    pub left: f32,
    /// How many dials harder (negative: easier) this item is than the
    /// world's setting, from where it was born (`Config::dial_spread`).
    #[serde(default)]
    pub lean: f32,
}

fn full() -> f32 {
    1.0
}

impl Default for Food {
    fn default() -> Food {
        Food {
            x: 0.0,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            kind: 0,
            shade: [0.0; 3],
            decoy: false,
            still: false,
            left: 1.0,
            lean: 0.0,
        }
    }
}

/// Inedible clutter. Rocks do not move and cannot be eaten; they only get
/// in the way of the eyes.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rock {
    pub x: f32,
    pub y: f32,
    pub shade: [f32; 3],
}

/// Save format version. Version 2 = retina and evolvable sensors.
pub const SAVE_VERSION: u32 = 2;

/// Colour of a food item as the eyes see it (before distance shading).
/// Where the eyes see an item at `tick`: where it is, except that a
/// wobbling kind-B item sways side to side across its course (see
/// `Config::wobble_b`).
pub fn seen_pos(cfg: &Config, f: &Food, tick: u64) -> (f32, f32) {
    let wobble = item_look(cfg, f)
        .map(|l| l.wobble_b)
        .unwrap_or(cfg.wobble_b);
    if wobble <= 0.0 || f.kind != 1 {
        return (f.x, f.y);
    }
    let v = (f.vx * f.vx + f.vy * f.vy).sqrt();
    // Across the course (any direction for a still item), own phase.
    let (px, py) = if v > 1e-6 {
        (-f.vy / v, f.vx / v)
    } else {
        (1.0, 0.0)
    };
    let phase = std::f32::consts::PI * (f.shade[2] + 1.0);
    let k =
        wobble * (std::f32::consts::TAU * tick as f32 / crate::config::WOBBLE_PERIOD + phase).sin();
    (
        (f.x + k * px).rem_euclid(cfg.width),
        (f.y + k * py).rem_euclid(cfg.height),
    )
}

/// The kind whose colours and spot an item wears (a decoy wears the
/// other kind's).
pub fn pattern_kind(f: &Food) -> u8 {
    f.kind ^ (f.decoy as u8)
}

/// What this item looks like with dials on (its own dials, leaned by
/// where it was born); `None` without dials.
pub fn item_look(cfg: &Config, f: &Food) -> Option<ItemLook> {
    cfg.item_dials(f.lean).map(|d| ItemLook::at(&d))
}

/// An item's lean across the map: easy on the left, hard on the right.
pub fn lean_at(cfg: &Config, x: f32) -> f32 {
    if cfg.dials.is_none() || cfg.dial_spread <= 0.0 {
        return 0.0;
    }
    cfg.dial_spread * (x / cfg.width.max(1.0) - 0.5)
}

pub fn food_colour(cfg: &Config, f: &Food) -> [f32; 3] {
    if let Some(l) = item_look(cfg, f) {
        let g = l.kinds[pattern_kind(f) as usize].rim;
        return std::array::from_fn(|c| (g + f.shade[c] * cfg.colour_jitter).clamp(0.0, 1.0));
    }
    let base = if pattern_kind(f) == 0 {
        cfg.colour_a
    } else {
        cfg.colour_b
    };
    std::array::from_fn(|c| (base[c] + f.shade[c] * cfg.colour_jitter).clamp(0.0, 1.0))
}

pub fn rock_colour(cfg: &Config, r: &Rock) -> [f32; 3] {
    std::array::from_fn(|c| (cfg.rock_colour[c] + r.shade[c] * 0.15).clamp(0.0, 1.0))
}

/// Is this food item drawn with a dark core?
pub fn is_banded(cfg: &Config, f: &Food) -> bool {
    cfg.banded_b && pattern_kind(f) == 1
}

/// The colour of an item's middle (`core_width` of it), if it differs from
/// its rim: kind B's dark spot, or kind A's own middle (`core_a`).
pub fn core_colour(cfg: &Config, f: &Food) -> Option<[f32; 3]> {
    if let Some(l) = item_look(cfg, f) {
        let k = l.kinds[pattern_kind(f) as usize];
        if (k.spot - k.rim).abs() <= 1e-4 {
            return None;
        }
        let rim = food_colour(cfg, f);
        // The spot keeps the rim's jitter, scaled like the old dark core.
        return Some(if k.rim > 0.0 {
            rim.map(|x| (x * k.spot / k.rim).clamp(0.0, 1.0))
        } else {
            [k.spot; 3]
        });
    }
    if is_banded(cfg, f) {
        Some(food_colour(cfg, f).map(|x| x * cfg.core_darkness))
    } else if pattern_kind(f) == 0 {
        cfg.core_a
    } else {
        None
    }
}

/// How much a single pixel still tells the two kinds apart: the largest
/// gap between them in their brightest, darkest or average grey (from the
/// config, without jitter; photos: inside their disc; 0 = only the
/// arrangement of greys differs).
pub fn one_pixel_cue(cfg: &Config) -> f32 {
    let lum = crate::world::luminance;
    let kind = |rim: [f32; 3], core: Option<[f32; 3]>| {
        let r = lum(rim);
        let c = core.map(lum).unwrap_or(r);
        let w = if core.is_some() { cfg.core_width } else { 0.0 };
        (r.max(c), r.min(c), r * (1.0 - w) + c * w)
    };
    let photo = |name: &Option<String>| name.as_deref().and_then(|n| cfg.photo(n));
    // A blend of photo and pattern: its greys, roughly (photo share m).
    let m = cfg.photo_mix.clamp(0.0, 1.0);
    let blend = |p: (f32, f32, f32), q: (f32, f32, f32)| {
        (
            p.0 * m + q.0 * (1.0 - m),
            p.1 * m + q.1 * (1.0 - m),
            p.2 * m + q.2 * (1.0 - m),
        )
    };
    let pat_a = kind(cfg.colour_a, cfg.core_a);
    let pat_b = kind(
        cfg.colour_b,
        cfg.banded_b
            .then(|| cfg.colour_b.map(|x| x * cfg.core_darkness)),
    );
    // Photo likeness (dials): the cat lifted, the cup lowered and slid
    // towards the cat's greys.
    let al = cfg.dials.map_or(-1.0, |d| d.alike.clamp(0.0, 1.0));
    let shift = if al >= 0.0 { 0.25 * (1.0 - al) } else { 0.0 };
    let lift = |g: (f32, f32, f32), d: f32| {
        let f = |x: f32| (x + d).clamp(0.0, 1.0);
        (f(g.0), f(g.1), f(g.2))
    };
    let a = match photo(&cfg.photo_a) {
        Some(p) => blend(lift(p.disc_greys(), shift), pat_a),
        None => pat_a,
    };
    let b = match photo(&cfg.photo_b) {
        Some(p) => {
            let g = p.disc_greys();
            let g = match crate::photo::builtin("cup_cat_greys").filter(|_| al > 0.0) {
                Some(sg) => {
                    let h = sg.disc_greys();
                    (
                        g.0 + (h.0 - g.0) * al,
                        g.1 + (h.1 - g.1) * al,
                        g.2 + (h.2 - g.2) * al,
                    )
                }
                None => g,
            };
            blend(lift(g, -shift), pat_b)
        }
        None => pat_b,
    };
    (a.0 - b.0)
        .abs()
        .max((a.1 - b.1).abs())
        .max((a.2 - b.2).abs())
}

/// Distance from which an item's dark core covers a whole retina pixel
/// (0 if no item has a core). Closer than this, the pattern can be seen;
/// farther, it blurs into the item's average grey.
pub fn pattern_range(cfg: &Config) -> f32 {
    if !(cfg.banded_b || cfg.core_a.is_some()) || cfg.retina_pixels == 0 {
        return 0.0;
    }
    let pixel = 2.0 * cfg.eye_half_fov / cfg.retina_pixels as f32;
    // Core angle ≈ 2 · width · radius / distance.
    2.0 * cfg.core_width * cfg.item_radius / pixel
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
    /// Every world value seen on the last tick (body inputs, the retina,
    /// then the motion cells; see `genome::input_name`). Not saved: it is
    /// seen again on the next tick.
    #[serde(skip_serializing, default)]
    pub last_sensors: Vec<f32>,
    /// Motion cells' memory, and the heading and eye rows they saw last.
    #[serde(default)]
    pub motion: MotionEye,
    #[serde(default)]
    pub last_heading: f32,
    #[serde(skip)]
    pub sense_rows: usize,
    /// Eye work in this life: items checked (near the view) and items
    /// drawn (in view, nearer than what was there), for the stats.
    #[serde(default)]
    pub eye_checked: u64,
    #[serde(default)]
    pub eye_drawn: u64,
    /// What each column of the eye's middle row showed on the last tick:
    /// (food index, distance) of the item filling most of it, if any.
    #[serde(skip)]
    pub seen: Vec<Option<(u32, f32)>>,
    /// Per eye pixel: does the brain read it (scratch for `sense`; with a
    /// 2D eye only these and the middle row are drawn).
    #[serde(skip)]
    pub eye_need: Vec<bool>,
    /// Ticks until the mouth can bite again.
    #[serde(default)]
    pub bite_wait: u8,
    /// The last bite: (columns bitten, the target's columns), for the viewer.
    #[serde(skip)]
    pub last_bite: Option<(Vec<bool>, Vec<bool>)>,
}

/// Ticks between two bites of one mouth.
pub const BITE_COOLDOWN: u8 = 10;

/// Births after which the safety net stops adding fully random newcomers
/// (only copies of survivors from then on, unless nobody is left). Save
/// files from before births were counted start again from 0.
pub const RANDOM_NEWCOMERS_UNTIL_BIRTHS: u64 = 200;

/// Radians per tick a child turns while it looks around.
pub const CHILDHOOD_SPIN: f32 = 0.03;

impl Agent {
    /// Still a child (see `Genome::childhood`): stays put, cannot eat or breed.
    pub fn in_childhood(&self) -> bool {
        (self.age as f32) < self.genome.childhood
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct World {
    pub cfg: Config,
    pub tick: u64,
    pub rng: Rng,
    pub agents: Vec<Agent>,
    pub food: Vec<Food>,
    #[serde(default)]
    pub rocks: Vec<Rock>,
    /// Which kind is currently edible.
    pub good_kind: u8,
    pub next_id: u64,
    #[serde(default)]
    pub regrow_budget: f32,
    pub stats: Stats,
    /// Auto level (`cfg.auto_level`): samples and decisions.
    #[serde(default)]
    pub auto: crate::auto::AutoLevel,
    /// Dials before auto level's last step up (to go back on a collapse).
    #[serde(default)]
    pub dials_before: Option<crate::config::Dials>,
    /// The agents before auto level's last step up, put back if the step
    /// collapses (not saved in the world file: see `auto`).
    #[serde(skip)]
    pub checkpoint: Option<Vec<Agent>>,
    /// An agent whose whole eye is drawn every tick (the app's viewer).
    /// Others draw, off the middle row, only the pixels their brain reads.
    #[serde(skip)]
    pub full_eye: Option<u64>,
}

/// Uniform grid over item positions, rebuilt each tick.
struct FoodGrid {
    cell: f32,
    cols: usize,
    rows: usize,
    cells: Vec<Vec<u32>>,
}

impl FoodGrid {
    fn build(points: impl Iterator<Item = (f32, f32)>, w: f32, h: f32, cell: f32) -> FoodGrid {
        let cols = ((w / cell).ceil() as usize).max(1);
        let rows = ((h / cell).ceil() as usize).max(1);
        let mut cells = vec![Vec::new(); cols * rows];
        for (i, (x, y)) in points.enumerate() {
            let c = ((x / cell) as usize).min(cols - 1);
            let r = ((y / cell) as usize).min(rows - 1);
            cells[r * cols + c].push(i as u32);
        }
        FoodGrid {
            cell,
            cols,
            rows,
            cells,
        }
    }

    /// Visit indices in the cells overlapping the box [x0, x1] × [y0, y1]
    /// (world units, may run past the edges: toroidal wrap-around; each
    /// cell at most once).
    fn in_box(&self, x0: f32, y0: f32, x1: f32, y1: f32, mut f: impl FnMut(u32)) {
        let c0 = (x0 / self.cell).floor() as i64;
        let r0 = (y0 / self.cell).floor() as i64;
        let span_x = ((x1 / self.cell).floor() as i64 - c0 + 1).clamp(0, self.cols as i64);
        let span_y = ((y1 / self.cell).floor() as i64 - r0 + 1).clamp(0, self.rows as i64);
        for dy in 0..span_y {
            let r = (r0 + dy).rem_euclid(self.rows as i64) as usize;
            for dx in 0..span_x {
                let c = (c0 + dx).rem_euclid(self.cols as i64) as usize;
                for &i in &self.cells[r * self.cols + c] {
                    f(i);
                }
            }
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
            rocks: Vec::new(),
            good_kind: 0,
            next_id: 1,
            regrow_budget: 0.0,
            stats: Stats::default(),
            auto: Default::default(),
            dials_before: None,
            checkpoint: None,
            full_eye: None,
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
            rocks: Vec::new(),
            good_kind: 0,
            next_id: 1,
            regrow_budget: 0.0,
            stats: Stats::default(),
            auto: Default::default(),
            dials_before: None,
            checkpoint: None,
            full_eye: None,
        };
        w.fit_rocks();
        for _ in 0..w.cfg.initial_population {
            w.spawn_random();
        }
        w.stats.founders_until = w.next_id - 1;
        w
    }

    fn random_food(cfg: &Config, rng: &mut Rng) -> Food {
        let a = rng.range(0.0, TAU);
        let s = cfg.food_speed * rng.range(0.5, 1.5);
        let mut f = Food {
            x: rng.range(0.0, cfg.width),
            y: rng.range(0.0, cfg.height),
            vx: a.cos() * s,
            vy: a.sin() * s,
            kind: if rng.chance(0.5) { 1 } else { 0 },
            shade: [
                rng.range(-1.0, 1.0),
                rng.range(-1.0, 1.0),
                rng.range(-1.0, 1.0),
            ],
            decoy: false,
            still: false,
            left: 1.0,
            lean: 0.0,
        };
        f.lean = lean_at(cfg, f.x);
        Self::roll_traits(cfg, &mut f, rng);
        f
    }

    /// Decoy and still, from the level's shares (no draw when a share is
    /// 0 or 1, so older levels replay as before).
    fn roll_traits(cfg: &Config, f: &mut Food, rng: &mut Rng) {
        f.decoy = cfg.pattern_swap > 0.0 && rng.chance(cfg.pattern_swap);
        let moving = item_look(cfg, f)
            .map(|l| l.moving_share)
            .unwrap_or(cfg.moving_share);
        f.still = moving < 1.0 && !rng.chance(moving);
        if f.still {
            f.vx = 0.0;
            f.vy = 0.0;
        }
    }

    /// After a level change: every item gets the new level's decoys, still
    /// share and drift speed.
    fn refit_food(&mut self) {
        let cfg = &self.cfg;
        for f in self.food.iter_mut() {
            let a = self.rng.range(0.0, TAU);
            let s = cfg.food_speed * self.rng.range(0.5, 1.5);
            f.vx = a.cos() * s;
            f.vy = a.sin() * s;
            f.lean = lean_at(cfg, f.x);
            Self::roll_traits(cfg, f, &mut self.rng);
        }
    }

    /// Add or remove rocks to match `cfg.rock_count`.
    fn fit_rocks(&mut self) {
        self.rocks.truncate(self.cfg.rock_count);
        while self.rocks.len() < self.cfg.rock_count {
            let r = &mut self.rng;
            self.rocks.push(Rock {
                x: r.range(0.0, self.cfg.width),
                y: r.range(0.0, self.cfg.height),
                shade: [r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0)],
            });
        }
    }

    /// Switch the environment to another level (see `Config::apply_level`).
    /// The agents stay: they have to cope with the new world.
    /// Set the dials (turning them on): the agents stay, as with a level.
    pub fn set_dials(&mut self, d: crate::config::Dials) {
        self.cfg.set_dials(d);
        self.dials_before = None;
        self.fit_rocks();
        self.refit_food();
        self.stats.level_changes += 1;
    }

    /// After the dials or the spread were changed in `cfg` directly (the
    /// app's settings): rocks, items' lean, drift and decoys follow.
    pub fn dials_changed(&mut self) {
        self.dials_before = None;
        self.fit_rocks();
        self.refit_food();
    }

    /// Re-read the map gradient after `dial_spread` changed.
    pub fn refit_lean(&mut self) {
        let cfg = &self.cfg;
        for f in self.food.iter_mut() {
            f.lean = lean_at(cfg, f.x);
        }
    }

    pub fn set_level(&mut self, level: u8) {
        self.cfg.apply_level(level);
        self.fit_rocks();
        self.refit_food();
        self.stats.level_changes += 1;
    }

    fn spawn_random(&mut self) {
        let mut arng = self.rng.fork();
        let mut genome = Genome::random(&mut arng, self.cfg.retina_pixels);
        // Where bites pay, half the founders start with a small mouth.
        if self.cfg.bite_range > 0.0 && arng.chance(0.5) {
            genome.add_mouth(&mut arng);
        }
        let x = self.rng.range(0.0, self.cfg.width);
        let y = self.rng.range(0.0, self.cfg.height);
        let energy = self.cfg.start_energy;
        self.add_agent(genome, arng, x, y, energy, 0, 0, None);
        self.stats.reseeds += 1;
    }

    /// A newcomer that is a mutated copy of living agent `i`, placed at
    /// random with the starting energy. The world pays, not the survivor,
    /// and it does not count as the survivor's child; it continues its
    /// lineage. Survival is the only thing that picks who gets copied.
    fn spawn_copy(&mut self, i: usize) {
        let a = &mut self.agents[i];
        let mut crng = a.rng.fork();
        let genome = a.genome.mutated_with_mouths(
            &mut crng,
            self.cfg.max_neurons,
            self.cfg.retina_pixels,
            self.cfg.retina_rows.max(1) | 1,
            self.cfg.bite_range > 0.0,
        );
        let (parent, generation, founder) = (a.id, a.generation + 1, a.founder);
        let x = self.rng.range(0.0, self.cfg.width);
        let y = self.rng.range(0.0, self.cfg.height);
        let energy = self.cfg.start_energy;
        self.add_agent(
            genome,
            crng,
            x,
            y,
            energy,
            parent,
            generation,
            Some(founder),
        );
        self.stats.reseeds += 1;
        self.stats.reseed_copies += 1;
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
        let brain = Brain::develop(&genome, self.cfg.eye(), &mut rng);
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
            last_sensors: Vec::new(),
            motion: MotionEye::default(),
            last_heading: 0.0,
            sense_rows: 0,
            eye_checked: 0,
            eye_drawn: 0,
            seen: Vec::new(),
            eye_need: Vec::new(),
            bite_wait: 0,
            last_bite: None,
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
            for f in self.food.iter_mut().filter(|f| !f.still) {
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
        let cell = cfg.eye_range.max(cfg.eat_radius);
        let food_pos: Vec<(f32, f32)> = self
            .food
            .iter()
            .map(|f| seen_pos(&cfg, f, self.tick))
            .collect();
        let grid = FoodGrid::build(food_pos.iter().copied(), cfg.width, cfg.height, cell);
        let rock_grid = FoodGrid::build(
            self.rocks.iter().map(|r| (r.x, r.y)),
            cfg.width,
            cfg.height,
            cell,
        );
        let scene = Scene {
            food_pos: &food_pos,
            food: &self.food,
            rocks: &self.rocks,
            food_grid: &grid,
            rock_grid: &rock_grid,
        };
        let full_eye = self.full_eye;
        let think = |a: &mut Agent| {
            if !cfg.abcd_rule {
                // Control: the evolved rule is switched off for everyone.
                a.genome.abcd_rate = 0.0;
            }
            sense(a, &scene, &cfg, full_eye == Some(a.id));
            let reward = a.pending_reward;
            a.pending_reward = 0.0;
            let m = a.brain.step(
                &a.genome,
                &a.last_sensors,
                reward,
                cfg.dopamine_decay,
                cfg.structural_period,
                &mut a.rng,
            );
            let (l, r) = (m[0], m[1]);
            if a.in_childhood() {
                // Childhood: stay put and look around.
                a.speed = 0.0;
                a.heading = (a.heading + CHILDHOOD_SPIN).rem_euclid(TAU);
            } else {
                a.speed = cfg.max_speed * 0.5 * (l + r);
                a.heading = (a.heading + cfg.turn_rate * (r - l)).rem_euclid(TAU);
            }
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
            self.food.iter().map(|f| (f.x, f.y)),
            cfg.width,
            cfg.height,
            cell,
        );
        let mut eaten = vec![false; self.food.len()];
        let r2 = cfg.eat_radius * cfg.eat_radius;
        let cols = cfg.eye().cols.min(MAX_RAYS / SUB_RAYS);
        let mut mouth = Vec::new();
        let mut left: Vec<f32> = self.food.iter().map(|f| f.left).collect();
        for a in self.agents.iter_mut() {
            if a.in_childhood() {
                continue;
            }
            // Bites first: a mouth reaches further than a touch.
            if cfg.bite_range > 0.0 && !a.brain.mouth_neurons.is_empty() {
                if a.bite_wait > 0 {
                    a.bite_wait -= 1;
                } else {
                    a.brain.mouth(cols, &mut mouth);
                    if let Some(b) = bite(
                        a,
                        &mouth,
                        &cfg,
                        &self.food,
                        &mut eaten,
                        &mut left,
                        self.good_kind,
                    ) {
                        let f = &self.food[b.item as usize];
                        let (kind, decoy, moving, lean) =
                            (f.kind, f.decoy, f.vx != 0.0 || f.vy != 0.0, f.lean);
                        if b.inter > 0 {
                            let good = kind == self.good_kind;
                            self.stats.record_meal(
                                good,
                                a.ate_good + a.ate_bad,
                                self.tick - self.stats.last_flip_tick,
                                cfg.flip_period,
                                a.speed,
                                decoy,
                                moving,
                                lean,
                            );
                            a.taste[kind as usize] = 1.0;
                            if good {
                                a.ate_good += 1;
                                self.stats.window.ate_good += 1;
                            } else {
                                a.ate_bad += 1;
                                self.stats.window.ate_bad += 1;
                            }
                        }
                        self.stats.record_bite(&b);
                    } else if a.bite_wait == BITE_COOLDOWN {
                        // A bite at nothing within reach.
                        self.stats.record_air_bite(
                            a.last_bite
                                .as_ref()
                                .map_or(0, |(m, _)| m.iter().filter(|x| **x).count() as u32),
                        );
                    }
                }
            }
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
                let f = &self.food[i as usize];
                let (kind, decoy, moving, lean) =
                    (f.kind, f.decoy, f.vx != 0.0 || f.vy != 0.0, f.lean);
                let good = kind == self.good_kind;
                self.stats.record_meal(
                    good,
                    a.ate_good + a.ate_bad,
                    self.tick - self.stats.last_flip_tick,
                    cfg.flip_period,
                    a.speed,
                    decoy,
                    moving,
                    lean,
                );
                a.taste[kind as usize] = 1.0;
                // Touching gives `contact_share` of the value (all of it
                // unless bites are being phased in).
                let k = cfg.contact_share * left[i as usize];
                self.stats.window.contact_energy +=
                    (k * cfg.food_energy) as f64 * good as u8 as f64;
                if good {
                    a.energy = (a.energy + k * cfg.food_energy).min(cfg.max_energy);
                    a.pending_reward += k; // hand-wired dopamine: "that was good"
                    a.ate_good += 1;
                    self.stats.window.ate_good += 1;
                    self.auto.record_meal(true);
                } else {
                    a.energy += k * cfg.poison_energy;
                    a.pending_reward -= k; // "that was bad"
                    a.ate_bad += 1;
                    self.stats.window.ate_bad += 1;
                    self.auto.record_meal(false);
                }
            }
        }
        for (f, l) in self.food.iter_mut().zip(&left) {
            f.left = *l;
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
        // Items lying, for selectivity (meals per item lying).
        let edible = self
            .food
            .iter()
            .filter(|f| f.kind == self.good_kind)
            .count();
        let poison = self.food.len() - edible;
        self.stats.window.edible_lying_sum += edible as u64;
        self.stats.window.poison_lying_sum += poison as u64;
        self.auto.record_lying(edible, poison);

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
            if a.energy >= threshold && pop < cfg.max_population && !a.in_childhood() {
                let share = a.genome.child_share.clamp(0.1, 0.9);
                let child_energy = a.energy * share;
                a.energy -= child_energy;
                a.children += 1;
                let mut crng = a.rng.fork();
                let genome = a.genome.mutated_with_mouths(
                    &mut crng,
                    cfg.max_neurons,
                    cfg.retina_pixels,
                    cfg.retina_rows.max(1) | 1,
                    cfg.bite_range > 0.0,
                );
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
            self.stats.births_total += 1;
        }

        // 6. Safety net against extinction: newcomers are mutated copies of
        // survivors. Fully random ones only while no lineage has taken hold
        // (or nobody is left): later a random brain faces lineages that have
        // evolved for thousands of generations, and none has ever left
        // descendants.
        let alive = self.agents.len();
        let random_ok = alive == 0 || self.stats.births_total < RANDOM_NEWCOMERS_UNTIL_BIRTHS;
        while self.agents.len() < cfg.min_population {
            if alive == 0 || (random_ok && self.rng.chance(cfg.reseed_random_share.clamp(0.0, 1.0)))
            {
                self.spawn_random();
            } else {
                let i = self.rng.below(alive);
                self.spawn_copy(i);
            }
        }

        // 7. Auto level.
        if self.tick % crate::auto::PERIOD == 0 {
            self.auto_level_sample();
        }
    }

    /// Sample for the auto level and apply its decision (see `auto`).
    fn auto_level_sample(&mut self) {
        // Used only if no tick was counted since the last sample (an old
        // save file just loaded).
        let edible = self
            .food
            .iter()
            .filter(|f| f.kind == self.good_kind)
            .count();
        let poison = self.food.len() - edible;
        let action = self.auto.sample(
            self.tick,
            &self.cfg,
            self.agents.len(),
            edible,
            poison,
            self.stats.reseeds,
        );
        self.apply_auto(action);
    }

    /// Carry out what auto level decided.
    pub(crate) fn apply_auto(&mut self, action: crate::auto::Action) {
        match action {
            crate::auto::Action::Up(_) => {
                // Keep the agents, to put back if the step collapses.
                self.checkpoint = Some(self.agents.clone());
            }
            crate::auto::Action::Down(_) => {
                if let Some(agents) = self.checkpoint.take() {
                    self.agents = agents;
                    self.auto.rollbacks += 1;
                }
            }
            _ => {}
        }
        let level = match action {
            crate::auto::Action::Stay => return,
            crate::auto::Action::Boost if self.cfg.dials.is_some() => {
                // Kept across dial steps.
                self.cfg.boosts += 1;
                self.cfg.apply_dials();
                self.auto.boosted(self.tick);
                return;
            }
            crate::auto::Action::Boost => {
                crate::auto::boost(&mut self.cfg);
                self.auto.boosted(self.tick);
                return;
            }
            crate::auto::Action::Up(l) | crate::auto::Action::Down(l) => {
                if let Some(d) = self.cfg.dials {
                    // Dials: up = the frontier dial one step further; down
                    // = back to the dials before that step.
                    let next = match action {
                        crate::auto::Action::Up(_) => {
                            self.dials_before = Some(d);
                            d.step_up(self.auto.dial_step())
                        }
                        _ => self.dials_before.take().unwrap_or(d),
                    };
                    self.cfg.set_dials(next);
                    self.fit_rocks();
                    self.refit_food();
                    self.auto.changed_to(self.cfg.level, self.tick);
                    return;
                }
                l
            }
        };
        self.cfg.apply_level(level);
        self.fit_rocks();
        self.auto.changed_to(level, self.tick);
    }

    /// Summary of the current population plus counters since the last call.
    pub fn snapshot(&mut self) -> Window {
        let mut w = self.stats.take_window(
            self.tick,
            self.good_kind,
            &self.agents,
            &self.food,
            &self.cfg,
        );
        w.auto_level = self.cfg.auto_level;
        w.auto_steps_up = self.auto.steps_up;
        w.auto_steps_down = self.auto.steps_down;
        w.auto_progress = self.auto.progress;
        w.auto_boost = self.cfg.auto_boost;
        w.auto_boosts = self.auto.boosts;
        w.auto_step = if self.cfg.dials.is_some() {
            self.auto.dial_step()
        } else {
            0.0
        };
        w.boosts_kept = self.cfg.boosts;
        w.auto_rollbacks = self.auto.rollbacks;
        w
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("world serializes")
    }

    pub fn from_json(s: &str) -> Result<World, serde_json::Error> {
        serde_json::from_str(s)
    }
}

/// What the eyes can see this tick.
struct Scene<'a> {
    /// Where the eyes see each food item this tick (see [`seen_pos`]).
    food_pos: &'a [(f32, f32)],
    food: &'a [Food],
    rocks: &'a [Rock],
    food_grid: &'a FoodGrid,
    rock_grid: &'a FoodGrid,
}

/// Brightness of a colour as the eye sees it (Rec. 601 weights).
pub fn luminance(c: [f32; 3]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

/// Rays per retina pixel (anti-aliasing: a far item lights a pixel a little).
const SUB_RAYS: usize = 4;
const MAX_RAYS: usize = 256;

/// Fill `a.last_sensors`: hunger, two taste pulses, then the retina.
///
/// With a 2D eye, only the middle row (motion cells, mouths) and the pixels
/// the brain reads are drawn, unless `full`; the others show the plain
/// background. The brain reads only its sensor neurons' inputs, so what it
/// sees, and the whole history, is the same either way.
fn sense(a: &mut Agent, scene: &Scene, cfg: &Config, full: bool) {
    let eye = Eye::new(cfg.retina_pixels.min(MAX_RAYS / SUB_RAYS), cfg.retina_rows);
    // The vector keeps room for the biggest eye; it is cleared only when
    // the eye changes (the renderer overwrites every pixel it has).
    if a.last_sensors.len() != N_SENSES || a.sense_rows != eye.rows {
        a.last_sensors.clear();
        a.last_sensors.resize(N_SENSES, 0.0);
        // A change of eye (not a resumed save) starts the motion cells over.
        if a.sense_rows != 0 && a.sense_rows != eye.rows {
            a.motion.reset();
        }
        a.sense_rows = eye.rows;
    }
    let retina_end = N_BODY + eye.pixels() * 3;
    let s = &mut a.last_sensors;
    s[0] = (1.0 - a.energy / cfg.max_energy).clamp(0.0, 1.0);
    s[1] = a.taste[0];
    s[2] = a.taste[1];
    let need = if full || eye.rows <= 1 {
        None
    } else {
        a.eye_need.clear();
        a.eye_need.resize(eye.pixels(), false);
        for &(_, input) in &a.brain.sensor_neurons {
            if let Some((p, _)) = crate::genome::input_pixel(input as usize) {
                if let Some(n) = a.eye_need.get_mut(p) {
                    *n = true;
                }
            }
        }
        Some(&a.eye_need[..])
    };
    let (checked, drawn) = render_retina(
        a.x,
        a.y,
        a.heading,
        scene,
        cfg,
        eye,
        &mut s[N_BODY..retina_end],
        &mut a.seen,
        need,
    );
    a.eye_checked += checked as u64;
    a.eye_drawn += drawn as u64;
    for &p in &cfg.blind_pixels {
        let i = N_BODY + p as usize * 3;
        if let Some(px) = s.get_mut(i..i + 3) {
            px.copy_from_slice(&cfg.background);
        }
    }
    if cfg.greyscale {
        // One brightness per pixel (and one noise draw), on all channels.
        for p in s[N_BODY..retina_end].chunks_exact_mut(3) {
            let mut v = luminance([p[0], p[1], p[2]]);
            if cfg.retina_noise > 0.0 {
                v = (v + cfg.retina_noise * a.rng.normal()).clamp(0.0, 1.0);
            }
            p.fill(v);
        }
    } else if cfg.retina_noise > 0.0 {
        for v in s[N_BODY..retina_end].iter_mut() {
            *v = (*v + cfg.retina_noise * a.rng.normal()).clamp(0.0, 1.0);
        }
    }
    // Motion cells: compare the middle row with last tick's, slid by the
    // angle the body turned (column p looks where column p - turn/pixel
    // looked before).
    let cols = eye.cols;
    let now: Vec<f32> = (0..cols)
        .map(|p| {
            luminance([
                s[N_BODY + p * 3],
                s[N_BODY + p * 3 + 1],
                s[N_BODY + p * 3 + 2],
            ])
        })
        .collect();
    let pix = 2.0 * cfg.eye_half_fov / cols as f32;
    let slide = angle_diff(a.heading - a.last_heading) / pix;
    if cfg.motion_cells {
        a.motion.update(&now, |p| p as f32 - slide, s);
    } else {
        a.motion.update(&now, |_| f32::NAN, s);
    }
    a.last_heading = a.heading;
}

/// One bite: the target item and how well the bite fitted it.
pub struct Bite {
    pub item: u32,
    pub good: bool,
    /// Columns bitten, the item's columns, both, and bitten columns that
    /// were not the item (background or other things).
    pub bitten: u32,
    pub object: u32,
    pub inter: u32,
    pub outside: u32,
    /// Energy gained (or lost) from the item, and paid for the outside.
    pub energy: f32,
    pub cost: f32,
}

impl Bite {
    pub fn iou(&self) -> f32 {
        let union = self.bitten + self.object - self.inter;
        if union == 0 {
            0.0
        } else {
            self.inter as f32 / union as f32
        }
    }
}

/// A mouth's bite, if its activity (`mouth`, per eye column) crosses the
/// threshold anywhere. The target is the food item that fills the most
/// columns of the middle row within `bite_range` (nearest first on ties).
/// Takes IoU × what is left of the item (food or poison energy in
/// proportion), and costs `bite_cost` per bitten column that is not the
/// item; the item is gone once less than 5% is left. Returns `None` for no bite or a bite at nothing in reach
/// (`a.bite_wait` tells which: a bite resets it).
fn bite(
    a: &mut Agent,
    mouth: &[f32],
    cfg: &Config,
    food: &[Food],
    eaten: &mut [bool],
    left: &mut [f32],
    good_kind: u8,
) -> Option<Bite> {
    let bitten: Vec<bool> = mouth.iter().map(|m| *m > cfg.bite_threshold).collect();
    let nb = bitten.iter().filter(|b| **b).count() as u32;
    if nb == 0 {
        return None;
    }
    a.bite_wait = BITE_COOLDOWN;
    // Target: most columns within reach, then nearest.
    let mut best: Option<(u32, u32, f32)> = None; // (item, columns, distance)
    for s in &a.seen {
        let Some((id, d)) = *s else { continue };
        if d > cfg.bite_range || eaten[id as usize] {
            continue;
        }
        let n = a
            .seen
            .iter()
            .filter(|x| matches!(x, Some((j, _)) if *j == id))
            .count() as u32;
        let better = match best {
            None => true,
            Some((_, bn, bd)) => n > bn || (n == bn && d < bd),
        };
        if better {
            best = Some((id, n, d));
        }
    }
    let object: Vec<bool> = match best {
        Some((id, _, _)) => a
            .seen
            .iter()
            .map(|x| matches!(x, Some((j, _)) if *j == id))
            .collect(),
        None => vec![false; bitten.len()],
    };
    a.last_bite = Some((bitten.clone(), object.clone()));
    let Some((item, _, _)) = best else {
        // Nothing in reach: every bitten column is wasted.
        a.energy -= nb as f32 * cfg.bite_cost;
        return None;
    };
    let no = object.iter().filter(|o| **o).count() as u32;
    let inter = bitten
        .iter()
        .zip(&object)
        .filter(|(b, o)| **b && **o)
        .count() as u32;
    let outside = nb - inter;
    let f = &food[item as usize];
    let good = f.kind == good_kind;
    let mut b = Bite {
        item,
        good,
        bitten: nb,
        object: no,
        inter,
        outside,
        energy: 0.0,
        cost: outside as f32 * cfg.bite_cost,
    };
    if inter > 0 {
        // A bite takes IoU × what is left of the item (all of it for a
        // perfect outline); sloppy bites need many tries, and the
        // background they bite costs each time.
        let had = left[item as usize];
        let taken = b.iou() * had;
        left[item as usize] = had - taken;
        if had - taken < 0.05 {
            eaten[item as usize] = true;
        }
        if good {
            b.energy = cfg.food_energy * taken;
            a.pending_reward += taken;
        } else {
            b.energy = cfg.poison_energy * taken;
            a.pending_reward -= taken;
        }
    }
    a.energy = (a.energy + b.energy - b.cost).min(cfg.max_energy);
    Some(b)
}

/// Bounding box of the eye's view (a wedge of `half` each side of
/// `heading`, `range` long), grown by `grow`: every item the eye can see has
/// its centre inside it.
fn view_box(
    x: f32,
    y: f32,
    heading: f32,
    half: f32,
    range: f32,
    grow: f32,
) -> (f32, f32, f32, f32) {
    let reach = range + grow;
    if half >= PI {
        return (x - reach, y - reach, x + reach, y + reach);
    }
    let (mut x0, mut y0, mut x1, mut y1) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let mut add = |a: f32| {
        let (s, c) = a.sin_cos();
        x0 = x0.min(range * c);
        x1 = x1.max(range * c);
        y0 = y0.min(range * s);
        y1 = y1.max(range * s);
    };
    add(heading - half);
    add(heading + half);
    for q in 0..4 {
        let a = q as f32 * PI / 2.0;
        if angle_diff(a - heading).abs() <= half {
            add(a);
        }
    }
    (x + x0 - grow, y + y0 - grow, x + x1 + grow, y + y1 + grow)
}

/// A 1D colour camera: `out.len() / 3` pixels from left to right, red,
/// green, blue each. Every item is a disc: near ones look big and bright,
/// far ones small and dim, and a near one hides what is behind it.
/// The retina: one ray per column (×`SUB_RAYS`), as in a 1D eye; each ray
/// keeps its nearest item. An item with a photo (`photo_a`, `photo_b`)
/// shows it through the same disc; a panorama replaces the plain
/// background, fixed to the world (it turns as the agent turns). Items are round discs facing the eye, centred
/// at eye height; rows above and below the middle one are filled from the
/// same hit (a pixel shows the item if it falls inside the disc, its spot
/// if inside the spot's disc, else the background). Square pixels: each
/// row covers as much angle as a column. With one row this is the 1D eye.
fn render_retina(
    x: f32,
    y: f32,
    heading: f32,
    scene: &Scene,
    cfg: &Config,
    eye: Eye,
    out: &mut [f32],
    seen: &mut Vec<Option<(u32, f32)>>,
    need: Option<&[bool]>,
) -> (u32, u32) {
    render_retina_scan(x, y, heading, scene, cfg, eye, out, seen, false, need)
}

/// [`render_retina`]; `scan_all` = check every item in range, without the
/// view box and the quick cull (same picture, slower: for tests).
#[allow(clippy::too_many_arguments)]
fn render_retina_scan(
    x: f32,
    y: f32,
    heading: f32,
    scene: &Scene,
    cfg: &Config,
    eye: Eye,
    out: &mut [f32],
    seen: &mut Vec<Option<(u32, f32)>>,
    scan_all: bool,
    need: Option<&[bool]>,
) -> (u32, u32) {
    let px = eye.cols.min(MAX_RAYS / SUB_RAYS);
    let n = px * SUB_RAYS;
    if n == 0 {
        return (0, 0);
    }
    let (mut checked, mut drawn) = (0u32, 0u32);
    let half = cfg.eye_half_fov;
    let step = 2.0 * half / n as f32;
    let range = cfg.eye_range;
    let bg = cfg.background;
    // Nearest hit per ray: (u = angle from the item's centre / its angular
    // radius, angular radius, rim colour, spot colour, photo, brightness),
    // colours already faded.
    // (The photo is the item's kind: 0 = A, 1 = B, if that kind has one.)
    type Hit = (f32, f32, [f32; 3], Option<[f32; 3]>, Option<u8>, f32);
    let mut depth = [f32::INFINITY; MAX_RAYS];
    let mut hit: [Option<Hit>; MAX_RAYS] = [None; MAX_RAYS];
    // Which food item each ray hit (u32::MAX = none or a rock).
    let mut hit_id = [u32::MAX; MAX_RAYS];
    // Camouflaged items (photo slot 2 + kind): where in the panorama their
    // own patch starts (x, y in [0,1]).
    // Per ray hitting an item: its camouflage patch's place in the panorama
    // (x, y in [0,1]), and how much photo and camouflage it shows.
    let mut camo_off = [(0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32); MAX_RAYS];
    // The cup with the cat's greys, for photo likeness (`Dials::alike`).
    let same_greys = crate::photo::builtin("cup_cat_greys");
    let photos: [Option<&Photo>; 2] = [
        cfg.photo_a.as_deref().and_then(|n| cfg.photo(n)),
        cfg.photo_b.as_deref().and_then(|n| cfg.photo(n)),
    ];
    let panorama = cfg.panorama.as_deref().and_then(|n| cfg.photo(n));
    let (sh, ch) = heading.sin_cos();
    let cos_half = half.cos();

    // Ray k looks at angle half - (k + 0.5) * step: k = 0 is the far left.
    // `look` gives the item's colours; it is called only for items in view.
    let mut draw = |ox: f32,
                    oy: f32,
                    r: f32,
                    id: u32,
                    look: &dyn Fn() -> (
        [f32; 3],
        Option<[f32; 3]>,
        Option<u8>,
        (f32, f32, f32, f32, f32),
    )| {
        checked += 1;
        let dx = wrap_delta(ox - x, cfg.width);
        let dy = wrap_delta(oy - y, cfg.height);
        let d = (dx * dx + dy * dy).sqrt();
        if d > range || d < 1e-3 {
            return;
        }
        // Cheap cull before atan2/asin: clearly outside the field of view
        // (conservative: an item it keeps can still fail the exact test).
        if !scan_all && dx * ch + dy * sh < d * cos_half - 1.6 * r {
            return;
        }
        let w = if r >= d { PI / 2.0 } else { (r / d).asin() };
        let rel = angle_diff(dy.atan2(dx) - heading);
        if rel - w > half || rel + w < -half {
            return;
        }
        let k1f = (half - (rel - w)) / step - 0.5;
        if k1f < 0.0 {
            return;
        }
        let k0 = ((half - (rel + w)) / step - 0.5).ceil().max(0.0) as usize;
        let k1 = (k1f.floor() as usize).min(n - 1);
        if k0 > k1 || (k0..=k1).all(|k| d >= depth[k]) {
            return;
        }
        drawn += 1;
        let (colour, core, photo, off) = look();
        let bright = 1.0 - 0.6 * d / range;
        let fade = |c: [f32; 3]| -> [f32; 3] {
            if cfg.fade_to_background {
                std::array::from_fn(|i| bg[i] + (c[i] - bg[i]) * bright)
            } else {
                c.map(|x| x * bright)
            }
        };
        let (rim, spot) = (fade(colour), core.map(fade));
        for k in k0..=k1 {
            if d >= depth[k] {
                continue;
            }
            depth[k] = d;
            hit_id[k] = id;
            camo_off[k] = off;
            let theta = half - (k as f32 + 0.5) * step;
            hit[k] = Some(((theta - rel) / w, w, rim, spot, photo, bright));
        }
    };
    // Only cells near the field of view: the box around the view's wedge,
    // grown by the biggest radius.
    let grow = cfg.rock_radius.max(cfg.item_radius);
    let (bx0, by0, bx1, by1) = if scan_all {
        let reach = range + grow;
        (x - reach, y - reach, x + reach, y + reach)
    } else {
        view_box(x, y, heading, half, range, grow)
    };
    scene.food_grid.in_box(bx0, by0, bx1, by1, |i| {
        let f = &scene.food[i as usize];
        let (fx, fy) = scene.food_pos[i as usize];
        draw(fx, fy, cfg.item_radius, i, &|| {
            let k = f.kind.min(1);
            let (pm, cm, al) = match item_look(cfg, f) {
                Some(l) => (l.photo_mix, l.camo[k as usize], l.alike),
                // No dials: no likeness (al < 0 means none).
                None => (
                    cfg.photo_mix,
                    if cfg.camo[k as usize] { 1.0 } else { 0.0 },
                    -1.0,
                ),
            };
            // Its own patch of the panorama, from its own shade.
            let off = (
                (f.shade[0] + 1.0) * 0.5,
                (f.shade[1] + 1.0) * 0.5,
                pm,
                cm,
                al,
            );
            (
                food_colour(cfg, f),
                core_colour(cfg, f),
                photos[k as usize].map(|_| k),
                off,
            )
        });
    });
    scene.rock_grid.in_box(bx0, by0, bx1, by1, |i| {
        let r = &scene.rocks[i as usize];
        draw(r.x, r.y, cfg.rock_radius, u32::MAX, &|| {
            (rock_colour(cfg, r), None, None, (0.0, 0.0, 0.0, 0.0, 1.0))
        });
    });
    // Middle row, per column: the food item on most of its rays.
    seen.clear();
    seen.extend((0..px).map(|p| {
        let rays = p * SUB_RAYS..(p + 1) * SUB_RAYS;
        let id = hit_id[p * SUB_RAYS + SUB_RAYS / 2];
        let n = rays.clone().filter(|&k| hit_id[k] == id).count();
        (id != u32::MAX && 2 * n >= SUB_RAYS).then(|| (id, depth[p * SUB_RAYS + SUB_RAYS / 2]))
    }));
    let pix_angle = 2.0 * half / px as f32;
    let cw2 = cfg.core_width * cfg.core_width;
    let fade = |g: f32, bright: f32| -> [f32; 3] {
        let c = [g; 3];
        if cfg.fade_to_background {
            std::array::from_fn(|i| bg[i] + (c[i] - bg[i]) * bright)
        } else {
            c.map(|x| x * bright)
        }
    };
    for row in 0..eye.rows {
        let phi = (eye.mid() as f32 - row as f32) * pix_angle;
        for p in 0..px {
            // Off the middle row, a pixel nobody reads shows the background.
            if row != eye.mid() {
                if let Some(need) = need {
                    if !need.get(eye.slot(p, row)).copied().unwrap_or(true) {
                        let slot = eye.slot(p, row);
                        out[slot * 3..slot * 3 + 3].copy_from_slice(&bg);
                        continue;
                    }
                }
            }
            let mut sum = [0.0f32; 3];
            for k in p * SUB_RAYS..(p + 1) * SUB_RAYS {
                // Background: plain, or the panorama in this direction (one
                // panorama pixel per degree across, square pixels up).
                let back = match panorama {
                    Some(pano) => {
                        let theta = half - (k as f32 + 0.5) * step;
                        let az = (heading + theta).rem_euclid(TAU) / TAU;
                        let span = TAU * pano.height as f32 / pano.width as f32;
                        let g = pano.sample(1.0 - az, 0.5 - phi / span);
                        let m = cfg.panorama_mix.clamp(0.0, 1.0);
                        if m >= 1.0 {
                            [g; 3]
                        } else {
                            std::array::from_fn(|i| bg[i] + (g - bg[i]) * m)
                        }
                    }
                    None => bg,
                };
                let c = match hit[k] {
                    Some((u, w, rim, spot, photo, bright)) => {
                        // The middle row is exactly the 1D eye (every ray
                        // that hits shows the item; the spot by angle
                        // alone); other rows see the round disc.
                        let middle = row == eye.mid();
                        let v = if middle { 0.0 } else { phi / w };
                        let r2 = u * u + v * v;
                        if !middle && r2 > 1.0 {
                            back
                        } else {
                            let in_spot = if middle {
                                u.abs() < cfg.core_width
                            } else {
                                r2 < cw2
                            };
                            let mut col = match spot {
                                Some(sc) if in_spot => sc,
                                _ => rim,
                            };
                            let (ox, oy, pm, cm, al) = camo_off[k];
                            // Photos: the picture through the disc, blended
                            // with the item's own colours and spot.
                            if let (Some(kind), Some(pic)) =
                                (photo, photo.and_then(|kind| photos[kind as usize]))
                            {
                                // u grows to the left: mirror it so the
                                // photo is seen the right way round. A
                                // view (photo_views) zooms, shifts and
                                // mirrors it, from the item's own shade.
                                let (mut pu, mut pv) = (-u, v);
                                if cfg.photo_views > 0.0 {
                                    let (s0, s1) = (2.0 * ox - 1.0, 2.0 * oy - 1.0);
                                    let vw = cfg.photo_views;
                                    let z = 1.0 + 0.3 * vw * s0;
                                    // Mirrored too, more often as views
                                    // grow (half the items at 1).
                                    if s0 * s1 < vw - 1.0 {
                                        pu = -pu;
                                    }
                                    pu = pu / z + 0.4 * vw * s1;
                                    pv = pv / z + 0.4 * vw * s0 * s1;
                                }
                                let mut g = pic.disc_sample(pu, pv);
                                if al >= 0.0 {
                                    // Likeness: the cup slides towards the
                                    // cat's greys; until then the cat is
                                    // brighter and the cup darker.
                                    if kind == 1 {
                                        if let Some(sg) = same_greys {
                                            g += (sg.disc_sample(pu, pv) - g) * al;
                                        }
                                    }
                                    let shift = 0.25 * (1.0 - al);
                                    g = (g + if kind == 0 { shift } else { -shift })
                                        .clamp(0.0, 1.0);
                                }
                                let ph = fade(g, bright);
                                let m = pm.clamp(0.0, 1.0);
                                col = std::array::from_fn(|i| col[i] * (1.0 - m) + ph[i] * m);
                            }
                            // Camouflage: a patch of the panorama, 32
                            // panorama pixels (degrees) square, at the
                            // item's own place in it; no haze (the wall has
                            // none).
                            if cm > 0.0 {
                                if let Some(pano) = panorama {
                                    let pw = 32.0 / pano.width as f32;
                                    let phh = (32.0 / pano.height as f32).min(1.0);
                                    let sx = (ox + (1.0 - u.clamp(-1.0, 1.0)) * 0.5 * pw)
                                        .rem_euclid(1.0);
                                    let sy =
                                        oy * (1.0 - phh) + (1.0 - v.clamp(-1.0, 1.0)) * 0.5 * phh;
                                    let g = pano.sample(sx, sy);
                                    let m = cm.min(1.0);
                                    col = std::array::from_fn(|i| col[i] * (1.0 - m) + g * m);
                                }
                            }
                            col
                        }
                    }
                    None => back,
                };
                for i in 0..3 {
                    sum[i] += c[i];
                }
            }
            let slot = eye.slot(p, row);
            for i in 0..3 {
                out[slot * 3 + i] = sum[i] / SUB_RAYS as f32;
            }
        }
    }
    (checked, drawn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_box_sees_the_same() {
        let mut rng = Rng::new(5);
        for level in [1u8, 20] {
            let mut cfg = Config::at_level(level);
            cfg.retina_rows = 3;
            let food: Vec<Food> = (0..400)
                .map(|_| Food {
                    x: rng.range(0.0, cfg.width),
                    y: rng.range(0.0, cfg.height),
                    vx: 0.0,
                    vy: 0.0,
                    kind: rng.below(2) as u8,
                    shade: [rng.range(-1.0, 1.0), 0.0, 0.0],
                    ..Food::default()
                })
                .collect();
            let rocks: Vec<Rock> = (0..40)
                .map(|_| Rock {
                    x: rng.range(0.0, cfg.width),
                    y: rng.range(0.0, cfg.height),
                    shade: [0.0; 3],
                })
                .collect();
            let cell = cfg.eye_range / 3.0;
            let fg = FoodGrid::build(food.iter().map(|f| (f.x, f.y)), cfg.width, cfg.height, cell);
            let rg = FoodGrid::build(
                rocks.iter().map(|r| (r.x, r.y)),
                cfg.width,
                cfg.height,
                cell,
            );
            let pos: Vec<(f32, f32)> = food.iter().map(|f| (f.x, f.y)).collect();
            let scene = Scene {
                food_pos: &pos,
                food: &food,
                rocks: &rocks,
                food_grid: &fg,
                rock_grid: &rg,
            };
            let eye = Eye::new(cfg.retina_pixels.min(MAX_RAYS / SUB_RAYS), cfg.retina_rows);
            let mut fewer = 0;
            for half in [0.3f32, 1.05, 2.0, 3.5] {
                cfg.eye_half_fov = half;
                for _ in 0..300 {
                    let (x, y, h) = (
                        rng.range(0.0, cfg.width),
                        rng.range(0.0, cfg.height),
                        rng.range(-7.0, 7.0),
                    );
                    let mut a = vec![0.0; eye.pixels() * 3];
                    let mut b = a.clone();
                    let (ca, da) = render_retina_scan(
                        x,
                        y,
                        h,
                        &scene,
                        &cfg,
                        eye,
                        &mut a,
                        &mut Vec::new(),
                        false,
                        None,
                    );
                    let (cb, db) = render_retina_scan(
                        x,
                        y,
                        h,
                        &scene,
                        &cfg,
                        eye,
                        &mut b,
                        &mut Vec::new(),
                        true,
                        None,
                    );
                    assert_eq!(a, b, "level {level}, half {half}");
                    assert!(ca <= cb && da <= db);
                    fewer += (ca < cb) as u32;
                }
            }
            assert!(fewer > 500, "the view box should skip items ({fewer})");
        }
    }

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
    fn random_newcomers_only_before_a_lineage_takes_hold() {
        let cfg = Config {
            initial_population: 20,
            min_population: 20,
            reseed_random_share: 1.0,
            ..Config::default()
        };
        let mut w = World::new(cfg, 3);
        assert_eq!(w.stats.founders_until, 20);
        // Early on, every newcomer may be random (the starting 20 count
        // as random newcomers too).
        w.agents.truncate(10);
        w.step();
        assert_eq!(w.stats.reseeds - w.stats.reseed_copies, 30);
        // Once enough births happened, only survivors are copied…
        w.stats.births_total = RANDOM_NEWCOMERS_UNTIL_BIRTHS;
        let random_before = w.stats.reseeds - w.stats.reseed_copies;
        w.agents.truncate(10);
        w.step();
        assert_eq!(w.stats.reseeds - w.stats.reseed_copies, random_before);
        assert!(w.agents.iter().all(|a| a.founder <= 30));
        // …unless nobody is left.
        w.agents.clear();
        w.step();
        assert_eq!(w.agents.len(), 20);
        let s = w.snapshot();
        assert_eq!(s.newcomer_lineage_share, 1.0);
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

    fn test_agent(cfg: &Config) -> Agent {
        let mut rng = Rng::new(1);
        let g = Genome::random(&mut rng, cfg.retina_pixels);
        let brain = Brain::develop(&g, cfg.eye(), &mut rng);
        Agent {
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
            last_sensors: Vec::new(),
            motion: MotionEye::default(),
            last_heading: 0.0,
            sense_rows: 0,
            eye_checked: 0,
            eye_drawn: 0,
            seen: Vec::new(),
            eye_need: Vec::new(),
            bite_wait: 0,
            last_bite: None,
        }
    }

    fn look(cfg: &Config, food: Vec<Food>, rocks: Vec<Rock>) -> Vec<f32> {
        let mut agent = test_agent(cfg);
        let fg = FoodGrid::build(
            food.iter().map(|f| (f.x, f.y)),
            cfg.width,
            cfg.height,
            cfg.eye_range,
        );
        let rg = FoodGrid::build(
            rocks.iter().map(|r| (r.x, r.y)),
            cfg.width,
            cfg.height,
            cfg.eye_range,
        );
        let pos: Vec<(f32, f32)> = food.iter().map(|f| (f.x, f.y)).collect();
        let scene = Scene {
            food_pos: &pos,
            food: &food,
            rocks: &rocks,
            food_grid: &fg,
            rock_grid: &rg,
        };
        sense(&mut agent, &scene, cfg, true);
        // Body and retina only (the motion cells have their own tests).
        let mut s = agent.last_sensors;
        s.truncate(crate::genome::n_inputs(cfg.eye().pixels()));
        s
    }

    fn item(x: f32, y: f32, kind: u8) -> Food {
        Food {
            x,
            y,
            vx: 0.0,
            vy: 0.0,
            kind,
            shade: [0.0; 3],
            ..Food::default()
        }
    }

    /// Brightest pixel of a channel.
    fn brightest(s: &[f32], ch: usize) -> usize {
        let px = (s.len() - N_BODY) / 3;
        (0..px)
            .max_by(|&a, &b| s[N_BODY + a * 3 + ch].total_cmp(&s[N_BODY + b * 3 + ch]))
            .unwrap()
    }

    #[test]
    fn grey_levels_see_brightness_against_the_ground() {
        let mut cfg = Config::at_level(7);
        cfg.retina_noise = 0.0;
        cfg.colour_jitter = 0.0;
        let px = cfg.retina_pixels;
        // Every pixel shows one brightness on all three channels.
        let s = look(&cfg, vec![item(130.0, 100.0, 0)], vec![]);
        for p in 0..px {
            let q = &s[N_BODY + p * 3..N_BODY + p * 3 + 3];
            assert!(q[0] == q[1] && q[1] == q[2], "pixel {p}: {q:?}");
        }
        // Light food stays lighter than the ground even far away, and dark
        // food darker: items fade into the ground's grey.
        let mid = N_BODY + (px / 2) * 3;
        for (dist, kind, lighter) in [
            (10.0, 0, true),
            (55.0, 0, true),
            (10.0, 1, false),
            (55.0, 1, false),
        ] {
            let s = look(&cfg, vec![item(100.0 + dist, 100.0, kind)], vec![]);
            let v = s[mid].max(s[mid - 3]);
            let v = if lighter { v } else { s[mid].min(s[mid - 3]) };
            assert_eq!(v > 0.5, lighter, "kind {kind} at {dist}: {v}");
        }
        // Nothing in sight: the ground's grey.
        let s = look(&cfg, vec![item(300.0, 300.0, 0)], vec![]);
        assert!(s[N_BODY..].iter().all(|v| (v - 0.5).abs() < 1e-6));
    }

    #[test]
    fn children_stay_put_and_do_not_eat() {
        let mut w = World::new(Config::at_level(1), 4);
        for a in w.agents.iter_mut() {
            a.genome.childhood = 200.0;
            a.age = 0;
        }
        let start: std::collections::HashMap<u64, (f32, f32)> =
            w.agents.iter().map(|a| (a.id, (a.x, a.y))).collect();
        for _ in 0..100 {
            w.step();
        }
        let mut kids = 0;
        for a in &w.agents {
            if let Some(&(x, y)) = start.get(&a.id) {
                kids += 1;
                assert_eq!(a.speed, 0.0);
                assert!(
                    (a.x - x).abs() < 1e-3 && (a.y - y).abs() < 1e-3,
                    "a child moved"
                );
            }
        }
        assert!(kids > 0);
        assert_eq!(w.stats.window.ate_good + w.stats.window.ate_bad, 0);
    }

    #[test]
    fn left_food_lights_left_pixels() {
        let cfg = Config::default();
        let px = cfg.retina_pixels;
        // Heading 0 = +x. Food at +y is counter-clockwise = left = pixel 0 side.
        let s = look(&cfg, vec![item(120.0, 125.0, 1)], vec![]);
        assert_eq!(s.len(), crate::genome::n_inputs(px));
        let p = brightest(&s, 2);
        assert!(p < px / 2, "blue item on the left, brightest pixel {p}");
        assert!(s[N_BODY + p * 3 + 2] > 0.3);
        // Straight ahead lands in the middle; red channel for kind A.
        let s = look(&cfg, vec![item(130.0, 100.0, 0)], vec![]);
        let p = brightest(&s, 0);
        assert!((px / 2 - 1..=px / 2).contains(&p), "{p}");
        // Nothing in sight: only background.
        let s = look(&cfg, vec![item(300.0, 300.0, 0)], vec![]);
        assert!(s[N_BODY..].iter().all(|v| *v <= 0.1));
    }

    #[test]
    fn near_hides_far_and_bands_show_up_close() {
        let cfg = Config::at_level(5);
        // A rock in front hides a food item behind it.
        let rock = Rock {
            x: 115.0,
            y: 100.0,
            shade: [0.0; 3],
        };
        let alone = look(&cfg, vec![item(140.0, 100.0, 0)], vec![]);
        let hidden = look(&cfg, vec![item(140.0, 100.0, 0)], vec![rock]);
        let mid = N_BODY + (cfg.retina_pixels / 2) * 3;
        assert_ne!(alone[mid], hidden[mid]);
        // Up close, a banded item is dark in the middle, bright at the sides.
        let s = look(&cfg, vec![item(108.0, 100.0, 1)], vec![]);
        let px = cfg.retina_pixels;
        let row: Vec<f32> = (0..px).map(|p| s[N_BODY + p * 3]).collect();
        let centre = row[px / 2].min(row[px / 2 - 1]);
        let side = row.iter().cloned().fold(0.0, f32::max);
        assert!(side > 2.0 * centre, "{row:?}");
        let plain = look(&cfg, vec![item(108.0, 100.0, 0)], vec![]);
        assert!(plain[N_BODY + (px / 2) * 3] > 2.0 * centre);
    }

    #[test]
    fn shape_ladder_takes_small_steps() {
        // From level 9 to 16 the spotted kind's average grey (rim and spot
        // together) moves towards the plain kind's until they are equal,
        // and the pattern can be seen from less and less far, never closer
        // than eating.
        let average = |c: &Config| {
            let rim = c.colour_b[0];
            rim * (1.0 - c.core_width) + rim * c.core_darkness * c.core_width
        };
        let mut prev: Option<(f32, f32)> = None;
        for level in 9..=16 {
            let c = Config::at_level(level);
            assert!(c.greyscale && c.banded_b && c.colour_b[0] <= 1.0);
            let gap = (c.colour_a[0] - average(&c)).abs();
            let range = pattern_range(&c);
            assert!(range > c.eat_radius, "level {level}: {range}");
            if let Some((g0, r0)) = prev {
                assert!(gap <= g0 + 1e-6 && range <= r0, "level {level}");
            }
            if level >= 14 {
                assert!(gap < 1e-5, "level {level}: same average grey");
            }
            prev = Some((gap, range));
        }
        assert_eq!(pattern_range(&Config::at_level(8)), 0.0);
    }

    #[test]
    fn every_level_has_its_own_name() {
        use crate::config::{level_info, MAX_LEVEL};
        let names: std::collections::HashSet<&str> =
            (1..=MAX_LEVEL).map(|l| level_info(l).0).collect();
        assert_eq!(names.len(), MAX_LEVEL as usize);
    }

    #[test]
    fn inside_out_leaves_no_one_pixel_cue() {
        // Levels 17–20: the one-pixel cue shrinks to nothing; at 20 both
        // kinds show the same greys in equal shares.
        let mut prev = f32::INFINITY;
        for level in 17..=20 {
            let c = Config::at_level(level);
            let cue = one_pixel_cue(&c);
            assert!(cue < prev, "level {level}: {cue} >= {prev}");
            assert!(pattern_range(&c) > c.eat_radius);
            prev = cue;
        }
        assert!(prev < 1e-4, "level 20 still has a one-pixel cue: {prev}");
        assert!(one_pixel_cue(&Config::at_level(14)) > 0.1, "dark spot cue");
        assert_eq!(one_pixel_cue(&Config::at_level(1)).max(0.0) > 0.0, true);
        // Up close, food at level 20 is dark at the sides, bright in the
        // middle; poison the other way round.
        let mut cfg = Config::at_level(20);
        cfg.retina_noise = 0.0;
        cfg.colour_jitter = 0.0;
        let mid = N_BODY + (cfg.retina_pixels / 2) * 3;
        let edge = N_BODY + (cfg.retina_pixels / 2 - 3) * 3;
        let food = look(&cfg, vec![item(110.0, 100.0, 0)], vec![]);
        let poison = look(&cfg, vec![item(110.0, 100.0, 1)], vec![]);
        assert!(food[mid] > food[edge] && poison[mid] < poison[edge]);
    }

    #[test]
    fn rows_see_above_and_below_near_items_only() {
        let mut cfg = Config::at_level(20);
        cfg.retina_noise = 0.0;
        cfg.colour_jitter = 0.0;
        let flat = look(&cfg, vec![item(110.0, 100.0, 1)], vec![]);
        cfg.retina_rows = 3;
        let eye = cfg.eye();
        let near = look(&cfg, vec![item(110.0, 100.0, 1)], vec![]);
        let far = look(&cfg, vec![item(150.0, 100.0, 1)], vec![]);
        assert_eq!(near.len(), N_BODY + eye.pixels() * 3);
        // The middle row is the 1D eye, exactly.
        assert_eq!(&near[..N_BODY + 12 * 3], &flat[..]);
        let at = |s: &[f32], col: usize, row: usize| s[N_BODY + eye.slot(col, row) * 3];
        let mid = eye.cols / 2;
        // A near item fills the rows above and below; a far one does not.
        assert!((at(&near, mid, 0) - 0.5).abs() > 0.1 && (at(&near, mid, 2) - 0.5).abs() > 0.1);
        assert!((at(&far, mid, 0) - 0.5).abs() < 1e-6 && (at(&far, mid, 1) - 0.5).abs() > 0.05);
    }

    #[test]
    fn decoys_wear_the_other_pattern_and_keep_their_photo() {
        // Pattern only: a decoy cat looks exactly like an honest cup.
        let mut cfg = Config::at_level(27);
        cfg.retina_noise = 0.0;
        cfg.colour_jitter = 0.0;
        cfg.photo_mix = 0.0;
        let decoy = Food {
            decoy: true,
            ..item(108.0, 100.0, 0)
        };
        let cup = look(&cfg, vec![item(108.0, 100.0, 1)], vec![]);
        assert_eq!(look(&cfg, vec![decoy.clone()], vec![]), cup);
        // All photo: the decoy is just the cat again.
        cfg.photo_mix = 1.0;
        let cat = look(&cfg, vec![item(108.0, 100.0, 0)], vec![]);
        assert_eq!(look(&cfg, vec![decoy], vec![]), cat);
        // The ladder: decoys grow to half, then the photo takes over.
        let swaps: Vec<f32> = (27..=31)
            .map(|l| Config::at_level(l).pattern_swap)
            .collect();
        assert!(swaps.windows(2).all(|w| w[0] <= w[1]) && swaps[3] == 0.5);
    }

    #[test]
    fn poison_sways_food_glides() {
        let cfg = Config::at_level(36);
        let w = World::new(cfg.clone(), 4);
        assert!(w
            .food
            .iter()
            .all(|f| !f.still && (f.vx != 0.0 || f.vy != 0.0)));
        for f in &w.food {
            // Seen positions over one sway.
            let offs: Vec<f32> = (0..12u64)
                .map(|t| {
                    let (x, y) = seen_pos(&cfg, f, t);
                    let (dx, dy) = (
                        wrap_delta(x - f.x, cfg.width),
                        wrap_delta(y - f.y, cfg.height),
                    );
                    (dx * dx + dy * dy).sqrt()
                })
                .collect();
            let most = offs.iter().cloned().fold(0.0, f32::max);
            if f.kind == 1 {
                assert!(
                    most > 0.8 * cfg.wobble_b && most <= cfg.wobble_b + 1e-3,
                    "{offs:?}"
                );
            } else {
                assert_eq!(most, 0.0);
            }
        }
        // Same grey at 36; half still at 32.
        assert_eq!(cfg.colour_a, cfg.colour_b);
        let w32 = World::new(Config::at_level(32), 4);
        let still = w32.food.iter().filter(|f| f.still).count() as f32 / w32.food.len() as f32;
        assert!((0.35..0.65).contains(&still), "{still}");
    }

    #[test]
    fn a_bite_that_outlines_the_item_pays_most() {
        let mut cfg = Config::at_level(40);
        cfg.retina_noise = 0.0;
        let food = vec![item(115.0, 100.0, 0)];
        let fg = FoodGrid::build(
            food.iter().map(|f| (f.x, f.y)),
            cfg.width,
            cfg.height,
            cfg.eye_range,
        );
        let rg = FoodGrid::build(std::iter::empty(), cfg.width, cfg.height, cfg.eye_range);
        let pos: Vec<(f32, f32)> = food.iter().map(|f| (f.x, f.y)).collect();
        let scene = Scene {
            food_pos: &pos,
            food: &food,
            rocks: &[],
            food_grid: &fg,
            rock_grid: &rg,
        };
        let mut a = test_agent(&cfg);
        sense(&mut a, &scene, &cfg, true);
        let object: Vec<bool> = a.seen.iter().map(|s| s.is_some()).collect();
        let n = object.iter().filter(|o| **o).count();
        assert!(
            n >= 3 && n < object.len(),
            "the item fills some columns: {object:?}"
        );
        let try_bite = |mouth: Vec<f32>, cfg: &Config| -> Option<Bite> {
            let mut b = a.clone();
            b.energy = 100.0;
            let mut eaten = vec![false; food.len()];
            let mut left = vec![1.0; food.len()];
            bite(&mut b, &mouth, cfg, &food, &mut eaten, &mut left, 0).map(|x| {
                assert!(eaten[0] == (x.iou() > 0.95));
                assert!((left[0] - (1.0 - x.iou())).abs() < 1e-6);
                x
            })
        };
        let on = |cols: &dyn Fn(usize) -> bool| -> Vec<f32> {
            (0..object.len())
                .map(|c| if cols(c) { 0.3 } else { 0.0 })
                .collect()
        };
        // Exactly the item: IoU 1, full value, no cost.
        let exact = try_bite(on(&|c| object[c]), &cfg).unwrap();
        assert_eq!(exact.iou(), 1.0);
        assert_eq!((exact.energy, exact.cost), (cfg.food_energy, 0.0));
        // Everything: lower IoU, and the background costs.
        let all = try_bite(on(&|_| true), &cfg).unwrap();
        assert!(all.iou() < 0.9 && all.cost > 0.0 && all.energy < exact.energy);
        // Only background: nothing eaten, nothing gained.
        let miss = try_bite(on(&|c| !object[c]), &cfg).unwrap();
        assert_eq!((miss.inter, miss.energy), (0, 0.0));
        // A quiet mouth does not bite.
        assert!(try_bite(on(&|_| false), &cfg).is_none());
        // Too far: a bite at nothing.
        cfg.bite_range = 5.0;
        assert!(try_bite(on(&|c| object[c]), &cfg).is_none());
    }

    #[test]
    fn camouflage_hides_still_items_in_the_wall() {
        let mut cfg = Config::at_level(42);
        cfg.retina_noise = 0.0;
        assert_eq!(cfg.camo, [true, false]);
        let px = cfg.retina_pixels;
        let empty = look(&cfg, vec![], vec![]);
        let mut camo_item = item(122.0, 100.0, 0);
        camo_item.shade = [0.3, -0.2, 0.0];
        let camo = look(&cfg, vec![camo_item.clone()], vec![]);
        let plain = look(&cfg, vec![item(122.0, 100.0, 1)], vec![]);
        // Mean change over the eye, against the empty wall.
        let gap = |s: &[f32]| -> f32 {
            (0..px)
                .map(|p| (s[N_BODY + p * 3] - empty[N_BODY + p * 3]).abs())
                .sum::<f32>()
                / px as f32
        };
        let (gc, gp) = (gap(&camo), gap(&plain));
        assert!(gc > 0.0, "a camouflaged item is drawn");
        assert!(gc < 0.6 * gp, "camouflage {gc} vs plain {gp}");
        // The patch is the item's own: it moves with the item.
        let mut moved = camo_item.clone();
        moved.y += 2.0;
        let m = look(&cfg, vec![moved], vec![]);
        assert!(m.iter().zip(&camo).any(|(a, b)| (a - b).abs() > 0.02));
        // Level 43 hides both kinds; 44 adds bites.
        assert_eq!(Config::at_level(43).camo, [true, true]);
        assert!(Config::at_level(43).wobble_b > 0.0);
        assert!(Config::at_level(44).bite_range > 0.0);
        eprintln!("camouflage gap {gc:.3}, plain {gp:.3}");
    }

    #[test]
    fn dials_vary_across_the_map_and_auto_moves_them() {
        use crate::config::{Dial, Dials};
        let mut cfg = Config::with_dials(Dials {
            shape: 0.5,
            ..Dials::default()
        });
        cfg.dial_spread = 0.6;
        cfg.initial_population = 10;
        let w = World::new(cfg, 3);
        // Items on the right lean harder: their greys are further along
        // the ladder (kind A's rim darkens towards level 20's).
        let (mut left, mut right) = (Vec::new(), Vec::new());
        for f in w.food.iter().filter(|f| f.kind == 0 && !f.decoy) {
            let g = crate::world::item_look(&w.cfg, f).unwrap().kinds[0];
            if f.x < 100.0 {
                left.push(f.lean);
            } else if f.x > 500.0 {
                right.push(f.lean);
            }
            assert!((f.lean - lean_at(&w.cfg, f.x)).abs() < 1e-6);
            let _ = g;
        }
        assert!(left.iter().all(|&l| l < -0.15) && right.iter().all(|&l| l > 0.15));
        let easy = crate::config::ItemLook::at(&w.cfg.dials.unwrap().leaned(-0.3));
        let hard = crate::config::ItemLook::at(&w.cfg.dials.unwrap().leaned(0.3));
        assert_ne!(easy.kinds, hard.kinds);
        // Auto level's step: the frontier dial one step up, and back.
        let mut w = w;
        let before = w.cfg.dials.unwrap();
        w.dials_before = Some(before);
        let mut up = before;
        up.set(Dial::Shape, before.shape + crate::config::DIAL_STEP);
        w.set_dials(up);
        assert!((w.cfg.dials.unwrap().shape - 0.55).abs() < 1e-6);
        assert_eq!(w.cfg.level, up.position());
        // Saves keep the dials and the items' lean.
        let back = World::from_json(&w.to_json()).unwrap();
        assert_eq!(back.cfg.dials, w.cfg.dials);
        assert_eq!(back.food[0].lean, w.food[0].lean);
    }

    #[test]
    fn photo_likeness_moves_the_cue_into_the_picture() {
        use crate::config::Dials;
        let at = |alike: f32| {
            let mut c = Config::with_dials(Dials {
                shape: 1.0,
                photo: 1.0,
                alike,
                ..Dials::default()
            });
            c.retina_noise = 0.0;
            c
        };
        // The one-pixel cue shrinks as the photos grow alike, to the old
        // level 25's (the cup with the cat's exact greys: none).
        let cues: Vec<f32> = [0.0, 0.5, 1.0]
            .iter()
            .map(|&a| one_pixel_cue(&at(a)))
            .collect();
        assert!(cues[0] > cues[1] && cues[1] > cues[2], "{cues:?}");
        assert!(cues[2] < 1e-6 && cues[0] > 0.2, "{cues:?}");
        // On the eye: the cat looks brighter than the cup at 0.
        let mean = |s: &[f32]| s[N_BODY..].iter().sum::<f32>();
        let c0 = at(0.0);
        let (cat, cup) = (
            look(&c0, vec![item(108.0, 100.0, 0)], vec![]),
            look(&c0, vec![item(108.0, 100.0, 1)], vec![]),
        );
        assert!(mean(&cat) > mean(&cup) + 0.5);
        // Views: two items with different shades show the photo differently.
        let mut c = at(1.0);
        c.photo_views = 1.0;
        let mut a = item(108.0, 100.0, 0);
        a.shade = [0.8, 0.6, 0.0];
        let mut b = item(108.0, 100.0, 0);
        b.shade = [-0.8, 0.6, 0.0];
        let (va, vb) = (look(&c, vec![a], vec![]), look(&c, vec![b], vec![]));
        assert!(va.iter().zip(&vb).any(|(x, y)| (x - y).abs() > 0.02));
    }

    #[test]
    #[ignore]
    fn photo_separability_probe() {
        use crate::config::Dials;
        for (px, rows) in [
            (12usize, 1usize),
            (12, 5),
            (12, 9),
            (24, 1),
            (48, 1),
            (24, 5),
            (48, 9),
        ] {
            for d in [8.0f32, 15.0, 25.0, 40.0] {
                let mut c = Config::with_dials(Dials {
                    shape: 1.0,
                    photo: 1.0,
                    alike: 1.0,
                    ..Dials::default()
                });
                c.retina_noise = 0.0;
                c.retina_pixels = px;
                c.retina_rows = rows;
                let cat = look(&c, vec![item(100.0 + d, 100.0, 0)], vec![]);
                let cup = look(&c, vec![item(100.0 + d, 100.0, 1)], vec![]);
                let diff: Vec<f32> = cat
                    .iter()
                    .zip(&cup)
                    .skip(N_BODY)
                    .step_by(3)
                    .map(|(a, b)| (a - b).abs())
                    .collect();
                let max = diff.iter().cloned().fold(0.0f32, f32::max);
                let big = diff.iter().filter(|&&x| x > 0.06).count();
                eprintln!("eye {px}x{rows} dist {d}: max pixel diff {max:.3}, pixels differing by >2 noise sd: {big}");
            }
        }
    }

    #[test]
    fn a_2d_eye_draws_what_the_brain_reads_the_same() {
        use crate::config::Dials;
        let mut cfg = Config::with_dials(Dials {
            shape: 1.0,
            photo: 1.0,
            alike: 0.5,
            motion: 0.5,
            camo: 0.5,
            ..Dials::default()
        });
        cfg.retina_pixels = 24;
        cfg.retina_rows = 5;
        cfg.initial_population = 30;
        let mut w = World::new(cfg, 9);
        for _ in 0..300 {
            w.step();
        }
        let cfg = w.cfg.clone();
        let cell = cfg.eye_range;
        let food_pos: Vec<(f32, f32)> = w.food.iter().map(|f| seen_pos(&cfg, f, w.tick)).collect();
        let grid = FoodGrid::build(food_pos.iter().copied(), cfg.width, cfg.height, cell);
        let rock_grid = FoodGrid::build(
            w.rocks.iter().map(|r| (r.x, r.y)),
            cfg.width,
            cfg.height,
            cell,
        );
        let scene = Scene {
            food_pos: &food_pos,
            food: &w.food,
            rocks: &w.rocks,
            food_grid: &grid,
            rock_grid: &rock_grid,
        };
        let eye = cfg.eye();
        let mut skipped = 0;
        for a in &w.agents {
            let (mut full, mut part) = (a.clone(), a.clone());
            sense(&mut full, &scene, &cfg, true);
            sense(&mut part, &scene, &cfg, false);
            for &(_, input) in &a.brain.sensor_neurons {
                let i = input as usize;
                assert_eq!(
                    full.last_sensors.get(i),
                    part.last_sensors.get(i),
                    "input {i}"
                );
            }
            // The middle row (motion cells, mouths) is always drawn.
            for p in 0..eye.cols {
                let i = N_BODY + eye.slot(p, eye.mid()) * 3;
                assert_eq!(full.last_sensors[i], part.last_sensors[i]);
            }
            assert_eq!(
                full.last_sensors[N_BODY + eye.pixels() * 3..],
                part.last_sensors[N_BODY + eye.pixels() * 3..]
            );
            assert_eq!(full.seen, part.seen);
            skipped += part.eye_need.iter().filter(|n| !**n).count();
        }
        assert!(skipped > 0, "some pixels off the middle row are not read");
    }

    #[test]
    fn auto_puts_agents_back_on_a_collapse() {
        use crate::auto::Action;
        use crate::config::Dials;
        let mut cfg = Config::with_dials(Dials {
            shape: 1.0,
            photo: 1.0,
            ..Dials::default()
        });
        cfg.initial_population = 20;
        let mut w = World::new(cfg, 5);
        let ids: Vec<u64> = w.agents.iter().map(|a| a.id).collect();
        let before = w.cfg.dials.unwrap();
        w.apply_auto(Action::Up(0));
        assert_ne!(w.cfg.dials.unwrap(), before);
        assert!(w.checkpoint.is_some());
        // The step "collapses": everyone dies, then auto goes back.
        w.agents.clear();
        w.apply_auto(Action::Down(0));
        assert_eq!(w.cfg.dials.unwrap(), before);
        assert_eq!(w.agents.iter().map(|a| a.id).collect::<Vec<_>>(), ids);
        assert_eq!(w.auto.rollbacks, 1);
        assert_eq!(w.snapshot().auto_rollbacks, 1);
        // A second "down" with no copy left changes no agents.
        w.agents.truncate(3);
        w.apply_auto(Action::Down(0));
        assert_eq!(w.agents.len(), 3);
        assert_eq!(w.auto.rollbacks, 1);
    }

    #[test]
    fn auto_puts_agents_back_on_numbered_levels_too() {
        use crate::auto::Action;
        let mut cfg = Config::at_level(7);
        cfg.initial_population = 12;
        let mut w = World::new(cfg, 3);
        let n = w.agents.len();
        w.apply_auto(Action::Up(8));
        assert_eq!(w.cfg.level, 8);
        w.agents.truncate(2);
        w.apply_auto(Action::Down(7));
        assert_eq!(w.cfg.level, 7);
        assert_eq!(w.agents.len(), n);
    }

    #[test]
    fn photo_levels_show_photos_and_a_panorama() {
        let mut cfg = Config::at_level(24);
        cfg.retina_noise = 0.0;
        let cat = look(&cfg, vec![item(108.0, 100.0, 0)], vec![]);
        let cup = look(&cfg, vec![item(108.0, 100.0, 1)], vec![]);
        let mid = cfg.retina_pixels / 2;
        let row =
            |s: &[f32]| -> Vec<f32> { (mid - 3..mid + 3).map(|p| s[N_BODY + p * 3]).collect() };
        let (c, k) = (row(&cat), row(&cup));
        assert!(
            c.iter().any(|v| (v - c[0]).abs() > 0.02),
            "a photo is not flat: {c:?}"
        );
        assert!(
            c.iter().zip(&k).any(|(a, b)| (a - b).abs() > 0.05),
            "cat vs cup"
        );
        // One-pixel cue: the raw photos differ, the same-grey ones do not.
        assert!(one_pixel_cue(&Config::at_level(24)) > 0.02);
        assert!(one_pixel_cue(&Config::at_level(25)) < 1e-6);
        // The ladder: a level-20 pattern turns into the photo step by step.
        let mut prev = Config::at_level(20);
        prev.retina_noise = 0.0;
        prev.colour_jitter = 0.0;
        let mut last = look(&prev, vec![item(108.0, 100.0, 0)], vec![]);
        let mut gaps = Vec::new();
        for level in 21..=24 {
            let mut c = Config::at_level(level);
            c.retina_noise = 0.0;
            c.colour_jitter = 0.0;
            let s = look(&c, vec![item(108.0, 100.0, 0)], vec![]);
            gaps.push(s.iter().zip(&last).map(|(a, b)| (a - b).abs()).sum::<f32>());
            last = s;
        }
        let first = gaps[0];
        assert!(
            first > 0.0 && gaps.iter().all(|g| (g - first).abs() < first * 0.2),
            "{gaps:?}"
        );
        // Panorama: with nothing in sight the eye sees bricks.
        let mut cfg = Config::at_level(26);
        cfg.retina_noise = 0.0;
        let empty = look(&cfg, vec![item(300.0, 300.0, 0)], vec![]);
        let px: Vec<f32> = (0..cfg.retina_pixels)
            .map(|p| empty[N_BODY + p * 3])
            .collect();
        assert!(
            px.iter().any(|v| (v - px[0]).abs() > 0.02),
            "bricks: {px:?}"
        );
    }

    #[test]
    fn blind_pixels_see_only_the_background() {
        let mut cfg = Config::at_level(20);
        cfg.retina_noise = 0.0;
        let mid = cfg.retina_pixels / 2;
        cfg.blind_pixels = vec![mid as u16 - 1, mid as u16];
        let s = look(&cfg, vec![item(110.0, 100.0, 1)], vec![]);
        for p in [mid - 1, mid] {
            assert_eq!(s[N_BODY + p * 3], 0.5, "pixel {p} should be blind");
        }
        assert!(
            (s[N_BODY + (mid - 3) * 3] - 0.5).abs() > 0.1,
            "a seeing pixel"
        );
    }

    #[test]
    fn levels_change_the_world_not_the_agents() {
        let mut w = World::new(Config::at_level(1), 3);
        let ids: Vec<u64> = w.agents.iter().map(|a| a.id).collect();
        assert!(w.rocks.is_empty());
        w.set_level(4);
        assert!(w.rocks.is_empty());
        assert!(w.cfg.banded_b && w.cfg.colour_a == w.cfg.colour_b);
        w.set_level(5);
        assert_eq!(w.rocks.len(), w.cfg.rock_count);
        w.set_level(6);
        assert!(w.cfg.flip_period > 0);
        w.set_level(1);
        assert!(w.rocks.is_empty() && w.cfg.flip_period == 0);
        assert_eq!(ids, w.agents.iter().map(|a| a.id).collect::<Vec<_>>());
        for _ in 0..50 {
            w.step();
        }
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
            s.body_sensor_share,
            s.centre_share,
            s.inhibitory_sensor_share,
        ] {
            assert!(unit(v), "{v}");
        }
        let channels = s.red_share + s.green_share + s.blue_share;
        assert!(
            channels < 1e-6 || (channels - 1.0).abs() < 1e-3,
            "{channels}"
        );
        assert!(s.mean_retina_pixels <= w.cfg.retina_pixels as f32);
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
    /// Older files (no version) predate the retina and are not resumed.
    #[serde(default)]
    pub version: u32,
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
