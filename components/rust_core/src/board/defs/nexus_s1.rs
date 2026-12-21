//! BitLuck Nexus S1 (board version 1010): the NerdQAxe++ layout with four
//! BM1373, a 4-phase TPS53647, its own power pins and its W5500 on board
//! (not supported). GPIO21, the HAT's chip select, is its regulator enable:
//! no HAT and no CAN extension.

use super::{nerdqaxe_plus2, Def, Eth, HwDef, QAXE_HW};
use crate::board::profile::{pid, s, Detect, Facts, Platform, Profile};
use crate::mining::asic::Chip;

// The build: read by build.rs and tools/boards.py, one line each.
/// `BOARD` of its firmware build
pub(super) const BUILD_NAME: &str = "NEXUSS1";
/// its display images (`main/displays/images/themes/<name>`)
pub(super) const DISPLAY_THEME: &str = "Generic";
/// its name in release file names; empty: not released
pub(super) const RELEASE_LABEL: &str = "";

pub(super) const DEF: Def = Def {
    build_name: BUILD_NAME,
    display_theme: DISPLAY_THEME,
    release_label: RELEASE_LABEL,
    facts: Facts {
        platform: Platform::Nexus,
        asic_chip: 3,
        sensor_chip_offset_c: None,
        pid_max_of_sensors: false,
        pid_use_max_setting: false,
        log_tag: c"nexus",
        own_log_tag: c"nexus",
    },
    profile,
    hw: HwDef {
        eth: Eth::None,
        ..QAXE_HW
    },
    detect: None,
    init: None,
};

/// Stock is 450 MHz / 950 mV (about 148 W); the envelope is stock plus 25
/// MHz and 50 mV (the owner's AxeForge and lode work on this board). 1050
/// mV drew about 185 W.
static F_NEXUS: [u32; 9] = [300, 325, 350, 375, 391, 400, 425, 450, 475];
static V_NEXUS: [u32; 11] = [900, 910, 920, 930, 940, 950, 960, 970, 980, 990, 1000];

fn profile(d: &Detect) -> Profile {
    let (f, v): (&'static [u32], &'static [u32]) = (&F_NEXUS, &V_NEXUS);
    Profile {
        device_model: s(c"Nexus S1"),
        mining_agent: s(c"Nexus S1"),
        version: 1010,
        asic_model: s(c"BM1373"),
        asic_count: 4,
        job_interval_ms: 500,
        frequencies: f,
        voltages: v,
        // where AxeForge's tuner settled (10.8 TH/s, 133 W for 14.7
        // days): at stock power the 12 V supply sags near 11 V
        default_frequency: 391,
        default_voltage_mv: 920,
        abs_max_frequency: 475,
        abs_min_voltage_mv: 900,
        abs_max_voltage_mv: 1000,
        // stock enumerates at the larger of 950 mV and the target
        init_voltage_mv: 950,
        // the stock firmware's regulator values: ~130 A at 450 MHz
        num_phases: 4,
        imax: 180,
        ifault: 225.0,
        vr_max_temp: 100.0,
        // chips (raw TMP1075) and the regulator fan, which held 100 %
        // at a 65 °C target on this board
        pid: [pid(55), pid(72)],
        fan_mode0: 2,
        max_pin: 170.0,
        min_pin: 50.0,
        max_vin: 13.0,
        min_vin: 11.0,
        max_current_a: 15.0,
        max_difficulty: 4096,
        min_difficulty: 1024,
        min_difficulty_dual_pool: 512,
        vr_frequency: Chip::Bm1373.default_vr_frequency(),
        tps53667: false,
        ..nerdqaxe_plus2::profile(d)
    }
}
