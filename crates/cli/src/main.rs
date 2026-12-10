//! Headless runner for long evolutions.
//!
//! evobrain run   [--preset level1..level4|forage|learn] [--level N] [--seed N]
//!                [--ticks N] [--every N]
//!                [--csv log.csv] [--save world.json] [--load world.json]
//!                [--config cfg.json]
//! evobrain config [--preset NAME]      print a config file to edit

use evobrain_core::stats::Window;
use evobrain_core::{Config, World};
use std::fs;
use std::io::Write;
use std::time::Instant;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("help");
    match cmd {
        "run" => run(&args),
        "config" => {
            let preset = arg(&args, "--preset").unwrap_or_else(|| "forage".into());
            let cfg =
                Config::preset(&preset).unwrap_or_else(|| die(&format!("unknown preset {preset}")));
            println!("{}", serde_json_pretty(&cfg));
        }
        _ => {
            eprintln!(
                "EvoBrain headless runner\n\n\
                 evobrain run [--preset level1..level4|forage|learn] [--level N] [--seed N] [--ticks N] [--every N]\n\
                 \x20            [--csv log.csv] [--save world.json] [--load world.json] [--config cfg.json]\n\
                 evobrain config [--preset NAME]   print an editable config"
            );
        }
    }
}

fn serde_json_pretty(cfg: &Config) -> String {
    cfg.to_json_pretty()
}

fn die(msg: &str) -> ! {
    eprintln!("error: {msg}");
    std::process::exit(1)
}

fn run(args: &[String]) {
    let seed: u64 = arg(args, "--seed")
        .map(|s| s.parse().unwrap_or_else(|_| die("bad seed")))
        .unwrap_or(1);
    let ticks: u64 = arg(args, "--ticks")
        .map(|s| s.parse().unwrap_or_else(|_| die("bad ticks")))
        .unwrap_or(200_000);
    let every: u64 = arg(args, "--every")
        .map(|s| s.parse().unwrap_or_else(|_| die("bad every")))
        .unwrap_or(1000);

    let mut world = if let Some(path) = arg(args, "--load") {
        let s = fs::read_to_string(&path).unwrap_or_else(|e| die(&format!("{path}: {e}")));
        World::from_json(&s).unwrap_or_else(|e| die(&format!("{path}: {e}")))
    } else {
        let cfg = if let Some(path) = arg(args, "--config") {
            let s = fs::read_to_string(&path).unwrap_or_else(|e| die(&format!("{path}: {e}")));
            Config::from_json(&s).unwrap_or_else(|e| die(&format!("{path}: {e}")))
        } else {
            let p = arg(args, "--preset").unwrap_or_else(|| "forage".into());
            Config::preset(&p).unwrap_or_else(|| die(&format!("unknown preset {p}")))
        };
        World::new(cfg, seed)
    };
    // --level N switches the environment (also on a loaded world).
    if let Some(l) = arg(args, "--level") {
        world.set_level(l.parse().unwrap_or_else(|_| die("bad level")));
    }

    let mut csv = arg(args, "--csv").map(|p| {
        let mut f = fs::File::create(&p).unwrap_or_else(|e| die(&format!("{p}: {e}")));
        writeln!(f, "{}", Window::CSV_HEADER).unwrap();
        f
    });
    let save = arg(args, "--save");

    println!(
        "{:>3} {:>9} {:>5} {:>5} {:>5} {:>5} {:>5} {:>5} {:>5} {:>4} {:>6} {:>7} {:>6} {:>5} {:>5} {:>6} {:>6} {:>8}",
        "lvl",
        "tick",
        "pop",
        "acc",
        "blind",
        "sel",
        "novic",
        "exper",
        "bred",
        "lin",
        "gen",
        "neurons",
        "syn",
        "sens",
        "pix",
        "brain%",
        "reseed",
        "ticks/s"
    );
    let t0 = Instant::now();
    let mut last = Instant::now();
    let start_tick = world.tick;
    while world.tick - start_tick < ticks {
        world.step();
        if world.tick % every == 0 {
            let w = world.snapshot();
            let tps = every as f64 / last.elapsed().as_secs_f64();
            last = Instant::now();
            let opt = |v: Option<f32>| v.map(|x| format!("{x:.2}")).unwrap_or("-".into());
            println!(
                "{:>3} {:>9} {:>5} {:>5.2} {:>5.2} {:>5} {:>5} {:>5} {:>5} {:>4} {:>6.1} {:>7.1} {:>6.1} {:>5.1} {:>5.1} {:>6.0} {:>6} {:>8.0}",
                w.level,
                w.tick,
                w.population,
                w.accuracy,
                w.edible_share,
                w.selectivity.map(|x| format!("{x:.1}")).unwrap_or("-".into()),
                opt(w.accuracy_novice),
                opt(w.accuracy_experienced),
                opt(w.reproduced_share),
                w.lineages,
                w.mean_generation,
                w.mean_neurons,
                w.mean_synapses,
                w.mean_sensor_neurons,
                w.mean_retina_pixels,
                w.brain_energy_share * 100.0,
                w.reseeds,
                tps
            );
            if let Some(f) = csv.as_mut() {
                writeln!(f, "{}", w.csv_row()).unwrap();
            }
            if let Some(p) = &save {
                if world.tick % (every * 20) == 0 {
                    fs::write(p, world.to_json()).unwrap_or_else(|e| die(&format!("{p}: {e}")));
                }
            }
        }
    }
    if let Some(p) = &save {
        fs::write(p, world.to_json()).unwrap_or_else(|e| die(&format!("{p}: {e}")));
    }
    eprintln!(
        "done: {} ticks in {:.1}s",
        ticks,
        t0.elapsed().as_secs_f64()
    );
}
