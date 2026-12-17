#![cfg_attr(windows, windows_subsystem = "windows")]
//! EvoBrain viewer: one code base for Android, macOS, Windows and Linux.
//!
//! Shows the world, the brain of any agent you tap, and graphs of what
//! evolution is doing, grouped by theme. The world view can be switched off
//! so the frame time goes to simulating. The world is saved automatically
//! and resumed on the next launch.

#[cfg(target_os = "android")]
mod android_cam;
#[cfg(target_os = "android")]
mod android_gyro;
mod share;
mod webcam;

use evobrain_core::auto::MAX_BOOSTS;
use evobrain_core::camera::{eye_height, Frame, Watcher};
use evobrain_core::config::{
    level_info, FIRST_BITE_LEVEL, FIRST_CAMO_LEVEL, FIRST_GREY_LEVEL, FIRST_MOTION_LEVEL,
    FIRST_PHOTO_LEVEL, MAX_LEVEL,
};
use evobrain_core::genome::{input_pixel, Role, N_BODY};
use evobrain_core::stats::{Window, NOVICE_MEALS};
use evobrain_core::world::{
    core_colour, food_colour, rock_colour, seen_pos, Agent, Food, SAVE_VERSION,
};
use evobrain_core::{Config, SaveFile, World};
use macroquad::prelude::*;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

// ---------- palette ----------

const fn rgb(hex: u32) -> Color {
    Color::new(
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
        1.0,
    )
}
fn alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
}
fn c3(v: [f32; 3]) -> Color {
    Color::new(v[0], v[1], v[2], 1.0)
}
/// Base colour of a food kind in the current level.
fn kind_colour(cfg: &Config, kind: u8) -> Color {
    c3(if kind == 0 {
        cfg.colour_a
    } else {
        cfg.colour_b
    })
}
/// A food item: a disc, with a middle of another grey (`core` = (width,
/// colour)): kind B's dark spot, or kind A's own middle.
fn draw_item(x: f32, y: f32, r: f32, c: Color, core: Option<(f32, Color)>) {
    draw_circle(x, y, r, c);
    if let Some((width, cc)) = core {
        draw_circle(x, y, r * width, cc);
    }
}

thread_local! {
    /// Photos as textures, by name (made once).
    static PHOTO_TEX: RefCell<HashMap<String, Texture2D>> = RefCell::new(HashMap::new());
}

/// The photo items of `kind` show (levels 21+, or your own), as a texture.
fn photo_texture(cfg: &Config, kind: u8) -> Option<Texture2D> {
    let name = if kind == 0 {
        cfg.photo_a.as_deref()?
    } else {
        cfg.photo_b.as_deref()?
    };
    let p = cfg.photo(name)?;
    PHOTO_TEX.with(|m| {
        let mut m = m.borrow_mut();
        let t = m.entry(name.to_string()).or_insert_with(|| {
            let rgba: Vec<u8> = p.luma.iter().flat_map(|&g| [g, g, g, 255]).collect();
            let t = Texture2D::from_rgba8(p.width, p.height, &rgba);
            t.set_filter(FilterMode::Linear);
            t
        });
        Some(t.clone())
    })
}

/// An item: its photo if its kind has one, else a disc (with its middle).
fn draw_food(x: f32, y: f32, r: f32, c: Color, cfg: &Config, kind: u8, core: Option<(f32, Color)>) {
    match photo_texture(cfg, kind) {
        Some(t) => draw_texture_ex(
            &t,
            x - r,
            y - r,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(2.0 * r, 2.0 * r)),
                ..Default::default()
            },
        ),
        None => draw_item(x, y, r, c, core),
    }
}

fn item_core(cfg: &Config, f: &Food) -> Option<(f32, Color)> {
    core_colour(cfg, f).map(|c| (cfg.core_width, c3(c)))
}

/// The middle of a kind, for legends (no jitter).
fn kind_core(cfg: &Config, kind: u8) -> Option<(f32, Color)> {
    let f = Food {
        kind,
        ..Food::default()
    };
    item_core(cfg, &f)
}
fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

/// Colours of the retina channels (neurons reading red, green, blue).
const CH_COLOURS: [Color; 3] = [rgb(0xf87171), rgb(0x4ade80), rgb(0x60a5fa)];
/// Motion cells: brightening, darkening.
const MOTION_COLOURS: [Color; 2] = [rgb(0xfef08a), rgb(0x22d3ee)];
const BG: Color = rgb(0x0b0e14);
const PANEL: Color = rgb(0x121722);
const CARD: Color = rgb(0x182030);
const RAISED: Color = rgb(0x222b3d);
const HOVER: Color = rgb(0x2c374d);
const ACCENT: Color = rgb(0x5b8def);
const TEXT: Color = rgb(0xe6e9ef);
const DIM: Color = rgb(0x8a93a6);
const FAINT: Color = rgb(0x4a5366);
const WORLD_BG: Color = rgb(0x070a10);
const BLUE: Color = rgb(0x7aa2ff);
const PINK: Color = rgb(0xf472b6);
const GREEN: Color = rgb(0x34d399);
const AMBER: Color = rgb(0xfbbf24);
const VIOLET: Color = rgb(0xa78bfa);
const RED: Color = rgb(0xf87171);
const SELECT: Color = rgb(0xfde047);

const SPEEDS: [(u32, &str); 5] = [(1, "×1"), (5, "×5"), (25, "×25"), (100, "×100"), (0, "Max")];
const HISTORY_EVERY: u64 = 500;
const HISTORY_MAX: usize = 1200;

// ---------- text ----------

struct Fonts {
    regular: Font,
    bold: Font,
}

thread_local! {
    static FONTS: RefCell<Option<Fonts>> = const { RefCell::new(None) };
}

fn load_fonts() {
    let regular = load_ttf_font_from_bytes(include_bytes!("../assets/Inter-Regular.otf"));
    let bold = load_ttf_font_from_bytes(include_bytes!("../assets/Inter-SemiBold.otf"));
    if let (Ok(regular), Ok(bold)) = (regular, bold) {
        FONTS.with(|f| *f.borrow_mut() = Some(Fonts { regular, bold }));
    }
}

/// Text is rasterised at the screen's real pixel density, so it stays sharp
/// on retina and phone screens.
fn with_font<R>(bold: bool, f: impl FnOnce(Option<&Font>) -> R) -> R {
    FONTS.with(|fs| {
        let fs = fs.borrow();
        f(fs.as_ref().map(|x| if bold { &x.bold } else { &x.regular }))
    })
}

fn txt(s: &str, x: f32, y: f32, size: f32, c: Color, bold: bool) -> f32 {
    let dpi = screen_dpi_scale();
    with_font(bold, |font| {
        draw_text_ex(
            s,
            x.round(),
            y.round(),
            TextParams {
                font,
                font_size: (size * dpi).round().max(1.0) as u16,
                font_scale: 1.0 / dpi,
                color: c,
                ..Default::default()
            },
        )
        .width
    })
}

fn text_w(s: &str, size: f32, bold: bool) -> f32 {
    let dpi = screen_dpi_scale();
    with_font(bold, |font| {
        measure_text(s, font, (size * dpi).round().max(1.0) as u16, 1.0 / dpi).width
    })
}

/// `s` shortened with an ellipsis so it fits in `max_w`.
fn fit(s: &str, size: f32, bold: bool, max_w: f32) -> String {
    if text_w(s, size, bold) <= max_w {
        return s.to_owned();
    }
    let mut chars: Vec<char> = s.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let t: String = chars.iter().collect::<String>().trim_end().to_owned() + "…";
        if text_w(&t, size, bold) <= max_w {
            return t;
        }
    }
    String::new()
}

/// Text vertically centred on `cy`.
fn txt_c(s: &str, x: f32, cy: f32, size: f32, c: Color, bold: bool) -> f32 {
    txt(s, x, cy + size * 0.36, size, c, bold)
}

fn txt_right(s: &str, right: f32, cy: f32, size: f32, c: Color, bold: bool) {
    let w = text_w(s, size, bold);
    txt_c(s, right - w, cy, size, c, bold);
}

// ---------- shapes ----------

fn rrect(r: Rect, rad: f32, c: Color) {
    let rad = rad.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    draw_rectangle(r.x + rad, r.y, r.w - 2.0 * rad, r.h, c);
    draw_rectangle(r.x, r.y + rad, rad, r.h - 2.0 * rad, c);
    draw_rectangle(r.x + r.w - rad, r.y + rad, rad, r.h - 2.0 * rad, c);
    for (cx, cy) in [
        (r.x + rad, r.y + rad),
        (r.x + r.w - rad, r.y + rad),
        (r.x + rad, r.y + r.h - rad),
        (r.x + r.w - rad, r.y + r.h - rad),
    ] {
        draw_circle(cx, cy, rad, c);
    }
}

fn dashed_line(a: Vec2, b: Vec2, thick: f32, c: Color, phase: &mut f32, dash: f32) {
    let len = a.distance(b);
    if len < 1e-3 {
        return;
    }
    let dir = (b - a) / len;
    let mut t = 0.0;
    while t < len {
        let period = dash * 1.8;
        let pos = (*phase + t) % period;
        let step = if pos < dash { dash - pos } else { period - pos }.min(len - t);
        if pos < dash {
            draw_line(
                a.x + dir.x * t,
                a.y + dir.y * t,
                a.x + dir.x * (t + step),
                a.y + dir.y * (t + step),
                thick,
                c,
            );
        }
        t += step.max(0.01);
    }
    *phase += len;
}

fn clicked_in(r: Rect) -> bool {
    let (mx, my) = mouse_position();
    r.contains(vec2(mx, my)) && is_mouse_button_pressed(MouseButton::Left)
}

fn hovered(r: Rect) -> bool {
    let (mx, my) = mouse_position();
    r.contains(vec2(mx, my))
}

fn button(r: Rect, label: &str, size: f32, active: bool) -> bool {
    let col = if active {
        ACCENT
    } else if hovered(r) {
        HOVER
    } else {
        RAISED
    };
    rrect(r, r.h * 0.28, col);
    let w = text_w(label, size, true);
    txt_c(
        label,
        r.x + (r.w - w) / 2.0,
        r.y + r.h / 2.0,
        size,
        TEXT,
        true,
    );
    clicked_in(r)
}

fn play_button(r: Rect, paused: bool) -> bool {
    let col = if paused {
        ACCENT
    } else if hovered(r) {
        HOVER
    } else {
        RAISED
    };
    rrect(r, r.h * 0.28, col);
    let (cx, cy, s) = (r.x + r.w / 2.0, r.y + r.h / 2.0, r.h * 0.22);
    if paused {
        draw_triangle(
            vec2(cx - s * 0.8, cy - s),
            vec2(cx - s * 0.8, cy + s),
            vec2(cx + s, cy),
            TEXT,
        );
    } else {
        draw_rectangle(cx - s * 0.85, cy - s, s * 0.6, s * 2.0, TEXT);
        draw_rectangle(cx + s * 0.25, cy - s, s * 0.6, s * 2.0, TEXT);
    }
    clicked_in(r)
}

/// Horizontal bar, `t` in [0,1].
fn bar(r: Rect, t: f32, c: Color) {
    rrect(r, r.h / 2.0, RAISED);
    let w = r.w * t.clamp(0.0, 1.0);
    if w > 1.0 {
        rrect(Rect::new(r.x, r.y, w.max(r.h), r.h), r.h / 2.0, c);
    }
}

// ---------- number formatting ----------

fn compact(v: f32) -> String {
    let a = v.abs();
    if a >= 1e6 {
        format!("{:.2}M", v / 1e6)
    } else if a >= 1e4 {
        format!("{:.0}k", v / 1e3)
    } else if a >= 1e3 {
        format!("{:.1}k", v / 1e3)
    } else if a >= 100.0 {
        format!("{v:.0}")
    } else if a >= 10.0 {
        format!("{v:.1}")
    } else if a >= 1.0 || a == 0.0 {
        format!("{v:.2}")
    } else if a >= 0.01 {
        format!("{v:.3}")
    } else {
        format!("{v:.4}")
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Number,
    Count,
    Percent,
}

fn fmt_unit(v: f32, unit: Unit) -> String {
    match unit {
        Unit::Number => compact(v),
        Unit::Count if v.abs() < 1000.0 => format!("{v:.0}"),
        Unit::Count => compact(v),
        Unit::Percent if v.abs() < 0.1 && v != 0.0 => format!("{:.1}%", v * 100.0),
        Unit::Percent => format!("{:.0}%", v * 100.0),
    }
}

// ---------- charts ----------

struct Series {
    name: &'static str,
    color: Color,
    dashed: bool,
    get: fn(&Window) -> Option<f32>,
}

struct Chart {
    title: &'static str,
    /// One line under the title saying how to read it.
    hint: &'static str,
    unit: Unit,
    series: Vec<Series>,
}

fn s(name: &'static str, color: Color, get: fn(&Window) -> Option<f32>) -> Series {
    Series {
        name,
        color,
        dashed: false,
        get,
    }
}
fn dashed(name: &'static str, color: Color, get: fn(&Window) -> Option<f32>) -> Series {
    Series {
        name,
        color,
        dashed: true,
        get,
    }
}
fn chart(title: &'static str, hint: &'static str, unit: Unit, series: Vec<Series>) -> Chart {
    Chart {
        title,
        hint,
        unit,
        series,
    }
}

fn charts(tab: Tab) -> Vec<Chart> {
    use Unit::*;
    match tab {
        Tab::Overview => vec![
            chart(
                "Population",
                "Living agents",
                Count,
                vec![s("agents", BLUE, |w| Some(w.population as f32))],
            ),
            chart(
                "Food choice",
                "Above the dashed line = they prefer the edible colour",
                Percent,
                vec![
                    s("edible meals", GREEN, |w| Some(w.accuracy)),
                    dashed("colour-blind", DIM, |w| Some(w.edible_share)),
                ],
            ),
            chart(
                "Selectivity",
                "×1 = no preference; ×5 = edible 5 times likelier to be eaten",
                Number,
                vec![s("selectivity", GREEN, |w| w.selectivity)],
            ),
            chart(
                "Generation",
                "Mean and deepest generation alive",
                Number,
                vec![
                    s("mean", VIOLET, |w| Some(w.mean_generation)),
                    dashed("max", FAINT, |w| Some(w.max_generation as f32)),
                ],
            ),
            chart(
                "Energy",
                "Mean energy of the living",
                Number,
                vec![s("energy", AMBER, |w| Some(w.mean_energy))],
            ),
            chart(
                "Births and deaths",
                "Per 500 ticks; newcomers below min agents: copies of survivors, or random",
                Count,
                vec![
                    s("births", GREEN, |w| Some(w.births as f32)),
                    s("deaths", RED, |w| Some(w.deaths as f32)),
                    dashed("copies", BLUE, |w| Some(w.reseed_copies as f32)),
                    dashed("random", DIM, |w| {
                        Some(w.reseeds.saturating_sub(w.reseed_copies) as f32)
                    }),
                ],
            ),
            chart(
                "Founder lineages",
                "Random ancestors that still have descendants",
                Count,
                vec![s("lineages", PINK, |w| Some(w.lineages as f32))],
            ),
            chart(
                "Newcomers' descendants",
                "Share of the living that descend from a random newcomer, not the starting agents",
                Percent,
                vec![s("newcomers", DIM, |w| Some(w.newcomer_lineage_share))],
            ),
        ],
        Tab::Learning => vec![
            chart(
                "Learning from experience",
                "Later meals better than the first 5 = learning in life",
                Percent,
                vec![
                    s("experienced", GREEN, |w| w.accuracy_experienced),
                    s("first meals", BLUE, |w| w.accuracy_novice),
                    dashed("colour-blind", DIM, |w| Some(w.edible_share)),
                ],
            ),
            chart(
                "Right after a colour flip",
                "First fifth of each colour period (flips on only)",
                Percent,
                vec![
                    s("after flip", AMBER, |w| w.accuracy_post_flip),
                    dashed("all meals", DIM, |w| Some(w.accuracy)),
                ],
            ),
            chart(
                "Synapse turnover",
                "Per agent per 1000 ticks",
                Number,
                vec![
                    s("grown", GREEN, |w| Some(w.synapses_grown_rate)),
                    s("pruned", RED, |w| Some(w.synapses_pruned_rate)),
                ],
            ),
            chart(
                "Learning without reward",
                "Share of learning driven by spike timing alone, not dopamine",
                Percent,
                vec![s("without reward", GREEN, |w| Some(w.unsupervised_share))],
            ),
            chart(
                "Hebbian mix (gene)",
                "How much weights change with no dopamine (0 = only reward teaches)",
                Number,
                vec![s("hebb mix", GREEN, |w| Some(w.mean_hebb_mix))],
            ),
            chart(
                "Evolved plasticity rule (ABCD)",
                "Share of agents whose own rule A·pre·post + B·pre + C·post + D is on",
                Percent,
                vec![s("rule on", GREEN, |w| Some(w.abcd_share))],
            ),
            chart(
                "ABCD coefficients",
                "Mean among agents with the rule on (A > 0: Hebbian; D < 0: decay)",
                Number,
                vec![
                    s("A pre·post", GREEN, |w| (w.abcd_share > 0.0).then_some(w.abcd_coef[0])),
                    s("B pre", BLUE, |w| (w.abcd_share > 0.0).then_some(w.abcd_coef[1])),
                    s("C post", AMBER, |w| (w.abcd_share > 0.0).then_some(w.abcd_coef[2])),
                    s("D", RED, |w| (w.abcd_share > 0.0).then_some(w.abcd_coef[3])),
                ],
            ),
            chart(
                "ABCD rule: rate and work",
                "Rate gene (all agents) and weight change per synapse per 1000 ticks",
                Number,
                vec![
                    s("rate ×100", GREEN, |w| Some(w.mean_abcd_rate * 100.0)),
                    s("change", VIOLET, |w| (w.abcd_share > 0.0).then_some(w.abcd_change)),
                ],
            ),
            chart(
                "Self-adjusting thresholds (gene)",
                "Threshold raise per spike: busy neurons calm down (0 = off)",
                Number,
                vec![s("homeostasis", BLUE, |w| Some(w.mean_homeo_plus))],
            ),
            chart(
                "Weight normalisation",
                "Share of agents whose neurons compete for inputs",
                Percent,
                vec![s("normalised", VIOLET, |w| Some(w.norm_share))],
            ),
            chart(
                "Childhood (gene)",
                "Ticks a newborn stays put, looks around and learns before feeding",
                Number,
                vec![s("childhood", AMBER, |w| Some(w.mean_childhood))],
            ),
            chart(
                "Children",
                "Share of agents still in their childhood",
                Percent,
                vec![s("children", AMBER, |w| Some(w.childhood_share))],
            ),
            chart(
                "Learning rate (gene)",
                "How strongly dopamine changes synapses",
                Number,
                vec![s("learning rate", VIOLET, |w| Some(w.mean_learning_rate))],
            ),
            chart(
                "Growth rate (gene)",
                "How fast new synapses sprout",
                Number,
                vec![s("growth rate", PINK, |w| Some(w.mean_growth_rate))],
            ),
            chart(
                "Mutation rate (gene)",
                "How much children differ from parents",
                Number,
                vec![s("mutation rate", AMBER, |w| Some(w.mean_mutation_rate))],
            ),
        ],
        Tab::Reproduction => vec![
            chart(
                "Passed on their genes",
                "Share of the dead that had at least one child",
                Percent,
                vec![s("had a child", GREEN, |w| w.reproduced_share)],
            ),
            chart(
                "Children per dead agent",
                "Mean number of children over a whole life",
                Number,
                vec![s("children", BLUE, |w| w.children_per_death)],
            ),
            chart(
                "Cause of death",
                "Old age vs starvation",
                Percent,
                vec![
                    s("starved", RED, |w| w.old_age_share.map(|x| 1.0 - x)),
                    s("old age", BLUE, |w| w.old_age_share),
                ],
            ),
            chart(
                "Lifespan",
                "Mean age at death, in ticks",
                Number,
                vec![s("lifespan", VIOLET, |w| {
                    (w.deaths > 0).then_some(w.mean_lifespan)
                })],
            ),
            chart(
                "Energy to reproduce (gene)",
                "Energy an agent waits for before having a child",
                Number,
                vec![s("threshold", AMBER, |w| Some(w.mean_repro_energy))],
            ),
            chart(
                "Energy given to a child (gene)",
                "Share of the parent's energy",
                Percent,
                vec![s("child share", PINK, |w| Some(w.mean_child_share))],
            ),
            chart(
                "Biggest family",
                "Share of the population from one founder",
                Percent,
                vec![s("biggest lineage", GREEN, |w| Some(w.top_lineage_share))],
            ),
        ],
        Tab::Brain => vec![
            chart(
                "Neurons",
                "Mean and biggest brain",
                Number,
                vec![
                    s("mean", PINK, |w| Some(w.mean_neurons)),
                    dashed("max", FAINT, |w| Some(w.max_neurons as f32)),
                ],
            ),
            chart(
                "Synapses",
                "Mean per agent",
                Number,
                vec![s("synapses", GREEN, |w| Some(w.mean_synapses))],
            ),
            chart(
                "Synapse work",
                "Synapse updates per agent per tick; dashed: updating them all",
                Number,
                vec![
                    s("updates", BLUE, |w| Some(w.synapse_updates_per_tick)),
                    dashed("all", FAINT, |w| Some(w.mean_synapses)),
                ],
            ),
            chart(
                "Eye work",
                "Items the eye checks per agent per tick; dashed: items it draws",
                Number,
                vec![
                    s("checked", BLUE, |w| Some(w.eye_items_checked)),
                    dashed("drawn", FAINT, |w| Some(w.eye_items_drawn)),
                ],
            ),
            chart(
                "Genome length",
                "Genes (neuron types + wiring rules) vs neurons they grow",
                Number,
                vec![
                    s("genes", VIOLET, |w| Some(w.mean_genes)),
                    dashed("neurons", PINK, |w| Some(w.mean_neurons)),
                ],
            ),
            chart(
                "Receptive fields",
                "Hidden neurons fed by 2+ pixels; dashed: with light and dark inputs",
                Percent,
                vec![
                    s("fed by the eye", BLUE, |w| Some(w.rf_share)),
                    dashed("opponent", RED, |w| w.rf_opponent_share),
                ],
            ),
            chart(
                "Receptive field width",
                "Spread of the eye positions feeding a hidden neuron (eye = 1)",
                Number,
                vec![s("width", BLUE, |w| w.rf_width)],
            ),
            chart(
                "Tiled layers",
                "Share of hidden types laid out in eye order",
                Percent,
                vec![s("tiled", BLUE, |w| Some(w.tiled_share))],
            ),
            chart(
                "Hidden neuron types",
                "Kinds of neurons that are neither eyes nor wheels",
                Number,
                vec![s("types", VIOLET, |w| Some(w.mean_hidden_types))],
            ),
            chart(
                "Energy spent on the brain",
                "Neurons, synapses and spikes vs living and moving",
                Percent,
                vec![s("brain", AMBER, |w| Some(w.brain_energy_share))],
            ),
            chart(
                "Firing rate",
                "Spikes per neuron per tick",
                Number,
                vec![s("rate", BLUE, |w| Some(w.mean_firing_rate))],
            ),
            chart(
                "Inhibitory neurons",
                "Share of neurons that calm others down",
                Percent,
                vec![s("inhibitory", RED, |w| Some(w.inhibitory_share))],
            ),
        ],
        Tab::Eyes => vec![
            chart(
                "Environment level",
                "1–6 colours… · 7–8 grey · 9–16 spots · 17–20 inside out · 21–23 photos",
                Count,
                vec![s("level", AMBER, |w| {
                    (w.level > 0).then_some(w.level as f32)
                })],
            ),
            chart(
                "Auto level",
                "Settings › Auto level: steps up, back down after a collapse, agents put back",
                Count,
                vec![
                    s("up", GREEN, |w| Some(w.auto_steps_up as f32)),
                    s("back down", RED, |w| Some(w.auto_steps_down as f32)),
                    dashed("agents put back", AMBER, |w| Some(w.auto_rollbacks as f32)),
                    dashed("dial step ×100", DIM, |w| w.dials_on.then_some(w.auto_step * 100.0)),
                ],
            ),
            chart(
                "Auto boost",
                "Boosts so far: cheaper brains and more food when stuck",
                Count,
                vec![s("boosts", VIOLET, |w| Some(w.auto_boosts as f32))],
            ),
            chart(
                "Auto boost: settings now",
                "Food regrowth and neuron cost (×1000), boosted or not",
                Number,
                vec![
                    s("food regrowth", GREEN, |w| {
                        (w.food_regrowth > 0.0).then_some(w.food_regrowth)
                    }),
                    s("neuron cost ×1000", PINK, |w| {
                        (w.neuron_cost > 0.0).then_some(w.neuron_cost * 1000.0)
                    }),
                ],
            ),
            chart(
                "Auto level: next step",
                "Time at the level and samples gathered before it may go up",
                Percent,
                vec![s("ready", AMBER, |w| {
                    w.auto_level.then_some(w.auto_progress)
                })],
            ),
            chart(
                "Sensor neurons",
                "Neurons reading a world value, and different pixels read",
                Number,
                vec![
                    s("sensors", PINK, |w| Some(w.mean_sensor_neurons)),
                    s("pixels", BLUE, |w| Some(w.mean_retina_pixels)),
                ],
            ),
            chart(
                "Sensor sheets",
                "Sheets per agent (one gene, a whole row of sensors) and columns per sheet",
                Number,
                vec![
                    s("sheets", GREEN, |w| Some(w.mean_sheets)),
                    dashed("columns", BLUE, |w| Some(w.mean_sheet_columns)),
                ],
            ),
            chart(
                "Sensors in sheets",
                "Share of sensor neurons that belong to a sheet",
                Percent,
                vec![s("in sheets", GREEN, |w| Some(w.sheet_sensor_share))],
            ),
            chart(
                "Motion cells",
                "Share of sensor neurons that fire on change (brightening or darkening), not light",
                Percent,
                vec![s("motion cells", MOTION_COLOURS[0], |w| Some(w.motion_sensor_share))],
            ),
            chart(
                "Colours the eyes read",
                "Share of retina sensors on each channel (from level 7 all show grey)",
                Percent,
                vec![
                    s("red", CH_COLOURS[0], |w| Some(w.red_share)),
                    s("green", CH_COLOURS[1], |w| Some(w.green_share)),
                    s("blue", CH_COLOURS[2], |w| Some(w.blue_share)),
                ],
            ),
            chart(
                "Where the eyes look",
                "Share of retina sensors on the middle third (dashed = no bias)",
                Percent,
                vec![
                    s("centre", AMBER, |w| Some(w.centre_share)),
                    dashed("even", DIM, |_| Some(1.0 / 3.0)),
                ],
            ),
            chart(
                "Inhibitory sensors",
                "Sensors that subtract what they see (e.g. red minus green)",
                Percent,
                vec![s("inhibitory", RED, |w| Some(w.inhibitory_sensor_share))],
            ),
            chart(
                "Pattern visible from",
                "Distance at which a dark core covers a whole pixel (eating: 5)",
                Number,
                vec![s("distance", PINK, |w| {
                    (w.pattern_range > 0.0).then_some(w.pattern_range)
                })],
            ),
            chart(
                "One-pixel cue left",
                "Largest gap between kinds in brightest, darkest or average grey (0 = only the arrangement)",
                Number,
                vec![s("cue", AMBER, |w| Some(w.one_pixel_cue))],
            ),
            chart(
                "Decoys",
                "Accuracy on items wearing the other kind's pattern; above 50%: going by the photo",
                Percent,
                vec![
                    s("decoys", AMBER, |w| w.decoy_accuracy),
                    s("honest", GREEN, |w| w.honest_accuracy),
                    dashed("decoy share", DIM, |w| Some(w.pattern_swap)),
                ],
            ),
            chart(
                "Dials",
                "The world's setting on each dial (0 easy, 1 hardest)",
                Number,
                vec![
                    s("shape", GREEN, |w| w.dials_on.then_some(w.dials.shape)),
                    s("motion", BLUE, |w| w.dials_on.then_some(w.dials.motion)),
                    s("bites", PINK, |w| w.dials_on.then_some(w.dials.bites)),
                    s("camouflage", AMBER, |w| w.dials_on.then_some(w.dials.camo)),
                    s("photo", VIOLET, |w| w.dials_on.then_some(w.dials.photo)),
                    s("likeness", RED, |w| w.dials_on.then_some(w.dials.alike)),
                    dashed("map spread", DIM, |w| w.dials_on.then_some(w.dial_spread)),
                ],
            ),
            chart(
                "Easy side vs hard side",
                "Accuracy on items born on the easy (left) and hard (right) half; dashed: share of meals on the hard half",
                Percent,
                vec![
                    s("easy side", GREEN, |w| w.easy_accuracy),
                    s("hard side", RED, |w| w.hard_accuracy),
                    dashed("meals on hard side", DIM, |w| w.hard_meal_share),
                ],
            ),
            chart(
                "Moving vs still",
                "Accuracy on drifting items and on still ones",
                Percent,
                vec![
                    s("moving", BLUE, |w| w.moving_accuracy),
                    s("still", GREEN, |w| w.still_accuracy),
                    dashed("moving share", DIM, |w| Some(w.moving_share)),
                ],
            ),
            chart(
                "Motion",
                "How fast items drift; dashed: how far kind B is seen swaying (÷10)",
                Number,
                vec![
                    s("speed", BLUE, |w| Some(w.food_speed)),
                    dashed("sway ÷10", AMBER, |w| Some(0.1 * w.wobble_b)),
                    dashed("camouflaged kinds", GREEN, |w| Some(w.camo_kinds as f32)),
                ],
            ),
            chart(
                "Bites",
                "IoU of bites (bitten columns vs the item's); dashed: share of the item taken",
                Percent,
                vec![
                    s("IoU", PINK, |w| w.bite_iou),
                    s("IoU on food", GREEN, |w| w.good_bite_iou),
                    dashed("item taken", BLUE, |w| w.bite_cover),
                ],
            ),
            chart(
                "Bitten background",
                "Share of bitten columns that were not the item; dashed: bites at nothing",
                Percent,
                vec![
                    s("background", RED, |w| w.bite_outside_share),
                    dashed("at nothing", DIM, |w| w.air_bite_share),
                ],
            ),
            chart(
                "Eating by mouth",
                "Share of food energy from bites; dashed: agents with a mouth, value of a touch",
                Percent,
                vec![
                    s("by bites", PINK, |w| w.bite_energy_share),
                    dashed("have a mouth", VIOLET, |w| Some(w.mouth_share)),
                    dashed("touch value", DIM, |w| Some(w.contact_share)),
                ],
            ),
            chart(
                "Mouths",
                "Bites per agent per 1000 ticks; dashed: mouth neurons per agent",
                Number,
                vec![
                    s("bites", PINK, |w| Some(w.bites_per_agent)),
                    dashed("mouth neurons", VIOLET, |w| Some(w.mean_mouth_neurons)),
                ],
            ),
            chart(
                "Speed when eating",
                "Slowing down before eating = taking time to look (max 2)",
                Number,
                vec![s("speed", GREEN, |w| w.meal_speed)],
            ),
            chart(
                "Poison",
                "Energy lost per poison meal (food gives 50)",
                Number,
                vec![s("poison", RED, |w| Some(-w.poison_energy))],
            ),
            chart(
                "What there is to see",
                "Mean difference between a pixel and the empty background",
                Number,
                vec![s("contrast", AMBER, |w| Some(w.retina_contrast))],
            ),
            chart(
                "Body senses",
                "Share of sensors reading hunger or taste, not the retina",
                Percent,
                vec![s("body", VIOLET, |w| Some(w.body_sensor_share))],
            ),
        ],
        Tab::Agent | Tab::Camera | Tab::Settings => Vec::new(),
    }
}

fn draw_chart(r: Rect, c: &Chart, h: &[Window], u: f32) {
    rrect(r, u * 0.45, CARD);
    let pad = u * 0.6;
    let title = u * 0.72;
    let small = (u * 0.55).max(9.5);
    let mut y = r.y + pad + title * 0.5;
    txt_c(c.title, r.x + pad, y, title, TEXT, true);
    let latest = |sr: &Series| h.iter().rev().find_map(|w| (sr.get)(w));
    if c.series.len() == 1 {
        if let Some(v) = latest(&c.series[0]) {
            txt_right(
                &fmt_unit(v, c.unit),
                r.x + r.w - pad,
                y,
                title,
                c.series[0].color,
                true,
            );
        }
    }
    y += title * 0.5 + small * 0.9;
    txt_c(
        &fit(c.hint, small, false, r.w - 2.0 * pad),
        r.x + pad,
        y,
        small,
        DIM,
        false,
    );
    if c.series.len() > 1 {
        y += small * 1.5;
        let mut x = r.x + pad;
        for sr in &c.series {
            let v = latest(sr)
                .map(|v| fmt_unit(v, c.unit))
                .unwrap_or("–".into());
            let label = format!("{} {v}", sr.name);
            let w = text_w(&label, small, false) + small * 1.0;
            if x + w > r.x + r.w - pad {
                break;
            }
            if sr.dashed {
                draw_line(x, y, x + small * 0.7, y, 2.0, sr.color);
            } else {
                draw_circle(x + small * 0.35, y, small * 0.3, sr.color);
            }
            txt_c(&label, x + small * 1.0, y, small, TEXT, false);
            x += w + small * 1.2;
        }
    }
    let area_top = y + small * 2.0;
    let area = Rect::new(
        r.x + pad,
        area_top,
        r.w - 2.0 * pad,
        r.y + r.h - pad - small * 1.3 - area_top,
    );
    if area.h < u * 1.5 {
        return;
    }
    if h.len() < 2 {
        txt_c(
            "Graphs fill in after a few hundred ticks.",
            area.x,
            area.y + area.h / 2.0,
            small,
            DIM,
            false,
        );
        return;
    }

    // Scale.
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for sr in &c.series {
        for v in h.iter().filter_map(|w| (sr.get)(w)) {
            if v.is_finite() {
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
    }
    if lo > hi {
        (lo, hi) = (0.0, 1.0);
    }
    if c.unit == Unit::Percent {
        lo = 0.0;
        hi = if hi <= 0.5 {
            (hi * 1.15).max(0.05)
        } else {
            1.0
        };
    } else if c.unit == Unit::Count {
        // Whole numbers: keep the grid on integers for small ranges.
        lo = lo.min(0.0).floor();
        hi = (hi * 1.1).ceil().max(lo + 2.0);
        if (hi - lo) as i64 % 2 == 1 {
            hi += 1.0;
        }
    } else {
        lo = lo.min(0.0);
        hi = if hi > lo { hi * 1.1 } else { lo + 1.0 };
    }
    let to_y = |v: f32| area.y + area.h * (1.0 - ((v - lo) / (hi - lo)).clamp(0.0, 1.0));
    let n = h.len();
    let to_x = |i: usize| area.x + area.w * i as f32 / (n - 1) as f32;

    // Grid.
    for k in 0..=2 {
        let v = lo + (hi - lo) * k as f32 / 2.0;
        let gy = to_y(v);
        draw_line(area.x, gy, area.x + area.w, gy, 1.0, alpha(TEXT, 0.06));
        let label = fmt_unit(v, c.unit);
        txt(
            &label,
            area.x + 2.0,
            gy - small * 0.25,
            small * 0.85,
            FAINT,
            false,
        );
    }
    let t0 = h[0].tick as f32;
    let t1 = h[n - 1].tick as f32;
    txt(
        &format!("tick {}", compact(t0)),
        area.x,
        r.y + r.h - pad * 0.7,
        small * 0.85,
        FAINT,
        false,
    );
    let end = format!("tick {}", compact(t1));
    txt(
        &end,
        area.x + area.w - text_w(&end, small * 0.85, false),
        r.y + r.h - pad * 0.7,
        small * 0.85,
        FAINT,
        false,
    );

    // Series, drawn back to front so the first one is on top. Each is
    // drawn raw (faint) and smoothed (solid); gaps are bridged.
    let thick = (u * 0.1).max(1.5);
    let base = to_y(lo);
    let k = (n / 90).max(1);
    for (si, sr) in c.series.iter().enumerate().rev() {
        let raw: Vec<Option<f32>> = h
            .iter()
            .map(|w| (sr.get)(w).filter(|v| v.is_finite()))
            .collect();
        let smooth: Vec<Option<f32>> = (0..n)
            .map(|i| {
                raw[i]?;
                let (a, b) = (i.saturating_sub(k), (i + k).min(n - 1));
                let (sum, cnt) = raw[a..=b]
                    .iter()
                    .flatten()
                    .fold((0.0, 0), |(s, c), v| (s + v, c + 1));
                Some(sum / cnt as f32)
            })
            .collect();
        let pts = |vals: &[Option<f32>]| -> Vec<Vec2> {
            vals.iter()
                .enumerate()
                .filter_map(|(i, v)| v.map(|v| vec2(to_x(i), to_y(v))))
                .collect()
        };
        let sm = pts(&smooth);
        if si == 0 && !sr.dashed {
            let fill = alpha(sr.color, 0.12);
            for p in sm.windows(2) {
                draw_triangle(p[0], p[1], vec2(p[1].x, base), fill);
                draw_triangle(p[0], vec2(p[1].x, base), vec2(p[0].x, base), fill);
            }
        }
        if sr.dashed {
            let mut phase = 0.0;
            for p in sm.windows(2) {
                dashed_line(p[0], p[1], thick * 0.8, sr.color, &mut phase, u * 0.3);
            }
            continue;
        }
        if k > 1 {
            for p in pts(&raw).windows(2) {
                draw_line(p[0].x, p[0].y, p[1].x, p[1].y, 1.0, alpha(sr.color, 0.25));
            }
        }
        for p in sm.windows(2) {
            draw_line(p[0].x, p[0].y, p[1].x, p[1].y, thick, sr.color);
        }
        if let Some(p) = sm.last() {
            draw_circle(p.x, p.y, thick * 1.8, sr.color);
        }
    }
}

// ---------- app ----------

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Agent,
    Overview,
    Learning,
    Reproduction,
    Brain,
    Eyes,
    Camera,
    Settings,
}

const TABS: [(Tab, &str); 8] = [
    (Tab::Agent, "Agent"),
    (Tab::Overview, "Overview"),
    (Tab::Learning, "Learning"),
    (Tab::Reproduction, "Offspring"),
    (Tab::Brain, "Brains"),
    (Tab::Eyes, "Eyes"),
    (Tab::Camera, "Camera"),
    (Tab::Settings, "Settings"),
];

struct App {
    world: World,
    speed: usize,
    paused: bool,
    selected: Option<u64>,
    history: Vec<Window>,
    tab: Tab,
    show_world: bool,
    save_path: Option<PathBuf>,
    last_save: f64,
    toast: Option<(String, f64)>,
    steps_per_sec: f32,
    scroll: f32,
    drag_y: Option<f32>,
    /// A level row being pressed: (level, where the press started). It is
    /// picked on release, unless the finger moved (then it was a scroll).
    level_press: Option<(u8, Vec2)>,
    /// A section title being pressed (title, where the press started).
    header_press: Option<(&'static str, Vec2)>,
    /// Settings sections folded away (by title).
    folded: Vec<&'static str>,
    /// "New world" was tapped once: a second tap before this time starts it.
    confirm_new: f64,
    style: Style,
    show: ShowState,
    /// Settings for the next "New world" (live settings are also applied
    /// to the running world). Kept in settings.json.
    next: Config,
    /// A held +/- button: (field, direction, time of the next repeat).
    hold: Option<(usize, f32, f64)>,
    /// Camera tab: the webcam, a brain watching it, and what it saw.
    cam: CamView,
}

/// The Camera tab's state (nothing is recorded or saved).
#[derive(Default)]
struct CamView {
    webcam: Option<webcam::Webcam>,
    watcher: Option<Watcher>,
    /// Agent the watcher was copied from.
    agent: Option<u64>,
    frame: Option<webcam::CamFrame>,
    texture: Option<Texture2D>,
    /// Dopamine to give on the next frame (the Good / Bad buttons).
    reward: f32,
    /// Brain frames per second (smoothed), and when the last one was.
    brain_fps: f32,
    last_look: f64,
    /// Marking the object on the picture: where the press started (share
    /// of the frame's width).
    drag: Option<f32>,
}

/// How the world is drawn: plain dots, or a richer look for demos.
#[derive(PartialEq, Clone, Copy)]
enum Style {
    Simple,
    Showcase,
}

/// Births and deaths seen by the Showcase style (real-time animations).
struct Fx {
    pos: Vec2,
    t0: f64,
    color: Color,
    birth: bool,
}

/// State only the Showcase style needs. Emptied in the other modes.
#[derive(Default)]
struct ShowState {
    trails: HashMap<u64, VecDeque<Vec2>>,
    prev: HashMap<u64, (Vec2, Color)>,
    fx: Vec<Fx>,
    last_tick: u64,
}

impl ShowState {
    fn clear(&mut self) {
        *self = ShowState::default();
    }
}

const TRAIL: usize = 16;
const MAX_FX: usize = 120;

fn style_path() -> Option<PathBuf> {
    save_dir().map(|d| d.join("style.txt"))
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

/// The recipe that reached same-grey cat vs cup (run notes, Dec 2026): eye
/// 24×5, shape 1, photo 1, likeness 0, auto level and auto boost on.
fn camera_path(c: &mut Config) {
    use evobrain_core::config::Dials;
    c.retina_pixels = 24;
    c.retina_rows = 5;
    c.pins.clear();
    c.boosts = 0;
    c.dial_spread = 0.0;
    c.photo_views = 0.0;
    c.set_dials(Dials {
        shape: 1.0,
        photo: 1.0,
        ..Dials::default()
    });
    c.auto_level = true;
    c.auto_boost = true;
}

/// The dials in a few words for the top bar: the dial being worked on
/// (the frontier) and its value, e.g. "Likeness 0.20".
fn short_dials(d: &evobrain_core::config::Dials) -> String {
    use evobrain_core::config::Dial;
    match d.frontier() {
        None => "All dials at 1".into(),
        Some(f) => {
            let name = match f {
                Dial::Shape => "Shape",
                Dial::Photo => "Photo",
                Dial::Alike => "Likeness",
                Dial::Motion => "Motion",
                Dial::Bites => "Bites",
                Dial::Camo => "Camouflage",
            };
            format!("{name} {:.2}", d.get(f))
        }
    }
}

/// A fresh install's first world: the camera path.
fn first_world() -> World {
    let mut c = Config::default();
    camera_path(&mut c);
    new_world_with(c)
}

fn new_world_with(cfg: Config) -> World {
    let seed = (macroquad::miniquad::date::now() * 1000.0) as u64;
    World::new(cfg, seed)
}

fn settings_path() -> Option<PathBuf> {
    save_dir().map(|d| d.join("settings.json"))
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
                Ok(saved) if saved.version >= SAVE_VERSION => (
                    saved.world,
                    saved.history,
                    "Resumed your saved world".to_owned(),
                ),
                Ok(_) => (
                    first_world(),
                    Vec::new(),
                    "New eyes (a retina): started a new world".to_owned(),
                ),
                Err(_) => (
                    first_world(),
                    Vec::new(),
                    "Saved world unreadable, started a new one".to_owned(),
                ),
            },
            None => (
                first_world(),
                Vec::new(),
                "New world on the camera path: Settings shows what it does".to_owned(),
            ),
        };
        // Settings for the next new world: saved ones, else the current world's.
        let mut next = settings_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| Config::from_json(&s).ok())
            .unwrap_or_else(|| world.cfg.clone());
        // The next world follows the running one's dials (or old level).
        match world.cfg.dials {
            Some(d) => {
                next.pins = world.cfg.pins.clone();
                next.boosts = world.cfg.boosts;
                next.set_dials(d);
            }
            None => next.apply_level(world.cfg.level),
        }
        // EVOBRAIN_TAB / EVOBRAIN_WORLD=off: start on a given page (handy for previews).
        let tab = std::env::var("EVOBRAIN_TAB")
            .ok()
            .and_then(|t| {
                TABS.iter()
                    .find(|(_, n)| n.eq_ignore_ascii_case(&t))
                    .map(|(t, _)| *t)
            })
            .unwrap_or(Tab::Agent);
        let show_world = std::env::var("EVOBRAIN_WORLD").map_or(true, |v| v != "off");
        // EVOBRAIN_FOLLOW: start paused, following the agent with the most
        // energy (previews).
        let selected = std::env::var("EVOBRAIN_FOLLOW").ok().and_then(|_| {
            world
                .agents
                .iter()
                .max_by(|a, b| a.energy.total_cmp(&b.energy))
                .map(|a| a.id)
        });
        App {
            world,
            speed: 2,
            paused: selected.is_some(),
            selected,
            history,
            tab,
            show_world,
            save_path,
            last_save: get_time(),
            toast: Some((toast, get_time())),
            steps_per_sec: 0.0,
            scroll: 0.0,
            drag_y: None,
            level_press: None,
            folded: vec![
                "Food",
                "Costs per tick",
                "Population",
                "Bodies",
                "Old numbered levels",
            ],
            confirm_new: 0.0,
            header_press: None,
            style: match style_path().and_then(|p| std::fs::read_to_string(p).ok()) {
                Some(v) if v.trim() == "showcase" => Style::Showcase,
                _ => Style::Simple,
            },
            show: ShowState::default(),
            next,
            hold: None,
            // Previews: the fake camera starts by itself.
            cam: CamView {
                webcam: std::env::var("EVOBRAIN_FAKE_CAMERA")
                    .is_ok_and(|v| v != "0")
                    .then(webcam::Webcam::start),
                ..CamView::default()
            },
        }
    }

    fn save_settings(&self) {
        if let Some(p) = settings_path() {
            let _ = std::fs::write(p, self.next.to_json_pretty());
        }
    }

    fn save(&mut self) {
        if let Some(p) = &self.save_path {
            // Clone-free: serialize a borrowed view via a temporary SaveFile.
            let file = SaveFile {
                version: SAVE_VERSION,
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

    fn selected_agent(&self) -> Option<&Agent> {
        self.selected
            .and_then(|id| self.world.agents.iter().find(|a| a.id == id))
    }

    fn simulate(&mut self) {
        if self.paused {
            self.steps_per_sec = 0.0;
            return;
        }
        let start = get_time();
        let (steps, _) = SPEEDS[self.speed];
        // With the world hidden, Max speed gives the simulation most of the
        // frame: the screen then refreshes ~10 times per second.
        let budget = match (steps, self.show_world) {
            (0, true) => 0.014,
            (0, false) => 0.09,
            _ => 0.025,
        };
        let mut done = 0u32;
        let level_before = self.world.cfg.level;
        let dials_before = self.world.cfg.dials;
        let boosts_before = self.world.auto.boosts;
        let rollbacks_before = self.world.auto.rollbacks;
        // The followed agent's whole eye is drawn for the viewer; the
        // others draw only what their brains read (see `World::full_eye`).
        self.world.full_eye = self.selected;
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
        // The auto level moved: new worlds follow, and say so.
        let level = self.world.cfg.level;
        if let (Some(d), Some(d0)) = (self.world.cfg.dials, dials_before) {
            if d != d0 {
                // New worlds follow the dials (keeping their own eye, size…).
                let c = &self.world.cfg;
                self.next.pins = c.pins.clone();
                self.next.boosts = c.boosts;
                self.next.set_dials(d);
                self.save_settings();
                let back = self.world.auto.rollbacks != rollbacks_before;
                let how = if d.position() >= d0.position() {
                    "settled, up to"
                } else if back {
                    "collapse, agents put back ·"
                } else {
                    "collapse, back to"
                };
                self.toast(&format!("Auto level: {how} {}", d.describe()));
            }
        } else if level != level_before {
            self.next.apply_level(level);
            self.save_settings();
            let (name, _) = level_info(level);
            let back = self.world.auto.rollbacks != rollbacks_before;
            let how = if level > level_before {
                "settled, up to"
            } else if back {
                "collapse, agents put back, back to"
            } else {
                "collapse, back to"
            };
            self.toast(&format!("Auto level: {how} level {level} · {name}"));
        }
        // An auto boost: the settings page shows the new values.
        if self.world.auto.boosts != boosts_before && self.world.cfg.dials.is_some() {
            self.next.boosts = self.world.cfg.boosts;
            self.next.apply_dials();
            self.save_settings();
            self.toast(&format!(
                "Auto boost {} of {MAX_BOOSTS}: brains 25% cheaper, food +25% (kept across dial steps)",
                self.world.cfg.boosts
            ));
        } else if self.world.auto.boosts != boosts_before && level == level_before {
            let c = &self.world.cfg;
            self.next.neuron_cost = c.neuron_cost;
            self.next.synapse_cost = c.synapse_cost;
            self.next.spike_cost = c.spike_cost;
            self.next.food_regrowth = c.food_regrowth;
            self.save_settings();
            self.toast(&format!(
                "Auto boost {} of {MAX_BOOSTS}: brains 25% cheaper, food +25%",
                self.world.auto.boosts_here
            ));
        }
        let fps = 1.0 / get_frame_time().max(1e-3);
        self.steps_per_sec = 0.9 * self.steps_per_sec + 0.1 * done as f32 * fps;
    }
}

// ---------- world ----------

/// Agent colour from brain size: green (smallest) → blue → pink (biggest).
fn brain_colour(t: f32) -> Color {
    let (a, b, c) = (rgb(0x4ade80), rgb(0x60a5fa), rgb(0xe879f9));
    if t < 0.5 {
        mix(a, b, t * 2.0)
    } else {
        mix(b, c, (t - 0.5) * 2.0)
    }
}

/// Where the world sits on screen.
#[derive(Clone, Copy)]
struct Geo {
    ox: f32,
    oy: f32,
    /// Pixels per world unit.
    s: f32,
    /// Agent and food radius on screen.
    ar: f32,
    fr: f32,
}

fn agent_colours(w: &World) -> impl Fn(&Agent) -> Color + '_ {
    let min_n = w.agents.iter().map(|a| a.brain.len()).min().unwrap_or(0) as f32;
    let max_n = w.agents.iter().map(|a| a.brain.len()).max().unwrap_or(1) as f32;
    move |a: &Agent| {
        let t = if max_n > min_n {
            (a.brain.len() as f32 - min_n) / (max_n - min_n)
        } else {
            0.5
        };
        let energy = (a.energy / w.cfg.max_energy).clamp(0.0, 1.0);
        // Starving agents fade a little.
        mix(brain_colour(t), WORLD_BG, 0.3 * (1.0 - energy))
    }
}

/// The followed agent's field of view.
fn draw_fov(w: &World, g: &Geo, sel: Option<(u64, u64)>) {
    let Some(a) = sel.and_then(|(id, _)| w.agents.iter().find(|a| a.id == id)) else {
        return;
    };
    let (x, y) = (g.ox + a.x * g.s, g.oy + a.y * g.s);
    let range = w.cfg.eye_range * g.s;
    let segs = 24;
    let cone = alpha(SELECT, 0.06);
    for k in 0..segs {
        let a0 = a.heading - w.cfg.eye_half_fov + 2.0 * w.cfg.eye_half_fov * k as f32 / segs as f32;
        let a1 = a0 + 2.0 * w.cfg.eye_half_fov / segs as f32;
        draw_triangle(
            vec2(x, y),
            vec2(x + a0.cos() * range, y + a0.sin() * range),
            vec2(x + a1.cos() * range, y + a1.sin() * range),
            cone,
        );
    }
    for side in [-1.0, 1.0] {
        let ang = a.heading + side * w.cfg.eye_half_fov;
        draw_line(
            x,
            y,
            x + ang.cos() * range,
            y + ang.sin() * range,
            1.0,
            alpha(SELECT, 0.35),
        );
    }
}

/// Family rings and the pulsing ring of the followed agent.
fn draw_selection_marks(a: &Agent, x: f32, y: f32, ar: f32, sel: Option<(u64, u64)>) {
    if let Some((id, founder)) = sel {
        if a.id == id {
            let pulse = ar * (2.2 + 0.25 * (get_time() as f32 * 4.0).sin());
            draw_circle_lines(x, y, pulse, 2.0, SELECT);
        } else if a.founder == founder {
            draw_circle_lines(x, y, ar * 1.7, 1.2, alpha(SELECT, 0.45));
        }
    }
}

fn draw_scene_simple(w: &World, r: Rect, g: &Geo, sel: Option<(u64, u64)>) {
    let Geo { ox, oy, s, ar, fr } = *g;
    let (ww, wh) = (w.cfg.width * s, w.cfg.height * s);
    draw_rectangle(r.x, r.y, r.w, r.h, BG);
    draw_rectangle(ox, oy, ww, wh, WORLD_BG);
    // Faint grid, for a sense of scale and motion.
    let step = 100.0 * s;
    let grid = alpha(TEXT, 0.035);
    let mut gx = ox + step;
    while gx < ox + ww - 1.0 {
        draw_line(gx, oy, gx, oy + wh, 1.0, grid);
        gx += step;
    }
    let mut gy = oy + step;
    while gy < oy + wh - 1.0 {
        draw_line(ox, gy, ox + ww, gy, 1.0, grid);
        gy += step;
    }

    // Rocks, then food in the colours the eyes see. Poison gets a red ring
    // (for us: the agents do not see it).
    for rk in &w.rocks {
        let (x, y) = (ox + rk.x * s, oy + rk.y * s);
        let c = c3(rock_colour(&w.cfg, rk));
        draw_circle(x, y, w.cfg.rock_radius * s, mix(c, WORLD_BG, 0.15));
        draw_circle_lines(x, y, w.cfg.rock_radius * s, 1.0, alpha(WHITE, 0.15));
    }
    for f in &w.food {
        let c = c3(food_colour(&w.cfg, f));
        let (fx, fy) = seen_pos(&w.cfg, f, w.tick);
        let (x, y) = (ox + fx * s, oy + fy * s);
        draw_food(x, y, fr * 1.2, c, &w.cfg, f.kind, item_core(&w.cfg, f));
        if f.kind != w.good_kind {
            draw_circle_lines(x, y, fr * 1.6, 1.0, alpha(RED, 0.6));
        }
    }

    draw_fov(w, g, sel);
    let colour = agent_colours(w);
    for a in &w.agents {
        let (x, y) = (ox + a.x * s, oy + a.y * s);
        let body = colour(a);
        draw_selection_marks(a, x, y, ar, sel);
        // Flash in the colour just tasted.
        for k in 0..2 {
            let tv = a.taste[k];
            if tv > 0.3 {
                let c = kind_colour(&w.cfg, k as u8);
                draw_circle_lines(x, y, ar * (1.3 + (1.0 - tv) * 1.6), 1.5, alpha(c, tv));
            }
        }
        // Body with a nose pointing where it goes.
        let (hc, hs) = (a.heading.cos(), a.heading.sin());
        let side = |ang: f32| {
            let h = a.heading + ang;
            vec2(x + h.cos() * ar * 0.8, y + h.sin() * ar * 0.8)
        };
        draw_triangle(
            vec2(x + hc * ar * 1.9, y + hs * ar * 1.9),
            side(0.75),
            side(-0.75),
            body,
        );
        draw_circle(x, y, ar, body);
        draw_circle_lines(x, y, ar, 1.0, alpha(WHITE, 0.35));
        draw_circle(
            x + hc * ar * 0.4,
            y + hs * ar * 0.4,
            ar * 0.28,
            alpha(WHITE, 0.75),
        );
    }
}

impl ShowState {
    /// Follow the world: trails, births and deaths. Runs once per frame.
    fn update(&mut self, w: &World) {
        let now = get_time();
        self.fx.retain(|f| now - f.t0 < 1.2);
        if w.tick == self.last_tick {
            return;
        }
        self.last_tick = w.tick;
        let colour = agent_colours(w);
        let jump = w.cfg.width.min(w.cfg.height) / 3.0;
        let mut seen = HashMap::with_capacity(w.agents.len());
        for a in &w.agents {
            let p = vec2(a.x, a.y);
            let c = colour(a);
            let t = self.trails.entry(a.id).or_default();
            // Wrapping around the edge would draw a line across the world.
            if t.back().is_some_and(|q| q.distance(p) > jump) {
                t.clear();
            }
            t.push_back(p);
            while t.len() > TRAIL {
                t.pop_front();
            }
            if !self.prev.is_empty() && !self.prev.contains_key(&a.id) && self.fx.len() < MAX_FX {
                self.fx.push(Fx {
                    pos: p,
                    t0: now,
                    color: c,
                    birth: true,
                });
            }
            seen.insert(a.id, (p, c));
        }
        for (id, (p, c)) in &self.prev {
            if !seen.contains_key(id) && self.fx.len() < MAX_FX {
                self.fx.push(Fx {
                    pos: *p,
                    t0: now,
                    color: *c,
                    birth: false,
                });
            }
        }
        self.trails.retain(|id, _| seen.contains_key(id));
        self.prev = seen;
    }
}

fn clip(r: Option<Rect>) {
    let dpi = screen_dpi_scale();
    let gl = unsafe { get_internal_gl() };
    gl.quad_gl.scissor(r.map(|r| {
        (
            (r.x * dpi) as i32,
            (r.y * dpi) as i32,
            (r.w * dpi) as i32,
            (r.h * dpi) as i32,
        )
    }));
}

/// Cheap integer hash → [0,1), for decorations that must not flicker.
fn hash01(i: u32, k: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ k.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65536.0
}

fn draw_poison_star(x: f32, y: f32, r: f32, rot: f32, c: Color) {
    let n = 7;
    for k in 0..n {
        let a0 = rot + std::f32::consts::TAU * k as f32 / n as f32;
        let a1 = a0 + std::f32::consts::TAU / n as f32;
        let am = (a0 + a1) / 2.0;
        let inner = r * 0.55;
        draw_triangle(
            vec2(x + a0.cos() * inner, y + a0.sin() * inner),
            vec2(x + am.cos() * r * 1.45, y + am.sin() * r * 1.45),
            vec2(x + a1.cos() * inner, y + a1.sin() * inner),
            c,
        );
        draw_triangle(
            vec2(x, y),
            vec2(x + a0.cos() * inner, y + a0.sin() * inner),
            vec2(x + a1.cos() * inner, y + a1.sin() * inner),
            c,
        );
    }
}

/// The demo look: glowing food, spiky poison, creatures with eyes, fins and
/// trails, brains that glow when they fire, births and deaths animated.
fn draw_scene_showcase(w: &World, st: &ShowState, r: Rect, g: &Geo, sel: Option<(u64, u64)>) {
    let Geo { ox, oy, s, ar, fr } = *g;
    let (ww, wh) = (w.cfg.width * s, w.cfg.height * s);
    let time = get_time() as f32;
    draw_rectangle(r.x, r.y, r.w, r.h, BG);
    clip(Some(Rect::new(ox, oy, ww, wh)));

    // Deep-water background: radial gradient.
    let (cx, cy) = (ox + ww / 2.0, oy + wh / 2.0);
    let rad = (ww * ww + wh * wh).sqrt() / 2.0;
    let centre = rgb(0x12223a);
    let rim = rgb(0x05070c);
    let segs = 40u16;
    let mut v = vec![Vertex::new(cx, cy, 0.0, 0.0, 0.0, centre)];
    let mut idx = Vec::new();
    for k in 0..=segs {
        let a = std::f32::consts::TAU * k as f32 / segs as f32;
        v.push(Vertex::new(
            cx + a.cos() * rad,
            cy + a.sin() * rad,
            0.0,
            0.0,
            0.0,
            rim,
        ));
        if k > 0 {
            idx.extend_from_slice(&[0, k, k + 1]);
        }
    }
    draw_mesh(&Mesh {
        vertices: v,
        indices: idx,
        texture: None,
    });

    // Drifting plankton.
    for i in 0..90u32 {
        let bx = hash01(i, 1) * w.cfg.width;
        let by = hash01(i, 2) * w.cfg.height;
        let vx = (hash01(i, 3) - 0.5) * 6.0;
        let vy = (hash01(i, 4) - 0.5) * 6.0;
        let x = ox + (bx + vx * time).rem_euclid(w.cfg.width) * s;
        let y = oy + (by + vy * time).rem_euclid(w.cfg.height) * s;
        let tw = 0.5 + 0.5 * (time * (0.6 + hash01(i, 5)) + i as f32).sin();
        draw_circle(
            x,
            y,
            0.6 + hash01(i, 6) * 1.2,
            alpha(rgb(0x9fc6ff), 0.05 + 0.12 * tw),
        );
    }

    // Rocks: dull pebbles with a soft highlight.
    for rk in &w.rocks {
        let (x, y) = (ox + rk.x * s, oy + rk.y * s);
        let r = w.cfg.rock_radius * s;
        let c = c3(rock_colour(&w.cfg, rk));
        draw_circle(x + r * 0.12, y + r * 0.15, r, alpha(rgb(0x000000), 0.35));
        draw_circle(x, y, r, mix(c, rgb(0x0b0e14), 0.25));
        draw_circle(x - r * 0.3, y - r * 0.3, r * 0.35, alpha(WHITE, 0.12));
    }

    // Food, in the colours the eyes see: edible glows, poison is spiky.
    for (i, f) in w.food.iter().enumerate() {
        let c = c3(food_colour(&w.cfg, f));
        let banded = item_core(&w.cfg, f);
        let (fx, fy) = seen_pos(&w.cfg, f, w.tick);
        let (x, y) = (ox + fx * s, oy + fy * s);
        let ph = i as f32 * 1.7;
        if f.kind == w.good_kind {
            let p = 0.5 + 0.5 * (time * 2.2 + ph).sin();
            draw_circle(x, y, fr * (3.0 + p), alpha(c, 0.05));
            draw_circle(x, y, fr * 2.0, alpha(c, 0.10 + 0.06 * p));
            draw_food(x, y, fr * 1.1, c, &w.cfg, f.kind, banded);
            draw_circle(x - fr * 0.3, y - fr * 0.3, fr * 0.35, alpha(WHITE, 0.7));
        } else {
            draw_poison_star(x, y, fr, time * 0.6 + ph, mix(c, rgb(0x000000), 0.15));
            draw_food(x, y, fr * 0.8, c, &w.cfg, f.kind, banded);
        }
    }

    draw_fov(w, g, sel);
    let colour = agent_colours(w);

    // Trails, under all bodies.
    for a in &w.agents {
        if let Some(t) = st.trails.get(&a.id) {
            let c = colour(a);
            let n = t.len();
            for (k, (p, q)) in t.iter().zip(t.iter().skip(1)).enumerate() {
                let f = (k + 1) as f32 / n as f32;
                draw_line(
                    ox + p.x * s,
                    oy + p.y * s,
                    ox + q.x * s,
                    oy + q.y * s,
                    ar * 0.55 * f,
                    alpha(c, 0.35 * f),
                );
            }
        }
    }

    for a in &w.agents {
        let (x, y) = (ox + a.x * s, oy + a.y * s);
        let body = colour(a);
        let (hc, hs) = (a.heading.cos(), a.heading.sin());
        // Local (forward, side) → screen.
        let at = |f: f32, sd: f32| vec2(x + hc * f - hs * sd, y + hs * f + hc * sd);

        // Glow: how much of the brain is firing right now.
        let act = if a.brain.is_empty() {
            0.0
        } else {
            (a.brain.spikes_last_tick as f32 / a.brain.len() as f32 * 4.0).min(1.0)
        };
        draw_circle(x, y, ar * 2.4, alpha(body, 0.04 + 0.16 * act));
        draw_selection_marks(a, x, y, ar, sel);

        // Eating: a ring and sparks in the colour just tasted.
        for k in 0..2 {
            let tv = a.taste[k];
            if tv > 0.3 {
                let c = kind_colour(&w.cfg, k as u8);
                let rr = ar * (1.3 + (1.0 - tv) * 2.4);
                draw_circle_lines(x, y, rr, 1.5, alpha(c, tv));
                for j in 0..6 {
                    let ang = j as f32 * 1.047 + a.id as f32;
                    draw_circle(x + ang.cos() * rr, y + ang.sin() * rr, 1.6, alpha(c, tv));
                }
            }
        }

        // Two fins that beat faster when the agent goes faster.
        let beat = time * (5.0 + 14.0 * a.speed / w.cfg.max_speed.max(1e-3)) + a.id as f32;
        for side in [-1.0f32, 1.0] {
            let mut p = at(-ar * 0.6, side * ar * 0.55);
            for j in 0..4 {
                let wig = (beat - j as f32 * 0.9).sin() * 0.55 * side;
                let ang = a.heading + std::f32::consts::PI - side * 0.45 + wig;
                let q = p + vec2(ang.cos(), ang.sin()) * ar * 0.5;
                draw_line(
                    p.x,
                    p.y,
                    q.x,
                    q.y,
                    (1.8 - j as f32 * 0.35).max(0.8),
                    alpha(body, 0.85),
                );
                p = q;
            }
        }

        // Body: an ellipse with a lighter core.
        let n = 18;
        let ell = |k: usize, sc: f32, shift: f32| {
            let t = std::f32::consts::TAU * k as f32 / n as f32;
            at(t.cos() * ar * 1.35 * sc + shift, t.sin() * ar * 0.95 * sc)
        };
        let core = mix(body, WHITE, 0.25);
        for k in 0..n {
            draw_triangle(vec2(x, y), ell(k, 1.0, 0.0), ell(k + 1, 1.0, 0.0), body);
        }
        let c2 = at(ar * 0.15, 0.0);
        for k in 0..n {
            draw_triangle(
                c2,
                ell(k, 0.55, ar * 0.15),
                ell(k + 1, 0.55, ar * 0.15),
                core,
            );
        }

        // Eyes looking ahead.
        for side in [-1.0f32, 1.0] {
            let e = at(ar * 0.8, side * ar * 0.45);
            draw_circle(e.x, e.y, ar * 0.32, WHITE);
            let pu = at(ar * 0.9, side * ar * 0.45);
            draw_circle(pu.x, pu.y, ar * 0.16, rgb(0x0b0e14));
        }
    }

    // Births sparkle, deaths fade.
    let now = get_time();
    for f in &st.fx {
        let t = ((now - f.t0) / 1.2) as f32;
        let (x, y) = (ox + f.pos.x * s, oy + f.pos.y * s);
        let fade = 1.0 - t;
        if f.birth {
            draw_circle_lines(x, y, ar * (1.0 + t * 2.5), 1.5, alpha(GREEN, 0.7 * fade));
            for j in 0..5 {
                let ang = j as f32 * 1.2566 + t * 2.0;
                let rr = ar * (1.0 + t * 2.0);
                draw_circle(
                    x + ang.cos() * rr,
                    y + ang.sin() * rr,
                    1.5,
                    alpha(WHITE, fade),
                );
            }
        } else {
            // A soul-like dot drifting up as it fades.
            let up = t * ar * 2.5;
            draw_circle(x, y - up, ar * 0.6 * fade, alpha(f.color, 0.35 * fade));
        }
    }
    clip(None);
}

fn draw_world(app: &mut App, r: Rect, u: f32) {
    let s = (app.world.cfg.width.recip() * r.w).min(r.h / app.world.cfg.height);
    let (ww, wh) = (app.world.cfg.width * s, app.world.cfg.height * s);
    let ox = r.x + (r.w - ww) / 2.0;
    let oy = r.y + (r.h - wh) / 2.0;
    let fr = (0.8 * app.world.cfg.item_radius * s).max(1.8);
    let ar = (5.6 * s).max(4.0);
    let sel = app.selected_agent().map(|a| (a.id, a.founder));
    let geo = Geo { ox, oy, s, ar, fr };
    match app.style {
        Style::Simple => {
            app.show.clear();
            draw_scene_simple(&app.world, r, &geo, sel);
        }
        Style::Showcase => {
            app.show.update(&app.world);
            draw_scene_showcase(&app.world, &app.show, r, &geo, sel);
        }
    }
    let w = &app.world;

    // Overlay: level, what is edible, and when it flips.
    let size = u * 0.62;
    let good = w.good_kind;
    let edible = kind_colour(&w.cfg, good);
    let edible_banded = kind_core(&w.cfg, good);
    let flips = w.cfg.flip_period > 0;
    let lvl = match w.cfg.dials {
        Some(d) => short_dials(&d),
        None => format!("Level {} · {}", w.cfg.level, level_info(w.cfg.level).0),
    };
    let label = if flips {
        let left = w.cfg.flip_period - w.tick % w.cfg.flip_period;
        format!("Edible   ·   {lvl}   ·   flips in {left}")
    } else {
        format!("Edible   ·   {lvl}")
    };
    let chip = Rect::new(
        ox + u * 0.4,
        oy + u * 0.4,
        text_w(&label, size, true) + u * 1.6,
        u * 1.3,
    );
    rrect(chip, chip.h / 2.0, alpha(PANEL, 0.85));
    draw_food(
        chip.x + u * 0.6,
        chip.y + chip.h / 2.0,
        u * 0.3,
        edible,
        &w.cfg,
        good,
        edible_banded,
    );
    txt_c(
        &label,
        chip.x + u * 1.05,
        chip.y + chip.h / 2.0,
        size,
        TEXT,
        true,
    );
    if flips {
        let t = (w.tick % w.cfg.flip_period) as f32 / w.cfg.flip_period as f32;
        bar(
            Rect::new(
                chip.x + u * 0.5,
                chip.y + chip.h - u * 0.22,
                chip.w - u,
                u * 0.12,
            ),
            t,
            edible,
        );
    }
    // Legend.
    let leg = (u * 0.55).max(9.5);
    let ly = oy + wh - u * 1.05;
    let lw = text_w("edible", leg, false)
        + text_w("poison", leg, false)
        + text_w("small → big brain", leg, false)
        + u * 5.4;
    rrect(
        Rect::new(ox + u * 0.4, ly - u * 0.6, lw, u * 1.2),
        u * 0.6,
        alpha(PANEL, 0.85),
    );
    let mut lx = ox + u * 0.9;
    draw_item(lx, ly, u * 0.2, edible, edible_banded);
    lx += u * 0.5;
    lx += txt_c("edible", lx, ly, leg, DIM, false) + u * 0.7;
    let poison = kind_colour(&w.cfg, 1 - good);
    if app.style == Style::Showcase {
        draw_poison_star(lx, ly, u * 0.2, 0.0, poison);
    } else {
        draw_circle_lines(lx, ly, u * 0.3, 1.0, alpha(RED, 0.6));
    }
    draw_item(lx, ly, u * 0.16, poison, kind_core(&w.cfg, 1 - good));
    lx += u * 0.5;
    lx += txt_c("poison", lx, ly, leg, DIM, false) + u * 0.7;
    for (k, t) in [0.0, 0.5, 1.0].iter().enumerate() {
        draw_circle(lx + k as f32 * u * 0.45, ly, u * 0.18, brain_colour(*t));
    }
    lx += u * 1.4;
    txt_c("small → big brain", lx, ly, leg, DIM, false);

    // Style switch, top right of the world.
    let ss = u * 0.6;
    let names = ["Simple", "Showcase"];
    let sw_ = names
        .iter()
        .map(|n| text_w(n, ss, true))
        .fold(0.0, f32::max)
        + u * 1.2;
    let toggle = Rect::new(
        ox + ww - sw_ * 2.0 - u * 0.5,
        oy + u * 0.4,
        sw_ * 2.0 + u * 0.1,
        u * 1.3,
    );
    rrect(toggle, toggle.h / 2.0, alpha(PANEL, 0.85));
    for (i, n) in names.iter().enumerate() {
        let seg = Rect::new(
            toggle.x + u * 0.05 + i as f32 * sw_,
            toggle.y + u * 0.1,
            sw_,
            toggle.h - u * 0.2,
        );
        let on = (i == 1) == (app.style == Style::Showcase);
        if on {
            rrect(seg, seg.h / 2.0, RAISED);
        }
        let tw = text_w(n, ss, true);
        txt_c(
            n,
            seg.x + (seg.w - tw) / 2.0,
            seg.y + seg.h / 2.0,
            ss,
            if on { TEXT } else { DIM },
            true,
        );
    }
    if clicked_in(toggle) {
        app.style = if app.style == Style::Simple {
            Style::Showcase
        } else {
            Style::Simple
        };
        if let Some(p) = style_path() {
            let _ = std::fs::write(
                p,
                if app.style == Style::Showcase {
                    "showcase"
                } else {
                    "simple"
                },
            );
        }
        return;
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
            let pick = best.filter(|b| b.1 < reach * reach).map(|b| b.0);
            if pick.is_some() {
                app.tab = Tab::Agent;
            }
            app.selected = pick;
        }
    }
}

// ---------- agent panel ----------

fn draw_agent(app: &mut App, r: Rect, u: f32) {
    let size = u * 0.72;
    let pad = u * 0.6;
    let Some(a) = app.selected_agent() else {
        let mut y = r.y + u * 1.2;
        let msg = if !app.show_world {
            "The world is hidden. Pick an agent to follow:"
        } else if app.selected.is_some() {
            "The agent you followed has died. Tap another one,"
        } else {
            "Tap an agent in the world to see its brain,"
        };
        txt_c(msg, r.x + pad, y, size, TEXT, false);
        y += u * 1.2;
        if app.show_world {
            txt_c("or pick one:", r.x + pad, y, size, DIM, false);
            y += u * 1.2;
        }
        let bw = ((r.w - 3.0 * pad) / 2.0).min(u * 9.0);
        let b1 = Rect::new(r.x + pad, y, bw, u * 1.8);
        let b2 = Rect::new(r.x + pad * 2.0 + bw, y, bw, u * 1.8);
        let oldest = app
            .world
            .agents
            .iter()
            .max_by_key(|a| (a.age, a.id))
            .map(|a| a.id);
        let parent = app
            .world
            .agents
            .iter()
            .max_by_key(|a| (a.children, a.id))
            .map(|a| a.id);
        if button(b1, "Oldest", size, false) {
            app.selected = oldest;
        }
        if button(b2, "Most children", size, false) {
            app.selected = parent;
        }
        return;
    };
    let cfg = &app.world.cfg;
    let b = &a.brain;

    // Header card.
    let card = Rect::new(r.x + pad, r.y + pad * 0.5, r.w - 2.0 * pad, u * 6.6);
    rrect(card, u * 0.45, CARD);
    let x0 = card.x + pad;
    let mut y = card.y + u * 0.95;
    txt_c(&format!("Agent #{}", a.id), x0, y, u * 0.85, TEXT, true);
    let meals = a.ate_good + a.ate_bad;
    let right = if meals > 0 {
        format!(
            "{} good · {} bad meals ({:.0}%)",
            a.ate_good,
            a.ate_bad,
            100.0 * a.ate_good as f32 / meals as f32
        )
    } else {
        "no meals yet".to_owned()
    };
    txt_right(&right, card.x + card.w - pad, y, size * 0.9, DIM, false);
    y += u * 1.1;
    let info = format!(
        "gen {}  ·  age {}  ·  {} children  ·  family of founder #{}",
        a.generation, a.age, a.children, a.founder
    );
    txt_c(&info, x0, y, size * 0.9, DIM, false);
    y += u * 1.1;
    let label_w = u * 4.2;
    let bw = card.w - 2.0 * pad - label_w - u * 3.0;
    txt_c("Energy", x0, y, size * 0.9, TEXT, false);
    bar(
        Rect::new(x0 + label_w, y - u * 0.18, bw, u * 0.36),
        a.energy / cfg.max_energy,
        AMBER,
    );
    txt_right(
        &format!("{:.0}", a.energy),
        card.x + card.w - pad,
        y,
        size * 0.9,
        AMBER,
        true,
    );
    y += u * 0.95;
    txt_c("Dopamine", x0, y, size * 0.9, TEXT, false);
    let dr = Rect::new(x0 + label_w, y - u * 0.18, bw, u * 0.36);
    rrect(dr, dr.h / 2.0, RAISED);
    let d = b.dopamine.clamp(-1.0, 1.0);
    let mid = dr.x + dr.w / 2.0;
    let dw = dr.w / 2.0 * d.abs();
    if dw > 0.5 {
        let (x, c) = if d > 0.0 {
            (mid, GREEN)
        } else {
            (mid - dw, RED)
        };
        rrect(Rect::new(x, dr.y, dw, dr.h), dr.h / 2.0, c);
    }
    draw_line(mid, dr.y - 2.0, mid, dr.y + dr.h + 2.0, 1.0, DIM);
    txt_right(
        &format!("{:+.2}", b.dopamine),
        card.x + card.w - pad,
        y,
        size * 0.9,
        if d >= 0.0 { GREEN } else { RED },
        true,
    );
    // Retina: what the agent sees now (left to right). A tick under a
    // pixel = a sensor neuron reads that pixel, in the channel's colour.
    y += u * 1.05;
    txt_c("Retina", x0, y, size * 0.9, TEXT, false);
    let eye = cfg.eye();
    let px = eye.cols;
    if px > 0 && a.last_sensors.len() >= N_BODY + eye.pixels() * 3 {
        let mut seen = vec![false; eye.pixels()];
        for &(_, input) in &b.sensor_neurons {
            if let Some((p, _)) = input_pixel(input as usize) {
                if p < seen.len() {
                    seen[p] = true;
                }
            }
        }
        let label = format!(
            "{} px · {} sensors",
            seen.iter().filter(|v| **v).count(),
            b.sensor_neurons.len()
        );
        let lw = text_w(&label, size * 0.9, false) + u * 0.5;
        let strip = Rect::new(
            x0 + label_w,
            y - u * 0.32,
            (bw + u * 3.0 - lw).max(u),
            u * 0.5,
        );
        let pw = strip.w / px as f32;
        // Rows top to bottom (one row = a 1D eye).
        let rh = strip.h / eye.rows as f32;
        for row in 0..eye.rows {
            for p in 0..px {
                let i = N_BODY + eye.slot(p, row) * 3;
                let v = &a.last_sensors[i..i + 3];
                draw_rectangle(
                    strip.x + p as f32 * pw,
                    strip.y + row as f32 * rh,
                    pw - 1.0,
                    rh.max(1.0),
                    c3([v[0], v[1], v[2]]),
                );
            }
        }
        draw_rectangle_lines(strip.x, strip.y, strip.w, strip.h, 1.0, alpha(TEXT, 0.2));
        // The last bite, above the strip: the target's columns (outline)
        // and the bitten ones (pink).
        if let Some((bitten, object)) = &a.last_bite {
            for p in 0..px.min(bitten.len()).min(object.len()) {
                let bx = strip.x + p as f32 * pw;
                let by = strip.y - u * 0.22;
                if object[p] {
                    draw_rectangle_lines(bx, by, pw - 1.0, u * 0.16, 1.0, TEXT);
                }
                if bitten[p] {
                    draw_rectangle(bx + 1.0, by + 1.0, pw - 3.0, u * 0.16 - 2.0, PINK);
                }
            }
        }
        for &(_, input) in &b.sensor_neurons {
            if let Some((p, c)) = input_pixel(input as usize) {
                if p < eye.pixels() {
                    let col = eye.place(p).0;
                    let tx = strip.x + col as f32 * pw + pw * (0.25 + 0.25 * c as f32);
                    draw_line(
                        tx,
                        strip.y + strip.h + 2.0,
                        tx,
                        strip.y + strip.h + u * 0.28,
                        2.0,
                        CH_COLOURS[c],
                    );
                }
            }
        }
        txt_right(&label, card.x + card.w - pad, y, size * 0.9, DIM, false);
    }
    let novice = if meals < NOVICE_MEALS {
        "  ·  still a novice eater"
    } else {
        ""
    };
    let brain_line = format!(
        "{} neurons ({} hidden types)  ·  {} synapses  ·  +{} grown −{} pruned{novice}",
        b.len(),
        a.genome.hidden_types(),
        b.synapse_count(),
        b.synapses_grown,
        b.synapses_pruned,
    );
    txt_c(
        &brain_line,
        r.x + pad,
        card.y + card.h + u * 0.8,
        size * 0.85,
        DIM,
        false,
    );

    // Receptive fields: for hidden neurons fed by the retina, the weight
    // each gets from every pixel (green = excitatory, red = inhibitory).
    let mut top = card.y + card.h + u * 1.6;
    let eye = cfg.eye();
    let px = eye.cols;
    let mut fields: Vec<Option<Vec<f32>>> = vec![None; b.len()];
    for &(neuron, input) in &b.sensor_neurons {
        let Some((p, _)) = input_pixel(input as usize) else {
            continue;
        };
        if p >= eye.pixels() {
            continue;
        }
        // Columns only: rows of a 2D eye add up.
        let p = eye.place(p).0;
        let sign = if a.genome.types[b.ntype[neuron as usize] as usize].excitatory {
            1.0
        } else {
            -1.0
        };
        for syn in &b.out[neuron as usize] {
            let post = syn.post as usize;
            if a.genome.types[b.ntype[post] as usize].role == Role::Hidden {
                fields[post].get_or_insert_with(|| vec![0.0; px])[p] += sign * syn.w;
            }
        }
    }
    let mut rfs: Vec<Vec<f32>> = fields
        .into_iter()
        .flatten()
        .filter(|f| f.iter().filter(|w| w.abs() > 1e-6).count() >= 2)
        .collect();
    rfs.sort_by(|x, y| {
        let sx: f32 = x.iter().map(|w| w.abs()).sum();
        let sy: f32 = y.iter().map(|w| w.abs()).sum();
        sy.total_cmp(&sx)
    });
    rfs.truncate(8);
    if !rfs.is_empty() {
        let label = format!("Receptive fields · what {} hidden neurons see", rfs.len());
        txt_c(&label, r.x + pad, top - u * 0.1, size * 0.85, DIM, false);
        let cols = 4usize;
        let gap = u * 0.4;
        let cw = (r.w - 2.0 * pad - gap * (cols as f32 - 1.0)) / cols as f32;
        let ch = u * 0.45;
        let y0 = top + u * 0.4;
        for (k, f) in rfs.iter().enumerate() {
            let cx = r.x + pad + (k % cols) as f32 * (cw + gap);
            let cy = y0 + (k / cols) as f32 * (ch + u * 0.3);
            let m = f.iter().fold(1e-6f32, |m, w| m.max(w.abs()));
            let pw = cw / px as f32;
            for (p, w) in f.iter().enumerate() {
                let v = w / m;
                let c = if v >= 0.0 {
                    mix(RAISED, GREEN, v)
                } else {
                    mix(RAISED, RED, -v)
                };
                draw_rectangle(cx + p as f32 * pw, cy, pw.max(1.0), ch, c);
            }
        }
        let rows = rfs.len().div_ceil(cols) as f32;
        top = y0 + rows * (ch + u * 0.3) + u * 0.5;
    }

    // Network on the brain sheet.
    let area = Rect::new(r.x + pad, top, r.w - 2.0 * pad, r.y + r.h - top - u * 1.9);
    if area.h < u * 3.0 {
        return;
    }
    rrect(area, u * 0.45, alpha(CARD, 0.6));
    let inner = Rect::new(
        area.x + u * 0.8,
        area.y + u * 0.8,
        area.w - u * 1.6,
        area.h - u * 1.6,
    );
    let p = |i: usize| {
        let (x, y) = b.pos[i];
        vec2(inner.x + x * inner.w, inner.y + y * inner.h)
    };
    let w_max = a.genome.w_max.max(1e-3);
    for (pre, out) in b.out.iter().enumerate() {
        let exc = a.genome.types[b.ntype[pre] as usize].excitatory;
        let pa = p(pre);
        let active = b.spiked[pre];
        for syn in out {
            let pb = p(syn.post as usize);
            let k = (syn.w / w_max).min(1.0);
            let base = if exc { GREEN } else { RED };
            let c = alpha(base, if active { 0.9 } else { 0.1 + 0.45 * k });
            draw_line(pa.x, pa.y, pb.x, pb.y, 0.8 + 1.8 * k, c);
        }
    }
    let nr = (u * 0.3).max(3.0);
    for i in 0..b.len() {
        let role = a.genome.types[b.ntype[i] as usize].role;
        let base = match role {
            Role::Sensor(s) => match input_pixel(s as usize) {
                Some((_, c)) => CH_COLOURS[c],
                None => VIOLET,
            },
            Role::Sheet(c) if c >= 3 => MOTION_COLOURS[(c as usize - 3).min(1)],
            Role::Sheet(c) => CH_COLOURS[(c as usize).min(2)],
            Role::Motor(_) => AMBER,
            Role::Mouth => PINK,
            Role::Hidden => rgb(0xcbd5e1),
        };
        let q = p(i);
        let lit = b.spiked[i] || b.rate[i] > 0.15;
        if lit {
            draw_circle(q.x, q.y, nr * 2.4, alpha(base, 0.25));
            draw_circle(q.x, q.y, nr * 1.2, WHITE);
        } else {
            draw_circle(q.x, q.y, nr, mix(base, CARD, 0.35));
        }
        if matches!(
            role,
            Role::Motor(_) | Role::Sensor(_) | Role::Sheet(_) | Role::Mouth
        ) {
            draw_circle_lines(q.x, q.y, nr * 1.7, 1.5, base);
        }
    }
    // Legend.
    let ly = area.y + area.h + u * 0.9;
    let leg = (u * 0.55).max(9.5);
    let mut lx = r.x + pad;
    for (c, name, ring) in [
        (CH_COLOURS[0], "red", true),
        (CH_COLOURS[1], "green", true),
        (CH_COLOURS[2], "blue pixel", true),
        (MOTION_COLOURS[0], "motion", true),
        (VIOLET, "hunger/taste", true),
        (AMBER, "wheel", true),
        (PINK, "mouth", true),
        (rgb(0xcbd5e1), "hidden", false),
        (GREEN, "excites", false),
        (RED, "inhibits", false),
    ] {
        let need = text_w(name, leg, false) + u * 1.2;
        if lx + need > r.x + r.w {
            break;
        }
        if name == "excites" || name == "inhibits" {
            draw_line(lx - u * 0.2, ly, lx + u * 0.3, ly, 2.5, c);
        } else if ring {
            draw_circle_lines(lx, ly, u * 0.2, 1.5, c);
        } else {
            draw_circle(lx, ly, u * 0.18, c);
        }
        lx += u * 0.55;
        lx += txt_c(name, lx, ly, leg, DIM, false) + u * 0.6;
    }
}

// ---------- graphs ----------

fn draw_graphs(app: &mut App, r: Rect, u: f32) {
    let list = charts(app.tab);
    let gap = u * 0.5;
    let cols = ((r.w / (u * 14.0)).floor() as usize).clamp(1, 3);
    let rows = list.len().div_ceil(cols);
    let min_h = u * 9.0;
    let ch = ((r.h - gap * (rows as f32 + 1.0)) / rows as f32).max(min_h);
    let cw = (r.w - gap * (cols as f32 + 1.0)) / cols as f32;
    let content = rows as f32 * (ch + gap) + gap;
    let max_scroll = (content - r.h).max(0.0);

    // Scroll with the wheel or by dragging.
    if hovered(r) {
        app.scroll -= mouse_wheel().1 * u * 2.0;
        if is_mouse_button_pressed(MouseButton::Left) {
            app.drag_y = Some(mouse_position().1);
        }
    }
    if let Some(y0) = app.drag_y {
        if is_mouse_button_down(MouseButton::Left) {
            let y = mouse_position().1;
            app.scroll -= y - y0;
            app.drag_y = Some(y);
        } else {
            app.drag_y = None;
        }
    }
    app.scroll = app.scroll.clamp(0.0, max_scroll);

    let dpi = screen_dpi_scale();
    let gl = unsafe { get_internal_gl() };
    gl.quad_gl.scissor(Some((
        (r.x * dpi) as i32,
        (r.y * dpi) as i32,
        (r.w * dpi) as i32,
        (r.h * dpi) as i32,
    )));
    for (i, c) in list.iter().enumerate() {
        let (cx, cy) = (i % cols, i / cols);
        let rect = Rect::new(
            r.x + gap + cx as f32 * (cw + gap),
            r.y + gap + cy as f32 * (ch + gap) - app.scroll,
            cw,
            ch,
        );
        if rect.y > r.y + r.h || rect.y + rect.h < r.y {
            continue;
        }
        draw_chart(rect, c, &app.history, u);
    }
    let gl = unsafe { get_internal_gl() };
    gl.quad_gl.scissor(None);

    // Scroll indicator.
    if max_scroll > 0.0 {
        let track = r.h - 2.0 * gap;
        let th = track * r.h / content;
        let ty = r.y + gap + (track - th) * app.scroll / max_scroll;
        rrect(
            Rect::new(r.x + r.w - u * 0.3, ty, u * 0.15, th),
            u * 0.075,
            alpha(TEXT, 0.25),
        );
    }
}

// ---------- settings ----------

/// One number the player can change from the Settings tab.
#[derive(Clone)]
struct Field {
    name: &'static str,
    hint: &'static str,
    /// Size of one +/- step.
    step: f32,
    min: f32,
    max: f32,
    /// Applied to the running world at once (else: on the next new world).
    live: bool,
    /// Whole numbers (else shown with decimals).
    whole: bool,
    get: fn(&Config) -> f32,
    set: fn(&mut Config, f32),
}

/// Settings grouped under a heading.
fn settings_fields() -> Vec<(&'static str, Vec<Field>)> {
    use evobrain_core::config::Dial;
    fn dial(c: &Config, d: Dial) -> f32 {
        c.dials.map_or(0.0, |x| x.get(d))
    }
    let dial_field = |name, hint, get: fn(&Config) -> f32, set: fn(&mut Config, f32)| Field {
        name,
        hint,
        step: 0.05,
        min: 0.0,
        max: 1.0,
        live: true,
        whole: false,
        get,
        set,
    };
    vec![
        (
            "Dials",
            vec![
                dial_field(
                    "Shape",
                    "0: lighter food, darker poison · 1: same greys, different order",
                    |c| dial(c, Dial::Shape),
                    |c, v| c.set_dial(Dial::Shape, v),
                ),
                dial_field(
                    "Photo",
                    "The patterns blend into real photos (cat vs cup)",
                    |c| dial(c, Dial::Photo),
                    |c, v| c.set_dial(Dial::Photo, v),
                ),
                dial_field(
                    "Photo likeness",
                    "0: the cat brighter, the cup darker · 1: the cup has the cat's greys",
                    |c| dial(c, Dial::Alike),
                    |c, v| c.set_dial(Dial::Alike, v),
                ),
                dial_field(
                    "Motion",
                    "Items drift (to 0.5), then poison also sways (to 1)",
                    |c| dial(c, Dial::Motion),
                    |c, v| c.set_dial(Dial::Motion, v),
                ),
                dial_field(
                    "Bites",
                    "Touching feeds 1 − bites; outlining (mouth bites) takes over",
                    |c| dial(c, Dial::Bites),
                    |c, v| c.set_dial(Dial::Bites, v),
                ),
                dial_field(
                    "Camouflage",
                    "Items wear the brick wall's texture: food first, then poison",
                    |c| dial(c, Dial::Camo),
                    |c, v| c.set_dial(Dial::Camo, v),
                ),
                dial_field(
                    "Photo views",
                    "Each item shows its photo its own way: zoomed, shifted, mirrored",
                    |c| c.photo_views,
                    |c, v| c.photo_views = v,
                ),
                dial_field(
                    "Map gradient",
                    "Dials vary across the map by this much: easy left, hard right",
                    |c| c.dial_spread,
                    |c, v| {
                        if c.dials.is_none() {
                            c.set_dials(Default::default());
                        }
                        c.dial_spread = v;
                    },
                ),
            ],
        ),
        (
            "Food",
            vec![
                Field {
                    name: "Food regrowth",
                    hint: "New items per tick: how many agents the world can feed",
                    step: 0.1,
                    min: 0.1,
                    max: 20.0,
                    live: true,
                    whole: false,
                    get: |c| c.food_regrowth,
                    set: |c, v| c.food_regrowth = v,
                },
                Field {
                    name: "Food items (max)",
                    hint: "Most items on the ground at once, half of each kind",
                    step: 50.0,
                    min: 50.0,
                    max: 10000.0,
                    live: true,
                    whole: true,
                    get: |c| c.food_count as f32,
                    set: |c, v| c.food_count = v as usize,
                },
                Field {
                    name: "Food energy",
                    hint: "Energy from eating the edible kind",
                    step: 5.0,
                    min: 5.0,
                    max: 300.0,
                    live: true,
                    whole: true,
                    get: |c| c.food_energy,
                    set: |c, v| c.food_energy = v,
                },
                Field {
                    name: "Poison energy",
                    hint: "Energy change from eating the other kind",
                    step: 5.0,
                    min: -300.0,
                    max: 0.0,
                    live: true,
                    whole: true,
                    get: |c| c.poison_energy,
                    set: |c, v| c.poison_energy = v,
                },
                Field {
                    name: "Food drift",
                    hint: "How fast food moves around",
                    step: 0.05,
                    min: 0.0,
                    max: 2.0,
                    live: true,
                    whole: false,
                    get: |c| c.food_speed,
                    set: |c, v| c.food_speed = v,
                },
                Field {
                    name: "Edible kind swaps every",
                    hint: "Ticks between swaps, 0 = never (levels reset this)",
                    step: 500.0,
                    min: 0.0,
                    max: 100000.0,
                    live: true,
                    whole: true,
                    get: |c| c.flip_period as f32,
                    set: |c, v| c.flip_period = v as u64,
                },
            ],
        ),
        (
            "Population",
            vec![
                Field {
                    name: "Max agents",
                    hint: "Births stop above this (high values slow phones)",
                    step: 50.0,
                    min: 10.0,
                    max: 5000.0,
                    live: true,
                    whole: true,
                    get: |c| c.max_population as f32,
                    set: |c, v| {
                        c.max_population = v as usize;
                        c.min_population = c.min_population.min(c.max_population);
                        c.initial_population = c.initial_population.min(c.max_population);
                    },
                },
                Field {
                    name: "Min agents",
                    hint: "Newcomers are added below this",
                    step: 5.0,
                    min: 0.0,
                    max: 1000.0,
                    live: true,
                    whole: true,
                    get: |c| c.min_population as f32,
                    set: |c, v| {
                        c.min_population = v as usize;
                        c.max_population = c.max_population.max(c.min_population);
                    },
                },
                Field {
                    name: "Random newcomers",
                    hint: "Share of newcomers that are random until 200 births; then only copies",
                    step: 0.1,
                    min: 0.0,
                    max: 1.0,
                    live: true,
                    whole: false,
                    get: |c| c.reseed_random_share,
                    set: |c, v| c.reseed_random_share = v,
                },
                Field {
                    name: "Starting agents",
                    hint: "Agents in a new world",
                    step: 10.0,
                    min: 1.0,
                    max: 5000.0,
                    live: false,
                    whole: true,
                    get: |c| c.initial_population as f32,
                    set: |c, v| {
                        c.initial_population = v as usize;
                        c.max_population = c.max_population.max(c.initial_population);
                    },
                },
            ],
        ),
        (
            "Bodies",
            vec![
                Field {
                    name: "Max age",
                    hint: "Ticks an agent can live",
                    step: 500.0,
                    min: 500.0,
                    max: 200000.0,
                    live: true,
                    whole: true,
                    get: |c| c.max_age as f32,
                    set: |c, v| c.max_age = v as u32,
                },
                Field {
                    name: "Max speed",
                    hint: "Units per tick",
                    step: 0.25,
                    min: 0.25,
                    max: 10.0,
                    live: true,
                    whole: false,
                    get: |c| c.max_speed,
                    set: |c, v| c.max_speed = v,
                },
                Field {
                    name: "Eye range",
                    hint: "How far agents see",
                    step: 10.0,
                    min: 10.0,
                    max: 400.0,
                    live: true,
                    whole: true,
                    get: |c| c.eye_range,
                    set: |c, v| c.eye_range = v,
                },
                Field {
                    name: "Eye rows",
                    hint: "1 = a 1D eye; 3, 5… also see above and below (odd)",
                    step: 2.0,
                    min: 1.0,
                    max: 15.0,
                    live: true,
                    whole: true,
                    get: |c| c.retina_rows as f32,
                    set: |c, v| c.retina_rows = (v.round() as usize).max(1) | 1,
                },
                Field {
                    name: "Max neurons per brain",
                    hint: "Upper limit on brain size",
                    step: 50.0,
                    min: 50.0,
                    max: 3000.0,
                    live: false,
                    whole: true,
                    get: |c| c.max_neurons as f32,
                    set: |c, v| c.max_neurons = v as usize,
                },
            ],
        ),
        (
            "Costs per tick",
            vec![
                Field {
                    name: "Living cost",
                    hint: "Paid by every agent, every tick",
                    step: 0.005,
                    min: 0.0,
                    max: 1.0,
                    live: true,
                    whole: false,
                    get: |c| c.base_cost,
                    set: |c, v| c.base_cost = v,
                },
                Field {
                    name: "Cost per neuron",
                    hint: "What a bigger brain costs",
                    step: 0.0005,
                    min: 0.0,
                    max: 0.05,
                    live: true,
                    whole: false,
                    get: |c| c.neuron_cost,
                    set: |c, v| c.neuron_cost = v,
                },
                Field {
                    name: "Cost of moving",
                    hint: "Per unit of speed",
                    step: 0.005,
                    min: 0.0,
                    max: 0.5,
                    live: true,
                    whole: false,
                    get: |c| c.move_cost,
                    set: |c, v| c.move_cost = v,
                },
            ],
        ),
        (
            "Auto level and boost",
            vec![
                Field {
                    name: "Selectivity needed",
                    hint: "Above it auto level goes up; below it, if stuck, auto boost helps",
                    step: 0.5,
                    min: 1.0,
                    max: 10.0,
                    live: true,
                    whole: false,
                    get: |c| c.auto_min_selectivity,
                    set: |c, v| c.auto_min_selectivity = v,
                },
                Field {
                    name: "Ticks per level (min)",
                    hint: "Fewest ticks at a level before auto goes up; doubled after a failed try",
                    step: 50_000.0,
                    min: 50_000.0,
                    max: 5_000_000.0,
                    live: true,
                    whole: true,
                    get: |c| c.auto_min_ticks as f32,
                    set: |c, v| c.auto_min_ticks = v as u64,
                },
            ],
        ),
        (
            "World",
            vec![
                Field {
                    name: "Eye columns",
                    hint:
                        "Pixels across the eye of a new world (24 reached cat vs cup; 12 did not)",
                    step: 12.0,
                    min: 12.0,
                    max: 48.0,
                    live: false,
                    whole: true,
                    get: |c| c.retina_pixels as f32,
                    set: |c, v| c.retina_pixels = v as usize,
                },
                Field {
                    name: "World width",
                    hint: "Size of a new world (it wraps around)",
                    step: 100.0,
                    min: 200.0,
                    max: 4000.0,
                    live: false,
                    whole: true,
                    get: |c| c.width,
                    set: |c, v| c.width = v,
                },
                Field {
                    name: "World height",
                    hint: "Size of a new world (it wraps around)",
                    step: 100.0,
                    min: 200.0,
                    max: 4000.0,
                    live: false,
                    whole: true,
                    get: |c| c.height,
                    set: |c, v| c.height = v,
                },
            ],
        ),
    ]
}

fn fmt_field(f: &Field, v: f32) -> String {
    if f.whole && v.abs() >= 100_000.0 {
        return compact(v);
    }
    if f.whole {
        format!("{v:.0}")
    } else if f.step < 0.001 {
        format!("{v:.4}")
    } else if f.step < 0.01 {
        format!("{v:.3}")
    } else {
        format!("{v:.2}")
    }
}

/// Change a field by `dir` steps, on the next world and, if live, on the running one.
fn nudge(app: &mut App, f: &Field, dir: f32) {
    let v = (f.get)(&app.next) + dir * f.step;
    // Snap to the step grid so repeated taps do not drift (0.1 + 0.2 ...).
    let v = ((v / f.step).round() * f.step).clamp(f.min, f.max);
    (f.set)(&mut app.next, v);
    if f.live {
        let before = app.world.cfg.clone();
        (f.set)(&mut app.world.cfg, v);
        if app.world.cfg.dials != before.dials || app.world.cfg.dial_spread != before.dial_spread {
            app.world.dials_changed();
        } else {
            // A value the dials set, changed by hand: keep it across dial
            // moves (see `Config::pins`).
            app.world.cfg.record_pins(&before);
            app.next.pins = app.world.cfg.pins.clone();
        }
        // Keep the linked limits (min/max agents) in step too.
        app.world.cfg.max_population = app.next.max_population;
        app.world.cfg.min_population = app.next.min_population;
    }
    app.save_settings();
}

fn set_level(app: &mut App, level: u8) {
    app.world.set_level(level);
    app.next.apply_level(level);
    app.save_settings();
    let (name, desc) = level_info(level);
    app.toast(&format!("Level {level} · {name}: {desc}"));
}

fn start_new_world(app: &mut App) {
    app.world = new_world_with(app.next.clone());
    app.history.clear();
    app.selected = None;
    app.show.clear();
    app.toast("Started a new world");
}

/// A button that reacts on press and tells the caller the press is taken
/// (so it does not also start a scroll).
fn press_button(r: Rect, label: &str, size: f32, active: bool, taken: &mut bool) -> bool {
    let hit = button(r, label, size, active);
    if hit {
        *taken = true;
    }
    hit
}

#[cfg(target_os = "android")]
const SHARE_HINT: &str = "Summary, stats and save, to Downloads/EvoBrain, then the share sheet";
#[cfg(not(target_os = "android"))]
const SHARE_HINT: &str = "Summary, stats and save, to Downloads/EvoBrain; summary copied";

/// Exports the run (summary, stats, save) and opens a way to send it.
fn share_experiment(app: &mut App) {
    let source = if cfg!(target_os = "android") {
        "Android app"
    } else if cfg!(target_os = "macos") {
        "macOS app"
    } else if cfg!(windows) {
        "Windows app"
    } else {
        "desktop app"
    };
    let now = macroquad::miniquad::date::now() as u64;
    let r = evobrain_core::report::build(&app.world, &app.history, source, now);
    match share::share(&r) {
        Ok(msg) | Err(msg) => app.toast(&msg),
    }
}

/// Level paths shown as groups in the settings (title, first, last).
const LEVEL_GROUPS: [(&str, u8, u8); 6] = [
    ("Colour", 1, FIRST_GREY_LEVEL - 1),
    ("Greyscale", FIRST_GREY_LEVEL, FIRST_PHOTO_LEVEL - 1),
    ("Photos", FIRST_PHOTO_LEVEL, FIRST_MOTION_LEVEL - 1),
    ("Motion", FIRST_MOTION_LEVEL, FIRST_BITE_LEVEL - 1),
    ("Mouths", FIRST_BITE_LEVEL, FIRST_CAMO_LEVEL - 1),
    ("Common fate", FIRST_CAMO_LEVEL, MAX_LEVEL),
];

/// Draws a level in the list: number badge, name, and its one-line
/// description (the tap is handled by the caller).
fn level_row(r: Rect, n: u8, active: bool, u: f32) {
    let col = if active {
        ACCENT
    } else if hovered(r) {
        HOVER
    } else {
        RAISED
    };
    rrect(r, u * 0.45, col);
    let (name, desc) = level_info(n);
    let pad = u * 0.5;
    let badge = r.h - pad * 1.2;
    let br = Rect::new(r.x + pad * 0.6, r.y + pad * 0.6, badge, badge);
    rrect(br, badge * 0.3, if active { rgb(0x3d6fd6) } else { CARD });
    let num = n.to_string();
    let ns = u * 0.8;
    txt_c(
        &num,
        br.x + (br.w - text_w(&num, ns, true)) / 2.0,
        br.y + br.h / 2.0,
        ns,
        TEXT,
        true,
    );
    let tx = br.x + br.w + pad;
    let tw = r.x + r.w - tx - pad;
    let (s1, s2) = (u * 0.72, u * 0.56);
    txt_c(
        &fit(name, s1, true, tw),
        tx,
        r.y + r.h * 0.33,
        s1,
        TEXT,
        true,
    );
    txt_c(
        &fit(desc, s2, false, tw),
        tx,
        r.y + r.h * 0.69,
        s2,
        if active { TEXT } else { DIM },
        false,
    );
}

/// A settings card with a name, a hint and an on/off switch. True when the
/// switch was tapped.
fn toggle_card(card: Rect, name: &str, hint: &str, on: bool, u: f32, taken: &mut bool) -> bool {
    let pad = u * 0.7;
    let (name_s, hint_s) = (u * 0.7, u * 0.55);
    rrect(card, u * 0.4, CARD);
    let tw = u * 3.2;
    let th = u * 1.7;
    let tog = Rect::new(
        card.x + card.w - pad - tw,
        card.y + (card.h - th) / 2.0,
        tw,
        th,
    );
    let text_max = tog.x - card.x - pad * 1.5;
    txt_c(
        &fit(name, name_s, true, text_max),
        card.x + pad,
        card.y + card.h * 0.36,
        name_s,
        TEXT,
        true,
    );
    txt_c(
        &fit(hint, hint_s, false, text_max),
        card.x + pad,
        card.y + card.h * 0.7,
        hint_s,
        DIM,
        false,
    );
    // A switch: green track with the knob right when on.
    rrect(tog, th / 2.0, if on { GREEN } else { RAISED });
    let k = th - u * 0.4;
    let kx = if on {
        tog.x + tog.w - k - u * 0.2
    } else {
        tog.x + u * 0.2
    };
    draw_circle(
        kx + k / 2.0,
        tog.y + th / 2.0,
        k / 2.0,
        if on { BG } else { DIM },
    );
    let hit = clicked_in(card);
    if hit {
        *taken = true;
    }
    hit
}

/// A settings card with a name, a hint and a button (an action, not an
/// on/off). True when the button was pressed.
fn action_card(card: Rect, name: &str, hint: &str, label: &str, u: f32, taken: &mut bool) -> bool {
    let pad = u * 0.7;
    let (name_s, hint_s) = (u * 0.7, u * 0.55);
    rrect(card, u * 0.4, CARD);
    let bw = text_w(label, name_s * 0.9, true) + u * 1.6;
    let b = Rect::new(
        card.x + card.w - pad * 0.6 - bw,
        card.y + (card.h - u * 2.0) / 2.0,
        bw,
        u * 2.0,
    );
    let text_max = b.x - card.x - pad * 1.5;
    txt_c(
        &fit(name, name_s, true, text_max),
        card.x + pad,
        card.y + card.h * 0.36,
        name_s,
        TEXT,
        true,
    );
    txt_c(
        &fit(hint, hint_s, false, text_max),
        card.x + pad,
        card.y + card.h * 0.7,
        hint_s,
        DIM,
        false,
    );
    press_button(b, label, name_s * 0.9, true, taken)
}

/// A foldable section title. Returns whether the section is open. It
/// folds or opens on a tap (press and release without moving), so a
/// scroll that starts on it does not.
fn section(app: &mut App, title: &'static str, x0: f32, y: &mut f32, w: f32, u: f32) -> bool {
    let head = u * 0.8;
    let r = Rect::new(x0, *y, w, head * 1.9);
    let open = !app.folded.contains(&title);
    // Chevron: down when open, right when folded.
    let (cx, cy, s) = (x0 + head * 0.45, *y + r.h / 2.0, head * 0.32);
    if open {
        draw_triangle(
            vec2(cx - s, cy - s * 0.5),
            vec2(cx + s, cy - s * 0.5),
            vec2(cx, cy + s * 0.6),
            DIM,
        );
    } else {
        draw_triangle(
            vec2(cx - s * 0.5, cy - s),
            vec2(cx - s * 0.5, cy + s),
            vec2(cx + s * 0.6, cy),
            DIM,
        );
    }
    txt_c(title, x0 + head * 1.3, cy, head, TEXT, true);
    if clicked_in(r) {
        app.header_press = Some((title, mouse_position().into()));
    }
    if let Some((t, p0)) = app.header_press {
        if t == title && is_mouse_button_released(MouseButton::Left) {
            app.header_press = None;
            if hovered(r) && Vec2::from(mouse_position()).distance(p0) < u * 0.6 {
                if open {
                    app.folded.push(title);
                } else {
                    app.folded.retain(|x| *x != title);
                }
            }
        }
    }
    *y += r.h + u * 0.2;
    open
}

/// The dials as small bars (0 to 1), for the summary card.
fn dial_bars(d: &evobrain_core::config::Dials, r: Rect, u: f32) {
    use evobrain_core::config::Dial;
    let order = [
        (Dial::Shape, "shape"),
        (Dial::Photo, "photo"),
        (Dial::Alike, "likeness"),
        (Dial::Motion, "motion"),
        (Dial::Bites, "bites"),
        (Dial::Camo, "camo"),
    ];
    let front = d.frontier();
    let cw = r.w / order.len() as f32;
    let ls = u * 0.5;
    for (i, (dial, name)) in order.iter().enumerate() {
        let x = r.x + i as f32 * cw;
        let bw = cw - u * 0.5;
        let v = d.get(*dial);
        let col = if Some(*dial) == front { ACCENT } else { GREEN };
        let track = Rect::new(x, r.y, bw, u * 0.45);
        rrect(track, track.h / 2.0, RAISED);
        if v > 0.0 {
            rrect(
                Rect::new(x, r.y, (bw * v).max(track.h), track.h),
                track.h / 2.0,
                col,
            );
        }
        let label = format!("{name} {:.2}", v);
        txt_c(
            &fit(&label, ls, Some(*dial) == front, bw),
            x,
            r.y + u * 1.2,
            ls,
            if Some(*dial) == front { TEXT } else { DIM },
            Some(*dial) == front,
        );
    }
}

/// Number rows (name, hint, − value +); fields from 0 to 1 also get a bar
/// you can tap to set the value.
#[allow(clippy::too_many_arguments)]
fn field_rows(
    app: &mut App,
    r: Rect,
    fields: &[Field],
    x0: f32,
    w: f32,
    y: &mut f32,
    idx: &mut usize,
    taken: &mut bool,
    u: f32,
) {
    let gap = u * 0.5;
    let pad = u * 0.7;
    let name_s = u * 0.7;
    let hint_s = u * 0.55;
    let row_h = u * 3.0;
    let sb = u * 2.1;
    let vw = u * 3.8;
    let now = get_time();
    for f in fields {
        let unit = f.min == 0.0 && f.max == 1.0;
        let h = if unit { row_h + u * 0.9 } else { row_h };
        let card = Rect::new(x0, *y, w, h);
        if card.y + card.h >= r.y && card.y <= r.y + r.h {
            rrect(card, u * 0.4, CARD);
            let v = (f.get)(&app.next);
            let plus = Rect::new(
                card.x + card.w - pad * 0.6 - sb,
                card.y + (row_h - sb) / 2.0,
                sb,
                sb,
            );
            let val = Rect::new(plus.x - vw, card.y, vw, row_h);
            let minus = Rect::new(val.x - sb, plus.y, sb, sb);
            let text_w_max = minus.x - card.x - pad * 1.5;
            txt_c(
                &fit(f.name, name_s, true, text_w_max),
                card.x + pad,
                card.y + row_h * 0.36,
                name_s,
                TEXT,
                true,
            );
            // New-world-only values that differ from the running world.
            let pending = !f.live && (f.get)(&app.world.cfg) != v;
            let hint = if pending {
                "On the next new world"
            } else {
                f.hint
            };
            txt_c(
                &fit(hint, hint_s, false, text_w_max),
                card.x + pad,
                card.y + row_h * 0.7,
                hint_s,
                if pending { AMBER } else { DIM },
                false,
            );
            let vs = fmt_field(f, v);
            let vt = text_w(&vs, name_s, true);
            txt_c(
                &vs,
                val.x + (val.w - vt) / 2.0,
                val.y + val.h / 2.0,
                name_s,
                if pending { AMBER } else { TEXT },
                true,
            );
            for (b, dir, label) in [(minus, -1.0, "−"), (plus, 1.0, "+")] {
                if press_button(b, label, name_s * 1.2, false, taken) {
                    nudge(app, f, dir);
                    app.hold = Some((*idx, dir, now + 0.45));
                } else if let Some((hi, hd, t)) = app.hold {
                    if hi == *idx && hd == dir && hovered(b) && now >= t {
                        nudge(app, f, dir);
                        app.hold = Some((*idx, dir, now + 0.07));
                    }
                }
            }
            if unit {
                // The bar: tap anywhere on it to set the value.
                let track = Rect::new(card.x + pad, card.y + row_h, card.w - pad * 2.0, u * 0.45);
                rrect(track, track.h / 2.0, RAISED);
                if v > 0.0 {
                    rrect(
                        Rect::new(track.x, track.y, (track.w * v).max(track.h), track.h),
                        track.h / 2.0,
                        ACCENT,
                    );
                }
                let hit = Rect::new(track.x, track.y - u * 0.5, track.w, track.h + u * 1.0);
                if clicked_in(hit) {
                    *taken = true;
                    let t = ((mouse_position().0 - track.x) / track.w).clamp(0.0, 1.0);
                    let target = (t / f.step).round() * f.step;
                    let cur = (f.get)(&app.next);
                    // Reuse nudge (it snaps and applies live): set by steps.
                    let steps = ((target - cur) / f.step).round() as i32;
                    for _ in 0..steps.abs() {
                        nudge(app, f, steps.signum() as f32);
                    }
                }
            }
        }
        *y += h + gap * 0.6;
        *idx += 1;
    }
}

fn draw_settings(app: &mut App, r: Rect, u: f32) {
    let groups = settings_fields();
    let group = |t: &str| -> Vec<Field> {
        groups
            .iter()
            .find(|(n, _)| *n == t)
            .map(|(_, f)| f.clone())
            .unwrap_or_default()
    };
    let gap = u * 0.5;
    let pad = u * 0.7;
    let x0 = r.x + gap;
    let w = r.w - gap * 2.0 - u * 0.4;
    let mut taken = false;

    // Hold +/- to repeat.
    if !is_mouse_button_down(MouseButton::Left) {
        app.hold = None;
    }
    if app.header_press.is_some()
        && !is_mouse_button_down(MouseButton::Left)
        && !is_mouse_button_released(MouseButton::Left)
    {
        app.header_press = None;
    }

    let dpi = screen_dpi_scale();
    let gl = unsafe { get_internal_gl() };
    gl.quad_gl.scissor(Some((
        (r.x * dpi) as i32,
        (r.y * dpi) as i32,
        (r.w * dpi) as i32,
        (r.h * dpi) as i32,
    )));

    let mut y = r.y + gap - app.scroll;
    let name_s = u * 0.7;
    let hint_s = u * 0.55;
    let mut idx = 0usize;

    // --- This world: what it is set to, and what auto is doing ---
    {
        let cfg = &app.world.cfg;
        let card_h = if cfg.dials.is_some() {
            u * 6.6
        } else {
            u * 3.6
        };
        let card = Rect::new(x0, y, w, card_h);
        rrect(card, u * 0.4, CARD);
        let title = match cfg.dials {
            Some(d) => format!("This world · {}", d.describe()),
            None => {
                let (n, desc) = level_info(cfg.level);
                format!("This world · old level {} · {n}: {desc}", cfg.level)
            }
        };
        txt_c(
            &fit(&title, name_s, true, w - pad * 2.0),
            x0 + pad,
            y + u * 1.0,
            name_s,
            TEXT,
            true,
        );
        let mut ly = y + u * 2.1;
        if let Some(d) = cfg.dials {
            dial_bars(&d, Rect::new(x0 + pad, ly, w - pad * 2.0, u * 1.6), u);
            ly += u * 2.3;
        }
        let auto = if cfg.auto_level {
            format!("Auto level: {}", app.world.auto.describe(cfg))
        } else {
            "Auto level off: dials change only by hand".into()
        };
        txt_c(
            &fit(&auto, hint_s, false, w - pad * 2.0),
            x0 + pad,
            ly + u * 0.4,
            hint_s,
            DIM,
            false,
        );
        y += card_h + gap * 1.4;
    }

    // --- Auto ---
    if section(app, "Auto", x0, &mut y, w, u) {
        let on = app.world.cfg.auto_level;
        if toggle_card(
            Rect::new(x0, y, w, u * 3.0),
            "Auto level",
            "Raises the next dial once the population settles; back if it collapses",
            on,
            u,
            &mut taken,
        ) {
            app.world.cfg.auto_level = !on;
            app.next.auto_level = !on;
            app.save_settings();
            app.toast(if on {
                "Auto level off: dials change only by hand"
            } else {
                "Auto level on: it raises the next dial once the population settles"
            });
        }
        y += u * 3.0 + gap * 0.6;
        let on = app.world.cfg.auto_boost;
        let boost_hint = format!(
            "Stuck below ×{:.1}: brains cheaper, more food · {} of {MAX_BOOSTS} used",
            app.world.cfg.auto_min_selectivity,
            if app.world.cfg.dials.is_some() {
                app.world.cfg.boosts
            } else {
                app.world.auto.boosts_here
            }
        );
        if toggle_card(
            Rect::new(x0, y, w, u * 3.0),
            "Auto boost",
            &boost_hint,
            on,
            u,
            &mut taken,
        ) {
            app.world.cfg.auto_boost = !on;
            app.next.auto_boost = !on;
            app.save_settings();
            app.toast(if on {
                "Auto boost off"
            } else {
                "Auto boost on: helps brains when they are stuck"
            });
        }
        y += u * 3.0 + gap * 0.6;
        // Values set by hand that dial moves keep.
        if app.world.cfg.dials.is_some()
            && (!app.world.cfg.pins.is_empty() || app.world.cfg.boosts > 0)
        {
            let mut line = app.world.cfg.describe_pins();
            if app.world.cfg.boosts > 0 {
                if !line.is_empty() {
                    line.push_str(" · ");
                }
                line.push_str(&format!("{} boost(s)", app.world.cfg.boosts));
            }
            if action_card(
                Rect::new(x0, y, w, u * 3.0),
                "Kept across dial moves",
                &line,
                "Clear",
                u,
                &mut taken,
            ) {
                app.world.cfg.clear_pins();
                app.next.pins.clear();
                app.next.boosts = 0;
                app.next.apply_dials();
                app.world.dials_changed();
                app.save_settings();
                app.toast("Hand-set values and boosts cleared: the dials decide again");
            }
            y += u * 3.0 + gap * 0.6;
        }
        let f = group("Auto level and boost");
        field_rows(app, r, &f, x0, w, &mut y, &mut idx, &mut taken, u);
        y += gap;
    } else {
        idx += group("Auto level and boost").len();
    }

    // --- Dials (live: the agents stay) ---
    if section(app, "Dials", x0, &mut y, w, u) {
        txt_c(
            &fit(
                "Applied live: the agents stay and have to cope",
                hint_s,
                false,
                w,
            ),
            x0,
            y + hint_s * 0.4,
            hint_s,
            FAINT,
            false,
        );
        y += hint_s * 1.4;
        let f = group("Dials");
        field_rows(app, r, &f, x0, w, &mut y, &mut idx, &mut taken, u);
        y += gap;
    } else {
        idx += group("Dials").len();
    }

    // --- New world ---
    if section(app, "New world", x0, &mut y, w, u) {
        if action_card(
            Rect::new(x0, y, w, u * 3.0),
            "Camera path",
            "Eye 24×5, shape 1, photo 1, likeness 0, auto on: the recipe that reached cat vs cup",
            "Use",
            u,
            &mut taken,
        ) {
            camera_path(&mut app.next);
            app.save_settings();
            app.toast("Camera path set for the next world: tap Start a new world");
        }
        y += u * 3.0 + gap * 0.6;
        let f = group("World");
        field_rows(app, r, &f, x0, w, &mut y, &mut idx, &mut taken, u);
        let bh = u * 2.1;
        let half = (w - gap) / 2.0;
        let b1 = Rect::new(x0, y, half, bh);
        let b2 = Rect::new(x0 + half + gap, y, half, bh);
        if press_button(b1, "Start a new world", name_s * 0.9, true, &mut taken) {
            start_new_world(app);
        }
        if press_button(b2, "Reset to defaults", name_s * 0.9, false, &mut taken) {
            // Defaults of the same dials (or old level), keeping the eye.
            let (px, rows) = (app.next.retina_pixels, app.next.retina_rows);
            app.next = match app.world.cfg.dials {
                Some(d) => Config::with_dials(d),
                None => Config::at_level(app.world.cfg.level),
            };
            app.next.retina_pixels = px;
            app.next.retina_rows = rows;
            for (_, fields) in &groups {
                for f in fields.iter().filter(|f| f.live) {
                    (f.set)(&mut app.world.cfg, (f.get)(&app.next));
                }
            }
            app.world.cfg.pins.clear();
            app.world.cfg.boosts = 0;
            app.world.cfg.max_population = app.next.max_population;
            app.world.cfg.min_population = app.next.min_population;
            app.world.cfg.auto_level = app.next.auto_level;
            app.world.cfg.auto_boost = app.next.auto_boost;
            app.world.dials_changed();
            app.save_settings();
            app.toast("Settings back to defaults");
        }
        y += bh + gap * 2.0;
    } else {
        idx += group("World").len();
    }

    // --- The rest, folded by default ---
    for title in ["Food", "Population", "Bodies", "Costs per tick"] {
        if section(app, title, x0, &mut y, w, u) {
            let f = group(title);
            field_rows(app, r, &f, x0, w, &mut y, &mut idx, &mut taken, u);
            y += gap;
        } else {
            idx += group(title).len();
        }
    }

    // --- Share ---
    if section(app, "Share with Claude", x0, &mut y, w, u) {
        txt_c(
            &fit(SHARE_HINT, hint_s, false, w),
            x0,
            y + hint_s * 0.5,
            hint_s,
            DIM,
            false,
        );
        y += hint_s * 1.4;
        let sbh = u * 2.1;
        if press_button(
            Rect::new(x0, y, w, sbh),
            "Share this experiment",
            name_s * 0.9,
            true,
            &mut taken,
        ) {
            share_experiment(app);
        }
        y += sbh + gap * 2.0;
    }

    // --- Old numbered levels ---
    if section(app, "Old numbered levels", x0, &mut y, w, u) {
        txt_c(
            &fit(
                "The presets the dials replace; picking one turns the dials off",
                hint_s,
                false,
                w,
            ),
            x0,
            y + hint_s * 0.4,
            hint_s,
            DIM,
            false,
        );
        y += hint_s * 1.6;
        if let Some((_, p0)) = app.level_press {
            let moved = Vec2::from(mouse_position()).distance(p0) > u * 0.6;
            if moved
                || !(is_mouse_button_down(MouseButton::Left)
                    || is_mouse_button_released(MouseButton::Left))
            {
                app.level_press = None;
            }
        }
        let cur = if app.world.cfg.dials.is_some() {
            0
        } else {
            app.world.cfg.level
        };
        let cols = if w > u * 30.0 { 2 } else { 1 };
        let cw = (w - gap * (cols as f32 - 1.0)) / cols as f32;
        let lh = u * 2.8;
        for &(title, from, to) in LEVEL_GROUPS.iter() {
            txt_c(title, x0, y + name_s * 0.6, name_s, DIM, true);
            y += name_s * 1.5;
            let count = (to - from + 1) as usize;
            for i in 0..count {
                let n = from + i as u8;
                let rows = count.div_ceil(cols);
                let (cx, cy) = (i / rows, i % rows);
                let br = Rect::new(
                    x0 + cx as f32 * (cw + gap),
                    y + cy as f32 * (lh + gap * 0.6),
                    cw,
                    lh,
                );
                level_row(br, n, n == cur, u);
                if clicked_in(br) {
                    app.level_press = Some((n, mouse_position().into()));
                }
                if app.level_press.is_some_and(|(p, _)| p == n)
                    && is_mouse_button_released(MouseButton::Left)
                {
                    app.level_press = None;
                    if hovered(br) && n != cur {
                        set_level(app, n);
                    }
                }
            }
            y += count.div_ceil(cols) as f32 * (lh + gap * 0.6) + gap;
        }
    }
    y += gap * 2.0;

    let gl = unsafe { get_internal_gl() };
    gl.quad_gl.scissor(None);

    // Scroll with the wheel or by dragging (not when a button took the press).
    let content = y + app.scroll - r.y;
    let max_scroll = (content - r.h).max(0.0);
    if hovered(r) {
        app.scroll -= mouse_wheel().1 * u * 2.0;
        if is_mouse_button_pressed(MouseButton::Left) && !taken {
            app.drag_y = Some(mouse_position().1);
        }
    }
    if let Some(y0) = app.drag_y {
        if is_mouse_button_down(MouseButton::Left) {
            let my = mouse_position().1;
            app.scroll -= my - y0;
            app.drag_y = Some(my);
        } else {
            app.drag_y = None;
        }
    }
    app.scroll = app.scroll.clamp(0.0, max_scroll);
    if max_scroll > 0.0 {
        let track = r.h - 2.0 * gap;
        let th = track * r.h / content;
        let ty = r.y + gap + (track - th) * app.scroll / max_scroll;
        rrect(
            Rect::new(r.x + r.w - u * 0.3, ty, u * 0.15, th),
            u * 0.075,
            alpha(TEXT, 0.25),
        );
    }
}

// ---------- main ----------

/// Ticks of brain per camera frame.
const CAM_TICKS: u32 = 4;

/// Camera tab: a brain from the world watches the webcam through its
/// camera eye (`evobrain_core::camera`): the frame with its gaze on it, its
/// retina, which pixels its sensors fire on, and Good / Bad buttons that
/// give it dopamine.
fn draw_camera(app: &mut App, r: Rect, u: f32) {
    let size = u * 0.72;
    let small = u * 0.6;
    let pad = u * 0.6;
    let x0 = r.x + pad;
    let w = r.w - 2.0 * pad;
    let mut y = r.y + u * 1.0;

    let Some(cam) = &app.cam.webcam else {
        let lines = [
            "A brain from this world watches your camera,",
            "with the eye and body it evolved: turning pans its",
            "gaze, driving zooms in. Nothing is recorded.",
        ];
        for l in lines {
            txt_c(&fit(l, size, false, w), x0, y, size, TEXT, false);
            y += u * 1.0;
        }
        y += u * 0.4;
        let b = Rect::new(x0, y, (u * 9.0).min(w), u * 1.8);
        if button(b, "Start camera", size, false) {
            app.cam.webcam = Some(webcam::Webcam::start());
        }
        return;
    };
    let state = cam.state();
    let cam_fps = cam.fps();
    let newer = cam.latest_after(app.cam.frame.as_ref().map_or(0, |f| f.seq));

    // Header: state and Stop.
    let stop = Rect::new(x0 + w - u * 5.0, r.y + u * 0.3, u * 5.0, u * 1.5);
    let status = match &state {
        webcam::CamState::Starting => "Starting the camera…".to_string(),
        webcam::CamState::Running => format!("Camera {cam_fps:.0} frames/s"),
        webcam::CamState::Failed(e) => format!("Camera: {e}"),
        webcam::CamState::Unsupported => "The camera works on Android, macOS and Windows".into(),
    };
    txt_c(
        &fit(&status, small, false, w - u * 5.5),
        x0,
        r.y + u * 1.05,
        small,
        DIM,
        false,
    );
    if button(stop, "Stop", small, false) {
        app.cam = CamView::default();
        return;
    }
    y = r.y + u * 2.3;

    // The watching brain: the selected agent, else the best eater.
    let want = app.selected_agent().map(|a| a.id).or_else(|| {
        app.world
            .agents
            .iter()
            .max_by_key(|a| (a.ate_good as i64 - a.ate_bad as i64, a.id))
            .map(|a| a.id)
    });
    if app.cam.watcher.is_none() || (app.selected.is_some() && want != app.cam.agent) {
        if let Some(a) = want.and_then(|id| app.world.agents.iter().find(|a| a.id == id)) {
            let mut wt = Watcher::new(a, &app.world.cfg);
            // The phone's calibration belongs to the phone, not the brain.
            if let Some(old) = app.cam.watcher.take() {
                wt.ego = old.ego;
                wt.undo_turn = old.undo_turn;
            }
            app.cam.watcher = Some(wt);
            app.cam.agent = Some(a.id);
        }
    }

    // Gyroscope readings, for undoing the phone's own turn.
    let gyro = cam.take_gyro();
    if let Some(wt) = app.cam.watcher.as_mut() {
        for (t, w) in gyro {
            wt.ego.gyro(t, w);
        }
    }

    // A new frame: show it and let the brain look at it.
    if let Some(f) = newer {
        let tex_ok = app
            .cam
            .texture
            .as_ref()
            .is_some_and(|t| t.width() as usize == f.width && t.height() as usize == f.height);
        if tex_ok {
            app.cam.texture.as_ref().unwrap().update_from_bytes(
                f.width as u32,
                f.height as u32,
                &f.rgba,
            );
        } else {
            let t = Texture2D::from_rgba8(f.width as u16, f.height as u16, &f.rgba);
            t.set_filter(FilterMode::Linear);
            app.cam.texture = Some(t);
        }
        if let Some(wt) = app.cam.watcher.as_mut() {
            let frame = Frame {
                width: f.width,
                height: f.height,
                luma: &f.luma,
            };
            wt.look_at(&frame, f.t, CAM_TICKS, app.cam.reward);
            app.cam.reward = 0.0;
            let now = get_time();
            let dt = (now - app.cam.last_look).max(1e-3) as f32;
            app.cam.brain_fps = if app.cam.brain_fps == 0.0 {
                1.0 / dt
            } else {
                app.cam.brain_fps * 0.9 + 0.1 / dt
            };
            app.cam.last_look = now;
        }
        app.cam.frame = Some(f);
    }

    let Some(wt) = app.cam.watcher.as_ref() else {
        txt_c("No agent to watch with.", x0, y + u, size, DIM, false);
        return;
    };
    let agent_line = format!(
        "Agent #{} · {} neurons · tap one in the world to switch",
        app.cam.agent.unwrap_or(0),
        wt.brain.len()
    );
    txt_c(
        &fit(&agent_line, small, false, w),
        x0,
        y,
        small,
        TEXT,
        false,
    );
    y += u * 0.9;

    // The frame, with the gaze: the band the eye reads.
    let mut tap: Option<(f32, f32)> = None;
    if let (Some(t), Some(f)) = (&app.cam.texture, &app.cam.frame) {
        let aspect = f.height as f32 / f.width as f32;
        let dw = w.min((r.h * 0.5) / aspect);
        let dh = dw * aspect;
        draw_texture_ex(
            t,
            x0,
            y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(dw, dh)),
                ..Default::default()
            },
        );
        let g = wt.gaze;
        let gx = x0 + (g.x - g.width / 2.0) * dw;
        let gw = g.width * dw;
        let band = (eye_height(g, wt.eye) * dw).max(2.0);
        let by = y + (dh - band) / 2.0;
        draw_rectangle_lines(gx, by, gw, band, 2.0, ACCENT);
        draw_rectangle_lines(gx, y, gw, dh, 1.0, alpha(ACCENT, 0.4));
        // The object the user marked (tap or drag across it).
        if let Some((a, b)) = wt.session.target {
            let (tx, tw) = (x0 + a * dw, ((b - a) * dw).max(2.0));
            draw_rectangle(tx, y, tw, dh, alpha(GREEN, 0.12));
            draw_rectangle_lines(tx, y, tw, dh, 2.0, GREEN);
        }
        // What the mouth bites now, on the band.
        let cols = wt.bite.len();
        for (c, on) in wt.bite.iter().enumerate() {
            if *on {
                let cw = gw / cols as f32;
                draw_rectangle(gx + c as f32 * cw, by + band, cw - 1.0, u * 0.25, PINK);
            }
        }
        // Tap the object (or drag across it): "that one", + dopamine.
        let pic = Rect::new(x0, y, dw, dh);
        let (mx, my) = mouse_position();
        let fx = ((mx - x0) / dw).clamp(0.0, 1.0);
        if is_mouse_button_pressed(MouseButton::Left) && pic.contains(vec2(mx, my)) {
            app.cam.drag = Some(fx);
        }
        if let Some(start) = app.cam.drag {
            draw_rectangle_lines(
                x0 + start.min(fx) * dw,
                y,
                ((fx - start).abs() * dw).max(2.0),
                dh,
                1.5,
                alpha(GREEN, 0.6),
            );
            if is_mouse_button_released(MouseButton::Left) {
                app.cam.drag = None;
                let (a, b) = if (fx - start).abs() < 0.03 {
                    (fx - 0.06, fx + 0.06)
                } else {
                    (start, fx)
                };
                tap = Some((a, b));
            }
        }
        y += dh + u * 0.6;
    } else {
        txt_c(
            "Waiting for the first frame…",
            x0,
            y + u * 0.5,
            size,
            DIM,
            false,
        );
        y += u * 1.6;
    }

    // Retina, and sensor spikes per pixel.
    let retina = wt.retina();
    let px = retina.len().max(1);
    let cw = w / px as f32;
    txt_c("What the eye sees", x0, y, small, DIM, false);
    y += u * 0.5;
    for (i, v) in retina.iter().enumerate() {
        draw_rectangle(
            x0 + i as f32 * cw,
            y,
            cw - 1.0,
            u * 0.9,
            Color::new(*v, *v, *v, 1.0),
        );
    }
    y += u * 1.4;
    txt_c("Sensor spikes per pixel", x0, y, small, DIM, false);
    y += u * 0.5;
    let max = wt.pixel_spikes.iter().copied().max().unwrap_or(0).max(1) as f32;
    let hh = u * 1.2;
    for (i, c) in wt.pixel_spikes.iter().enumerate() {
        let h = hh * (*c as f32 / max);
        draw_rectangle(x0 + i as f32 * cw, y + hh - h, cw - 1.0, h, GREEN);
    }
    y += hh + u * 0.7;

    // Stats.
    let line = format!(
        "brain {:.0} frames/s · {:.0} spikes per frame · zoom {:.0}% · wheels {:.2} / {:.2}",
        app.cam.brain_fps,
        wt.spikes as f32 / wt.frames.max(1) as f32,
        100.0 / wt.gaze.width,
        wt.motors[0],
        wt.motors[1],
    );
    txt_c(&fit(&line, small, false, w), x0, y, small, TEXT, false);
    y += u * 1.0;

    // Motion cells, and the phone's own turn undone before them.
    let eg = &wt.ego;
    let turn = if !eg.has_gyro(webcam::clock_now()) && eg.samples == 0 {
        "no gyroscope".to_string()
    } else if !wt.undo_turn {
        "phone turn: not undone (control)".to_string()
    } else if let Some(c) = eg.calib {
        format!(
            "phone turn undone {:.1}% of width per frame (axis {}, {:.2} widths/rad, delay {:.0} ms, r {:.2})",
            eg.mean_undone * 100.0,
            ["x", "y", "z"][c.axis],
            c.gain.abs(),
            -c.offset * 1000.0,
            c.r.abs(),
        )
    } else {
        let r = eg.candidate().map_or(0.0, |c| c.r.abs());
        format!(
            "phone turn: learning ({:.0}/{:.0} frames, r {:.2}; turn the phone a little)",
            eg.measured.min(evobrain_core::ego::MIN_FRAMES),
            evobrain_core::ego::MIN_FRAMES,
            r
        )
    };
    let line = format!(
        "motion cells firing {:.1}% · picture slide left {:.1}% per frame · {turn}",
        wt.motion_active * 100.0,
        eg.mean_left * 100.0,
    );
    let tb = Rect::new(x0 + w - u * 6.0, y - u * 0.55, u * 6.0, u * 1.3);
    txt_c(
        &fit(&line, small, false, w - u * 6.5),
        x0,
        y,
        small,
        TEXT,
        false,
    );
    let undo_label = if wt.undo_turn {
        "Undo turn: on"
    } else {
        "Undo turn: off"
    };
    let flip = button(tb, undo_label, small, wt.undo_turn);
    y += u * 1.1;
    if flip {
        if let Some(wt) = app.cam.watcher.as_mut() {
            wt.undo_turn = !wt.undo_turn;
        }
    }
    let Some(wt) = app.cam.watcher.as_ref() else {
        return;
    };

    // The teaching session.
    let ss = &wt.session;
    let line = if ss.target.is_none() {
        "Tap the object in the picture (or drag across it) to teach: that one".to_string()
    } else {
        let pct = |v: Option<f32>| v.map_or("–".into(), |x| format!("{:.0}%", x * 100.0));
        format!(
            "{} tap{} · gaze on it {} · {} · mouth outline (IoU) {}",
            ss.taps,
            if ss.taps == 1 { "" } else { "s" },
            pct(ss.on_target_share()),
            match ss.lock_on_taps {
                Some(1) => "locked on after 1 tap".into(),
                Some(n) => format!("locked on after {n} taps"),
                None => "not locked on yet".into(),
            },
            if wt.brain.mouth_neurons.is_empty() {
                "no mouth".to_string()
            } else {
                pct(ss.mean_iou())
            },
        )
    };
    txt_c(&fit(&line, small, false, w), x0, y, small, TEXT, false);
    y += u * 1.0;
    if let (Some((a, b)), Some(wt)) = (tap, app.cam.watcher.as_mut()) {
        app.cam.reward += wt.tap_target(a, b);
    }

    // Dopamine by hand.
    let bw = ((w - 2.0 * pad) / 3.0).min(u * 8.0);
    let good = Rect::new(x0, y, bw, u * 1.7);
    let bad = Rect::new(x0 + bw + pad, y, bw, u * 1.7);
    let keep = Rect::new(x0 + 2.0 * (bw + pad), y, bw, u * 1.7);
    if button(good, "Good (+ dopamine)", small, false) {
        app.cam.reward += 1.0;
        if let Some(wt) = app.cam.watcher.as_mut() {
            wt.rate(true);
        }
    }
    if button(bad, "Bad (− dopamine)", small, false) {
        app.cam.reward -= 1.0;
        if let Some(wt) = app.cam.watcher.as_mut() {
            wt.rate(false);
        }
    }
    // Continued learning: the agent in the world gets the brain as the
    // camera session left it.
    if button(keep, "Keep what it learned", small, false) {
        if let (Some(wt), Some(id)) = (app.cam.watcher.as_ref(), app.cam.agent) {
            if let Some(a) = app.world.agents.iter_mut().find(|a| a.id == id) {
                a.brain = wt.brain.clone();
                app.toast(&format!("Agent #{id} keeps its camera learning"));
            }
        }
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    load_fonts();
    let mut app = App::new();
    #[cfg(not(target_os = "android"))]
    prevent_quit();

    loop {
        app.simulate();
        clear_background(BG);
        let (sw, sh) = (screen_width(), screen_height());
        let u = (sw.min(sh) / 30.0).clamp(14.0, 60.0);

        // --- Top bar: controls ---
        let bar_h = u * 2.3;
        draw_rectangle(0.0, 0.0, sw, bar_h * 1.85, PANEL);
        let level = app.world.cfg.level;
        // What the world is set to, in two or three words (tap: Settings).
        let level_label = match app.world.cfg.dials {
            Some(d) => short_dials(&d),
            None => format!("Old level {level}"),
        };
        let confirming = get_time() < app.confirm_new;
        let labels = [
            "",
            SPEEDS[app.speed].1,
            level_label.as_str(),
            if app.show_world {
                "Hide map"
            } else {
                "Show map"
            },
            "Save",
            if confirming {
                "Sure? Tap again"
            } else {
                "New world"
            },
        ];
        let margin = u * 0.4;
        let mut font = u * 0.72;
        let bh = bar_h * 0.72;
        let natural = |f: f32| -> Vec<f32> {
            labels
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    if i == 0 {
                        bh * 1.3
                    } else {
                        text_w(l, f, true) + f * 2.0
                    }
                })
                .collect()
        };
        let mut widths = natural(font);
        let total = |w: &[f32]| w.iter().sum::<f32>() + margin * (w.len() as f32 + 1.0);
        if total(&widths) > sw {
            font *= (sw - margin * 7.0) / (total(&widths) - margin * 7.0);
            widths = natural(font);
        }
        let by = (bar_h - bh) / 2.0 + u * 0.1;
        let mut x = margin;
        let mut rects = Vec::new();
        for w in &widths {
            rects.push(Rect::new(x, by, *w, bh));
            x += w + margin;
        }
        if play_button(rects[0], app.paused) {
            app.paused = !app.paused;
        }
        if button(rects[1], labels[1], font, false) {
            app.speed = (app.speed + 1) % SPEEDS.len();
        }
        if button(rects[2], labels[2], font, false) {
            // The world's setting: open Settings at the top.
            app.tab = Tab::Settings;
            app.scroll = 0.0;
        }
        if button(rects[3], labels[3], font, false) {
            app.show_world = !app.show_world;
            if !app.show_world && app.tab == Tab::Agent && app.selected.is_none() {
                app.tab = Tab::Overview;
            }
            app.toast(if app.show_world {
                "World view on"
            } else {
                "World hidden: the time goes to simulating"
            });
        }
        if button(rects[4], labels[4], font, false) {
            app.save();
            app.toast("Saved");
        }
        if button(rects[5], labels[5], font, confirming) {
            // Two taps: a new world replaces this one.
            if confirming {
                app.confirm_new = 0.0;
                start_new_world(&mut app);
            } else {
                app.confirm_new = get_time() + 3.0;
            }
        }

        // --- Status line ---
        let w = &app.world;
        let max_gen = w.agents.iter().map(|a| a.generation).max().unwrap_or(0);
        let sy = bar_h + bar_h * 0.38;
        let ss = u * 0.62;
        let mut sx = margin * 1.5;
        for (label, value) in [
            ("tick", compact(w.tick as f32)),
            ("agents", w.agents.len().to_string()),
            ("max gen", max_gen.to_string()),
            ("ticks/s", compact(app.steps_per_sec)),
        ] {
            sx += txt_c(&value, sx, sy, ss, TEXT, true) + ss * 0.35;
            sx += txt_c(label, sx, sy, ss, DIM, false) + ss * 1.4;
        }
        if w.cfg.auto_level {
            let st = match w.auto.status {
                evobrain_core::auto::Status::Trial => "auto: trying a step".to_owned(),
                evobrain_core::auto::Status::TopLevel => "auto: at the top".to_owned(),
                _ => format!("auto: settling {:.0}%", w.auto.progress * 100.0),
            };
            sx += txt_c(&st, sx, sy, ss, DIM, false) + ss * 1.4;
        }
        if !app.show_world {
            let edible = kind_colour(&w.cfg, w.good_kind);
            draw_item(
                sx + ss * 0.4,
                sy,
                ss * 0.4,
                edible,
                kind_core(&w.cfg, w.good_kind),
            );
            txt_c("edible", sx + ss * 1.1, sy, ss, DIM, false);
        }

        // --- Layout: world + panel ---
        let top = bar_h * 1.85;
        let (world_r, panel_r) = if !app.show_world {
            (None, Rect::new(0.0, top, sw, sh - top))
        } else if sw > (sh - top) * 1.25 {
            let ws = (sh - top).min(sw * 0.58);
            (
                Some(Rect::new(0.0, top, ws, sh - top)),
                Rect::new(ws, top, sw - ws, sh - top),
            )
        } else {
            let ws = sw.min((sh - top) * 0.55);
            (
                Some(Rect::new(0.0, top, sw, ws)),
                Rect::new(0.0, top + ws, sw, sh - top - ws),
            )
        };
        match world_r {
            Some(wr) => draw_world(&mut app, wr, u),
            // Nothing to animate: free the Showcase trails.
            None => app.show.clear(),
        }

        // --- Panel with tabs ---
        draw_rectangle(panel_r.x, panel_r.y, panel_r.w, panel_r.h, PANEL);
        let seg = Rect::new(
            panel_r.x + u * 0.4,
            panel_r.y + u * 0.4,
            panel_r.w - u * 0.8,
            u * 1.7,
        );
        rrect(seg, seg.h * 0.3, BG);
        let tw = seg.w / TABS.len() as f32;
        let mut tf = u * 0.68;
        let widest = TABS
            .iter()
            .map(|(_, n)| text_w(n, tf, true))
            .fold(0.0, f32::max);
        if widest > tw - u * 0.4 {
            tf *= (tw - u * 0.4) / widest;
        }
        for (i, (tab, name)) in TABS.iter().enumerate() {
            let tr = Rect::new(seg.x + i as f32 * tw, seg.y, tw, seg.h);
            let active = app.tab == *tab;
            if active {
                rrect(
                    Rect::new(tr.x + 3.0, tr.y + 3.0, tr.w - 6.0, tr.h - 6.0),
                    seg.h * 0.25,
                    RAISED,
                );
            }
            let nw = text_w(name, tf, true);
            txt_c(
                name,
                tr.x + (tr.w - nw) / 2.0,
                tr.y + tr.h / 2.0,
                tf,
                if active { TEXT } else { DIM },
                true,
            );
            if clicked_in(tr) && app.tab != *tab {
                app.tab = *tab;
                app.scroll = 0.0;
            }
        }
        let content = Rect::new(
            panel_r.x,
            seg.y + seg.h + u * 0.2,
            panel_r.w,
            panel_r.y + panel_r.h - (seg.y + seg.h + u * 0.2),
        );
        match app.tab {
            Tab::Agent => draw_agent(&mut app, content, u),
            Tab::Settings => draw_settings(&mut app, content, u),
            Tab::Camera => draw_camera(&mut app, content, u),
            _ => draw_graphs(&mut app, content, u),
        }

        // --- Toast ---
        if let Some((msg, t)) = &app.toast {
            let age = (get_time() - t) as f32;
            if age < 3.0 {
                let fade = (3.0 - age).min(1.0);
                let ts = u * 0.7;
                let tw = text_w(msg, ts, false);
                let r = Rect::new(
                    (sw - tw) / 2.0 - u * 0.8,
                    sh - u * 3.0,
                    tw + u * 1.6,
                    u * 1.7,
                );
                rrect(r, r.h / 2.0, alpha(rgb(0x000000), 0.85 * fade));
                txt_c(
                    msg,
                    r.x + u * 0.8,
                    r.y + r.h / 2.0,
                    ts,
                    alpha(TEXT, fade),
                    false,
                );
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
