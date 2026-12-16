//! The phone's gyroscope on Android, through the NDK's sensor API
//! (libandroid): no Java code, no permission needed.
//!
//! A background thread with its own looper reads the gyroscope at about
//! 200 Hz while the camera runs, and hands each reading (time since boot,
//! turn rates in rad/s about the phone's x, y and z axes) to the camera's
//! shared state. The camera eye uses them to undo the phone's own turn
//! before the motion cells (`evobrain_core::ego`), and learns the axis,
//! sign, scale and clock delay from the camera itself.
#![allow(non_camel_case_types, non_snake_case)]

use super::webcam::{push_gyro, Shared};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[repr(C)]
pub struct ASensorManager(c_void);
#[repr(C)]
pub struct ASensor(c_void);
#[repr(C)]
pub struct ASensorEventQueue(c_void);
#[repr(C)]
pub struct ALooper(c_void);

/// `ASensorEvent` (android/sensor.h): 104 bytes.
#[repr(C)]
#[derive(Clone, Copy)]
struct ASensorEvent {
    version: i32,
    sensor: i32,
    type_: i32,
    reserved0: i32,
    /// Nanoseconds, `elapsedRealtimeNanos` (CLOCK_BOOTTIME).
    timestamp: i64,
    data: [f32; 16],
    flags: u32,
    reserved1: [i32; 3],
}

const ASENSOR_TYPE_GYROSCOPE: i32 = 4;
const ALOOPER_PREPARE_ALLOW_NON_CALLBACKS: i32 = 1;
const LOOPER_ID: i32 = 3;

#[repr(C)]
struct timespec {
    tv_sec: i64,
    tv_nsec: i64,
}
const CLOCK_BOOTTIME: i32 = 7;

extern "C" {
    fn clock_gettime(clk: i32, ts: *mut timespec) -> i32;
}

#[link(name = "android")]
extern "C" {
    fn ASensorManager_getInstanceForPackage(package: *const u8) -> *mut ASensorManager;
    fn ASensorManager_getDefaultSensor(m: *mut ASensorManager, type_: i32) -> *const ASensor;
    fn ASensorManager_createEventQueue(
        m: *mut ASensorManager,
        looper: *mut ALooper,
        ident: i32,
        callback: *mut c_void,
        data: *mut c_void,
    ) -> *mut ASensorEventQueue;
    fn ASensorManager_destroyEventQueue(m: *mut ASensorManager, q: *mut ASensorEventQueue) -> i32;
    fn ASensorEventQueue_enableSensor(q: *mut ASensorEventQueue, s: *const ASensor) -> i32;
    fn ASensorEventQueue_disableSensor(q: *mut ASensorEventQueue, s: *const ASensor) -> i32;
    fn ASensorEventQueue_setEventRate(
        q: *mut ASensorEventQueue,
        s: *const ASensor,
        usec: i32,
    ) -> i32;
    fn ASensorEventQueue_getEvents(
        q: *mut ASensorEventQueue,
        events: *mut ASensorEvent,
        count: usize,
    ) -> isize;
    fn ALooper_prepare(opts: i32) -> *mut ALooper;
    fn ALooper_pollOnce(
        timeout_ms: i32,
        out_fd: *mut i32,
        out_events: *mut i32,
        out_data: *mut *mut c_void,
    ) -> i32;
}

/// Seconds since boot (CLOCK_BOOTTIME), the gyroscope's clock.
pub fn boot_time() -> f64 {
    let mut ts = timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe {
        clock_gettime(CLOCK_BOOTTIME, &mut ts);
    }
    ts.tv_sec as f64 + ts.tv_nsec as f64 * 1e-9
}

/// Read the gyroscope until `stop` (silently does nothing without one).
pub fn start(shared: Arc<Mutex<Shared>>, stop: Arc<AtomicBool>) {
    std::thread::spawn(move || unsafe {
        let mgr = ASensorManager_getInstanceForPackage(b"com.axeldinh.evobrain\0".as_ptr());
        if mgr.is_null() {
            return;
        }
        let gyro = ASensorManager_getDefaultSensor(mgr, ASENSOR_TYPE_GYROSCOPE);
        if gyro.is_null() {
            return;
        }
        let looper = ALooper_prepare(ALOOPER_PREPARE_ALLOW_NON_CALLBACKS);
        let queue = ASensorManager_createEventQueue(mgr, looper, LOOPER_ID, null_mut(), null_mut());
        if queue.is_null() {
            return;
        }
        if ASensorEventQueue_enableSensor(queue, gyro) < 0 {
            ASensorManager_destroyEventQueue(mgr, queue);
            return;
        }
        ASensorEventQueue_setEventRate(queue, gyro, 5_000);
        let mut events = [ASensorEvent {
            version: 0,
            sensor: 0,
            type_: 0,
            reserved0: 0,
            timestamp: 0,
            data: [0.0; 16],
            flags: 0,
            reserved1: [0; 3],
        }; 32];
        while !stop.load(Ordering::Relaxed) {
            ALooper_pollOnce(100, null_mut(), null_mut(), null_mut());
            loop {
                let n = ASensorEventQueue_getEvents(queue, events.as_mut_ptr(), events.len());
                if n <= 0 {
                    break;
                }
                for e in &events[..n as usize] {
                    if e.type_ == ASENSOR_TYPE_GYROSCOPE {
                        push_gyro(
                            &shared,
                            e.timestamp as f64 * 1e-9,
                            [e.data[0], e.data[1], e.data[2]],
                        );
                    }
                }
            }
        }
        ASensorEventQueue_disableSensor(queue, gyro);
        ASensorManager_destroyEventQueue(mgr, queue);
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn sensor_event_is_104_bytes() {
        assert_eq!(std::mem::size_of::<super::ASensorEvent>(), 104);
    }
}
