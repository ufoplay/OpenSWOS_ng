//! A world's UEFA qualifying rounds (docs/PLAN.md M8 #6g1; upstream src/uefa_access.c,
//! include/uefa_access.h, ported from the SWOS 96/97 Mod's tools/uefaq.c, Copyright (c) 2026
//! Davide Lorigliola, MIT licence: "Permission is hereby granted, free of charge, to any person
//! obtaining a copy of this software and associated documentation files (the "Software"), to deal
//! in the Software without restriction, including without limitation the rights to use, copy,
//! modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to
//! permit persons to whom the Software is furnished to do so, subject to the following
//! conditions: The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT
//! WARRANTY OF ANY KIND.").
//!
//! The UEFA access list of 2024-27 a world plays when it plays league phases and keeps UEFA
//! coefficients (its data's: World 2026-27's): the caller gives the world's associations by rank
//! (each one's top 9, the places past them its European play-off reaches ([`play_off_reach`]),
//! and its cup winner), the clubs seen (their coefficients and strengths) and the
//! title holders ([`Input`]). [`season`] makes the season's list (absent associations out, the 2
//! European Performance Spots, the title holders' rules, the rounds' totals rebalanced top-down
//! from the 36-club league phases), gives every place its club, plays the qualifying rounds in
//! their real order (draws seeded by club coefficient, no two clubs of one association; a
//! two-legged tie won with probability s1² / (s1² + s2²)) and the drop-downs, and fills the three
//! league phases ([`Season`]). The whole simulated bracket is kept ([`QualifyingState`], saved
//! with the career): the career club's ties are played one by one
//! ([`QualifyingState::resolve`]), their coefficient points counted at the next season's end
//! ([`QualifyingState::coefficient_points`]).
//!
//! The access list is the component's own, as the Mod's: association ranks, no world's ids.

mod access_list;
mod assign;
mod europe_playoff;
mod places;
mod rounds;
mod season;
mod state;

use thiserror::Error;

pub use access_list::place_colours;
pub use europe_playoff::play_off_reach;
pub use rounds::BRACKET_TIES;
pub use season::season;
pub use state::{MARK, QualifyingState, Resolution, Tie};

/// The association ranks' slots (`NA`): ranks 1 to 55, rank 0 none.
pub const RANK_SLOTS: usize = 56;

/// An association's top places the season end's grid gives (`NL - 1`): its league's top 9.
pub const TOP_PLACES: usize = 9;

/// An association's league places kept (`NLP`): its top 9, and deeper ones where a European
/// play-off reaches past 9th.
pub const LEAGUE_PLACES: usize = 16;

/// A league phase's clubs.
pub const LEAGUE_PHASE_CLUBS: usize = 36;

/// The league-phase cups.
pub const CUPS: usize = 3;

/// The rounds (`NR`).
pub const ROUNDS: usize = 22;

/// The career club's ties kept at most (`mt_round[6]`).
pub(crate) const MANAGER_TIES: usize = 6;

/// A qualifying round, or a league phase (upstream's enum, `CL_LS` to `CO_Q1`): `Cl` the
/// Champions League's, `El` the Europa League's, `Co` the Conference League's; `Nc` its league
/// path (non-champions), `Ch` its champions path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Round {
    /// The Champions League's league phase.
    ClLs,
    /// Its play-off, champions path.
    ClPo,
    /// Its play-off, league path.
    ClPoNc,
    /// Its third qualifying round, champions path.
    ClQ3,
    /// Its third qualifying round, league path.
    ClQ3Nc,
    /// Its second qualifying round, champions path.
    ClQ2,
    /// Its second qualifying round, league path.
    ClQ2Nc,
    /// Its first qualifying round.
    ClQ1,
    /// The Europa League's league phase.
    ElLs,
    /// Its play-off.
    ElPo,
    /// Its third qualifying round, main path.
    ElQ3,
    /// Its third qualifying round, champions path.
    ElQ3Ch,
    /// Its second qualifying round.
    ElQ2,
    /// Its first qualifying round.
    ElQ1,
    /// The Conference League's league phase.
    CoLs,
    /// Its play-off, main path.
    CoPo,
    /// Its play-off, champions path.
    CoPoCh,
    /// Its third qualifying round, main path.
    CoQ3,
    /// Its third qualifying round, champions path.
    CoQ3Ch,
    /// Its second qualifying round, main path.
    CoQ2,
    /// Its second qualifying round, champions path.
    CoQ2Ch,
    /// Its first qualifying round.
    CoQ1,
}

/// Every round, in upstream's order.
pub const ALL_ROUNDS: [Round; ROUNDS] = [
    Round::ClLs,
    Round::ClPo,
    Round::ClPoNc,
    Round::ClQ3,
    Round::ClQ3Nc,
    Round::ClQ2,
    Round::ClQ2Nc,
    Round::ClQ1,
    Round::ElLs,
    Round::ElPo,
    Round::ElQ3,
    Round::ElQ3Ch,
    Round::ElQ2,
    Round::ElQ1,
    Round::CoLs,
    Round::CoPo,
    Round::CoPoCh,
    Round::CoQ3,
    Round::CoQ3Ch,
    Round::CoQ2,
    Round::CoQ2Ch,
    Round::CoQ1,
];

/// Each round's place in a season's round order (the Mod's season.py `ROUND_ORDER`: LS, PO,
/// POnc, POch, Q3, Q3nc, Q3ch, Q2, Q2nc, Q2ch, Q1), upstream's `RORD`.
const ROUND_ORDER: [u8; ROUNDS] = [
    0, 1, 2, 4, 5, 7, 8, 10, 0, 1, 4, 6, 7, 10, 0, 1, 3, 4, 6, 7, 9, 10,
];

/// Where a round's losers go (upstream's `LOSE`, the Mod's season.py `FLOW`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Losers {
    /// Out of Europe.
    Out,
    /// Into a round.
    To(Round),
    /// Split between the Conference League's two champions-path rounds (`SPLIT`).
    Split,
}

impl Round {
    /// The round's index (upstream's value).
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Its cup (upstream's `COMP`).
    #[must_use]
    pub const fn cup(self) -> Cup {
        match self {
            Self::ClLs
            | Self::ClPo
            | Self::ClPoNc
            | Self::ClQ3
            | Self::ClQ3Nc
            | Self::ClQ2
            | Self::ClQ2Nc
            | Self::ClQ1 => Cup::Champions,
            Self::ElLs | Self::ElPo | Self::ElQ3 | Self::ElQ3Ch | Self::ElQ2 | Self::ElQ1 => {
                Cup::Europa
            }
            Self::CoLs
            | Self::CoPo
            | Self::CoPoCh
            | Self::CoQ3
            | Self::CoQ3Ch
            | Self::CoQ2
            | Self::CoQ2Ch
            | Self::CoQ1 => Cup::Conference,
        }
    }

    /// Its place in a season's round order ([`ROUND_ORDER`]).
    fn order(self) -> u8 {
        ROUND_ORDER[self.index()]
    }

    /// Where its winners go, none out of the qualifying (a league phase's: upstream's `WIN`).
    const fn winners(self) -> Option<Self> {
        match self {
            Self::ClLs | Self::ElLs | Self::CoLs => None,
            Self::ClPo | Self::ClPoNc => Some(Self::ClLs),
            Self::ClQ3 => Some(Self::ClPo),
            Self::ClQ3Nc => Some(Self::ClPoNc),
            Self::ClQ2 => Some(Self::ClQ3),
            Self::ClQ2Nc => Some(Self::ClQ3Nc),
            Self::ClQ1 => Some(Self::ClQ2),
            Self::ElPo => Some(Self::ElLs),
            Self::ElQ3 | Self::ElQ3Ch => Some(Self::ElPo),
            Self::ElQ2 => Some(Self::ElQ3),
            Self::ElQ1 => Some(Self::ElQ2),
            Self::CoPo | Self::CoPoCh => Some(Self::CoLs),
            Self::CoQ3 => Some(Self::CoPo),
            Self::CoQ3Ch => Some(Self::CoPoCh),
            Self::CoQ2 => Some(Self::CoQ3),
            Self::CoQ2Ch => Some(Self::CoQ3Ch),
            Self::CoQ1 => Some(Self::CoQ2),
        }
    }

    /// Where its losers go (upstream's `LOSE`).
    const fn losers(self) -> Losers {
        match self {
            Self::ClLs
            | Self::ElLs
            | Self::CoLs
            | Self::CoPo
            | Self::CoPoCh
            | Self::CoQ3
            | Self::CoQ3Ch
            | Self::CoQ2
            | Self::CoQ2Ch
            | Self::CoQ1 => Losers::Out,
            Self::ClPo | Self::ClPoNc | Self::ClQ3Nc => Losers::To(Self::ElLs),
            Self::ClQ3 => Losers::To(Self::ElPo),
            Self::ClQ2 => Losers::To(Self::ElQ3Ch),
            Self::ClQ2Nc => Losers::To(Self::ElQ3),
            Self::ClQ1 => Losers::Split,
            Self::ElPo => Losers::To(Self::CoLs),
            Self::ElQ3 => Losers::To(Self::CoPo),
            Self::ElQ3Ch => Losers::To(Self::CoPoCh),
            Self::ElQ2 => Losers::To(Self::CoQ3),
            Self::ElQ1 => Losers::To(Self::CoQ2),
        }
    }
}

/// A value of no round (upstream's `NR` and past it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("{0} is no qualifying round")]
pub struct NotARound(pub u8);

impl TryFrom<u8> for Round {
    type Error = NotARound;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        ALL_ROUNDS
            .get(usize::from(value))
            .copied()
            .ok_or(NotARound(value))
    }
}

/// A league-phase cup (upstream's cup index 0 to 2: `COMP`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cup {
    /// The Champions League.
    Champions,
    /// The Europa League.
    Europa,
    /// The Conference League.
    Conference,
}

/// The cups, in upstream's order.
pub const ALL_CUPS: [Cup; CUPS] = [Cup::Champions, Cup::Europa, Cup::Conference];

/// The list each title holder is appended to at the season's end (`ROUTE`): the Champions
/// League's and the Europa League's the Champions League's, the Conference League's the Europa
/// League's.
pub const HOLDER_LISTS: [Cup; CUPS] = [Cup::Champions, Cup::Champions, Cup::Europa];

/// The clubs seen with a record (`s_rec[550]`, `UQREC`): an association's 10 slots by rank, its
/// top 9 then its cup winner; a stand-in or a list's fill-in is one of them, a title holder past
/// them none.
pub const RECORDED: usize = 550;

impl Cup {
    /// Its index (0 to 2).
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Champions => 0,
            Self::Europa => 1,
            Self::Conference => 2,
        }
    }

    /// Its league phase.
    #[must_use]
    pub const fn league_phase(self) -> Round {
        match self {
            Self::Champions => Round::ClLs,
            Self::Europa => Round::ElLs,
            Self::Conference => Round::CoLs,
        }
    }
}

/// A value of no cup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("{0} is no league-phase cup")]
pub struct NotACup(pub u8);

impl TryFrom<u8> for Cup {
    type Error = NotACup;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        ALL_CUPS
            .get(usize::from(value))
            .copied()
            .ok_or(NotACup(value))
    }
}

/// A club seen: its index in [`Input::clubs`] (upstream's index + 1, 0 none).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Club(pub u16);

impl Club {
    /// Its index.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// Upstream's number of `club`: its index + 1, 0 none (hashed by the European play-offs).
    fn number(club: Option<Self>) -> u32 {
        club.map_or(0, |club| u32::from(club.0) + 1)
    }
}

/// A club seen (`UQ_IN.club`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SeenClub {
    /// Its team word, the Mod's (`file | ordinal << 8`), 0 none.
    pub id: u16,
    /// Its association's rank.
    pub rank: u8,
    /// Its club coefficient.
    pub coefficient: u32,
    /// Its strength (its first 16 players' prices).
    pub strength: u32,
}

/// An association by rank (`UQ_IN`'s rows).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Association<'a> {
    /// Whether the world has it (`present`).
    pub present: bool,
    /// Its league's clubs, in league order (`league`): its top 9, and the places past 9th its
    /// European play-off reaches.
    pub league: [Option<Club>; LEAGUE_PLACES],
    /// Its cup winner (`cup`).
    pub cup: Option<Club>,
    /// Its league cup's winner, when its league cup gives its last Conference League place
    /// (`lcup`).
    pub league_cup: Option<Club>,
    /// Its play-offs' spec (the Mod's gplay bytes, their closing 0 included), when it has one: a
    /// 'europe' one gives its last Conference League place (`eplay`).
    pub europe_playoffs: Option<&'a [u8]>,
}

/// A qualifying season's input (`UQ_IN`, `UQ_CUPONLY_FILE`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input<'a> {
    /// The draws' seed.
    pub seed: u32,
    /// The associations by rank ([`RANK_SLOTS`], rank 0 none).
    pub associations: [Association<'a>; RANK_SLOTS],
    /// The ranks of the 2 European Performance Spots, 0 none.
    pub performance_spots: [u8; 2],
    /// The title holders: the Champions League's, the Europa League's, the Conference
    /// League's.
    pub holders: [Option<Club>; CUPS],
    /// The clubs seen (`nclub` of them).
    pub clubs: Vec<SeenClub>,
    /// The career club.
    pub manager: Option<Club>,
    /// The round the career club enters (test builds' `SWOS_UEFAQ_FORCE`), none its place's.
    /// Faithful to the original: the Champions League's league phase is upstream's 0, none.
    pub force: Option<Round>,
    /// The team file of the association with a cup winner and no league, 0 none.
    pub cup_only_file: u8,
}

/// Where a title holder plays (`UQ_OUT.status`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HolderStatus {
    /// No holder (0).
    NoHolder,
    /// In the league phase its domestic place gives (1).
    League,
    /// In its own place (2).
    Own,
}

/// A tie of the career club's in the simulation (`UQ_OUT.mt_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ManagerTie {
    /// Its round.
    pub round: Round,
    /// The opponent.
    pub opponent: Club,
    /// Whether the career club went through.
    pub won: bool,
}

/// A qualifying season (`UQ_OUT`, `UQ_R.pot`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Season {
    /// The three league phases' clubs (`ls`, `n`).
    pub league_phases: [Vec<Club>; CUPS],
    /// The title holders' status.
    pub status: [HolderStatus; CUPS],
    /// The places of the season's list, after the rebalancing (`nent`).
    pub entries: usize,
    /// Each club's first round, none none.
    pub round_of: Vec<Option<Round>>,
    /// Each club's last round played, none none.
    pub last: Vec<Option<Round>>,
    /// The career club's ties in the simulation.
    pub manager_ties: Vec<ManagerTie>,
    /// The club holding the career club's league-phase place until its ties are played.
    pub stand_in: Option<Club>,
    /// The game's lists (`gl`, `gn`): the league phases without the holders the season's end
    /// appends (the Champions League's and the Europa League's to the Champions League, the
    /// Conference League's to the Europa League), 36 less those.
    pub lists: [Vec<Club>; CUPS],
    /// Whether a holder is kept in a higher league phase's list than the one the season's end
    /// would append it to (`hkeep`): the Conference League's who won its league.
    pub keeps: [bool; CUPS],
    /// Every club the career club may meet, whatever its results: their team words.
    pub opponents: Vec<u16>,
}

/// Why a qualifying season cannot be played.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum QualifyingError {
    /// A club referred to past the clubs seen.
    #[error("club {0} is past the clubs seen")]
    ClubPastClubs(u16),
    /// More clubs seen than a club's index holds.
    #[error("{0} clubs seen: 65535 at most")]
    TooManyClubs(usize),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_round_is_its_value() {
        for (value, round) in ALL_ROUNDS.iter().enumerate() {
            let byte = u8::try_from(value).expect("22 rounds");
            assert_eq!(Round::try_from(byte), Ok(*round));
            assert_eq!(round.index(), value);
        }
        assert_eq!(Round::try_from(22), Err(NotARound(22)));
    }

    #[test]
    fn a_round_s_cup_follows_its_value() {
        for round in ALL_ROUNDS {
            let cup = if round < Round::ElLs {
                Cup::Champions
            } else if round < Round::CoLs {
                Cup::Europa
            } else {
                Cup::Conference
            };
            assert_eq!(round.cup(), cup);
        }
    }

    #[test]
    fn winners_go_up_a_round_of_their_cup() {
        for round in ALL_ROUNDS {
            match round.winners() {
                Some(next) => {
                    assert!(next < round);
                    assert_eq!(next.cup(), round.cup());
                }
                None => assert_eq!(round.cup().league_phase(), round),
            }
        }
    }

    #[test]
    fn losers_drop_to_a_lower_cup() {
        for round in ALL_ROUNDS {
            match round.losers() {
                Losers::To(next) => assert!(next.cup() > round.cup()),
                Losers::Split => assert_eq!(round, Round::ClQ1),
                Losers::Out => assert!(round.cup() == Cup::Conference || round.winners().is_none()),
            }
        }
    }

    #[test]
    fn a_cup_is_its_index() {
        for cup in ALL_CUPS {
            let byte = u8::try_from(cup.index()).expect("3 cups");
            assert_eq!(Cup::try_from(byte), Ok(cup));
            assert_eq!(cup.league_phase().cup(), cup);
        }
        assert_eq!(Cup::try_from(3), Err(NotACup(3)));
    }

    #[test]
    fn a_club_s_number_is_upstream_s() {
        assert_eq!(Club::number(None), 0);
        assert_eq!(Club::number(Some(Club(0))), 1);
        assert_eq!(Club::number(Some(Club(552))), 553);
    }
}
