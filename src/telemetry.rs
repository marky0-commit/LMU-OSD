use std::{
    collections::VecDeque,
    mem::offset_of,
    sync::{
        atomic::{AtomicI32, AtomicIsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use windows::{
    core::w,
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM},
        System::{
            Memory::{
                MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, FILE_MAP_READ, FILE_MAP_WRITE,
                MEMORY_MAPPED_VIEW_ADDRESS,
            },
            Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE},
        },
        UI::WindowsAndMessaging::{IsWindow, PostMessageW, WM_APP},
    },
};

pub const WM_APP_DATA: u32 = WM_APP + 1;

const MAPPING_SIZE: usize = 324_820;
const TELEMETRY_OFFSET: usize = 128_464; // active u8, player_index u8, player_present u8, pad u8
const VEHICLE_SIZE: usize = 1_888;
const MAX_VEHICLES: usize = 104;
pub const HISTORY: usize = 300; // ~5 s @ 60 Hz

/// Player vehicle: only the fields the overlay reads, with opaque padding for the rest.
/// abs_active @746 = ABS actively modulating now; ABS assist setting is @756.
#[repr(C, packed(4))]
#[derive(Clone, Copy)]
struct Vehicle {
    _unused0: [u8; 12],       // 0..12 (id, delta_time)
    elapsed: f64,             // 12: game time, trace x-axis
    _unused1: [u8; 164],      // 20..184 (lap, names, pos)
    local_vel: [f64; 3],      // 184
    _unused2: [u8; 144],      // 208..352 (accel, ori, rot)
    gear: i32,                // 352: -1 R, 0 N, 1.. forward
    engine_rpm: f64,          // 356: mEngineRPM
    _unused3: [u8; 24],       // 364..388 (temps, clutch_rpm)
    unfiltered_throttle: f64,     // 388
    unfiltered_brake: f64,        // 396
    unfiltered_steering: f64,     // 404: raw driver steering -1..1 (zero game-filter lag)
    unfiltered_clutch: f64,       // 412: torn-read sanity check only
    filtered_throttle: f64,       // 420: TC-applied throttle 0..1
    filtered_brake: f64,          // 428: ABS-applied brake 0..1
    _unused5: [u8; 8],            // 436..444 (filtered steering)
    _unused6a: [u8; 8],           // 444..452 (filtered clutch)
    steering_shaft_torque: f64,   // 452: steering shaft torque (Nm)
    _unused6a2: [u8; 72],         // 460..532 (wheels/misc)
    engine_max_rpm: f64,          // 532: rF2 mEngineMaxRPM
    _unused6b: [u8; 64],          // 540..604
    speed_limiter: u8,            // 604: rF2 mSpeedLimiter (0=off, 1=pit limiter active)
    _unused6b2: [u8; 87],         // 605..692
    physical_steering_range: f32, // 692: rF2 mPhysicalSteeringWheelRange (deg; 0 on some GT3)
    _unused6c: [u8; 50],          // 696..746
    abs_active: u8,               // 746
    _unused7: [u8; 1_141],        // 747..1888
}

const _: () = assert!(offset_of!(Vehicle, elapsed) == 12);
const _: () = assert!(offset_of!(Vehicle, local_vel) == 184);
const _: () = assert!(offset_of!(Vehicle, gear) == 352);
const _: () = assert!(offset_of!(Vehicle, engine_rpm) == 356);
const _: () = assert!(offset_of!(Vehicle, unfiltered_throttle) == 388);
const _: () = assert!(offset_of!(Vehicle, unfiltered_brake) == 396);
const _: () = assert!(offset_of!(Vehicle, unfiltered_steering) == 404);
const _: () = assert!(offset_of!(Vehicle, unfiltered_clutch) == 412);
const _: () = assert!(offset_of!(Vehicle, filtered_throttle) == 420);
const _: () = assert!(offset_of!(Vehicle, filtered_brake) == 428);
const _: () = assert!(offset_of!(Vehicle, steering_shaft_torque) == 452);
const _: () = assert!(offset_of!(Vehicle, engine_max_rpm) == 532);
const _: () = assert!(offset_of!(Vehicle, speed_limiter) == 604);
const _: () = assert!(offset_of!(Vehicle, physical_steering_range) == 692);
const _: () = assert!(offset_of!(Vehicle, abs_active) == 746);
const _: () = assert!(std::mem::size_of::<Vehicle>() == VEHICLE_SIZE);

#[derive(Clone, Copy, Default)]
pub struct Sample {
    pub throttle: f32,
    pub brake: f32,
    pub filtered_throttle: f32,
    pub filtered_brake: f32,
    pub steering: f32,
    pub steer_range_deg: f32, // sanitized car lock-to-lock deg; 0 = missing (use config fallback)
    pub ffb_clipping: bool,   // |steering_shaft_torque| >= 12 Nm
    pub speed_limiter: bool,  // pit speed limiter active
    pub abs_active: bool,
    pub gear: i32,
    pub speed_kph: f32,
    pub rpm: f32,
    pub max_rpm: f32, // sanitized telemetry max RPM; 0 = missing/invalid (learned fallback)
    pub elapsed_bits: u64,
    pub t: f32, // game elapsed seconds, trace x-axis
}

impl Sample {
    /// Active (throttle, brake) pair: raw driver input or TC/ABS-filtered pedals.
    pub fn pedals(&self, filtered: bool) -> (f32, f32) {
        if filtered { (self.filtered_throttle, self.filtered_brake) } else { (self.throttle, self.brake) }
    }
}

#[derive(Default)]
pub struct Shared {
    pub history: VecDeque<Sample>,
    pub latest: Option<Sample>,
    pub connected: bool,
    pub learned_peak_rpm: f32, // max RPM seen just before a forward upshift; 0 = none yet
}

fn pedal(v: f64) -> f32 {
    if v.is_finite() { v.clamp(0.0, 1.0) as f32 } else { 0.0 }
}
fn steer(v: f64) -> f32 {
    if v.is_finite() { v.clamp(-1.0, 1.0) as f32 } else { 0.0 }
}

/// Car max RPM from telemetry: finite and plausible (1,000-30,000); else 0 = unknown.
pub fn sane_max_rpm(v: f64) -> f32 {
    if v.is_finite() && (1_000.0..=30_000.0).contains(&v) { v as f32 } else { 0.0 }
}

/// Learned fallback: record RPM just before each forward-gear upshift; peak = shift RPM.
pub fn update_learned_peak(peak: f32, prev: Option<&Sample>, cur: &Sample) -> f32 {
    match prev {
        Some(p) if p.gear >= 1 && cur.gear > p.gear && p.rpm > 0.0 => peak.max(p.rpm),
        _ => peak,
    }
}

/// Effective max RPM: telemetry value if valid, else learned shift-RPM peak (0 = no warning yet).
pub fn effective_max_rpm(car_max: f32, learned_peak: f32) -> f32 {
    if car_max > 0.0 { car_max } else { learned_peak.max(0.0) }
}

/// Warning zone: forward gears only, >= 95% of max RPM; returns RPM bar fill fraction (0..1).
pub fn shift_fill(connected: bool, gear: i32, rpm: f32, max_rpm: f32) -> Option<f32> {
    if !connected || gear < 1 || max_rpm <= 0.0 || !rpm.is_finite() {
        return None;
    }
    let frac = rpm / max_rpm;
    (frac >= 0.95).then(|| frac.clamp(0.0, 1.0))
}

/// Car steering lock-to-lock range from telemetry: finite and plausible (180-1080 deg); else 0.
pub fn sane_steer_range(v: f32) -> f32 {
    if v.is_finite() && (180.0..=1_080.0).contains(&v) { v } else { 0.0 }
}

/// Effective steering range (deg): telemetry car lock when valid, else user fallback setting.
pub fn effective_steer_range(car_deg: f32, fallback_deg: u32) -> f32 {
    if car_deg > 0.0 { car_deg } else { fallback_deg.clamp(180, 900) as f32 }
}

/// Wheel rotation angle in radians from normalized steering (-1..1) and lock-to-lock degrees.
pub fn steering_rad(steering: f32, range_deg: f32) -> f32 {
    steering * (range_deg * 0.5).to_radians()
}

/// FFB clipping threshold (Nm): flags heavy torque saturation near/above 12 Nm.
pub fn is_ffb_clipping(torque_nm: f64) -> bool {
    torque_nm.is_finite() && torque_nm.abs() >= 12.0
}

/// Adaptive repaint: 30fps only while visible telemetry changes; steady = 15fps.
/// Epsilons ignore sub-pixel/format noise so a parked car settles. RPM included for the shift bar.
pub fn telemetry_changed(a: &Sample, b: &Sample) -> bool {
    (a.throttle - b.throttle).abs() > 0.002
        || (a.brake - b.brake).abs() > 0.002
        || (a.filtered_throttle - b.filtered_throttle).abs() > 0.002
        || (a.filtered_brake - b.filtered_brake).abs() > 0.002
        || (a.steering - b.steering).abs() > 0.002
        || (a.steer_range_deg - b.steer_range_deg).abs() > 0.5
        || a.ffb_clipping != b.ffb_clipping
        || a.speed_limiter != b.speed_limiter
        || a.gear != b.gear
        || (a.speed_kph - b.speed_kph).abs() > 0.05
        || a.abs_active != b.abs_active
        || (a.rpm - b.rpm).abs() > 25.0
        || (a.max_rpm - b.max_rpm).abs() > 0.5
}

struct Mapping {
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    lock_view: MEMORY_MAPPED_VIEW_ADDRESS,
    lock_event: Option<HANDLE>,
    handle: HANDLE,
    lock_handle: Option<HANDLE>,
}

impl Mapping {
    fn open() -> Option<Self> {
        unsafe {
            let handle = OpenFileMappingW(FILE_MAP_READ.0, false, w!("LMU_Data")).ok()?;
            let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, MAPPING_SIZE);
            if view.Value.is_null() {
                let _ = CloseHandle(handle);
                return None;
            }
            let (lock_handle, lock_view) = match OpenFileMappingW(FILE_MAP_WRITE.0, false, w!("LMU_SharedMemoryLockData")) {
                Ok(lh) => {
                    let lv = MapViewOfFile(lh, FILE_MAP_WRITE, 0, 0, 8);
                    if lv.Value.is_null() {
                        let _ = CloseHandle(lh);
                        (None, MEMORY_MAPPED_VIEW_ADDRESS { Value: std::ptr::null_mut() })
                    } else {
                        (Some(lh), lv)
                    }
                }
                Err(_) => (None, MEMORY_MAPPED_VIEW_ADDRESS { Value: std::ptr::null_mut() }),
            };
            let lock_event = OpenEventW(EVENT_MODIFY_STATE, false, w!("LMU_SharedMemoryLockEvent")).ok();
            Some(Self { view, lock_view, lock_event, handle, lock_handle })
        }
    }

    fn try_open_lock(&mut self) {
        if !self.lock_view.Value.is_null() {
            return;
        }
        unsafe {
            let Ok(h) = OpenFileMappingW(FILE_MAP_WRITE.0, false, w!("LMU_SharedMemoryLockData")) else { return };
            let v = MapViewOfFile(h, FILE_MAP_WRITE, 0, 0, 8);
            if v.Value.is_null() {
                let _ = CloseHandle(h);
                return;
            }
            self.lock_handle = Some(h);
            self.lock_view = v;
            if self.lock_event.is_none() {
                self.lock_event = OpenEventW(EVENT_MODIFY_STATE, false, w!("LMU_SharedMemoryLockEvent")).ok();
            }
        }
    }

    fn source_alive(&self) -> bool {
        let w = unsafe { self.view.Value.cast::<u8>().add(72).cast::<u64>().read_unaligned() };
        w == 0 || unsafe { IsWindow(HWND(w as *mut _)).as_bool() }
    }

    /// Copy player vehicle under SDK spin-lock (waiters @+0, busy @+4).
    /// If lock mapping is missing, read unlocked; reader retries opening it each poll.
    fn read_player(&self) -> Option<Vehicle> {
        unsafe {
            let base = self.view.Value.cast::<u8>();
            let (waiters, busy) = if self.lock_view.Value.is_null() {
                (None, None)
            } else {
                (
                    Some(&*self.lock_view.Value.cast::<AtomicI32>()),
                    Some(&*self.lock_view.Value.cast::<u8>().add(4).cast::<AtomicI32>()),
                )
            };
            let mut locked = false;
            if let Some(busy) = &busy {
                for _ in 0..5000 {
                    if busy.compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
                        locked = true;
                        break;
                    }
                    std::hint::spin_loop();
                }
                if !locked {
                    return None;
                }
            }
            let active = *base.add(TELEMETRY_OFFSET) as usize;
            let idx = *base.add(TELEMETRY_OFFSET + 1) as usize;
            let present = *base.add(TELEMETRY_OFFSET + 2);
            let out = if present != 0 && idx < active.min(MAX_VEHICLES) {
                Some(
                    base.add(TELEMETRY_OFFSET + 4 + idx * VEHICLE_SIZE)
                        .cast::<Vehicle>()
                        .read_unaligned(),
                )
            } else {
                None
            };
            if locked {
                busy.unwrap().store(0, Ordering::SeqCst);
                if waiters.unwrap().load(Ordering::SeqCst) > 0 {
                    if let Some(ev) = self.lock_event {
                        let _ = SetEvent(ev);
                    }
                }
            }
            out
        }
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.view);
            let _ = CloseHandle(self.handle);
            if !self.lock_view.Value.is_null() {
                let _ = UnmapViewOfFile(self.lock_view);
            }
            if let Some(lh) = self.lock_handle {
                let _ = CloseHandle(lh);
            }
            if let Some(ev) = self.lock_event {
                let _ = CloseHandle(ev);
            }
        }
    }
}

pub fn reader(shared: Arc<Mutex<Shared>>, pill_hwnd: &'static AtomicIsize) {
    let wake = || {
        let h = pill_hwnd.load(Ordering::Relaxed);
        if h != 0 {
            let _ = unsafe { PostMessageW(HWND(h as *mut _), WM_APP_DATA, WPARAM(0), LPARAM(0)) };
        }
    };
    let mut last_elapsed: Option<u64> = None;
    loop {
        let Some(mut map) = Mapping::open() else {
            shared.lock().unwrap().connected = false;
            std::thread::sleep(Duration::from_millis(500));
            continue;
        };
        let mut ticks = 0u32;
        let mut none_streak = 0u32;
        loop {
            if map.lock_view.Value.is_null() {
                map.try_open_lock();
            }
            match map.read_player() {
                Some(v) => {
                    let bits = v.elapsed.to_bits();
                    let et = v.elapsed;
                    let lv = v.local_vel;
                    none_streak = 0;
                    let (ut, ub, uc, us, ft, fb, gr) = (
                        v.unfiltered_throttle,
                        v.unfiltered_brake,
                        v.unfiltered_clutch,
                        v.unfiltered_steering,
                        v.filtered_throttle,
                        v.filtered_brake,
                        v.gear,
                    );
                    let valid = (-0.1..=1.1).contains(&ut)
                        && (-0.1..=1.1).contains(&ub)
                        && (-0.1..=1.1).contains(&uc)
                        && (-1.1..=1.1).contains(&us)
                        && (-0.1..=1.1).contains(&ft)
                        && (-0.1..=1.1).contains(&fb)
                        && (-1..=15).contains(&gr)
                        && et.is_finite()
                        && et >= 0.0;
                    if valid {
                        let s = Sample {
                            throttle: pedal(ut),
                            brake: pedal(ub),
                            filtered_throttle: pedal(ft),
                            filtered_brake: pedal(fb),
                            steering: steer(us),
                            steer_range_deg: sane_steer_range(v.physical_steering_range),
                            ffb_clipping: is_ffb_clipping(v.steering_shaft_torque),
                            speed_limiter: v.speed_limiter != 0,
                            abs_active: v.abs_active != 0,
                            gear: v.gear,
                            rpm: if v.engine_rpm.is_finite() { v.engine_rpm.clamp(0.0, 40_000.0) as f32 } else { 0.0 },
                            max_rpm: sane_max_rpm(v.engine_max_rpm),
                            elapsed_bits: bits,
                            t: if et.is_finite() { et as f32 } else { 0.0 },
                            speed_kph: {
                                let m = (lv[0] * lv[0] + lv[1] * lv[1] + lv[2] * lv[2]).sqrt() * 3.6;
                                if m.is_finite() { m.clamp(0.0, 999.0) as f32 } else { 0.0 }
                            },
                        };
                        let mut g = shared.lock().unwrap();
                        let was_connected = g.connected;
                        g.connected = true;
                        let advanced = last_elapsed != Some(bits);
                        if advanced {
                            if last_elapsed.map(f64::from_bits).is_some_and(|p| et < p) {
                                g.history.clear(); // session restarted: elapsed went backwards
                                g.learned_peak_rpm = 0.0;
                            }
                            let peak = update_learned_peak(g.learned_peak_rpm, g.history.back(), &s);
                            g.learned_peak_rpm = peak;
                            last_elapsed = Some(bits);
                            g.history.push_back(s);
                            if g.history.len() > HISTORY {
                                g.history.pop_front();
                            }
                        }
                        g.latest = Some(s);
                        drop(g);
                        if !was_connected || (advanced && ticks.is_multiple_of(2)) {
                            wake();
                        }
                    }
                }
                None => {
                    none_streak += 1;
                    if none_streak > 30 {
                        let mut g = shared.lock().unwrap();
                        let was = g.connected;
                        g.connected = false;
                        drop(g);
                        if was {
                            wake();
                        }
                    }
                }
            }
            ticks += 1;
            if ticks.is_multiple_of(60) && !map.source_alive() {
                break;
            }
            std::thread::sleep(Duration::from_millis(16));
        }
        {
            let mut g = shared.lock().unwrap();
            g.connected = false;
            g.latest = None;
            g.history.clear();
            g.learned_peak_rpm = 0.0;
        }
        last_elapsed = None;
        wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_indicator_threshold_and_sanity() {
        assert_eq!(sane_max_rpm(8000.0), 8000.0);
        assert_eq!(sane_max_rpm(1_000.0), 1_000.0);
        assert_eq!(sane_max_rpm(30_000.0), 30_000.0);
        assert_eq!(sane_max_rpm(999.0), 0.0);
        assert_eq!(sane_max_rpm(30_001.0), 0.0);
        assert_eq!(sane_max_rpm(f64::NAN), 0.0);
        assert_eq!(sane_max_rpm(f64::INFINITY), 0.0);
        assert_eq!(sane_max_rpm(0.0), 0.0);
        assert_eq!(effective_max_rpm(8000.0, 7000.0), 8000.0);
        assert_eq!(effective_max_rpm(0.0, 7000.0), 7000.0);
        assert_eq!(effective_max_rpm(0.0, 0.0), 0.0);
        assert_eq!(shift_fill(true, 3, 7599.0, 8000.0), None);
        let fill = shift_fill(true, 3, 7600.0, 8000.0).unwrap();
        assert!((fill - 0.95).abs() < 1e-6);
        assert_eq!(shift_fill(true, 3, 8000.0, 8000.0), Some(1.0));
        assert_eq!(shift_fill(true, 3, 8500.0, 8000.0), Some(1.0));
        assert_eq!(shift_fill(true, 0, 8000.0, 8000.0), None);
        assert_eq!(shift_fill(true, -1, 8000.0, 8000.0), None);
        assert_eq!(shift_fill(false, 3, 8000.0, 8000.0), None);
        assert_eq!(shift_fill(true, 3, 7600.0, 0.0), None);
    }

    #[test]
    fn learned_peak_records_rpm_before_forward_upshift() {
        let mk = |gear: i32, rpm: f32| Sample { gear, rpm, ..Default::default() };
        assert_eq!(update_learned_peak(0.0, Some(&mk(1, 6800.0)), &mk(2, 4200.0)), 6800.0);
        assert_eq!(update_learned_peak(6800.0, Some(&mk(2, 7100.0)), &mk(3, 4500.0)), 7100.0);
        assert_eq!(update_learned_peak(7100.0, Some(&mk(3, 6500.0)), &mk(4, 4200.0)), 7100.0);
        assert_eq!(update_learned_peak(7100.0, Some(&mk(4, 7200.0)), &mk(3, 5000.0)), 7100.0);
        assert_eq!(update_learned_peak(0.0, Some(&mk(0, 5000.0)), &mk(1, 3000.0)), 0.0);
        assert_eq!(update_learned_peak(0.0, Some(&mk(-1, 5000.0)), &mk(0, 2000.0)), 0.0);
        assert_eq!(update_learned_peak(0.0, None, &mk(1, 3000.0)), 0.0);
        assert_eq!(update_learned_peak(0.0, Some(&mk(1, 0.0)), &mk(2, 4000.0)), 0.0);
        let max = effective_max_rpm(0.0, 7000.0);
        assert_eq!(shift_fill(true, 3, 6649.0, max), None);
        assert!(shift_fill(true, 3, 6650.0, max).is_some());
    }

    #[test]
    fn steering_range_auto_and_fallback_math() {
        assert_eq!(sane_steer_range(480.0), 480.0);
        assert_eq!(sane_steer_range(180.0), 180.0);
        assert_eq!(sane_steer_range(1080.0), 1080.0);
        assert_eq!(sane_steer_range(0.0), 0.0);
        assert_eq!(sane_steer_range(179.0), 0.0);
        assert_eq!(sane_steer_range(1081.0), 0.0);
        assert_eq!(sane_steer_range(f32::NAN), 0.0);
        // telemetry car range wins; 0 falls back to user setting
        assert_eq!(effective_steer_range(450.0, 540), 450.0);
        assert_eq!(effective_steer_range(0.0, 540), 540.0);
        // full lock (+1.0) at 540 deg = +270 deg = 1.5*PI rad
        assert!((steering_rad(1.0, 540.0) - 270.0f32.to_radians()).abs() < 1e-5);
        assert!((steering_rad(-0.5, 360.0) - (-90.0f32).to_radians()).abs() < 1e-5);
    }

    #[test]
    fn sample_pedals_selects_filtered_or_unfiltered() {
        let s = Sample { throttle: 1.0, brake: 0.9, filtered_throttle: 0.6, filtered_brake: 0.7, ..Default::default() };
        assert_eq!(s.pedals(false), (1.0, 0.9));
        assert_eq!(s.pedals(true), (0.6, 0.7));
    }

    #[test]
    fn ffb_clip_detects_high_torque() {
        assert!(!is_ffb_clipping(0.0));
        assert!(!is_ffb_clipping(11.9));
        assert!(!is_ffb_clipping(-11.9));
        assert!(is_ffb_clipping(12.0));
        assert!(is_ffb_clipping(-12.5));
        assert!(!is_ffb_clipping(f64::NAN));
        assert!(!is_ffb_clipping(f64::INFINITY));
    }

    #[test]
    fn adaptive_fps_detects_visible_telemetry_changes() {
        let base = Sample { throttle: 0.5, brake: 0.2, steering: -0.1, abs_active: false, gear: 3, speed_kph: 120.0, rpm: 6000.0, max_rpm: 8000.0, ..Default::default() };
        assert!(!telemetry_changed(&base, &base));
        let mut b = base;
        b.throttle += 0.001;
        b.speed_kph += 0.04;
        b.rpm += 20.0;
        assert!(!telemetry_changed(&base, &b));
        for f in [
            (|s: &mut Sample| s.throttle += 0.01) as fn(&mut Sample),
            |s| s.brake += 0.01,
            |s| s.steering += 0.01,
            |s| s.gear += 1,
            |s| s.speed_kph += 0.1,
            |s| s.abs_active = true,
            |s| s.rpm += 30.0,
            |s| s.max_rpm += 1.0,
        ] {
            let mut c = base;
            f(&mut c);
            assert!(telemetry_changed(&base, &c));
        }
    }
}
