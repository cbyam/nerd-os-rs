//! NerdHaxe-γ: the NerdQAxe++ with six BM1370 and four phases.

use super::{nerdqaxe_plus2, Def, QAXE_HW};
use crate::board::profile::{s, Detect, Profile};

pub(super) const DEF: Def = Def {
    facts: nerdqaxe_plus2::PLUS2_FACTS,
    profile,
    hw: QAXE_HW,
    detect: None,
    init: Some(nerdqaxe_plus2::probe_rev7),
};

fn profile(d: &Detect) -> Profile {
    Profile {
        device_model: s(c"NerdHaxe-\xce\xb3"),
        mining_agent: s(c"NerdHaxe-\xce\xb3"),
        asic_count: 6,
        num_phases: 4,
        imax: 120,
        ifault: 105.0,
        init_voltage_mv: 0,
        max_pin: 250.0,
        min_pin: 75.0,
        max_current_a: 15.0,
        max_difficulty: 4096,
        min_difficulty: 1024,
        min_difficulty_dual_pool: 256,
        swarm_color: s(c"#00e7e2"),
        ..nerdqaxe_plus2::profile(d)
    }
}
