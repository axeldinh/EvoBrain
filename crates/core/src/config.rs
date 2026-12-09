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

    // --- Bodies ---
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
    /// Hard cap on neurons per brain.
    pub max_neurons: usize,

    // --- Brain timing ---
    /// Ticks between structural plasticity passes (synapse growth / pruning).
    pub structural_period: u32,
    /// Dopamine decay per tick (0..1).
    pub dopamine_decay: f32,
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
            max_neurons: 400,

            structural_period: 50,
            dopamine_decay: 0.97,
        }
    }
}

impl Config {
    /// Stage 1: edible colour never changes. Hard-wired foraging can win.
    pub fn preset_forage() -> Self {
        Config::default()
    }

    /// Stage 2: edible colour swaps regularly, faster than evolution can
    /// track by itself. Only lineages that learn during life keep up.
    pub fn preset_learn() -> Self {
        Config {
            flip_period: 2500,
            ..Config::default()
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
            _ => None,
        }
    }
}
