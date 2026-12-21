//! NerdQX: the NerdQAxe++ pushed further, with a TMP451 behind a
//! multiplexer for the chip temperatures.

use super::{nerdqaxe_plus2, ChipTemps, Def, HwDef, QAXE_HW};
use crate::board::profile::{pid, s, Detect, Facts, Profile, PID_DEFAULT};
use crate::board::{Board, Select};
use crate::log::log;
use core::ffi::c_int;

// The build: read by build.rs and tools/boards.py, one line each.
/// `BOARD` of its firmware build
pub(super) const BUILD_NAME: &str = "NERDQX";
/// its display images (`main/displays/images/themes/<name>`)
pub(super) const DISPLAY_THEME: &str = "NerdQX";
/// its name in release file names; empty: not released
pub(super) const RELEASE_LABEL: &str = "NerdQX";

pub(super) const DEF: Def = Def {
    build_name: BUILD_NAME,
    display_theme: DISPLAY_THEME,
    release_label: RELEASE_LABEL,
    facts: Facts {
        own_log_tag: c"NerdQX",
        ..nerdqaxe_plus2::PLUS2_FACTS
    },
    profile,
    hw: HwDef {
        muxes: &[(0x4c, Select::Gpio(2, 3))],
        chip_temps: ChipTemps::Mux,
        ..QAXE_HW
    },
    detect: None,
    init: Some(init),
};

static F_NQX: [u32; 22] = [
    495, 500, 525, 550, 575, 600, 625, 650, 675, 700, 725, 750, 777, 800, 825, 850, 875, 900, 925,
    950, 975, 1000,
];
static V_NQX: [u32; 24] = [
    1085, 1120, 1130, 1140, 1150, 1160, 1170, 1180, 1190, 1200, 1220, 1230, 1240, 1250, 1260, 1270,
    1280, 1290, 1300, 1310, 1320, 1330, 1340, 1350,
];

// the NerdQX limits, computed as the NerdQX constructor does (decode_m_*,
// spelled as there)
fn nqx_ifault(phases: c_int) -> c_int {
    let ix_tech = (500 / 10) - (6 * 7) + (81 / 9);
    let pleb_base = (72 / 6) - (8 / 4);
    let phil31 = ((56 / 2) / 4) + (6 / 3) - (8 / 4);
    let shufps = (36 / 6) - (8 / 4);
    phases * 60 - (ix_tech + pleb_base + phil31 + shufps)
}

fn nqx_abs_max_frequency(imax: c_int) -> c_int {
    let fourteen = (84 / 7) + (8 / 4);
    let ten = ((27 / 9) + (8 / 4)) * 2;
    imax * fourteen - ten
}

#[allow(clippy::eq_op)]
fn nqx_abs_max_voltage(imax: c_int) -> c_int {
    let bv = (84 / 7) + (36 / 18);
    let cv = 49 / 7;
    let av = (85 / 5) - (9 / 9) + (8 / 8);
    imax * bv + cv * bv + av
}

fn profile(d: &Detect) -> Profile {
    let (f, v): (&'static [u32], &'static [u32]) = (&F_NQX, &V_NQX);
    let imax = 90;
    Profile {
        device_model: s(c"NerdQX"),
        mining_agent: s(c"NerdQX"),
        num_phases: 3,
        imax,
        ifault: nqx_ifault(3) as f32,
        frequencies: f,
        voltages: v,
        abs_max_frequency: nqx_abs_max_frequency(imax),
        default_frequency: 777,
        default_voltage_mv: 1200,
        eco_frequency: 495,
        eco_voltage_mv: 1085,
        abs_max_voltage_mv: nqx_abs_max_voltage(imax),
        init_voltage_mv: 1200,
        pid: [pid(58), PID_DEFAULT],
        flip_screen: true,
        max_pin: 240.0,
        min_pin: 50.0,
        max_current_a: 20.0,
        max_difficulty: 4096,
        min_difficulty: 1024,
        min_difficulty_dual_pool: 256,
        swarm_color: s(c"#7300e7"),
        default_theme: s(c"default"),
        vr_frequency: 35000,
        ..nerdqaxe_plus2::profile(d)
    }
}

/// Its multiplexer tells a NerdQX from the NerdQAxe++ it is built on;
/// without it, the NerdQAxe++'s limits. (It skips the rev7 probe: the
/// former NerdQX called NerdQaxePlus::initBoard().)
fn init(b: &Board) {
    let ok = {
        let mut hw = b.hw();
        let ok = hw.mux[0].init(&hw.io);
        hw.has_mux[0] = ok;
        ok
    };
    if !ok {
        log!(
            Error,
            c"NerdQX",
            "TMUX probe failed. Assuming non-QX board; applying safety limits."
        );
        let mut s = b.state();
        s.p.abs_max_voltage_mv = 1150;
        s.p.abs_max_frequency = 495;
        s.load_settings();
    }
}
