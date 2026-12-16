//! Headless runner for long evolutions.
//!
//! evobrain run   [--preset level1..level41|forage|learn] [--level N] [--seed N]
//!                [--ticks N] [--every N]
//!                [--csv log.csv] [--save world.json] [--load world.json]
//!                [--config cfg.json] [--set key=json]...
//! evobrain config [--preset NAME]      print a config file to edit
//! evobrain bench [--hidden N] [--ticks N] [--drive X]   brain speed: lazy vs dense
//! evobrain probe --load FILE [--level N] [--set key=json]... [--ticks N] [--control]
//!     test a saved population, frozen (no births, no newcomers), in a
//!     changed world; `--control` runs it again with poison looking like
//!     food, to tell seeing from other causes
//! evobrain watch --load FILE --images DIR [--agent ID] [--ticks N] [--loops N]
//!     [--csv FILE] [--strip FILE.png] [--no-adapt]
//!     a saved brain watches a folder of images through its camera eye
//! evobrain report --load world.json [--out DIR]   files to share a run (summary.md, stats.csv, world.json)
//!
//! `--save` writes a save file with the stats history, the same format as
//! the app's `world.json`; `--load` reads both those and older bare worlds.
//! `--set key=json` changes any config field, e.g. `--set retina_rows=3`,
//! or `--set auto_level=true` to raise the level by itself (see `auto`).
//! `--photo-a FILE`, `--photo-b FILE`, `--panorama FILE` (run): your own
//! photos for kind A and B items (centre square, 32×32 greys) and a 360°
//! background (centre band, 360×60), kept in the world's config.

use evobrain_core::report;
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
        "bench" => bench(&args),
        "probe" => probe(&args),
        "watch" => watch(&args),
        "report" => report_cmd(&args),
        "config" => {
            let preset = arg(&args, "--preset").unwrap_or_else(|| "forage".into());
            let cfg =
                Config::preset(&preset).unwrap_or_else(|| die(&format!("unknown preset {preset}")));
            println!("{}", serde_json_pretty(&cfg));
        }
        _ => {
            eprintln!(
                "EvoBrain headless runner\n\n\
                 evobrain run [--preset level1..level44|forage|learn] [--level N] [--dials shape=0.5,motion=0.2,…] [--spread X] [--seed N] [--ticks N] [--every N] [--set key=json]...\n\
                 \x20            [--csv log.csv] [--save world.json] [--load world.json] [--config cfg.json]\n\
                 evobrain config [--preset NAME]   print an editable config\n\
                 evobrain bench [--hidden N] [--ticks N] [--drive X]   brain speed: lazy vs dense synapse updates\n\
                 evobrain probe --load FILE [--level N] [--set key=json]... [--ticks N] [--control]   test a frozen population in a changed world\n\
                 evobrain watch --load FILE --images DIR [--agent ID] [--ticks N] [--loops N] [--csv FILE] [--strip FILE.png] [--no-adapt]   a saved brain watches images\n\
                 evobrain report --load FILE [--out DIR]   write summary.md, stats.csv and world.json to share a run (e.g. with Claude)"
            );
        }
    }
}

fn serde_json_pretty(cfg: &Config) -> String {
    cfg.to_json_pretty()
}

/// A save file from the app or `run --save`, or an older bare world.
fn load(path: &str) -> (World, Vec<Window>) {
    let s = fs::read_to_string(path).unwrap_or_else(|e| die(&format!("{path}: {e}")));
    report::load_any(&s).unwrap_or_else(|e| die(&format!("{path}: {e}")))
}

/// Writes summary.md, stats.csv and world.json for a saved run into a
/// folder named after it (inside `--out`, default the current folder).
fn report_cmd(args: &[String]) {
    let path = arg(args, "--load").unwrap_or_else(|| die("report needs --load FILE"));
    let (world, history) = load(&path);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let r = report::build(&world, &history, "CLI", now);
    let dir = std::path::Path::new(&arg(args, "--out").unwrap_or_else(|| ".".into())).join(&r.name);
    fs::create_dir_all(&dir).unwrap_or_else(|e| die(&format!("{}: {e}", dir.display())));
    for (file, text) in [
        ("summary.md", &r.summary),
        ("stats.csv", &r.stats_csv),
        ("world.json", &r.world_json),
    ] {
        fs::write(dir.join(file), text).unwrap_or_else(|e| die(&format!("{file}: {e}")));
    }
    println!("{}", dir.display());
    eprintln!(
        "Attach the three files to a Claude chat (summary.md alone is enough for a quick look)."
    );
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

    let mut history: Vec<Window> = Vec::new();
    let mut world = if let Some(path) = arg(args, "--load") {
        let (w, h) = load(&path);
        history = h;
        w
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
    apply_dials(&mut world, args);
    // --set key=json changes any config field (after --level).
    apply_sets(&mut world, args);
    // --photo-a / --photo-b / --panorama FILE: your own photos.
    load_photos(&mut world, args);

    let mut csv = arg(args, "--csv").map(|p| {
        let mut f = fs::File::create(&p).unwrap_or_else(|e| die(&format!("{p}: {e}")));
        writeln!(f, "{}", Window::CSV_HEADER).unwrap();
        f
    });
    let save = arg(args, "--save");

    println!(
        "{:>3} {:>9} {:>5} {:>5} {:>5} {:>5} {:>5} {:>5} {:>5} {:>4} {:>6} {:>7} {:>6} {:>5} {:>5} {:>5} {:>6} {:>6} {:>6} {:>5} {:>6} {:>8} {:>8}",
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
        "genes",
        "sheet%",
        "brain%",
        "reseed",
        "copy",
        "upd",
        "µs/agent",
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
                "{:>3} {:>9} {:>5} {:>5.2} {:>5.2} {:>5} {:>5} {:>5} {:>5} {:>4} {:>6.1} {:>7.1} {:>6.1} {:>5.1} {:>5.1} {:>5.1} {:>6.0} {:>6.0} {:>6} {:>5} {:>6.1} {:>8.1} {:>8.0}",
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
                w.mean_genes,
                w.sheet_sensor_share * 100.0,
                w.brain_energy_share * 100.0,
                w.reseeds,
                w.reseed_copies,
                w.synapse_updates_per_tick,
                1e6 / (tps * w.population.max(1) as f64),
                tps
            );
            if let Some(f) = csv.as_mut() {
                writeln!(f, "{}", w.csv_row()).unwrap();
            }
            history.push(w);
            if let Some(p) = &save {
                if world.tick % (every * 20) == 0 {
                    fs::write(p, report::save_json(&world, &history))
                        .unwrap_or_else(|e| die(&format!("{p}: {e}")));
                }
            }
        }
    }
    if let Some(p) = &save {
        fs::write(p, report::save_json(&world, &history))
            .unwrap_or_else(|e| die(&format!("{p}: {e}")));
    }
    eprintln!(
        "done: {} ticks in {:.1}s",
        ticks,
        t0.elapsed().as_secs_f64()
    );
}

/// One big brain (default 2,000 hidden neurons) run with the lazy synapse
/// update and with the dense reference, same seed and inputs.
fn bench(args: &[String]) {
    use evobrain_core::brain::{benchmark_genome, Brain};
    use evobrain_core::rng::Rng;
    let hidden: u16 = arg(args, "--hidden")
        .map(|s| s.parse().unwrap_or_else(|_| die("bad hidden")))
        .unwrap_or(2000);
    let ticks: u32 = arg(args, "--ticks")
        .map(|s| s.parse().unwrap_or_else(|_| die("bad ticks")))
        .unwrap_or(2000);
    // Sensor input level: higher = busier brain.
    let drive: f32 = arg(args, "--drive")
        .map(|s| s.parse().unwrap_or_else(|_| die("bad drive")))
        .unwrap_or(1.0);
    let mut rng = Rng::new(1);
    let g = benchmark_genome(&mut rng, hidden);
    let brain = Brain::develop(&g, evobrain_core::genome::Eye::new(12, 1), &mut rng);
    println!(
        "brain: {} neurons, {} synapses ({:.0} per neuron), {} ticks",
        brain.len(),
        brain.synapse_count(),
        brain.synapse_count() as f32 / brain.len() as f32,
        ticks
    );
    // Inputs: a patch of 40 values that changes slowly; a meal now and then.
    let mut results = Vec::new();
    for dense in [true, false] {
        let mut b = brain.clone();
        let mut r = Rng::new(7);
        let mut sensors = vec![0.0f32; 40];
        let mut spikes = 0u64;
        let t0 = Instant::now();
        for t in 0..ticks {
            if t % 20 == 0 {
                for x in sensors.iter_mut() {
                    *x = drive * r.f32();
                }
            }
            let reward = match t % 300 {
                0 => 1.0,
                150 => -1.0,
                _ => 0.0,
            };
            if dense {
                b.step_reference(&g, &sensors, reward, 0.97, 200, &mut r);
            } else {
                b.step(&g, &sensors, reward, 0.97, 200, &mut r);
            }
            spikes += b.spikes_last_tick as u64;
        }
        let secs = t0.elapsed().as_secs_f64();
        let name = if dense { "every synapse" } else { "lazy (new)" };
        println!(
            "{name:13} {:8.1} ticks/s  {:7.3} ms/tick  {:9.0} synapse updates/tick  firing {:.1}% of neurons/tick",
            ticks as f64 / secs,
            1000.0 * secs / ticks as f64,
            b.synapse_updates as f64 / ticks as f64,
            100.0 * spikes as f64 / (ticks as f64 * b.len() as f64),
        );
        results.push(secs);
    }
    println!("speed-up: x{:.1}", results[0] / results[1]);
}

/// Test a saved population, frozen: no births (so no mutation) and no
/// random newcomers, in a world changed by `--level` and `--set key=json`
/// (any config field, e.g. `--set colour_a=[0.96,0.96,0.96]`). Measuring
/// only: nothing is selected. Prints the meals and the selectivity.
fn probe(args: &[String]) {
    let path = arg(args, "--load").unwrap_or_else(|| die("probe needs --load FILE"));
    let mut world = load(&path).0;
    if let Some(l) = arg(args, "--level") {
        world.set_level(l.parse().unwrap_or_else(|_| die("bad level")));
    }
    apply_dials(&mut world, args);
    let sets: Vec<&String> = args
        .windows(2)
        .filter(|w| w[0] == "--set")
        .map(|w| &w[1])
        .collect();
    if !sets.is_empty() {
        let mut cfg = serde_json::to_value(&world.cfg).expect("config to json");
        for s in sets {
            let (k, v) = s
                .split_once('=')
                .unwrap_or_else(|| die("--set needs key=json"));
            let v: serde_json::Value =
                serde_json::from_str(v).unwrap_or_else(|_| die(&format!("--set {k}: bad json")));
            match cfg.get_mut(k) {
                Some(slot) => *slot = v,
                None => die(&format!("--set: no config field {k}")),
            }
        }
        world.cfg = serde_json::from_value(cfg).unwrap_or_else(|e| die(&format!("--set: {e}")));
    }
    // A probe holds the world still: the level never changes by itself.
    world.cfg.auto_level = false;
    world.cfg.auto_boost = false;
    let ticks: u64 = arg(args, "--ticks")
        .map(|s| s.parse().unwrap_or_else(|_| die("bad ticks")))
        .unwrap_or(5000);
    world.cfg.max_population = 0;
    world.cfg.min_population = 0;
    let control = args.iter().any(|a| a == "--control").then(|| {
        // The same population in a world where poison looks like food.
        let mut w = world.clone();
        lookalike(&mut w.cfg);
        w
    });
    probe_once(world, ticks, "");
    if let Some(w) = control {
        probe_once(w, ticks, " (control: both kinds look alike)");
    }
}

/// Make kind B look exactly like kind A: same colour, no spot, same photo,
/// no wobble, no decoys. Whatever selectivity is left then does not come
/// from seeing the items.
fn lookalike(cfg: &mut Config) {
    // With dials, the items' look comes from the dials: drop them, keeping
    // the plain settings they made (the probe's world has no spread), so
    // the lines below apply.
    cfg.dials = None;
    cfg.camo[1] = cfg.camo[0];
    cfg.colour_b = cfg.colour_a;
    cfg.banded_b = false;
    cfg.core_a = None;
    cfg.photo_b = cfg.photo_a.clone();
    cfg.wobble_b = 0.0;
    cfg.pattern_swap = 0.0;
}

fn probe_once(mut world: World, ticks: u64, label: &str) {
    let _ = world.snapshot(); // start counting from here
    let start_pop = world.agents.len();
    for _ in 0..ticks {
        world.step();
    }
    let w = world.snapshot();
    let sel = w
        .selectivity
        .map(|s| format!("{s:.2}"))
        .unwrap_or_else(|| "-".into());
    println!(
        "level {} · {} ticks · agents {} → {} · meals {} good / {} poison · selectivity {}{}",
        world.cfg.level,
        ticks,
        start_pop,
        world.agents.len(),
        w.ate_good,
        w.ate_bad,
        sel,
        label
    );
}

/// A saved brain watches a folder of images (PNG/JPEG, in name order)
/// through its camera eye (`evobrain_core::camera`). Prints speed, spikes
/// per frame and how often the sensors of each retina pixel fire; can
/// write a CSV per frame and a strip image (one row per frame: what the
/// eye saw, then where the gaze was on the frame).
fn watch(args: &[String]) {
    use evobrain_core::camera::{Frame, Watcher};
    let path = arg(args, "--load").unwrap_or_else(|| die("watch needs --load FILE"));
    let world = load(&path).0;
    let dir = arg(args, "--images").unwrap_or_else(|| die("watch needs --images DIR"));
    let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| die(&format!("{dir}: {e}")))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            matches!(ext.as_str(), "png" | "jpg" | "jpeg")
        })
        .collect();
    files.sort();
    if files.is_empty() {
        die(&format!("{dir}: no PNG or JPEG images"));
    }
    // Frames as greyscale, at most 320 pixels wide (plenty for the eye).
    let frames: Vec<(usize, usize, Vec<u8>)> = files
        .iter()
        .map(|p| {
            let img = image::open(p).unwrap_or_else(|e| die(&format!("{}: {e}", p.display())));
            let img = if img.width() > 320 {
                img.thumbnail(320, 320 * img.height() / img.width().max(1))
            } else {
                img
            };
            let g = img.to_luma8();
            (g.width() as usize, g.height() as usize, g.into_raw())
        })
        .collect();

    // The agent: --agent ID, or the one with the best meal record.
    let agent = match arg(args, "--agent") {
        Some(id) => {
            let id: u64 = id.parse().unwrap_or_else(|_| die("bad agent id"));
            world
                .agents
                .iter()
                .find(|a| a.id == id)
                .unwrap_or_else(|| die(&format!("no agent {id}")))
        }
        None => world
            .agents
            .iter()
            .max_by_key(|a| a.ate_good as i64 - a.ate_bad as i64)
            .unwrap_or_else(|| die("no agents in this world")),
    };
    let ticks: u32 = arg(args, "--ticks")
        .map(|s| s.parse().unwrap_or_else(|_| die("bad ticks")))
        .unwrap_or(4);
    let loops: usize = arg(args, "--loops")
        .map(|s| s.parse().unwrap_or_else(|_| die("bad loops")))
        .unwrap_or(1);
    let mut w = Watcher::new(agent, &world.cfg);
    w.adapt = !args.iter().any(|a| a == "--no-adapt");
    println!(
        "agent {} (generation {}, {} good / {} poison meals, {} neurons) watches {} images × {} loops, {} ticks per frame",
        agent.id,
        agent.generation,
        agent.ate_good,
        agent.ate_bad,
        agent.brain.len(),
        frames.len(),
        loops,
        ticks
    );

    let mut csv = arg(args, "--csv").map(|p| {
        let mut f = std::fs::File::create(&p).unwrap_or_else(|e| die(&format!("{p}: {e}")));
        let px = world.cfg.retina_pixels;
        let cols: Vec<String> = (0..px).map(|p| format!("pixel{p}")).collect();
        writeln!(
            f,
            "frame,image,gaze_x,gaze_width,spikes,left,right,{}",
            cols.join(",")
        )
        .unwrap();
        f
    });
    let mut rows: Vec<(Vec<f32>, f32, f32)> = Vec::new();
    let t0 = Instant::now();
    for _ in 0..loops {
        for (k, (fw, fh, luma)) in frames.iter().enumerate() {
            let frame = Frame {
                width: *fw,
                height: *fh,
                luma,
            };
            let look = w.look(&frame, ticks, 0.0);
            let retina = w.retina();
            if let Some(f) = csv.as_mut() {
                let vals: Vec<String> = retina.iter().map(|v| format!("{v:.3}")).collect();
                writeln!(
                    f,
                    "{},{},{:.4},{:.4},{},{:.3},{:.3},{}",
                    w.frames - 1,
                    files[k].file_name().and_then(|n| n.to_str()).unwrap_or(""),
                    look.gaze.x,
                    look.gaze.width,
                    look.spikes,
                    look.motors[0],
                    look.motors[1],
                    vals.join(",")
                )
                .unwrap();
            }
            rows.push((retina, look.gaze.x, look.gaze.width));
        }
    }
    let secs = t0.elapsed().as_secs_f64().max(1e-9);
    println!(
        "{} frames in {:.2} s: {:.0} frames/s, {:.0} brain ticks/s, {:.1} spikes per frame",
        w.frames,
        secs,
        w.frames as f64 / secs,
        w.ticks as f64 / secs,
        w.spikes as f64 / w.frames.max(1) as f64
    );
    let max = w.pixel_spikes.iter().copied().max().unwrap_or(0).max(1);
    let bars = ['·', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let heat: String = w
        .pixel_spikes
        .iter()
        .map(|&c| bars[(c * 8 / max) as usize])
        .collect();
    println!("sensor spikes per pixel (left → right): {heat}");

    if let Some(p) = arg(args, "--strip") {
        // One row per frame: the retina (8 px per pixel), a gap, then the
        // frame's width (96 px) with the gaze drawn on it.
        let px = world.cfg.retina_pixels;
        let (cell, gap, bar) = (8u32, 6u32, 96u32);
        let width = px as u32 * cell + gap + bar;
        let height = rows.len() as u32 * 2;
        let mut img = image::GrayImage::new(width, height.max(1));
        for (r, (retina, gx, gw)) in rows.iter().enumerate() {
            for y in [r as u32 * 2, r as u32 * 2 + 1] {
                for (i, v) in retina.iter().enumerate() {
                    for dx in 0..cell {
                        img.put_pixel(i as u32 * cell + dx, y, image::Luma([(v * 255.0) as u8]));
                    }
                }
                let (a, b) = ((gx - gw / 2.0) * bar as f32, (gx + gw / 2.0) * bar as f32);
                for x in 0..bar {
                    let inside = (x as f32) >= a && (x as f32) < b;
                    let v = if inside { 220 } else { 40 };
                    img.put_pixel(px as u32 * cell + gap + x, y, image::Luma([v]));
                }
            }
        }
        img.save(&p).unwrap_or_else(|e| die(&format!("{p}: {e}")));
        println!("strip saved to {p}");
    }
}

/// `--set key=json` (repeatable): change any config field.
fn apply_sets(world: &mut World, args: &[String]) {
    let sets: Vec<&String> = args
        .windows(2)
        .filter(|w| w[0] == "--set")
        .map(|w| &w[1])
        .collect();
    if sets.is_empty() {
        return;
    }
    let mut cfg = serde_json::to_value(&world.cfg).expect("config to json");
    for s in sets {
        let (k, v) = s
            .split_once('=')
            .unwrap_or_else(|| die("--set needs key=json"));
        let v: serde_json::Value =
            serde_json::from_str(v).unwrap_or_else(|_| die(&format!("--set {k}: bad json")));
        match cfg.get_mut(k) {
            Some(slot) => *slot = v,
            None => die(&format!("--set: no config field {k}")),
        }
    }
    world.cfg = serde_json::from_value(cfg).unwrap_or_else(|e| die(&format!("--set: {e}")));
}

/// `--photo-a FILE`, `--photo-b FILE`, `--panorama FILE`: load your own
/// photos into the world's config (greyscale; items: the centre square at
/// 32×32; panorama: a centre band 6 times wider than tall, at 360×60).
fn load_photos(world: &mut World, args: &[String]) {
    use evobrain_core::photo::Photo;
    for (flag, pano) in [
        ("--photo-a", false),
        ("--photo-b", false),
        ("--panorama", true),
    ] {
        let Some(path) = arg(args, flag) else {
            continue;
        };
        let img = image::open(&path)
            .unwrap_or_else(|e| die(&format!("{path}: {e}")))
            .to_luma8();
        let (w, h) = (img.width(), img.height());
        let (cw, ch, tw, th) = if pano {
            let ch = (w / 6).min(h).max(1);
            (w, ch, 360, 60)
        } else {
            let s = w.min(h).max(1);
            (s, s, 32, 32)
        };
        let crop = image::imageops::crop_imm(&img, (w - cw) / 2, (h - ch) / 2, cw, ch).to_image();
        let small = image::imageops::resize(&crop, tw, th, image::imageops::FilterType::Lanczos3);
        let name = std::path::Path::new(&path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("photo")
            .to_string();
        let photo = Photo::new(&name, tw as usize, th as usize, small.into_raw());
        world.cfg.custom_photos.retain(|p| p.name != name);
        world.cfg.custom_photos.push(photo);
        match flag {
            "--photo-a" => world.cfg.photo_a = Some(name.clone()),
            "--photo-b" => world.cfg.photo_b = Some(name.clone()),
            _ => world.cfg.panorama = Some(name.clone()),
        }
        println!("{flag}: {path} → photo \"{name}\" ({tw}×{th})");
    }
}

/// `--dials shape=0.5,motion=0.2` sets dials (turning them on; unnamed
/// dials keep their value, or 0); `--spread X` sets how much they vary
/// across the map.
fn apply_dials(world: &mut World, args: &[String]) {
    use evobrain_core::config::Dial;
    if let Some(spec) = arg(args, "--dials") {
        let mut d = world.cfg.dials.unwrap_or_default();
        for part in spec.split(',').filter(|p| !p.is_empty()) {
            let (k, v) = part
                .split_once('=')
                .unwrap_or_else(|| die("--dials needs name=value,…"));
            let v: f32 = v
                .parse()
                .unwrap_or_else(|_| die(&format!("--dials {k}: bad number")));
            let dial = Dial::ALL
                .into_iter()
                .find(|x| {
                    x.name() == k
                        || (k == "camo" && *x == Dial::Camo)
                        || (k == "alike" && *x == Dial::Alike)
                })
                .unwrap_or_else(|| {
                    die(&format!(
                        "--dials: no dial {k} (shape, photo, motion, camo, bites, alike)"
                    ))
                });
            d.set(dial, v);
        }
        world.set_dials(d);
    }
    if let Some(x) = arg(args, "--spread") {
        world.cfg.dial_spread = x.parse().unwrap_or_else(|_| die("bad --spread"));
        world.refit_lean();
    }
}
