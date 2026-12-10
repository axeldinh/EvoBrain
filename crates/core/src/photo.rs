//! Photos in the arena: items can show a real photo (seen through the
//! same round disc as patterned items) and the background can be a 360°
//! panorama. Greyscale, small: items are 32×32, the panorama 360×60 (one
//! pixel per degree).
//!
//! Built in (CC0, from scikit-image's sample data; see
//! `assets/make_photos.py`): `cat` (Chelsea the cat, by Stefan van der
//! Walt), `cup` (a coffee cup, by Rachel Michetti), `cup_cat_greys` (the
//! cup with exactly the cat's greys inside the disc, arrangement kept: no
//! single pixel tells it from the cat) and `bricks` (a brick wall tiled
//! round, from cc0textures.com). Other images can be added to a world's
//! config as custom photos (`Config::custom_photos`).

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Photo {
    pub name: String,
    pub width: u16,
    pub height: u16,
    /// Greys, row by row from the top (0 = black).
    pub luma: Vec<u8>,
}

impl Photo {
    pub fn new(name: &str, width: usize, height: usize, luma: Vec<u8>) -> Photo {
        assert_eq!(luma.len(), width * height, "photo {name}: wrong size");
        Photo {
            name: name.into(),
            width: width as u16,
            height: height as u16,
            luma,
        }
    }

    /// Grey at (x, y) in [0,1] (x left to right, y top to bottom),
    /// bilinear, in [0,1].
    pub fn sample(&self, x: f32, y: f32) -> f32 {
        let (w, h) = (self.width as usize, self.height as usize);
        if w == 0 || h == 0 {
            return 0.5;
        }
        let fx = (x * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
        let fy = (y * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
        let (x0, y0) = (fx as usize, fy as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
        let p = |x: usize, y: usize| self.luma[y * w + x] as f32;
        let top = p(x0, y0) * (1.0 - tx) + p(x1, y0) * tx;
        let bottom = p(x0, y1) * (1.0 - tx) + p(x1, y1) * tx;
        (top * (1.0 - ty) + bottom * ty) / 255.0
    }

    /// Grey at a point of the round disc an item is seen through: `u`
    /// across (−1 = left edge), `v` up (−1 = bottom), both in [−1, 1].
    pub fn disc_sample(&self, u: f32, v: f32) -> f32 {
        self.sample(
            (u.clamp(-1.0, 1.0) + 1.0) / 2.0,
            (1.0 - v.clamp(-1.0, 1.0)) / 2.0,
        )
    }

    /// Brightest, darkest and mean grey inside the disc, in [0,1].
    pub fn disc_greys(&self) -> (f32, f32, f32) {
        let (w, h) = (self.width as usize, self.height as usize);
        let (cx, cy) = ((w as f32 - 1.0) / 2.0, (h as f32 - 1.0) / 2.0);
        let r2 = (w.min(h) as f32 / 2.0).powi(2);
        let (mut lo, mut hi, mut sum, mut n) = (255u8, 0u8, 0u32, 0u32);
        for y in 0..h {
            for x in 0..w {
                if (x as f32 - cx).powi(2) + (y as f32 - cy).powi(2) <= r2 {
                    let v = self.luma[y * w + x];
                    lo = lo.min(v);
                    hi = hi.max(v);
                    sum += v as u32;
                    n += 1;
                }
            }
        }
        let n = n.max(1) as f32;
        (hi as f32 / 255.0, lo as f32 / 255.0, sum as f32 / n / 255.0)
    }
}

/// The built-in photos (see module docs).
pub fn builtin(name: &str) -> Option<&'static Photo> {
    static ALL: OnceLock<Vec<Photo>> = OnceLock::new();
    ALL.get_or_init(|| {
        vec![
            Photo::new("cat", 32, 32, include_bytes!("../assets/cat.raw").to_vec()),
            Photo::new("cup", 32, 32, include_bytes!("../assets/cup.raw").to_vec()),
            Photo::new(
                "cup_cat_greys",
                32,
                32,
                include_bytes!("../assets/cup_cat_greys.raw").to_vec(),
            ),
            Photo::new(
                "bricks",
                360,
                60,
                include_bytes!("../assets/bricks.raw").to_vec(),
            ),
        ]
    })
    .iter()
    .find(|p| p.name == name)
}

/// Names of the built-in photos.
pub const BUILTIN: [&str; 4] = ["cat", "cup", "cup_cat_greys", "bricks"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_load_and_sample() {
        for n in BUILTIN {
            let p = builtin(n).unwrap();
            assert_eq!(p.luma.len(), p.width as usize * p.height as usize);
            let v = p.sample(0.5, 0.5);
            assert!((0.0..=1.0).contains(&v));
        }
        assert!(builtin("nope").is_none());
    }

    #[test]
    fn same_greys_photo_has_the_cats_greys() {
        let (cat, cup, same) = (
            builtin("cat").unwrap().disc_greys(),
            builtin("cup").unwrap().disc_greys(),
            builtin("cup_cat_greys").unwrap().disc_greys(),
        );
        // Raw photos differ; the remapped cup matches the cat exactly.
        assert!((cat.2 - cup.2).abs() > 0.02 || (cat.1 - cup.1).abs() > 0.02);
        assert!((cat.0 - same.0).abs() < 1e-6 && (cat.1 - same.1).abs() < 1e-6);
        assert!((cat.2 - same.2).abs() < 1e-6);
    }

    #[test]
    fn bilinear_sampling_is_exact_on_pixel_centres() {
        let p = Photo::new("t", 2, 1, vec![0, 255]);
        assert_eq!(p.sample(0.25, 0.5), 0.0);
        assert_eq!(p.sample(0.75, 0.5), 1.0);
        assert!((p.sample(0.5, 0.5) - 0.5).abs() < 1e-6);
    }
}
