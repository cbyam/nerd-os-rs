//! NerdQAxe++: the NerdQAxe+ with four BM1370; rev7 boards carry a TPS546
//! instead of the TPS53647 (found at init). The base of the later boards.

use super::{nerdqaxe_plus, Def};
use crate::board::profile::{pid, s, Detect, Facts, Platform, Profile, PID_DEFAULT};
use crate::mining::asic::Chip;

pub(super) const DEF: Def = Def {
    facts: PLUS2_FACTS,
    profile,
};

/// The NerdQAxe++ and the boards built on it: BM1370, the chips 10 °C
/// above the board sensors.
pub(super) const PLUS2_FACTS: Facts = Facts {
    platform: Platform::NerdQAxe,
    asic_chip: 2,
    sensor_chip_offset_c: Some(10.0),
    pid_max_of_sensors: false,
    pid_use_max_setting: false,
    log_tag: c"nerdqaxe+",
    own_log_tag: c"nerdqaxe+",
};

pub(super) static F_BM1370: [u32; 7] = [500, 515, 525, 550, 575, 590, 600];
pub(super) static V_BM1370: [u32; 9] = [1120, 1130, 1140, 1150, 1160, 1170, 1180, 1190, 1200];

pub(super) fn profile(d: &Detect) -> Profile {
    let (f, v): (&'static [u32], &'static [u32]) = (&F_BM1370, &V_BM1370);
    Profile {
        device_model: s(c"NerdQAxe++"),
        mining_agent: s(c"NerdQAxe++"),
        asic_model: s(c"BM1370"),
        asic_count: 4,
        num_phases: 3,
        imax: 90,
        ifault: 95.0,
        job_interval_ms: 500,
        frequencies: f,
        voltages: v,
        default_frequency: 600,
        default_voltage_mv: 1150,
        abs_max_frequency: 800,
        abs_max_voltage_mv: 1400,
        init_voltage_mv: 1200,
        pid: [pid(55), PID_DEFAULT],
        max_pin: 100.0,
        min_pin: 52.0,
        max_vin: 13.0,
        min_vin: 11.0,
        min_current_a: 0.0,
        max_current_a: 8.0,
        max_difficulty: 2048,
        min_difficulty: 512,
        min_difficulty_dual_pool: 256,
        vr_frequency: Chip::Bm1370.default_vr_frequency(),
        ..nerdqaxe_plus::profile(d)
    }
}
