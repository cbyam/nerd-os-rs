//! One file per board: what it is (its facts) and its constants (its
//! profile, built on its family's base the way the former C++ constructors
//! chained). A new board is a file here, a `BoardId` and a line in `def()`.

use super::profile::{BoardId, Detect, Facts, Profile};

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

/// A board's definition.
#[derive(Clone, Copy)]
pub(super) struct Def {
    pub facts: Facts,
    /// its constants with the hardware detected at boot
    pub profile: fn(&Detect) -> Profile,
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
