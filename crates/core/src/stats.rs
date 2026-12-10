//! Measurements of what evolution is doing. Read-only: nothing here feeds
//! back into the simulation.

use crate::world::{Agent, Food};
use serde::{Deserialize, Serialize};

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
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Stats {
    pub window: Counters,
    pub reseeds: u64,
    pub flips: u64,
    pub last_flip_tick: u64,
    reseeds_at_last_window: u64,
}

/// One row of the run log.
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
    /// Share of the agents that died in this window that had at least one
    /// child: how many managed to pass on their genes.
    #[serde(default)]
    pub reproduced_share: f32,
}

impl Window {
    pub const CSV_HEADER: &'static str = "tick,population,good_colour,ticks_since_flip,ate_good,ate_bad,accuracy,edible_share,births,deaths,reseeds,mean_lifespan,mean_generation,max_generation,mean_neurons,max_neurons,mean_synapses,mean_hidden_types,mean_learning_rate,mean_growth_rate,mean_mutation_rate,mean_energy,reproduced_share";

    pub fn csv_row(&self) -> String {
        format!(
            "{},{},{},{},{},{},{:.4},{:.4},{},{},{},{:.1},{:.2},{},{:.2},{},{:.1},{:.2},{:.5},{:.4},{:.4},{:.1},{:.4}",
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
            self.reproduced_share,
        )
    }
}

impl Stats {
    pub fn take_window(
        &mut self,
        tick: u64,
        good_colour: u8,
        agents: &[Agent],
        food: &[Food],
    ) -> Window {
        let c = std::mem::take(&mut self.window);
        let n = agents.len().max(1) as f32;
        let mean = |f: &dyn Fn(&Agent) -> f32| agents.iter().map(f).sum::<f32>() / n;
        let meals = c.ate_good + c.ate_bad;
        let w = Window {
            tick,
            population: agents.len(),
            good_colour,
            ticks_since_flip: tick - self.last_flip_tick,
            ate_good: c.ate_good,
            ate_bad: c.ate_bad,
            accuracy: if meals > 0 {
                c.ate_good as f32 / meals as f32
            } else {
                0.5
            },
            edible_share: if food.is_empty() {
                0.5
            } else {
                food.iter().filter(|f| f.kind == good_colour).count() as f32 / food.len() as f32
            },
            births: c.births,
            deaths: c.deaths,
            reseeds: self.reseeds - self.reseeds_at_last_window,
            mean_lifespan: if c.deaths > 0 {
                c.lifespan_sum as f32 / c.deaths as f32
            } else {
                0.0
            },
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
            reproduced_share: if c.deaths > 0 {
                c.deaths_with_children as f32 / c.deaths as f32
            } else {
                0.0
            },
        };
        self.reseeds_at_last_window = self.reseeds;
        w
    }
}
