//! Motion cells: the retina's transient ON and OFF cells, for the arena
//! and the camera alike.
//!
//! Real retinas do not only report light: many of their cells fire when a
//! spot gets brighter or darker, and fall silent when nothing changes.
//! Here, each column of the eye's middle row has two such cells. Before
//! comparing with the last tick, the eye's own turning is undone (the old
//! row is slid by the angle the body turned, as the brain's own motor
//! command predicts it: an efference copy). What is left is what moved by
//! itself, plus parallax and looming when the body drives. A camouflaged
//! item standing against a textured wall is silent; the same item drifting
//! lights up along its edges and texture, while the wall stays dark
//! (common fate).

use crate::genome::{motion_input, MAX_EYE_COLS};
use serde::{Deserialize, Serialize};

/// Changes smaller than this are ignored (retina noise is ~0.03).
pub const DEADZONE: f32 = 0.03;
/// A change of 0.25 + DEADZONE saturates a cell.
pub const GAIN: f32 = 4.0;

/// The motion cells' memory of the last tick.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MotionEye {
    #[serde(default)]
    prev: Vec<f32>,
}

impl MotionEye {
    pub fn reset(&mut self) {
        self.prev.clear();
    }

    /// `now`: brightness of the middle row, one value per column, left to
    /// right. `prev_col(p)`: where (in last tick's columns, fractional)
    /// column `p` looked last tick, given how the eye turned or panned.
    /// Writes both motion cells of every column into `senses` (the full
    /// world-value vector, see `genome::N_SENSES`). A column with no
    /// estimate (first tick, or it looks where the eye did not) is silent.
    pub fn update(&mut self, now: &[f32], prev_col: impl Fn(usize) -> f32, senses: &mut [f32]) {
        let cols = now.len().min(MAX_EYE_COLS);
        let have = self.prev.len() == now.len();
        let expected: Vec<f32> = (0..cols)
            .map(|p| {
                if !have {
                    return f32::NAN;
                }
                let q = prev_col(p);
                if q >= -0.5 && q <= cols as f32 - 0.5 {
                    let q = q.clamp(0.0, (cols - 1) as f32);
                    let (i, t) = (q as usize, q.fract());
                    let j = (i + 1).min(cols - 1);
                    self.prev[i] * (1.0 - t) + self.prev[j] * t
                } else {
                    f32::NAN
                }
            })
            .collect();
        self.compare(now, &expected, senses);
    }

    /// Like `update`, with what each column should see if nothing moved by
    /// itself given directly (NaN = no estimate: silent). The camera eye
    /// samples the last frame again through the shifted gaze, which is
    /// exact where interpolating between coarse columns is not.
    pub fn compare(&mut self, now: &[f32], expected: &[f32], senses: &mut [f32]) {
        let cols = now.len().min(MAX_EYE_COLS);
        for p in 0..cols {
            let e = expected.get(p).copied().unwrap_or(f32::NAN);
            let d = if e.is_nan() { 0.0 } else { now[p] - e };
            let m = ((d.abs() - DEADZONE).max(0.0) * GAIN).min(1.0);
            let (on, off) = if d > 0.0 { (m, 0.0) } else { (0.0, m) };
            if let Some(v) = senses.get_mut(motion_input(p, 0)) {
                *v = on;
            }
            if let Some(v) = senses.get_mut(motion_input(p, 1)) {
                *v = off;
            }
        }
        self.prev.clear();
        self.prev.extend_from_slice(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::genome::N_SENSES;

    #[test]
    fn still_is_silent_moving_fires_and_turning_is_undone() {
        let mut m = MotionEye::default();
        let mut s = vec![0.0; N_SENSES];
        let row: Vec<f32> = (0..12)
            .map(|p| if p % 3 == 0 { 0.9 } else { 0.2 })
            .collect();
        let total = |s: &[f32]| {
            (0..12)
                .map(|p| s[motion_input(p, 0)] + s[motion_input(p, 1)])
                .sum::<f32>()
        };
        m.update(&row, |p| p as f32, &mut s);
        assert_eq!(total(&s), 0.0, "first tick: nothing to compare");
        m.update(&row, |p| p as f32, &mut s);
        assert_eq!(total(&s), 0.0, "still: silent");
        // The eye turned one column: the view slid; undoing it, silent.
        let slid: Vec<f32> = (0..12).map(|p| row[(p + 11) % 12]).collect();
        m.update(&slid, |p| p as f32 - 1.0, &mut s);
        assert!(total(&s) < 0.5, "turning undone: {}", total(&s));
        // Without undoing the turn, everything fires.
        let back = row.clone();
        m.update(&back, |p| p as f32, &mut s);
        assert!(total(&s) > 3.0, "not undone: {}", total(&s));
        // Something got brighter in column 4: its ON cell fires.
        let mut lit = back.clone();
        lit[4] = 0.8;
        m.update(&lit, |p| p as f32, &mut s);
        assert!(s[motion_input(4, 0)] > 0.9 && s[motion_input(4, 1)] == 0.0);
    }
}
