//! The tuner in the firmware: a task that feeds [`Tuner`] one [`Sample`]
//! a second and makes its moves.
//!
//! A move goes to the board's settings in RAM, not to the config: the
//! board's frequency and voltage become the tuner's point (and stay so
//! when the settings are loaded again, see [`point`]), and the chip trims
//! the power task hands to the ramp become the tuner's (see [`trims`]).
//! The power task applies them as it applies a saved setting: the voltage
//! before a higher clock and after a lower one, nothing while a hardware
//! error is set. The manual settings stay as they were and come back with
//! `Manual`.
//!
//! The mode is `tune_mode` in the config (`tuneMode` in the settings), the
//! lock the tuner found `tune_lock` (see [`encode_saved`]), so a reboot
//! resumes the watch instead of searching again. `tuneRestart` forgets the
//! lock and searches again.

use core::ffi::{c_int, c_void, CStr};
use std::sync::Mutex;
use std::time::Duration;

use super::{decode_saved, encode_saved, Board, Mode, Move, Point, Sample, Saved, Status, Tuner};
use crate::config;
use crate::log::log;

const TAG: &CStr = c"tuner";

/// The tuner's state for the hooks and the API.
struct Shared {
    /// The move in force while a mode other than `Manual` runs.
    current: Option<Move>,
    status: Option<Status>,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared {
    current: None,
    status: None,
});

fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The tuner's point (whole MHz, mV), while it runs: the board takes it
/// over the manual frequency and voltage.
pub fn point() -> Option<(u16, u16)> {
    shared()
        .current
        .as_ref()
        .map(|m| (m.point.mhz.round() as u16, m.point.mv))
}

/// The tuner's chip trims, while it runs.
pub fn trims() -> Option<Vec<i16>> {
    shared().current.as_ref().map(|m| m.trims.clone())
}

/// What the tuner is doing (None: `Manual`).
pub fn status() -> Option<Status> {
    shared().status.clone()
}

/// The mode in the config.
pub fn mode() -> Mode {
    Mode::from_code(config::get_u16(b"tune_mode", 0) as u8).unwrap_or_default()
}

/// Changed by `tuneRestart`: a new search.
fn generation() -> u16 {
    config::get_u16(b"tune_gen", 0)
}

fn saved() -> Option<Saved> {
    let v = config::get_str(b"tune_lock")?;
    decode_saved(crate::util::cutil::until_nul(&v))
}

/// The board as the tuner sees it.
fn board() -> Board {
    let b = crate::board::api::info();
    let defaults = Point {
        mhz: b.default_frequency as f32,
        mv: b.default_voltage_mv as u16,
    };
    // Max starts at the manual setting, or the defaults if those are higher
    let manual = Point {
        mhz: config::get_u16(b"asicfrequency", b.default_frequency as u16) as f32,
        mv: config::get_u16(b"asicvoltage", b.default_voltage_mv as u16),
    };
    let start = if manual.mhz > defaults.mhz {
        Point {
            mhz: manual.mhz.min(b.abs_max_frequency as f32),
            mv: manual
                .mv
                .clamp(b.abs_min_voltage_mv as u16, b.abs_max_voltage_mv as u16),
        }
    } else {
        defaults
    };
    let overheat = crate::config::cfg::fan_overheat_temp(0) as f32;
    let pid = b.pid[0].target_temp as f32;
    // the PID holds the chips at its target while the fans have room: past
    // a few degrees over it they ran out
    let chip_hot_c = if pid > 0.0 {
        (pid + 5.0).min(overheat - 3.0)
    } else {
        overheat - 3.0
    };
    let vr_cut = (crate::config::cfg::fan_overheat_temp(1) as f32).min(if b.vr_max_temp > 0.0 {
        b.vr_max_temp
    } else {
        f32::MAX
    });
    Board {
        defaults,
        start,
        max_mhz: b.abs_max_frequency as f32,
        min_mv: b.abs_min_voltage_mv as u16,
        max_mv: b.abs_max_voltage_mv as u16,
        chip_hot_c,
        // only a PID that runs holds the chips at its target
        fan_target_c: if b.fan_mode[0] == crate::power::fan_control::MODE_PID as c_int {
            pid.max(0.0)
        } else {
            0.0
        },
        vr_hot_c: vr_cut - 3.0,
        max_pin_w: b.max_pin,
        min_vin: b.min_vin,
        ghs_per_mhz: f64::from(crate::http::sources::small_core_count()) / 1000.0,
        chips: b.asic_count.max(0) as usize,
    }
}

/// The readings of this second (None while the chips are not mining).
fn sample<'a>(
    now_ms: u64,
    ghs: &'a mut Vec<f64>,
    err: &'a mut Vec<f64>,
    chips: usize,
) -> (Sample<'a>, bool) {
    use crate::mining::hashrate::api as hr;
    use crate::power::mgmt;
    ghs.clear();
    err.clear();
    for i in 0..chips as c_int {
        ghs.push(f64::from(hr::hashrate_monitor_chip(i)));
        err.push(f64::from(hr::hashrate_monitor_chip_errors(i)));
    }
    let (ghs, err): (&'a Vec<f64>, &'a Vec<f64>) = (ghs, err);
    let running = crate::mining::pause::state() == crate::mining::pause::State::Running
        && !mgmt::is_shutdown()
        && crate::system::error().0 == 0;
    let some = |v: f32| (v > 0.0).then_some(v);
    let fans = crate::board::api::info().num_fans.clamp(0, 2);
    let fan = (0..fans)
        .map(|ch| f32::from(mgmt::fan_get(ch, 1)))
        .fold(None, |a: Option<f32>, f| Some(a.map_or(f, |a| a.max(f))));
    let s = Sample {
        now_ms,
        working: running && ghs.iter().sum::<f64>() > 0.0,
        chip_c: some(mgmt::get(3)),
        // a board without a regulator sensor reads 0: nothing to hold
        vr_c: Some(mgmt::get(4).max(0.0)),
        pin_w: some(mgmt::get(0)),
        chip_w: None,
        vin: some(mgmt::get(1)),
        fan_pct: fan,
        chip_ghs: ghs,
        chip_err_ghs: err,
    };
    (s, running)
}

/// Puts a move in force: the board's frequency and voltage (the power task
/// applies them), the trims through the power task's next cycle.
fn apply(m: &Move) {
    shared().current = Some(m.clone());
    if let Some(b) = crate::board::get() {
        b.set_tuned_point(m.point.mhz.round() as u16, m.point.mv);
    }
}

fn log_move(m: &Move, why: &str) {
    log!(
        Info,
        TAG,
        "{why}: {} MHz {} mV, trims {:?}",
        crate::util::cutil::fixed(m.point.mhz as f64, 1),
        m.point.mv,
        m.trims
    );
}

/// The task loop; never returns.
fn run() -> ! {
    // the pools and the hashrate settle first
    std::thread::sleep(Duration::from_secs(30));
    let start = std::time::Instant::now();
    let mut tuner: Option<Tuner> = None;
    let mut seen: Option<(Mode, u16)> = None;
    let mut was_running = true;
    let mut last_saved: Option<Saved> = None;
    let mut last_phase = "";
    let (mut ghs, mut err) = (Vec::new(), Vec::new());
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let now_ms = start.elapsed().as_millis() as u64;
        let want = (mode(), generation());
        if seen != Some(want) {
            let m = want.0;
            // tuneRestart has already cleared the lock in the config
            last_saved = saved();
            seen = Some(want);
            if m == Mode::Manual {
                tuner = None;
                {
                    let mut s = shared();
                    s.current = None;
                    s.status = None;
                }
                // the manual settings again
                crate::board::api::board_load_settings();
                log!(Info, TAG, "manual: the settings as saved");
            } else {
                let t = Tuner::new(m, board(), last_saved.clone());
                let first = t.start();
                log_move(&first, m.key());
                apply(&first);
                tuner = Some(t);
            }
        }
        let Some(t) = tuner.as_mut() else { continue };
        let chips = t.start().trims.len();
        let (s, running) = sample(now_ms, &mut ghs, &mut err, chips);
        if running && !was_running {
            // a pause or a fault: the chips start over
            t.restarted();
        }
        was_running = running;
        if let Some(m) = t.tick(&s) {
            let st = t.status();
            log_move(&m, st.last.unwrap_or(st.phase));
            apply(&m);
        }
        let st = t.status();
        if st.phase != last_phase {
            log!(Info, TAG, "{} {}", t.mode().key(), st.phase);
            last_phase = st.phase;
        }
        shared().status = Some(st);
        if let Some(lock) = t.saved().filter(|l| Some(l) != last_saved.as_ref()) {
            config::set(
                b"tune_lock",
                crate::util::ajson::Json::Str(encode_saved(&lock).into_bytes()),
            );
            // config::set only changes the document in RAM
            crate::config::nvs::request_flush();
            last_saved = Some(lock);
        }
    }
}

pub(crate) mod api {
    use super::*;

    /// The tuner task; never returns.
    ///
    /// # Safety
    /// A FreeRTOS task entry.
    pub unsafe extern "C" fn tuner_task(_: *mut c_void) {
        run()
    }
}
