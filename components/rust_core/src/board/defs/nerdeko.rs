//! NerdEKO: the NerdQAxe++ with twelve BM1370 on a 6-phase TPS53667.

use super::{nerdqaxe_plus2, Def, HwDef, Regulator, QAXE_HW};
use crate::board::profile::{s, Detect, Profile};

// The build: read by build.rs and tools/boards.py, one line each.
/// `BOARD` of its firmware build
pub(super) const BUILD_NAME: &str = "NERDEKO";
/// its display images (`main/displays/images/themes/<name>`)
pub(super) const DISPLAY_THEME: &str = "NerdEko";
/// its name in release file names; empty: not released
pub(super) const RELEASE_LABEL: &str = "NerdEKO";

pub(super) const DEF: Def = Def {
    build_name: BUILD_NAME,
    display_theme: DISPLAY_THEME,
    release_label: RELEASE_LABEL,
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
