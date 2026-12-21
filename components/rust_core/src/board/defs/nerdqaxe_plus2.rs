//! NerdQAxe++: the NerdQAxe+ with four BM1370; rev7 boards carry a TPS546
//! instead of the TPS53647 (found at init). The base of the later boards.

use super::{nerdqaxe_plus, Def, QAXE_HW};
use crate::board::profile::{pid, s, Detect, Facts, Platform, Profile, PID_DEFAULT};
use crate::board::{Board, Buck};
use crate::drivers::tps546::{self, Tps546};
use crate::idf::i2c::SmBus;
use crate::log::log;
use crate::mining::asic::Chip;

// The build: read by build.rs and tools/boards.py, one line each.
/// `BOARD` of its firmware build
pub(super) const BUILD_NAME: &str = "NERDQAXEPLUS2";
/// its display images (`main/displays/images/themes/<name>`)
pub(super) const DISPLAY_THEME: &str = "NerdQaxePlus2";
/// its name in release file names; empty: not released
pub(super) const RELEASE_LABEL: &str = "NerdQAxe++";

pub(super) const DEF: Def = Def {
    build_name: BUILD_NAME,
    display_theme: DISPLAY_THEME,
    release_label: RELEASE_LABEL,
    facts: PLUS2_FACTS,
    profile,
    hw: QAXE_HW,
    detect: None,
    init: Some(probe_rev7),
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

/// A rev7 board carries a TPS546 (two domains, 2.4 V out) instead of the
/// TPS53647: the regulator, the profile's rev7 values and the settings
/// follow it.
pub(super) fn probe_rev7(b: &Board) {
    if tps546::probe(&mut SmBus) {
        log!(
            Info,
            c"nerdqaxeplus2",
            "NerdQAxe++ rev7 TPS546 regulator detected"
        );
        let mut hw = b.hw();
        if !matches!(hw.buck, Buck::Rev7(_)) {
            let mut c = tps546::Config::rev7_dual();
            c.vout_min = 2.0;
            c.vout_command = 2.4;
            hw.buck = Buck::Rev7(Tps546::new(tps546::Variant::Rev7, c, 2));
            drop(hw);
            let mut s = b.state();
            s.apply_rev7();
            s.load_settings();
        }
    }
}
