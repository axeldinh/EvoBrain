//! Live webcam frames on a background thread (macOS, Windows, and the
//! phone camera on Android, see `android_cam`).
//!
//! The thread keeps only the latest frame, scaled down to at most
//! [`MAX_WIDTH`] pixels wide, as RGBA (for drawing) and grey (for the
//! brain's camera eye). Nothing is recorded or saved. Elsewhere the camera
//! reports [`CamState::Unsupported`].
//!
//! `EVOBRAIN_FAKE_CAMERA=1` replaces the camera with synthetic frames on
//! any platform, starting with the app (for previews and demos): a grey
//! wall and one round object
//! sliding left and right, dark–bright–dark for 5 s, then
//! bright–dark–bright for 5 s (the two kinds of level 20).
#![cfg_attr(
    not(any(target_os = "macos", target_os = "windows", target_os = "android")),
    allow(dead_code)
)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Frames are scaled down to at most this width (plenty for the eye).
pub const MAX_WIDTH: usize = 320;

#[derive(Clone)]
pub struct CamFrame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    pub luma: Vec<u8>,
    /// Counts frames, so a new one can be told from the last.
    pub seq: u64,
    /// When it was shot, seconds, on the gyroscope's clock where there is
    /// one (Android: since boot), else since the app started.
    pub t: f64,
}

/// Now, on the clock frames and gyroscope samples are stamped with.
pub fn clock_now() -> f64 {
    #[cfg(target_os = "android")]
    {
        crate::android_gyro::boot_time()
    }
    #[cfg(not(target_os = "android"))]
    {
        use std::sync::OnceLock;
        static START: OnceLock<std::time::Instant> = OnceLock::new();
        START
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_secs_f64()
    }
}

#[derive(Clone, PartialEq)]
pub enum CamState {
    Starting,
    Running,
    Failed(String),
    Unsupported,
}

pub(crate) struct Shared {
    pub(crate) state: CamState,
    pub(crate) frame: Option<CamFrame>,
    /// Frames per second delivered by the camera.
    pub(crate) fps: f32,
    /// Gyroscope readings not yet taken: time (see `CamFrame::t`) and turn
    /// rates (rad/s, the phone's x, y, z axes).
    pub(crate) gyro: Vec<(f64, [f32; 3])>,
}

/// Keep at most this many untaken gyroscope readings.
pub(crate) const MAX_GYRO: usize = 4000;

/// Add a gyroscope reading (dropping the oldest when nobody takes them).
pub(crate) fn push_gyro(shared: &Arc<Mutex<Shared>>, t: f64, w: [f32; 3]) {
    if let Ok(mut g) = shared.lock() {
        if g.gyro.len() >= MAX_GYRO {
            g.gyro.drain(..MAX_GYRO / 2);
        }
        g.gyro.push((t, w));
    }
}

pub struct Webcam {
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
}

impl Webcam {
    /// Open the first camera on a background thread.
    pub fn start() -> Webcam {
        let shared = Arc::new(Mutex::new(Shared {
            state: CamState::Starting,
            frame: None,
            fps: 0.0,
            gyro: Vec::new(),
        }));
        let stop = Arc::new(AtomicBool::new(false));
        // Android: ask for the camera permission from this (main) thread.
        #[cfg(target_os = "android")]
        if !std::env::var("EVOBRAIN_FAKE_CAMERA").is_ok_and(|v| v != "0") {
            crate::android_cam::request_permission();
        }
        // Android: the gyroscope, on its own thread, for undoing the
        // phone's turn before the motion cells.
        #[cfg(target_os = "android")]
        crate::android_gyro::start(shared.clone(), stop.clone());
        let (s, st) = (shared.clone(), stop.clone());
        std::thread::spawn(move || {
            let fake = std::env::var("EVOBRAIN_FAKE_CAMERA").is_ok_and(|v| v != "0");
            let result = if fake {
                run_fake(&s, &st)
            } else {
                run(&s, &st)
            };
            if let Err(e) = result {
                if let Ok(mut g) = s.lock() {
                    g.state = e;
                }
            }
        });
        Webcam { shared, stop }
    }

    pub fn state(&self) -> CamState {
        self.shared
            .lock()
            .map(|g| g.state.clone())
            .unwrap_or(CamState::Failed("camera thread stopped".into()))
    }

    pub fn fps(&self) -> f32 {
        self.shared.lock().map(|g| g.fps).unwrap_or(0.0)
    }

    /// Gyroscope readings since the last call (none without a gyroscope).
    pub fn take_gyro(&self) -> Vec<(f64, [f32; 3])> {
        self.shared
            .lock()
            .map(|mut g| std::mem::take(&mut g.gyro))
            .unwrap_or_default()
    }

    /// The latest frame, if newer than `seen`.
    pub fn latest_after(&self, seen: u64) -> Option<CamFrame> {
        let g = self.shared.lock().ok()?;
        g.frame.as_ref().filter(|f| f.seq > seen).cloned()
    }
}

impl Drop for Webcam {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Scale an RGB image down (by skipping pixels) to at most `MAX_WIDTH`.
fn shrink(width: usize, height: usize, rgb: &[u8], seq: u64) -> CamFrame {
    let step = width.div_ceil(MAX_WIDTH).max(1);
    let (w, h) = (width / step, height / step);
    let mut rgba = Vec::with_capacity(w * h * 4);
    let mut luma = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let i = ((y * step) * width + x * step) * 3;
            let (r, g, b) = (rgb[i], rgb[i + 1], rgb[i + 2]);
            rgba.extend_from_slice(&[r, g, b, 255]);
            let l = (299 * r as u32 + 587 * g as u32 + 114 * b as u32) / 1000;
            luma.push(l as u8);
        }
    }
    CamFrame {
        width: w,
        height: h,
        rgba,
        luma,
        seq,
        t: clock_now(),
    }
}

/// Synthetic frames (see module docs), 30 per second.
fn run_fake(shared: &Arc<Mutex<Shared>>, stop: &Arc<AtomicBool>) -> Result<(), CamState> {
    let (w, h) = (320usize, 240usize);
    let t0 = std::time::Instant::now();
    if let Ok(mut g) = shared.lock() {
        g.state = CamState::Running;
        g.fps = 30.0;
    }
    let mut seq = 0u64;
    let mut rgb = vec![0u8; w * h * 3];
    // `EVOBRAIN_FAKE_CAMERA=turn`: a textured wall, the "phone" sweeping
    // left and right, with a matching fake gyroscope (y axis, 1 rad = one
    // frame width), to try undoing the turn on a desktop.
    let turning = std::env::var("EVOBRAIN_FAKE_CAMERA").is_ok_and(|v| v == "turn");
    let angle = |t: f32| -0.9 / 1.7 * (t * 1.7).cos();
    let mut tg = 0.0f64;
    while !stop.load(Ordering::Relaxed) {
        let t = t0.elapsed().as_secs_f32();
        let pan = if turning { angle(t) } else { 0.0 };
        if turning {
            let now = t as f64;
            while tg <= now {
                let rate = 0.9 * (tg as f32 * 1.7).sin();
                push_gyro(shared, clock_now() - (now - tg), [0.0, rate, 0.0]);
                tg += 0.005;
            }
        }
        let inside_out = (t / 5.0) as u32 % 2 == 0;
        let (cx, cy, r) = (160.0 + 100.0 * (t * 0.8).sin(), 120.0, 40.0f32);
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x as f32 - cx, y as f32 - cy);
                let mut v = if turning {
                    // The wall slides opposite to the turn.
                    let u = x as f32 / w as f32 + pan;
                    let s = (u * 23.0).sin() * 0.5 + (u * 61.0 + 1.3).sin() * 0.3;
                    (128.0 + 90.0 * s) as u8
                } else {
                    128u8
                };
                if dx * dx + dy * dy <= r * r {
                    let middle = dx.abs() < r * 0.5;
                    v = if middle == inside_out { 244 } else { 49 };
                }
                let i = (y * w + x) * 3;
                rgb[i..i + 3].fill(v);
            }
        }
        seq += 1;
        let frame = shrink(w, h, &rgb, seq);
        if let Ok(mut g) = shared.lock() {
            g.frame = Some(frame);
        }
        std::thread::sleep(std::time::Duration::from_millis(33));
    }
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn run(shared: &Arc<Mutex<Shared>>, stop: &Arc<AtomicBool>) -> Result<(), CamState> {
    use nokhwa::pixel_format::RgbFormat;
    use nokhwa::utils::{CameraIndex, RequestedFormat, RequestedFormatType};
    use nokhwa::Camera;
    use std::time::{Duration, Instant};

    let fail = |what: &str, e: &dyn std::fmt::Display| CamState::Failed(format!("{what}: {e}"));

    // macOS asks the user for permission first.
    #[cfg(target_os = "macos")]
    {
        let answer: Arc<Mutex<Option<bool>>> = Arc::new(Mutex::new(None));
        let a = answer.clone();
        nokhwa::nokhwa_initialize(move |ok| {
            if let Ok(mut g) = a.lock() {
                *g = Some(ok);
            }
        });
        let t0 = Instant::now();
        loop {
            match answer.lock().ok().and_then(|g| *g) {
                Some(true) => break,
                Some(false) => {
                    return Err(CamState::Failed(
                        "camera access denied (System Settings › Privacy & Security › Camera)"
                            .into(),
                    ))
                }
                None if t0.elapsed() > Duration::from_secs(120) || stop.load(Ordering::Relaxed) => {
                    return Err(CamState::Failed(
                        "no answer to the camera permission".into(),
                    ))
                }
                None => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }

    let format = RequestedFormat::new::<RgbFormat>(RequestedFormatType::AbsoluteHighestFrameRate);
    let mut cam =
        Camera::new(CameraIndex::Index(0), format).map_err(|e| fail("opening the camera", &e))?;
    cam.open_stream()
        .map_err(|e| fail("starting the camera", &e))?;
    if let Ok(mut g) = shared.lock() {
        g.state = CamState::Running;
    }
    let mut seq = 0u64;
    let mut t_last = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        let buf = cam.frame().map_err(|e| fail("reading a frame", &e))?;
        let img = buf
            .decode_image::<RgbFormat>()
            .map_err(|e| fail("decoding a frame", &e))?;
        seq += 1;
        let frame = shrink(
            img.width() as usize,
            img.height() as usize,
            img.as_raw(),
            seq,
        );
        let dt = t_last.elapsed().as_secs_f32().max(1e-3);
        t_last = Instant::now();
        if let Ok(mut g) = shared.lock() {
            g.fps = if g.fps == 0.0 {
                1.0 / dt
            } else {
                g.fps * 0.9 + 0.1 / dt
            };
            g.frame = Some(frame);
        }
    }
    let _ = cam.stop_stream();
    Ok(())
}

#[cfg(target_os = "android")]
fn run(shared: &Arc<Mutex<Shared>>, stop: &Arc<AtomicBool>) -> Result<(), CamState> {
    crate::android_cam::run(shared, stop)
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "android")))]
fn run(_shared: &Arc<Mutex<Shared>>, _stop: &Arc<AtomicBool>) -> Result<(), CamState> {
    Err(CamState::Unsupported)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_shrunk_to_max_width() {
        let (w, h) = (640, 480);
        let rgb: Vec<u8> = (0..w * h).flat_map(|i| [(i % 256) as u8, 0, 0]).collect();
        let f = shrink(w, h, &rgb, 7);
        assert_eq!((f.width, f.height, f.seq), (320, 240, 7));
        assert_eq!(f.rgba.len(), 320 * 240 * 4);
        assert_eq!(f.luma.len(), 320 * 240);
        // Pure red: luma 0.299 of red.
        assert_eq!(f.luma[1], (299 * 2 / 1000) as u8);
    }
}
