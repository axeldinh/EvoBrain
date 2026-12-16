//! Experiment reports: everything needed to look at a run somewhere else
//! (for instance to share it with Claude from the phone or the laptop).
//!
//! A report is three files:
//! * `summary.md`: a short, readable account of the run (level, settings
//!   that differ from the level's defaults, how the main stats moved, and
//!   the best eaters' brains),
//! * `stats.csv`: every recorded stats row ([`Window::CSV_HEADER`]),
//! * `world.json`: the save file itself ([`SaveFile`]), so the run can be
//!   resumed, probed or watched (`evobrain probe --load world.json`).
//!
//! Building a report only reads the world: it never changes the simulation.

use crate::config::level_info;
use crate::stats::Window;
use crate::world::{SaveFile, World, SAVE_VERSION};
use crate::Config;
use std::fmt::Write;

/// The files of a report, ready to write.
pub struct Report {
    /// Folder / file stem, e.g. `evobrain-L7-t1.2M-20261210-2130`.
    pub name: String,
    pub summary: String,
    pub stats_csv: String,
    pub world_json: String,
}

/// Reads an app save file ([`SaveFile`]) or a bare world (older CLI
/// saves), and returns the world with whatever stats history it holds.
pub fn load_any(s: &str) -> Result<(World, Vec<Window>), serde_json::Error> {
    match SaveFile::from_json(s) {
        Ok(f) => Ok((f.world, f.history)),
        Err(e) => World::from_json(s).map(|w| (w, Vec::new())).map_err(|_| e),
    }
}

/// A save file ([`SaveFile`], current version) for `world` and its stats
/// history, written through a borrowed view: no copy of the world.
pub fn save_json(world: &World, history: &[Window]) -> String {
    #[derive(serde::Serialize)]
    struct SaveRef<'a> {
        version: u32,
        world: &'a World,
        history: &'a [Window],
    }
    serde_json::to_string(&SaveRef {
        version: SAVE_VERSION,
        world,
        history,
    })
    .expect("save serializes")
}

/// `1234567` → `1.2M`, for names and tables.
pub fn compact_count(v: u64) -> String {
    match v {
        0..=9_999 => v.to_string(),
        10_000..=999_999 => format!("{}k", v / 1000),
        _ => format!("{:.1}M", v as f64 / 1e6),
    }
}

/// UTC date and time from Unix seconds: (`YYYYMMDD-HHMM`, `YYYY-MM-DD HH:MM`).
pub fn utc_stamp(unix_secs: u64) -> (String, String) {
    let days = (unix_secs / 86_400) as i64;
    let secs = unix_secs % 86_400;
    let (h, m) = (secs / 3600, (secs % 3600) / 60);
    // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(mo <= 2);
    (
        format!("{y:04}{mo:02}{d:02}-{h:02}{m:02}"),
        format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02} UTC"),
    )
}

fn opt(v: Option<f32>, digits: usize) -> String {
    v.map(|x| format!("{x:.digits$}"))
        .unwrap_or_else(|| "–".into())
}

/// Settings of `cfg` that differ from the defaults of its level.
fn config_changes(cfg: &Config) -> Vec<(String, String, String)> {
    let now = serde_json::to_value(cfg).unwrap_or_default();
    let base = serde_json::to_value(Config::at_level(cfg.level)).unwrap_or_default();
    let (Some(now), Some(base)) = (now.as_object(), base.as_object()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (k, v) in now {
        let b = base.get(k).cloned().unwrap_or(serde_json::Value::Null);
        if *v != b {
            out.push((k.clone(), v.to_string(), b.to_string()));
        }
    }
    out
}

/// Builds a report. `source` says where it comes from ("Android app",
/// "macOS app", "CLI"…), `unix_secs` is the current time.
pub fn build(world: &World, history: &[Window], source: &str, unix_secs: u64) -> Report {
    let (stamp, date) = utc_stamp(unix_secs);
    let cfg = &world.cfg;
    let name = format!(
        "evobrain-L{}-t{}-{}",
        cfg.level,
        compact_count(world.tick),
        stamp
    );
    let (lname, ldesc) = level_info(cfg.level);
    let mut s = String::new();

    match cfg.dials {
        Some(d) => {
            let _ = writeln!(s, "# EvoBrain experiment: dials {}\n", d.describe());
        }
        None => {
            let _ = writeln!(s, "# EvoBrain experiment: level {} ({lname})\n", cfg.level);
        }
    }
    let _ = writeln!(
        s,
        "Exported {date} from the {source}, build `{}`.\n",
        option_env!("GITHUB_SHA").map_or("local", |v| &v[..v.len().min(7)])
    );
    let _ = writeln!(
        s,
        "Files: `summary.md` (this), `stats.csv` (one row every few hundred \
         ticks, columns as in `Window::CSV_HEADER`), `world.json` (save file \
         version {SAVE_VERSION}: resume it in the app, or use it with \
         `evobrain run|probe|watch|report --load world.json`).\n"
    );

    // --- Now ---
    let agents = &world.agents;
    let n = agents.len().max(1) as f32;
    let max_gen = agents.iter().map(|a| a.generation).max().unwrap_or(0);
    let mean_neurons = agents.iter().map(|a| a.brain.len()).sum::<usize>() as f32 / n;
    let mean_syn = agents
        .iter()
        .map(|a| a.brain.synapse_count())
        .sum::<usize>() as f32
        / n;
    let mut founders: Vec<u64> = agents.iter().map(|a| a.founder).collect();
    founders.sort_unstable();
    founders.dedup();
    let _ = writeln!(s, "## Now\n");
    match cfg.dials {
        Some(d) => {
            let _ = writeln!(
                s,
                "- Dials: {} (shape {:.2}, motion {:.2}, bites {:.2}, camouflage {:.2}, photo {:.2}); map spread {:.2}",
                d.describe(),
                d.shape,
                d.motion,
                d.bites,
                d.camo,
                d.photo,
                cfg.dial_spread
            );
        }
        None => {
            let _ = writeln!(s, "- Level {}: {ldesc}", cfg.level);
        }
    }
    let _ = writeln!(
        s,
        "- Tick {} ({}), {} agents, {} founder lineages, max generation {max_gen}",
        world.tick,
        compact_count(world.tick),
        agents.len(),
        founders.len()
    );
    let _ = writeln!(
        s,
        "- Brains: {mean_neurons:.1} neurons and {mean_syn:.1} synapses on average"
    );
    let _ = writeln!(
        s,
        "- Edible kind now: {} · reseeds so far: {} ({} copies of survivors, {:.0}% random setting) · level changes: {}",
        world.good_kind,
        world.stats.reseeds,
        world.stats.reseed_copies,
        world.cfg.reseed_random_share * 100.0,
        world.stats.level_changes
    );
    let _ = writeln!(
        s,
        "- Auto level: {} · steps up {} · back down {} · auto boost: {} ({} so far, {} at this level) · {}",
        if cfg.auto_level { "on" } else { "off" },
        world.auto.steps_up,
        world.auto.steps_down,
        if cfg.auto_boost { "on" } else { "off" },
        world.auto.boosts,
        world.auto.boosts_here,
        world.auto.describe(cfg)
    );
    if let Some(w) = history.last() {
        let _ = writeln!(
            s,
            "- Last stats row (tick {}): selectivity ×{} · accuracy {:.2} · \
             novice/experienced accuracy {}/{} · brain energy share {:.0}% · \
             pixels read {:.1} · one-pixel cue left {:.2}",
            w.tick,
            opt(w.selectivity, 2),
            w.accuracy,
            opt(w.accuracy_novice, 2),
            opt(w.accuracy_experienced, 2),
            w.brain_energy_share * 100.0,
            w.mean_retina_pixels,
            w.one_pixel_cue,
        );
    }
    s.push('\n');

    // --- Settings ---
    let changes = config_changes(cfg);
    let _ = writeln!(
        s,
        "## Settings that differ from level {}'s defaults\n",
        cfg.level
    );
    if changes.is_empty() {
        let _ = writeln!(s, "None: the level's defaults.\n");
    } else {
        let _ = writeln!(s, "| Setting | Now | Default |\n|---|---|---|");
        for (k, v, b) in &changes {
            let _ = writeln!(s, "| `{k}` | {v} | {b} |");
        }
        s.push('\n');
    }

    // --- Trend ---
    let _ = writeln!(s, "## How it went\n");
    if history.is_empty() {
        let _ = writeln!(s, "No stats history in this save.\n");
    } else {
        let rows = 16usize;
        let step = (history.len() as f32 / rows as f32).max(1.0);
        let mut picks: Vec<usize> = (0..rows)
            .map(|i| (i as f32 * step) as usize)
            .filter(|&i| i < history.len())
            .collect();
        picks.push(history.len() - 1);
        picks.dedup();
        let _ = writeln!(
            s,
            "{} stats rows from tick {} to {} (all of them in `stats.csv`).\n",
            history.len(),
            history[0].tick,
            history[history.len() - 1].tick
        );
        let _ = writeln!(
            s,
            "| tick | lvl | pop | sel | acc | novice | exper | gen | lineages | neurons | synapses | genes | pixels | sheets% | brain% | hebb | reseeds |"
        );
        let _ = writeln!(s, "|{}", "---|".repeat(17));
        for i in picks {
            let w = &history[i];
            let _ = writeln!(
                s,
                "| {} | {} | {} | {} | {:.2} | {} | {} | {:.1} | {} | {:.1} | {:.1} | {:.1} | {:.1} | {:.0} | {:.0} | {:.3} | {} |",
                compact_count(w.tick),
                w.level,
                w.population,
                opt(w.selectivity, 2),
                w.accuracy,
                opt(w.accuracy_novice, 2),
                opt(w.accuracy_experienced, 2),
                w.mean_generation,
                w.lineages,
                w.mean_neurons,
                w.mean_synapses,
                w.mean_genes,
                w.mean_retina_pixels,
                w.sheet_sensor_share * 100.0,
                w.brain_energy_share * 100.0,
                w.mean_hebb_mix,
                w.reseeds,
            );
        }
        s.push('\n');
    }

    // --- Best eaters ---
    let mut best: Vec<_> = agents.iter().collect();
    best.sort_by_key(|a| std::cmp::Reverse((a.ate_good as i64 - a.ate_bad as i64, a.age)));
    let _ = writeln!(s, "## Best eaters now (edible minus poison meals)\n");
    if best.is_empty() {
        let _ = writeln!(s, "No agents alive.\n");
    } else {
        let _ = writeln!(
            s,
            "| id | founder | gen | age | energy | edible | poison | children | neurons | synapses | genes | hidden types | sensor types | sheets | hebb | ABCD rule | childhood |"
        );
        let _ = writeln!(s, "|{}", "---|".repeat(17));
        for a in best.iter().take(5) {
            let g = &a.genome;
            let _ = writeln!(
                s,
                "| {} | {} | {} | {} | {:.0} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {:.3} | {} | {:.0} |",
                a.id,
                a.founder,
                a.generation,
                a.age,
                a.energy,
                a.ate_good,
                a.ate_bad,
                a.children,
                a.brain.len(),
                a.brain.synapse_count(),
                g.genes(),
                g.hidden_types(),
                g.sensor_types(),
                g.sheets(),
                g.hebb_mix,
                if g.abcd_rate > 0.0 {
                    format!(
                        "{:.3}×({:+.1},{:+.1},{:+.1},{:+.1})",
                        g.abcd_rate, g.abcd[0], g.abcd[1], g.abcd[2], g.abcd[3]
                    )
                } else {
                    "off".into()
                },
                g.childhood,
            );
        }
        s.push('\n');
    }

    let mut stats_csv = String::with_capacity(history.len() * 400 + 1000);
    stats_csv.push_str(Window::CSV_HEADER);
    stats_csv.push('\n');
    for w in history {
        stats_csv.push_str(&w.csv_row());
        stats_csv.push('\n');
    }

    let world_json = save_json(world, history);

    Report {
        name,
        summary: s,
        stats_csv,
        world_json,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(utc_stamp(0).0, "19700101-0000");
        // 2026-12-10 21:30 UTC
        assert_eq!(utc_stamp(1_796_938_200).1, "2026-12-10 21:30 UTC");
        assert_eq!(utc_stamp(951_782_400).0, "20000229-0000");
    }

    #[test]
    fn report_round_trips() {
        let mut w = World::new(Config::at_level(7), 3);
        w.cfg.flip_period = 1234;
        let mut hist = Vec::new();
        for _ in 0..4 {
            for _ in 0..500 {
                w.step();
            }
            hist.push(w.snapshot());
        }
        let r = build(&w, &hist, "test", 1_796_938_200);
        assert!(r.name.starts_with("evobrain-L7-t2000-20261210"));
        assert!(r.summary.contains("`flip_period` | 1234"));
        assert_eq!(r.stats_csv.lines().count(), 5);
        let (w2, h2) = load_any(&r.world_json).unwrap();
        assert_eq!((w2.tick, h2.len()), (w.tick, 4));
        // A bare world (older CLI saves) loads too.
        let (w3, h3) = load_any(&w.to_json()).unwrap();
        assert_eq!((w3.tick, h3.len()), (w.tick, 0));
    }
}
