//! World parameters: the only "levers" we are allowed to pull.
//!
//! Nothing in here says what an agent should do. It only sets the physics,
//! the costs and the food supply. Traits appear (or not) because they help
//! lineages leave more descendants under these conditions.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    // --- World ---
    pub width: f32,
    pub height: f32,
    /// Maximum number of food items in the world, half per colour (the world starts full).
    pub food_count: usize,
    /// New food items appearing per tick (until `food_count` is reached).
    /// This sets how many agents the world can feed: the carrying capacity.
    pub food_regrowth: f32,
    /// How fast food drifts around (units per tick).
    pub food_speed: f32,
    /// Energy gained by eating the edible colour.
    pub food_energy: f32,
    /// Energy change from eating the other colour (negative = poison).
    pub poison_energy: f32,
    /// Every `flip_period` ticks the edible colour swaps. 0 = never.
    /// This is the pressure that makes learning-within-life worth it.
    pub flip_period: u64,

    // --- What things look like (set by the level) ---
    /// Environment level (1..=MAX_LEVEL), raised by hand. See `apply_level`.
    pub level: u8,
    /// Base colour (RGB, 0..1) of food kind A and kind B.
    pub colour_a: [f32; 3],
    pub colour_b: [f32; 3],
    /// Each item's colour is shifted by up to this much per channel.
    pub colour_jitter: f32,
    /// Kind B has a dark core (a pattern, seen only up close).
    pub banded_b: bool,
    /// The core: its width as a share of the item's width, and how dark it
    /// is (its colour is multiplied by this).
    pub core_width: f32,
    pub core_darkness: f32,
    /// Kind A's middle (same width as the spot) has this colour. With a dark
    /// rim and a bright middle, kind A is kind B inside out: the same greys,
    /// in a different order.
    #[serde(default)]
    pub core_a: Option<[f32; 3]>,
    /// Eye patch: these retina pixels (0 = far left) always show the empty
    /// background. For probes: which part of the eye does a brain need?
    #[serde(default)]
    pub blind_pixels: Vec<u16>,
    /// Photos (see `photo`): kind A and kind B items show these photos
    /// (built-in names or custom photos) instead of their colours and spot.
    #[serde(default)]
    pub photo_a: Option<String>,
    #[serde(default)]
    pub photo_b: Option<String>,
    /// How much of an item with a photo is the photo (1) rather than its
    /// colours and spot (0): blends one into the other in small steps.
    #[serde(default = "one_f32")]
    pub photo_mix: f32,
    /// Decoys: this share of items show the other kind's colours and spot
    /// (their photo stays their own), so the pattern sometimes lies and
    /// the photo pays before the pattern fades.
    #[serde(default)]
    pub pattern_swap: f32,
    /// Share of items that drift (`food_speed`); the rest stay still.
    #[serde(default = "one_f32")]
    pub moving_share: f32,
    /// Wobble: kind-B items are seen swaying side to side across their
    /// course by up to this much (world units, a period of
    /// `WOBBLE_PERIOD` ticks); kind A glides straight. Only what the eyes
    /// see sways: both kinds travel the same paths, so neither is easier
    /// to bump into, and the kinds differ only in how they look moving.
    #[serde(default)]
    pub wobble_b: f32,
    /// Bites (mouth sheets, see `genome::Role::Mouth`): 0 = off. Up to this
    /// distance, a busy mouth bites the eye columns it covers; the item
    /// filling most of the middle row's columns is the target, and the
    /// bite pays food energy × IoU (bitten columns vs the item's columns),
    /// or poison × the share of the item bitten. Each bitten column that
    /// shows something else costs `bite_cost`.
    #[serde(default)]
    pub bite_range: f32,
    #[serde(default)]
    pub bite_cost: f32,
    /// Smoothed firing rate above which a mouth neuron's column is bitten.
    #[serde(default = "bite_threshold")]
    pub bite_threshold: f32,
    /// Share of the food's value (energy and dopamine) still given by
    /// touching an item (eating as before): lowered step by step so the
    /// mouth takes over.
    #[serde(default = "one_f32")]
    pub contact_share: f32,
    /// A 360° photo all around instead of the plain background.
    #[serde(default)]
    pub panorama: Option<String>,
    /// Camouflage per kind (A, B): items of that kind wear a patch of the
    /// panorama's own texture (each item its own patch), with no haze. Held
    /// still against the panorama they nearly vanish; moving, their texture
    /// moves together and the background's does not (common fate).
    #[serde(default)]
    pub camo: [bool; 2],
    /// Dials (see [`Dials`]): when set, the world's look and pressures come
    /// from five continuous settings instead of a numbered level, and
    /// `level` is just the dials' position (for auto level and the stats).
    #[serde(default)]
    pub dials: Option<Dials>,
    /// How much the dials vary across the map (0 = the same everywhere): an
    /// item is born `dial_spread` × (x / width − ½) dials harder or easier
    /// than the setting, on every dial in play. Easy on the left, hard on the
    /// right: lineages can creep towards harder ground when ready.
    #[serde(default)]
    pub dial_spread: f32,
    /// How much of the panorama shows behind things (1 = all of it, 0 = the
    /// plain background); dials fade it in with camouflage.
    #[serde(default = "one_f32")]
    pub panorama_mix: f32,
    /// Values set by hand that the dials would otherwise reset (poison,
    /// food, brain costs…): kept across every dial move, by name (see
    /// [`PINNABLE`]). Empty without dials.
    #[serde(default)]
    pub pins: Vec<(String, f32)>,
    /// Auto boosts in force with dials (each: brains 25% cheaper, food
    /// +25%), kept across dial moves; at most `auto::MAX_BOOSTS`.
    #[serde(default)]
    pub boosts: u32,
    /// The retina's motion cells (see `motion`) work. Off: they stay
    /// silent (a control: does a lineage use them?).
    #[serde(default = "yes")]
    pub motion_cells: bool,
    /// The evolved ABCD plasticity rule (`Genome::abcd_rate`) can work.
    /// Off: every agent's rule rate is held at 0 (a control: does the
    /// rule help?).
    #[serde(default = "yes")]
    pub abcd_rule: bool,
    /// Photo views: each item shows its photo its own way: zoomed in or out
    /// by up to 30%, shifted by up to 20% and mirrored, scaled by this (0 =
    /// every item shows the photo the same way). Towards the camera, where
    /// an object never looks the same twice.
    #[serde(default)]
    pub photo_views: f32,
    /// The world's own photos (e.g. added with `evobrain run --photo-a`).
    #[serde(default)]
    pub custom_photos: Vec<crate::photo::Photo>,
    /// Colour of empty space on the retina, and per-pixel noise on top.
    pub background: [f32; 3],
    /// Greyscale eyes: every pixel shows its brightness (luminance) on all
    /// three channels, so a sensor sees the same whichever channel it reads.
    pub greyscale: bool,
    /// Far items fade into the background (haze) instead of going dark, so
    /// "lighter than the background" stays true at any distance.
    pub fade_to_background: bool,
    pub retina_noise: f32,
    /// Rocks: inedible clutter that looks a bit like food.
    pub rock_count: usize,
    pub rock_radius: f32,
    pub rock_colour: [f32; 3],
    /// Visual radius of a food item.
    pub item_radius: f32,

    // --- Bodies ---
    /// Width of the retina in pixels (each with red, green, blue).
    pub retina_pixels: usize,
    /// Rows of the retina (odd; 1 = a 1D eye). Extra rows look above and
    /// below the middle one; the middle row stays where a 1D eye's pixels
    /// are, so brains keep working when rows change. See `genome::Eye`.
    #[serde(default = "one_row")]
    pub retina_rows: usize,
    pub eat_radius: f32,
    pub eye_range: f32,
    /// Half field of view, radians.
    pub eye_half_fov: f32,
    pub max_speed: f32,
    /// Radians per tick at full wheel difference.
    pub turn_rate: f32,
    pub start_energy: f32,
    pub max_energy: f32,
    pub max_age: u32,
    /// Lowest reproduction threshold a genome may evolve.
    pub min_repro_energy: f32,

    // --- Metabolic costs (per tick) ---
    pub base_cost: f32,
    pub neuron_cost: f32,
    pub synapse_cost: f32,
    pub spike_cost: f32,
    /// Cost per unit of speed.
    pub move_cost: f32,

    // --- Population (compute safety only) ---
    pub initial_population: usize,
    /// Hard cap so a phone does not melt. Births are blocked above it.
    pub max_population: usize,
    /// If the population drops below this, random newcomers are added
    /// (counted in stats as "reseeds"; a self-sustaining lineage needs none).
    pub min_population: usize,
    /// Share of those newcomers that are fully random. The rest are mutated
    /// copies of random survivors (any living agent, picked uniformly: no
    /// score), so a refill keeps what the population has already found.
    /// With nobody alive, newcomers are always random.
    pub reseed_random_share: f32,
    /// Hard cap on neurons per brain.
    pub max_neurons: usize,

    // --- Brain timing ---
    /// Ticks between structural plasticity passes (synapse growth / pruning).
    pub structural_period: u32,
    /// Dopamine decay per tick (0..1).
    pub dopamine_decay: f32,

    // --- Auto level (see `auto`) ---
    /// Raise the level by itself once the population has settled (and step
    /// back down if the new level makes it collapse).
    #[serde(default)]
    pub auto_level: bool,
    /// When the population is settled but stuck below
    /// `auto_min_selectivity`, make brains cheaper and food more plentiful
    /// (see `auto::boost`), up to 3 times per level.
    #[serde(default)]
    pub auto_boost: bool,
    /// Selectivity the population needs before the level goes up.
    #[serde(default = "auto_min_selectivity")]
    pub auto_min_selectivity: f32,
    /// Fewest ticks at a level before it goes up (doubled after each failed
    /// try at that level).
    #[serde(default = "auto_min_ticks")]
    pub auto_min_ticks: u64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            width: 600.0,
            height: 600.0,
            food_count: 600,
            food_regrowth: 0.8,
            food_speed: 0.15,
            food_energy: 50.0,
            poison_energy: -25.0,
            flip_period: 0,

            level: 1,
            colour_a: [0.95, 0.25, 0.2],
            colour_b: [0.2, 0.45, 1.0],
            colour_jitter: 0.0,
            banded_b: false,
            core_width: 1.0 / 3.0,
            core_darkness: 0.25,
            core_a: None,
            blind_pixels: Vec::new(),
            photo_a: None,
            photo_b: None,
            photo_mix: 1.0,
            panorama: None,
            camo: [false; 2],
            dials: None,
            pins: Vec::new(),
            boosts: 0,
            dial_spread: 0.0,
            photo_views: 0.0,
            panorama_mix: 1.0,
            motion_cells: true,
            abcd_rule: true,
            pattern_swap: 0.0,
            moving_share: 1.0,
            wobble_b: 0.0,
            bite_range: 0.0,
            bite_cost: 0.0,
            bite_threshold: 0.15,
            contact_share: 1.0,
            custom_photos: Vec::new(),
            background: [0.05, 0.05, 0.08],
            greyscale: false,
            fade_to_background: false,
            retina_noise: 0.0,
            rock_count: 0,
            rock_radius: 7.0,
            rock_colour: [0.6, 0.55, 0.45],
            item_radius: 3.0,

            retina_pixels: 12,
            retina_rows: 1,
            eat_radius: 5.0,
            eye_range: 60.0,
            eye_half_fov: 1.05, // ~60 degrees
            max_speed: 2.0,
            turn_rate: 0.25,
            start_energy: 100.0,
            max_energy: 300.0,
            max_age: 6000,
            min_repro_energy: 120.0,

            base_cost: 0.03,
            neuron_cost: 0.002,
            synapse_cost: 0.0002,
            spike_cost: 0.002,
            move_cost: 0.02,

            initial_population: 150,
            max_population: 400,
            min_population: 40,
            reseed_random_share: 0.2,
            max_neurons: 400,

            structural_period: 50,
            dopamine_decay: 0.97,

            auto_level: false,
            auto_boost: false,
            auto_min_selectivity: auto_min_selectivity(),
            auto_min_ticks: auto_min_ticks(),
        }
    }
}

pub const MAX_LEVEL: u8 = 44;
/// First common-fate (camouflage) level.
pub const FIRST_CAMO_LEVEL: u8 = 42;

/// Ticks per sway of a wobbling item (see `Config::wobble_b`).
pub const WOBBLE_PERIOD: f32 = 12.0;

/// First level of the photo path, and of the motion path.
pub const FIRST_PHOTO_LEVEL: u8 = 21;
pub const FIRST_MOTION_LEVEL: u8 = 32;
pub const FIRST_BITE_LEVEL: u8 = 37;

/// First level of the greyscale path (towards camera images).
pub const FIRST_GREY_LEVEL: u8 = 7;

/// Short name and one-line description of each level.
pub fn level_info(level: u8) -> (&'static str, &'static str) {
    match level {
        1 => ("Colours", "Red food, blue food: one is edible"),
        2 => ("Hues", "Red-orange vs purple, each item a bit different"),
        3 => ("Shades", "Orange vs yellow-green: compare red with green"),
        4 => ("Patterns", "Same colour: poison has a dark core"),
        5 => ("Clutter", "Patterns, plus rocks that look a bit like food"),
        6 => ("Switch", "Clutter, and which kind is edible swaps"),
        7 => ("Grey", "Greyscale eyes: light food, dark food, grey ground"),
        8 => (
            "Grey shades",
            "Light grey vs dark grey, close to the ground's grey",
        ),
        9 => (
            "Big spots",
            "Big items; the darker kind also has a big dark spot",
        ),
        10 => ("Spots", "The spotted kind is only a little darker"),
        11 => (
            "Same rim, big spot",
            "Same grey around the spot: darker only on average",
        ),
        12 => (
            "Brighter rim",
            "The spotted kind's rim brightens: on average a little darker",
        ),
        13 => ("Bright rim", "Brighter still: on average barely darker"),
        14 => (
            "Same average",
            "Same average grey: only the spot's shape tells",
        ),
        15 => (
            "Same average, smaller",
            "Smaller items: the spot is seen from closer",
        ),
        16 => (
            "Same average, small",
            "Small items: the spot is seen up close only",
        ),
        17 => (
            "Lit middle",
            "The plain kind gets a bright middle; the spotted kind keeps its dark one",
        ),
        18 => ("Dim rim", "The plain kind's rim dims"),
        19 => ("Dark rim", "Its rim darkens: nearly as dark as the spot"),
        20 => (
            "Inside out",
            "Same greys: one kind dark-bright-dark, the other bright-dark-bright",
        ),
        21 => (
            "Photo hints",
            "Level 20's patterns with a quarter of a photo in them",
        ),
        22 => (
            "Half photos",
            "Half pattern, half photo: a cat and a coffee cup",
        ),
        23 => ("Mostly photos", "Three quarters photo"),
        24 => ("Photos", "Real photos: a cat and a coffee cup"),
        25 => (
            "Same-grey photos",
            "The cup with exactly the cat's greys: only the picture tells",
        ),
        26 => (
            "Photos on bricks",
            "Same-grey photos in front of a brick wall all around",
        ),
        27 => (
            "Decoys",
            "60% photo; one item in ten wears the other kind's pattern",
        ),
        28 => (
            "More decoys",
            "One item in four wears the other kind's pattern",
        ),
        29 => (
            "Many decoys",
            "Two items in five wear the other kind's pattern",
        ),
        30 => (
            "Pattern says nothing",
            "Half the items wear the other kind's pattern: only the photo tells",
        ),
        31 => (
            "Photo takes over",
            "80% photo, and the pattern still says nothing",
        ),
        32 => ("On the move", "Level 20's items, half of them drifting"),
        33 => ("All moving", "Every item drifts"),
        34 => (
            "Wobblers",
            "Light food glides, dark poison sways as it drifts",
        ),
        35 => (
            "Faint wobblers",
            "Nearly the same grey: the sway tells more than the grey",
        ),
        36 => (
            "Only the wobble",
            "Same grey: only how they move tells them apart",
        ),
        37 => (
            "Mouths",
            "Light food, dark poison; bite from afar, or touch for 60%",
        ),
        38 => ("Neat bites", "Touching gives 40%; biting background costs"),
        39 => ("Mostly bites", "Touching gives 20%"),
        40 => ("Only bites", "Touching gives nothing: eat by outlining"),
        41 => (
            "Bites inside out",
            "Level 20's same-grey patterns, eaten by bites only",
        ),
        42 => (
            "Camouflage",
            "Food wears the brick wall's texture: only its motion gives it away",
        ),
        43 => (
            "Both hidden",
            "Both kinds camouflaged; poison sways as it drifts",
        ),
        _ => (
            "Hidden bites",
            "Camouflaged drifting food, eaten mostly by outlining it",
        ),
    }
}

fn yes() -> bool {
    true
}

fn one_row() -> usize {
    1
}

fn one_f32() -> f32 {
    1.0
}

fn bite_threshold() -> f32 {
    0.15
}

fn auto_min_selectivity() -> f32 {
    2.0
}

fn auto_min_ticks() -> u64 {
    200_000
}

impl Config {
    /// The retina's size.
    pub fn eye(&self) -> crate::genome::Eye {
        crate::genome::Eye::new(self.retina_pixels, self.retina_rows)
    }

    /// Set the environment of a level, keeping every other setting. Levels
    /// only change what the world looks like and how it behaves; they never
    /// tell an agent what to do. Each step is small: a lineage that copes
    /// with one level has a chance at the next.
    pub fn apply_level(&mut self, level: u8) {
        let level = level.clamp(1, MAX_LEVEL);
        self.dials = None;
        self.panorama_mix = 1.0;
        let d = Config::default();
        self.level = level;
        self.colour_a = d.colour_a;
        self.colour_b = d.colour_b;
        self.colour_jitter = d.colour_jitter;
        self.banded_b = d.banded_b;
        self.core_width = d.core_width;
        self.core_darkness = d.core_darkness;
        self.core_a = d.core_a;
        self.photo_a = d.photo_a.clone();
        self.photo_b = d.photo_b.clone();
        self.photo_mix = d.photo_mix;
        self.panorama = d.panorama.clone();
        self.camo = d.camo;
        self.pattern_swap = d.pattern_swap;
        self.moving_share = d.moving_share;
        self.wobble_b = d.wobble_b;
        self.bite_range = d.bite_range;
        self.bite_cost = d.bite_cost;
        self.bite_threshold = d.bite_threshold;
        self.contact_share = d.contact_share;
        self.item_radius = d.item_radius;
        self.retina_noise = d.retina_noise;
        self.rock_count = d.rock_count;
        self.flip_period = d.flip_period;
        self.background = d.background;
        self.poison_energy = d.poison_energy;
        self.food_regrowth = d.food_regrowth;
        self.food_speed = d.food_speed;
        self.neuron_cost = d.neuron_cost;
        self.synapse_cost = d.synapse_cost;
        self.spike_cost = d.spike_cost;
        self.greyscale = d.greyscale;
        self.fade_to_background = d.fade_to_background;
        if level >= FIRST_GREY_LEVEL {
            self.apply_grey_level(level);
            return;
        }
        if level >= 2 {
            // Each item's colour shifts by up to 0.08, and the eyes are noisy.
            self.colour_a = [0.95, 0.4, 0.2];
            self.colour_b = [0.5, 0.35, 0.85];
            self.colour_jitter = 0.08;
            self.retina_noise = 0.03;
        }
        if level >= 3 {
            // Brightness falls with distance, so one channel alone is
            // ambiguous (a far orange is as red as a near green); comparing
            // red with green is not.
            self.colour_a = [0.9, 0.55, 0.2];
            self.colour_b = [0.6, 0.75, 0.25];
        }
        if level >= 4 {
            // Same colour: only the pattern tells them apart, up close.
            self.colour_a = [0.8, 0.55, 0.3];
            self.colour_b = [0.8, 0.55, 0.3];
            self.banded_b = true;
        }
        if level >= 5 {
            self.rock_count = 120;
        }
        if level >= 6 {
            self.flip_period = 2500;
        }
    }

    /// The greyscale path, towards camera images: brightness only, on a
    /// mid-grey ground. Far items fade into the ground's grey.
    fn apply_grey_level(&mut self, level: u8) {
        self.greyscale = true;
        self.fade_to_background = true;
        self.background = [0.5, 0.5, 0.5];
        self.retina_noise = 0.03;
        self.colour_jitter = 0.05;
        match level {
            // Lighter vs darker than the ground: one pixel and a threshold.
            7 => {
                self.colour_a = [0.95, 0.95, 0.95];
                self.colour_b = [0.08, 0.08, 0.08];
            }
            // Both close to the ground's grey: a finer threshold.
            8 => {
                self.colour_a = [0.7, 0.7, 0.7];
                self.colour_b = [0.3, 0.3, 0.3];
                self.colour_jitter = 0.08;
            }
            // A ladder from brightness to shape (9–16). The plain kind is
            // light grey; the spotted kind has a dark spot in the middle. It
            // starts darker all over (9–10), then only its spot is darker, so
            // it is still darker on average (11); then its rim brightens until
            // both kinds have the same average grey (12–14): from there only
            // the pattern, bright–dark–bright, tells them apart, first on
            // big items, then on smaller ones (15–16).
            _ => {
                const PLAIN: f32 = 0.65;
                let (width, dark) = (0.4, 0.2);
                // Rim brightness that gives the spotted kind the plain kind's
                // average grey.
                let same_average = PLAIN / (1.0 - width * (1.0 - dark));
                if level >= FIRST_CAMO_LEVEL {
                    self.apply_camo_level(level);
                    return;
                }
                if level >= FIRST_BITE_LEVEL {
                    self.apply_bite_level(level);
                    return;
                }
                if level >= FIRST_MOTION_LEVEL {
                    self.apply_motion_level(level);
                    return;
                }
                if level >= 27 {
                    self.apply_decoy_level(level);
                    return;
                }
                if level >= FIRST_PHOTO_LEVEL {
                    self.apply_photo_level(level);
                    return;
                }
                if level >= 17 {
                    self.apply_inside_out_level(level);
                    return;
                }
                let (rim, radius, width, dark) = match level {
                    9 => (0.4, 6.0, 0.5, 0.1),
                    10 => (0.55, 6.0, 0.5, 0.1),
                    11 => (PLAIN, 6.0, width, dark),
                    12 => ((PLAIN + same_average) / 2.0, 6.0, width, dark),
                    13 => ((PLAIN + 3.0 * same_average) / 4.0, 6.0, width, dark),
                    14 => (same_average, 6.0, width, dark),
                    15 => (same_average, 4.5, width, dark),
                    _ => (same_average, 3.0, width, dark),
                };
                self.shape_pressure();
                self.colour_a = [PLAIN; 3];
                self.colour_b = [rim; 3];
                self.banded_b = true;
                self.item_radius = radius;
                self.core_width = width;
                self.core_darkness = dark;
            }
        }
    }

    /// Shape levels (9+): make looking pay. Still food (time to look before
    /// eating), a harsher poison, and brains at a quarter of the price.
    fn shape_pressure(&mut self) {
        let d = Config::default();
        self.food_speed = 0.0;
        self.poison_energy = -60.0;
        self.neuron_cost = d.neuron_cost * 0.25;
        self.synapse_cost = d.synapse_cost * 0.25;
        self.spike_cost = d.spike_cost * 0.25;
    }

    /// Levels 17–20: towards two kinds made of the same greys in a different
    /// order. Kind B (bright rim, dark middle) stays; kind A gets a bright
    /// middle and its rim darkens step by step until A is B inside out, so
    /// no single pixel (brightest, darkest, average) tells them apart.
    /// Big still items, harsh poison and cheap brains, as on levels 9–16.
    fn apply_inside_out_level(&mut self, level: u8) {
        self.shape_pressure();
        self.banded_b = true;
        const BRIGHT: f32 = 0.956;
        const DARK: f32 = 0.2;
        let rim_a = match level {
            17 => 0.65,
            18 => 0.45,
            19 => 0.3,
            _ => BRIGHT * DARK,
        };
        self.colour_a = [rim_a; 3];
        self.core_a = Some([BRIGHT; 3]);
        self.colour_b = [BRIGHT; 3];
        self.core_width = 0.5;
        self.core_darkness = DARK;
        self.item_radius = 6.0;
    }

    /// Levels 21–26: real photos (see `photo`). Kind A is the cat, kind B
    /// the cup. They start as level 20's patterns with a quarter of the
    /// photo blended in (21), then half (22), three quarters (23), all photo
    /// (24); then the cup with exactly the cat's greys (25), then in front
    /// of a brick-wall panorama (26). Big still items and cheap brains, as
    /// on the other shape levels; milder poison and more food (see below).
    fn apply_photo_level(&mut self, level: u8) {
        self.apply_inside_out_level(20);
        // Gentler than levels 9–20: at chance, a lineage breaks even
        // (poison 45 vs food 50) instead of starving, so it survives the
        // steps long enough to adapt; and food grows twice as fast, for
        // bigger, sturdier populations.
        self.poison_energy = -45.0;
        self.food_regrowth = 2.0 * Config::default().food_regrowth;
        self.photo_a = Some("cat".into());
        self.photo_b = Some(if level <= 24 { "cup" } else { "cup_cat_greys" }.into());
        self.photo_mix = match level {
            21 => 0.25,
            22 => 0.5,
            23 => 0.75,
            _ => 1.0,
        };
        self.panorama = (level >= 26).then(|| "bricks".into());
    }

    /// Levels 27–31: decoys. Level 22–23's blend (60% photo, where lineages
    /// still cope), but a growing share of items wear the other kind's
    /// pattern; their photo stays their own. The pattern becomes unreliable
    /// while it is still visible, so reading the photo starts to pay before
    /// the pattern fades (on levels 21–24 nothing selected for the photo
    /// until the pattern was gone). At half decoys (30) the pattern says
    /// nothing at all; then the photo takes over (31, 80%). Poison is
    /// milder still around the cliff.
    fn apply_decoy_level(&mut self, level: u8) {
        self.apply_photo_level(24);
        self.poison_energy = -35.0;
        self.photo_b = Some("cup".into());
        let (mix, swap) = match level {
            27 => (0.6, 0.1),
            28 => (0.6, 0.25),
            29 => (0.6, 0.4),
            30 => (0.6, 0.5),
            _ => (0.8, 0.5),
        };
        self.photo_mix = mix;
        self.pattern_swap = swap;
    }

    /// Levels 32–36: motion. 32–33: level 20's items drifting (half, then
    /// all): tracking a moving target before eating it. 34–36: plain items,
    /// light and dark (34, where a lineage can start from scratch), nearly
    /// (35), then exactly (36) the same grey; the poison kind
    /// sways side to side as it drifts (seen only: both kinds travel the
    /// same straight paths) while food glides. At 36 only motion tells them apart: a brain has to compare
    /// what it sees from one tick to the next.
    fn apply_motion_level(&mut self, level: u8) {
        self.apply_inside_out_level(20);
        self.poison_energy = -45.0;
        self.food_regrowth = 2.0 * Config::default().food_regrowth;
        self.food_speed = 0.3;
        self.moving_share = if level == 32 { 0.5 } else { 1.0 };
        if level >= 34 {
            // 34: light food, dark poison (a lineage can start here from
            // scratch); 35: nearly the same grey; 36: the same.
            let (a, b) = match level {
                34 => (0.85, 0.25),
                35 => (0.8, 0.72),
                _ => (0.8, 0.8),
            };
            self.banded_b = false;
            self.core_a = None;
            self.colour_a = [a; 3];
            self.colour_b = [b; 3];
            self.wobble_b = 2.5;
        }
    }

    /// Levels 37–41: mouths (segmentation through eating, 1D). Big still
    /// items, light food and dark poison as on level 7 (37–40), then level
    /// 20's same-grey patterns (41). A bite takes IoU × what is left of the
    /// item, so the best bite takes exactly the columns the item fills (all
    /// at once); sloppy bites need many tries and pay for the background
    /// they bite each time. Touching still feeds at
    /// first (60% on 37, then 40%, 20%, nothing) and biting
    /// background costs from 38 on: staged, so lineages never have to jump.
    fn apply_bite_level(&mut self, level: u8) {
        if level >= 41 {
            self.apply_inside_out_level(20);
            self.poison_energy = -45.0;
        } else {
            self.apply_grey_level(7);
            let d = Config::default();
            self.food_speed = 0.0;
            self.item_radius = 6.0;
            self.neuron_cost = d.neuron_cost * 0.25;
            self.synapse_cost = d.synapse_cost * 0.25;
            self.spike_cost = d.spike_cost * 0.25;
        }
        self.food_regrowth = 2.0 * Config::default().food_regrowth;
        self.bite_range = 25.0;
        let (contact, cost) = match level {
            37 => (0.6, 0.0),
            38 => (0.4, 0.1),
            39 => (0.2, 0.25),
            _ => (0.0, 0.5),
        };
        self.contact_share = contact;
        self.bite_cost = cost;
    }

    /// Levels 42–44: common fate. The brick-wall panorama all around, and
    /// items that wear patches of the same bricks (camouflage, see
    /// `camo`): standing still against the wall they all but vanish; what
    /// gives them away is that their texture moves together while the
    /// wall's does not, the cue infants use to find objects (Spelke).
    /// 42: food camouflaged and drifting, poison plainly dark (finding
    /// food = seeing what moves together). 43: both kinds camouflaged, the
    /// poison sways as it drifts (as on level 34: finding and telling apart
    /// by motion alone). 44: level 42 eaten mostly by bites (touching gives
    /// 20%), so outlining what moves together pays: segmentation by common
    /// fate.
    fn apply_camo_level(&mut self, level: u8) {
        self.apply_motion_level(34);
        self.panorama = Some("bricks".into());
        self.photo_mix = 1.0;
        self.camo = [true, level >= 43];
        // Dark plain poison where it is not camouflaged (level 34's).
        self.colour_b = [0.25; 3];
        self.wobble_b = if level == 43 { 2.5 } else { 0.0 };
        if level >= 44 {
            self.bite_range = 25.0;
            self.contact_share = 0.2;
            self.bite_cost = 0.25;
        }
    }

    /// A photo by name: the world's own first, then the built-in ones.
    pub fn photo(&self, name: &str) -> Option<&crate::photo::Photo> {
        self.custom_photos
            .iter()
            .find(|p| p.name == name)
            .or_else(|| crate::photo::builtin(name))
    }

    pub fn at_level(level: u8) -> Self {
        let mut c = Config::default();
        c.apply_level(level);
        c
    }

    /// Level 1: edible colour never changes. Hard-wired foraging can win.
    pub fn preset_forage() -> Self {
        Config::at_level(1)
    }

    /// Level 1 colours, but the edible one swaps regularly, faster than
    /// evolution can track by itself. Only lineages that learn keep up.
    pub fn preset_learn() -> Self {
        Config {
            flip_period: 2500,
            ..Config::at_level(1)
        }
    }

    pub fn to_json_pretty(&self) -> String {
        serde_json::to_string_pretty(self).expect("config serializes")
    }

    /// Missing fields fall back to defaults, so old config files keep working.
    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(s)
    }

    pub fn preset(name: &str) -> Option<Self> {
        match name {
            "forage" => Some(Self::preset_forage()),
            "learn" => Some(Self::preset_learn()),
            _ => name
                .strip_prefix("level")
                .and_then(|n| n.parse::<u8>().ok())
                .filter(|n| (1..=MAX_LEVEL).contains(n))
                .map(Self::at_level),
        }
    }
}

/// The five dials. Each goes from 0 (easy) to 1 (the hardest version of
/// that pressure); together they replace the numbered levels 7–44, which
/// were the steps of these same ladders.
///
/// * `shape`: from "lighter vs darker than the ground" (old level 7) to
///   "the same greys in a different order" (old level 20), through the old
///   shape levels 8–19 in between (their greys, sizes, poison and brain
///   costs, interpolated).
/// * `photo`: the pattern blends into real photos (cat vs cup).
/// * `motion`: items drift (up to 0.5: half of them, then all), then the
///   poison kind also sways as it drifts (0.5–1).
/// * `camo`: items take on the brick wall's texture, food first (0–0.5),
///   then poison (0.5–1); the wall fades in behind everything.
/// * `bites`: touching an item feeds less and less (1 − bites); biting
///   (outlining) takes over, and biting background costs.
///
/// Any dial above 0 except shape also makes the world gentler the way the
/// old photo and motion levels did (poison 45, food twice as fast), since
/// at chance a lineage then breaks even instead of starving.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Dials {
    #[serde(default)]
    pub shape: f32,
    #[serde(default)]
    pub photo: f32,
    #[serde(default)]
    pub motion: f32,
    #[serde(default)]
    pub camo: f32,
    #[serde(default)]
    pub bites: f32,
    /// Photo likeness: at 0 the cat is shown brighter and the cup darker
    /// (a one-pixel cue inside the photos themselves); at 1 the cup has
    /// exactly the cat's greys (old level 25), so only the picture tells.
    #[serde(default)]
    pub alike: f32,
}

/// Which dial.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dial {
    Shape,
    Photo,
    Motion,
    Camo,
    Bites,
    Alike,
}

impl Dial {
    pub const ALL: [Dial; 6] = [
        Dial::Shape,
        Dial::Photo,
        Dial::Motion,
        Dial::Camo,
        Dial::Bites,
        Dial::Alike,
    ];
    /// The order auto level raises them in, the path that has worked
    /// (run notes, Dec 2026): shape first (it builds the pattern readers),
    /// then photos (auto jumps photo straight to 1: the cat brighter and the
    /// cup darker carry the lineage over), then photo likeness in small
    /// steps (old level 25 reached), then motion, bites and camouflage.
    pub const AUTO_ORDER: [Dial; 6] = [
        Dial::Shape,
        Dial::Photo,
        Dial::Alike,
        Dial::Motion,
        Dial::Bites,
        Dial::Camo,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Dial::Shape => "shape",
            Dial::Photo => "photo",
            Dial::Motion => "motion",
            Dial::Camo => "camouflage",
            Dial::Bites => "bites",
            Dial::Alike => "likeness",
        }
    }
}

/// One auto-level step on a dial.
pub const DIAL_STEP: f32 = 0.05;

impl Dials {
    pub fn get(&self, d: Dial) -> f32 {
        match d {
            Dial::Shape => self.shape,
            Dial::Photo => self.photo,
            Dial::Motion => self.motion,
            Dial::Camo => self.camo,
            Dial::Bites => self.bites,
            Dial::Alike => self.alike,
        }
    }
    pub fn set(&mut self, d: Dial, v: f32) {
        let v = v.clamp(0.0, 1.0);
        match d {
            Dial::Shape => self.shape = v,
            Dial::Photo => self.photo = v,
            Dial::Motion => self.motion = v,
            Dial::Camo => self.camo = v,
            Dial::Bites => self.bites = v,
            Dial::Alike => self.alike = v,
        }
    }
    /// The dial auto level raises next. Dials already in play come first
    /// (above 0 and below 1, in `AUTO_ORDER`), with photo likeness in play
    /// as soon as photo is at 1: a world set up by hand on a path (e.g.
    /// photo 1, likeness 0, the path that reached old level 25) is carried
    /// on along it. Otherwise the first dial in `AUTO_ORDER` not at 1.
    pub fn frontier(&self) -> Option<Dial> {
        let open = |d: Dial| self.get(d) < 1.0 - 1e-4;
        let in_play = |d: Dial| {
            open(d) && (self.get(d) > 0.0 || (d == Dial::Alike && self.photo >= 1.0 - 1e-4))
        };
        Dial::AUTO_ORDER
            .into_iter()
            .find(|&d| in_play(d))
            .or_else(|| Dial::AUTO_ORDER.into_iter().find(|&d| open(d)))
    }
    /// One auto-level step up by `step` on the frontier dial. Photo jumps
    /// straight to 1 (with likeness at 0 the photos carry their own easy
    /// cue); blending photos in slowly let the pattern hide the photo.
    pub fn step_up(&self, step: f32) -> Dials {
        let mut n = *self;
        match self.frontier() {
            Some(Dial::Photo) if self.photo <= 0.0 => n.photo = 1.0,
            Some(f) => n.set(f, self.get(f) + step),
            None => {}
        }
        n
    }
    /// The dials' position as one number (steps of `DIAL_STEP`, summed):
    /// what `Config::level` holds with dials on.
    pub fn position(&self) -> u8 {
        Dial::ALL
            .iter()
            .map(|&d| (self.get(d) / DIAL_STEP).round() as u32)
            .sum::<u32>()
            .min(255) as u8
    }
    /// The dials an item `lean` dials harder (negative: easier) sees: every
    /// dial in play (above 0, or the frontier) moves by `lean`.
    pub fn leaned(&self, lean: f32) -> Dials {
        if lean == 0.0 {
            return *self;
        }
        let front = self.frontier();
        let mut d = *self;
        for k in Dial::ALL {
            if self.get(k) > 0.0 || Some(k) == front {
                d.set(k, self.get(k) + lean);
            }
        }
        d
    }
    /// One line, e.g. "shape 0.45 · motion 0.10".
    pub fn describe(&self) -> String {
        let on: Vec<String> = Dial::ALL
            .iter()
            .filter(|&&d| self.get(d) > 0.0)
            .map(|&d| format!("{} {:.2}", d.name(), self.get(d)))
            .collect();
        if on.is_empty() {
            "all at 0: lighter food, darker poison".into()
        } else {
            on.join(" · ")
        }
    }
}

/// Greys of an item kind: rim and middle spot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KindLook {
    pub rim: f32,
    pub spot: f32,
}

/// One step of the shape ladder (old levels 7–20) as plain numbers.
#[derive(Clone, Copy, Debug)]
struct ShapeAnchor {
    a: KindLook,
    b: KindLook,
    width: f32,
    radius: f32,
    jitter: f32,
    poison: f32,
    cost: f32,
    speed: f32,
}

fn shape_anchors() -> &'static [ShapeAnchor] {
    static A: std::sync::OnceLock<Vec<ShapeAnchor>> = std::sync::OnceLock::new();
    A.get_or_init(|| {
        let d = Config::default();
        (FIRST_GREY_LEVEL..=20)
            .map(|l| {
                let c = Config::at_level(l);
                let a_rim = c.colour_a[0];
                let a_spot = c.core_a.map(|x| x[0]).unwrap_or(a_rim);
                let b_rim = c.colour_b[0];
                let b_spot = if c.banded_b {
                    b_rim * c.core_darkness
                } else {
                    b_rim
                };
                ShapeAnchor {
                    a: KindLook {
                        rim: a_rim,
                        spot: a_spot,
                    },
                    b: KindLook {
                        rim: b_rim,
                        spot: b_spot,
                    },
                    // Without spots the width does not show: use the first
                    // spotted level's, so it does not jump.
                    width: if c.banded_b || c.core_a.is_some() {
                        c.core_width
                    } else {
                        0.5
                    },
                    radius: c.item_radius,
                    jitter: c.colour_jitter,
                    poison: c.poison_energy,
                    cost: c.neuron_cost / d.neuron_cost,
                    speed: c.food_speed,
                }
            })
            .collect()
    })
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn shape_at(s: f32) -> ShapeAnchor {
    let an = shape_anchors();
    let x = s.clamp(0.0, 1.0) * (an.len() - 1) as f32;
    let i = (x.floor() as usize).min(an.len() - 2);
    let t = x - i as f32;
    let (p, q) = (an[i], an[i + 1]);
    let kl = |a: KindLook, b: KindLook| KindLook {
        rim: lerp(a.rim, b.rim, t),
        spot: lerp(a.spot, b.spot, t),
    };
    ShapeAnchor {
        a: kl(p.a, q.a),
        b: kl(p.b, q.b),
        width: lerp(p.width, q.width, t),
        radius: lerp(p.radius, q.radius, t),
        jitter: lerp(p.jitter, q.jitter, t),
        poison: lerp(p.poison, q.poison, t),
        cost: lerp(p.cost, q.cost, t),
        speed: lerp(p.speed, q.speed, t),
    }
}

/// What an item looks like at some dials: greys of each kind (before
/// photos and camouflage), and how much photo and camouflage it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemLook {
    pub kinds: [KindLook; 2],
    pub photo_mix: f32,
    /// Camouflage per kind (A, B).
    pub camo: [f32; 2],
    /// How far a kind-B item is seen swaying.
    pub wobble_b: f32,
    /// Share of items that drift.
    pub moving_share: f32,
    /// Photo likeness (see `Dials::alike`).
    pub alike: f32,
}

impl ItemLook {
    pub fn at(d: &Dials) -> ItemLook {
        let sh = shape_at(d.shape);
        ItemLook {
            kinds: [sh.a, sh.b],
            photo_mix: d.photo,
            camo: [(2.0 * d.camo).min(1.0), (2.0 * d.camo - 1.0).max(0.0)],
            wobble_b: 2.5 * (2.0 * d.motion - 1.0).max(0.0),
            moving_share: if d.motion > 0.0 {
                (2.0 * d.motion).min(1.0)
            } else {
                1.0
            },
            alike: d.alike,
        }
    }
}

impl Config {
    /// A world run by dials (all at `d`), on the greyscale path.
    pub fn with_dials(d: Dials) -> Config {
        let mut c = Config::default();
        c.set_dials(d);
        c
    }

    /// Turn dials on (or change them) and apply them.
    pub fn set_dials(&mut self, d: Dials) {
        self.dials = Some(d);
        self.apply_dials();
    }

    /// Set one dial (turning dials on, from all at 0, if they were off).
    pub fn set_dial(&mut self, which: Dial, v: f32) {
        let mut d = self.dials.unwrap_or_default();
        d.set(which, v);
        self.set_dials(d);
    }

    /// Recompute every setting the dials drive from `self.dials` (no-op
    /// without dials). Settings the dials do not drive (population, eye,
    /// food amount, auto level…) are left alone.
    pub fn apply_dials(&mut self) {
        let Some(d) = self.dials else { return };
        let base = Config::default();
        // Start from the greyscale path's plain world (old level 7).
        self.apply_level(FIRST_GREY_LEVEL);
        self.dials = Some(d);
        let sh = shape_at(d.shape);
        let look = ItemLook::at(&d);
        self.level = d.position();
        self.colour_a = [sh.a.rim; 3];
        self.core_a = (sh.a.spot - sh.a.rim)
            .abs()
            .gt(&1e-4)
            .then_some([sh.a.spot; 3]);
        self.colour_b = [sh.b.rim; 3];
        self.banded_b = (sh.b.spot - sh.b.rim).abs() > 1e-4;
        self.core_darkness = if sh.b.rim > 0.0 {
            sh.b.spot / sh.b.rim
        } else {
            1.0
        };
        self.core_width = sh.width;
        self.item_radius = sh.radius;
        self.colour_jitter = sh.jitter;
        self.poison_energy = sh.poison;
        self.neuron_cost = base.neuron_cost * sh.cost;
        self.synapse_cost = base.synapse_cost * sh.cost;
        self.spike_cost = base.spike_cost * sh.cost;
        self.food_speed = sh.speed;
        // The gentler world of the old photo and motion levels, faded in
        // over the first quarter of any other dial.
        let other = d.photo.max(d.motion).max(d.camo).max(d.bites);
        let g = (other / 0.25).min(1.0);
        if g > 0.0 {
            // Gentler only: from shape 0's poison (−25) it stays.
            if self.poison_energy < -45.0 {
                self.poison_energy = lerp(self.poison_energy, -45.0, g);
            }
            self.food_regrowth = base.food_regrowth * (1.0 + g);
        }
        // Photos.
        if d.photo > 0.0 {
            self.photo_a = Some("cat".into());
            self.photo_b = Some("cup".into());
            // Photos need big items to be seen (old photo levels: 6).
            let t = (d.photo / 0.25).min(1.0);
            self.item_radius = self.item_radius.max(lerp(self.item_radius, 6.0, t));
        }
        self.photo_mix = look.photo_mix;
        // Motion.
        if d.motion > 0.0 {
            self.food_speed = self.food_speed.max(0.3);
        }
        self.moving_share = look.moving_share;
        self.wobble_b = look.wobble_b;
        // Camouflage: the wall fades in over the first fifth.
        if d.camo > 0.0 {
            self.panorama = Some("bricks".into());
            self.panorama_mix = (d.camo / 0.2).min(1.0);
        }
        self.camo = [look.camo[0] > 0.0, look.camo[1] > 0.0];
        // Bites (old levels 37–40: touching 60/40/20/0%, biting
        // background 0/0.1/0.25/0.5).
        if d.bites > 0.0 {
            self.bite_range = 25.0;
            self.contact_share = 1.0 - d.bites;
            self.bite_cost = 0.5 * d.bites * d.bites;
        }
        // Hand-set values win over the dials, then boosts on top.
        for (k, v) in self.pins.clone() {
            if let Some(&(_, _, set)) = PINNABLE.iter().find(|p| p.0 == k) {
                set(self, v);
            }
        }
        let b = self.boosts.min(crate::auto::MAX_BOOSTS) as i32;
        if b > 0 {
            let cost = crate::auto::BOOST_COST.powi(b);
            self.neuron_cost *= cost;
            self.synapse_cost *= cost;
            self.spike_cost *= cost;
            self.food_regrowth *= crate::auto::BOOST_FOOD.powi(b);
        }
    }

    /// With dials on: remember as hand-set every pinnable value that differs
    /// from `before` (a settings change just made), so dial moves keep it.
    pub fn record_pins(&mut self, before: &Config) {
        if self.dials.is_none() {
            return;
        }
        for &(k, get, _) in PINNABLE.iter() {
            let v = get(self);
            if (v - get(before)).abs() > 1e-6 {
                match self.pins.iter_mut().find(|p| p.0 == k) {
                    Some(p) => p.1 = v,
                    None => self.pins.push((k.to_string(), v)),
                }
            }
        }
    }

    /// Forget the hand-set values: the dials decide again.
    pub fn clear_pins(&mut self) {
        self.pins.clear();
        self.boosts = 0;
        self.apply_dials();
    }

    /// One line for the hand-set values, e.g. "poison −80 · food 0.6".
    pub fn describe_pins(&self) -> String {
        self.pins
            .iter()
            .map(|(k, v)| format!("{} {}", k.replace('_', " "), fmt_num(*v)))
            .collect::<Vec<_>>()
            .join(" · ")
    }

    /// The dials an item sees (with its lean across the map), if dials are on.
    pub fn item_dials(&self, lean: f32) -> Option<Dials> {
        self.dials.map(|d| d.leaned(lean))
    }
}

#[cfg(test)]
mod dial_tests {
    use super::*;

    #[test]
    fn dials_follow_the_old_shape_ladder() {
        // All at 0 = old level 7; shape at k/13 = old level 7 + k.
        for k in 0..=13u8 {
            let d = Dials {
                shape: k as f32 / 13.0,
                ..Dials::default()
            };
            let c = Config::with_dials(d);
            let old = Config::at_level(FIRST_GREY_LEVEL + k);
            assert!(
                (c.colour_a[0] - old.colour_a[0]).abs() < 1e-4,
                "level {}",
                7 + k
            );
            assert!(
                (c.colour_b[0] - old.colour_b[0]).abs() < 1e-4,
                "level {}",
                7 + k
            );
            assert!((c.poison_energy - old.poison_energy).abs() < 1e-3);
            assert!((c.item_radius - old.item_radius).abs() < 1e-4);
            assert_eq!(c.core_a.is_some(), old.core_a.is_some(), "level {}", 7 + k);
            assert!(c.greyscale);
        }
        // Halfway between two rungs: halfway between their greys.
        let mid = Config::with_dials(Dials {
            shape: 12.5 / 13.0,
            ..Dials::default()
        });
        let (a, b) = (Config::at_level(19), Config::at_level(20));
        assert!((mid.colour_a[0] - (a.colour_a[0] + b.colour_a[0]) / 2.0).abs() < 1e-4);
    }

    #[test]
    fn other_dials_and_position() {
        let c = Config::with_dials(Dials {
            motion: 0.75,
            camo: 0.25,
            bites: 1.0,
            photo: 0.5,
            shape: 1.0,
            alike: 0.0,
        });
        assert!(c.food_speed >= 0.3 && c.moving_share == 1.0 && c.wobble_b > 0.0);
        assert_eq!(c.camo, [true, false]);
        assert!(c.panorama.is_some() && c.panorama_mix == 1.0);
        assert_eq!(c.contact_share, 0.0);
        assert_eq!(c.photo_mix, 0.5);
        assert_eq!(c.poison_energy, -45.0);
        assert_eq!(c.level, 20 + 10 + 15 + 5 + 20);
        let d = c.dials.unwrap();
        assert_eq!(d.frontier(), Some(Dial::Photo), "photo is in play (0.5)");
        // An old level turns dials off.
        let mut c = c;
        c.apply_level(5);
        assert!(c.dials.is_none());
    }

    #[test]
    fn lean_moves_only_dials_in_play() {
        let d = Dials {
            shape: 0.5,
            motion: 0.0,
            ..Dials::default()
        };
        let hard = d.leaned(0.2);
        assert!((hard.shape - 0.7).abs() < 1e-6);
        assert_eq!(
            hard.motion, 0.0,
            "motion is not in play (shape is the frontier)"
        );
        let d = Dials {
            shape: 1.0,
            ..Dials::default()
        };
        assert!(
            (d.leaned(0.1).photo - 0.1).abs() < 1e-6,
            "the frontier is in play"
        );
        assert_eq!(d.leaned(-0.1).photo, 0.0);
    }

    #[test]
    fn auto_carries_on_the_dials_in_play() {
        // The photo path: shape 1, photo 1 → likeness next, not motion.
        let d = Dials {
            shape: 1.0,
            photo: 1.0,
            ..Dials::default()
        };
        assert_eq!(d.frontier(), Some(Dial::Alike));
        // A dial half way is finished before a new one starts.
        let d = Dials {
            shape: 1.0,
            camo: 0.3,
            ..Dials::default()
        };
        assert_eq!(d.frontier(), Some(Dial::Camo));
        // Nothing in play: the usual order.
        assert_eq!(
            Dials {
                shape: 1.0,
                ..Dials::default()
            }
            .frontier(),
            Some(Dial::Photo)
        );
        let all_photo = Dials {
            shape: 1.0,
            photo: 1.0,
            alike: 1.0,
            ..Dials::default()
        };
        assert_eq!(all_photo.frontier(), Some(Dial::Motion));
        assert_eq!(Dials::default().frontier(), Some(Dial::Shape));
    }
}

fn fmt_num(v: f32) -> String {
    if v.abs() >= 10.0 || v.fract() == 0.0 {
        format!("{v:.0}")
    } else if v.abs() >= 0.1 {
        format!("{v:.2}")
    } else {
        format!("{v:.4}")
    }
}

/// Settings the dials set that a hand-set value may override (and keep):
/// name, get, set.
#[allow(clippy::type_complexity)]
pub const PINNABLE: [(&str, fn(&Config) -> f32, fn(&mut Config, f32)); 10] = [
    (
        "poison_energy",
        |c| c.poison_energy,
        |c, v| c.poison_energy = v,
    ),
    (
        "food_regrowth",
        |c| c.food_regrowth,
        |c, v| c.food_regrowth = v,
    ),
    ("food_energy", |c| c.food_energy, |c, v| c.food_energy = v),
    ("neuron_cost", |c| c.neuron_cost, |c, v| c.neuron_cost = v),
    (
        "synapse_cost",
        |c| c.synapse_cost,
        |c, v| c.synapse_cost = v,
    ),
    ("spike_cost", |c| c.spike_cost, |c, v| c.spike_cost = v),
    ("move_cost", |c| c.move_cost, |c, v| c.move_cost = v),
    ("food_speed", |c| c.food_speed, |c, v| c.food_speed = v),
    ("item_radius", |c| c.item_radius, |c, v| c.item_radius = v),
    ("bite_cost", |c| c.bite_cost, |c, v| c.bite_cost = v),
];
