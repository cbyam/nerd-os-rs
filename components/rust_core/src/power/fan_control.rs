//! Fan control (port of `main/fan_controller.cpp` and the PID library
//! `main/pid/PID_v1_bc.cpp`): up to two fan channels, each in manual, PID or
//! linked mode, the PID with back-calculation anti-windup in float32 as
//! before, and the overheat detection (fan to 100 %, the caller switches the
//! ASIC voltage off). The fans are driven through the caller's board hooks;
//! the settings come from the C++ side (`Config` and board defaults).
//! Verified against the C++ code by
//! `tests/fan_control.rs`.
//!
//! The PID is a port of the Arduino PID Library 1.2.x with back-calculation
//! anti-windup (Brett Beauregard, David Forrest; MIT license), as vendored
//! in `main/pid/PID_v1_bc.cpp` before.
//!
//! Behaviour notes:
//! - settings reloads (HTTP and CAN tasks) and the control cycle (power
//!   management task) are serialized by a lock, so `loadSettings()` never
//!   changes the channel configuration or the PID tunings during `update()`;
//! - a NaN temperature drives the channel to 100 % and leaves the PID state
//!   untouched, so the PID keeps working once the readings are valid again;
//! - with [`FanController::with_stall_check`] (the firmware; the C++ code had
//!   none) a fan seen turning that reads under [`STALL_RPM`] while driven at
//!   [`STALL_MIN_PERC`] or more gets [`KICK_S`] at 100 %, since fans need
//!   more to start than to keep turning. One that turns again keeps a floor
//!   [`FLOOR_STEP`] points higher until the next boot; one that does not is
//!   reported stalled after another [`STALL_S`], and from then on every fan
//!   runs at 100 %. After a power-up all fans get [`START_KICK_S`] at 100 %.
//!   Fans never seen turning (a header with nothing on it) are not checked.

use core::ffi::{c_int, CStr};
use std::sync::Mutex;

use crate::log::log;
use crate::util::cutil::fixed;

const TAG: &CStr = c"fan_ctrl";
pub const MAX_FANS: usize = 2;

pub const MODE_MANUAL: u8 = 0;
pub const MODE_PID: u8 = 2;
pub const MODE_LINKED: u8 = 3;

/// Below this a fan counts as stopped; reaching it once marks a fan as fitted.
pub const STALL_RPM: u16 = 300;
/// The stall check only applies from this duty up.
pub const STALL_MIN_PERC: u16 = 30;
/// A stopped fan runs this long at 100 % before it can count as stalled.
pub const KICK_S: u32 = 4;
/// After the kick, this long under [`STALL_RPM`] means stalled.
pub const STALL_S: u32 = 10;
/// Every fan runs this long at 100 % after a power-up.
pub const START_KICK_S: u32 = 5;
/// How much higher a fan that came back from a kick runs.
pub const FLOOR_STEP: u16 = 10;
/// The highest floor a kick can leave.
pub const FLOOR_MAX: u16 = 60;
/// The PID's lowest output in % unless set (`PID_v1_bc` limits of the C++
/// code); many fans stop below 20-30 %.
pub const DEFAULT_MIN_SPEED: u16 = 15;

/// `PID_v1_bc` as used here: proportional on error, back-calculation
/// anti-windup, the sample time ignored by `Compute()`. The operations and
/// their order are those of the C++ code (float32).
#[derive(Clone, Copy, Debug, Default)]
pub struct Pid {
    kp: f32,
    ki: f32,
    kd: f32,
    reverse: bool,
    in_auto: bool,
    sample_time: f32,
    out_min: f32,
    out_max: f32,
    output_sum: f32,
    last_input: f32,
    pub target: f32,
    pub output: f32,
}

impl Pid {
    /// `new PID(...)`, `SetSampleTime()`, `SetOutputLimits(15, 100)`,
    /// `SetMode(AUTOMATIC)`, `SetControllerDirection(REVERSE)`,
    /// `Initialize()` as in `FanController::init()`; `input` and `output`
    /// are the (zero) values the PID reads at that point.
    pub fn new_reverse(p: f32, i: f32, d: f32, target: f32, sample_ms: c_int) -> Self {
        let mut pid = Self {
            out_min: 0.0,
            out_max: 255.0,
            sample_time: 100.0,
            target,
            ..Self::default()
        };
        pid.set_tunings(p, i, d);
        if sample_ms > 0 {
            let ratio = sample_ms as f32 / pid.sample_time;
            pid.ki *= ratio;
            pid.kd /= ratio;
            pid.sample_time = sample_ms as f32;
        }
        pid.out_min = PID_MIN_OUTPUT;
        pid.out_max = 100.0;
        // SetMode(AUTOMATIC)
        pid.initialize(0.0);
        pid.in_auto = true;
        // SetControllerDirection(REVERSE)
        pid.kp = -pid.kp;
        pid.ki = -pid.ki;
        pid.kd = -pid.kd;
        pid.reverse = true;
        pid.initialize(0.0);
        pid
    }

    /// `SetOutputLimits()`: the output and the integral clamped to the new
    /// range.
    pub fn set_output_limits(&mut self, min: f32, max: f32) {
        if min >= max {
            return;
        }
        self.out_min = min;
        self.out_max = max;
        if self.in_auto {
            self.output = self.output.clamp(min, max);
            self.output_sum = self.output_sum.clamp(min, max);
        }
    }

    fn initialize(&mut self, input: f32) {
        self.output_sum = self.output;
        self.last_input = input;
        if self.output_sum > self.out_max {
            self.output_sum = self.out_max;
        } else if self.output_sum < self.out_min {
            self.output_sum = self.out_min;
        }
    }

    /// The lowest output (% of the fan), at most the highest; the output
    /// and the integral move up to it at once. An unchanged limit leaves the
    /// state alone (the back-calculation can hold the integral below it).
    pub fn set_output_min(&mut self, min: f32) {
        let min = min.clamp(0.0, self.out_max);
        if min == self.out_min {
            return;
        }
        self.out_min = min;
        if self.output_sum < self.out_min {
            self.output_sum = self.out_min;
        }
        if self.output < self.out_min {
            self.output = self.out_min;
        }
    }

    pub fn set_tunings(&mut self, p: f32, i: f32, d: f32) {
        if p < 0.0 || i < 0.0 || d < 0.0 {
            return;
        }
        let sample_time_in_sec = self.sample_time / 1000.0;
        self.kp = p;
        self.ki = i * sample_time_in_sec;
        self.kd = d / sample_time_in_sec;
        if self.reverse {
            self.kp = -self.kp;
            self.ki = -self.ki;
            self.kd = -self.kd;
        }
    }

    pub fn compute(&mut self, input: f32) {
        if !self.in_auto {
            return;
        }
        let error = self.target - input;
        let d_input = input - self.last_input;
        self.output_sum += self.ki * error;
        if self.output_sum > self.out_max {
            self.output_sum = self.out_max;
        } else if self.output_sum < self.out_min {
            self.output_sum = self.out_min;
        }
        let mut output = self.kp * error;
        output += self.output_sum - self.kd * d_input;
        if output > self.out_max {
            self.output_sum -= output - self.out_max;
            output = self.out_max;
        } else if output < self.out_min {
            self.output_sum += self.out_min - output;
            output = self.out_min;
        }
        self.output = output;
        self.last_input = input;
    }
}

/// `fan_channel_config_t`: one channel's settings.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelConfig {
    /// 0 manual, 2 PID, 3 linked to channel 0 (channel 1 only)
    pub mode: u8,
    /// %
    pub manual_speed: u16,
    /// °C; 0 disables the overheat check
    pub overheat_temp: u16,
    pub target_temp: u16,
    /// gains ×100
    pub p: u16,
    pub i: u16,
    pub d: u16,
    /// % the PID never goes below (manual and linked modes are not limited)
    pub min_speed: u16,
}

impl Default for ChannelConfig {
    fn default() -> Self {
        Self {
            mode: MODE_LINKED,
            manual_speed: 100,
            overheat_temp: 70,
            target_temp: 60,
            p: 600,
            i: 10,
            d: 1000,
            min_speed: DEFAULT_MIN_SPEED,
        }
    }
}

/// The board's fans.
pub trait Fans {
    fn rpm(&mut self, ch: usize) -> u16;
    /// `fraction` 0..1
    fn set_speed(&mut self, ch: usize, fraction: f32);
}

/// One fan's stall check (cycles count control cycles).
#[derive(Clone, Copy, Default)]
struct Stall {
    /// read at least [`STALL_RPM`] since boot
    seen: bool,
    /// cycles left at 100 %
    kick: u32,
    /// this stop already had its kick
    kicked: bool,
    /// the duty the fan stopped at (for the raised floor)
    stopped_at: u16,
    /// the least duty from now on, after a kick brought it back
    floor: u16,
    /// cycles under [`STALL_RPM`] since the kick
    slow: u32,
    stalled: bool,
    /// the duty driven last cycle: the RPM read now is the answer to it
    last: u16,
}

#[derive(Default)]
struct State {
    config: [ChannelConfig; MAX_FANS],
    pid: [Option<Pid>; MAX_FANS],
    pid_use_max: bool,
    rpm: [u16; MAX_FANS],
    perc: [u16; MAX_FANS],
    overheated: [bool; MAX_FANS],
    /// the ASIC chain is off (paused or shut down)
    idle: bool,
    stall: [Stall; MAX_FANS],
}

/// The stall check's durations in control cycles.
#[derive(Clone, Copy)]
struct StallCycles {
    kick: u32,
    stall: u32,
    start_kick: u32,
}

/// The PID's lowest output while mining (%).
pub const PID_MIN_OUTPUT: f32 = 15.0;
/// The PID's lowest output while the chain is off (%): the fans may stop
/// when the board is cool.
pub const PID_MIN_OUTPUT_IDLE: f32 = 0.0;

pub struct FanController {
    channels: usize,
    /// None: no stall check (the C++ behaviour)
    stall: Option<StallCycles>,
    sample_ms: c_int,
    s: Mutex<State>,
}

/// `secs` in cycles of `sample_ms`, at least 1.
fn cycles(secs: u32, sample_ms: c_int) -> u32 {
    let ms = sample_ms.max(1) as u32;
    (secs * 1000).div_ceil(ms).max(1)
}

fn gains(c: &ChannelConfig) -> (f32, f32, f32) {
    (c.p as f32 / 100.0, c.i as f32 / 100.0, c.d as f32 / 100.0)
}

impl FanController {
    /// `channels` fans (at most 2), the PIDs created from `config`.
    pub fn new(
        channels: usize,
        sample_ms: c_int,
        config: [ChannelConfig; MAX_FANS],
        pid_use_max: bool,
    ) -> Self {
        let channels = channels.min(MAX_FANS);
        log!(Info, TAG, "initialising for {channels} fan channel(s)");
        let mut s = State {
            config,
            pid_use_max,
            ..State::default()
        };
        for (ch, &c) in config.iter().enumerate().take(channels) {
            let (p, i, d) = gains(&c);
            let mut pid = Pid::new_reverse(p, i, d, c.target_temp as f32, sample_ms);
            pid.set_output_min(c.min_speed as f32);
            s.pid[ch] = Some(pid);
            log!(
                Info,
                TAG,
                "ch{ch}: mode={} manual={}% overheat={}°C pid-target={}°C pid-min={}% p={} i={} d={}",
                c.mode,
                c.manual_speed,
                c.overheat_temp,
                c.target_temp,
                c.min_speed,
                fixed(p as f64, 2),
                fixed(i as f64, 2),
                fixed(d as f64, 2)
            );
        }
        Self {
            channels,
            stall: None,
            sample_ms,
            s: Mutex::new(s),
        }
    }

    /// The stall check on, with the power-up kick for the first cycles.
    pub fn with_stall_check(mut self) -> Self {
        let ms = self.sample_ms;
        self.stall = Some(StallCycles {
            kick: cycles(KICK_S, ms),
            stall: cycles(STALL_S, ms),
            start_kick: cycles(START_KICK_S, ms),
        });
        self.start_kick();
        self
    }

    /// After a power-up: every fan [`START_KICK_S`] at 100 %.
    pub fn start_kick(&self) {
        let Some(c) = self.stall else {
            return;
        };
        self.with(|s| {
            for st in s.stall.iter_mut() {
                st.kick = c.start_kick;
                st.kicked = false;
                st.slow = 0;
            }
        });
    }

    /// The stall faults cleared (with the hardware errors on a resume); the
    /// raised floors stay.
    pub fn clear_faults(&self) {
        self.with(|s| {
            for st in s.stall.iter_mut() {
                st.stalled = false;
                st.slow = 0;
                st.kicked = false;
            }
        });
    }

    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.s.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// New settings at runtime: the PID keeps its state (bumpless).
    pub fn load(&self, config: [ChannelConfig; MAX_FANS], pid_use_max: bool) {
        self.with(|s| {
            s.pid_use_max = pid_use_max;
            let idle = s.idle;
            for (ch, c) in config.iter().enumerate().take(self.channels) {
                s.config[ch] = *c;
                if let Some(pid) = s.pid[ch].as_mut() {
                    let (p, i, d) = gains(c);
                    pid.set_tunings(p, i, d);
                    pid.target = c.target_temp as f32;
                    // while idle the floor stays down until mining resumes
                    pid.set_output_min(if idle {
                        PID_MIN_OUTPUT_IDLE
                    } else {
                        c.min_speed as f32
                    });
                    log!(
                        Info,
                        TAG,
                        "ch{ch} PID: target={}°C min={}% p={} i={} d={}",
                        fixed(pid.target as f64, 1),
                        c.min_speed,
                        fixed(p as f64, 2),
                        fixed(i as f64, 2),
                        fixed(d as f64, 2)
                    );
                }
            }
        });
    }

    /// The ASIC chain is off (mining paused or shut down) or on again.
    ///
    /// While idle every channel runs the PID towards its target temperature
    /// whatever its mode (a linked channel still follows channel 0), with
    /// `PID_MIN_OUTPUT_IDLE` as the lowest output: a manual 100 % or the
    /// channel's mining minimum (`minSpeed`) would keep the fans loud for nothing. The
    /// board sensors are still read, so the fans speed up when it warms up;
    /// the overheat check and the NaN fallback (100 %) stay as they are.
    pub fn set_idle(&self, idle: bool) {
        self.with(|s| {
            if s.idle == idle {
                return;
            }
            s.idle = idle;
            // mining again: each channel's own minimum (`minSpeed`)
            for ch in 0..MAX_FANS {
                let min = if idle {
                    PID_MIN_OUTPUT_IDLE
                } else {
                    s.config[ch].min_speed as f32
                };
                if let Some(pid) = s.pid[ch].as_mut() {
                    pid.set_output_min(min);
                }
            }
            log!(Info, TAG, "idle mode {}", if idle { "on" } else { "off" });
        });
    }

    pub fn idle(&self) -> bool {
        self.with(|s| s.idle)
    }

    /// One control cycle: reads the RPMs, runs the PIDs, drives the fans.
    pub fn update(&self, fans: &mut impl Fans, chip_temp_max: f32, vr_temp: f32) {
        let channels = self.channels;
        self.with(|s| {
            let overheat_input = [chip_temp_max, vr_temp];
            let mut temp_input = [chip_temp_max, vr_temp];
            if (channels > 1 && s.config[1].mode == MODE_LINKED) || (channels == 1 && s.pid_use_max)
            {
                temp_input[0] = chip_temp_max.max(vr_temp);
            }
            let any_stalled = s.stall[..channels].iter().any(|st| st.stalled);
            for ch in 0..channels {
                let rpm = fans.rpm(ch);
                s.rpm[ch] = rpm;
                let nan = temp_input[ch].is_nan() || overheat_input[ch].is_nan();
                if !nan {
                    if let Some(pid) = s.pid[ch].as_mut() {
                        pid.compute(temp_input[ch]);
                    }
                }
                let c = s.config[ch];
                let perc = if nan
                    || (c.overheat_temp != 0 && overheat_input[ch] > c.overheat_temp as f32)
                {
                    s.overheated[ch] = !nan;
                    100
                } else {
                    s.overheated[ch] = false;
                    if c.mode == MODE_LINKED && ch > 0 {
                        s.perc[0]
                    } else {
                        // while the chain is off every channel runs the PID
                        let mode = if s.idle { MODE_PID } else { c.mode };
                        match mode {
                            MODE_MANUAL => c.manual_speed,
                            MODE_PID => s.pid[ch].map_or(100, |p| p.output.round() as u16),
                            m => {
                                log!(Error, TAG, "ch{ch}: unknown mode {m}, defaulting to 100%");
                                100
                            }
                        }
                    }
                };
                let perc = match self.stall {
                    Some(cy) => stall_step(&mut s.stall[ch], ch, cy, perc, rpm, any_stalled),
                    None => perc,
                };
                s.perc[ch] = perc;
                fans.set_speed(ch, perc as f32 / 100.0);
            }
        });
    }

    fn channel<T: Default>(&self, ch: c_int, f: impl FnOnce(&State, usize) -> T) -> T {
        if ch < 0 || ch as usize >= self.channels {
            return T::default();
        }
        self.with(|s| f(s, ch as usize))
    }

    pub fn rpm(&self, ch: c_int) -> u16 {
        self.channel(ch, |s, c| s.rpm[c])
    }

    pub fn speed_perc(&self, ch: c_int) -> u16 {
        self.channel(ch, |s, c| s.perc[c])
    }

    pub fn overheated(&self, ch: c_int) -> bool {
        self.channel(ch, |s, c| s.overheated[c])
    }

    pub fn overheat_temp(&self, ch: c_int) -> u16 {
        self.channel(ch, |s, c| s.config[c].overheat_temp)
    }

    /// The fan was reported stalled (see the module notes).
    pub fn stalled(&self, ch: c_int) -> bool {
        self.channel(ch, |s, c| s.stall[c].stalled)
    }

    pub fn pid_use_max(&self) -> bool {
        self.with(|s| s.pid_use_max)
    }
}

/// One cycle of a fan's stall check (AxeForge `monitor.cpp`): the duty to
/// drive, from the duty the control wants and the RPM read this cycle.
fn stall_step(
    st: &mut Stall,
    ch: usize,
    cy: StallCycles,
    want: u16,
    rpm: u16,
    any_stalled: bool,
) -> u16 {
    let duty = stall_check(st, ch, cy, want, rpm, any_stalled);
    st.last = duty;
    duty
}

fn stall_check(
    st: &mut Stall,
    ch: usize,
    cy: StallCycles,
    want: u16,
    rpm: u16,
    any_stalled: bool,
) -> u16 {
    if rpm >= STALL_RPM {
        st.seen = true;
    }
    // a fan that came back from a kick keeps its raised floor (0 % stays off)
    let want = if want > 0 { want.max(st.floor) } else { 0 };
    let duty = if any_stalled || st.kick > 0 {
        100
    } else {
        want
    };
    // a fan driven below the check's duty last cycle (stopped on purpose, or
    // barely turning) is still spinning up: no kick and no raised floor
    let slow = st.seen && duty >= STALL_MIN_PERC && st.last >= STALL_MIN_PERC && rpm < STALL_RPM;
    if st.kick > 0 {
        st.kick -= 1;
        if st.kicked && !slow {
            st.floor = (st.floor.max(st.stopped_at) + FLOOR_STEP).min(FLOOR_MAX);
            log!(
                Warn,
                TAG,
                "fan {} turns again after a kick ({rpm} rpm): its floor is {}% until the next boot",
                ch + 1,
                st.floor
            );
            st.kicked = false;
            st.kick = 0;
        }
        st.slow = 0;
        return duty;
    }
    if slow && !st.kicked {
        log!(
            Warn,
            TAG,
            "fan {} reads {rpm} rpm at {duty}%: 100% for {KICK_S} s before calling it stalled",
            ch + 1
        );
        st.kick = cy.kick;
        st.kicked = true;
        st.stopped_at = want;
        st.slow = 0;
        return 100;
    }
    if !slow {
        // turning normally: the next stop gets its own kick
        st.kicked = false;
    }
    st.slow = if slow { st.slow + 1 } else { 0 };
    if st.slow >= cy.stall && !st.stalled {
        log!(Error, TAG, "fan {} stalled ({rpm} rpm at {duty}%)", ch + 1);
        st.stalled = true;
    }
    if st.stalled {
        100
    } else {
        duty
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct F {
        set: Vec<(usize, f32)>,
    }
    impl Fans for F {
        fn rpm(&mut self, ch: usize) -> u16 {
            1000 + ch as u16
        }
        fn set_speed(&mut self, ch: usize, fraction: f32) {
            self.set.push((ch, fraction));
        }
    }

    #[test]
    fn nan_and_overheat() {
        let cfg = [
            ChannelConfig {
                mode: MODE_PID,
                ..Default::default()
            },
            ChannelConfig::default(),
        ];
        let fc = FanController::new(2, 2000, cfg, true);
        let mut f = F { set: vec![] };
        fc.update(&mut f, 50.0, 40.0);
        fc.update(&mut f, 50.0, 40.0);
        assert!(fc.speed_perc(0) < 100);
        // NaN -> 100 %, the PID keeps working afterwards
        fc.update(&mut f, f32::NAN, 40.0);
        assert_eq!(fc.speed_perc(0), 100);
        assert!(!fc.overheated(0));
        fc.update(&mut f, 50.0, 40.0);
        assert!(fc.speed_perc(0) < 100);
        fc.update(&mut f, 71.0, 40.0);
        assert!(fc.overheated(0));
        assert_eq!(fc.rpm(1), 1001);
        assert_eq!(fc.rpm(2), 0);
    }

    fn manual(speed: u16) -> ChannelConfig {
        ChannelConfig {
            mode: MODE_MANUAL,
            manual_speed: speed,
            ..Default::default()
        }
    }

    #[test]
    fn idle_lets_a_cool_board_stop_the_fans() {
        // manual 100 % on both channels, the board well below the target
        let fc = FanController::new(2, 2000, [manual(100), manual(100)], false);
        let mut f = F { set: vec![] };
        fc.update(&mut f, 35.0, 30.0);
        assert_eq!((fc.speed_perc(0), fc.speed_perc(1)), (100, 100));

        fc.set_idle(true);
        assert!(fc.idle());
        fc.update(&mut f, 35.0, 30.0);
        assert_eq!((fc.speed_perc(0), fc.speed_perc(1)), (0, 0));
        assert_eq!(f.set.last(), Some(&(1, 0.0)));

        // mining again: the configured mode
        fc.set_idle(false);
        fc.update(&mut f, 35.0, 30.0);
        assert_eq!((fc.speed_perc(0), fc.speed_perc(1)), (100, 100));
    }

    #[test]
    fn pid_floor_is_lowered_only_while_idle() {
        let pid = ChannelConfig {
            mode: MODE_PID,
            ..Default::default()
        };
        let fc = FanController::new(1, 2000, [pid, pid], false);
        let mut f = F { set: vec![] };
        for _ in 0..5 {
            fc.update(&mut f, 30.0, 30.0);
        }
        assert_eq!(fc.speed_perc(0), PID_MIN_OUTPUT as u16);
        fc.set_idle(true);
        fc.update(&mut f, 30.0, 30.0);
        assert_eq!(fc.speed_perc(0), 0);
        fc.set_idle(false);
        fc.update(&mut f, 30.0, 30.0);
        assert_eq!(fc.speed_perc(0), PID_MIN_OUTPUT as u16);
    }

    #[test]
    fn idle_still_cools_a_warm_board_and_detects_overheat() {
        let fc = FanController::new(2, 2000, [manual(100), manual(100)], false);
        let mut f = F { set: vec![] };
        fc.set_idle(true);
        // above the 60 °C target: the PID spins the fans up
        for _ in 0..5 {
            fc.update(&mut f, 66.0, 30.0);
        }
        assert!(fc.speed_perc(0) > 0);
        // over the 70 °C threshold: 100 % and the flag, as when mining
        fc.update(&mut f, 75.0, 30.0);
        assert_eq!(fc.speed_perc(0), 100);
        assert!(fc.overheated(0));
        // a missing reading still means 100 %
        fc.update(&mut f, f32::NAN, 30.0);
        assert_eq!(fc.speed_perc(0), 100);
    }

    #[test]
    fn a_linked_channel_follows_channel_0_while_idle() {
        let pid = ChannelConfig {
            mode: MODE_PID,
            ..Default::default()
        };
        // channel 1 linked (the default)
        let fc = FanController::new(2, 2000, [pid, ChannelConfig::default()], false);
        let mut f = F { set: vec![] };
        fc.set_idle(true);
        fc.update(&mut f, 30.0, 30.0);
        assert_eq!(fc.speed_perc(1), fc.speed_perc(0));
        assert_eq!(fc.speed_perc(0), 0);
    }

    /// Fans whose RPM the test sets; records the last duty per channel.
    struct Spin {
        rpm: [u16; 2],
        duty: [u16; 2],
    }
    impl Fans for Spin {
        fn rpm(&mut self, ch: usize) -> u16 {
            self.rpm[ch]
        }
        fn set_speed(&mut self, ch: usize, fraction: f32) {
            self.duty[ch] = (fraction * 100.0).round() as u16;
        }
    }

    fn manual_pair(perc: u16) -> [ChannelConfig; MAX_FANS] {
        let c = ChannelConfig {
            mode: MODE_MANUAL,
            manual_speed: perc,
            ..Default::default()
        };
        [c, c]
    }

    /// 2 s cycles: kick 2, stall 5, power-up kick 3.
    fn checked(perc: u16) -> (FanController, Spin) {
        let fc = FanController::new(2, 2000, manual_pair(perc), false).with_stall_check();
        (
            fc,
            Spin {
                rpm: [2000, 2000],
                duty: [0, 0],
            },
        )
    }

    fn run(fc: &FanController, f: &mut Spin, n: usize) -> Vec<[u16; 2]> {
        (0..n)
            .map(|_| {
                fc.update(f, 50.0, 40.0);
                f.duty
            })
            .collect()
    }

    #[test]
    fn power_up_kick() {
        let (fc, mut f) = checked(40);
        assert_eq!(
            run(&fc, &mut f, 4),
            [[100, 100], [100, 100], [100, 100], [40, 40]]
        );
        // again after a resume
        fc.start_kick();
        assert_eq!(run(&fc, &mut f, 4)[2..], [[100, 100], [40, 40]]);
    }

    #[test]
    fn a_fan_that_stopped_at_its_floor_gets_a_kick_and_a_higher_floor() {
        let (fc, mut f) = checked(30);
        run(&fc, &mut f, 4);
        // fan 1 stops at 30 %
        f.rpm[0] = 0;
        assert_eq!(run(&fc, &mut f, 1), [[100, 30]]);
        // the kick gets it turning again
        f.rpm[0] = 1500;
        assert_eq!(run(&fc, &mut f, 2), [[100, 30], [40, 30]]);
        assert!(!fc.stalled(0));
        // it keeps the 40 % floor; 0 % still switches it off
        assert_eq!(run(&fc, &mut f, 1), [[40, 30]]);
        fc.load(manual_pair(0), false);
        assert_eq!(run(&fc, &mut f, 1), [[0, 0]]);
    }

    #[test]
    fn a_dead_fan_is_reported_stalled_and_all_fans_go_to_100() {
        let (fc, mut f) = checked(50);
        run(&fc, &mut f, 4);
        f.rpm[1] = 0;
        // kick: 3 cycles at 100 %, then 5 at its duty under the stall rpm
        let d = run(&fc, &mut f, 7);
        assert!(d[..3].iter().all(|d| d[1] == 100));
        assert!(d[3..].iter().all(|d| d == &[50, 50]));
        assert!(!fc.stalled(1));
        assert_eq!(run(&fc, &mut f, 1), [[50, 100]]);
        assert!(fc.stalled(1) && !fc.stalled(0));
        // every fan at 100 % from now on
        assert_eq!(run(&fc, &mut f, 1), [[100, 100]]);
        fc.clear_faults();
        assert!(!fc.stalled(1));
    }

    #[test]
    fn a_fan_starting_from_a_stop_is_not_a_stall() {
        let (fc, mut f) = checked(40);
        run(&fc, &mut f, 4);
        // switched off: it stops
        fc.load(manual_pair(0), false);
        run(&fc, &mut f, 1);
        f.rpm = [0, 0];
        run(&fc, &mut f, 3);
        // back on: the first read still shows the stop
        fc.load(manual_pair(30), false);
        assert_eq!(run(&fc, &mut f, 1), [[30, 30]]);
        f.rpm = [1500, 1500];
        assert_eq!(run(&fc, &mut f, 3), [[30, 30]; 3]);
        assert!(!fc.stalled(0));
        // the same from 0 % straight to 100 % (an overheat): no 60 % floor after
        fc.load(manual_pair(0), false);
        run(&fc, &mut f, 1);
        f.rpm = [0, 0];
        run(&fc, &mut f, 2);
        fc.load(manual_pair(100), false);
        run(&fc, &mut f, 1);
        f.rpm = [2500, 2500];
        run(&fc, &mut f, 2);
        fc.load(manual_pair(30), false);
        assert_eq!(run(&fc, &mut f, 2), [[30, 30]; 2]);
    }

    #[test]
    fn an_overheat_while_idle_leaves_no_raised_floor() {
        let pid = ChannelConfig {
            mode: MODE_PID,
            min_speed: 20,
            ..Default::default()
        };
        let fc = FanController::new(2, 2000, [pid, pid], false).with_stall_check();
        let mut f = Spin {
            rpm: [2000, 2000],
            duty: [0, 0],
        };
        let at = |fc: &FanController, f: &mut Spin, t: f32, n| {
            (0..n)
                .map(|_| {
                    fc.update(f, t, 30.0);
                    f.duty
                })
                .last()
                .unwrap()
        };
        at(&fc, &mut f, 30.0, 6);
        // paused on a cool board: the fans stop
        fc.set_idle(true);
        assert_eq!(at(&fc, &mut f, 30.0, 2), [0, 0]);
        f.rpm = [0, 0];
        at(&fc, &mut f, 30.0, 3);
        // an overheat while idle: 100 %, the fans spin up
        at(&fc, &mut f, 75.0, 1);
        f.rpm = [2500, 2500];
        at(&fc, &mut f, 75.0, 2);
        // cool again and mining: back to the configured 20 %, not 60 %
        fc.set_idle(false);
        assert_eq!(at(&fc, &mut f, 30.0, 30), [20, 20]);
        assert!(!fc.stalled(0) && !fc.stalled(1));
    }

    #[test]
    fn a_fan_never_seen_turning_is_not_checked() {
        let fc = FanController::new(2, 2000, manual_pair(50), false).with_stall_check();
        let mut f = Spin {
            rpm: [2000, 0],
            duty: [0, 0],
        };
        let d = run(&fc, &mut f, 20);
        assert_eq!(d[19], [50, 50]);
        assert!(!fc.stalled(1));
    }

    #[test]
    fn no_stall_check_below_its_duty() {
        let (fc, mut f) = checked(20);
        run(&fc, &mut f, 4);
        f.rpm = [0, 0];
        assert!(run(&fc, &mut f, 20).iter().all(|d| d == &[20, 20]));
        assert!(!fc.stalled(0));
    }

    #[test]
    fn without_the_stall_check_nothing_changes() {
        let fc = FanController::new(2, 2000, manual_pair(50), false);
        let mut f = Spin {
            rpm: [0, 0],
            duty: [0, 0],
        };
        assert!(run(&fc, &mut f, 20).iter().all(|d| d == &[50, 50]));
        assert!(!fc.stalled(0));
    }

    #[test]
    fn idle_ends_at_the_channels_own_minimum() {
        let pid = ChannelConfig {
            mode: MODE_PID,
            min_speed: 30,
            ..Default::default()
        };
        let fc = FanController::new(1, 2000, [pid, pid], false);
        let mut f = F { set: vec![] };
        fc.set_idle(true);
        fc.update(&mut f, 20.0, 20.0);
        assert_eq!(fc.speed_perc(0), 0);
        // new settings while idle keep the idle floor
        fc.load([pid, pid], false);
        fc.update(&mut f, 20.0, 20.0);
        assert_eq!(fc.speed_perc(0), 0);
        fc.set_idle(false);
        fc.update(&mut f, 20.0, 20.0);
        assert_eq!(fc.speed_perc(0), 30);
    }

    #[test]
    fn the_pid_never_goes_below_its_minimum() {
        let pid_cfg = |min| ChannelConfig {
            mode: MODE_PID,
            min_speed: min,
            ..Default::default()
        };
        // cold: the PID wants its minimum
        let fc = FanController::new(1, 2000, [pid_cfg(30), pid_cfg(30)], false);
        let mut f = F { set: vec![] };
        for _ in 0..50 {
            fc.update(&mut f, 20.0, 20.0);
        }
        assert_eq!(fc.speed_perc(0), 30);
        // the default is the C++ limit
        let fc = FanController::new(1, 2000, [pid_cfg(DEFAULT_MIN_SPEED); 2], false);
        for _ in 0..50 {
            fc.update(&mut f, 20.0, 20.0);
        }
        assert_eq!(fc.speed_perc(0), 15);
        // raised at runtime: at once, not after the integral winds up
        fc.load([pid_cfg(40), pid_cfg(40)], false);
        fc.update(&mut f, 20.0, 20.0);
        assert_eq!(fc.speed_perc(0), 40);
        // and it still goes up when hot
        for _ in 0..50 {
            fc.update(&mut f, 80.0, 20.0);
        }
        assert_eq!(fc.speed_perc(0), 100);
    }
}
