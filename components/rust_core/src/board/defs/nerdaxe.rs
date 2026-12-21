//! NerdAxe: one BM1366; a DS4432U trims the core voltage, an INA260
//! measures the input. The base of the NerdAxe family.

use super::{ChipTemps, Def, Eth, HwDef, Regulator};
use crate::board::power::Variant;
use crate::board::profile::{s, Detect, Facts, Pid, Platform, Profile, PID_DEFAULT};
use crate::mining::asic::Chip;

// The build: read by build.rs and tools/boards.py, one line each.
/// `BOARD` of its firmware build
pub(super) const BUILD_NAME: &str = "NERDAXE";
/// its display images (`main/displays/images/themes/<name>`)
pub(super) const DISPLAY_THEME: &str = "NerdAxe";
/// its name in release file names; empty: not released
pub(super) const RELEASE_LABEL: &str = "NerdAxe";

pub(super) const DEF: Def = Def {
    build_name: BUILD_NAME,
    display_theme: DISPLAY_THEME,
    release_label: RELEASE_LABEL,
    facts: Facts {
        platform: Platform::Axe,
        asic_chip: 0,
        sensor_chip_offset_c: None,
        pid_max_of_sensors: false,
        pid_use_max_setting: true,
        log_tag: c"nerdaxe",
        own_log_tag: c"nerdaxe",
    },
    profile,
    hw: AXE_HW,
    detect: None,
    init: None,
};

static F_AXE: [u32; 9] = [400, 425, 450, 475, 485, 500, 525, 550, 575];
static V_AXE: [u32; 5] = [1100, 1150, 1200, 1250, 1300];

pub(super) fn profile(_: &Detect) -> Profile {
    let (f, v): (&'static [u32], &'static [u32]) = (&F_AXE, &V_AXE);
    Profile {
        device_model: s(c"NerdAxe"),
        mining_agent: s(c"NerdAxe"),
        version: 204,
        asic_model: s(c"BM1366"),
        asic_count: 1,
        job_interval_ms: 1500,
        frequencies: f,
        voltages: v,
        default_frequency: 485,
        default_voltage_mv: 1200,
        abs_max_frequency: 0,
        abs_min_voltage_mv: 0,
        abs_max_voltage_mv: 0,
        eco_frequency: 0,
        eco_voltage_mv: 0,
        init_voltage_mv: 0,
        num_phases: 0,
        imax: 0,
        ifault: 0.0,
        fan_invert_polarity: false,
        fan_perc: 100.0,
        flip_screen: true,
        num_temp_sensors: 1,
        vr_max_temp: 0.0,
        pid: [
            Pid {
                target_temp: 55,
                p: 400,
                i: 10,
                d: 1000,
            },
            PID_DEFAULT,
        ],
        fan_mode0: -1,
        num_fans: 1,
        fan_labels: [s(c"Fan 1"), s(c"Fan 2")],
        max_pin: 15.0,
        min_pin: 5.0,
        max_vin: 5.5,
        min_vin: 4.5,
        min_current_a: 0.0,
        max_current_a: 5.0,
        max_difficulty: 256,
        min_difficulty: 64,
        min_difficulty_dual_pool: 32,
        swarm_color: s(c"#e7cf00"),
        default_theme: s(c"cosmic"),
        vr_frequency: Chip::Bm1366.default_vr_frequency(),
        has_hash_counter: true,
        tps53667: false,
    }
}

/// The NerdAxe's hardware: no regulator on I2C, no LDO, no multiplexers,
/// no Ethernet.
pub(super) const AXE_HW: HwDef = HwDef {
    regulator: Regulator::Ds4432u,
    sequence: Variant::Axe,
    ldo_pin: None,
    muxes: &[],
    mux_cal: None,
    chip_temps: ChipTemps::None,
    eth: Eth::None,
    tps53667_vr_offset_c: 0.0,
};
