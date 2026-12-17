//! The phone camera on Android, through the NDK's Camera2 API
//! (libcamera2ndk) and an image reader (libmediandk): no Java code.
//!
//! The back camera streams YUV frames into an `AImageReader`; a background
//! thread takes the latest one, rotates it upright (the sensor's
//! orientation), scales it down and converts it to RGBA and grey, like the
//! desktop webcam. The CAMERA permission is asked for once through JNI
//! (`Activity.requestPermissions`) from the thread that starts the camera
//! (the app's main thread, already attached to the JVM).
#![allow(non_camel_case_types, non_snake_case)]

use super::webcam::{CamFrame, CamState, MAX_WIDTH};
use std::ffi::{c_char, c_void, CStr};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type camera_status_t = i32;
type media_status_t = i32;

#[repr(C)]
pub struct ACameraManager(c_void);
#[repr(C)]
pub struct ACameraDevice(c_void);
#[repr(C)]
pub struct ACameraMetadata(c_void);
#[repr(C)]
pub struct ACaptureRequest(c_void);
#[repr(C)]
pub struct ACaptureSessionOutputContainer(c_void);
#[repr(C)]
pub struct ACaptureSessionOutput(c_void);
#[repr(C)]
pub struct ACameraOutputTarget(c_void);
#[repr(C)]
pub struct ACameraCaptureSession(c_void);
#[repr(C)]
pub struct AImageReader(c_void);
#[repr(C)]
pub struct AImage(c_void);
#[repr(C)]
pub struct ANativeWindow(c_void);

#[repr(C)]
struct ACameraIdList {
    num_cameras: i32,
    camera_ids: *const *const c_char,
}

#[repr(C)]
struct ACameraMetadata_const_entry {
    tag: u32,
    type_: u8,
    count: u32,
    data: *const c_void,
}

#[repr(C)]
struct ACameraDevice_StateCallbacks {
    context: *mut c_void,
    on_disconnected: Option<unsafe extern "C" fn(*mut c_void, *mut ACameraDevice)>,
    on_error: Option<unsafe extern "C" fn(*mut c_void, *mut ACameraDevice, i32)>,
}

#[repr(C)]
struct ACameraCaptureSession_stateCallbacks {
    context: *mut c_void,
    on_closed: Option<unsafe extern "C" fn(*mut c_void, *mut ACameraCaptureSession)>,
    on_ready: Option<unsafe extern "C" fn(*mut c_void, *mut ACameraCaptureSession)>,
    on_active: Option<unsafe extern "C" fn(*mut c_void, *mut ACameraCaptureSession)>,
}

const ACAMERA_LENS_FACING: u32 = (8 << 16) + 5;
const ACAMERA_LENS_FACING_BACK: u8 = 1;
const ACAMERA_SENSOR_ORIENTATION: u32 = (14 << 16) + 14;
const TEMPLATE_PREVIEW: i32 = 1;
const AIMAGE_FORMAT_YUV_420_888: i32 = 0x23;

#[link(name = "camera2ndk")]
extern "C" {
    fn ACameraManager_create() -> *mut ACameraManager;
    fn ACameraManager_delete(m: *mut ACameraManager);
    fn ACameraManager_getCameraIdList(
        m: *mut ACameraManager,
        list: *mut *mut ACameraIdList,
    ) -> camera_status_t;
    fn ACameraManager_deleteCameraIdList(list: *mut ACameraIdList);
    fn ACameraManager_getCameraCharacteristics(
        m: *mut ACameraManager,
        id: *const c_char,
        meta: *mut *mut ACameraMetadata,
    ) -> camera_status_t;
    fn ACameraMetadata_getConstEntry(
        meta: *const ACameraMetadata,
        tag: u32,
        entry: *mut ACameraMetadata_const_entry,
    ) -> camera_status_t;
    fn ACameraMetadata_free(meta: *mut ACameraMetadata);
    fn ACameraManager_openCamera(
        m: *mut ACameraManager,
        id: *const c_char,
        cb: *mut ACameraDevice_StateCallbacks,
        dev: *mut *mut ACameraDevice,
    ) -> camera_status_t;
    fn ACameraDevice_close(dev: *mut ACameraDevice) -> camera_status_t;
    fn ACameraDevice_createCaptureRequest(
        dev: *const ACameraDevice,
        template: i32,
        req: *mut *mut ACaptureRequest,
    ) -> camera_status_t;
    fn ACaptureRequest_free(req: *mut ACaptureRequest);
    fn ACaptureRequest_addTarget(
        req: *mut ACaptureRequest,
        t: *const ACameraOutputTarget,
    ) -> camera_status_t;
    fn ACameraOutputTarget_create(
        w: *mut ANativeWindow,
        t: *mut *mut ACameraOutputTarget,
    ) -> camera_status_t;
    fn ACameraOutputTarget_free(t: *mut ACameraOutputTarget);
    fn ACaptureSessionOutputContainer_create(
        c: *mut *mut ACaptureSessionOutputContainer,
    ) -> camera_status_t;
    fn ACaptureSessionOutputContainer_free(c: *mut ACaptureSessionOutputContainer);
    fn ACaptureSessionOutput_create(
        w: *mut ANativeWindow,
        o: *mut *mut ACaptureSessionOutput,
    ) -> camera_status_t;
    fn ACaptureSessionOutput_free(o: *mut ACaptureSessionOutput);
    fn ACaptureSessionOutputContainer_add(
        c: *mut ACaptureSessionOutputContainer,
        o: *const ACaptureSessionOutput,
    ) -> camera_status_t;
    fn ACameraDevice_createCaptureSession(
        dev: *mut ACameraDevice,
        outputs: *const ACaptureSessionOutputContainer,
        cb: *const ACameraCaptureSession_stateCallbacks,
        session: *mut *mut ACameraCaptureSession,
    ) -> camera_status_t;
    fn ACameraCaptureSession_setRepeatingRequest(
        s: *mut ACameraCaptureSession,
        cb: *mut c_void,
        n: i32,
        reqs: *mut *mut ACaptureRequest,
        seq: *mut i32,
    ) -> camera_status_t;
    fn ACameraCaptureSession_close(s: *mut ACameraCaptureSession);
}

#[link(name = "mediandk")]
extern "C" {
    fn AImageReader_new(
        w: i32,
        h: i32,
        format: i32,
        max_images: i32,
        reader: *mut *mut AImageReader,
    ) -> media_status_t;
    fn AImageReader_delete(r: *mut AImageReader);
    fn AImageReader_getWindow(r: *mut AImageReader, w: *mut *mut ANativeWindow) -> media_status_t;
    fn AImageReader_acquireLatestImage(
        r: *mut AImageReader,
        img: *mut *mut AImage,
    ) -> media_status_t;
    fn AImage_delete(img: *mut AImage);
    fn AImage_getWidth(img: *const AImage, w: *mut i32) -> media_status_t;
    fn AImage_getHeight(img: *const AImage, h: *mut i32) -> media_status_t;
    fn AImage_getTimestamp(img: *const AImage, ts: *mut i64) -> media_status_t;
    fn AImage_getPlaneData(
        img: *const AImage,
        plane: i32,
        data: *mut *mut u8,
        len: *mut i32,
    ) -> media_status_t;
    fn AImage_getPlaneRowStride(img: *const AImage, plane: i32, s: *mut i32) -> media_status_t;
    fn AImage_getPlanePixelStride(img: *const AImage, plane: i32, s: *mut i32) -> media_status_t;
}

unsafe extern "C" fn on_device_disconnected(_: *mut c_void, _: *mut ACameraDevice) {}
unsafe extern "C" fn on_device_error(_: *mut c_void, _: *mut ACameraDevice, _: i32) {}
unsafe extern "C" fn on_session(_: *mut c_void, _: *mut ACameraCaptureSession) {}

/// Ask for the CAMERA permission if it is not granted yet. Call from a
/// thread attached to the JVM (the app's main thread).
pub fn request_permission() {
    use macroquad::miniquad::native::android::{attach_jni_env, ndk_sys, ACTIVITY};
    unsafe {
        let env = attach_jni_env();
        let activity = ACTIVITY;
        if env.is_null() || activity.is_null() {
            return;
        }
        let e = &**env;
        let name = b"android.permission.CAMERA\0";
        let jname = (e.NewStringUTF.unwrap())(env, name.as_ptr() as _);
        let class = (e.GetObjectClass.unwrap())(env, activity);
        let check = (e.GetMethodID.unwrap())(
            env,
            class,
            b"checkSelfPermission\0".as_ptr() as _,
            b"(Ljava/lang/String;)I\0".as_ptr() as _,
        );
        if check.is_null() {
            (e.ExceptionClear.unwrap())(env);
            return;
        }
        let granted = (e.CallIntMethod.unwrap())(env, activity, check, jname);
        if granted != 0 {
            let string_class = (e.FindClass.unwrap())(env, b"java/lang/String\0".as_ptr() as _);
            let arr = (e.NewObjectArray.unwrap())(env, 1, string_class, jname);
            let request = (e.GetMethodID.unwrap())(
                env,
                class,
                b"requestPermissions\0".as_ptr() as _,
                b"([Ljava/lang/String;I)V\0".as_ptr() as _,
            );
            if !request.is_null() {
                (e.CallVoidMethod.unwrap())(env, activity, request, arr, 1 as ndk_sys::jint);
            }
            (e.DeleteLocalRef.unwrap())(env, arr);
            (e.DeleteLocalRef.unwrap())(env, string_class);
        }
        if (e.ExceptionCheck.unwrap())(env) != 0 {
            (e.ExceptionClear.unwrap())(env);
        }
        (e.DeleteLocalRef.unwrap())(env, class);
        (e.DeleteLocalRef.unwrap())(env, jname);
    }
}

/// The back camera's id (else the first) and its sensor orientation.
unsafe fn pick_camera(mgr: *mut ACameraManager) -> Option<(std::ffi::CString, i32)> {
    let mut list: *mut ACameraIdList = null_mut();
    if ACameraManager_getCameraIdList(mgr, &mut list) != 0 || list.is_null() {
        return None;
    }
    let n = (*list).num_cameras.max(0) as usize;
    let mut found: Option<(std::ffi::CString, i32, bool)> = None;
    for i in 0..n {
        let id = *(*list).camera_ids.add(i);
        if id.is_null() {
            continue;
        }
        let mut meta: *mut ACameraMetadata = null_mut();
        if ACameraManager_getCameraCharacteristics(mgr, id, &mut meta) != 0 {
            continue;
        }
        let mut e = ACameraMetadata_const_entry {
            tag: 0,
            type_: 0,
            count: 0,
            data: std::ptr::null(),
        };
        let back = ACameraMetadata_getConstEntry(meta, ACAMERA_LENS_FACING, &mut e) == 0
            && e.count > 0
            && *(e.data as *const u8) == ACAMERA_LENS_FACING_BACK;
        let orient = if ACameraMetadata_getConstEntry(meta, ACAMERA_SENSOR_ORIENTATION, &mut e) == 0
            && e.count > 0
        {
            *(e.data as *const i32)
        } else {
            0
        };
        ACameraMetadata_free(meta);
        let better = match &found {
            None => true,
            Some((_, _, b)) => back && !b,
        };
        if better {
            found = Some((CStr::from_ptr(id).to_owned(), orient, back));
        }
    }
    ACameraManager_deleteCameraIdList(list);
    found.map(|(id, o, _)| (id, o))
}

/// A plane of an image: its bytes, row stride and pixel stride (valid
/// until the image is deleted).
unsafe fn plane<'a>(img: *const AImage, p: i32) -> Option<(&'a [u8], usize, usize)> {
    let (mut data, mut len, mut rs, mut ps) = (null_mut(), 0i32, 0i32, 0i32);
    if AImage_getPlaneData(img, p, &mut data, &mut len) != 0 || data.is_null() {
        return None;
    }
    AImage_getPlaneRowStride(img, p, &mut rs);
    AImage_getPlanePixelStride(img, p, &mut ps);
    Some((
        std::slice::from_raw_parts(data, len.max(0) as usize),
        rs.max(0) as usize,
        ps.max(1) as usize,
    ))
}

/// When the image was shot, on the gyroscope's clock (seconds since boot).
/// Camera timestamps are usually on that clock; where they are not (a
/// different time base), the arrival time stands in, and the gyroscope
/// calibration learns the delay (`evobrain_core::ego`).
unsafe fn shot_time(img: *const AImage) -> f64 {
    let now = crate::android_gyro::boot_time();
    let mut ts = 0i64;
    if AImage_getTimestamp(img, &mut ts) == 0 && ts > 0 {
        let t = ts as f64 * 1e-9;
        if (now - t).abs() < 0.5 {
            return t;
        }
    }
    now
}

/// One YUV image to an upright, scaled-down frame. `rot` = clockwise
/// rotation that makes the image upright (0, 90, 180, 270).
unsafe fn convert(img: *mut AImage, rot: i32, seq: u64) -> Option<CamFrame> {
    let (mut w, mut h) = (0i32, 0i32);
    AImage_getWidth(img, &mut w);
    AImage_getHeight(img, &mut h);
    let (w, h) = (w as usize, h as usize);
    let (y, yrs, yps) = plane(img, 0)?;
    let (u, urs, ups) = plane(img, 1)?;
    let (v, vrs, vps) = plane(img, 2)?;
    if w == 0 || h == 0 {
        return None;
    }
    // Size after rotation, then the shrink step.
    let (ow, oh) = if rot % 180 == 0 { (w, h) } else { (h, w) };
    let step = ow.div_ceil(MAX_WIDTH).max(1);
    let (fw, fh) = (ow / step, oh / step);
    let mut rgba = Vec::with_capacity(fw * fh * 4);
    let mut luma = Vec::with_capacity(fw * fh);
    for oy in 0..fh {
        for ox in 0..fw {
            let (rx, ry) = (ox * step, oy * step);
            // Back to sensor coordinates.
            let (sx, sy) = match rot {
                90 => (ry, h - 1 - rx),
                180 => (w - 1 - rx, h - 1 - ry),
                270 => (w - 1 - ry, rx),
                _ => (rx, ry),
            };
            let yy = *y.get(sy * yrs + sx * yps).unwrap_or(&0) as f32;
            let (cx, cy) = (sx / 2, sy / 2);
            let uu = *u.get(cy * urs + cx * ups).unwrap_or(&128) as f32 - 128.0;
            let vv = *v.get(cy * vrs + cx * vps).unwrap_or(&128) as f32 - 128.0;
            let r = (yy + 1.402 * vv).clamp(0.0, 255.0) as u8;
            let g = (yy - 0.344 * uu - 0.714 * vv).clamp(0.0, 255.0) as u8;
            let b = (yy + 1.772 * uu).clamp(0.0, 255.0) as u8;
            rgba.extend_from_slice(&[r, g, b, 255]);
            luma.push(yy as u8);
        }
    }
    Some(CamFrame {
        width: fw,
        height: fh,
        rgba,
        luma,
        seq,
        t: shot_time(img),
    })
}

/// The camera loop (background thread).
pub fn run(
    shared: &Arc<Mutex<super::webcam::Shared>>,
    stop: &Arc<AtomicBool>,
) -> Result<(), CamState> {
    let fail = |what: &str, code: i32| CamState::Failed(format!("{what} (error {code})"));
    unsafe {
        let mgr = ACameraManager_create();
        if mgr.is_null() {
            return Err(CamState::Failed("no camera service".into()));
        }
        let Some((id, orient)) = pick_camera(mgr) else {
            ACameraManager_delete(mgr);
            return Err(CamState::Failed("no camera found".into()));
        };
        // Open, retrying while the permission dialog is up.
        let mut cbs = ACameraDevice_StateCallbacks {
            context: null_mut(),
            on_disconnected: Some(on_device_disconnected),
            on_error: Some(on_device_error),
        };
        let mut dev: *mut ACameraDevice = null_mut();
        let t0 = Instant::now();
        loop {
            let st = ACameraManager_openCamera(mgr, id.as_ptr(), &mut cbs, &mut dev);
            if st == 0 && !dev.is_null() {
                break;
            }
            if stop.load(Ordering::Relaxed) || t0.elapsed() > Duration::from_secs(120) {
                ACameraManager_delete(mgr);
                return Err(fail(
                    "camera not available (allow Camera in the app's permissions)",
                    st,
                ));
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        let (cw, ch) = (640, 480);
        let mut reader: *mut AImageReader = null_mut();
        let st = AImageReader_new(cw, ch, AIMAGE_FORMAT_YUV_420_888, 3, &mut reader);
        if st != 0 {
            ACameraDevice_close(dev);
            ACameraManager_delete(mgr);
            return Err(fail("image reader", st));
        }
        let mut window: *mut ANativeWindow = null_mut();
        AImageReader_getWindow(reader, &mut window);
        let mut container = null_mut();
        let mut output = null_mut();
        let mut target = null_mut();
        let mut request = null_mut();
        let mut session = null_mut();
        let scb = ACameraCaptureSession_stateCallbacks {
            context: null_mut(),
            on_closed: Some(on_session),
            on_ready: Some(on_session),
            on_active: Some(on_session),
        };
        let mut st = ACaptureSessionOutputContainer_create(&mut container);
        if st == 0 {
            st = ACaptureSessionOutput_create(window, &mut output);
        }
        if st == 0 {
            st = ACaptureSessionOutputContainer_add(container, output);
        }
        if st == 0 {
            st = ACameraOutputTarget_create(window, &mut target);
        }
        if st == 0 {
            st = ACameraDevice_createCaptureRequest(dev, TEMPLATE_PREVIEW, &mut request);
        }
        if st == 0 {
            st = ACaptureRequest_addTarget(request, target);
        }
        if st == 0 {
            st = ACameraDevice_createCaptureSession(dev, container, &scb, &mut session);
        }
        if st == 0 {
            st = ACameraCaptureSession_setRepeatingRequest(
                session,
                null_mut(),
                1,
                &mut request,
                null_mut(),
            );
        }
        let result = if st != 0 {
            Err(fail("starting the camera", st))
        } else {
            if let Ok(mut g) = shared.lock() {
                g.state = CamState::Running;
            }
            let mut seq = 0u64;
            let mut t_last = Instant::now();
            while !stop.load(Ordering::Relaxed) {
                let mut img: *mut AImage = null_mut();
                if AImageReader_acquireLatestImage(reader, &mut img) == 0 && !img.is_null() {
                    seq += 1;
                    let frame = convert(img, orient, seq);
                    AImage_delete(img);
                    if let Some(frame) = frame {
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
                } else {
                    std::thread::sleep(Duration::from_millis(8));
                }
            }
            Ok(())
        };
        if !session.is_null() {
            ACameraCaptureSession_close(session);
        }
        if !request.is_null() {
            ACaptureRequest_free(request);
        }
        if !target.is_null() {
            ACameraOutputTarget_free(target);
        }
        if !output.is_null() {
            ACaptureSessionOutput_free(output);
        }
        if !container.is_null() {
            ACaptureSessionOutputContainer_free(container);
        }
        ACameraDevice_close(dev);
        AImageReader_delete(reader);
        ACameraManager_delete(mgr);
        result
    }
}
