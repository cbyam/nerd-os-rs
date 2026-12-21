//! Q1370: four BM1370; regulator, LDOs and chip reset on an FXL6408
//! expander, a TMP451 multiplexer on it for the chip temperatures, CAN and
//! Ethernet on board. The base of the Q1373.
//!
//! It keeps the BM1368's default version rolling frequency (register
//! 0x15a4) that the NerdQAxe+ constructor set before the Q1370 replaced the
//! ASIC driver.

use super::{nerdqaxe_plus, nerdqaxe_plus2, ChipTemps, Def, Eth, HwDef, QAXE_HW};
use crate::board::profile::{pid, s, Detect, Facts, Platform, Profile, PID_DEFAULT};
use crate::board::{Select, EXP_TMUX_A0, EXP_TMUX_A1};
use crate::mining::asic::Chip;

// The build: read by build.rs and tools/boards.py, one line each.
/// `BOARD` of its firmware build
pub(super) const BUILD_NAME: &str = "Q1370";
/// its display images (`main/displays/images/themes/<name>`)
pub(super) const DISPLAY_THEME: &str = "Generic";
/// its name in release file names; empty: not released
pub(super) const RELEASE_LABEL: &str = "Q1370";

pub(super) const DEF: Def = Def {
    build_name: BUILD_NAME,
    display_theme: DISPLAY_THEME,
    release_label: RELEASE_LABEL,
    facts: Q1370_FACTS,
    profile,
    hw: Q1370_HW,
    detect: None,
    init: None,
};

pub(super) const Q1370_FACTS: Facts = Facts {
    platform: Platform::Q1370,
    asic_chip: 2,
    sensor_chip_offset_c: Some(3.0),
    pid_max_of_sensors: false,
    pid_use_max_setting: false,
    log_tag: c"q1370",
    own_log_tag: c"q1370",
};

pub(super) fn profile(d: &Detect) -> Profile {
    Profile {
        device_model: s(c"Q1370"),
        mining_agent: s(c"Q1370"),
        asic_model: s(c"BM1370"),
        asic_count: 4,
        num_phases: 4,
        imax: 123,
        ifault: 160.0,
        job_interval_ms: 500,
        default_frequency: 600,
        default_voltage_mv: 1150,
        abs_max_frequency: 1200,
        abs_max_voltage_mv: 1400,
        init_voltage_mv: 1200,
        pid: [pid(55), PID_DEFAULT],
        max_pin: 150.0,
        min_pin: 52.0,
        max_current_a: 20.0,
        max_difficulty: 2048,
        min_difficulty: 512,
        min_difficulty_dual_pool: 256,
        // (the NerdQAxe+ constructor's BM1368 value, see the module doc)
        vr_frequency: Chip::Bm1368.default_vr_frequency(),
        ..{
            let (f, v): (&'static [u32], &'static [u32]) =
                (&nerdqaxe_plus2::F_BM1370, &nerdqaxe_plus2::V_BM1370);
            Profile {
                frequencies: f,
                voltages: v,
                ..nerdqaxe_plus::profile(d)
            }
        }
    }
}

/// The Q1370's hardware: the multiplexer on the expander, Ethernet on board.
pub(super) const Q1370_HW: HwDef = HwDef {
    muxes: &[(0x4c, Select::Expander(EXP_TMUX_A0, EXP_TMUX_A1))],
    chip_temps: ChipTemps::Mux,
    eth: Eth::OnBoard,
    ..QAXE_HW
};
