//! The codes of a play-off's spec (upstream src/rules/sr_gplay.c, `SR_KIND_*`): its kind, where
//! an entrant comes from, who hosts a tie and what a tie level after its regulation time plays.
//!
//! Copyright (c) 2026 Davide Lorigliola, Ben Baker. MIT licence (`LICENSE-MIT` beside this
//! module).

use openswos_common::code_enum;

code_enum! {
    /// What a play-off decides (its spec's first byte).
    pub(crate) enum PlayOffKind: u8 {
        /// None: the spec's end.
        None = 0,
        /// A promotion.
        Promotion = 1,
        /// A placement, which the season end does not play.
        Placement = 3,
        /// A play-out.
        PlayOut = 4,
        /// A title (`SR_KIND_TITLE`).
        Title = 5,
        /// A place in Europe (`SR_KIND_CONTINENTAL`).
        Continental = 6,
        /// A promedio's relegation: no entrants, no rounds (`SR_KIND_PROMEDIO`).
        Promedio = 7,
        /// A stage title (`SR_KIND_STAGE`).
        Stage = 8,
    }
}

code_enum! {
    /// Where a play-off's entrant comes from (its first byte).
    pub(crate) enum EntrantSource: u8 {
        /// A place in a division.
        Place = 0,
        /// A place in a stage's kept table.
        StagePlace = 3,
        /// The previous play-off's loser.
        PreviousLoser = 4,
        /// A stage title's champion or runner-up.
        Finalist = 5,
        /// A seed of a split season's stages.
        SplitSeed = 6,
        /// A seed of the stage titles.
        TitleSeed = 7,
        /// A team by its word.
        Team = 8,
    }
}

code_enum! {
    /// A tie's host.
    pub(crate) enum TieHost: u8 {
        /// As listed: the first club.
        Listed = 0,
        /// The better placed.
        Better = 1,
        /// Drawn.
        Drawn = 2,
        /// None: a neutral ground.
        Neutral = 3,
    }
}

code_enum! {
    /// What a tie level after its regulation time plays.
    pub(crate) enum TieLevel: u8 {
        /// Nothing: the better placed goes through.
        Better = 0,
        /// Extra time, then penalties.
        ExtraTimePenalties = 1,
        /// Extra time, then the better placed.
        ExtraTimeBetter = 2,
        /// Penalties.
        Penalties = 3,
        /// Away goals, then penalties.
        AwayPenalties = 4,
        /// Away goals, then the better placed.
        AwayBetter = 5,
    }
}

code_enum! {
    /// A tie's legs: any other count is played as two.
    pub(crate) enum TieLegs: u8 {
        /// A single match.
        One = 1,
        /// Two legs.
        Two = 2,
        /// A best of three.
        Series = 3,
    }
}

/// The wins that take a series (best of three).
pub(crate) const SERIES_WINS: u8 = 2;
