//! NerdAxeGaia: the NerdAxe with one BM1373, a TPS546 and a switched LDO;
//! Ethernet when its W5500 answers.

use super::{nerdaxe, Def};
use crate::board::profile::{pid, s, Detect, Facts, Platform, Profile, PID_DEFAULT};
use crate::mining::asic::Chip;

pub(super) const DEF: Def = Def {
    facts: Facts {
        platform: Platform::Axe,
        asic_chip: 3,
        sensor_chip_offset_c: None,
        pid_max_of_sensors: false,
        pid_use_max_setting: false,
        log_tag: c"nerdaxeGaia",
        own_log_tag: c"nerdaxeGaia",
    },
    profile,
};

static F_GAIA: [u32; 9] = [300, 320, 340, 350, 360, 380, 400, 420, 440];
static V_GAIA: [u32; 8] = [900, 920, 940, 960, 980, 1000, 1020, 1040];

fn profile(d: &Detect) -> Profile {
    let (f, v): (&'static [u32], &'static [u32]) = (&F_GAIA, &V_GAIA);
    Profile {
        device_model: s(c"NerdAxeGaia"),
        mining_agent: s(c"NerdAxe"),
        asic_model: s(c"BM1373"),
        version: 200,
        frequencies: f,
        voltages: v,
        default_frequency: 350,
        default_voltage_mv: 940,
        abs_min_voltage_mv: 800,
        abs_max_voltage_mv: 1300,
        init_voltage_mv: 1000,
        flip_screen: false,
        vr_max_temp: 105.0,
        pid: [pid(60), PID_DEFAULT],
        max_pin: 40.0,
        max_vin: 13.2,
        min_vin: 10.8,
        max_current_a: 6.0,
        max_difficulty: 2048,
        min_difficulty: 512,
        min_difficulty_dual_pool: 256,
        default_theme: s(c"gaia"),
        vr_frequency: Chip::Bm1373.default_vr_frequency(),
        ..nerdaxe::profile(d)
    }
}
