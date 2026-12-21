//! NerdAxeGamma: the NerdAxe with one BM1370 and a TPS546.

use super::{nerdaxe, nerdqaxe_plus2::V_BM1370, Def, HwDef, Regulator};
use crate::board::power::Variant;
use crate::board::profile::{pid, s, Detect, Facts, Platform, Profile, PID_DEFAULT};
use crate::mining::asic::Chip;

pub(super) const DEF: Def = Def {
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
