//! NerdEKO: the NerdQAxe++ with twelve BM1370 on a 6-phase TPS53667.

use super::{nerdqaxe_plus2, Def, HwDef, Regulator, QAXE_HW};
use crate::board::profile::{s, Detect, Profile};

pub(super) const DEF: Def = Def {
    facts: nerdqaxe_plus2::PLUS2_FACTS,
    profile,
    hw: HwDef {
        regulator: Regulator::Tps53667,
        ..QAXE_HW
    },
    detect: None,
    init: Some(nerdqaxe_plus2::probe_rev7),
};

fn profile(d: &Detect) -> Profile {
    Profile {
        device_model: s(c"NerdEKO"),
        mining_agent: s(c"NerdEKO"),
        asic_count: 12,
        num_phases: 6,
        imax: 240,
        ifault: 235.0,
        init_voltage_mv: 0,
        max_pin: 350.0,
        min_pin: 30.0,
        min_vin: 8.0,
        max_current_a: 25.0,
        max_difficulty: 8192,
        min_difficulty: 2048,
        min_difficulty_dual_pool: 256,
        swarm_color: s(c"#e76500"),
        tps53667: true,
        ..nerdqaxe_plus2::profile(d)
    }
}
