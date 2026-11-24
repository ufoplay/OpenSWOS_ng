//! A world's UEFA coefficients (upstream src/uefa_coef.c's `UefaCoef_*`, include/uefa_coef.h;
//! the SWOS 96/97 Mod's tools/uefacoef.py, MIT, Davide Lorigliola; docs/PLAN.md M5 #9b8). Today
//! their seeds (`rules/uefa_seeds.json`, upstream `WorldUefaSeeds`): the world's UEFA
//! associations in the pack's order (the ranking's on a tie), each its last 5 seasons'
//! coefficients (thousandths of points, oldest first); the clubs', a season's units each
//! (eighths of a point: the coefficient * 8 / 5); the association with a cup winner and no
//! league. A career starts its coefficients from them.

use openswos_common::{TeamFileNumber, TeamId};

/// The seasons a coefficient sums (the ring's, `seasons[5]`).
pub const SEASONS: usize = 5;

/// A world's UEFA association's seed (`WorldUefaCountry`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SeedAssociation {
    /// Its league's team file.
    pub country: TeamFileNumber,
    /// Its last 5 seasons, thousandths of points, oldest first.
    pub seasons: [u32; SEASONS],
}

/// A club's seed (`WorldUefaClub`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SeedClub {
    /// The club.
    pub team: TeamId,
    /// A season's units.
    pub units: u16,
}

/// A world's coefficients' seeds (`WorldUefaSeeds`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UefaSeeds {
    /// The UEFA associations, in the pack's order.
    pub associations: Vec<SeedAssociation>,
    /// The clubs.
    pub clubs: Vec<SeedClub>,
    /// The association with a cup winner and no league (`cupOnly`).
    pub cup_only: TeamFileNumber,
}
