//! Measurements of what evolution is doing. Read-only: nothing here feeds
//! back into the simulation.

use crate::config::Config;
use crate::genome::{input_pixel, Role, N_BODY};
use crate::world::{Agent, Food};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// An agent counts as a novice for its first meals; later meals count as
/// experienced. Better experienced meals = learning within a lifetime.
pub const NOVICE_MEALS: u32 = 5;

/// Meals in the first fifth of each colour period count as "just after a
/// flip": the time a learner needs to switch.
pub const POST_FLIP_FRACTION: u64 = 5;

/// Event counters, accumulated between two snapshots.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Counters {
    pub ate_good: u64,
    pub ate_bad: u64,
    pub births: u64,
    pub deaths: u64,
    pub old_age_deaths: u64,
    pub lifespan_sum: u64,
    /// Deaths of agents that had at least one child.
    #[serde(default)]
    pub deaths_with_children: u64,
    /// Children of the agents that died.
    #[serde(default)]
    pub children_sum: u64,
    #[serde(default)]
    pub novice_good: u64,
    #[serde(default)]
    pub novice_bad: u64,
    #[serde(default)]
    pub experienced_good: u64,
    #[serde(default)]
    pub experienced_bad: u64,
    #[serde(default)]
    pub post_flip_good: u64,
    #[serde(default)]
    pub post_flip_bad: u64,
    /// Sum of the eater's speed at each meal.
    #[serde(default)]
    pub meal_speed_sum: f64,
    /// Meals of decoys (items wearing the other kind's pattern) and of
    /// honest items; of moving and of still items.
    #[serde(default)]
    pub decoy_good: u64,
    #[serde(default)]
    pub decoy_bad: u64,
    #[serde(default)]
    pub honest_good: u64,
    #[serde(default)]
    pub honest_bad: u64,
    #[serde(default)]
    pub moving_good: u64,
    #[serde(default)]
    pub moving_bad: u64,
    #[serde(default)]
    pub still_good: u64,
    #[serde(default)]
    pub still_bad: u64,
    /// Meals on the easy (lean < 0) and hard (lean > 0) side of the map.
    #[serde(default)]
    pub easy_good: u64,
    #[serde(default)]
    pub easy_bad: u64,
    #[serde(default)]
    pub hard_good: u64,
    #[serde(default)]
    pub hard_bad: u64,
    /// Bites: count, bites at nothing in reach, IoU sum, columns bitten,
    /// of the target, both, and outside it; energy from bites and from
    /// touching (edible food).
    #[serde(default)]
    pub bites: u64,
    #[serde(default)]
    pub air_bites: u64,
    #[serde(default)]
    pub bite_iou_sum: f64,
    #[serde(default)]
    pub bite_cols: u64,
    #[serde(default)]
    pub bite_object_cols: u64,
    #[serde(default)]
    pub bite_inter_cols: u64,
    #[serde(default)]
    pub bite_outside_cols: u64,
    #[serde(default)]
    pub bite_energy: f64,
    #[serde(default)]
    pub contact_energy: f64,
    /// Bites on edible items, and their IoU sum.
    #[serde(default)]
    pub good_bites: u64,
    #[serde(default)]
    pub good_bite_iou_sum: f64,
    /// Edible and poison items lying, summed over every tick of the window
    /// (selectivity divides by these: one snapshot of a grazed map is too
    /// noisy).
    #[serde(default)]
    pub edible_lying_sum: u64,
    #[serde(default)]
    pub poison_lying_sum: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Stats {
    pub window: Counters,
    pub reseeds: u64,
    pub flips: u64,
    pub last_flip_tick: u64,
    reseeds_at_last_window: u64,
    /// Newcomers that were mutated copies of survivors (part of `reseeds`).
    #[serde(default)]
    pub reseed_copies: u64,
    #[serde(default)]
    reseed_copies_at_last_window: u64,
    /// Births since the world began (not counting newcomers).
    #[serde(default)]
    pub births_total: u64,
    /// Id of the last agent of the starting population (0 = unknown, in
    /// save files from before it was kept): founders above it were random
    /// newcomers.
    #[serde(default)]
    pub founders_until: u64,
    /// Synapses grown / pruned during the life of agents that have died.
    #[serde(default)]
    pub grown_dead: u64,
    #[serde(default)]
    pub pruned_dead: u64,
    #[serde(default)]
    grown_at_last_window: u64,
    #[serde(default)]
    pruned_at_last_window: u64,
    #[serde(default)]
    last_window_tick: u64,
    /// Times the level was changed by hand.
    #[serde(default)]
    pub level_changes: u64,
}

/// One row of the run log. Fields added after the first version carry
/// `serde(default)` so older save files still load. `None` = no data in
/// that window (e.g. nobody died).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Window {
    pub tick: u64,
    pub population: usize,
    pub good_colour: u8,
    pub ticks_since_flip: u64,
    pub ate_good: u64,
    pub ate_bad: u64,
    /// Share of meals that were the edible colour.
    pub accuracy: f32,
    /// Share of the food lying in the world that is edible: what a
    /// colour-blind eater would score. Accuracy above this = real preference.
    #[serde(default)]
    pub edible_share: f32,
    /// How much more likely an edible item is to be eaten than a poison
    /// one, given what lies around: (good/bad meals) / (edible/poison
    /// lying). 1 = no preference. Unlike `accuracy`, it stays meaningful
    /// when edible food is scarce because it is eaten as soon as it grows.
    #[serde(default)]
    pub selectivity: Option<f32>,
    pub births: u64,
    pub deaths: u64,
    pub reseeds: u64,
    pub mean_lifespan: f32,
    pub mean_generation: f32,
    pub max_generation: u32,
    pub mean_neurons: f32,
    pub max_neurons: usize,
    pub mean_synapses: f32,
    pub mean_hidden_types: f32,
    pub mean_learning_rate: f32,
    pub mean_growth_rate: f32,
    pub mean_mutation_rate: f32,
    pub mean_energy: f32,

    // --- Learning ---
    /// Accuracy of an agent's first `NOVICE_MEALS` meals.
    #[serde(default)]
    pub accuracy_novice: Option<f32>,
    /// Accuracy of the meals after that.
    #[serde(default)]
    pub accuracy_experienced: Option<f32>,
    /// Accuracy in the first fifth of each colour period (flips only).
    #[serde(default)]
    pub accuracy_post_flip: Option<f32>,
    /// Synapses grown / pruned per agent per 1000 ticks.
    #[serde(default)]
    pub synapses_grown_rate: f32,
    #[serde(default)]
    pub synapses_pruned_rate: f32,

    // --- Reproduction ---
    /// Share of the agents that died in this window that had at least one
    /// child: how many managed to pass on their genes.
    #[serde(default)]
    pub reproduced_share: Option<f32>,
    /// Mean number of children of the agents that died.
    #[serde(default)]
    pub children_per_death: Option<f32>,
    /// Share of deaths from old age (the rest starved).
    #[serde(default)]
    pub old_age_share: Option<f32>,
    #[serde(default)]
    pub mean_repro_energy: f32,
    #[serde(default)]
    pub mean_child_share: f32,
    /// Number of random founders that still have living descendants.
    #[serde(default)]
    pub lineages: usize,
    /// Share of the population that descends from the biggest founder.
    #[serde(default)]
    pub top_lineage_share: f32,

    // --- Brain ---
    /// Share of the energy spent this tick that went to the brain
    /// (neurons, synapses, spikes) rather than living and moving.
    #[serde(default)]
    pub brain_energy_share: f32,
    /// Mean firing rate, spikes per neuron per tick.
    #[serde(default)]
    pub mean_firing_rate: f32,
    /// Share of neurons that are inhibitory.
    #[serde(default)]
    pub inhibitory_share: f32,
    /// Synapse updates per agent per tick (life average): the brains' real
    /// work. Updating every synapse every tick would cost `mean_synapses`.
    #[serde(default)]
    pub synapse_updates_per_tick: f32,
    /// Synapse updates per tick ÷ synapses: the share of a full update
    /// that is actually done (lower = cheaper brains).
    #[serde(default)]
    pub synapse_update_share: f32,

    // --- Eyes ---
    /// Environment level (see `config::level_info`).
    #[serde(default)]
    pub level: u8,
    /// Sensor neurons per agent (all inputs).
    #[serde(default)]
    pub mean_sensor_neurons: f32,
    /// Different retina pixels an agent reads (any colour).
    #[serde(default)]
    pub mean_retina_pixels: f32,
    /// Share of sensor neurons reading the body (hunger, taste) rather
    /// than the retina.
    #[serde(default)]
    pub body_sensor_share: f32,
    /// Share of retina sensor neurons on the red, green and blue channel.
    #[serde(default)]
    pub red_share: f32,
    #[serde(default)]
    pub green_share: f32,
    #[serde(default)]
    pub blue_share: f32,
    /// Share of retina sensor neurons looking at the middle third of the
    /// field of view (1/3 if the eyes look everywhere alike).
    #[serde(default)]
    pub centre_share: f32,
    /// Share of sensor neurons that are inhibitory (they subtract their
    /// world value, e.g. red minus green).
    #[serde(default)]
    pub inhibitory_sensor_share: f32,
    /// How much the eyes have to see: mean difference between a retina
    /// pixel and the empty background, over all pixels and agents (0..1).
    #[serde(default)]
    pub retina_contrast: f32,
    /// Greyscale eyes (levels 7+): every channel shows brightness.
    #[serde(default)]
    pub greyscale: bool,
    /// Distance from which a dark core covers a whole retina pixel (0 = no
    /// pattern in this level); eating happens at `eat_radius`.
    #[serde(default)]
    pub pattern_range: f32,
    /// Kinds of item showing a photo (0, 1 or 2), and a panorama around.
    #[serde(default)]
    pub photo_kinds: u8,
    #[serde(default)]
    pub panorama: bool,
    /// Newcomers in this window that were mutated copies of survivors
    /// (the rest of `reseeds` were random).
    #[serde(default)]
    pub reseed_copies: u64,
    /// Setting: share of newcomers that are fully random.
    #[serde(default)]
    pub reseed_random_share: f32,
    /// Share of the living that descend from a random newcomer rather than
    /// from the starting population.
    #[serde(default)]
    pub newcomer_lineage_share: f32,
    /// Share of agents whose evolved ABCD plasticity rule is on.
    #[serde(default)]
    pub abcd_share: f32,
    /// Mean ABCD rate (all agents; 0 = off).
    #[serde(default)]
    pub mean_abcd_rate: f32,
    /// Mean A, B, C, D coefficients among agents with the rule on.
    #[serde(default)]
    pub abcd_coef: [f32; 4],
    /// Weight change made by the ABCD rule, per synapse per 1000 ticks of
    /// life (mean among agents with the rule on).
    #[serde(default)]
    pub abcd_change: f32,
    /// Food kinds wearing the background's texture (0–2; common-fate
    /// levels).
    #[serde(default)]
    pub camo_kinds: u8,
    /// Share of sensor neurons that are motion cells (brightening or
    /// darkening, see `motion`), and mean motion cells per agent.
    #[serde(default)]
    pub motion_sensor_share: f32,
    #[serde(default)]
    pub mean_motion_cells: f32,
    /// Dials (all 0 and `dials_on` false on a numbered level) and how much
    /// they vary across the map.
    #[serde(default)]
    pub dials_on: bool,
    #[serde(default)]
    pub dials: crate::config::Dials,
    #[serde(default)]
    pub dial_spread: f32,
    /// Accuracy (share of meals that were edible) on the easy and hard side
    /// of the map, and the share of all meals eaten on the hard side.
    #[serde(default)]
    pub easy_accuracy: Option<f32>,
    #[serde(default)]
    pub hard_accuracy: Option<f32>,
    #[serde(default)]
    pub hard_meal_share: Option<f32>,
    /// With dials: auto level's next step size, and boosts kept across dial
    /// moves.
    #[serde(default)]
    pub auto_step: f32,
    #[serde(default)]
    pub boosts_kept: u32,
    /// Auto level: collapses undone by putting the agents back.
    #[serde(default)]
    pub auto_rollbacks: u64,
    /// Photo views setting (see `Config::photo_views`).
    #[serde(default)]
    pub photo_views: f32,
    /// Rows of the retina (1 = a 1D eye).
    #[serde(default)]
    pub retina_rows: usize,
    /// Share of retina sensor neurons reading rows other than the middle
    /// one (0 with a 1D eye).
    #[serde(default)]
    pub off_middle_share: f32,
    /// Mean rows of a sensor sheet (the gene; only rows the eye has count).
    #[serde(default)]
    pub mean_sheet_rows: f32,
    /// Auto level: on or off, steps up and back down so far (cumulative),
    /// and the share of the way to the next step (see `auto`).
    #[serde(default)]
    pub auto_level: bool,
    #[serde(default)]
    pub auto_steps_up: u64,
    #[serde(default)]
    pub auto_steps_down: u64,
    #[serde(default)]
    pub auto_progress: f32,
    /// Auto boost on, boosts so far (cumulative), and the food regrowth
    /// setting now (boosts raise it; the brain costs are in `neuron_cost`).
    #[serde(default)]
    pub auto_boost: bool,
    #[serde(default)]
    pub auto_boosts: u64,
    #[serde(default)]
    pub food_regrowth: f32,
    /// Retina pixels covered by an eye patch (probes).
    #[serde(default)]
    pub blind_pixels: usize,
    /// How much a single pixel still tells the kinds apart: largest gap in
    /// their brightest, darkest or average grey (0 = only the arrangement
    /// differs, level 20).
    #[serde(default)]
    pub one_pixel_cue: f32,
    /// The world's levers now: energy lost to poison, cost of a neuron.
    #[serde(default)]
    pub poison_energy: f32,
    #[serde(default)]
    pub neuron_cost: f32,
    /// Mean speed of an agent when it eats (max speed = 2): slowing down
    /// before eating = taking time to look.
    #[serde(default)]
    pub meal_speed: Option<f32>,

    // --- Genome ---
    /// Genome length: neuron types + wiring rules, per agent.
    #[serde(default)]
    pub mean_genes: f32,
    /// Sensor sheets per agent (one gene for a whole row of sensors).
    #[serde(default)]
    pub mean_sheets: f32,
    /// Share of sensor neurons that belong to a sheet.
    #[serde(default)]
    pub sheet_sensor_share: f32,
    /// Mean columns of a sheet.
    #[serde(default)]
    pub mean_sheet_columns: f32,
    /// Share of hidden types that are tiled (laid out in eye order).
    #[serde(default)]
    pub tiled_share: f32,

    // --- Learning without dopamine, homeostasis, childhood ---
    #[serde(default)]
    pub mean_hebb_mix: f32,
    /// Share of the learning drive that came from spike timing alone, not
    /// dopamine (life totals; 0 = only reward teaches).
    #[serde(default)]
    pub unsupervised_share: f32,
    #[serde(default)]
    pub mean_homeo_plus: f32,
    /// Share of agents with weight normalisation on.
    #[serde(default)]
    pub norm_share: f32,
    /// Childhood length gene (ticks), and share of agents that are children.
    #[serde(default)]
    pub mean_childhood: f32,
    #[serde(default)]
    pub childhood_share: f32,

    // --- Receptive fields (what hidden neurons see) ---
    /// Share of hidden neurons fed by 2+ retina sensors.
    #[serde(default)]
    pub rf_share: f32,
    /// Mean width of those receptive fields (weighted spread of eye
    /// positions, eye = 1): small = local feature detectors.
    #[serde(default)]
    pub rf_width: Option<f32>,
    /// Share of those with both excitatory and inhibitory retina inputs
    /// (light-minus-dark detectors, like centre-surround).
    #[serde(default)]
    pub rf_opponent_share: Option<f32>,

    /// Energy per bitten column that is not the target (the world's lever).
    #[serde(default)]
    pub bite_cost: f32,

    /// Share of the food's value given by touching (the world's lever).
    #[serde(default)]
    pub contact_share: f32,

    /// Mouth neurons per agent.
    #[serde(default)]
    pub mean_mouth_neurons: f32,

    /// Share of agents with a mouth sheet.
    #[serde(default)]
    pub mouth_share: f32,

    /// Share of the energy from edible food that came by bites (the rest by touching).
    #[serde(default)]
    pub bite_energy_share: Option<f32>,

    /// Share of bitten columns that were not the target (background bitten).
    #[serde(default)]
    pub bite_outside_share: Option<f32>,

    /// Share of the target's columns that bites took (bitten area vs object area).
    #[serde(default)]
    pub bite_cover: Option<f32>,

    /// Mean IoU of bites on edible items.
    #[serde(default)]
    pub good_bite_iou: Option<f32>,

    /// Mean IoU of bites: bitten columns vs the target's columns (1 = a perfect outline).
    #[serde(default)]
    pub bite_iou: Option<f32>,

    /// Share of bites with nothing in reach.
    #[serde(default)]
    pub air_bite_share: Option<f32>,

    /// Bites at an item in reach, per agent per 1000 ticks.
    #[serde(default)]
    pub bites_per_agent: f32,

    /// Share of items that drift.
    #[serde(default)]
    pub moving_share: f32,

    /// How fast items drift (the world's lever); moving share below.
    #[serde(default)]
    pub food_speed: f32,

    /// How far kind-B items are seen swaying (the world's lever).
    #[serde(default)]
    pub wobble_b: f32,

    /// Share of items that are decoys (the world's lever).
    #[serde(default)]
    pub pattern_swap: f32,

    /// Accuracy on still items.
    #[serde(default)]
    pub still_accuracy: Option<f32>,

    /// Accuracy on moving items.
    #[serde(default)]
    pub moving_accuracy: Option<f32>,

    /// Accuracy on honest items (pattern and photo agree).
    #[serde(default)]
    pub honest_accuracy: Option<f32>,

    /// Accuracy on decoys (items wearing the other kind's pattern): above 0.5,
    /// brains go by the photo, not the pattern.
    #[serde(default)]
    pub decoy_accuracy: Option<f32>,

    /// Items the eye draws per agent per tick (in view and nearest on some ray).
    #[serde(default)]
    pub eye_items_drawn: f32,

    /// Items the eye checks per agent per tick (those near its view).
    #[serde(default)]
    pub eye_items_checked: f32,
}

fn share(num: u64, den: u64) -> Option<f32> {
    (den > 0).then(|| num as f32 / den as f32)
}

fn csv_opt(v: Option<f32>) -> String {
    v.map(|x| format!("{x:.4}")).unwrap_or_default()
}

impl Window {
    pub const CSV_HEADER: &'static str = "tick,population,good_colour,ticks_since_flip,ate_good,ate_bad,accuracy,edible_share,births,deaths,reseeds,mean_lifespan,mean_generation,max_generation,mean_neurons,max_neurons,mean_synapses,mean_hidden_types,mean_learning_rate,mean_growth_rate,mean_mutation_rate,mean_energy,reproduced_share,accuracy_novice,accuracy_experienced,accuracy_post_flip,synapses_grown_rate,synapses_pruned_rate,children_per_death,old_age_share,mean_repro_energy,mean_child_share,lineages,top_lineage_share,brain_energy_share,mean_firing_rate,inhibitory_share,level,mean_sensor_neurons,mean_retina_pixels,body_sensor_share,red_share,green_share,blue_share,centre_share,selectivity,inhibitory_sensor_share,synapse_updates_per_tick,synapse_update_share,retina_contrast,greyscale,mean_genes,mean_sheets,sheet_sensor_share,mean_sheet_columns,tiled_share,mean_hebb_mix,unsupervised_share,mean_homeo_plus,norm_share,mean_childhood,childhood_share,rf_share,rf_width,rf_opponent_share,pattern_range,poison_energy,neuron_cost,meal_speed,one_pixel_cue,blind_pixels,retina_rows,off_middle_share,mean_sheet_rows,photo_kinds,panorama,reseed_copies,reseed_random_share,eye_items_checked,eye_items_drawn,decoy_accuracy,honest_accuracy,moving_accuracy,still_accuracy,pattern_swap,wobble_b,food_speed,moving_share,bites_per_agent,air_bite_share,bite_iou,good_bite_iou,bite_cover,bite_outside_share,bite_energy_share,mouth_share,mean_mouth_neurons,contact_share,bite_cost,auto_level,auto_steps_up,auto_steps_down,auto_progress,auto_boost,auto_boosts,food_regrowth,newcomer_lineage_share,abcd_share,mean_abcd_rate,abcd_a,abcd_b,abcd_c,abcd_d,abcd_change,camo_kinds,motion_sensor_share,mean_motion_cells,dials_on,dial_shape,dial_photo,dial_motion,dial_camo,dial_bites,dial_spread,easy_accuracy,hard_accuracy,hard_meal_share,dial_alike,photo_views,auto_step,boosts_kept,auto_rollbacks";

    pub fn csv_row(&self) -> String {
        format!(
            "{},{},{},{},{},{},{:.4},{:.4},{},{},{},{:.1},{:.2},{},{:.2},{},{:.1},{:.2},{:.5},{:.4},{:.4},{:.1},{},{},{},{},{:.3},{:.3},{},{},{:.1},{:.4},{},{:.4},{:.4},{:.5},{:.4},{},{:.2},{:.2},{:.4},{:.4},{:.4},{:.4},{:.4},{},{:.4},{:.1},{:.4},{:.4},{},{:.2},{:.3},{:.4},{:.2},{:.4},{:.4},{:.4},{:.4},{:.4},{:.1},{:.4},{:.4},{},{},{:.2},{:.1},{:.5},{},{:.3},{},{},{:.4},{:.2},{},{},{},{:.2},{:.4},{:.4},{},{},{},{},{:.4},{:.4},{:.4},{:.4},{:.4},{},{},{},{},{},{},{:.4},{:.4},{:.4},{:.4},{},{},{},{:.3},{},{},{:.3},{:.4},{:.4},{:.5},{:.3},{:.3},{:.3},{:.3},{:.4},{},{:.4},{:.2},{},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{},{},{},{:.3},{:.3},{:.3},{},{}",
            self.tick,
            self.population,
            self.good_colour,
            self.ticks_since_flip,
            self.ate_good,
            self.ate_bad,
            self.accuracy,
            self.edible_share,
            self.births,
            self.deaths,
            self.reseeds,
            self.mean_lifespan,
            self.mean_generation,
            self.max_generation,
            self.mean_neurons,
            self.max_neurons,
            self.mean_synapses,
            self.mean_hidden_types,
            self.mean_learning_rate,
            self.mean_growth_rate,
            self.mean_mutation_rate,
            self.mean_energy,
            csv_opt(self.reproduced_share),
            csv_opt(self.accuracy_novice),
            csv_opt(self.accuracy_experienced),
            csv_opt(self.accuracy_post_flip),
            self.synapses_grown_rate,
            self.synapses_pruned_rate,
            csv_opt(self.children_per_death),
            csv_opt(self.old_age_share),
            self.mean_repro_energy,
            self.mean_child_share,
            self.lineages,
            self.top_lineage_share,
            self.brain_energy_share,
            self.mean_firing_rate,
            self.inhibitory_share,
            self.level,
            self.mean_sensor_neurons,
            self.mean_retina_pixels,
            self.body_sensor_share,
            self.red_share,
            self.green_share,
            self.blue_share,
            self.centre_share,
            csv_opt(self.selectivity),
            self.inhibitory_sensor_share,
            self.synapse_updates_per_tick,
            self.synapse_update_share,
            self.retina_contrast,
            self.greyscale as u8,
            self.mean_genes,
            self.mean_sheets,
            self.sheet_sensor_share,
            self.mean_sheet_columns,
            self.tiled_share,
            self.mean_hebb_mix,
            self.unsupervised_share,
            self.mean_homeo_plus,
            self.norm_share,
            self.mean_childhood,
            self.childhood_share,
            self.rf_share,
            csv_opt(self.rf_width),
            csv_opt(self.rf_opponent_share),
            self.pattern_range,
            self.poison_energy,
            self.neuron_cost,
            csv_opt(self.meal_speed),
            self.one_pixel_cue,
            self.blind_pixels,
            self.retina_rows,
            self.off_middle_share,
            self.mean_sheet_rows,
            self.photo_kinds,
            self.panorama as u8,
            self.reseed_copies,
            self.reseed_random_share,
            self.eye_items_checked,
            self.eye_items_drawn,
            csv_opt(self.decoy_accuracy),
            csv_opt(self.honest_accuracy),
            csv_opt(self.moving_accuracy),
            csv_opt(self.still_accuracy),
            self.pattern_swap,
            self.wobble_b,
            self.food_speed,
            self.moving_share,
            self.bites_per_agent,
            csv_opt(self.air_bite_share),
            csv_opt(self.bite_iou),
            csv_opt(self.good_bite_iou),
            csv_opt(self.bite_cover),
            csv_opt(self.bite_outside_share),
            csv_opt(self.bite_energy_share),
            self.mouth_share,
            self.mean_mouth_neurons,
            self.contact_share,
            self.bite_cost,
            self.auto_level as u8,
            self.auto_steps_up,
            self.auto_steps_down,
            self.auto_progress,
            self.auto_boost as u8,
            self.auto_boosts,
            self.food_regrowth,
            self.newcomer_lineage_share,
            self.abcd_share,
            self.mean_abcd_rate,
            self.abcd_coef[0],
            self.abcd_coef[1],
            self.abcd_coef[2],
            self.abcd_coef[3],
            self.abcd_change,
            self.camo_kinds,
            self.motion_sensor_share,
            self.mean_motion_cells,
            self.dials_on as u8,
            self.dials.shape,
            self.dials.photo,
            self.dials.motion,
            self.dials.camo,
            self.dials.bites,
            self.dial_spread,
            csv_opt(self.easy_accuracy),
            csv_opt(self.hard_accuracy),
            csv_opt(self.hard_meal_share),
            self.dials.alike,
            self.photo_views,
            self.auto_step,
            self.boosts_kept,
            self.auto_rollbacks,
        )
    }
}

impl Stats {
    /// Called for every bite at an item in reach.
    pub fn record_bite(&mut self, b: &crate::world::Bite) {
        let c = &mut self.window;
        c.bites += 1;
        c.bite_iou_sum += b.iou() as f64;
        c.bite_cols += b.bitten as u64;
        c.bite_object_cols += b.object as u64;
        c.bite_inter_cols += b.inter as u64;
        c.bite_outside_cols += b.outside as u64;
        if b.good {
            c.good_bites += 1;
            c.good_bite_iou_sum += b.iou() as f64;
            c.bite_energy += b.energy.max(0.0) as f64;
        }
    }

    /// A bite at nothing within reach (`cols` columns bitten).
    pub fn record_air_bite(&mut self, cols: u32) {
        let c = &mut self.window;
        c.air_bites += 1;
        c.bite_cols += cols as u64;
        c.bite_outside_cols += cols as u64;
    }

    /// Called for every meal. `meals_before` = meals this agent had eaten
    /// before this one.
    pub fn record_meal(
        &mut self,
        good: bool,
        meals_before: u32,
        since_flip: u64,
        flip_period: u64,
        speed: f32,
        decoy: bool,
        moving: bool,
        lean: f32,
    ) {
        let c = &mut self.window;
        if lean != 0.0 {
            let (g, b) = if lean > 0.0 {
                (&mut c.hard_good, &mut c.hard_bad)
            } else {
                (&mut c.easy_good, &mut c.easy_bad)
            };
            *if good { g } else { b } += 1;
        }
        c.meal_speed_sum += speed as f64;
        let (g, b) = if decoy {
            (&mut c.decoy_good, &mut c.decoy_bad)
        } else {
            (&mut c.honest_good, &mut c.honest_bad)
        };
        *if good { g } else { b } += 1;
        let (g, b) = if moving {
            (&mut c.moving_good, &mut c.moving_bad)
        } else {
            (&mut c.still_good, &mut c.still_bad)
        };
        *if good { g } else { b } += 1;
        let (g, b) = if meals_before < NOVICE_MEALS {
            (&mut c.novice_good, &mut c.novice_bad)
        } else {
            (&mut c.experienced_good, &mut c.experienced_bad)
        };
        *if good { g } else { b } += 1;
        if flip_period > 0 && since_flip < flip_period / POST_FLIP_FRACTION {
            *if good {
                &mut c.post_flip_good
            } else {
                &mut c.post_flip_bad
            } += 1;
        }
    }

    pub fn take_window(
        &mut self,
        tick: u64,
        good_colour: u8,
        agents: &[Agent],
        food: &[Food],
        cfg: &Config,
    ) -> Window {
        let c = std::mem::take(&mut self.window);
        let n = agents.len().max(1) as f32;
        let mean = |f: &dyn Fn(&Agent) -> f32| agents.iter().map(f).sum::<f32>() / n;
        let meals = c.ate_good + c.ate_bad;

        // Synapse turnover since the last window, per agent per 1000 ticks.
        let grown = self.grown_dead
            + agents
                .iter()
                .map(|a| a.brain.synapses_grown as u64)
                .sum::<u64>();
        let pruned = self.pruned_dead
            + agents
                .iter()
                .map(|a| a.brain.synapses_pruned as u64)
                .sum::<u64>();
        let span = tick.saturating_sub(self.last_window_tick).max(1) as f32;
        let per = 1000.0 / (span * n);
        let grown_rate = grown.saturating_sub(self.grown_at_last_window) as f32 * per;
        let pruned_rate = pruned.saturating_sub(self.pruned_at_last_window) as f32 * per;
        self.grown_at_last_window = grown;
        self.pruned_at_last_window = pruned;
        self.last_window_tick = tick;

        // Lineages.
        let mut by_founder: HashMap<u64, usize> = HashMap::new();
        for a in agents {
            *by_founder.entry(a.founder).or_default() += 1;
        }
        let top = by_founder.values().copied().max().unwrap_or(0);

        // Energy budget, as spent on the last tick.
        let (mut brain_cost, mut total_cost) = (0.0f32, 0.0f32);
        let (mut inhib, mut neurons) = (0usize, 0usize);
        for a in agents {
            let b = cfg.neuron_cost * a.brain.len() as f32
                + cfg.synapse_cost * a.brain.synapse_count() as f32
                + cfg.spike_cost * a.brain.spikes_last_tick as f32;
            brain_cost += b;
            total_cost += b + cfg.base_cost + cfg.move_cost * a.speed;
            for &t in &a.brain.ntype {
                if !a.genome.types[t as usize].excitatory {
                    inhib += 1;
                }
            }
            neurons += a.brain.len();
        }

        // Brain work.
        let (mut upd_per_tick, mut syn_total) = (0.0f32, 0.0f32);
        for a in agents {
            if a.brain.ticks > 0 {
                upd_per_tick += a.brain.synapse_updates as f32 / a.brain.ticks as f32;
                syn_total += a.brain.synapse_count() as f32;
            }
        }

        // Genome: length, sheets, tiled layers.
        let mut sheet_rows = 0usize;
        let (mut sheet_neurons, mut sheets, mut hidden_t, mut tiled) =
            (0usize, 0usize, 0usize, 0usize);
        for a in agents {
            for t in &a.genome.types {
                match t.role {
                    Role::Sheet(_) => {
                        sheets += 1;
                        sheet_neurons += t.count as usize;
                        sheet_rows += t.rows as usize;
                    }
                    Role::Hidden => {
                        hidden_t += 1;
                        tiled += t.tiled as usize;
                    }
                    _ => {}
                }
            }
        }

        // Receptive fields: which stretch of the eye feeds each hidden neuron.
        let (mut hidden_n, mut rf_n, mut rf_opp) = (0usize, 0usize, 0usize);
        let mut rf_width_sum = 0.0f32;
        for a in agents {
            let b = &a.brain;
            let n = b.len();
            // Per post neuron: count, Σw, Σw·u, Σw·u², saw exc, saw inh.
            let mut acc = vec![(0u32, 0.0f32, 0.0f32, 0.0f32, false, false); n];
            for &(neuron, input) in &b.sensor_neurons {
                let Some((p, _)) = input_pixel(input as usize) else {
                    continue;
                };
                let u = (cfg.eye().place(p).0 as f32 + 0.5) / cfg.retina_pixels.max(1) as f32;
                let exc = a.genome.types[b.ntype[neuron as usize] as usize].excitatory;
                for syn in &b.out[neuron as usize] {
                    let e = &mut acc[syn.post as usize];
                    e.0 += 1;
                    e.1 += syn.w;
                    e.2 += syn.w * u;
                    e.3 += syn.w * u * u;
                    if exc {
                        e.4 = true;
                    } else {
                        e.5 = true;
                    }
                }
            }
            for (i, e) in acc.iter().enumerate() {
                if a.genome.types[b.ntype[i] as usize].role != Role::Hidden {
                    continue;
                }
                hidden_n += 1;
                if e.0 >= 2 && e.1 > 1e-6 {
                    rf_n += 1;
                    let m = e.2 / e.1;
                    rf_width_sum += (e.3 / e.1 - m * m).max(0.0).sqrt();
                    if e.4 && e.5 {
                        rf_opp += 1;
                    }
                }
            }
        }

        // What the eyes see: distance of each pixel from the background,
        // over the pixels drawn (a 2D eye draws its middle row and the
        // pixels its brain reads; see `world::sense`).
        let (mut contrast, mut contrast_n) = (0.0f32, 0usize);
        let ceye = cfg.eye();
        let mut drawn = vec![false; ceye.pixels()];
        for a in agents {
            let end = (N_BODY + ceye.pixels() * 3).min(a.last_sensors.len());
            if end <= N_BODY {
                continue;
            }
            for (p, d) in drawn.iter_mut().enumerate() {
                *d = ceye.rows <= 1 || ceye.place(p).1 == ceye.mid();
            }
            for &(_, input) in &a.brain.sensor_neurons {
                if let Some((p, _)) = input_pixel(input as usize) {
                    if let Some(d) = drawn.get_mut(p) {
                        *d = true;
                    }
                }
            }
            for (k, v) in a.last_sensors[N_BODY..end].iter().enumerate() {
                if drawn.get(k / 3).copied().unwrap_or(false) {
                    contrast += (v - cfg.background[k % 3]).abs();
                    contrast_n += 1;
                }
            }
        }

        // Eyes: which world values the sensor neurons read.
        let eye = cfg.eye();
        let px = eye.cols;
        let (mut sensors, mut body, mut centre) = (0usize, 0usize, 0usize);
        let mut off_middle = 0usize;
        let mut channel = [0usize; 3];
        let mut pixels_read = 0usize;
        let mut seen = vec![false; eye.pixels()];
        let mut inhib_sensors = 0usize;
        let mut motion_n = 0usize;
        for a in agents {
            seen.iter_mut().for_each(|v| *v = false);
            for &(neuron, input) in &a.brain.sensor_neurons {
                sensors += 1;
                if !a.genome.types[a.brain.ntype[neuron as usize] as usize].excitatory {
                    inhib_sensors += 1;
                }
                if crate::genome::input_motion(input as usize).is_some() {
                    motion_n += 1;
                    continue;
                }
                match input_pixel(input as usize) {
                    None => body += 1,
                    Some((p, c)) => {
                        channel[c] += 1;
                        let (col, row) = eye.place(p);
                        if col * 3 >= px && col * 3 < 2 * px {
                            centre += 1;
                        }
                        if row != eye.mid() {
                            off_middle += 1;
                        }
                        if p < seen.len() && !seen[p] {
                            seen[p] = true;
                            pixels_read += 1;
                        }
                    }
                }
            }
        }
        let retina = (sensors - body - motion_n).max(1) as f32;

        // Selectivity: how much faster an edible item lying is eaten than a
        // poison one (meals of each kind per item lying). The items lying are
        // averaged over the window when it was counted tick by tick, else
        // taken from the map now.
        let (edible_lying, poison_lying) = if c.edible_lying_sum + c.poison_lying_sum > 0 {
            (c.edible_lying_sum as f64, c.poison_lying_sum as f64)
        } else {
            let e = food.iter().filter(|f| f.kind == good_colour).count();
            (e as f64, (food.len() - e) as f64)
        };
        let selectivity = (c.ate_bad > 0 && edible_lying > 0.0 && poison_lying > 0.0).then(|| {
            ((c.ate_good as f64 / c.ate_bad as f64) / (edible_lying / poison_lying)) as f32
        });

        let w = Window {
            tick,
            population: agents.len(),
            good_colour,
            ticks_since_flip: tick - self.last_flip_tick,
            ate_good: c.ate_good,
            ate_bad: c.ate_bad,
            accuracy: share(c.ate_good, meals).unwrap_or(0.5),
            edible_share: if edible_lying + poison_lying > 0.0 {
                (edible_lying / (edible_lying + poison_lying)) as f32
            } else {
                0.5
            },
            selectivity,
            births: c.births,
            deaths: c.deaths,
            reseeds: self.reseeds - self.reseeds_at_last_window,
            mean_lifespan: share(c.lifespan_sum, c.deaths).unwrap_or(0.0),
            mean_generation: mean(&|a| a.generation as f32),
            max_generation: agents.iter().map(|a| a.generation).max().unwrap_or(0),
            mean_neurons: mean(&|a| a.brain.len() as f32),
            max_neurons: agents.iter().map(|a| a.brain.len()).max().unwrap_or(0),
            mean_synapses: mean(&|a| a.brain.synapse_count() as f32),
            mean_hidden_types: mean(&|a| a.genome.hidden_types() as f32),
            mean_learning_rate: mean(&|a| a.genome.learning_rate),
            mean_growth_rate: mean(&|a| a.genome.growth_rate),
            mean_mutation_rate: mean(&|a| a.genome.mutation_rate),
            mean_energy: mean(&|a| a.energy),
            accuracy_novice: share(c.novice_good, c.novice_good + c.novice_bad),
            accuracy_experienced: share(c.experienced_good, c.experienced_good + c.experienced_bad),
            accuracy_post_flip: share(c.post_flip_good, c.post_flip_good + c.post_flip_bad),
            synapses_grown_rate: grown_rate,
            synapses_pruned_rate: pruned_rate,
            reproduced_share: share(c.deaths_with_children, c.deaths),
            children_per_death: share(c.children_sum, c.deaths),
            old_age_share: share(c.old_age_deaths, c.deaths),
            mean_repro_energy: mean(&|a| a.genome.repro_energy),
            mean_child_share: mean(&|a| a.genome.child_share),
            lineages: by_founder.len(),
            top_lineage_share: top as f32 / n,
            brain_energy_share: if total_cost > 0.0 {
                brain_cost / total_cost
            } else {
                0.0
            },
            mean_firing_rate: mean(&|a| {
                if a.brain.is_empty() {
                    0.0
                } else {
                    a.brain.rate.iter().sum::<f32>() / a.brain.len() as f32
                }
            }),
            inhibitory_share: if neurons > 0 {
                inhib as f32 / neurons as f32
            } else {
                0.0
            },
            level: cfg.level,
            mean_sensor_neurons: sensors as f32 / n,
            mean_retina_pixels: pixels_read as f32 / n,
            body_sensor_share: share(body as u64, sensors as u64).unwrap_or(0.0),
            red_share: channel[0] as f32 / retina,
            green_share: channel[1] as f32 / retina,
            blue_share: channel[2] as f32 / retina,
            centre_share: centre as f32 / retina,
            inhibitory_sensor_share: share(inhib_sensors as u64, sensors as u64).unwrap_or(0.0),
            retina_contrast: if contrast_n > 0 {
                contrast / contrast_n as f32
            } else {
                0.0
            },
            greyscale: cfg.greyscale,
            pattern_range: crate::world::pattern_range(cfg),
            one_pixel_cue: crate::world::one_pixel_cue(cfg),
            blind_pixels: cfg.blind_pixels.len(),
            retina_rows: eye.rows,
            photo_kinds: [&cfg.photo_a, &cfg.photo_b]
                .iter()
                .filter(|n| n.as_deref().and_then(|n| cfg.photo(n)).is_some())
                .count() as u8,
            panorama: cfg.panorama.as_deref().and_then(|n| cfg.photo(n)).is_some(),
            reseed_copies: self.reseed_copies - self.reseed_copies_at_last_window,
            reseed_random_share: cfg.reseed_random_share,
            auto_level: cfg.auto_level,
            auto_steps_up: 0,
            auto_steps_down: 0,
            auto_progress: 0.0,
            auto_boost: cfg.auto_boost,
            auto_boosts: 0,
            food_regrowth: cfg.food_regrowth,
            newcomer_lineage_share: {
                let last = if self.founders_until > 0 {
                    self.founders_until
                } else {
                    cfg.initial_population as u64
                };
                agents.iter().filter(|a| a.founder > last).count() as f32 / n
            },
            off_middle_share: share(off_middle as u64, (sensors - body - motion_n) as u64)
                .unwrap_or(0.0),
            mean_sheet_rows: if sheets > 0 {
                sheet_rows as f32 / sheets as f32
            } else {
                0.0
            },
            poison_energy: cfg.poison_energy,
            neuron_cost: cfg.neuron_cost,
            meal_speed: {
                let meals = c.ate_good + c.ate_bad;
                (meals > 0).then(|| (c.meal_speed_sum / meals as f64) as f32)
            },
            mean_genes: mean(&|a| a.genome.genes() as f32),
            mean_sheets: sheets as f32 / n,
            sheet_sensor_share: share(sheet_neurons as u64, sensors as u64).unwrap_or(0.0),
            mean_sheet_columns: if sheets > 0 {
                sheet_neurons as f32 / sheets as f32
            } else {
                0.0
            },
            tiled_share: share(tiled as u64, hidden_t as u64).unwrap_or(0.0),
            mean_hebb_mix: mean(&|a| a.genome.hebb_mix),
            unsupervised_share: mean(&|a| {
                let t = a.brain.hebb_drive + a.brain.dop_drive;
                if t > 0.0 {
                    a.brain.hebb_drive / t
                } else {
                    0.0
                }
            }),
            mean_homeo_plus: mean(&|a| a.genome.homeo_plus),
            abcd_share: mean(&|a| (a.genome.abcd_rate > 0.0) as u8 as f32),
            mean_abcd_rate: mean(&|a| a.genome.abcd_rate),
            abcd_coef: {
                let on: Vec<_> = agents.iter().filter(|a| a.genome.abcd_rate > 0.0).collect();
                let m = on.len().max(1) as f32;
                std::array::from_fn(|k| on.iter().map(|a| a.genome.abcd[k]).sum::<f32>() / m)
            },
            abcd_change: {
                let on: Vec<_> = agents
                    .iter()
                    .filter(|a| a.genome.abcd_rate > 0.0 && a.brain.ticks > 0)
                    .collect();
                let m = on.len().max(1) as f32;
                on.iter()
                    .map(|a| {
                        a.brain.abcd_drive
                            / a.brain.synapse_count().max(1) as f32
                            / a.brain.ticks as f32
                            * 1000.0
                    })
                    .sum::<f32>()
                    / m
            },
            camo_kinds: cfg.camo.iter().filter(|&&c| c).count() as u8,
            motion_sensor_share: share(motion_n as u64, sensors as u64).unwrap_or(0.0),
            mean_motion_cells: motion_n as f32 / n,
            dials_on: cfg.dials.is_some(),
            dials: cfg.dials.unwrap_or_default(),
            dial_spread: if cfg.dials.is_some() {
                cfg.dial_spread
            } else {
                0.0
            },
            photo_views: cfg.photo_views,
            auto_step: 0.0,
            boosts_kept: 0,
            auto_rollbacks: 0,
            easy_accuracy: share(c.easy_good, c.easy_good + c.easy_bad),
            hard_accuracy: share(c.hard_good, c.hard_good + c.hard_bad),
            hard_meal_share: share(
                c.hard_good + c.hard_bad,
                c.hard_good + c.hard_bad + c.easy_good + c.easy_bad,
            ),
            norm_share: mean(&|a| (a.genome.in_norm > 0.0) as u8 as f32),
            mean_childhood: mean(&|a| a.genome.childhood),
            childhood_share: mean(&|a| a.in_childhood() as u8 as f32),
            rf_share: share(rf_n as u64, hidden_n as u64).unwrap_or(0.0),
            rf_width: (rf_n > 0).then(|| rf_width_sum / rf_n as f32),
            rf_opponent_share: share(rf_opp as u64, rf_n as u64),
            eye_items_checked: mean(&|a| a.eye_checked as f32 / a.age.max(1) as f32),
            eye_items_drawn: mean(&|a| a.eye_drawn as f32 / a.age.max(1) as f32),
            decoy_accuracy: share(c.decoy_good, c.decoy_good + c.decoy_bad),
            honest_accuracy: share(c.honest_good, c.honest_good + c.honest_bad),
            moving_accuracy: share(c.moving_good, c.moving_good + c.moving_bad),
            still_accuracy: share(c.still_good, c.still_good + c.still_bad),
            pattern_swap: cfg.pattern_swap,
            wobble_b: cfg.wobble_b,
            food_speed: cfg.food_speed,
            moving_share: cfg.moving_share,
            bites_per_agent: c.bites as f32 * per,
            air_bite_share: share(c.air_bites, c.bites + c.air_bites),
            bite_iou: (c.bites > 0).then(|| (c.bite_iou_sum / c.bites as f64) as f32),
            good_bite_iou: (c.good_bites > 0)
                .then(|| (c.good_bite_iou_sum / c.good_bites as f64) as f32),
            bite_cover: share(c.bite_inter_cols, c.bite_object_cols),
            bite_outside_share: share(c.bite_outside_cols, c.bite_cols),
            bite_energy_share: (c.bite_energy + c.contact_energy > 0.0)
                .then(|| (c.bite_energy / (c.bite_energy + c.contact_energy)) as f32),
            mouth_share: mean(&|a| (!a.brain.mouth_neurons.is_empty()) as u8 as f32),
            mean_mouth_neurons: mean(&|a| a.brain.mouth_neurons.len() as f32),
            contact_share: cfg.contact_share,
            bite_cost: cfg.bite_cost,
            synapse_updates_per_tick: upd_per_tick / n,
            synapse_update_share: if syn_total > 0.0 {
                upd_per_tick / syn_total
            } else {
                0.0
            },
        };
        self.reseeds_at_last_window = self.reseeds;
        self.reseed_copies_at_last_window = self.reseed_copies;
        w
    }
}
