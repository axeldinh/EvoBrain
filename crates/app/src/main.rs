#![cfg_attr(windows, windows_subsystem = "windows")]
//! EvoBrain viewer: one code base for Android, macOS, Windows and Linux.
//!
//! Shows the world, the brain of any agent you tap, and graphs of what
//! evolution is doing. The world is saved automatically and resumed on the
//! next launch.

use evobrain_core::genome::Role;
use evobrain_core::stats::Window;
use evobrain_core::{Config, SaveFile, World};
use macroquad::prelude::*;
use std::path::PathBuf;

const COLOUR_A: Color = Color::new(0.25, 0.80, 0.95, 1.0);
const COLOUR_B: Color = Color::new(1.00, 0.60, 0.20, 1.0);
const BG: Color = Color::new(0.06, 0.07, 0.09, 1.0);
const PANEL: Color = Color::new(0.10, 0.11, 0.14, 1.0);
const BUTTON: Color = Color::new(0.18, 0.20, 0.25, 1.0);
const TEXT: Color = Color::new(0.88, 0.90, 0.93, 1.0);
const DIM: Color = Color::new(0.55, 0.58, 0.64, 1.0);
const SPEEDS: [(u32, &str); 5] = [(1, "x1"), (5, "x5"), (25, "x25"), (100, "x100"), (0, "MAX")];
const HISTORY_EVERY: u64 = 500;
const HISTORY_MAX: usize = 1200;

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Brain,
    Graphs,
}

struct App {
    world: World,
    speed: usize,
    paused: bool,
    selected: Option<u64>,
    history: Vec<Window>,
    tab: Tab,
    save_path: Option<PathBuf>,
    last_save: f64,
    toast: Option<(String, f64)>,
    steps_per_sec: f32,
}

fn window_conf() -> Conf {
    // EVOBRAIN_WINDOW=WIDTHxHEIGHT overrides the desktop window size (handy to preview a phone layout).
    let (width, height) = std::env::var("EVOBRAIN_WINDOW")
        .ok()
        .and_then(|s| {
            let (a, b) = s.split_once('x')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        })
        .unwrap_or((1280, 800));
    Conf {
        window_title: "EvoBrain".to_owned(),
        window_width: width,
        window_height: height,
        high_dpi: true,
        sample_count: 4,
        ..Default::default()
    }
}

fn save_dir() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        return Some(PathBuf::from("/data/data/com.axeldinh.evobrain/files"));
    }
    #[cfg(target_os = "windows")]
    {
        return std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("EvoBrain"));
    }
    #[cfg(target_os = "macos")]
    {
        return std::env::var_os("HOME")
            .map(|p| PathBuf::from(p).join("Library/Application Support/EvoBrain"));
    }
    #[allow(unreachable_code)]
    std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share/evobrain"))
}

fn new_world(preset: &str) -> World {
    let seed = (macroquad::miniquad::date::now() * 1000.0) as u64;
    World::new(Config::preset(preset).unwrap_or_default(), seed)
}

impl App {
    fn new() -> App {
        let save_path = save_dir().map(|d| {
            let _ = std::fs::create_dir_all(&d);
            d.join("world.json")
        });
        let (world, history, toast) = match save_path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
        {
            Some(s) => match SaveFile::from_json(&s) {
                Ok(saved) => (
                    saved.world,
                    saved.history,
                    "Resumed your saved world".to_owned(),
                ),
                Err(_) => (
                    new_world("forage"),
                    Vec::new(),
                    "Saved world unreadable, started a new one".to_owned(),
                ),
            },
            None => (
                new_world("forage"),
                Vec::new(),
                "New world: tap an agent to see its brain".to_owned(),
            ),
        };
        App {
            world,
            speed: 2,
            paused: false,
            selected: None,
            history,
            tab: Tab::Brain,
            save_path,
            last_save: get_time(),
            toast: Some((toast, get_time())),
            steps_per_sec: 0.0,
        }
    }

    fn save(&mut self) {
        if let Some(p) = &self.save_path {
            // Clone-free: serialize a borrowed view via a temporary SaveFile.
            let file = SaveFile {
                world: std::mem::replace(&mut self.world, World::empty()),
                history: std::mem::take(&mut self.history),
            };
            let json = file.to_json();
            self.world = file.world;
            self.history = file.history;
            let tmp = p.with_extension("tmp");
            if std::fs::write(&tmp, json).is_ok() && std::fs::rename(&tmp, p).is_ok() {
                self.last_save = get_time();
                return;
            }
        }
        self.toast("Could not save");
    }

    fn toast(&mut self, s: &str) {
        self.toast = Some((s.to_owned(), get_time()));
    }

    fn simulate(&mut self) {
        if self.paused {
            self.steps_per_sec = 0.0;
            return;
        }
        let start = get_time();
        let (steps, _) = SPEEDS[self.speed];
        let budget = if steps == 0 { 0.014 } else { 0.025 };
        let mut done = 0u32;
        loop {
            if steps != 0 && done >= steps {
                break;
            }
            if get_time() - start > budget {
                break;
            }
            self.world.step();
            done += 1;
            if self.world.tick % HISTORY_EVERY == 0 {
                let w = self.world.snapshot();
                self.history.push(w);
                if self.history.len() > HISTORY_MAX {
                    // Keep the whole run visible: drop every other point.
                    let mut i = 0;
                    self.history.retain(|_| {
                        i += 1;
                        i % 2 == 0
                    });
                }
            }
        }
        let fps = 1.0 / get_frame_time().max(1e-3);
        self.steps_per_sec = 0.9 * self.steps_per_sec + 0.1 * done as f32 * fps;
    }
}

// ---------- tiny immediate-mode UI ----------

fn text(s: &str, x: f32, y: f32, size: f32, c: Color) {
    draw_text(s, x, y, size, c);
}

fn button(r: Rect, label: &str, size: f32, active: bool) -> bool {
    let (mx, my) = mouse_position();
    let hover = r.contains(vec2(mx, my));
    let col = if active {
        Color::new(0.25, 0.45, 0.70, 1.0)
    } else if hover {
        Color::new(0.24, 0.26, 0.32, 1.0)
    } else {
        BUTTON
    };
    draw_rectangle(r.x, r.y, r.w, r.h, col);
    let m = measure_text(label, None, size as u16, 1.0);
    text(
        label,
        r.x + (r.w - m.width) / 2.0,
        r.y + (r.h + m.height) / 2.0,
        size,
        TEXT,
    );
    hover && is_mouse_button_pressed(MouseButton::Left)
}

fn plot(
    r: Rect,
    title: &str,
    values: &[f32],
    lo: f32,
    hi: f32,
    col: Color,
    size: f32,
    reference: Option<f32>,
) {
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.08, 0.09, 0.11, 1.0));
    let last = values.last().copied().unwrap_or(0.0);
    let shown = if last != 0.0 && last.abs() < 0.1 {
        format!("{last:.4}")
    } else {
        format!("{last:.2}")
    };
    text(
        &format!("{title}: {shown}"),
        r.x + 6.0,
        r.y + size,
        size * 0.85,
        DIM,
    );
    let top = r.y + size * 1.3;
    let h = r.h - size * 1.3 - 4.0;
    let (lo, hi) = if hi - lo < 1e-6 {
        (lo, lo + 1.0)
    } else {
        (lo, hi)
    };
    let to_y = |v: f32| top + h * (1.0 - ((v - lo) / (hi - lo)).clamp(0.0, 1.0));
    if let Some(rv) = reference {
        let y = to_y(rv);
        draw_line(r.x, y, r.x + r.w, y, 1.0, Color::new(1.0, 1.0, 1.0, 0.15));
    }
    if values.len() >= 2 {
        let dx = r.w / (values.len() - 1) as f32;
        for i in 1..values.len() {
            draw_line(
                r.x + dx * (i - 1) as f32,
                to_y(values[i - 1]),
                r.x + dx * i as f32,
                to_y(values[i]),
                2.0,
                col,
            );
        }
    }
}

// ---------- drawing ----------

fn draw_world(app: &mut App, r: Rect) {
    let w = &app.world;
    let s = (r.w / w.cfg.width).min(r.h / w.cfg.height);
    let ox = r.x + (r.w - w.cfg.width * s) / 2.0;
    let oy = r.y + (r.h - w.cfg.height * s) / 2.0;
    draw_rectangle(
        ox,
        oy,
        w.cfg.width * s,
        w.cfg.height * s,
        Color::new(0.03, 0.04, 0.05, 1.0),
    );
    let fr = (2.2 * s).max(1.5);
    for f in &w.food {
        let c = if f.kind == 0 { COLOUR_A } else { COLOUR_B };
        draw_circle(ox + f.x * s, oy + f.y * s, fr, c);
    }
    let ar = (4.5 * s).max(3.0);
    let min_n = w.agents.iter().map(|a| a.brain.len()).min().unwrap_or(0) as f32;
    let max_n = w.agents.iter().map(|a| a.brain.len()).max().unwrap_or(1) as f32;
    for a in &w.agents {
        let x = ox + a.x * s;
        let y = oy + a.y * s;
        // Colour: brain size (small = grey-green, big = magenta).
        let t = if max_n > min_n {
            (a.brain.len() as f32 - min_n) / (max_n - min_n)
        } else {
            0.5
        };
        let c = Color::new(0.5 + 0.5 * t, 0.85 - 0.5 * t, 0.55 + 0.4 * t, 1.0);
        draw_circle(x, y, ar, c);
        draw_line(
            x,
            y,
            x + a.heading.cos() * ar * 1.8,
            y + a.heading.sin() * ar * 1.8,
            2.0,
            WHITE,
        );
        if Some(a.id) == app.selected {
            draw_circle_lines(x, y, ar * 2.2, 2.0, YELLOW);
            let range = w.cfg.eye_range * s;
            for side in [-1.0, 1.0] {
                let ang = a.heading + side * w.cfg.eye_half_fov;
                draw_line(
                    x,
                    y,
                    x + ang.cos() * range,
                    y + ang.sin() * range,
                    1.0,
                    Color::new(1.0, 1.0, 0.3, 0.4),
                );
            }
        }
    }
    // Tap to select the nearest agent.
    if is_mouse_button_pressed(MouseButton::Left) {
        let (mx, my) = mouse_position();
        if r.contains(vec2(mx, my)) {
            let best = w
                .agents
                .iter()
                .map(|a| {
                    (
                        a.id,
                        (ox + a.x * s - mx).powi(2) + (oy + a.y * s - my).powi(2),
                    )
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let reach = (ar * 6.0).max(screen_width().min(screen_height()) * 0.05);
            app.selected = best.filter(|b| b.1 < reach * reach).map(|b| b.0);
        }
    }
}

fn draw_brain(app: &App, r: Rect, u: f32) {
    let size = u * 0.8;
    let Some(a) = app
        .selected
        .and_then(|id| app.world.agents.iter().find(|a| a.id == id))
    else {
        text(
            "Tap an agent to see its brain.",
            r.x + u * 0.5,
            r.y + u * 1.2,
            size,
            DIM,
        );
        text(
            "Agent colour = brain size (green smallest, pink biggest).",
            r.x + u * 0.5,
            r.y + u * 2.3,
            size,
            DIM,
        );
        if app.selected.is_some() {
            text(
                "(The agent you followed has died.)",
                r.x + u * 0.5,
                r.y + u * 3.4,
                size,
                DIM,
            );
        }
        return;
    };
    let b = &a.brain;
    let lines = [
        format!(
            "Agent #{}  gen {}  age {}  children {}",
            a.id, a.generation, a.age, a.children
        ),
        format!(
            "Energy {:.0}  ate good {}  bad {}  dopamine {:+.2}",
            a.energy, a.ate_good, a.ate_bad, b.dopamine
        ),
        format!(
            "{} neurons ({} hidden types)  {} synapses  grown {}  pruned {}",
            b.len(),
            a.genome.hidden_types(),
            b.synapse_count(),
            b.synapses_grown,
            b.synapses_pruned
        ),
    ];
    for (i, l) in lines.iter().enumerate() {
        text(
            l,
            r.x + u * 0.5,
            r.y + u * (1.0 + 1.0 * i as f32),
            size,
            TEXT,
        );
    }
    let top = r.y + u * 3.6;
    let area = Rect::new(r.x + u, top, r.w - 2.0 * u, r.h - (top - r.y) - u * 2.6);
    let p = |i: usize| {
        let (x, y) = b.pos[i];
        vec2(area.x + x * area.w, area.y + y * area.h)
    };
    let w_max = a.genome.w_max.max(1e-3);
    for (pre, out) in b.out.iter().enumerate() {
        let exc = a.genome.types[b.ntype[pre] as usize].excitatory;
        let pa = p(pre);
        for syn in out {
            let pb = p(syn.post as usize);
            let alpha = 0.08 + 0.5 * (syn.w / w_max).min(1.0);
            let c = if exc {
                Color::new(0.3, 0.9, 0.5, alpha)
            } else {
                Color::new(1.0, 0.35, 0.35, alpha)
            };
            draw_line(pa.x, pa.y, pb.x, pb.y, 1.2, c);
        }
    }
    let nr = (u * 0.28).max(3.0);
    for i in 0..b.len() {
        let role = a.genome.types[b.ntype[i] as usize].role;
        let base = match role {
            Role::Sensor(s) if s < 6 => {
                if s < 3 {
                    COLOUR_A
                } else {
                    COLOUR_B
                }
            }
            Role::Sensor(_) => Color::new(0.7, 0.7, 1.0, 1.0),
            Role::Motor(_) => YELLOW,
            Role::Hidden => Color::new(0.85, 0.85, 0.85, 1.0),
        };
        let q = p(i);
        let lit = b.spiked[i] || b.rate[i] > 0.15;
        let c = if lit {
            WHITE
        } else {
            Color::new(base.r * 0.6, base.g * 0.6, base.b * 0.6, 1.0)
        };
        draw_circle(q.x, q.y, if lit { nr * 1.4 } else { nr }, c);
        if matches!(role, Role::Motor(_) | Role::Sensor(_)) {
            draw_circle_lines(q.x, q.y, nr * 1.6, 1.0, base);
        }
    }
    text(
        "Rings: blue/orange eyes, lilac hunger & taste, yellow wheels",
        r.x + u * 0.5,
        r.y + r.h - u * 1.2,
        size * 0.75,
        DIM,
    );
    text(
        "Lines: green excite, red inhibit. White = firing",
        r.x + u * 0.5,
        r.y + r.h - u * 0.3,
        size * 0.75,
        DIM,
    );
}

fn draw_graphs(app: &App, r: Rect, u: f32) {
    let h = &app.history;
    let size = u * 0.8;
    if h.len() < 2 {
        text(
            "Graphs appear after a few hundred ticks.",
            r.x + u * 0.5,
            r.y + u * 1.2,
            size,
            DIM,
        );
        return;
    }
    let series: [(&str, Vec<f32>, Option<f32>, Color); 7] = [
        (
            "Population",
            h.iter().map(|w| w.population as f32).collect(),
            None,
            WHITE,
        ),
        (
            "Good meals share",
            h.iter().map(|w| w.accuracy).collect(),
            None,
            COLOUR_A,
        ),
        (
            "Colour-blind would get",
            h.iter().map(|w| w.edible_share).collect(),
            None,
            DIM,
        ),
        (
            "Dead that had a child",
            h.iter().map(|w| w.reproduced_share).collect(),
            None,
            YELLOW,
        ),
        (
            "Mean neurons",
            h.iter().map(|w| w.mean_neurons).collect(),
            None,
            PINK,
        ),
        (
            "Mean synapses",
            h.iter().map(|w| w.mean_synapses).collect(),
            None,
            GREEN,
        ),
        (
            "Learning rate (gene)",
            h.iter().map(|w| w.mean_learning_rate).collect(),
            None,
            ORANGE,
        ),
    ];
    let cols = if r.w > r.h * 1.2 { 3 } else { 2 };
    let rows = series.len().div_ceil(cols);
    let gw = (r.w - u * (cols as f32 + 1.0) * 0.4) / cols as f32;
    let gh = (r.h - u * (rows as f32 + 1.0) * 0.4) / rows as f32;
    for (i, (name, vals, reference, col)) in series.iter().enumerate() {
        let cx = i % cols;
        let cy = i / cols;
        let rect = Rect::new(
            r.x + u * 0.4 + cx as f32 * (gw + u * 0.4),
            r.y + u * 0.4 + cy as f32 * (gh + u * 0.4),
            gw,
            gh,
        );
        let (lo, hi) = if name.starts_with("Good meals")
            || name.starts_with("Colour-blind")
            || name.starts_with("Dead that")
        {
            (0.0, 1.0)
        } else {
            let lo = vals.iter().cloned().fold(f32::MAX, f32::min).min(0.0);
            let hi = vals.iter().cloned().fold(f32::MIN, f32::max);
            (lo, hi * 1.05)
        };
        plot(rect, name, vals, lo, hi, *col, size, *reference);
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let mut app = App::new();
    #[cfg(not(target_os = "android"))]
    prevent_quit();

    loop {
        app.simulate();
        clear_background(BG);
        let (sw, sh) = (screen_width(), screen_height());
        let u = (sw.min(sh) / 30.0).clamp(14.0, 60.0);
        let font = u * 0.85;

        // --- Top bar ---
        let bar_h = u * 2.2;
        draw_rectangle(0.0, 0.0, sw, bar_h * 2.0, PANEL);
        let bw = u * 4.2;
        let bh = bar_h * 0.75;
        let by = (bar_h - bh) / 2.0;
        let mut x = u * 0.4;
        let mut next = |w: f32| {
            let r = Rect::new(x, by, w, bh);
            x += w + u * 0.3;
            r
        };
        if button(
            next(bw),
            if app.paused { "Play" } else { "Pause" },
            font,
            app.paused,
        ) {
            app.paused = !app.paused;
        }
        if button(next(bw), SPEEDS[app.speed].1, font, false) {
            app.speed = (app.speed + 1) % SPEEDS.len();
        }
        let learn = app.world.cfg.flip_period > 0;
        if button(
            next(bw * 1.3),
            if learn {
                "Colours flip"
            } else {
                "Colours fixed"
            },
            font,
            learn,
        ) {
            // An environmental lever, applied live to the running world.
            app.world.cfg.flip_period = if learn {
                0
            } else {
                Config::preset_learn().flip_period
            };
            app.toast(if learn {
                "Edible colour now stays fixed"
            } else {
                "Edible colour now swaps every 2500 ticks: learning pays"
            });
        }
        if button(next(bw), "Save", font, false) {
            app.save();
            app.toast("Saved");
        }
        if button(next(bw * 1.2), "New world", font, false) {
            let preset = if learn { "learn" } else { "forage" };
            app.world = new_world(preset);
            app.history.clear();
            app.selected = None;
            app.toast("Started a new world");
        }

        // --- Status line ---
        let w = &app.world;
        let max_gen = w.agents.iter().map(|a| a.generation).max().unwrap_or(0);
        let edible = if w.good_kind == 0 { COLOUR_A } else { COLOUR_B };
        let y2 = bar_h + bar_h * 0.6;
        text("Edible:", u * 0.5, y2, font, DIM);
        let ew = measure_text("Edible:", None, font as u16, 1.0).width;
        draw_circle(u * 0.5 + ew + u * 0.6, y2 - font * 0.3, u * 0.35, edible);
        let status = format!(
            "tick {}   agents {}   max gen {}   {:.0} ticks/s",
            w.tick,
            w.agents.len(),
            max_gen,
            app.steps_per_sec
        );
        text(&status, u * 0.5 + ew + u * 1.4, y2, font, TEXT);

        // --- Layout: world + panel ---
        let top = bar_h * 2.0;
        let landscape = sw > (sh - top) * 1.25;
        let (world_r, panel_r) = if landscape {
            let ws = (sh - top).min(sw * 0.58);
            (
                Rect::new(0.0, top, ws, sh - top),
                Rect::new(ws, top, sw - ws, sh - top),
            )
        } else {
            let ws = sw.min((sh - top) * 0.55);
            (
                Rect::new(0.0, top, sw, ws),
                Rect::new(0.0, top + ws, sw, sh - top - ws),
            )
        };
        draw_world(&mut app, world_r);

        draw_rectangle(panel_r.x, panel_r.y, panel_r.w, panel_r.h, PANEL);
        let tab_h = u * 1.8;
        let tw = (panel_r.w - u * 0.9) / 2.0;
        if button(
            Rect::new(panel_r.x + u * 0.3, panel_r.y + u * 0.3, tw, tab_h),
            "Brain",
            font,
            app.tab == Tab::Brain,
        ) {
            app.tab = Tab::Brain;
        }
        if button(
            Rect::new(panel_r.x + u * 0.6 + tw, panel_r.y + u * 0.3, tw, tab_h),
            "Evolution",
            font,
            app.tab == Tab::Graphs,
        ) {
            app.tab = Tab::Graphs;
        }
        let content = Rect::new(
            panel_r.x,
            panel_r.y + tab_h + u * 0.5,
            panel_r.w,
            panel_r.h - tab_h - u * 0.5,
        );
        match app.tab {
            Tab::Brain => draw_brain(&app, content, u),
            Tab::Graphs => draw_graphs(&app, content, u),
        }

        // --- Toast ---
        if let Some((msg, t)) = &app.toast {
            if get_time() - t < 3.0 {
                let m = measure_text(msg, None, font as u16, 1.0);
                let bx = (sw - m.width) / 2.0 - u * 0.6;
                let by = sh - u * 3.0;
                draw_rectangle(
                    bx,
                    by,
                    m.width + u * 1.2,
                    u * 1.8,
                    Color::new(0.0, 0.0, 0.0, 0.8),
                );
                text(msg, bx + u * 0.6, by + u * 1.2, font, TEXT);
            }
        }

        // --- Autosave ---
        if get_time() - app.last_save > 30.0 {
            app.save();
        }
        #[cfg(not(target_os = "android"))]
        if is_quit_requested() {
            app.save();
            break;
        }
        next_frame().await;
    }
}
