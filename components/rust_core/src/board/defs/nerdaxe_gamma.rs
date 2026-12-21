//! NerdAxeGamma: the NerdAxe with one BM1370 and a TPS546.

use super::{nerdaxe, nerdqaxe_plus2::V_BM1370, Def, HwDef, Regulator};
use crate::board::power::Variant;
use crate::board::profile::{pid, s, Detect, Facts, Platform, Profile, PID_DEFAULT};
use crate::mining::asic::Chip;

// The build: read by build.rs and tools/boards.py, one line each.
/// `BOARD` of its firmware build
pub(super) const BUILD_NAME: &str = "NERDAXEGAMMA";
/// its display images (`main/displays/images/themes/<name>`)
pub(super) const DISPLAY_THEME: &str = "NerdAxeGamma";
/// its name in release file names; empty: not released
pub(super) const RELEASE_LABEL: &str = "NerdAxeGamma";

pub(super) const DEF: Def = Def {
    build_name: BUILD_NAME,
    display_theme: DISPLAY_THEME,
    release_label: RELEASE_LABEL,
    facts: Facts {
        platform: Platform::Axe,
        asic_chip: 2,
        sensor_chip_offset_c: None,
        pid_max_of_sensors: false,
        pid_use_max_setting: true,
        log_tag: c"nerdaxeGamma",
        own_log_tag: c"nerdaxeGamma",
    },
    profile,
    hw: HwDef {
        regulator: Regulator::AxeTps546(None),
        sequence: Variant::AxeGamma,
        ..nerdaxe::AXE_HW
    },
    detect: None,
    init: None,
};

static F_GAMMA: [u32; 5] = [500, 515, 525, 550, 575];

fn profile(d: &Detect) -> Profile {
    let (f, v): (&'static [u32], &'static [u32]) = (&F_GAMMA, &V_BM1370);
    Profile {
        device_model: s(c"NerdAxeGamma"),
        mining_agent: s(c"NerdAxe"),
        asic_model: s(c"BM1370"),
        version: 200,
        frequencies: f,
        voltages: v,
        default_frequency: 515,
        default_voltage_mv: 1150,
        init_voltage_mv: 1150,
        vr_max_temp: 105.0,
        pid: [pid(60), PID_DEFAULT],
        max_pin: 25.0,
        max_current_a: 6.0,
        max_difficulty: 2048,
        min_difficulty: 512,
        min_difficulty_dual_pool: 256,
        vr_frequency: Chip::Bm1370.default_vr_frequency(),
        ..nerdaxe::profile(d)
    }
}
