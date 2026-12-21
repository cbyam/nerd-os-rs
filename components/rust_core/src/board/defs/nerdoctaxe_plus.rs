//! NerdOCTAXE+: the NerdQAxe+ with eight BM1368.

use super::{nerdqaxe_plus, ChipTemps, Def, HwDef, QAXE_HW};
use crate::board::profile::{s, Detect, Facts, Platform, Profile};

pub(super) const DEF: Def = Def {
    facts: Facts {
        platform: Platform::NerdQAxe,
        asic_chip: 1,
        sensor_chip_offset_c: None,
        pid_max_of_sensors: false,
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

fn profile(d: &Detect) -> Profile {
    Profile {
        device_model: s(c"NerdOCTAXE+"),
        mining_agent: s(c"NerdOCTAXE+"),
        asic_count: 8,
        num_phases: 3,
        imax: 90,
        ifault: 85.0,
        max_difficulty: 2048,
        min_difficulty: 512,
        min_difficulty_dual_pool: 256,
        max_pin: 130.0,
        min_pin: 70.0,
        max_current_a: 15.0,
        fan_labels: [
            s(c"M2 (Use a Y-splitter cable for multiple ASIC fans.)"),
            s(c"M1"),
        ],
        swarm_color: s(c"#11d51e"),
        ..nerdqaxe_plus::profile(d)
    }
}
