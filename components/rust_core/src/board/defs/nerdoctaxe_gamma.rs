//! NerdOCTAXE-γ: the NerdQAxe++ with eight BM1370, two TMP451 multiplexers
//! for the chip temperatures, and a TPS53647 (4 phases) or TPS53667 (6
//! phases) told apart by GPIO3.

use super::{nerdqaxe_plus2, Def};
use crate::board::profile::{s, Detect, Facts, Profile};

pub(super) const DEF: Def = Def {
    facts: Facts {
        own_log_tag: c"nerdoctaxegamma",
        ..nerdqaxe_plus2::PLUS2_FACTS
    },
    profile,
};

static F_NOG_6PH: [u32; 12] = [525, 550, 575, 600, 625, 650, 675, 700, 725, 750, 775, 800];
static V_NOG_6PH: [u32; 15] = [
    1120, 1130, 1140, 1150, 1160, 1170, 1180, 1190, 1200, 1210, 1220, 1230, 1240, 1250, 1260,
];

fn profile(d: &Detect) -> Profile {
    let base = Profile {
        device_model: s(c"NerdOCTAXE-\xce\xb3"),
        mining_agent: s(c"NerdOCTAXE-\xce\xb3"),
        asic_count: 8,
        max_difficulty: 4096,
        min_difficulty: 1024,
        min_difficulty_dual_pool: 256,
        init_voltage_mv: 0,
        fan_labels: [
            s(c"M2 (Use a Y-splitter cable for multiple ASIC fans.)"),
            s(c"M1"),
        ],
        swarm_color: s(c"#11d51e"),
        ..nerdqaxe_plus2::profile(d)
    };
    if d.tps53667 {
        // 6 phases, 24.9 kOhm: 240 A
        let (f, v): (&'static [u32], &'static [u32]) = (&F_NOG_6PH, &V_NOG_6PH);
        Profile {
            num_phases: 6,
            imax: 240,
            ifault: 235.0,
            max_pin: 300.0,
            min_pin: 30.0,
            max_current_a: 25.0,
            tps53667: true,
            frequencies: f,
            abs_max_frequency: 850,
            voltages: v,
            default_frequency: 700,
            default_voltage_mv: 1210,
            ..base
        }
    } else {
        // 4 phases, 33.2 kOhm: 180 A
        Profile {
            num_phases: 4,
            imax: 180,
            ifault: 160.0,
            max_pin: 250.0,
            min_pin: 50.0,
            max_current_a: 20.0,
            ..base
        }
    }
}
