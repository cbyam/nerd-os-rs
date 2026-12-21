//! NerdOCTAXE-γ: the NerdQAxe++ with eight BM1370, two TMP451 multiplexers
//! for the chip temperatures, and a TPS53647 (4 phases) or TPS53667 (6
//! phases) told apart by GPIO3.

use super::{nerdqaxe_plus2, ChipTemps, Def, HwDef, Regulator, QAXE_HW};
use crate::board::profile::{s, Detect, Facts, Profile};
use crate::board::{sys, Board, Hw, Select, GPIO_MODE_INPUT, GPIO_PULLDOWN_ONLY};
use crate::idf::task::delay_ms;
use crate::log::log;
use core::ffi::c_int;

// The build: read by build.rs and tools/boards.py, one line each.
/// `BOARD` of its firmware build
pub(super) const BUILD_NAME: &str = "NERDOCTAXEGAMMA";
/// its display images (`main/displays/images/themes/<name>`)
pub(super) const DISPLAY_THEME: &str = "NerdOctaxeGamma";
/// its name in release file names; empty: not released
pub(super) const RELEASE_LABEL: &str = "NerdOCTAXE-Gamma";

pub(super) const DEF: Def = Def {
    build_name: BUILD_NAME,
    display_theme: DISPLAY_THEME,
    release_label: RELEASE_LABEL,
    facts: Facts {
        own_log_tag: c"nerdoctaxegamma",
        ..nerdqaxe_plus2::PLUS2_FACTS
    },
    profile,
    hw: HwDef {
        regulator: Regulator::Tps53647 { or_tps53667: true },
        // two multiplexers on the same select lines
        muxes: &[(0x4c, Select::Gpio(2, 12)), (0x4e, Select::Gpio(2, 12))],
        chip_temps: ChipTemps::MuxPerFour,
        // the TPS53667 reads 8 °C low on this board
        tps53667_vr_offset_c: 8.0,
        ..QAXE_HW
    },
    detect: Some(detect),
    init: Some(init),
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

/// GPIO3: high a TPS53667 (6 phases), low or open a TPS53647
const VR_DETECT: c_int = 3;

fn detect(hw: &mut Hw) -> Detect {
    // SAFETY: plain ESP-IDF GPIO calls on a board pin number, no pointers
    unsafe {
        sys::gpio_reset_pin(VR_DETECT);
        sys::gpio_set_direction(VR_DETECT, GPIO_MODE_INPUT);
        sys::gpio_set_pull_mode(VR_DETECT, GPIO_PULLDOWN_ONLY);
    }
    delay_ms(1);
    // SAFETY: plain ESP-IDF GPIO call on a board pin number, no pointers
    hw.tps53667 = unsafe { sys::gpio_get_level(VR_DETECT) } != 0;
    if hw.tps53667 {
        log!(
            Info,
            c"nerdoctaxegamma",
            "TPS53667 voltage regulator detected (GPIO3=HIGH, 6 phases, 240A max with 24.9kΩ resistor)"
        );
    } else {
        log!(
            Info,
            c"nerdoctaxegamma",
            "TPS53647 voltage regulator detected (GPIO3=LOW, 4 phases, using inherited)"
        );
    }
    Detect {
        tps53667: hw.tps53667,
        ..Detect::default()
    }
}

/// Its two multiplexers, ASICs 0-3 and 4-7. (It skips the rev7 probe: the
/// former board called NerdQaxePlus::initBoard().)
fn init(b: &Board) {
    let mut hw = b.hw();
    for i in 0..2 {
        let ok = hw.mux[i].init(&hw.io);
        hw.has_mux[i] = ok;
        let (addr, range) = if i == 0 {
            ("0x4c", "0-3")
        } else {
            ("0x4e", "4-7")
        };
        if ok {
            log!(
                Info,
                c"nerdoctaxegamma",
                "TMP451 mux {i} found (ASICs {range}, addr {addr})"
            );
        } else {
            log!(
                Warn,
                c"nerdoctaxegamma",
                "TMP451 mux {i} not found (ASICs {range})"
            );
        }
    }
}
