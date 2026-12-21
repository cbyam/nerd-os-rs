//! NerdAxeGaia: the NerdAxe with one BM1373, a TPS546 and a switched LDO;
//! Ethernet when its W5500 answers.

use super::{nerdaxe, Def, Eth, HwDef, Regulator, Tps546Setup};
use crate::board::power::Variant;
use crate::board::profile::{pid, s, Detect, Facts, Platform, Profile, PID_DEFAULT};
use crate::board::EthPins;
use crate::mining::asic::Chip;
use core::ffi::c_int;

// The build: read by build.rs and tools/boards.py, one line each.
/// `BOARD` of its firmware build
pub(super) const BUILD_NAME: &str = "NERDAXEGAIA";
/// its display images (`main/displays/images/themes/<name>`)
pub(super) const DISPLAY_THEME: &str = "NerdAxeGaia";
/// its name in release file names; empty: not released
pub(super) const RELEASE_LABEL: &str = "NerdAxeGaia";

pub(super) const DEF: Def = Def {
    build_name: BUILD_NAME,
    display_theme: DISPLAY_THEME,
    release_label: RELEASE_LABEL,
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
    hw: HwDef {
        regulator: Regulator::AxeTps546(Some(Tps546Setup {
            vin: [10.5, 9.5, 10.5, 14.0],
            iout: [28.0, 33.0],
            // the BM1373 runs at 0.9..1.04 V: with the 1:2 divider that is
            // inside the recommended VOUT_COMMAND range (0.5..1.5 V,
            // TPS546D24A datasheet table 7-1; with 0.25 it is 1..3 V), and
            // 1.4 V is the highest valid VOUT_COMMAND there (table 7-34)
            vout_range: [0.5, 0.8, 1.4],
            frequency_khz: 400,
        })),
        sequence: Variant::AxeGaia,
        ldo_pin: Some(GAIA_LDO_EN),
        eth: Eth::Probed(GAIA_ETH),
        ..nerdaxe::AXE_HW
    },
    detect: None,
    init: None,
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

/// its LDO enable
const GAIA_LDO_EN: c_int = 12;
/// its on-board W5500
pub(in crate::board) const GAIA_ETH: EthPins = EthPins {
    sclk: 10,
    mosi: 3,
    miso: 16,
    cs: 21,
};
