//! The camera eye: a brain from the arena looking at real images.
//!
//! A brain keeps its body: its eye reads a crop of the frame (the *gaze*)
//! as one horizontal band, split into its retina pixels, exactly as many as
//! in the arena. Turning pans the gaze left or right; driving forward faster
//! than a quarter of full speed (about how fast agents cruise) zooms in,
//! slower zooms out. The gaze starts on the middle half of the frame. Body senses are neutral
//! (half hungry, no taste). Dopamine only comes from outside (`reward`), for
//! example from the user tapping the screen.
//!
//! Light adaptation (on by default): each pixel is shown relative to the
//! mean of the band, around the arena's ground grey (0.5), as a retina
//! adapts to the light. A dark room and a bright one then look alike.

use crate::brain::Brain;
use crate::config::Config;
use crate::genome::{input_pixel, motion_input, Eye, Genome, CHANNELS, N_BODY};
use crate::rng::Rng;
use crate::world::Agent;
use serde::{Deserialize, Serialize};

/// A greyscale image, row by row, one byte per pixel (0 = black).
pub struct Frame<'a> {
    pub width: usize,
    pub height: usize,
    pub luma: &'a [u8],
}

/// Where the eye looks: the crop's centre and width, both as shares of the
/// frame's width. The band is centred vertically.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Gaze {
    pub x: f32,
    pub width: f32,
}

/// Narrowest crop (most zoomed in), as a share of the frame's width.
pub const MIN_WIDTH: f32 = 0.1;
/// Height of the band a 1D eye reads, as a share of the crop's width. With
/// rows, each row is a square pixel tall instead.
pub const BAND: f32 = 0.15;

/// Height of what the eye reads (all rows), as a share of the frame width.
pub fn eye_height(gaze: Gaze, eye: Eye) -> f32 {
    if eye.rows == 1 {
        BAND * gaze.width
    } else {
        gaze.width / eye.cols as f32 * eye.rows as f32
    }
}
/// How fast driving zooms (per tick, at full speed).
pub const ZOOM_RATE: f32 = 0.02;
/// Drive (mean wheel activity, 0..1) at which the zoom holds still.
pub const ZOOM_NEUTRAL: f32 = 0.25;
/// At most this many samples per retina pixel, each way.
const SAMPLES: usize = 12;

impl Default for Gaze {
    fn default() -> Self {
        Gaze { x: 0.5, width: 0.5 }
    }
}

impl Gaze {
    /// Move the gaze with the wheels, as the body would move in the arena:
    /// turning by the eye's whole field of view pans one crop width.
    pub fn steer(&mut self, left: f32, right: f32, cfg: &Config) {
        let turn = cfg.turn_rate * (right - left);
        // Right wheel faster = turning left = looking further left.
        self.x -= turn / (2.0 * cfg.eye_half_fov) * self.width;
        let speed = 0.5 * (left + right);
        self.width =
            (self.width * (-ZOOM_RATE * (speed - ZOOM_NEUTRAL)).exp()).clamp(MIN_WIDTH, 1.0);
        self.x = self.x.clamp(self.width / 2.0, 1.0 - self.width / 2.0);
    }
}

/// Fill `out` (all retina pixels × 3 channels, slots as in `genome::Eye`)
/// with what the eye sees of the frame through `gaze`: the mean grey of
/// each pixel's patch, in [0,1], on all three channels (greyscale). Rows
/// are stacked around the frame's middle line.
pub fn camera_retina(frame: &Frame, gaze: Gaze, eye: Eye, adapt: bool, out: &mut [f32]) {
    let px = eye.cols;
    if out.len() < eye.pixels() * CHANNELS.len() || frame.width == 0 || frame.height == 0 {
        return;
    }
    let (fw, fh) = (frame.width as f32, frame.height as f32);
    let x0 = (gaze.x - gaze.width / 2.0) * fw;
    let col_w = gaze.width * fw / px as f32;
    let row_h = (eye_height(gaze, eye) * fw / eye.rows as f32).max(1.0);
    let top = fh / 2.0 - row_h * eye.rows as f32 / 2.0;
    let mut values = vec![0.0f32; eye.pixels()];
    let nx = (col_w.ceil() as usize).clamp(1, SAMPLES);
    let ny = (row_h.ceil() as usize).clamp(1, SAMPLES);
    for row in 0..eye.rows {
        let y0 = top + row as f32 * row_h;
        for p in 0..px {
            let mut sum = 0u32;
            for i in 0..nx {
                let x = x0 + col_w * (p as f32 + (i as f32 + 0.5) / nx as f32);
                let xi = (x.max(0.0) as usize).min(frame.width - 1);
                for j in 0..ny {
                    let y = y0 + row_h * (j as f32 + 0.5) / ny as f32;
                    let yi = (y.max(0.0) as usize).min(frame.height - 1);
                    sum += frame.luma[yi * frame.width + xi] as u32;
                }
            }
            values[eye.slot(p, row)] = sum as f32 / (nx * ny) as f32 / 255.0;
        }
    }
    if adapt {
        let mean = values.iter().sum::<f32>() / values.len() as f32;
        for v in values.iter_mut() {
            *v = (0.5 + (*v - mean)).clamp(0.0, 1.0);
        }
    }
    for (p, v) in values.iter().enumerate() {
        out[p * 3..p * 3 + 3].fill(*v);
    }
}

/// One brain watching frames: a copy of an agent, its gaze, and stats.
pub struct Watcher {
    pub genome: Genome,
    pub brain: Brain,
    pub rng: Rng,
    pub cfg: Config,
    pub gaze: Gaze,
    /// Light adaptation (see module docs).
    pub adapt: bool,
    /// World values of the last tick: body senses, then the retina.
    pub inputs: Vec<f32>,
    pub motors: [f32; 2],
    // Stats.
    pub frames: u64,
    pub ticks: u64,
    pub spikes: u64,
    /// Spikes of the sensor neurons reading each column of the retina.
    pub pixel_spikes: Vec<u64>,
    pub eye: Eye,
    /// Live teaching (see [`Session`]).
    pub session: Session,
    /// Eye columns the mouth bites now (empty without a mouth).
    pub bite: Vec<bool>,
    /// Motion cells (see `motion`), and the gaze they saw last tick.
    pub motion: crate::motion::MotionEye,
    pub last_gaze: Gaze,
    /// The phone's own turn (gyroscope), undone before the motion cells
    /// (see `ego`), when frames come with a time (`look_at`).
    pub ego: crate::ego::EgoUndo,
    /// Undo the phone's turn (off: a control, to see the difference).
    pub undo_turn: bool,
    /// Smoothed share of the motion cells firing, per tick.
    pub motion_active: f32,
    /// The last frame (width, height, grey), for the motion cells.
    prev_frame: Option<(usize, usize, Vec<u8>)>,
}

/// A live teaching session: the user taps the object in the picture (a
/// stretch of the frame's width, the *target*) and rewards the brain; we
/// measure whether the gaze locks on it and how well the mouth outlines it.
#[derive(Clone, Debug, Default)]
pub struct Session {
    /// The object: from–to, as shares of the frame's width.
    pub target: Option<(f32, f32)>,
    pub taps: u32,
    pub good: u32,
    pub bad: u32,
    /// Ticks with a target set, and with the gaze's centre on it.
    pub target_ticks: u64,
    pub on_target_ticks: u64,
    /// Current run of ticks on target, and the taps it took to first hold
    /// the target for [`LOCK_TICKS`].
    pub run: u64,
    pub lock_on_taps: Option<u32>,
    /// Bites (mouth busy) while a target is in view, and their IoU with the
    /// target's columns.
    pub bites: u64,
    pub iou_sum: f64,
}

/// Holding the gaze on the target this long (brain ticks, about 3 s at 30
/// frames/s and 4 ticks per frame) counts as a lock-on.
pub const LOCK_TICKS: u64 = 360;

impl Session {
    pub fn on_target_share(&self) -> Option<f32> {
        (self.target_ticks > 0).then(|| self.on_target_ticks as f32 / self.target_ticks as f32)
    }
    pub fn mean_iou(&self) -> Option<f32> {
        (self.bites > 0).then(|| (self.iou_sum / self.bites as f64) as f32)
    }
}

/// What one frame did.
#[derive(Clone, Debug)]
pub struct Look {
    pub spikes: u32,
    pub motors: [f32; 2],
    pub gaze: Gaze,
}

impl Watcher {
    /// Copy an agent (its genome, brain as it is now, and random stream).
    pub fn new(agent: &Agent, cfg: &Config) -> Watcher {
        let eye = cfg.eye();
        let px = eye.cols;
        let mut inputs = vec![0.0; crate::genome::N_SENSES];
        inputs[0] = 0.5; // half hungry, no taste
        Watcher {
            genome: agent.genome.clone(),
            brain: agent.brain.clone(),
            rng: agent.rng.clone(),
            cfg: cfg.clone(),
            gaze: Gaze::default(),
            adapt: true,
            inputs,
            motors: [0.0; 2],
            frames: 0,
            ticks: 0,
            spikes: 0,
            pixel_spikes: vec![0; px],
            eye,
            session: Session::default(),
            bite: Vec::new(),
            motion: Default::default(),
            last_gaze: Gaze::default(),
            ego: crate::ego::EgoUndo::new(),
            undo_turn: true,
            motion_active: 0.0,
            prev_frame: None,
        }
    }

    /// The user marks the object (`from`–`to`, shares of the frame's
    /// width) and says "that one": a tap, and dopamine on the next frame
    /// (returned, to add to the reward).
    pub fn tap_target(&mut self, from: f32, to: f32) -> f32 {
        let (a, b) = (from.min(to).clamp(0.0, 1.0), from.max(to).clamp(0.0, 1.0));
        self.session.target = Some((a, b));
        self.session.taps += 1;
        self.session.good += 1;
        self.session.run = 0;
        1.0
    }

    /// Good / Bad buttons (counted; the caller adds the dopamine).
    pub fn rate(&mut self, good: bool) {
        if good {
            self.session.good += 1;
        } else {
            self.session.bad += 1;
        }
    }

    /// Which eye columns fall on the target now (empty without one).
    pub fn target_cols(&self) -> Vec<bool> {
        let Some((a, b)) = self.session.target else {
            return Vec::new();
        };
        let x0 = self.gaze.x - self.gaze.width / 2.0;
        (0..self.eye.cols)
            .map(|c| {
                let x = x0 + self.gaze.width * (c as f32 + 0.5) / self.eye.cols as f32;
                x >= a && x <= b
            })
            .collect()
    }

    /// Session bookkeeping after one tick.
    fn measure(&mut self) {
        let Some((a, b)) = self.session.target else {
            return;
        };
        let s = &mut self.session;
        s.target_ticks += 1;
        if self.gaze.x >= a && self.gaze.x <= b {
            s.on_target_ticks += 1;
            s.run += 1;
            if s.run >= LOCK_TICKS && s.lock_on_taps.is_none() {
                s.lock_on_taps = Some(s.taps);
            }
        } else {
            s.run = 0;
        }
        if self.bite.iter().any(|x| *x) {
            let t = self.target_cols();
            if t.iter().any(|x| *x) {
                let inter = self.bite.iter().zip(&t).filter(|(p, q)| **p && **q).count();
                let union = self.bite.iter().zip(&t).filter(|(p, q)| **p || **q).count();
                self.session.bites += 1;
                self.session.iou_sum += inter as f64 / union.max(1) as f64;
            }
        }
    }

    /// Look at one frame for `ticks` brain ticks (the gaze moves between
    /// them). `reward` goes to dopamine on the first tick.
    pub fn look(&mut self, frame: &Frame, ticks: u32, reward: f32) -> Look {
        self.look_slid(frame, ticks, reward, 0.0)
    }

    /// Like `look`, for a frame shot at time `t` (seconds, on the
    /// gyroscope's clock as best known): the phone's own turn since the
    /// last frame, as the gyroscope reports it (fed with `ego.gyro`), is
    /// undone before the motion cells, once calibrated.
    pub fn look_at(&mut self, frame: &Frame, t: f64, ticks: u32, reward: f32) -> Look {
        let slid = self.ego.frame(t, frame);
        let slid = if self.undo_turn { slid } else { 0.0 };
        self.look_slid(frame, ticks, reward, slid)
    }

    /// `slid`: how far the scene slid in the picture since the last frame
    /// by the camera's own turn (share of the width, positive = right),
    /// undone on the first tick.
    fn look_slid(&mut self, frame: &Frame, ticks: u32, reward: f32, slid: f32) -> Look {
        let mut spikes = 0;
        for t in 0..ticks.max(1) {
            camera_retina(
                frame,
                self.gaze,
                self.eye,
                self.adapt,
                &mut self.inputs[N_BODY..N_BODY + self.eye.pixels() * 3],
            );
            // Motion cells: undo the gaze's own pan and zoom (an efference
            // copy), so only what changed in the frame fires.
            let cols = self.eye.cols;
            let now: Vec<f32> = (0..cols).map(|p| self.inputs[N_BODY + p * 3]).collect();
            // What each column would see if nothing moved by itself: the
            // last frame, seen again through this gaze, shifted back by the
            // phone's own turn (the gaze's pan and zoom are undone exactly
            // that way too: an efference copy). Between ticks on the same
            // frame nothing moved at all.
            let g = self.gaze;
            let expected: Vec<f32> = if t > 0 {
                now.clone()
            } else if let Some((pw, ph, pl)) = self
                .prev_frame
                .as_ref()
                .filter(|(pw, ph, _)| *pw == frame.width && *ph == frame.height)
            {
                let mut buf = vec![0.0; self.eye.pixels() * 3];
                let back = Gaze {
                    x: g.x - slid,
                    width: g.width,
                };
                let old = Frame {
                    width: *pw,
                    height: *ph,
                    luma: pl,
                };
                camera_retina(&old, back, self.eye, self.adapt, &mut buf);
                (0..cols)
                    .map(|p| {
                        let fx = back.x - g.width / 2.0 + g.width * (p as f32 + 0.5) / cols as f32;
                        if (0.0..=1.0).contains(&fx) {
                            buf[p * 3]
                        } else {
                            f32::NAN
                        }
                    })
                    .collect()
            } else {
                vec![f32::NAN; cols]
            };
            self.motion.compare(&now, &expected, &mut self.inputs);
            let firing = (0..cols)
                .flat_map(|p| [motion_input(p, 0), motion_input(p, 1)])
                .filter(|&i| self.inputs.get(i).is_some_and(|v| *v > 0.0))
                .count();
            let share = firing as f32 / (2 * cols).max(1) as f32;
            self.motion_active = self.motion_active * 0.98 + 0.02 * share;
            self.last_gaze = self.gaze;
            let m = self.brain.step(
                &self.genome,
                &self.inputs,
                if t == 0 { reward } else { 0.0 },
                self.cfg.dopamine_decay,
                self.cfg.structural_period,
                &mut self.rng,
            );
            self.motors = [m[0], m[1]];
            if !self.brain.mouth_neurons.is_empty() {
                let mut mouth = Vec::new();
                self.brain.mouth(self.eye.cols, &mut mouth);
                self.bite = mouth.iter().map(|m| *m > self.cfg.bite_threshold).collect();
            }
            self.measure();
            self.gaze.steer(m[0], m[1], &self.cfg);
            spikes += self.brain.spikes_last_tick;
            for &(n, input) in &self.brain.sensor_neurons {
                if self.brain.spiked[n as usize] {
                    if let Some((p, _)) = input_pixel(input as usize) {
                        if let Some(c) = self.pixel_spikes.get_mut(self.eye.place(p).0) {
                            *c += 1;
                        }
                    }
                }
            }
            self.ticks += 1;
        }
        self.frames += 1;
        self.spikes += spikes as u64;
        let mut keep = self
            .prev_frame
            .take()
            .map(|(_, _, v)| v)
            .unwrap_or_default();
        keep.clear();
        keep.extend_from_slice(frame.luma);
        self.prev_frame = Some((frame.width, frame.height, keep));
        Look {
            spikes,
            motors: self.motors,
            gaze: self.gaze,
        }
    }

    /// The middle row of the retina as last seen (one grey per pixel).
    pub fn retina(&self) -> Vec<f32> {
        self.inputs[N_BODY..N_BODY + self.eye.cols * 3]
            .iter()
            .step_by(3)
            .copied()
            .collect()
    }

    /// The whole retina, row by row from the top.
    pub fn retina_rows(&self) -> Vec<Vec<f32>> {
        (0..self.eye.rows)
            .map(|row| {
                (0..self.eye.cols)
                    .map(|col| self.inputs[N_BODY + self.eye.slot(col, row) * 3])
                    .collect()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: usize, h: usize, f: impl Fn(usize, usize) -> u8) -> Vec<u8> {
        (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| f(x, y))
            .collect()
    }

    #[test]
    fn a_session_measures_lock_on_and_bites() {
        let cfg = Config::at_level(20);
        let mut w = crate::world::World::new(cfg.clone(), 3);
        let a = w.agents.remove(0);
        let mut wt = Watcher::new(&a, &cfg);
        assert!(wt.target_cols().is_empty());
        // The target covers the middle of the frame, where the gaze starts.
        assert_eq!(wt.tap_target(0.6, 0.4), 1.0);
        assert_eq!(wt.session.target, Some((0.4, 0.6)));
        let t = wt.target_cols();
        assert!(t[t.len() / 2] && !t[0] && !t[t.len() - 1], "{t:?}");
        // Gaze held still on it: locks on after one tap.
        for _ in 0..LOCK_TICKS {
            wt.measure();
        }
        assert_eq!(wt.session.lock_on_taps, Some(1));
        assert_eq!(wt.session.on_target_share(), Some(1.0));
        // A bite of exactly the target's columns: IoU 1.
        wt.bite = t.clone();
        wt.measure();
        assert_eq!(wt.session.mean_iou(), Some(1.0));
    }

    #[test]
    fn retina_reads_the_band_left_to_right() {
        // Left half white, right half black.
        let luma = frame(64, 48, |x, _| if x < 32 { 255 } else { 0 });
        let f = Frame {
            width: 64,
            height: 48,
            luma: &luma,
        };
        let mut out = vec![0.0; 12 * 3];
        let whole = Gaze { x: 0.5, width: 1.0 };
        camera_retina(&f, whole, Eye::new(12, 1), false, &mut out);
        assert!(out[..6 * 3].iter().all(|&v| v > 0.99), "{out:?}");
        assert!(out[6 * 3..].iter().all(|&v| v < 0.01), "{out:?}");
        // Adapted: around the ground's grey.
        camera_retina(&f, whole, Eye::new(12, 1), true, &mut out);
        assert!((out[0] - 1.0).abs() < 1e-6 && (out[33] - 0.0).abs() < 1e-6);
        // Zoomed on the left quarter: all white, then grey when adapted.
        camera_retina(
            &f,
            Gaze {
                x: 0.125,
                width: 0.25,
            },
            Eye::new(12, 1),
            false,
            &mut out,
        );
        assert!(out.iter().all(|&v| v > 0.99));
        camera_retina(
            &f,
            Gaze {
                x: 0.125,
                width: 0.25,
            },
            Eye::new(12, 1),
            true,
            &mut out,
        );
        assert!(out.iter().all(|&v| (v - 0.5).abs() < 1e-6));
    }

    #[test]
    fn rows_read_above_and_below() {
        // Top half white, bottom half black; 3 rows of square pixels.
        let luma = frame(120, 120, |_, y| if y < 60 { 255 } else { 0 });
        let f = Frame {
            width: 120,
            height: 120,
            luma: &luma,
        };
        let eye = Eye::new(12, 3);
        let mut out = vec![0.0; eye.pixels() * 3];
        camera_retina(&f, Gaze { x: 0.5, width: 1.0 }, eye, false, &mut out);
        let at = |col, row| out[eye.slot(col, row) * 3];
        for col in 0..12 {
            assert!(at(col, 0) > 0.99 && at(col, 2) < 0.01, "col {col}");
            assert!(
                (at(col, 1) - 0.5).abs() < 0.01,
                "middle row straddles the edge"
            );
        }
    }

    #[test]
    fn wheels_pan_and_zoom_the_gaze() {
        let cfg = Config::default();
        let mut g = Gaze { x: 0.5, width: 0.5 };
        g.steer(0.0, 1.0, &cfg); // turn left
        assert!(g.x < 0.5);
        let mut g = Gaze { x: 0.5, width: 0.5 };
        g.steer(1.0, 0.0, &cfg); // turn right
        assert!(g.x > 0.5);
        let mut g = Gaze { x: 0.5, width: 0.5 };
        for _ in 0..100 {
            g.steer(1.0, 1.0, &cfg); // full speed: zoom in
        }
        assert!(g.width < 0.5 && g.width >= MIN_WIDTH);
        for _ in 0..1000 {
            g.steer(0.0, 0.0, &cfg); // stopped: zoom out
        }
        assert_eq!(g.width, 1.0);
        // The crop stays inside the frame.
        let mut g = Gaze { x: 0.5, width: 0.3 };
        for _ in 0..1000 {
            g.steer(0.0, 1.0, &cfg);
        }
        assert!((g.x - g.width / 2.0).abs() < 1e-6, "{g:?}");
    }

    #[test]
    fn the_phones_turn_is_undone_before_the_motion_cells() {
        let mut w = crate::World::new(Config::at_level(34), 3);
        for _ in 0..50 {
            w.step();
        }
        let a = w.agents[0].clone();
        let (fw, fh) = (160, 90);
        // A still, textured room; the phone sweeps left and right about
        // its y axis (1 rad = 1.1 frame widths, picture slides the other way).
        // With `item`, a dark object drifts across the room by itself.
        let wall = |x0: f32, item: Option<f32>| {
            frame(fw, fh, |x, _| {
                let u = x0 + x as f32 / fw as f32;
                if item.is_some_and(|c| (u - c).abs() < 0.06) {
                    return 30;
                }
                let t = (u * 23.0).sin() * 0.5 + (u * 61.0 + 1.3).sin() * 0.3;
                (128.0 + 100.0 * t).clamp(0.0, 255.0) as u8
            })
        };
        let rate = |t: f64| 1.2 * (t * 2.3).sin() as f32;
        let angle = |t: f64| (-1.2 / 2.3 * (t * 2.3).cos()) as f32;
        let run = |undo: bool, item: bool| -> (f32, Option<crate::ego::Calibration>) {
            let mut wt = Watcher::new(&a, &w.cfg);
            wt.undo_turn = undo;
            let mut tg = 0.0f64;
            let mut late = Vec::new();
            for k in 0..400 {
                let t = 0.1 + k as f64 / 30.0;
                while tg <= t + 0.02 {
                    wt.ego.gyro(tg, [0.0, rate(tg), 0.0]);
                    tg += 0.005;
                }
                // The object stays in view: it rides along with the
                // gaze's room position, drifting ±0.1 by itself.
                let x0 = 1.1 * angle(t);
                let it = item.then(|| x0 + 0.5 + 0.1 * (t * 3.7).sin() as f32);
                let luma = wall(x0, it);
                let f = Frame {
                    width: fw,
                    height: fh,
                    luma: &luma,
                };
                wt.look_at(&f, t, 1, 0.0);
                if k >= 300 {
                    late.push(wt.motion_active);
                }
            }
            (late.iter().sum::<f32>() / late.len() as f32, wt.ego.calib)
        };
        let (on, calib) = run(true, false);
        let (off, _) = run(false, false);
        let (item, _) = run(true, true);
        let c = calib.expect("calibrated");
        eprintln!("motion cells firing: undone {on:.3}, not undone {off:.3}, undone with a drifting object {item:.3}, {c:?}");
        assert_eq!(c.axis, 1);
        assert!(off > 0.2, "turning lights the motion cells: {off}");
        assert!(on < off * 0.1, "undone: {on} vs {off} {c:?}");
        assert!(
            item > on * 3.0,
            "what moves by itself still fires: {item} vs {on}"
        );
    }

    #[test]
    fn a_saved_brain_can_watch() {
        let mut w = crate::World::new(Config::at_level(7), 3);
        for _ in 0..200 {
            w.step();
        }
        let a = w.agents[0].clone();
        let mut watcher = Watcher::new(&a, &w.cfg);
        let luma = frame(80, 60, |x, y| ((x * 3 + y) % 256) as u8);
        let f = Frame {
            width: 80,
            height: 60,
            luma: &luma,
        };
        for _ in 0..20 {
            watcher.look(&f, 4, 0.0);
        }
        assert_eq!(watcher.frames, 20);
        assert_eq!(watcher.ticks, 80);
        assert_eq!(watcher.retina().len(), w.cfg.retina_pixels);
        assert!(watcher.gaze.width >= MIN_WIDTH && watcher.gaze.width <= 1.0);
    }
}
