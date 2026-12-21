//! Q1373: the Q1370 with four BM1373; straps on the expander select six
//! phases and Ethernet, and the regulator's device code tells a TPS53667
//! from a TPS53647.

use super::{q1370, Def};
use crate::board::profile::{pid, s, Detect, Facts, Profile, PID_DEFAULT};
use core::ffi::c_int;

pub(super) const DEF: Def = Def {
    facts: Facts {
        asic_chip: 3,
        ..q1370::Q1370_FACTS
    },
    profile,
};

static F_Q1373: [u32; 11] = [250, 275, 300, 325, 350, 375, 400, 425, 475, 500, 550];
static V_Q1373: [u32; 11] = [
    980, 990, 1000, 1010, 1020, 1030, 1040, 1050, 1060, 1070, 1080,
];

fn profile(d: &Detect) -> Profile {
    let (f, v): (&'static [u32], &'static [u32]) = (&F_Q1373, &V_Q1373);
    let base = Profile {
        device_model: s(c"Q1373"),
        mining_agent: s(c"Q1373"),
        asic_model: s(c"BM1373"),
        asic_count: 4,
        num_phases: 4,
        // TPS53647 datasheet: Rmon 48.7 kOhm
        imax: (0.85f64 / 48700.0 / 5.0e-3 * 35000.0).round() as c_int,
        ifault: 160.0,
        max_pin: 180.0,
        min_pin: 50.0,
        max_current_a: 15.0,
        frequencies: f,
        voltages: v,
        default_frequency: 425,
        default_voltage_mv: 1010,
        abs_max_frequency: 730,
        abs_min_voltage_mv: 900,
        abs_max_voltage_mv: 1200,
        init_voltage_mv: 1050,
        pid: [pid(60), PID_DEFAULT],
        // PID fan control out of the box
        fan_mode0: 2,
        max_difficulty: 4096,
        min_difficulty: 1024,
        min_difficulty_dual_pool: 512,
        ..q1370::profile(d)
    };
    if d.tps53667 {
        // TPS53667 datasheet: Rmon 33.2 kOhm
        let phases = if d.six_phase { 6 } else { 4 };
        let max_pin = phases as f32 * 45.0;
        Profile {
            tps53667: true,
            imax: (0.85f64 / 33200.0 / 5.0e-3 * 35000.0).round() as c_int,
            num_phases: phases,
            ifault: phases as f32 * 40.0,
            max_pin,
            max_current_a: max_pin / 12.0,
            ..base
        }
    } else {
        // 6 phases need the TPS53667
        base
    }
}
