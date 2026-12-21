//! Q1373: the Q1370 with four BM1373; straps on the expander select six
//! phases and Ethernet, and the regulator's device code tells a TPS53667
//! from a TPS53647.

use super::{q1370, Def, Eth, HwDef, Regulator};
use crate::board::profile::{pid, s, Detect, Facts, Profile, PID_DEFAULT};
use crate::board::Hw;
use crate::drivers::fxl6408::Fxl6408;
use crate::drivers::i2c::Master;
use crate::drivers::tps536x7::Tps536x7;
use crate::idf::i2c::SmBus;
use crate::idf::task::delay_ms;
use crate::log::log;
use core::ffi::c_int;

// The build: read by build.rs and tools/boards.py, one line each.
/// `BOARD` of its firmware build
pub(super) const BUILD_NAME: &str = "Q1373";
/// its display images (`main/displays/images/themes/<name>`)
pub(super) const DISPLAY_THEME: &str = "Generic";
/// its name in release file names; empty: not released
pub(super) const RELEASE_LABEL: &str = "Q1373";

pub(super) const DEF: Def = Def {
    build_name: BUILD_NAME,
    display_theme: DISPLAY_THEME,
    release_label: RELEASE_LABEL,
    facts: Facts {
        asic_chip: 3,
        ..q1370::Q1370_FACTS
    },
    profile,
    hw: HwDef {
        regulator: Regulator::Tps53647 { or_tps53667: true },
        mux_cal: Some((1.06, [-25.4; 4])),
        eth: Eth::Strapped,
        ..q1370::Q1370_HW
    },
    detect: Some(detect),
    init: None,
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

/// FXL6408 pins: the 6-phase strap (low: six) and the Ethernet strap
const PHASE_DETECT: u8 = 6;
const ETH_DETECT: u8 = 7;
const TPS53667_DEVICE_CODE: u16 = 0x01f8;

fn detect(hw: &mut Hw) -> Detect {
    let (six_phase, eth, tps53667) = straps(&hw.io);
    hw.has_eth = eth;
    hw.tps53667 = tps53667;
    if six_phase && !tps53667 {
        log!(
            Error,
            c"q1373",
            "6-phase strap set but no TPS53667 found; staying with 4-phase TPS53647"
        );
    }
    Detect {
        tps53667,
        six_phase,
    }
}

/// The straps on the FXL6408 and the regulator's device code; (six
/// phases, ethernet, TPS53667). Defaults without straps: 4 phases,
/// ethernet.
fn straps(io: &Fxl6408) -> (bool, bool, bool) {
    let t = c"q1373";
    let (mut six, mut eth) = (false, true);
    // I2C and the expander are needed here already; init() initializes
    // them again later
    if crate::idf::i2c::init() != 0 {
        log!(
            Error,
            t,
            "I2C init failed; keeping defaults (4 phases, ethernet)"
        );
        return (six, eth, false);
    }
    if !io.init(&mut Master, &mut std::thread::sleep) {
        log!(
            Error,
            t,
            "FXL6408 init failed; keeping defaults (4 phases, ethernet)"
        );
        return (six, eth, false);
    }
    io.enable_pull_up(&mut Master, PHASE_DETECT);
    io.enable_pull_up(&mut Master, ETH_DETECT);
    // let the pins settle
    delay_ms(1);
    match io.read_pin(&mut Master, PHASE_DETECT) {
        Ok(level) => six = !level,
        Err(_) => log!(
            Error,
            t,
            "failed to read phase detect pin; assuming 4 phases"
        ),
    }
    match io.read_pin(&mut Master, ETH_DETECT) {
        Ok(level) => eth = level,
        Err(_) => log!(Error, t, "failed to read ETH detect pin; assuming ethernet"),
    }
    // the regulator by its device code, independent of the phase strap
    // (BOM variants fit the TPS53667 with 4 phases)
    let code = Tps536x7::device_code(&mut SmBus);
    let tps53667 = code == TPS53667_DEVICE_CODE;
    log!(
        Info,
        t,
        "detection: VR device code {code:04x} ({}), {} phases, ethernet {}",
        if tps53667 { "TPS53667" } else { "TPS53647" },
        if six { 6 } else { 4 },
        if eth { "populated" } else { "not populated" }
    );
    (six, eth, tps53667)
}
