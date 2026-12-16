//! Undo the phone's own rotation before the motion cells (the camera's
//! efference copy).
//!
//! In the arena the body's own turn is undone exactly (the brain's motor
//! command predicts it). On the phone, the hand turns the camera too, and
//! the whole picture slides: every motion cell would fire. The gyroscope
//! says how the phone turned; this module turns that into "the scene slid
//! by this share of the frame's width since the last frame", which the
//! camera eye then undoes, like the gaze's own pan.
//!
//! Nothing about the phone is assumed. Which gyroscope axis moves the
//! picture sideways (portrait or landscape), its sign, how many radians
//! make a frame width (the field of view), and the delay between the
//! gyroscope's and the camera's clocks are all learned from the camera
//! itself, as EgoRecorder learns its axis signs: for every frame, the whole
//! picture's slide is measured by matching its column profile with the last
//! frame's, and compared with each axis's turn over each candidate delay.
//! The pairing that predicts the slide best (correlation) wins, its gain is
//! a least-squares fit. Most of a scene stands still, so the whole
//! picture's slide is mostly the phone's turn; things that move by
//! themselves are a small part of it, and are what is left after undoing.
//! The fit forgets slowly (turning the phone to landscape re-learns it).

use crate::camera::Frame;
use std::collections::VecDeque;

/// Candidate delays (seconds) between the gyroscope's clock and the
/// frames' clocks: frames stamped on arrival are late by up to ~200 ms.
pub const OFFSETS: [f32; 25] = {
    let mut o = [0.0f32; 25];
    let mut i = 0;
    while i < 25 {
        o[i] = -0.20 + 0.01 * i as f32;
        i += 1;
    }
    o
};
/// Frames with a measured slide needed before the fit is used.
pub const MIN_FRAMES: f32 = 30.0;
/// Correlation needed before the fit is used.
pub const MIN_R: f32 = 0.6;
/// Each frame, old evidence counts this much less (forgets over ~200 frames).
const FORGET: f32 = 0.995;
/// Width of the column profile the slide is measured on.
const PROFILE: usize = 80;
/// Largest slide searched, as a share of the width.
const MAX_SLIDE: f32 = 0.25;

#[derive(Clone, Copy, Default, Debug)]
struct Fit {
    pp: f32,
    pm: f32,
    mm: f32,
}

impl Fit {
    fn r(&self) -> f32 {
        if self.pp <= 1e-9 || self.mm <= 1e-9 {
            0.0
        } else {
            self.pm / (self.pp * self.mm).sqrt()
        }
    }
    fn gain(&self) -> f32 {
        if self.pp <= 1e-9 {
            0.0
        } else {
            self.pm / self.pp
        }
    }
}

/// What the calibration settled on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Calibration {
    /// Gyroscope axis (0 = x, 1 = y, 2 = z).
    pub axis: usize,
    /// Slide (share of width) per radian turned; its sign is the direction.
    pub gain: f32,
    /// Gyroscope time minus frame time, seconds.
    pub offset: f32,
    /// How well the turn predicts the slide (correlation, −1..1).
    pub r: f32,
}

/// Gyroscope samples, the last frame's profile, and the fit.
#[derive(Clone, Debug, Default)]
pub struct EgoUndo {
    gyro: VecDeque<(f64, [f32; 3])>,
    last: Option<(f64, Vec<f32>)>,
    fits: Vec<[Fit; 3]>,
    /// Frames whose slide could be measured (forgetting, like the fit).
    pub measured: f32,
    /// The current calibration, once good enough.
    pub calib: Option<Calibration>,
    /// Slide undone on the last frame (share of the width).
    pub last_undone: f32,
    /// Smoothed |slide undone| per frame.
    pub mean_undone: f32,
    /// Smoothed |measured slide| left after undoing, per frame.
    pub mean_left: f32,
    /// Gyroscope samples received.
    pub samples: u64,
}

impl EgoUndo {
    pub fn new() -> EgoUndo {
        EgoUndo {
            fits: vec![[Fit::default(); 3]; OFFSETS.len()],
            ..Default::default()
        }
    }

    /// One gyroscope reading: time (seconds) and turn rates (rad/s).
    pub fn gyro(&mut self, t: f64, w: [f32; 3]) {
        self.samples += 1;
        if self.gyro.back().is_some_and(|&(tb, _)| t <= tb) {
            return;
        }
        self.gyro.push_back((t, w));
        while self.gyro.front().is_some_and(|&(t0, _)| t - t0 > 3.0) {
            self.gyro.pop_front();
        }
    }

    /// Has the gyroscope spoken in the last second?
    pub fn has_gyro(&self, t: f64) -> bool {
        self.gyro
            .back()
            .is_some_and(|&(tb, _)| (t - tb).abs() < 1.0)
    }

    /// Turn (radians, per axis) between gyroscope times `a` and `b`, or
    /// None if the samples do not cover it.
    fn turn(&self, a: f64, b: f64) -> Option<[f32; 3]> {
        let g = &self.gyro;
        if g.len() < 2 || a < g.front()?.0 || b > g.back()?.0 || b <= a {
            return None;
        }
        let at = |t: f64| -> [f32; 3] {
            let i = g.partition_point(|&(ti, _)| ti < t).clamp(1, g.len() - 1);
            let ((t0, w0), (t1, w1)) = (g[i - 1], g[i]);
            let u = if t1 > t0 {
                ((t - t0) / (t1 - t0)) as f32
            } else {
                0.0
            };
            std::array::from_fn(|k| w0[k] + (w1[k] - w0[k]) * u.clamp(0.0, 1.0))
        };
        let mut sum = [0.0f32; 3];
        let mut t = a;
        let mut w = at(a);
        let i0 = g.partition_point(|&(ti, _)| ti <= a);
        for &(ti, wi) in g.iter().skip(i0) {
            let tn = ti.min(b);
            let wn = if ti <= b { wi } else { at(b) };
            let dt = (tn - t) as f32;
            for k in 0..3 {
                sum[k] += 0.5 * (w[k] + wn[k]) * dt;
            }
            t = tn;
            w = wn;
            if ti >= b {
                break;
            }
        }
        Some(sum)
    }

    /// A new frame at time `t` (seconds, the gyroscope's clock as best
    /// known). Returns the slide to undo since the last frame (share of the
    /// width; positive = the scene moved right in the picture), 0 until
    /// calibrated. Learns from the frame.
    pub fn frame(&mut self, t: f64, frame: &Frame) -> f32 {
        let prof = profile(frame);
        let Some((t_prev, prev)) = self.last.replace((t, prof)) else {
            return 0.0;
        };
        let now = &self.last.as_ref().unwrap().1;
        let measured = slide(&prev, now);
        // Learn.
        for f in self.fits.iter_mut().flatten() {
            f.pp *= FORGET;
            f.pm *= FORGET;
            f.mm *= FORGET;
        }
        self.measured *= FORGET;
        let turns: Vec<Option<[f32; 3]>> = OFFSETS
            .iter()
            .map(|&o| self.turn(t_prev + o as f64, t + o as f64))
            .collect();
        if let Some(m) = measured {
            let mut any = false;
            for (fits, turn) in self.fits.iter_mut().zip(&turns) {
                if let Some(p) = turn {
                    any = true;
                    for k in 0..3 {
                        fits[k].pp += p[k] * p[k];
                        fits[k].pm += p[k] * m;
                        fits[k].mm += m * m;
                    }
                }
            }
            if any {
                self.measured += 1.0;
            }
        }
        self.calib = self.best();
        // Undo.
        let undo = match (
            self.calib,
            self.calib.and_then(|c| {
                let i = OFFSETS.iter().position(|&o| o == c.offset)?;
                turns[i]
            }),
        ) {
            (Some(c), Some(p)) => (c.gain * p[c.axis]).clamp(-0.5, 0.5),
            _ => 0.0,
        };
        self.last_undone = undo;
        self.mean_undone = self.mean_undone * 0.95 + 0.05 * undo.abs();
        if let Some(m) = measured {
            self.mean_left = self.mean_left * 0.95 + 0.05 * (m - undo).abs();
        }
        undo
    }

    fn best(&self) -> Option<Calibration> {
        if self.measured < MIN_FRAMES {
            return None;
        }
        let mut best: Option<Calibration> = None;
        for (i, fits) in self.fits.iter().enumerate() {
            for (axis, f) in fits.iter().enumerate() {
                let r = f.r();
                if best.map_or(true, |b| r.abs() > b.r.abs()) {
                    best = Some(Calibration {
                        axis,
                        gain: f.gain(),
                        offset: OFFSETS[i],
                        r,
                    });
                }
            }
        }
        best.filter(|b| b.r.abs() >= MIN_R)
    }

    /// The best pairing so far, good enough or not (for the status line).
    pub fn candidate(&self) -> Option<Calibration> {
        let mut best: Option<Calibration> = None;
        for (i, fits) in self.fits.iter().enumerate() {
            for (axis, f) in fits.iter().enumerate() {
                let r = f.r();
                if best.map_or(true, |b| r.abs() > b.r.abs()) {
                    best = Some(Calibration {
                        axis,
                        gain: f.gain(),
                        offset: OFFSETS[i],
                        r,
                    });
                }
            }
        }
        best
    }
}

/// Mean grey of each of `PROFILE` columns over the middle half of the rows.
fn profile(f: &Frame) -> Vec<f32> {
    let (w, h) = (f.width.max(1), f.height.max(1));
    let (y0, y1) = (h / 4, (3 * h / 4).max(h / 4 + 1).min(h));
    (0..PROFILE)
        .map(|c| {
            let (x0, x1) = (
                c * w / PROFILE,
                ((c + 1) * w / PROFILE).max(c * w / PROFILE + 1).min(w),
            );
            let mut s = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    s += f.luma.get(y * w + x).copied().unwrap_or(0) as u32;
                }
            }
            s as f32 / ((y1 - y0) * (x1 - x0)).max(1) as f32 / 255.0
        })
        .collect()
}

/// How far the picture slid from `a` to `b` (share of the width; positive
/// = moved right), if the profile has enough texture to tell.
fn slide(a: &[f32], b: &[f32]) -> Option<f32> {
    let n = a.len().min(b.len());
    if n < 8 {
        return None;
    }
    // Texture: compare against each profile's own mean.
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    let (ma, mb) = (mean(&a[..n]), mean(&b[..n]));
    let var = a[..n].iter().map(|x| (x - ma).powi(2)).sum::<f32>() / n as f32;
    if var.sqrt() < 0.01 {
        return None;
    }
    let max = (MAX_SLIDE * n as f32) as i32;
    let cost = |s: i32| -> f32 {
        // b[i] ≈ a[i - s]
        let mut sum = 0.0;
        let mut k = 0;
        for i in 0..n as i32 {
            let j = i - s;
            if j >= 0 && j < n as i32 {
                sum += ((b[i as usize] - mb) - (a[j as usize] - ma)).abs();
                k += 1;
            }
        }
        sum / k.max(1) as f32
    };
    let costs: Vec<f32> = (-max..=max).map(cost).collect();
    let (bi, &bc) = costs.iter().enumerate().min_by(|x, y| x.1.total_cmp(y.1))?;
    let mut sorted = costs.clone();
    sorted.sort_by(|x, y| x.total_cmp(y));
    let median = sorted[sorted.len() / 2];
    // A clear best match only.
    if bc > 0.6 * median {
        return None;
    }
    let mut s = bi as f32 - max as f32;
    if bi > 0 && bi + 1 < costs.len() {
        let (l, c, r) = (costs[bi - 1], bc, costs[bi + 1]);
        let d = l - 2.0 * c + r;
        if d > 1e-6 {
            s += (0.5 * (l - r) / d).clamp(-0.5, 0.5);
        }
    }
    Some(s / n as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A textured wall seen through a window at horizontal offset `x`
    /// (share of the wall), `w`×`h` pixels.
    fn view(x: f32, w: usize, h: usize) -> Vec<u8> {
        let mut v = vec![0u8; w * h];
        for yy in 0..h {
            for xx in 0..w {
                let u = x + xx as f32 / w as f32;
                let t =
                    (u * 23.0).sin() * 0.5 + (u * 61.0 + 1.3).sin() * 0.3 + (u * 7.0).cos() * 0.2;
                v[yy * w + xx] = (128.0 + 90.0 * t).clamp(0.0, 255.0) as u8;
            }
        }
        v
    }

    #[test]
    fn slide_is_measured() {
        let (w, h) = (160, 60);
        let a = view(0.0, w, h);
        let b = view(-0.05, w, h); // window moved left: scene slides right
        let f = |v: &Vec<u8>| {
            profile(&Frame {
                width: w,
                height: h,
                luma: v,
            })
        };
        let s = slide(&f(&a), &f(&b)).unwrap();
        assert!((s - 0.05).abs() < 0.015, "slide {s}");
        let flat = vec![100u8; w * h];
        assert!(slide(&f(&flat), &f(&flat)).is_none());
    }

    /// A phone turning back and forth about its y axis, gyroscope 30 ms
    /// ahead of the frames, 1 rad = 1.2 frame widths, sign negative.
    #[test]
    fn learns_axis_sign_gain_and_delay() {
        let (w, h) = (160, 60);
        let mut e = EgoUndo::new();
        let rate = |t: f64| -> [f32; 3] {
            let wy = 1.5 * (t * 2.1).sin() as f32 + 0.6 * (t * 5.3).sin() as f32;
            [0.1 * (t * 9.0).cos() as f32, wy, 0.0]
        };
        // Integral of wy, analytically.
        let angle =
            |t: f64| -> f32 { (-1.5 / 2.1 * (t * 2.1).cos() - 0.6 / 5.3 * (t * 5.3).cos()) as f32 };
        let (gain, delay) = (-1.2f32, 0.03f64);
        let mut tg = 0.0;
        let mut undone_err = Vec::new();
        for k in 0..300 {
            let t = 0.2 + k as f64 / 30.0;
            while tg < t + delay + 0.05 {
                e.gyro(tg, rate(tg));
                tg += 0.005;
            }
            // The frame shot at gyro time t + delay.
            let x = -gain * angle(t + delay);
            let img = view(x, w, h);
            let u = e.frame(
                t,
                &Frame {
                    width: w,
                    height: h,
                    luma: &img,
                },
            );
            if k > 150 {
                let truth = gain * (angle(t + delay) - angle(t - 1.0 / 30.0 + delay));
                undone_err.push((u - truth).abs());
            }
        }
        let c = e.calib.expect("calibrated");
        assert_eq!(c.axis, 1);
        assert!((c.gain - gain).abs() < 0.15, "{c:?}");
        assert!((c.offset as f64 - delay).abs() < 0.0151, "{c:?}");
        assert!(c.r.abs() > 0.95, "{c:?}");
        let mean = undone_err.iter().sum::<f32>() / undone_err.len() as f32;
        assert!(mean < 0.01, "mean error {mean}");
    }

    #[test]
    fn no_gyro_undoes_nothing() {
        let (w, h) = (160, 60);
        let mut e = EgoUndo::new();
        for k in 0..60 {
            let img = view(k as f32 * 0.01, w, h);
            assert_eq!(
                e.frame(
                    k as f64 / 30.0,
                    &Frame {
                        width: w,
                        height: h,
                        luma: &img
                    }
                ),
                0.0
            );
        }
        assert!(e.calib.is_none());
    }
}
