//! Auto level: raise the level by itself when the population has settled.
//!
//! Off by default (`Config::auto_level`). Every `PERIOD` ticks the world
//! takes a sample (population, meals of each kind, food lying, newcomers).
//! It steps the level up by one when, over the last `WINDOW` samples:
//!
//! * the population feeds itself (no newcomers from the safety net),
//! * its size has settled (the two halves of the window within `POP_TOL`),
//! * it picks the edible kind (selectivity ≥ `auto_min_selectivity`),
//! * and that has stopped improving (gain below `PLATEAU_GAIN`),
//!
//! after at least `auto_min_ticks` at the level. Then it watches the new
//! level for `TRIAL_TICKS`: if the population needs newcomers or falls
//! well below what it was, it goes back.
//!
//! With dials (the usual case), what the runs taught it:
//!
//! * **Adaptive steps.** A step raises the next dial (see
//!   `Dials::frontier`) by `step`, which starts at `START_STEP`. Each step
//!   that holds through its trial makes the next one half as big again (up
//!   to `MAX_STEP`); each collapse halves it (down to `MIN_STEP`). Early
//!   steps can be big (photo likeness 0 → 0.33 held easily); near a cliff
//!   they shrink by themselves (0.8 → 0.9 was the hard one).
//! * **Rollback.** Before each step the world keeps a copy of its agents;
//!   on a collapse it puts them back with the old dials, as if the step
//!   had not happened (by hand, this was "save, try, reload"). Only the
//!   smallest step waits longer after failing (twice as long each time, up
//!   to ×8), as numbered levels always do.
//!
//! The copy is not saved in the world file: a world saved during a trial
//! goes back by its dials only.

use crate::config::{Config, MAX_LEVEL};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Ticks between samples.
pub const PERIOD: u64 = 5_000;
/// Samples looked at to decide (100k ticks).
pub const WINDOW: usize = 20;
/// The two halves of the window may differ in population by this share.
pub const POP_TOL: f32 = 0.15;
/// Selectivity still rising by more than this share = not settled yet.
pub const PLATEAU_GAIN: f32 = 0.10;
/// Ticks after a step up during which a collapse sends the level back.
pub const TRIAL_TICKS: u64 = 150_000;
/// A collapse: the safety net adds newcomers, or the population (mean of
/// the last `COLLAPSE_SAMPLES` samples) falls below this share of what it
/// was. A harder level always costs some agents; that alone is not one.
pub const COLLAPSE_SHARE: f32 = 0.4;
pub const COLLAPSE_SAMPLES: usize = 4;
/// Dial step sizes (see the module notes).
pub const START_STEP: f32 = 0.1;
pub const MIN_STEP: f32 = 0.0125;
pub const MAX_STEP: f32 = 0.25;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
struct Sample {
    population: u32,
    ate_good: u64,
    ate_bad: u64,
    edible_lying: u64,
    poison_lying: u64,
    reseeds: u64,
}

/// Why the level is not going up yet (shown in the app).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Status {
    #[default]
    Off,
    /// Not enough samples or time at this level yet.
    Waiting,
    /// The safety net added newcomers in the window.
    Reseeding,
    /// Population still growing or shrinking.
    PopulationMoving,
    /// Selectivity below the bar.
    NotSelective,
    /// Selectivity still rising: let it run.
    StillImproving,
    /// Just stepped up: watching for a collapse.
    Trial,
    /// Already at the last level.
    TopLevel,
    /// Settled and selective; auto level is off, so it stays.
    Settled,
    /// Stuck below the bar, and no boost left at this level.
    NoBoostLeft,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct Trial {
    from: u8,
    since: u64,
    population: f32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AutoLevel {
    samples: VecDeque<Sample>,
    /// Meals since the last sample.
    ate_good: u64,
    ate_bad: u64,
    /// Items lying, summed tick by tick since the last sample, and the
    /// ticks counted.
    #[serde(default)]
    edible_lying_sum: u64,
    #[serde(default)]
    poison_lying_sum: u64,
    #[serde(default)]
    lying_ticks: u64,
    reseeds_seen: u64,
    /// Level seen at the last sample, and since when it has been on.
    level: u8,
    pub level_since: u64,
    trial: Option<Trial>,
    /// Failed tries per level (index = level).
    fails: Vec<u32>,
    pub steps_up: u64,
    pub steps_down: u64,
    pub status: Status,
    /// Share of the way to the next step (time at the level and window
    /// filled; 1 = everything but the stability tests is met).
    pub progress: f32,
    /// Last selectivity measured over the second half of the window.
    pub selectivity: Option<f32>,
    /// Boosts so far (cumulative) and at the current level.
    #[serde(default)]
    pub boosts: u64,
    #[serde(default)]
    pub boosts_here: u32,
    /// Size of the next dial step (0 = not started: `START_STEP`).
    #[serde(default)]
    pub step: f32,
    /// Collapses undone by putting the agents back.
    #[serde(default)]
    pub rollbacks: u64,
}

/// Boosts allowed per level; each makes brains `BOOST_COST` times as
/// expensive and food grow `BOOST_FOOD` times as fast (3 boosts: brains at
/// 42% of the level's price, food ×1.95). A new level starts from its own
/// settings again.
pub const MAX_BOOSTS: u32 = 3;
pub const BOOST_COST: f32 = 0.75;
pub const BOOST_FOOD: f32 = 1.25;

/// Apply one boost to the world's settings.
pub fn boost(cfg: &mut Config) {
    cfg.neuron_cost *= BOOST_COST;
    cfg.synapse_cost *= BOOST_COST;
    cfg.spike_cost *= BOOST_COST;
    cfg.food_regrowth *= BOOST_FOOD;
}

/// What the sample asks the world to do.
pub enum Action {
    Stay,
    Up(u8),
    Down(u8),
    /// Make brains cheaper and food more plentiful (see `boost`).
    Boost,
}

fn pooled(s: &[Sample]) -> Option<f32> {
    let (g, b, el, pl) = s.iter().fold((0, 0, 0, 0), |a, x| {
        (
            a.0 + x.ate_good,
            a.1 + x.ate_bad,
            a.2 + x.edible_lying,
            a.3 + x.poison_lying,
        )
    });
    if g + b < 20 || el == 0 || pl == 0 {
        return None;
    }
    // No poison meals at all: count half a meal so the ratio stays finite.
    let b = (b as f32).max(0.5);
    Some((g as f32 / b) / (el as f32 / pl as f32))
}

impl AutoLevel {
    pub fn record_meal(&mut self, good: bool) {
        if good {
            self.ate_good += 1;
        } else {
            self.ate_bad += 1;
        }
    }

    /// Count the items lying this tick. Selectivity divides meals by the
    /// items lying averaged over the period: on a grazed map a single count
    /// swings by half from one sample to the next.
    pub fn record_lying(&mut self, edible: usize, poison: usize) {
        self.edible_lying_sum += edible as u64;
        self.poison_lying_sum += poison as u64;
        self.lying_ticks += 1;
    }

    /// Ticks needed at `level` before stepping up from it: longer after
    /// each failed try at the level above.
    pub fn needed_ticks(&self, cfg: &Config, level: u8) -> u64 {
        // With dials, a failed step is answered by a smaller step; only
        // the smallest waits longer.
        if cfg.dials.is_some() && self.step() > MIN_STEP + 1e-6 {
            return cfg.auto_min_ticks;
        }
        let fails = self.fails_at(level.saturating_add(1)).min(3);
        cfg.auto_min_ticks << fails
    }

    /// The size of the next dial step.
    pub fn step(&self) -> f32 {
        if self.step <= 0.0 {
            START_STEP
        } else {
            self.step.clamp(MIN_STEP, MAX_STEP)
        }
    }

    pub fn fails_at(&self, level: u8) -> u32 {
        self.fails.get(level as usize).copied().unwrap_or(0)
    }

    /// Take a sample and decide. Called every `PERIOD` ticks.
    pub fn sample(
        &mut self,
        tick: u64,
        cfg: &Config,
        population: usize,
        edible_lying: usize,
        poison_lying: usize,
        reseeds_total: u64,
    ) -> Action {
        // Items lying: the period's average if it was counted (rounded to
        // a whole item, like the counts older samples hold), else now.
        let ticks = std::mem::take(&mut self.lying_ticks);
        let (el, pl) = (
            std::mem::take(&mut self.edible_lying_sum),
            std::mem::take(&mut self.poison_lying_sum),
        );
        let (edible_lying, poison_lying) = if ticks > 0 {
            ((el + ticks / 2) / ticks, (pl + ticks / 2) / ticks)
        } else {
            (edible_lying as u64, poison_lying as u64)
        };
        let s = Sample {
            population: population as u32,
            ate_good: std::mem::take(&mut self.ate_good),
            ate_bad: std::mem::take(&mut self.ate_bad),
            edible_lying,
            poison_lying,
            reseeds: reseeds_total.saturating_sub(self.reseeds_seen),
        };
        self.reseeds_seen = reseeds_total;

        // A level changed by hand (or a fresh world): start counting again.
        if cfg.level != self.level {
            self.level = cfg.level;
            self.level_since = tick;
            self.samples.clear();
            self.trial = None;
            self.boosts_here = 0;
        }
        self.samples.push_back(s);
        while self.samples.len() > WINDOW {
            self.samples.pop_front();
        }

        if !cfg.auto_level {
            self.trial = None;
        }
        if !cfg.auto_level && !cfg.auto_boost {
            self.status = Status::Off;
            self.progress = 0.0;
            return Action::Stay;
        }

        // Watching a fresh step up.
        if let Some(t) = self.trial {
            let recent: Vec<f32> = self
                .samples
                .iter()
                .rev()
                .take(COLLAPSE_SAMPLES)
                .map(|x| x.population as f32)
                .collect();
            let recent = recent.iter().sum::<f32>() / recent.len() as f32;
            if s.reseeds > 0 || recent < t.population * COLLAPSE_SHARE {
                let failed = cfg.level;
                if self.fails.len() <= failed as usize {
                    self.fails.resize(failed as usize + 1, 0);
                }
                self.fails[failed as usize] += 1;
                self.trial = None;
                self.steps_down += 1;
                self.step = (self.step() * 0.5).max(MIN_STEP);
                self.status = Status::Waiting;
                self.progress = 0.0;
                return Action::Down(t.from);
            }
            if tick - t.since < TRIAL_TICKS {
                self.status = Status::Trial;
                self.progress = (tick - t.since) as f32 / TRIAL_TICKS as f32;
                return Action::Stay;
            }
            // The step held: the next one may be bigger.
            self.trial = None;
            self.step = (self.step() * 1.5).min(MAX_STEP);
        }

        let needed = self.needed_ticks(cfg, cfg.level);
        let time = (tick - self.level_since) as f32 / needed.max(1) as f32;
        let fill = self.samples.len() as f32 / WINDOW as f32;
        self.progress = time.min(fill).min(1.0);

        let v: Vec<Sample> = self.samples.iter().copied().collect();
        let (a, b) = v.split_at(v.len() / 2);
        self.selectivity = pooled(b);

        if self.progress < 1.0 {
            self.status = Status::Waiting;
            return Action::Stay;
        }
        if v.iter().any(|s| s.reseeds > 0) {
            self.status = Status::Reseeding;
            return Action::Stay;
        }
        let mean =
            |s: &[Sample]| s.iter().map(|x| x.population as f32).sum::<f32>() / s.len() as f32;
        let (pa, pb) = (mean(a), mean(b));
        if (pb - pa).abs() > POP_TOL * pa.max(1.0) {
            self.status = Status::PopulationMoving;
            return Action::Stay;
        }
        let Some(sb) = self.selectivity else {
            self.status = Status::NotSelective;
            return Action::Stay;
        };
        if let Some(sa) = pooled(a) {
            if sb > sa * (1.0 + PLATEAU_GAIN) {
                self.status = Status::StillImproving;
                return Action::Stay;
            }
        }
        if sb < cfg.auto_min_selectivity {
            // Stuck below the bar: help the brains (cheaper, more food).
            if !cfg.auto_boost {
                self.status = Status::NotSelective;
                return Action::Stay;
            }
            if self.boosts_here >= MAX_BOOSTS {
                self.status = Status::NoBoostLeft;
                return Action::Stay;
            }
            self.boosts += 1;
            self.boosts_here += 1;
            self.status = Status::Waiting;
            self.progress = 0.0;
            return Action::Boost;
        }
        if !cfg.auto_level {
            self.status = Status::Settled;
            return Action::Stay;
        }
        let at_top = match cfg.dials {
            Some(d) => d.frontier().is_none(),
            None => cfg.level >= MAX_LEVEL,
        };
        if at_top {
            self.status = Status::TopLevel;
            return Action::Stay;
        }

        // Settled: next level, and watch it.
        let next = cfg.level + 1;
        self.trial = Some(Trial {
            from: cfg.level,
            since: tick,
            population: pb,
        });
        self.steps_up += 1;
        self.status = Status::Trial;
        self.progress = 0.0;
        Action::Up(next)
    }

    /// Mark the level change the world just made, so it is not taken for
    /// one made by hand.
    pub fn changed_to(&mut self, level: u8, tick: u64) {
        let trial = self.trial;
        self.level = level;
        self.level_since = tick;
        self.samples.clear();
        self.trial = trial;
        self.boosts_here = 0;
    }

    /// Mark the boost the world just applied: measure again from here.
    pub fn boosted(&mut self, tick: u64) {
        self.level_since = tick;
        self.samples.clear();
    }

    /// One line for the app.
    pub fn describe(&self, cfg: &Config) -> String {
        let sel = |s: Option<f32>| s.map(|x| format!("×{x:.1}")).unwrap_or("–".into());
        match self.status {
            Status::Off => "Off: the world only changes by hand".into(),
            Status::Settled => format!("Settled at {}", sel(self.selectivity)),
            Status::NoBoostLeft => format!(
                "Stuck at {} below ×{:.1}: all {MAX_BOOSTS} boosts used here",
                sel(self.selectivity),
                cfg.auto_min_selectivity
            ),
            Status::Waiting => {
                let needed = self.needed_ticks(cfg, cfg.level);
                let next = match cfg.dials.and_then(|d| d.frontier()) {
                    Some(f) => format!(" · next: {} +{:.3}", f.name(), self.step()),
                    None => String::new(),
                };
                format!(
                    "Settling in: {:.0}% of {}k ticks{next}",
                    self.progress * 100.0,
                    needed / 1000
                )
            }
            Status::Reseeding => "Waiting: the population still needs newcomers".into(),
            Status::PopulationMoving => "Waiting: the population is still changing".into(),
            Status::NotSelective => format!(
                "Waiting: selectivity {} below ×{:.1}",
                sel(self.selectivity),
                cfg.auto_min_selectivity
            ),
            Status::StillImproving => {
                format!("Waiting: still improving ({})", sel(self.selectivity))
            }
            Status::Trial => match cfg.dials {
                Some(d) => format!(
                    "Trying {}: agents put back if it collapses ({:.0}%)",
                    d.describe(),
                    self.progress * 100.0
                ),
                None => format!(
                    "Trying level {}: back down if it collapses ({:.0}%)",
                    cfg.level,
                    self.progress * 100.0
                ),
            },
            Status::TopLevel if cfg.dials.is_some() => "Every dial at its hardest".into(),
            Status::TopLevel => "Last level reached".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(level: u8) -> Config {
        let mut c = Config::at_level(level);
        c.auto_level = true;
        c.auto_min_ticks = 50_000;
        c
    }

    /// Feed `n` samples of a steady population with selectivity ×`sel`.
    fn feed(
        a: &mut AutoLevel,
        c: &Config,
        tick: &mut u64,
        n: usize,
        pop: usize,
        sel: u64,
        reseeds: &mut u64,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        for _ in 0..n {
            *tick += PERIOD;
            for _ in 0..sel * 10 {
                a.record_meal(true);
            }
            for _ in 0..10 {
                a.record_meal(false);
            }
            match a.sample(*tick, c, pop, 300, 300, *reseeds) {
                Action::Up(l) | Action::Down(l) => out.push(l),
                Action::Stay | Action::Boost => {}
            }
        }
        out
    }

    #[test]
    fn steps_up_once_settled() {
        let mut a = AutoLevel::default();
        let c = cfg(3);
        let (mut t, mut r) = (0, 0);
        assert!(feed(&mut a, &c, &mut t, 5, 150, 4, &mut r).is_empty());
        assert_eq!(a.status, Status::Waiting);
        let ups = feed(&mut a, &c, &mut t, 20, 150, 4, &mut r);
        assert_eq!(ups, vec![4]);
        assert_eq!(a.steps_up, 1);
    }

    #[test]
    fn dial_steps_grow_when_they_hold_and_shrink_on_a_collapse() {
        let mut c = Config::with_dials(crate::config::Dials::default());
        c.auto_level = true;
        c.auto_min_ticks = 50_000;
        let mut a = AutoLevel::default();
        let (mut t, mut r) = (0, 0);
        assert_eq!(a.step(), START_STEP);
        assert_eq!(feed(&mut a, &c, &mut t, 25, 150, 4, &mut r).len(), 1);
        // The trial passes: the next step is 1.5 times as big. (Still
        // settled, it steps up again right after.)
        let mut ups = 0;
        for _ in 0..(TRIAL_TICKS / PERIOD) as usize + 1 {
            ups += feed(&mut a, &c, &mut t, 1, 150, 4, &mut r).len();
        }
        assert!((a.step() - START_STEP * 1.5).abs() < 1e-6);
        assert_eq!(ups, 1, "the next step up, within the same samples");
        // A collapse (newcomers) during that trial: back, half the step.
        r += 5;
        let downs = feed(&mut a, &c, &mut t, 1, 150, 4, &mut r);
        assert_eq!(downs.len(), 1);
        assert!((a.step() - START_STEP * 0.75).abs() < 1e-6, "step {} status {:?}", a.step(), a.status);
        // With dials and steps left to shrink, no doubled wait.
        assert_eq!(a.needed_ticks(&c, c.level), c.auto_min_ticks);
    }

    #[test]
    fn stays_when_off_or_not_selective() {
        let mut a = AutoLevel::default();
        let mut c = cfg(3);
        c.auto_level = false;
        let (mut t, mut r) = (0, 0);
        assert!(feed(&mut a, &c, &mut t, 40, 150, 4, &mut r).is_empty());
        let mut a = AutoLevel::default();
        let c = cfg(3);
        assert!(feed(&mut a, &c, &mut t, 40, 150, 1, &mut r).is_empty());
        assert_eq!(a.status, Status::NotSelective);
    }

    #[test]
    fn boosts_when_stuck_then_stops() {
        let mut a = AutoLevel::default();
        let mut c = cfg(3);
        c.auto_level = false;
        c.auto_boost = true;
        let (mut t, r) = (0, 0);
        let mut boosts = 0;
        for _ in 0..200 {
            t += PERIOD;
            for _ in 0..12 {
                a.record_meal(true);
            }
            for _ in 0..10 {
                a.record_meal(false);
            }
            if let Action::Boost = a.sample(t, &c, 150, 300, 300, r) {
                boost(&mut c);
                a.boosted(t);
                boosts += 1;
            }
        }
        assert_eq!(boosts, MAX_BOOSTS);
        assert_eq!(a.status, Status::NoBoostLeft);
        let d = Config::at_level(3);
        assert!((c.neuron_cost / d.neuron_cost - 0.421875).abs() < 1e-4);
        // A new level starts again from its own settings and boosts.
        c.apply_level(4);
        a.changed_to(4, t);
        assert_eq!(a.boosts_here, 0);
        assert_eq!(c.neuron_cost, Config::at_level(4).neuron_cost);
    }

    #[test]
    fn selectivity_uses_items_lying_over_the_period() {
        // Edible items are eaten twice as fast per item lying. A grazed map
        // swings: the counts at sample time alone would say anything.
        let mut a = AutoLevel::default();
        let c = cfg(3);
        let mut t = 0;
        for i in 0..WINDOW as u64 {
            for k in 0..PERIOD {
                // 40 edible and 80 poison lying on average, half the time
                // 20/100, half the time 60/60.
                let (e, p) = if (k / 100) % 2 == 0 {
                    (20, 100)
                } else {
                    (60, 60)
                };
                a.record_lying(e, p);
            }
            for _ in 0..200 {
                a.record_meal(true);
            }
            for _ in 0..200 {
                a.record_meal(false);
            }
            t += PERIOD;
            // The count at sample time: alternately all edible, all poison.
            let (e, p) = if i % 2 == 0 { (119, 1) } else { (1, 119) };
            a.sample(t, &c, 150, e, p, 0);
        }
        let s = a.selectivity.expect("measured");
        assert!((s - 2.0).abs() < 0.01, "selectivity {s}");
    }

    #[test]
    fn steps_back_down_on_collapse_and_waits_longer() {
        let mut a = AutoLevel::default();
        let mut c = cfg(3);
        let (mut t, mut r) = (0, 0);
        assert_eq!(feed(&mut a, &c, &mut t, 25, 150, 4, &mut r), vec![4]);
        c.apply_level(4);
        a.changed_to(4, t);
        assert_eq!(a.status, Status::Trial);
        // Fewer agents at a harder level is not a collapse…
        assert!(feed(&mut a, &c, &mut t, 3, 90, 2, &mut r).is_empty());
        // …needing newcomers is.
        r += 5;
        assert_eq!(feed(&mut a, &c, &mut t, 1, 40, 1, &mut r), vec![3]);
        assert_eq!(a.steps_down, 1);
        assert_eq!(a.fails_at(4), 1);
        // Twice as long at level 3 before trying 4 again.
        assert_eq!(a.needed_ticks(&c, 3), 100_000);
        assert_eq!(a.needed_ticks(&c, 2), 50_000);
    }
}
