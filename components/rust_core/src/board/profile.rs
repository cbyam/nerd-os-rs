//! The board profiles' types: the constants of a board (`Profile`), what
//! it is (`Facts`), the boards (`BoardId`) and the hardware detected at boot
//! (`Detect`). Each board's values are in its own file under
//! `board/defs/`, verified against the former constructors by
//! `tests/board_profile.rs`.

use core::ffi::{c_int, CStr};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pid {
    pub target_temp: u16,
    pub p: u16,
    pub i: u16,
    pub d: u16,
}

pub(super) const PID_DEFAULT: Pid = Pid {
    target_temp: 65,
    p: 600,
    i: 10,
    d: 1000,
};

pub(super) const fn pid(target_temp: u16) -> Pid {
    Pid {
        target_temp,
        ..PID_DEFAULT
    }
}

/// The constants of a board.
#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub device_model: &'static CStr,
    pub mining_agent: &'static CStr,
    pub version: c_int,
    pub asic_model: &'static CStr,
    pub asic_count: c_int,
    pub job_interval_ms: c_int,
    pub frequencies: &'static [u32],
    pub voltages: &'static [u32],
    pub default_frequency: c_int,
    pub default_voltage_mv: c_int,
    pub abs_max_frequency: c_int,
    pub abs_min_voltage_mv: c_int,
    pub abs_max_voltage_mv: c_int,
    pub eco_frequency: c_int,
    pub eco_voltage_mv: c_int,
    pub init_voltage_mv: c_int,
    pub num_phases: c_int,
    pub imax: c_int,
    pub ifault: f32,
    pub fan_invert_polarity: bool,
    pub fan_perc: f32,
    pub flip_screen: bool,
    pub num_temp_sensors: c_int,
    pub vr_max_temp: f32,
    pub pid: [Pid; 2],
    /// -1: the Kconfig default
    pub fan_mode0: c_int,
    pub num_fans: c_int,
    pub fan_labels: [&'static CStr; 2],
    pub max_pin: f32,
    pub min_pin: f32,
    pub max_vin: f32,
    pub min_vin: f32,
    pub min_current_a: f32,
    pub max_current_a: f32,
    pub max_difficulty: u32,
    pub min_difficulty: u32,
    pub min_difficulty_dual_pool: u32,
    pub swarm_color: &'static CStr,
    pub default_theme: &'static CStr,
    pub vr_frequency: u32,
    pub has_hash_counter: bool,
    /// a TPS53667 instead of the TPS53647 (Q1373, NerdOCTAXE-γ, NerdEKO)
    pub tps53667: bool,
}

/// The boards (`BOARD_*` in `board_profile.h`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoardId {
    NerdAxe = 0,
    NerdAxeGamma,
    NerdAxeGaia,
    NerdQAxePlus,
    NerdOctaxePlus,
    NerdQAxePlus2,
    NerdQX,
    NerdHaxeGamma,
    NerdEko,
    NerdOctaxeGamma,
    Q1370,
    Q1373,
    /// BitLuck Nexus S1 (board version 1010): the NerdQAxe++ layout with
    /// 4x BM1373, a 4-phase TPS53647 and its own power pins
    NexusS1,
}

impl BoardId {
    pub fn from_int(v: c_int) -> Option<BoardId> {
        use BoardId::*;
        Some(match v {
            0 => NerdAxe,
            1 => NerdAxeGamma,
            2 => NerdAxeGaia,
            3 => NerdQAxePlus,
            4 => NerdOctaxePlus,
            5 => NerdQAxePlus2,
            6 => NerdQX,
            7 => NerdHaxeGamma,
            8 => NerdEko,
            9 => NerdOctaxeGamma,
            10 => Q1370,
            11 => Q1373,
            12 => NexusS1,
            _ => return None,
        })
    }
}

/// The base design a board is built on: how its regulator, LDOs and chip
/// reset are switched, its fan controller, its HAT header and CAN options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    /// the NerdQAxe+ layout: GPIO power and reset pins, an EMC2302, the
    /// HAT header and the CAN extension
    NerdQAxe,
    /// the NerdQAxe+ layout with the Nexus S1's own power pins, its W5500
    /// on board and no CAN extension (GPIO21 is its regulator enable)
    Nexus,
    /// the one-chip NerdAxe boards: their own power pins, an EMC2101, the
    /// TPS546 or the DS4432U, no HAT and no CAN
    Axe,
    /// Q1370/Q1373: power and reset on an FXL6408 expander, CAN on board
    Q1370,
}

/// What a board is, apart from what is detected at boot: the facts the
/// code branches on instead of board names.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Facts {
    pub platform: Platform,
    /// the `asic_chip_t` of its chain: 0 BM1366, 1 BM1368, 2 BM1370,
    /// 3 BM1373
    pub asic_chip: c_int,
    /// added to the board's temperature sensors to estimate the chips'
    /// temperature (the chips are hotter); None: the sensors as read
    pub sensor_chip_offset_c: Option<f32>,
    /// the fan PID follows the hotter of the board sensors and the chips
    /// (the chips' own sensors are too slow for it)
    pub pid_max_of_sensors: bool,
    /// the user chooses whether the fan PID follows the hotter sensor
    /// (`fanPidUseMax`)
    pub pid_use_max_setting: bool,
    /// the log tag of its family and of its own steps
    pub log_tag: &'static CStr,
    pub own_log_tag: &'static CStr,
}

impl BoardId {
    /// Every board, in id order.
    pub const ALL: [BoardId; 13] = {
        use BoardId::*;
        [
            NerdAxe,
            NerdAxeGamma,
            NerdAxeGaia,
            NerdQAxePlus,
            NerdOctaxePlus,
            NerdQAxePlus2,
            NerdQX,
            NerdHaxeGamma,
            NerdEko,
            NerdOctaxeGamma,
            Q1370,
            Q1373,
            NexusS1,
        ]
    };

    /// The board of a `BOARD` build name.
    pub fn from_build_name(name: &str) -> Option<BoardId> {
        use BoardId::*;
        Some(match name {
            "NERDAXE" => NerdAxe,
            "NERDAXEGAMMA" => NerdAxeGamma,
            "NERDAXEGAIA" => NerdAxeGaia,
            "NERDQAXEPLUS" => NerdQAxePlus,
            "NERDOCTAXEPLUS" => NerdOctaxePlus,
            "NERDQAXEPLUS2" => NerdQAxePlus2,
            "NERDQX" => NerdQX,
            "NERDHAXEGAMMA" => NerdHaxeGamma,
            "NERDEKO" => NerdEko,
            "NERDOCTAXEGAMMA" => NerdOctaxeGamma,
            "Q1370" => Q1370,
            "Q1373" => Q1373,
            "NEXUSS1" => NexusS1,
            _ => return None,
        })
    }

    /// The board the firmware is built for (`BOARD`, build.rs); None in
    /// host builds.
    pub fn built() -> Option<BoardId> {
        Self::from_build_name(crate::config::sdkconfig::BOARD)
    }

    /// What the board is (its board file, `board/defs/`).
    pub fn facts(self) -> Facts {
        super::defs::def(self).facts
    }
}

/// The detected hardware options.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Detect {
    /// the VR is a TPS53667 (Q1373: device code, NerdOCTAXE-γ: GPIO3)
    pub tps53667: bool,
    /// Q1373: the 6-phase strap
    pub six_phase: bool,
}

/// Keeps the board files' strings as the former constructors spelled them.
pub(super) fn s(c: &'static CStr) -> &'static CStr {
    c
}

/// The profile of `board` with the detected options (its board file,
/// `board/defs/`).
pub fn profile(board: BoardId, d: &Detect) -> Profile {
    (super::defs::def(board).profile)(d)
}
