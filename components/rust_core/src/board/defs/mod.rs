//! One file per board: what it is (its facts), its constants (its
//! profile, built on its family's base the way the former C++ constructors
//! chained), its hardware, and the steps only it has. A new board is a file
//! here, a `BoardId` and a line in `def()`; the board code branches on
//! these definitions, never on board names. build.rs and tools/boards.py
//! read each file's `BUILD_NAME`, `DISPLAY_THEME` and `RELEASE_LABEL` (the
//! display images, the CI and release builds).

use core::ffi::c_int;

use super::power::Variant;
use super::profile::{BoardId, Detect, Facts, Profile};
use super::{Board, EthPins, Hw, Select};

mod nerdaxe;
mod nerdaxe_gaia;
mod nerdaxe_gamma;
mod nerdeko;
mod nerdhaxe_gamma;
mod nerdoctaxe_gamma;
mod nerdoctaxe_plus;
mod nerdqaxe_plus;
mod nerdqaxe_plus2;
mod nerdqx;
mod nexus_s1;
mod q1370;
mod q1373;

#[cfg(test)]
pub(super) use nerdaxe_gaia::GAIA_ETH;

/// A board's definition.
#[derive(Clone, Copy)]
pub(super) struct Def {
    /// `BOARD` of its firmware build
    pub build_name: &'static str,
    /// its display images (build.rs links them by the board file's
    /// `DISPLAY_THEME`; here for the tests)
    #[cfg_attr(not(test), allow(dead_code))]
    pub display_theme: &'static str,
    /// its name in release file names, empty if not released
    /// (tools/boards.py reads the board file's `RELEASE_LABEL`; here for the
    /// tests)
    #[cfg_attr(not(test), allow(dead_code))]
    pub release_label: &'static str,
    pub facts: Facts,
    /// its constants with the hardware detected at boot
    pub profile: fn(&Detect) -> Profile,
    pub hw: HwDef,
    /// detection in the constructor, before the profile is made (straps,
    /// which regulator is fitted)
    pub detect: Option<fn(&mut Hw) -> Detect>,
    /// the board's own steps at the end of its platform's init
    pub init: Option<fn(&Board)>,
}

/// A board's hardware, as the board code needs it.
#[derive(Clone, Copy)]
pub(super) struct HwDef {
    pub regulator: Regulator,
    /// its power sequence; a Classic board runs the Rev7 one once a rev7
    /// regulator is found
    pub sequence: Variant,
    /// an LDO switched by a GPIO of its own (NerdAxe boards)
    pub ldo_pin: Option<c_int>,
    /// TMP451 multiplexers for the chip temperatures: address and select
    pub muxes: &'static [(u8, Select)],
    /// the first multiplexer's calibration (scale, offsets) when not the
    /// TMP451 default
    pub mux_cal: Option<(f32, [f32; 4])>,
    pub chip_temps: ChipTemps,
    pub eth: Eth,
    /// added to the VR temperature when a TPS53667 is detected
    pub tps53667_vr_offset_c: f32,
}

/// The NerdQAxe+ layout's hardware: a TPS53647, the chip temperatures from
/// the board sensors, the HAT header. Boards spell out what differs.
pub(super) const QAXE_HW: HwDef = HwDef {
    regulator: Regulator::Tps53647 { or_tps53667: false },
    sequence: Variant::Classic,
    ldo_pin: None,
    muxes: &[],
    mux_cal: None,
    chip_temps: ChipTemps::None,
    eth: Eth::Hat,
    tps53667_vr_offset_c: 0.0,
};

/// The core voltage regulator.
#[derive(Clone, Copy)]
pub(super) enum Regulator {
    /// a DS4432U trims the core voltage, an INA260 measures the input, the
    /// EMC2101 reads the chip (NerdAxe)
    Ds4432u,
    /// the NerdAxe family's TPS546, with its setup where the default does
    /// not fit
    AxeTps546(Option<Tps546Setup>),
    /// a TPS53647; with `or_tps53667` a TPS53667 when one is detected (run
    /// without phase shedding)
    Tps53647 { or_tps53667: bool },
    /// a TPS53667 with phase shedding
    Tps53667,
}

/// A NerdAxe TPS546's setup before and after its init.
#[derive(Clone, Copy)]
pub(super) struct Tps546Setup {
    /// VIN on, off, undervoltage warning, overvoltage fault (V)
    pub vin: [f32; 4],
    /// IOUT warning and fault (A)
    pub iout: [f32; 2],
    /// VOUT scale loop, minimum and maximum (V)
    pub vout_range: [f32; 3],
    /// the switching frequency set after init (kHz)
    pub frequency_khz: c_int,
}

/// Where the chip temperatures come from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ChipTemps {
    /// not per chip (the board sensors stand in)
    None,
    /// the chips' own sensors, asked every 15 s
    Asics,
    /// the first multiplexer, a channel per chip; logs when it is missing
    Mux,
    /// a multiplexer per four chips; a missing one is skipped
    MuxPerFour,
}

/// The board's Ethernet.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Eth {
    None,
    /// on board, always there
    OnBoard,
    /// on board when the straps say it is populated
    Strapped,
    /// on board when its W5500 answers at these pins at construction
    Probed(EthPins),
    /// a W5500 HAT on the header, unless the CAN extension or a
    /// temperature multiplexer holds its pins
    Hat,
}

pub(super) fn def(id: BoardId) -> Def {
    use BoardId::*;
    match id {
        NerdAxe => nerdaxe::DEF,
        NerdAxeGamma => nerdaxe_gamma::DEF,
        NerdAxeGaia => nerdaxe_gaia::DEF,
        NerdQAxePlus => nerdqaxe_plus::DEF,
        NerdOctaxePlus => nerdoctaxe_plus::DEF,
        NerdQAxePlus2 => nerdqaxe_plus2::DEF,
        NerdQX => nerdqx::DEF,
        NerdHaxeGamma => nerdhaxe_gamma::DEF,
        NerdEko => nerdeko::DEF,
        NerdOctaxeGamma => nerdoctaxe_gamma::DEF,
        Q1370 => q1370::DEF,
        Q1373 => q1373::DEF,
        NexusS1 => nexus_s1::DEF,
    }
}
