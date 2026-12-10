//! A cup of a level of grouped divisions the career simulates but for its club's ties (upstream
//! src/world_cupd.c, include/world_cupd.h; the SWOS 96/97 Mod's tools/gplay.c `cd_*`, MIT,
//! Davide Lorigliola: World 2026-27's Coppa Italia Serie D). Its clubs are more than the game's
//! cups hold, so the cup is its own: a table of rounds and ties (`rules/simulated_cups.json`),
//! stepped as the calendar advances. Each round whose week has come is decided tie by tie: in
//! the world's first season by its real result when known, else by strength (its clubs' best
//! eleven's prices, squared: the Mod's `statesim`). From the second season its first two rounds
//! are drawn from the level's clubs ([`grouped_cup_rounds`]), its later rounds a fixed bracket.
//!
//! The career club's tie is played: a contest of one tie built into the play-offs' slot as soon
//! as both its clubs are known ([`LevelCupBuild::Tie`]). From the round of 64 a club still in it
//! plays the rest as the game's own knockout in the league cup's slot
//! ([`LevelCupBuild::RoundOf64`]), each later round laid out by the table
//! ([`LevelCup::arrange_next_round`]), its results back into it ([`LevelCup::tie_decided`]).
//!
//! A side is a team word as the Mod's: its file low, its ordinal high (`{file, ordinal}` words,
//! the file high, are the records'); an earlier tie's winner (`index << 8 | 0xFF`); a winner of
//! the previous round drawn (`0xFEFF`); or a club outside the team files (0), which loses.
//!
//! Copyright (c) 2026 Davide Lorigliola, Ben Baker. MIT licence (`LICENSE-MIT` beside the rules
//! library, src/core/src/competition/rules_library/).

mod slots;
mod step;

use openswos_common::{TeamFileNumber, TeamId, TeamOrdinal};
use openswos_world_rules_resource::{LevelCup as LevelCupData, TieSide};
use thiserror::Error;

pub use self::slots::LevelCupRestore;
use super::rules_library::{GroupedCup, GroupedCupEnd, RulesError, SIDES};
use super::slot_cup::SlotCup;
use super::team_pool::{POOL_SLOTS, TeamPools};
pub use crate::competition::slot_cup::SlotTie;
use crate::world::TeamNumbering;

/// The ties a season's cup holds at most (`WORLD_CUPD_TIES`).
pub const TIES: usize = 168;

/// The previous round's ties a round of drawn pairs draws from (`sd[4]`).
pub const DRAWN_TIES: usize = 4;

/// A side's word of no club known yet (`0xFFFF`).
pub const UNDECIDED: u16 = 0xFFFF;

/// A side's word of a club outside the team files (0): it loses.
const OUTSIDE: u16 = 0;

/// A side's low byte that makes it an earlier tie's winner (`CD_ISREF`: a file is never 255).
const TIE_REF: u16 = 0xFF;

/// A side drawn from the previous round's winners (`CD_DRAWN`).
const DRAWN: u16 = 0xFEFF;

/// A side of a tie: the first (its listed `a`) or the second.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Side {
    /// The first.
    #[default]
    First,
    /// The second.
    Second,
}

impl Side {
    /// The side's index (`sd`: 0 the first, 1 the second).
    #[must_use]
    pub fn index(self) -> usize {
        match self {
            Self::First => 0,
            Self::Second => 1,
        }
    }

    /// The second side when `second`, else the first.
    #[must_use]
    pub fn of(second: bool) -> Self {
        if second { Self::Second } else { Self::First }
    }
}

/// The cup's state this season (`WorldCupDState`, `g_worldCupD`: saved with the career). A save
/// read back holds a valid one: at most [`PRELIMINARY_TIES`](super::rules_library::PRELIMINARY_TIES)
/// preliminary ties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelCupState {
    /// The world's seasons ended plus 1 it is of, 0 not started.
    pub season: u8,
    /// The round to come.
    pub round: u8,
    /// The round (plus 1) whose pairs are drawn.
    pub drawn: u8,
    /// Each tie's winner, none not decided (`res`: 0, 1, 2).
    pub results: [Option<Side>; TIES],
    /// Each tie's host, its first leg's (`home`).
    pub hosts: [Side; TIES],
    /// A drawn round's ties: the previous round's, drawn (`sd`).
    pub drawn_ties: [u8; DRAWN_TIES],
    /// The career club's tie is in the play-offs' slot.
    pub built: bool,
    /// Which (`bt`).
    pub built_tie: u8,
    /// Its weeks: the first leg's, the second's (`d1`, `d2`).
    pub weeks: [u8; 2],
    /// Its legs.
    pub legs: u8,
    /// Its clubs, the host first (`teamA`, `teamB`: `{file, ordinal}` words).
    pub teams: [u16; 2],
    /// This season's first two rounds drawn, not the table's (`gen`).
    pub generated: bool,
    /// Their preliminary ties (`np`).
    pub preliminary: u8,
    /// Their sides: tie `t`'s `2t` and `2t + 1`.
    pub sides: [u16; SIDES],
    /// The rest played in the league cup's slot from this round plus 1, 0 not.
    pub slot2: u8,
}

impl Default for LevelCupState {
    /// A new career's (upstream `CupD_Reset`).
    fn default() -> Self {
        Self {
            season: 0,
            round: 0,
            drawn: 0,
            results: [None; TIES],
            hosts: [Side::First; TIES],
            drawn_ties: [0; DRAWN_TIES],
            built: false,
            built_tie: 0,
            weeks: [0; 2],
            legs: 0,
            teams: [0; 2],
            generated: false,
            preliminary: 0,
            sides: [0; SIDES],
            slot2: 0,
        }
    }
}

/// What last season's end left for this season's draw (`s_end`, `s_ranked`): the session's, not
/// saved (a career loaded draws its clubs in a random order).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LevelCupSession {
    /// The final tables' places and the pool's arrivals.
    pub end: GroupedCupEnd,
    /// The world's seasons ended plus 1 they are of, 0 none.
    pub ranked: u8,
}

/// The career's facts a step reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelCupCareer {
    /// The career club's team word (its file low: `career_word`).
    pub club: u16,
    /// The play-offs' slot can take the club's tie (`slot4_free`: no world play-off, and
    /// nothing in the slot, the cup's own tie, or a world's tie decided).
    pub play_offs_slot_free: bool,
    /// The league cup's slot holds a contest (`_tertiaryCompetitionPtr`).
    pub league_cup_slot_taken: bool,
}

/// A contest the cup builds into one of the career's slots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LevelCupBuild {
    /// The career club's tie, into the play-offs' slot.
    Tie(SlotCup),
    /// The rest of the cup from the round of 64, into the league cup's slot.
    RoundOf64(SlotCup),
}

/// Why the cup cannot be stepped as upstream's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LevelCupError {
    /// A club's global number past the season's offsets (upstream reads past them).
    #[error("the season's offsets hold no club {0}")]
    OffsetPast(usize),
    /// The rules library's refusal of the season's draw.
    #[error(transparent)]
    Draw(#[from] RulesError),
}

/// The cup as a world plays it: its data, the world's numbering, the career's pools and
/// seasons.
#[derive(Debug, Clone, Copy)]
pub struct LevelCup<'a> {
    /// Its data, valid (the world's check: its rounds and ties within the tables).
    pub data: &'a LevelCupData,
    /// The world's team numbering.
    pub numbering: &'a TeamNumbering,
    /// The career's pools' identities.
    pub pools: &'a TeamPools,
    /// The world's seasons ended (`g_worldCups.seasons`).
    pub seasons: u8,
    /// The world's first year.
    pub first_year: u16,
}

/// The year the Mod's season byte counts from (`GP_SEAS`).
const MOD_YEAR_BASE: u16 = 1900;

/// A club's strength at least, and an unknown identity's (`5`).
const LEAST_STRENGTH: u32 = 5;

impl LevelCup<'_> {
    /// The Mod's season byte (`gp_seas`: the year from 1900, the seasons past it).
    fn mod_season(&self) -> u32 {
        u32::from(self.first_year.wrapping_sub(MOD_YEAR_BASE)) + u32::from(self.seasons)
    }

    /// The world's first season (`first_season`).
    fn first_season(&self) -> bool {
        self.seasons == 0
    }

    /// This season's mark (`seasons + 1`).
    fn this_season(&self) -> u8 {
        self.seasons.wrapping_add(1)
    }

    /// The rounds.
    fn rounds(&self) -> usize {
        self.data.rounds.len()
    }

    /// The level the rules library draws from.
    fn level(&self) -> GroupedCup {
        GroupedCup {
            rounds: u8::try_from(self.rounds()).unwrap_or(u8::MAX),
            first: self.data.first_division,
            groups: self.data.groups,
        }
    }

    /// Whether this season's first rounds are drawn (`cd_gen`).
    fn generated(&self, state: &LevelCupState) -> bool {
        !self.first_season() && state.generated
    }

    /// Round `round`'s ties (`cd_n`).
    fn ties_of(&self, state: &LevelCupState, round: usize) -> usize {
        if !self.generated(state) {
            return usize::from(self.data.rounds[round].ties);
        }
        if round == 0 {
            usize::from(state.preliminary)
        } else {
            1 << (self.rounds() - 1 - round)
        }
    }

    /// Round `round`'s first tie (`cd_first`).
    fn first_of(&self, state: &LevelCupState, round: usize) -> usize {
        if !self.generated(state) {
            return usize::from(self.data.rounds[round].first_tie);
        }
        (0..round).map(|earlier| self.ties_of(state, earlier)).sum()
    }

    /// The ties of round `round` this season, none past its rounds.
    #[must_use]
    pub fn round_ties(&self, state: &LevelCupState, round: usize) -> std::ops::Range<usize> {
        if round >= self.rounds() {
            return 0..0;
        }
        let first = self.first_of(state, round);
        first..first + self.ties_of(state, round)
    }

    /// The season's ties (`cd_ties`).
    fn ties(&self, state: &LevelCupState) -> usize {
        if self.generated(state) {
            self.first_of(state, self.rounds())
        } else {
            self.data.ties.len()
        }
    }

    /// The round of tie `tie`.
    fn round_of(&self, state: &LevelCupState, tie: usize) -> usize {
        let mut round = 0;
        while round + 1 < self.rounds() && tie >= self.first_of(state, round + 1) {
            round += 1;
        }
        round
    }

    /// Tie `tie`'s side `side` as listed (`cd_raw`): a club's word, an earlier tie's winner,
    /// drawn, or outside. A tie past the table's, or a drawn round's side past the drawn sides
    /// (a save's), is undecided (upstream reads past them).
    fn raw(&self, state: &LevelCupState, tie: usize, side: Side) -> u16 {
        if !self.generated(state) {
            return self
                .data
                .ties
                .get(tie)
                .map_or(UNDECIDED, |listed| word_of(listed.sides[side.index()]));
        }
        let round = self.round_of(state, tie);
        if round < 2 {
            return state
                .sides
                .get(2 * tie + side.index())
                .copied()
                .unwrap_or(UNDECIDED);
        }
        if self.data.rounds[round].drawn_pairs {
            return DRAWN;
        }
        let earlier = self.first_of(state, round - 1) + 2 * (tie - self.first_of(state, round));
        tie_ref(earlier + side.index())
    }

    /// Tie `tie`'s side `side` (`cd_side`): a club's word, 0 outside, [`UNDECIDED`] not known.
    #[must_use]
    pub fn side(&self, state: &LevelCupState, tie: usize, side: Side) -> u16 {
        // An earlier tie's winner's, a step back at a time: a save's tie of a later one would
        // loop (upstream recurses without end), so the steps stop at the season's ties.
        let (mut tie, mut side) = (tie, side);
        for _ in 0..=TIES {
            let value = self.raw(state, tie, side);
            if value & TIE_REF != TIE_REF {
                return value;
            }
            let mut index = usize::from(value >> u8::BITS);
            if value == DRAWN {
                let round = self.round_of(state, tie);
                let at = 2 * (tie - self.first_of(state, round)) + side.index();
                index = usize::from(state.drawn_ties.get(at).copied().unwrap_or(0));
            }
            let won = (index < self.ties(state))
                .then(|| state.results.get(index).copied().flatten())
                .flatten();
            let Some(won) = won else {
                return UNDECIDED;
            };
            (tie, side) = (index, won);
        }
        UNDECIDED
    }

    /// Tie `tie`'s two sides.
    fn sides(&self, state: &LevelCupState, tie: usize) -> (u16, u16) {
        (
            self.side(state, tie, Side::First),
            self.side(state, tie, Side::Second),
        )
    }

    /// Whether club `club` hosted tie `tie` (`cd_hosted`).
    fn hosted(&self, state: &LevelCupState, tie: usize, club: u16) -> bool {
        state
            .hosts
            .get(tie)
            .is_some_and(|&host| self.side(state, tie, host) == club)
    }

    /// Club `word`'s strength squared (`cd_str`): its slot's identity's (the pool's when the
    /// slot took one), at least 5.
    fn strength(&self, word: u16) -> u32 {
        let slot = self.numbering.slot(team_of(word));
        let identity = self
            .pools
            .state(self.data.country)
            .and_then(|pool| pool.map.get(usize::from(slot)).copied().flatten())
            .map_or(usize::from(slot), usize::from);
        let strength = if identity < POOL_SLOTS {
            self.data.strength.get(identity)
        } else {
            self.data.pool_strength.get(identity - POOL_SLOTS)
        }
        .map_or(LEAST_STRENGTH, |&strength| u32::from(strength))
        .max(LEAST_STRENGTH);
        strength.wrapping_mul(strength)
    }
}

/// A team word's club: its file the low byte, its ordinal the high.
fn team_of(word: u16) -> TeamId {
    let [file, ordinal] = word.to_le_bytes();
    TeamId {
        file: TeamFileNumber(file),
        ordinal: TeamOrdinal(ordinal),
    }
}

/// The word of a listed side.
fn word_of(side: TieSide) -> u16 {
    match side {
        TieSide::Club { file, ordinal } => u16::from_le_bytes([file, ordinal]),
        TieSide::WinnerOf(tie) => tie_ref(usize::from(tie)),
        TieSide::Drawn => DRAWN,
        TieSide::Outside => OUTSIDE,
    }
}

/// An earlier tie's winner as a side (`CD_REF`). Faithful to the original: the index is a byte.
fn tie_ref(tie: usize) -> u16 {
    let [low, ..] = tie.to_le_bytes();
    u16::from_le_bytes([u8::MAX, low])
}

/// Whether `club` plays tie `(first, second)`, both its clubs known.
fn plays(club: u16, (first, second): (u16, u16)) -> bool {
    (first == club || second == club) && known(first) && known(second)
}

/// Whether a side is a club of the team files (not outside, not undecided).
fn known(side: u16) -> bool {
    side != OUTSIDE && side != UNDECIDED
}

#[cfg(test)]
pub(crate) mod tests {
    use openswos_world_rules_resource::{LevelCupRound, LevelCupTie, RoundHost, TieWinner};

    use super::*;
    use crate::competition::team_pool::PoolState;

    /// The cup's country (Italy's file).
    pub(crate) const COUNTRY: u8 = 20;

    /// Club `ordinal` of the country's file as a side.
    pub(crate) fn club(ordinal: u8) -> TieSide {
        TieSide::Club {
            file: COUNTRY,
            ordinal,
        }
    }

    /// Club `ordinal`'s team word.
    pub(crate) fn word(ordinal: u8) -> u16 {
        u16::from_le_bytes([COUNTRY, ordinal])
    }

    /// A round of `ties` ties from `first_tie`, in week `week`.
    pub(crate) fn round(week: u8, ties: u8, first_tie: u16) -> LevelCupRound {
        LevelCupRound {
            week,
            second_week: 0,
            legs: 1,
            host: RoundHost::Listed,
            ties,
            drawn_pairs: false,
            penalties: true,
            first_tie,
        }
    }

    /// A tie of `sides`, its real winner `winner`.
    pub(crate) fn tie(sides: [TieSide; 2], winner: Option<TieWinner>) -> LevelCupTie {
        LevelCupTie { sides, winner }
    }

    /// A cup of three rounds: clubs 1 to 8 in four ties (club 8's against a club outside the
    /// files, club 1's won by club 2), two ties of their winners, their winners drawn into the
    /// final over two legs; club `n`'s strength `10 n`.
    pub(crate) fn data() -> LevelCupData {
        let mut last = round(100, 1, 6);
        last.second_week = 104;
        last.legs = 2;
        last.drawn_pairs = true;
        last.host = RoundHost::Alternate;
        LevelCupData {
            country: COUNTRY,
            tie_comp_id: 201,
            round_of_64_comp_id: 202,
            names: ["LEVEL CUP".to_owned(), "LEVEL".to_owned()],
            rounds: vec![round(10, 4, 0), round(30, 2, 4), last],
            ties: vec![
                tie([club(1), club(2)], Some(TieWinner::Second)),
                tie([club(3), club(4)], None),
                tie([club(5), club(6)], None),
                tie([club(7), TieSide::Outside], None),
                tie([TieSide::WinnerOf(0), TieSide::WinnerOf(1)], None),
                tie([TieSide::WinnerOf(2), TieSide::WinnerOf(3)], None),
                tie([TieSide::Drawn, TieSide::Drawn], None),
            ],
            first_division: 5,
            groups: 2,
            base: (0..POOL_SLOTS)
                .map(|slot| (1..=8).contains(&slot).then_some(5))
                .collect(),
            strength: (0..POOL_SLOTS)
                .map(|slot| u16::try_from(slot * 10).unwrap_or(u16::MAX))
                .collect(),
            pool_strength: vec![300],
        }
    }

    /// A numbering of every file from 0.
    pub(crate) fn numbering() -> TeamNumbering {
        TeamNumbering::of_second_files(Vec::new())
    }

    /// The cup of `data` in its world's first season (2026).
    pub(crate) fn cup<'a>(
        data: &'a LevelCupData,
        numbering: &'a TeamNumbering,
        pools: &'a TeamPools,
    ) -> LevelCup<'a> {
        LevelCup {
            data,
            numbering,
            pools,
            seasons: 0,
            first_year: 2026,
        }
    }

    #[test]
    fn a_side_s_index_and_its_side_agree() {
        assert_eq!(Side::of(false).index(), 0);
        assert_eq!(Side::of(true).index(), 1);
        assert_eq!(Side::default(), Side::First);
    }

    #[test]
    fn the_first_season_reads_the_table() {
        let (data, numbering, pools) = (data(), numbering(), TeamPools::new());
        let cup = cup(&data, &numbering, &pools);
        let mut state = LevelCupState::default();
        assert_eq!(cup.mod_season(), 126);
        assert_eq!((cup.rounds(), cup.ties(&state)), (3, 7));
        assert_eq!((cup.ties_of(&state, 1), cup.first_of(&state, 2)), (2, 6));
        assert_eq!(cup.round_of(&state, 5), 1);
        assert_eq!(
            (cup.round_ties(&state, 1), cup.round_ties(&state, 3)),
            (4..6, 0..0)
        );
        assert_eq!(cup.side(&state, 3, Side::Second), OUTSIDE);
        assert_eq!(cup.side(&state, 4, Side::First), UNDECIDED);
        state.results[0] = Some(Side::Second);
        assert_eq!(cup.side(&state, 4, Side::First), word(2));
        assert_eq!(cup.sides(&state, 0), (word(1), word(2)));
        // The final's drawn sides: tie 5's, then tie 4's winner.
        state.drawn_ties = [5, 4, 0, 0];
        state.results[4] = Some(Side::First);
        state.results[5] = Some(Side::Second);
        state.results[3] = Some(Side::First);
        assert_eq!(cup.sides(&state, 6), (word(7), word(2)));
        state.hosts[4] = Side::First;
        assert!(cup.hosted(&state, 4, word(2)));
        assert!(!cup.hosted(&state, 4, word(3)));
    }

    #[test]
    fn a_later_season_reads_its_drawn_rounds() {
        let (data, numbering, pools) = (data(), numbering(), TeamPools::new());
        let mut cup = cup(&data, &numbering, &pools);
        cup.seasons = 1;
        let mut state = LevelCupState {
            generated: true,
            preliminary: 1,
            ..LevelCupState::default()
        };
        // A preliminary tie, then two ties (1 << (3 - 1 - 1)), then the final.
        assert_eq!(cup.mod_season(), 127);
        assert_eq!((cup.ties_of(&state, 1), cup.ties(&state)), (2, 4));
        assert_eq!(cup.round_ties(&state, 2), 3..4);
        state.sides[..6].copy_from_slice(&[word(1), word(2), tie_ref(0), word(3), word(4), 0]);
        assert_eq!(cup.side(&state, 1, Side::Second), word(3));
        assert_eq!(cup.side(&state, 2, Side::Second), OUTSIDE);
        assert_eq!(cup.side(&state, 1, Side::First), UNDECIDED);
        state.results[0] = Some(Side::First);
        assert_eq!(cup.side(&state, 1, Side::First), word(1));
        // The final is drawn: its sides the drawn ties' winners.
        assert_eq!(cup.raw(&state, 3, Side::First), DRAWN);
        // A tie of itself from a save is undecided, not an endless loop.
        state.sides[0] = tie_ref(0);
        state.results[0] = Some(Side::First);
        assert_eq!(cup.side(&state, 0, Side::First), UNDECIDED);
        // Past the drawn sides: undecided.
        state.preliminary = 120;
        assert_eq!(cup.raw(&state, 110, Side::First), UNDECIDED);
    }

    #[test]
    fn a_later_bracket_pairs_the_round_before_s_winners() {
        let mut data = data();
        data.rounds[2].drawn_pairs = false;
        let (numbering, pools) = (numbering(), TeamPools::new());
        let mut cup = cup(&data, &numbering, &pools);
        cup.seasons = 1;
        let state = LevelCupState {
            generated: true,
            preliminary: 2,
            ..LevelCupState::default()
        };
        // Round 2's tie 0 (tie 4): round 1's ties 2 and 3.
        assert_eq!(cup.raw(&state, 4, Side::First), tie_ref(2));
        assert_eq!(cup.raw(&state, 4, Side::Second), tie_ref(3));
    }

    #[test]
    fn a_club_s_strength_is_its_identity_s_squared() {
        let data = data();
        let numbering = numbering();
        let mut map = vec![None; POOL_SLOTS];
        map[3] = Some(u16::try_from(POOL_SLOTS).expect("a pool identity"));
        map[4] = Some(u16::try_from(POOL_SLOTS + 1).expect("a pool identity"));
        map[5] = Some(6);
        let pools = TeamPools::from_states(vec![PoolState {
            country: COUNTRY,
            queue: Vec::new(),
            map,
        }])
        .expect("pools");
        let cup = cup(&data, &numbering, &pools);
        assert_eq!(cup.strength(word(2)), 400);
        assert_eq!(cup.strength(word(3)), 90_000);
        assert_eq!(cup.strength(word(4)), 25, "an identity past the pool's: 5");
        assert_eq!(cup.strength(word(5)), 3600);
        assert_eq!(cup.strength(word(0)), 25, "at least 5");
        let mut strong = data.clone();
        strong.strength[1] = u16::MAX;
        let cup = LevelCup {
            data: &strong,
            ..cup
        };
        assert_eq!(cup.strength(word(1)), 4_294_836_225);
    }

    #[test]
    fn a_side_s_word_is_the_mod_s() {
        assert_eq!(word_of(club(7)), 0x0714);
        assert_eq!(word_of(TieSide::WinnerOf(3)), 0x03FF);
        assert_eq!(word_of(TieSide::Drawn), DRAWN);
        assert_eq!(word_of(TieSide::Outside), 0);
        assert_eq!(tie_ref(0x1_05), 0x05FF);
        assert_eq!(team_of(0x0714).ordinal, TeamOrdinal(7));
        assert!(plays(word(1), (word(1), word(2))));
        assert!(!plays(word(1), (word(1), UNDECIDED)));
        assert!(!plays(word(1), (OUTSIDE, word(1))));
        assert!(!plays(word(3), (word(1), word(2))));
    }
}
