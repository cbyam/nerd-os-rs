//! NerdQAxe+: four BM1368 on a TPS53647, two fans on an EMC2302, the HAT
//! header and the CAN extension. The base of the NerdQAxe family.

use super::{ChipTemps, Def, HwDef, QAXE_HW};
use crate::board::profile::{pid, s, Detect, Facts, Platform, Profile, PID_DEFAULT};
use crate::mining::asic::Chip;

// The build: read by build.rs and tools/boards.py, one line each.
/// `BOARD` of its firmware build
pub(super) const BUILD_NAME: &str = "NERDQAXEPLUS";
/// its display images (`main/displays/images/themes/<name>`)
pub(super) const DISPLAY_THEME: &str = "NerdQaxePlus";
/// its name in release file names; empty: not released
pub(super) const RELEASE_LABEL: &str = "NerdQAxe+";

pub(super) const DEF: Def = Def {
    build_name: BUILD_NAME,
    display_theme: DISPLAY_THEME,
    release_label: RELEASE_LABEL,
    facts: Facts {
        platform: Platform::NerdQAxe,
        asic_chip: 1,
        sensor_chip_offset_c: None,
        // the chips' own sensors are too slow for the PID
        pid_max_of_sensors: true,
        pid_use_max_setting: false,
        log_tag: c"nerdqaxe+",
        own_log_tag: c"nerdqaxe+",
    },
    profile,
    hw: HwDef {
        chip_temps: ChipTemps::Asics,
        ..QAXE_HW
    },
    detect: None,
    init: None,
};

static F_NQP: [u32; 9] = [400, 425, 450, 475, 490, 500, 525, 550, 575];
static V_NQP: [u32; 6] = [1100, 1150, 1200, 1250, 1300, 1350];

pub(super) fn profile(_: &Detect) -> Profile {
    let (f, v): (&'static [u32], &'static [u32]) = (&F_NQP, &V_NQP);
    Profile {
        device_model: s(c"NerdQAxe+"),
        mining_agent: s(c"NerdQAxe+"),
        version: 501,
        asic_model: s(c"BM1368"),
        asic_count: 4,
        job_interval_ms: 1200,
        frequencies: f,
        voltages: v,
        default_frequency: 490,
        default_voltage_mv: 1250,
        abs_max_frequency: 800,
        abs_min_voltage_mv: 1050,
        abs_max_voltage_mv: 1400,
        eco_frequency: 0,
        eco_voltage_mv: 0,
        init_voltage_mv: 1250,
        num_phases: 2,
        imax: 60,
        ifault: 55.0,
        fan_invert_polarity: false,
        fan_perc: 100.0,
        flip_screen: false,
        num_temp_sensors: 0,
        vr_max_temp: 0.0,
        pid: [pid(55), PID_DEFAULT],
        fan_mode0: -1,
        num_fans: 2,
        fan_labels: [s(c"M2"), s(c"M1")],
        max_pin: 70.0,
        min_pin: 30.0,
        max_vin: 13.0,
        min_vin: 11.0,
        min_current_a: 0.0,
        max_current_a: 6.0,
        max_difficulty: 1024,
        min_difficulty: 256,
        min_difficulty_dual_pool: 128,
        swarm_color: s(c"#e700d8"),
        default_theme: s(c"cosmic"),
        vr_frequency: Chip::Bm1368.default_vr_frequency(),
        has_hash_counter: true,
        tps53667: false,
    }
}
